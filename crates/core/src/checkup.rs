//! Read-only PC health check-up, "What changed?" timeline, and redacted case
//! summaries.
//!
//! Nothing here ever changes a setting on the computer. Every hardware or
//! system reading comes directly from [`Pc::check`]; when a system cannot
//! report a value, the answer is `Unknown` rather than a guess.

use crate::case::{Case, Event, Outcome, VerdictKind};
use crate::gate::{Change, ChangeState};
use crate::pc::{Check, Pc, PcError, Stop};
use crate::redact::Redactor;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthStatus {
    Good,
    Watch,
    Attention,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthItem {
    pub id: String,
    pub title: String,
    pub status: HealthStatus,
    pub summary: String,
    pub detail: String,
    pub fix_prompt: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckupProgress {
    pub index: usize,
    pub total: usize,
    pub label: String,
    pub ok: bool,
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckupReport {
    pub checked_at: u64,
    pub pc_name: String,
    pub os: String,
    pub memory_gb: Option<u64>,
    pub items: Vec<HealthItem>,
    pub stopped: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentUpdate {
    pub date: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentError {
    pub date: String,
    pub source: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceIssue {
    pub name: String,
    pub kind: String,
    pub code: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentChange {
    pub id: String,
    pub case_id: String,
    pub time: u64,
    pub title: String,
    pub before: String,
    pub after: String,
    pub state: ChangeState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityReport {
    pub checked_at: u64,
    pub pc_name: String,
    pub os: String,
    pub updates: Vec<RecentUpdate>,
    pub errors: Vec<RecentError>,
    pub problem_devices: Vec<DeviceIssue>,
    pub crashes_30d: u64,
    pub hardware_faults_30d: u64,
    pub power_losses_30d: u64,
    pub automend_changes: Vec<RecentChange>,
    pub notes: Vec<String>,
}

const CHECKUP_CHECKS: [Check; 8] = [
    Check::SystemInfo,
    Check::DiskHealth,
    Check::Battery,
    Check::Performance,
    Check::StartupApps,
    Check::HardwareErrors,
    Check::ProblemDevices,
    Check::Internet,
];

/// Runs a safe, read-only health check-up and reports real progress after each
/// check starts and finishes.
pub fn run_checkup<F>(pc: &dyn Pc, stop: &Stop, mut on_progress: F) -> CheckupReport
where
    F: FnMut(CheckupProgress),
{
    let total = CHECKUP_CHECKS.len();
    let mut readings: Vec<(Check, Result<Value, PcError>)> = Vec::with_capacity(total);
    let mut stopped = false;

    for (index, check) in CHECKUP_CHECKS.iter().enumerate() {
        if stop.is_set() {
            stopped = true;
            break;
        }
        on_progress(CheckupProgress {
            index,
            total,
            label: check.label().into(),
            ok: true,
            done: false,
        });
        let result = pc.check(check, stop);
        if matches!(result, Err(PcError::Stopped)) || stop.is_set() {
            stopped = true;
            on_progress(CheckupProgress {
                index,
                total,
                label: check.label().into(),
                ok: false,
                done: true,
            });
            break;
        }
        let ok = result.is_ok();
        on_progress(CheckupProgress {
            index,
            total,
            label: check.label().into(),
            ok,
            done: true,
        });
        readings.push((check.clone(), result));
    }

    build_checkup_report(&readings, stopped)
}

fn find_reading<'a>(
    readings: &'a [(Check, Result<Value, PcError>)],
    want: &Check,
) -> Option<&'a Result<Value, PcError>> {
    readings.iter().find(|(c, _)| c == want).map(|(_, r)| r)
}

fn pc_identity(sys: Option<&Value>) -> (String, String, Option<u64>) {
    let maker = sys
        .and_then(|v| v["maker"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("To Be Filled By O.E.M."));
    let model = sys
        .and_then(|v| v["model"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("To Be Filled By O.E.M."));
    let pc_name = match (maker, model) {
        (Some(m), Some(n)) if n.to_lowercase().starts_with(&m.to_lowercase()) => n.to_string(),
        (Some(m), Some(n)) => format!("{m} {n}"),
        (None, Some(n)) => n.to_string(),
        (Some(m), None) => format!("{m} computer"),
        (None, None) => "This computer".to_string(),
    };
    let os = sys
        .and_then(|v| v["os"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(crate::OS)
        .to_string();
    let memory_gb = sys.and_then(|v| {
        v["memory_gb"]
            .as_u64()
            .or_else(|| v["memory_gb"].as_f64().map(|f| f.round() as u64))
    });
    (pc_name, os, memory_gb)
}

fn build_checkup_report(
    readings: &[(Check, Result<Value, PcError>)],
    stopped: bool,
) -> CheckupReport {
    let sys = find_reading(readings, &Check::SystemInfo).and_then(|r| r.as_ref().ok());
    let (pc_name, os, memory_gb) = pc_identity(sys);
    let mut items = Vec::new();

    // 1. Storage drive health
    if let Some(res) = find_reading(readings, &Check::DiskHealth) {
        items.push(eval_disk_health(res));
    }

    // 2. Battery health (omit cleanly on desktops with no battery)
    if let Some(res) = find_reading(readings, &Check::Battery) {
        if let Some(item) = eval_battery(res) {
            items.push(item);
        }
    }

    // 3 & 4. Free storage space + Memory & speed
    if let Some(res) = find_reading(readings, &Check::Performance) {
        items.extend(eval_performance(res));
    }

    // 5. Startup apps
    if let Some(res) = find_reading(readings, &Check::StartupApps) {
        items.push(eval_startup(res));
    }

    // 6. Recent crashes and hardware faults
    if let Some(res) = find_reading(readings, &Check::HardwareErrors) {
        items.push(eval_hardware_errors(res));
    }

    // 7. Hardware devices reporting errors
    if let Some(res) = find_reading(readings, &Check::ProblemDevices) {
        items.push(eval_problem_devices(res));
    }

    // 8. Internet connection
    if let Some(res) = find_reading(readings, &Check::Internet) {
        items.push(eval_internet(res));
    }

    CheckupReport {
        checked_at: crate::now_ms(),
        pc_name,
        os,
        memory_gb,
        items,
        stopped,
    }
}

fn eval_disk_health(res: &Result<Value, PcError>) -> HealthItem {
    match res {
        Ok(v) => {
            let drives = v["drives"].as_array().cloned().unwrap_or_default();
            if drives.is_empty() {
                return HealthItem {
                    id: "disk-health".into(),
                    title: "Storage drive health".into(),
                    status: HealthStatus::Unknown,
                    summary: "Couldn't read drive health".into(),
                    detail: "This computer did not share drive health details.".into(),
                    fix_prompt: None,
                };
            }
            let bad: Vec<String> = drives
                .iter()
                .filter(|d| {
                    let h = d["health"].as_str().unwrap_or("").to_ascii_lowercase();
                    !h.is_empty() && h != "healthy" && h != "ok" && h != "passed"
                })
                .map(|d| {
                    let name = d["name"].as_str().unwrap_or("Storage drive");
                    let health = d["health"].as_str().unwrap_or("Warning");
                    format!("{name} ({health})")
                })
                .collect();
            if !bad.is_empty() {
                return HealthItem {
                    id: "disk-health".into(),
                    title: "Storage drive health".into(),
                    status: HealthStatus::Attention,
                    summary: "A drive is showing a warning".into(),
                    detail: format!(
                        "{} reported a health warning. Copy your important files to another drive or cloud storage soon.",
                        bad.join(", ")
                    ),
                    fix_prompt: Some("My storage drive may be failing".into()),
                };
            }
            let names: Vec<&str> = drives
                .iter()
                .filter_map(|d| d["name"].as_str())
                .filter(|s| !s.is_empty())
                .collect();
            HealthItem {
                id: "disk-health".into(),
                title: "Storage drive health".into(),
                status: HealthStatus::Good,
                summary: if drives.len() == 1 {
                    "Drive reports healthy".into()
                } else {
                    format!("All {} drives report healthy", drives.len())
                },
                detail: if names.is_empty() {
                    "No drive warnings were found.".into()
                } else {
                    names.join(", ")
                },
                fix_prompt: None,
            }
        }
        Err(_) => HealthItem {
            id: "disk-health".into(),
            title: "Storage drive health".into(),
            status: HealthStatus::Unknown,
            summary: "Not available on this PC".into(),
            detail: "This system couldn't read drive health without extra tools.".into(),
            fix_prompt: None,
        },
    }
}

fn eval_battery(res: &Result<Value, PcError>) -> Option<HealthItem> {
    match res {
        Ok(v) => {
            if v["present"].as_bool() == Some(false) {
                return None;
            }
            match v["health_percent"].as_u64() {
                Some(pct) if pct < 55 => Some(HealthItem {
                    id: "battery".into(),
                    title: "Battery health".into(),
                    status: HealthStatus::Attention,
                    summary: format!("Battery is badly worn ({pct}% capacity left)"),
                    detail: format!(
                        "Your battery now holds about {pct}% of what it held when new. It will drain quickly and may need replacement."
                    ),
                    fix_prompt: Some("My battery drains fast".into()),
                }),
                Some(pct) if pct < 75 => Some(HealthItem {
                    id: "battery".into(),
                    title: "Battery health".into(),
                    status: HealthStatus::Watch,
                    summary: format!("Battery is showing wear ({pct}% capacity left)"),
                    detail: format!(
                        "Your battery holds {pct}% of its original capacity. Still usable, though shorter than when new."
                    ),
                    fix_prompt: Some("My battery drains fast".into()),
                }),
                Some(pct) => Some(HealthItem {
                    id: "battery".into(),
                    title: "Battery health".into(),
                    status: HealthStatus::Good,
                    summary: format!("Battery holds {pct}% of its original capacity"),
                    detail: match v["charge_percent"].as_u64() {
                        Some(charge) => format!("Currently charged to {charge}%."),
                        None => "Battery health looks good.".into(),
                    },
                    fix_prompt: None,
                }),
                None => Some(HealthItem {
                    id: "battery".into(),
                    title: "Battery health".into(),
                    status: HealthStatus::Unknown,
                    summary: "Battery wear couldn't be measured".into(),
                    detail: "The battery is present, but this PC did not report its wear level."
                        .into(),
                    fix_prompt: None,
                }),
            }
        }
        Err(_) => None,
    }
}

fn eval_performance(res: &Result<Value, PcError>) -> Vec<HealthItem> {
    let Ok(v) = res else {
        return vec![HealthItem {
            id: "performance".into(),
            title: "Speed and storage space".into(),
            status: HealthStatus::Unknown,
            summary: "Couldn't measure performance".into(),
            detail: "This PC didn't report processor, memory, or storage use.".into(),
            fix_prompt: None,
        }];
    };

    let mut out = Vec::new();
    if let Some(free) = v["system_drive_free_percent"].as_u64() {
        let (status, summary, detail, fix_prompt) = if free < 10 {
            (
                HealthStatus::Attention,
                format!("Only {free}% free space on your main drive"),
                "A nearly full drive slows everything down and stops system updates from installing."
                    .into(),
                Some("My disk is full".into()),
            )
        } else if free < 20 {
            (
                HealthStatus::Watch,
                format!("{free}% free space left on your main drive"),
                "Keeping at least 20% free helps the computer stay smooth and install updates."
                    .into(),
                Some("My disk is full".into()),
            )
        } else {
            (
                HealthStatus::Good,
                format!("{free}% free space on your main drive"),
                "There is plenty of breathing room for daily work and updates.".into(),
                None,
            )
        };
        out.push(HealthItem {
            id: "storage-space".into(),
            title: "Free storage space".into(),
            status,
            summary,
            detail,
            fix_prompt,
        });
    }

    let cpu = v["cpu_percent"].as_u64();
    let mem = v["memory_percent"].as_u64();
    let uptime = v["uptime_days"].as_u64().unwrap_or(0);
    let top_mem = v["top_memory"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|x| x["name"].as_str())
        .unwrap_or("");

    let (status, summary, detail, fix_prompt) = if mem.is_some_and(|m| m >= 88) {
        let m = mem.unwrap_or(0);
        let extra = if top_mem.is_empty() {
            String::new()
        } else {
            format!(" {top_mem} is using the most right now.")
        };
        (
            HealthStatus::Watch,
            format!("Memory use is high ({m}%)"),
            format!("High memory use can make apps pause or freeze.{extra}"),
            Some("My PC is very slow".into()),
        )
    } else if cpu.is_some_and(|c| c >= 85) {
        let c = cpu.unwrap_or(0);
        (
            HealthStatus::Watch,
            format!("Processor is very busy ({c}%)"),
            "Something is working the processor hard right now, which can cause lag or fan noise."
                .into(),
            Some("My PC is very slow".into()),
        )
    } else if uptime >= 14 {
        (
            HealthStatus::Watch,
            format!("Not restarted for {uptime} days"),
            "A full Restart clears temporary glitches and finishes waiting system updates.".into(),
            None,
        )
    } else {
        (
            HealthStatus::Good,
            match (mem, cpu) {
                (Some(m), Some(c)) => format!("Memory {m}%, processor {c}%"),
                (Some(m), None) => format!("Memory use is {m}%"),
                _ => "Memory and processor look calm".into(),
            },
            if uptime > 0 {
                format!(
                    "Running smoothly (last restarted {uptime} day{} ago).",
                    if uptime == 1 { "" } else { "s" }
                )
            } else {
                "Running smoothly right now.".into()
            },
            None,
        )
    };

    out.push(HealthItem {
        id: "memory-speed".into(),
        title: "Memory and speed".into(),
        status,
        summary,
        detail,
        fix_prompt,
    });
    out
}

fn eval_startup(res: &Result<Value, PcError>) -> HealthItem {
    match res {
        Ok(v) => {
            let apps = v["apps"].as_array().cloned().unwrap_or_default();
            let enabled: Vec<&str> = apps
                .iter()
                .filter(|a| a["enabled"].as_bool().unwrap_or(false))
                .filter_map(|a| a["name"].as_str())
                .collect();
            if enabled.len() >= 6 {
                HealthItem {
                    id: "startup".into(),
                    title: "Startup apps".into(),
                    status: HealthStatus::Watch,
                    summary: format!("{} apps open when you sign in", enabled.len()),
                    detail: format!(
                        "Turning off apps you don't need right away helps the PC start faster: {}.",
                        enabled
                            .iter()
                            .take(5)
                            .copied()
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    fix_prompt: Some("My PC is very slow".into()),
                }
            } else {
                HealthItem {
                    id: "startup".into(),
                    title: "Startup apps".into(),
                    status: HealthStatus::Good,
                    summary: match enabled.len() {
                        0 => "No extra startup apps enabled".into(),
                        1 => "1 app opens when you sign in".into(),
                        n => format!("{n} apps open when you sign in"),
                    },
                    detail: if enabled.is_empty() {
                        "Sign-in startup list looks light.".into()
                    } else {
                        enabled.join(", ")
                    },
                    fix_prompt: None,
                }
            }
        }
        Err(_) => HealthItem {
            id: "startup".into(),
            title: "Startup apps".into(),
            status: HealthStatus::Unknown,
            summary: "Not checked on this system".into(),
            detail: "Automatic startup app check is available on Windows for now.".into(),
            fix_prompt: None,
        },
    }
}

fn eval_hardware_errors(res: &Result<Value, PcError>) -> HealthItem {
    match res {
        Ok(v) => {
            let hw = v["hardware_faults"].as_u64().unwrap_or(0);
            let crashes = v["crashes"].as_u64().unwrap_or(0);
            let power = v["power_losses"].as_u64().unwrap_or(0);
            if hw >= 2 {
                HealthItem {
                    id: "stability".into(),
                    title: "Crashes and hardware faults".into(),
                    status: HealthStatus::Attention,
                    summary: format!("{hw} hardware faults logged in the last 30 days"),
                    detail: "Repeated hardware faults can cause sudden restarts. Back up your files and check with AutoMend.".into(),
                    fix_prompt: Some("My PC keeps crashing".into()),
                }
            } else if crashes >= 2 || power >= 3 {
                HealthItem {
                    id: "stability".into(),
                    title: "Crashes and hardware faults".into(),
                    status: HealthStatus::Watch,
                    summary: format!(
                        "{crashes} crashes and {power} sudden power losses in 30 days"
                    ),
                    detail: "Recent crashes were recorded in the system log.".into(),
                    fix_prompt: Some("My PC keeps crashing".into()),
                }
            } else {
                HealthItem {
                    id: "stability".into(),
                    title: "Crashes and hardware faults".into(),
                    status: HealthStatus::Good,
                    summary: "No repeated crashes in the last 30 days".into(),
                    detail: "System stability log looks clean.".into(),
                    fix_prompt: None,
                }
            }
        }
        Err(_) => HealthItem {
            id: "stability".into(),
            title: "Crashes and hardware faults".into(),
            status: HealthStatus::Unknown,
            summary: "Not checked on this system".into(),
            detail: "Crash history reading is currently available on Windows.".into(),
            fix_prompt: None,
        },
    }
}

fn eval_problem_devices(res: &Result<Value, PcError>) -> HealthItem {
    match res {
        Ok(v) => {
            let issues: Vec<(&str, &str)> = v["devices"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|d| ![22, 45].contains(&d["code"].as_u64().unwrap_or(0)))
                .map(|d| {
                    (
                        d["name"].as_str().unwrap_or("Unknown part"),
                        d["kind"].as_str().unwrap_or(""),
                    )
                })
                .collect();
            if issues.is_empty() {
                HealthItem {
                    id: "devices".into(),
                    title: "Built-in parts and drivers".into(),
                    status: HealthStatus::Good,
                    summary: "No device warnings reported".into(),
                    detail: "Every checked device is reporting normally.".into(),
                    fix_prompt: None,
                }
            } else {
                let names: Vec<&str> = issues.iter().map(|(n, _)| *n).take(3).collect();
                let is_camera = issues.iter().any(|(n, k)| {
                    let s = format!("{n} {k}").to_lowercase();
                    s.contains("camera") || s.contains("webcam") || s.contains("image")
                });
                HealthItem {
                    id: "devices".into(),
                    title: "Built-in parts and drivers".into(),
                    status: HealthStatus::Attention,
                    summary: format!(
                        "{} {} reporting a problem",
                        issues.len(),
                        if issues.len() == 1 {
                            "part is"
                        } else {
                            "parts are"
                        }
                    ),
                    detail: format!("Affected: {}.", names.join(", ")),
                    fix_prompt: Some(if is_camera {
                        "My camera is not working".into()
                    } else {
                        format!("A device has a problem: {}", names[0])
                    }),
                }
            }
        }
        Err(_) => HealthItem {
            id: "devices".into(),
            title: "Built-in parts and drivers".into(),
            status: HealthStatus::Unknown,
            summary: "Not checked on this system".into(),
            detail: "Device status check is currently available on Windows.".into(),
            fix_prompt: None,
        },
    }
}

fn eval_internet(res: &Result<Value, PcError>) -> HealthItem {
    match res {
        Ok(v) => {
            let route = v["reaches_internet"].as_bool().unwrap_or(false);
            let browse = v["apps_can_browse"].as_bool().unwrap_or(false);
            if browse {
                HealthItem {
                    id: "internet".into(),
                    title: "Internet connection".into(),
                    status: HealthStatus::Good,
                    summary: "Connected and opening websites".into(),
                    detail: "Network, address lookup, and web access all answered.".into(),
                    fix_prompt: None,
                }
            } else if route {
                HealthItem {
                    id: "internet".into(),
                    title: "Internet connection".into(),
                    status: HealthStatus::Attention,
                    summary: "Connected, but websites are blocked".into(),
                    detail: "The PC reaches the internet, but a setting like a proxy or DNS is stopping websites from loading.".into(),
                    fix_prompt: Some("My internet is not working".into()),
                }
            } else {
                HealthItem {
                    id: "internet".into(),
                    title: "Internet connection".into(),
                    status: HealthStatus::Watch,
                    summary: "Not connected to the internet".into(),
                    detail: "If you expect to be online right now, AutoMend can check Wi-Fi and network settings.".into(),
                    fix_prompt: Some("My internet is not working".into()),
                }
            }
        }
        Err(_) => HealthItem {
            id: "internet".into(),
            title: "Internet connection".into(),
            status: HealthStatus::Unknown,
            summary: "Couldn't test internet".into(),
            detail: "The connection test could not finish.".into(),
            fix_prompt: None,
        },
    }
}

/// Collects recent updates, system errors, device warnings, and AutoMend's own
/// changes for the "What changed?" view.
pub fn recent_activity(pc: &dyn Pc, changes: &[Change], stop: &Stop) -> ActivityReport {
    let sys = pc.check(&Check::SystemInfo, stop).ok();
    let (pc_name, os, _) = pc_identity(sys.as_ref());
    let mut notes = Vec::new();

    let updates = match pc.check(&Check::RecentUpdates, stop) {
        Ok(v) => v["updates"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|u| {
                let text = u["text"].as_str()?.trim();
                if text.is_empty() {
                    return None;
                }
                Some(RecentUpdate {
                    date: u["date"].as_str().unwrap_or("").trim().to_string(),
                    text: text.to_string(),
                })
            })
            .collect(),
        Err(PcError::NotAvailable(_)) => {
            notes.push("Recent system update history is currently available on Windows.".into());
            vec![]
        }
        Err(_) => vec![],
    };

    let errors = match pc.check(&Check::SystemErrors, stop) {
        Ok(v) => v["errors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| {
                let text = e["text"].as_str()?.trim();
                if text.is_empty() {
                    return None;
                }
                Some(RecentError {
                    date: e["date"].as_str().unwrap_or("").trim().to_string(),
                    source: e["from"].as_str().unwrap_or("System").trim().to_string(),
                    text: text.to_string(),
                })
            })
            .collect(),
        Err(PcError::NotAvailable(_)) => {
            notes.push("System error log reading is currently available on Windows.".into());
            vec![]
        }
        Err(_) => vec![],
    };

    let (crashes_30d, hardware_faults_30d, power_losses_30d) =
        match pc.check(&Check::HardwareErrors, stop) {
            Ok(v) => (
                v["crashes"].as_u64().unwrap_or(0),
                v["hardware_faults"].as_u64().unwrap_or(0),
                v["power_losses"].as_u64().unwrap_or(0),
            ),
            Err(_) => (0, 0, 0),
        };

    let problem_devices = match pc.check(&Check::ProblemDevices, stop) {
        Ok(v) => v["devices"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|d| ![22, 45].contains(&d["code"].as_u64().unwrap_or(0)))
            .map(|d| DeviceIssue {
                name: d["name"].as_str().unwrap_or("Unknown part").to_string(),
                kind: d["kind"].as_str().unwrap_or("").to_string(),
                code: d["code"].as_u64().unwrap_or(0),
            })
            .collect(),
        Err(_) => vec![],
    };

    let automend_changes = changes
        .iter()
        .take(20)
        .map(|c| RecentChange {
            id: c.id.clone(),
            case_id: c.case_id.clone(),
            time: c.time,
            title: c.card.title.clone(),
            before: c.card.before.clone(),
            after: c.card.after.clone(),
            state: c.state,
        })
        .collect();

    ActivityReport {
        checked_at: crate::now_ms(),
        pc_name,
        os,
        updates,
        errors,
        problem_devices,
        crashes_30d,
        hardware_faults_30d,
        power_losses_30d,
        automend_changes,
        notes,
    }
}

/// Builds a plain-English summary of a case with personal details removed, so
/// the user can safely copy or print it for a repair shop or helper.
pub fn case_summary_text(case: &Case, redactor: &Redactor) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "AutoMend case summary: {}",
        redactor.clean(&case.title)
    ));
    let status = match case.outcome {
        Some(Outcome::Solved) => "Solved",
        Some(Outcome::NotSolved) => "Not solved yet",
        None => "In progress",
    };
    lines.push(format!("Status: {status}"));
    lines.push(String::new());

    if !case.reported.is_empty() {
        lines.push("What was reported:".into());
        for r in &case.reported {
            lines.push(format!("- {}", redactor.clean(r)));
        }
        lines.push(String::new());
    }

    let checks: Vec<&str> = case
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Checked { label, ok: true } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    if !checks.is_empty() {
        lines.push(format!("Checks run ({}):", checks.len()));
        for c in checks {
            lines.push(format!("- {c}"));
        }
        lines.push(String::new());
    }

    let verdicts: Vec<String> = case
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Verdict { verdict, text } => {
                let tag = match verdict {
                    VerdictKind::Software => "Software problem",
                    VerdictKind::SimpleHardware => "Simple hardware problem",
                    VerdictKind::Workshop => "Needs a service center",
                    VerdictKind::Danger => "Safety warning",
                    VerdictKind::Unsure => "Note",
                };
                Some(format!("- {tag}: {}", redactor.clean(text)))
            }
            _ => None,
        })
        .collect();
    if !verdicts.is_empty() {
        lines.push("Findings:".into());
        lines.extend(verdicts);
        lines.push(String::new());
    }

    let changes: Vec<String> = case
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Applied {
                title,
                before,
                after,
                ..
            } => Some(format!(
                "- Changed: {} (from \"{}\" to \"{}\")",
                redactor.clean(title),
                redactor.clean(before),
                redactor.clean(after)
            )),
            Event::Undone { title } => Some(format!("- Undone: {}", redactor.clean(title))),
            _ => None,
        })
        .collect();
    if !changes.is_empty() {
        lines.push("Changes made:".into());
        lines.extend(changes);
        lines.push(String::new());
    }

    let guides: Vec<String> = case
        .events
        .iter()
        .filter_map(|e| match e {
            Event::Guide { text, steps, .. } => {
                let mut out = format!("- {}", redactor.clean(text));
                for s in steps {
                    out.push_str(&format!("\n  * {}", redactor.clean(s)));
                }
                Some(out)
            }
            _ => None,
        })
        .collect();
    if !guides.is_empty() {
        lines.push("Suggested steps:".into());
        lines.extend(guides);
        lines.push(String::new());
    }

    lines.push("Personal details such as user name, home folder, and email were removed before creating this summary.".into());
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{Fault, SimPc};

    #[test]
    fn checkup_healthy_practice_pc_has_no_attention_items() {
        let pc = SimPc::new(Fault::None);
        let mut seen = Vec::new();
        let report = run_checkup(&pc, &Stop::default(), |p| seen.push(p));
        assert!(!report.stopped);
        assert_eq!(report.pc_name, "HP Practice laptop");
        assert_eq!(report.os, "Windows 11");
        assert_eq!(report.memory_gb, Some(8));
        assert!(!seen.is_empty());
        assert!(
            report.items.iter().all(|i| i.status == HealthStatus::Good),
            "expected all Good on Fault::None, got {:?}",
            report.items
        );
    }

    #[test]
    fn checkup_catches_failing_drive_and_worn_battery_and_dead_proxy() {
        let drive_report = run_checkup(&SimPc::new(Fault::FailingDrive), &Stop::default(), |_| {});
        let disk = drive_report
            .items
            .iter()
            .find(|i| i.id == "disk-health")
            .unwrap();
        assert_eq!(disk.status, HealthStatus::Attention);
        assert!(disk.fix_prompt.is_some());

        let bat_report = run_checkup(&SimPc::new(Fault::WornBattery), &Stop::default(), |_| {});
        let bat = bat_report.items.iter().find(|i| i.id == "battery").unwrap();
        assert_eq!(bat.status, HealthStatus::Attention);
        assert!(bat.fix_prompt.is_some());

        let net_report = run_checkup(&SimPc::new(Fault::DeadProxy), &Stop::default(), |_| {});
        let net = net_report
            .items
            .iter()
            .find(|i| i.id == "internet")
            .unwrap();
        assert_eq!(net.status, HealthStatus::Attention);
        assert!(net.fix_prompt.is_some());
    }

    #[test]
    fn checkup_respects_stop_flag() {
        let pc = SimPc::new(Fault::None);
        let stop = Stop::default();
        stop.set();
        let report = run_checkup(&pc, &stop, |_| {});
        assert!(report.stopped);
        assert!(report.items.is_empty());
    }

    #[test]
    fn case_summary_removes_personal_details() {
        let mut case = Case::new("Alice's laptop C:\\Users\\Alice won't open alice@example.com");
        case.events.push(Event::Checked {
            label: "Testing the internet connection".into(),
            ok: true,
        });
        case.events.push(Event::Verdict {
            verdict: VerdictKind::Software,
            text: "A proxy setting is blocking websites for Alice.".into(),
        });
        let r = Redactor::new(vec![
            ("C:\\Users\\Alice".into(), "[home folder]"),
            ("Alice".into(), "[user]"),
        ]);
        let summary = case_summary_text(&case, &r);
        assert!(!summary.to_lowercase().contains("alice"), "{summary}");
        assert!(!summary.contains("example.com"), "{summary}");
        assert!(summary.contains("[email]"), "{summary}");
        assert!(summary.contains("Testing the internet connection"));
    }
}
