//! Tested playbooks for common problems. They need no AI, so they also work
//! when the internet is the thing that is broken.
//!
//! A playbook is a pure function from the case to the next step. To add an
//! area: extend [`Area`], list its checks, and write its causes in order.

use crate::action::{Action, Service, Setting, PLAN_BALANCED, PLAN_SAVER};
use crate::case::*;
use crate::engine::{Brain, Step};
use crate::pc::{Check, Stop};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Internet,
    Sound,
    Slow,
    Unknown,
}

/// Words that mean "stop using it now" come before everything else.
pub fn danger(text: &str) -> bool {
    let t = text.to_lowercase();
    [
        "smoke",
        "burning",
        "burnt smell",
        "swollen",
        "bulging",
        "spark",
        "caught fire",
        "spilled",
        "spilt",
        "liquid",
        "water on",
        "water inside",
        "electric shock",
    ]
    .iter()
    .any(|w| t.contains(w))
}

pub fn area(text: &str) -> Area {
    let t = text.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| t.contains(w));
    if has(&[
        "sound",
        "audio",
        "speaker",
        "headphone",
        "volume",
        "music",
        "can't hear",
        "cannot hear",
        "cant hear",
        "mute",
    ]) {
        Area::Sound
    } else if has(&[
        "internet", "wifi", "wi-fi", "network", "website", "browser", "web page", "webpage",
        "connect", "online",
    ]) {
        Area::Internet
    } else if has(&[
        "slow",
        "hang",
        "lag",
        "freez",
        "takes forever",
        "takes ages",
        "performance",
        "stuck",
    ]) {
        Area::Slow
    } else {
        Area::Unknown
    }
}

#[derive(Default)]
pub struct Playbook {
    /// Step that must follow the last one, such as the fix after its theory.
    queued: Vec<Step>,
}

struct Cause {
    id: &'static str,
    text: String,
    evidence: Vec<String>,
    verdict: VerdictKind,
    fix: Fix,
}

enum Fix {
    Change {
        action: Action,
        measure: Check,
    },
    Hands {
        steps: Vec<String>,
        open: Option<Place>,
    },
}

fn hands(steps: &[&str], open: Option<Place>) -> Fix {
    Fix::Hands {
        steps: steps.iter().map(|s| s.to_string()).collect(),
        open,
    }
}

fn set(setting: Setting, value: Value, measure: Check) -> Fix {
    Fix::Change {
        action: Action::Set { setting, value },
        measure,
    }
}

type Causes = fn(&Case) -> Vec<Cause>;

impl Brain for Playbook {
    fn next(&mut self, case: &mut Case, _stop: &Stop) -> Result<Step, String> {
        if let Some(s) = self.queued.pop() {
            return Ok(s);
        }
        if danger(&case.reported.join(" ")) && !case.theories.iter().any(|t| t.id == "danger") {
            return Ok(self.explain(Cause {
                id: "danger",
                text: "This can be dangerous.".into(),
                evidence: vec!["You described heat, smoke, liquid, swelling or a shock.".into()],
                verdict: VerdictKind::Danger,
                fix: hands(
                    &[
                        "Shut the PC down and unplug it from the wall now.",
                        "Don't charge it, press on it or open it.",
                        "Keep it away from anything that can burn.",
                        "Take it to an authorized service center and tell them what happened.",
                    ],
                    None,
                ),
            }));
        }
        // The newest message that names an area wins, so a follow-up can switch.
        let area = case
            .reported
            .iter()
            .rev()
            .map(|t| area(t))
            .find(|a| *a != Area::Unknown)
            .unwrap_or(Area::Unknown);
        let (checks, causes): (&[Check], Causes) = match area {
            Area::Internet => (&[Check::Internet, Check::Proxy, Check::Dns], internet),
            Area::Sound => (&[Check::Audio, Check::SpeakerTone { channel: 0 }], sound),
            Area::Slow => (
                &[Check::DiskHealth, Check::Performance, Check::StartupApps],
                slow,
            ),
            Area::Unknown => {
                return Ok(Step::Ask {
                    question: "Without an AI connected, I can fix internet, sound and slow-PC problems. Is it one of those? For anything else, connect an AI under Settings. A free local one works too.".into(),
                })
            }
        };
        for c in checks {
            if !case.has_tried(c) {
                // No point playing a tone into a muted or missing output.
                if matches!(c, Check::SpeakerTone { .. })
                    && !causes(case).iter().all(|x| tried(case, x.id))
                {
                    break;
                }
                return Ok(Step::Check { check: c.clone() });
            }
        }
        for cause in causes(case) {
            if !tried(case, cause.id) {
                return Ok(self.explain(cause));
            }
        }
        Ok(Step::GiveUp {
            text: match area {
                Area::Internet => "I couldn't find the cause with the checks I have for the internet. The remaining ones are the router, your provider or the network hardware. Try another device on the same connection. If that fails too, call your provider.",
                Area::Sound => "I've ruled out the sound causes I can test. Try another speaker or headphone. If that is silent too, the sound hardware may be faulty and a service center should check it.",
                _ => "I've ruled out the causes I can test. If the PC is still slow after a restart, a service center can test the drive and memory.",
            }
            .into(),
        })
    }

    fn observe(&mut self, result: Value) {
        // A refused fix must not leave the case hanging on it.
        if result.get("error").is_some() {
            self.queued.retain(|s| !matches!(s, Step::Propose { .. }));
        }
    }

    fn user(&mut self, _text: &str) {}
}

fn tried(case: &Case, id: &str) -> bool {
    case.theory(id).is_some()
}

impl Playbook {
    /// Theory first, then the verdict, then one fix.
    fn explain(&mut self, c: Cause) -> Step {
        let fix = match c.fix {
            Fix::Change { action, measure } => Step::Propose {
                action,
                why: c.text.clone(),
                workaround: false,
                measure: Some(measure),
            },
            Fix::Hands { steps, open } => Step::Guide {
                text: "Please try this:".into(),
                steps,
                open,
            },
        };
        self.queued = vec![
            fix,
            Step::Verdict {
                verdict: c.verdict,
                text: match c.verdict {
                    VerdictKind::Software => "This looks like a software problem that can be fixed here.",
                    VerdictKind::SimpleHardware => "This looks like something simple you can do by hand, without opening the PC.",
                    VerdictKind::Workshop => "This looks like a hardware problem that needs a service center.",
                    VerdictKind::Danger => "Stop using this PC for now.",
                    VerdictKind::Unsure => "I can't tell yet whether this is software or hardware.",
                }
                .into(),
            },
        ];
        Step::Theory {
            theory: Theory {
                id: c.id.into(),
                text: c.text,
                evidence_for: c.evidence,
                evidence_against: vec![],
                state: TheoryState::Likely,
            },
        }
    }
}

fn is(v: Option<&Value>, key: &str, want: bool) -> bool {
    v.and_then(|v| v[key].as_bool()) == Some(want)
}

fn internet(case: &Case) -> Vec<Cause> {
    let net = case.reading(&Check::Internet);
    let proxy = case.reading(&Check::Proxy);
    let dns = case.reading(&Check::Dns);
    let mut out = vec![];
    let adapters = dns
        .and_then(|d| d["adapters"].as_array())
        .cloned()
        .unwrap_or_default();
    let connected = adapters.iter().find(|a| a["connected"] == true);

    if is(dns, "wifi_service_running", false) {
        out.push(Cause {
            id: "wifi-service",
            text: "The Windows Wi-Fi service is stopped, so Wi-Fi can't work.".into(),
            evidence: vec!["The Wi-Fi service is not running.".into()],
            verdict: VerdictKind::Software,
            fix: set(
                Setting::ServiceRunning {
                    service: Service::Wifi,
                },
                json!(true),
                Check::Internet,
            ),
        });
    }
    if !adapters.is_empty() && connected.is_none() {
        out.push(Cause {
            id: "not-connected",
            text: "Your PC is not connected to any network.".into(),
            evidence: vec!["No network adapter has a connection.".into()],
            verdict: VerdictKind::SimpleHardware,
            fix: hands(
                &[
                    "Check that airplane mode is off.",
                    "Pick your Wi-Fi name and connect, or plug the network cable in firmly at both ends.",
                    "If the Wi-Fi name is missing, unplug the router, wait 30 seconds and plug it back in.",
                ],
                Some(Place::Network),
            ),
        });
    }
    if is(proxy, "enabled", true) && is(proxy, "server_answers", false) {
        out.push(Cause {
            id: "dead-proxy",
            text: "Your PC sends web traffic through a proxy that doesn't answer.".into(),
            evidence: vec![
                "A manual proxy is switched on.".into(),
                "The proxy server did not answer when I tried it.".into(),
            ],
            verdict: VerdictKind::Software,
            fix: set(Setting::SystemProxy, json!(false), Check::Internet),
        });
    }
    if is(net, "reaches_internet", true) && is(net, "finds_names", false) {
        let evidence = vec![
            "The internet itself is reachable.".into(),
            "Looking up website names fails.".to_string(),
        ];
        out.push(Cause {
            id: "dns-cache",
            text: "The saved list of website addresses may be damaged.".into(),
            evidence: evidence.clone(),
            verdict: VerdictKind::Software,
            fix: Fix::Change {
                action: Action::ClearDnsCache,
                measure: Check::Internet,
            },
        });
        if let Some(a) = connected {
            let setting = Setting::DnsServers {
                adapter: a["name"].as_str().unwrap_or("").into(),
            };
            if a["dns"].as_array().is_some_and(|d| !d.is_empty()) {
                out.push(Cause {
                    id: "custom-dns",
                    text: "Your PC uses a fixed address-lookup (DNS) server that isn't answering."
                        .into(),
                    evidence: [evidence.clone(), vec!["A fixed DNS server is set.".into()]]
                        .concat(),
                    verdict: VerdictKind::Software,
                    fix: set(setting.clone(), json!([]), Check::Internet),
                });
            }
            out.push(Cause {
                id: "router-dns",
                text: "The address lookup (DNS) from your router or provider isn't answering."
                    .into(),
                evidence,
                verdict: VerdictKind::Software,
                fix: set(setting, json!(["1.1.1.1", "1.0.0.1"]), Check::Internet),
            });
        }
    }
    if is(net, "reaches_internet", false) && connected.is_some() {
        out.push(Cause {
            id: "router",
            text: "Your PC is connected to the network, but the network has no internet.".into(),
            evidence: vec![
                "Your network adapter is connected.".into(),
                "Nothing outside your network answers.".into(),
            ],
            verdict: VerdictKind::SimpleHardware,
            fix: hands(
                &[
                    "Unplug the router (and modem, if separate) from power.",
                    "Wait 30 seconds, plug it back in and wait 2 minutes.",
                    "Check whether your phone works on the same Wi-Fi. If not, call your internet provider.",
                ],
                None,
            ),
        });
    }
    if is(net, "apps_can_browse", true) {
        out.push(Cause {
            id: "one-site",
            text: "Your internet connection works, so the problem is probably one website or app.".into(),
            evidence: vec!["Your PC reached the internet, found website names and opened a page.".into()],
            verdict: VerdictKind::Software,
            fix: hands(
                &[
                    "Open the same website on your phone using mobile data. If it fails there too, the website is down.",
                    "If only your PC fails, open the site in a private browser window.",
                    "If the private window works, clear the browser's saved data for that site.",
                ],
                None,
            ),
        });
    }
    out
}

fn sound(case: &Case) -> Vec<Cause> {
    let audio = case.reading(&Check::Audio);
    let tone = case.reading(&Check::SpeakerTone { channel: 0 });
    let mut out = vec![];
    if is(audio, "service_running", false) {
        out.push(Cause {
            id: "sound-service",
            text: "The Windows sound service is stopped.".into(),
            evidence: vec!["The sound service is not running.".into()],
            verdict: VerdictKind::Software,
            fix: set(
                Setting::ServiceRunning {
                    service: Service::Audio,
                },
                json!(true),
                Check::Audio,
            ),
        });
    }
    if is(audio, "has_output", false) && is(audio, "service_running", true) {
        out.push(Cause {
            id: "no-output",
            text: "Windows doesn't see any speaker or headphone.".into(),
            evidence: vec!["No sound output device was found.".into()],
            verdict: VerdictKind::SimpleHardware,
            fix: hands(
                &[
                    "Unplug the speaker or headphone and plug it back in firmly.",
                    "Try another port. For Bluetooth, turn the device off and on, then connect it again.",
                    "If nothing appears, restart the PC once.",
                ],
                Some(Place::Sound),
            ),
        });
    }
    if is(audio, "muted", true) {
        out.push(Cause {
            id: "muted",
            text: "The sound is muted.".into(),
            evidence: vec!["The current sound output is muted.".into()],
            verdict: VerdictKind::Software,
            fix: set(Setting::OutputMuted, json!(false), Check::Audio),
        });
    }
    if let Some(v) = audio.and_then(|a| a["volume"].as_u64()).filter(|v| *v < 10) {
        out.push(Cause {
            id: "low-volume",
            text: "The volume is turned almost all the way down.".into(),
            evidence: vec![format!("The volume is at {v}%.")],
            verdict: VerdictKind::Software,
            fix: set(Setting::OutputVolume, json!(40), Check::Audio),
        });
    }
    let level = tone.and_then(|t| t["channels"][0]["level"].as_f64());
    if level.is_some_and(|l| l < 0.001) {
        out.push(Cause {
            id: "sound-stuck",
            text: "Windows accepts the sound but nothing reaches the output, so the sound service may be stuck.".into(),
            evidence: vec!["I played a test tone and measured no level at the output.".into()],
            verdict: VerdictKind::Software,
            fix: Fix::Change {
                action: Action::RestartService { service: Service::Audio },
                measure: Check::SpeakerTone { channel: 0 },
            },
        });
    }
    if level.is_some_and(|l| l >= 0.001) {
        let name = audio
            .and_then(|a| a["device"].as_str())
            .unwrap_or("the selected output")
            .to_string();
        out.push(Cause {
            id: "wrong-output",
            text: format!("Sound is leaving Windows through \"{name}\". If you hear nothing, that may be the wrong device, or its cable or power is the problem."),
            evidence: vec!["My test tone was measured at the output.".into()],
            verdict: VerdictKind::SimpleHardware,
            fix: hands(
                &[
                    "Check that the speaker is switched on and its own volume is up.",
                    "Unplug its cable and plug it back in firmly.",
                    "Open the sound settings and choose the speaker or headphone you want to use.",
                ],
                Some(Place::Sound),
            ),
        });
    }
    out
}

fn slow(case: &Case) -> Vec<Cause> {
    let perf = case.reading(&Check::Performance);
    let disks = case.reading(&Check::DiskHealth);
    let startup = case.reading(&Check::StartupApps);
    let mut out = vec![];
    let bad = disks
        .and_then(|d| d["drives"].as_array())
        .into_iter()
        .flatten()
        .find(|d| matches!(d["health"].as_str(), Some("Warning" | "Unhealthy")));
    if let Some(d) = bad {
        out.push(Cause {
            id: "failing-drive",
            text: format!("Your drive \"{}\" reports that it is failing.", d["name"].as_str().unwrap_or("")),
            evidence: vec![format!("Windows rates its health as {}.", d["health"].as_str().unwrap_or(""))],
            verdict: VerdictKind::Workshop,
            fix: hands(
                &[
                    "Copy your important files to another drive or cloud storage now, before anything else.",
                    "Avoid big downloads or cleanups on this drive.",
                    "Ask a service center to replace the drive.",
                ],
                None,
            ),
        });
    }
    let free = perf.and_then(|p| p["system_drive_free_percent"].as_u64());
    if let Some(f) = free.filter(|f| *f < 10) {
        out.push(Cause {
            id: "disk-full",
            text: "Your main drive is almost full, which slows everything down.".into(),
            evidence: vec![format!("Only {f}% of the main drive is free.")],
            verdict: VerdictKind::Software,
            fix: hands(
                &[
                    "Open the storage settings and choose Temporary files.",
                    "Read the list before you delete. Leave Downloads unticked unless you're sure.",
                    "Uninstall large apps or games you no longer use.",
                ],
                Some(Place::Storage),
            ),
        });
    }
    if perf.is_some_and(|p| p["power_plan"] == PLAN_SAVER) {
        out.push(Cause {
            id: "power-saver",
            text: "Your PC is in power saver mode, which limits its speed.".into(),
            evidence: vec!["The power saver plan is active.".into()],
            verdict: VerdictKind::Software,
            fix: set(Setting::PowerPlan, json!(PLAN_BALANCED), Check::Performance),
        });
    }
    let top = |key: &str| -> String {
        perf.and_then(|p| p[key].as_array())
            .into_iter()
            .flatten()
            .take(3)
            .filter_map(|a| a["name"].as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    if let Some(m) = perf
        .and_then(|p| p["memory_percent"].as_u64())
        .filter(|m| *m >= 85)
    {
        out.push(Cause {
            id: "memory-full",
            text: "Your PC is running out of memory.".into(),
            evidence: vec![
                format!("{m}% of memory is in use."),
                format!("Biggest users: {}.", top("top_memory")),
            ],
            verdict: VerdictKind::Software,
            fix: hands(
                &[
                    "Save your work, then close the apps listed above that you don't need.",
                    "Close browser tabs you are not using.",
                    "If this happens every day, more memory may help.",
                ],
                None,
            ),
        });
    }
    if let Some(c) = perf
        .and_then(|p| p["cpu_percent"].as_u64())
        .filter(|c| *c >= 80)
    {
        out.push(Cause {
            id: "cpu-busy",
            text: "An app is keeping the processor busy.".into(),
            evidence: vec![
                format!("The processor is {c}% busy."),
                format!("Busiest: {}.", top("top_cpu")),
            ],
            verdict: VerdictKind::Software,
            fix: hands(
                &[
                    "Save your work, then close and reopen the busiest app listed above.",
                    "If it is Windows Update or a virus scan, let it finish.",
                ],
                None,
            ),
        });
    }
    // Only apps that are safe to leave closed at sign-in.
    const HEAVY: [&str; 10] = [
        "teams",
        "spotify",
        "steam",
        "discord",
        "epicgames",
        "skype",
        "zoom",
        "slack",
        "adobe",
        "opera",
    ];
    for a in startup
        .and_then(|s| s["apps"].as_array())
        .into_iter()
        .flatten()
    {
        let name = a["name"].as_str().unwrap_or("");
        if a["enabled"] == true && HEAVY.iter().any(|h| name.to_lowercase().contains(h)) {
            out.push(Cause {
                id: "startup-app",
                text: format!("{name} opens every time you sign in and slows the start."),
                evidence: vec![format!("{name} is set to open at sign-in.")],
                verdict: VerdictKind::Software,
                fix: set(
                    Setting::StartupApp { name: name.into() },
                    json!(false),
                    Check::StartupApps,
                ),
            });
            break;
        }
    }
    if let Some(d) = perf
        .and_then(|p| p["uptime_days"].as_u64())
        .filter(|d| *d >= 7)
    {
        out.push(Cause {
            id: "long-uptime",
            text: "Your PC hasn't been restarted for a long time.".into(),
            evidence: vec![format!("It has been on for {d} days.")],
            verdict: VerdictKind::Software,
            fix: hands(&["Save your work.", "Choose Restart, not Shut down."], None),
        });
    }
    out
}
