//! Tested playbooks for common problems. They need no AI, so they also work
//! when the internet is the thing that is broken.
//!
//! A playbook is a pure function from the case to the next step. To add an
//! area: extend [`Area`], list its checks, and write its causes in order.

use crate::action::{Action, Service, Setting, PLAN_BALANCED, PLAN_SAVER};
use crate::case::*;
use crate::engine::{Brain, Step};
use crate::pc::{Check, Stop};
use crate::service::Part;
use crate::{here, OS};
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Internet,
    Sound,
    Slow,
    Battery,
    Heat,
    Crash,
    AppCrash,
    Screen,
    Storage,
    Printer,
    Bluetooth,
    Camera,
    Updates,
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
    if has(&["printer", "printing", "print "]) || t.ends_with("print") {
        Area::Printer
    } else if has(&["camera", "webcam", "web cam", "video call"]) {
        Area::Camera
    } else if has(&[
        "windows update",
        "system update",
        "software update",
        "updates fail",
        "update fail",
        "update stuck",
        "updates stuck",
        "can't update",
        "cannot update",
        "won't update",
        "update error",
    ]) {
        Area::Updates
    } else if t.contains("bluetooth") {
        Area::Bluetooth
    } else if has(&["battery", "charging", "charge", "charger", "drains"]) {
        Area::Battery
    } else if has(&[
        "app crash",
        "app keeps crashing",
        "apps keep crashing",
        "program crash",
        "keeps closing",
        "app freeze",
        "app freezes",
        "stopped responding",
        "not responding",
    ]) {
        Area::AppCrash
    } else if has(&[
        "blue screen",
        "bluescreen",
        "crash",
        "restarts",
        "restarting",
        "turns off",
        "shuts down",
        "switches off",
        "reboot",
    ]) {
        Area::Crash
    } else if has(&[
        "overheat",
        "too hot",
        "very hot",
        " heat",
        "fan is",
        "fan noise",
        "loud fan",
    ]) {
        Area::Heat
    } else if has(&[
        "flicker",
        "lines on",
        "black screen",
        "blank screen",
        "display",
        "screen",
        "monitor",
    ]) {
        Area::Screen
    } else if has(&[
        "storage",
        "disk full",
        "disk is full",
        "drive is full",
        "disk space",
        "low space",
        "out of space",
        "no space",
    ]) {
        Area::Storage
    } else if has(&[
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

/// Damage that anyone can see. Nothing on the PC has to be measured for it.
/// "Broken" is left out, because people also say it about software.
fn visible_damage(text: &str) -> Option<Part> {
    let t = text.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| t.contains(w));
    let harm = has(&[
        "crack", "shatter", "snapped", "came off", "come off", "fell off", "bent",
    ]);
    if !harm {
        return None;
    }
    if has(&["hinge", " lid"]) {
        Some(Part::Hinge)
    } else if has(&[
        "charging port",
        "charger port",
        "power port",
        "charging socket",
    ]) {
        Some(Part::ChargingPort)
    } else if has(&["screen", "display"]) {
        Some(Part::Screen)
    } else if has(&["keyboard", " key ", " keys "]) {
        Some(Part::Keyboard)
    } else {
        None
    }
}

const OTHER_SCREEN: &str = "One test tells a faulty screen from a faulty PC. Connect the PC to a TV or another monitor with a cable. Is the picture good there? Please answer yes or no. If you can't try it, say \"can't\".";

/// The user's answer to the other-screen test: `None` until it was asked.
fn other_screen(case: &Case) -> Option<Option<bool>> {
    let at = case
        .events
        .iter()
        .rposition(|e| matches!(e, Event::Say { text } if text == OTHER_SCREEN))?;
    let words = case.events[at..].iter().find_map(|e| match e {
        Event::User { text } => Some(text.to_lowercase()),
        _ => None,
    })?;
    let first = words
        .split(|c: char| !c.is_alphabetic())
        .find(|w| !w.is_empty())
        .unwrap_or("");
    Some(match first {
        "yes" | "yeah" | "yep" | "good" => Some(true),
        "no" | "nope" | "not" => Some(false),
        _ => None,
    })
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

/// The part behind a cause that needs a workshop.
fn part_of(cause: &str) -> Option<Part> {
    Some(match cause {
        "failing-drive" => Part::Drive,
        "worn-battery" => Part::Battery,
        "screen-panel" | "damage-screen" => Part::Screen,
        "blocked-fan" => Part::Fan,
        "damage-hinge" => Part::Hinge,
        "damage-port" => Part::ChargingPort,
        "damage-keyboard" => Part::Keyboard,
        _ => return None,
    })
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
        if let Some(part) = case.reported.iter().rev().find_map(|t| visible_damage(t)) {
            let id = match part {
                Part::Hinge => "damage-hinge",
                Part::ChargingPort => "damage-port",
                Part::Keyboard => "damage-keyboard",
                _ => "damage-screen",
            };
            if !tried(case, id) {
                return Ok(self.explain(Cause {
                    id,
                    text: format!("The {} is damaged.", part.plain()),
                    evidence: vec!["You can see the damage yourself.".into()],
                    verdict: VerdictKind::Workshop,
                    fix: hands(
                        &[
                            "Copy your important files to another drive or cloud storage while the PC still works.",
                            "Don't press on the damaged part or force it.",
                            "Ask for a written price before you agree to the repair.",
                        ],
                        None,
                    ),
                }));
            }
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
            Area::Battery => (&[Check::Battery, Check::Performance], battery),
            Area::Heat => (&[Check::Performance, Check::HardwareErrors], heat),
            Area::Crash => (
                &[
                    Check::HardwareErrors,
                    Check::DiskHealth,
                    Check::ProblemDevices,
                    Check::RecentUpdates,
                ],
                crash,
            ),
            Area::AppCrash => (
                &[
                    Check::DiskHealth,
                    Check::Performance,
                    Check::HardwareErrors,
                    Check::SystemErrors,
                ],
                app_crash,
            ),
            Area::Screen => (&[Check::ProblemDevices], screen),
            Area::Storage => (&[Check::DiskHealth, Check::Performance], storage),
            Area::Printer => (&[Check::Printers], printer),
            Area::Bluetooth => (&[Check::Bluetooth], bluetooth),
            Area::Camera => (&[Check::ProblemDevices], camera),
            Area::Updates => (
                &[
                    Check::Internet,
                    Check::Performance,
                    Check::RecentUpdates,
                    Check::SystemErrors,
                ],
                updates,
            ),
            Area::Unknown if case.reported.iter().any(|t| visible_damage(t).is_some()) => {
                return Ok(Step::GiveUp {
                    text: "Only a person looking at the damage can say more. A service center can tell you if it is worth repairing.".into(),
                })
            }
            Area::Unknown
                if case
                    .reported
                    .last()
                    .is_some_and(|t| t.to_lowercase().contains("upgrad")) =>
            {
                return Ok(Step::Ask {
                    question: "For new parts, open Upgrades on the left. It checks what fits your PC and your budget. If something isn't working, tell me what happens.".into(),
                })
            }
            Area::Unknown => {
                return Ok(Step::Ask {
                    question: "Without an AI connected, I know problems with internet, sound, speed, battery, heat, crashes, app crashes, screen, storage, printers, Bluetooth, camera and updates. Which one is closest? For anything else, connect an AI under Settings. A free local one works too.".into(),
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
        if area == Area::Screen && other_screen(case).is_none() {
            return Ok(Step::Ask {
                question: OTHER_SCREEN.into(),
            });
        }
        Ok(Step::GiveUp {
            text: match area {
                Area::Internet => "I couldn't find the cause with the checks I have for the internet. The remaining ones are the router, your provider or the network hardware. Try another device on the same connection. If that fails too, call your provider.",
                Area::Sound => "I've ruled out the sound causes I can test. Try another speaker or headphone. If that is silent too, the sound hardware may be faulty and a service center should check it.",
                Area::Battery => "I didn't find a battery fault that I can measure. If the battery still runs down fast or won't charge, ask a service center to test the charger and the charging port.",
                Area::Heat | Area::Crash => "I've ruled out the causes I can test. A service center can test the cooling, memory and power supply. Tell them when it happens and what you were doing.",
                Area::AppCrash => "I didn't find a computer-wide hardware fault behind this app crash. Updating or reinstalling that specific app usually solves it.",
                Area::Screen => "I can't tell which part is at fault from here. A service center can test the screen, its cable and the graphics part.",
                Area::Storage => "Your main drive has enough free space, and I found no fault on it.",
                Area::Printer => "I've ruled out the printer causes I can test. Try printing from another PC or phone. If that fails too, the printer itself needs service.",
                Area::Bluetooth => "I've ruled out the Bluetooth causes I can test. Try the device with a phone. If it fails there too, the device itself is faulty.",
                Area::Camera => "I've ruled out the camera software checks I can run. If the camera still shows black after a restart, a small USB webcam is an easy, low-cost backup, or a service center can check the camera cable.",
                Area::Updates => "I've checked internet and free space for updates. If updates still fail after a full restart, opening System Updates and retrying later usually clears temporary server errors.",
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
                text: match c.verdict {
                    VerdictKind::Workshop => "Until the repair:",
                    VerdictKind::Danger => "Please do this:",
                    _ => "Please try this:",
                }
                .into(),
                steps,
                open,
            },
        };
        self.queued = vec![
            fix,
            Step::Verdict {
                verdict: c.verdict,
                part: part_of(c.id),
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
            text: "The Wi-Fi service is stopped, so Wi-Fi can't work.".into(),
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
            // A Mac keeps a proxy for each network.
            fix: match proxy.and_then(|p| p["adapter"].as_str()) {
                Some(a) => set(
                    Setting::NetworkProxy { adapter: a.into() },
                    json!([]),
                    Check::Internet,
                ),
                None => set(Setting::SystemProxy, json!(false), Check::Internet),
            },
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
            text: "The sound service is stopped.".into(),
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
            text: format!("{OS} doesn't see any speaker or headphone."),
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
            text: "The PC accepts the sound but nothing reaches the output, so the sound service may be stuck.".into(),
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
            text: format!("Sound is leaving the PC through \"{name}\". If you hear nothing, that may be the wrong device, or its cable or power is the problem."),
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
            evidence: vec![format!("{OS} rates its health as {}.", d["health"].as_str().unwrap_or(""))],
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
                    "If it is a system update or a virus scan, let it finish.",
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

fn battery(case: &Case) -> Vec<Cause> {
    let b = case.reading(&Check::Battery);
    let mut out = vec![];
    if is(b, "present", false) {
        return out;
    }
    let charge = b.and_then(|b| b["charge_percent"].as_u64());
    if is(b, "plugged_in", true) && is(b, "charging", false) && charge.is_some_and(|c| c < 60) {
        out.push(Cause {
            id: "not-charging",
            text: "The charger is connected, but the battery isn't filling up.".into(),
            evidence: vec![format!(
                "The battery is at {}% and is not charging.",
                charge.unwrap_or(0)
            )],
            verdict: VerdictKind::SimpleHardware,
            fix: hands(
                &[
                    "Use the charger that came with this PC. A phone charger is often too weak.",
                    "Plug it straight into the wall, not through an extension board.",
                    "Shut the PC down, unplug the charger, wait one minute, then connect it again.",
                    "If the plug or port feels very hot or loose, stop using it.",
                ],
                None,
            ),
        });
    }
    // Wear is normal. Only a battery that lost a good third of its capacity
    // explains a clearly shorter run time.
    if let Some(h) = b
        .and_then(|b| b["health_percent"].as_u64())
        .filter(|h| *h < 65)
    {
        out.push(Cause {
            id: "worn-battery",
            text: "Your battery is worn out, so it runs down quickly.".into(),
            evidence: vec![format!(
                "Fully charged, it now holds {h}% of what it held when new."
            )],
            verdict: VerdictKind::Workshop,
            fix: hands(
                &[
                    "You can keep using the PC with the charger connected.",
                    "If the case bulges or the touchpad lifts, switch the PC off and stop using it.",
                    "Ask for an original battery and a written price before you agree.",
                ],
                None,
            ),
        });
    }
    out.extend(
        slow(case)
            .into_iter()
            .filter(|c| c.id == "cpu-busy")
            .map(|c| Cause {
                text: "An app is working hard and uses up the battery.".into(),
                ..c
            }),
    );
    out.push(Cause {
        id: "battery-use",
        text: "Something you use may be draining the battery.".into(),
        evidence: vec![match b.and_then(|b| b["health_percent"].as_u64()) {
            Some(h) => format!(
                "The battery itself is in fair shape. It holds {h}% of what it held when new."
            ),
            None => "The PC doesn't say how worn the battery is.".into(),
        }],
        verdict: VerdictKind::Unsure,
        fix: hands(
            &[
                "Open the battery settings and look at which apps used the most.",
                "Close or remove the ones at the top that you don't need.",
                "Lower the screen brightness. It is often the biggest user.",
            ],
            Some(Place::Battery),
        ),
    });
    out
}

fn heat(case: &Case) -> Vec<Cause> {
    let mut out: Vec<_> = slow(case)
        .into_iter()
        .filter(|c| c.id == "cpu-busy")
        .collect();
    out.push(Cause {
        id: "blocked-air",
        text: "The PC may not get enough air.".into(),
        evidence: vec!["Blocked vents are the most common reason for heat and a loud fan.".into()],
        verdict: VerdictKind::SimpleHardware,
        fix: hands(
            &[
                "Put the PC on a hard, flat table. Beds, sofas and laps block the vents.",
                "Shut it down, then wipe dust off the vents with a dry, soft brush.",
                "Keep it out of the sun and use it for 15 minutes to compare.",
            ],
            None,
        ),
    });
    if tried(case, "blocked-air") {
        out.push(Cause {
            id: "blocked-fan",
            text: "Dust inside, old cooling paste or a weak fan may keep the heat in.".into(),
            evidence: vec!["It still gets hot with free vents.".into()],
            verdict: VerdictKind::Workshop,
            fix: hands(
                &[
                    "Ask for a cleaning and new cooling paste first. That is much cheaper than new parts.",
                    "Until then, avoid games and video editing.",
                ],
                None,
            ),
        });
    }
    out
}

fn crash(case: &Case) -> Vec<Cause> {
    let faults = case.reading(&Check::HardwareErrors);
    let count = |k: &str| faults.and_then(|f| f[k].as_u64()).unwrap_or(0);
    let mut out: Vec<_> = slow(case)
        .into_iter()
        .filter(|c| c.id == "failing-drive")
        .collect();
    if count("hardware_faults") >= 2 {
        out.push(Cause {
            id: "hardware-fault",
            text: "A part inside the PC keeps failing, and that stops the PC.".into(),
            evidence: vec![format!(
                "The hardware itself reported {} serious faults in the last 30 days.",
                count("hardware_faults")
            )],
            verdict: VerdictKind::Workshop,
            fix: hands(
                &[
                    "Copy your important files to another drive or cloud storage now.",
                    "Tell the service center: \"Windows logged fatal hardware errors (WHEA)\".",
                    "Ask them to find the part first and give you a written price.",
                ],
                None,
            ),
        });
    }
    if let Some(d) = case
        .reading(&Check::ProblemDevices)
        .and_then(|d| d["devices"].as_array())
        // 22 means the user switched it off. 28 means no driver, which can't crash.
        .and_then(|d| {
            d.iter()
                .find(|d| ![22, 28, 45].contains(&d["code"].as_u64().unwrap_or(0)))
        })
    {
        out.push(device_problem(d));
    }
    // The other systems look after drivers by themselves.
    if case
        .reading(&Check::RecentUpdates)
        .is_some_and(|u| u["updates"].as_array().is_some_and(|u| !u.is_empty()))
        || count("crashes") > 0
    {
        out.push(Cause {
            id: "update-drivers",
            text: "A driver or a recent update may be making the PC crash.".into(),
            evidence: vec![match count("crashes") {
                0 => "The system installed updates recently.".into(),
                n => format!("Windows recorded {n} crashes in the last 30 days and no serious hardware fault."),
            }],
            verdict: VerdictKind::Unsure,
            fix: hands(
                &[
                    "Open Windows Update and install everything that is waiting.",
                    "Then open Advanced options and Optional updates, and install the driver updates.",
                    "Restart, and use the PC as usual for a day.",
                ],
                Some(Place::Updates),
            ),
        });
    }
    out.push(Cause {
        id: "memory-test",
        text: format!(
            "The memory could be faulty. {}",
            here(
                "Windows has its own test for that.",
                "A Mac has its own hardware test.",
                "It can be tested before the system starts.",
            )
        ),
        evidence: vec!["Faulty memory causes crashes at random moments.".into()],
        verdict: VerdictKind::Unsure,
        fix: hands(
            &[
                "Save your work. The test needs a restart and takes about 20 minutes.",
                here(
                    "Open Start, type \"Windows Memory Diagnostic\" and choose Restart now.",
                    "Shut the Mac down. On newer Macs, hold the power button until the start options appear, then press Command and D. On older Intel Macs, switch on and hold D.",
                    "Restart and choose \"Memory test\" in the start menu, if it is there. If it is missing, a service center can run the test.",
                ),
                "If it finds problems, write down the message and show it to a service center.",
            ],
            None,
        ),
    });
    out
}

fn device_problem(d: &Value) -> Cause {
    let name = d["name"].as_str().filter(|n| !n.is_empty());
    Cause {
        id: "device-problem",
        text: format!(
            "Windows has a problem with this part: {}.",
            name.unwrap_or("unknown device")
        ),
        evidence: vec![format!("Windows reports code {} for it.", d["code"])],
        verdict: VerdictKind::Unsure,
        fix: hands(
            &[
                "Restart the PC. This alone often clears it.",
                "Open Windows Update, then Advanced options and Optional updates, and install the drivers listed there.",
                "If you can unplug the device, unplug it, wait ten seconds and connect it again.",
            ],
            Some(Place::Updates),
        ),
    }
}

fn screen(case: &Case) -> Vec<Cause> {
    let mut out = vec![];
    if let Some(d) = case
        .reading(&Check::ProblemDevices)
        .and_then(|d| d["devices"].as_array())
        .and_then(|d| d.iter().find(|d| d["kind"] == "Display"))
    {
        out.push(device_problem(d));
    }
    out.push(Cause {
        id: "display-reset",
        text: "The part of the system that draws the picture may be stuck.".into(),
        evidence: vec!["This is the most harmless cause, so it is worth trying first.".into()],
        verdict: VerdictKind::Unsure,
        fix: hands(
            &[
                here(
                    "Hold the Windows key, Ctrl and Shift together and press B. The screen blinks once.",
                    "Lock the screen with Control, Command and Q, wait ten seconds and unlock it.",
                    "Lock the screen, wait ten seconds and unlock it.",
                ),
                "If you use a separate monitor, push its cable in firmly at both ends.",
                "Restart the PC.",
            ],
            None,
        ),
    });
    if other_screen(case) == Some(Some(true)) {
        out.push(Cause {
            id: "screen-panel",
            text:
                "The screen or its cable is faulty. The rest of the PC draws the picture correctly."
                    .into(),
            evidence: vec!["You said the picture is good on another screen.".into()],
            verdict: VerdictKind::Workshop,
            fix: hands(
                &[
                    "Until the repair, you can use the PC with the other screen.",
                    "Ask them to check the screen cable first. It is cheaper than a new screen.",
                ],
                None,
            ),
        });
    }
    if other_screen(case) == Some(Some(false)) {
        out.push(Cause {
            id: "graphics-part",
            text: "The graphics part of the PC may be faulty.".into(),
            evidence: vec![
                "You said the picture is bad on another screen too.".into(),
                "Resetting the display did not help.".into(),
            ],
            verdict: VerdictKind::Workshop,
            fix: hands(
                &[
                    "Copy your important files to another drive or cloud storage now.",
                    "Tell the service center that the fault also shows on another screen.",
                ],
                None,
            ),
        });
    }
    out
}

fn storage(case: &Case) -> Vec<Cause> {
    slow(case)
        .into_iter()
        .filter(|c| ["failing-drive", "disk-full"].contains(&c.id))
        .map(|c| match c.id {
            "disk-full" => Cause {
                text: "Your main drive is almost full.".into(),
                ..c
            },
            _ => c,
        })
        .collect()
}

fn printer(case: &Case) -> Vec<Cause> {
    let p = case.reading(&Check::Printers);
    let mut out = vec![];
    if is(p, "service_running", false) {
        out.push(Cause {
            id: "print-service",
            text: "The part of the system that handles printing is stopped.".into(),
            evidence: vec!["The printing service is not running.".into()],
            verdict: VerdictKind::Software,
            fix: set(
                Setting::ServiceRunning {
                    service: Service::Printing,
                },
                json!(true),
                Check::Printers,
            ),
        });
        return out;
    }
    let list = p
        .and_then(|p| p["printers"].as_array())
        .cloned()
        .unwrap_or_default();
    if p.is_some() && list.is_empty() {
        out.push(Cause {
            id: "no-printer",
            text: format!("{OS} doesn't know any printer."),
            evidence: vec!["The list of printers is empty.".into()],
            verdict: VerdictKind::Software,
            fix: hands(
                &[
                    "Switch the printer on and connect its cable, or put it on the same Wi-Fi as this PC.",
                    "Open the printer settings and choose Add device.",
                ],
                Some(Place::Printers),
            ),
        });
        return out;
    }
    if let Some(x) = list.iter().find(|x| x["waiting"].as_u64().unwrap_or(0) > 0) {
        out.push(Cause {
            id: "stuck-prints",
            text: "Documents are stuck in the print queue.".into(),
            evidence: vec![format!(
                "{} documents are waiting for {}.",
                x["waiting"],
                x["name"].as_str().unwrap_or("the printer")
            )],
            verdict: VerdictKind::Software,
            fix: Fix::Change {
                action: Action::RestartService {
                    service: Service::Printing,
                },
                measure: Check::Printers,
            },
        });
    }
    out.push(Cause {
        id: "printer-basics",
        text: "The PC may not reach the printer.".into(),
        evidence: vec!["Printing works on this PC's side.".into()],
        verdict: VerdictKind::SimpleHardware,
        fix: hands(
            &[
                "Check that the printer is on, has paper and shows no warning light.",
                "Push the cable in firmly, or check that the printer is on the same Wi-Fi as this PC.",
                "Switch the printer off, wait 30 seconds and switch it on again.",
                "Open the printer settings and check that you picked the right printer.",
            ],
            Some(Place::Printers),
        ),
    });
    out
}

fn bluetooth(case: &Case) -> Vec<Cause> {
    let b = case.reading(&Check::Bluetooth);
    let mut out = vec![];
    if is(b, "radio", false) {
        out.push(Cause {
            id: "no-bluetooth",
            text: format!("{OS} finds no Bluetooth part in this PC."),
            evidence: vec!["No Bluetooth hardware is listed.".into()],
            verdict: VerdictKind::Unsure,
            fix: hands(
                &[
                    "Check that airplane mode is off.",
                    "Shut the PC down fully, wait 30 seconds and start it again.",
                    "If your PC never had Bluetooth, a small USB Bluetooth adapter adds it.",
                ],
                Some(Place::Bluetooth),
            ),
        });
        return out;
    }
    if is(b, "service_running", false) {
        out.push(Cause {
            id: "bluetooth-service",
            text: "The Bluetooth service is stopped.".into(),
            evidence: vec!["The Bluetooth service is not running.".into()],
            verdict: VerdictKind::Software,
            fix: set(
                Setting::ServiceRunning {
                    service: Service::Bluetooth,
                },
                json!(true),
                Check::Bluetooth,
            ),
        });
    }
    out.push(Cause {
        id: "bluetooth-pairing",
        text: "The connection between the PC and the device may be stuck.".into(),
        evidence: vec!["The PC's own Bluetooth is there.".into()],
        verdict: VerdictKind::SimpleHardware,
        fix: hands(
            &[
                "Charge the device and switch it off and on.",
                "Turn Bluetooth off on your phone, so the device doesn't connect to it instead.",
                "Open the Bluetooth settings, remove the device, then add it again.",
            ],
            Some(Place::Bluetooth),
        ),
    });
    out
}

fn camera(case: &Case) -> Vec<Cause> {
    let mut out = vec![];
    if let Some(d) = case
        .reading(&Check::ProblemDevices)
        .and_then(|d| d["devices"].as_array())
        .and_then(|d| {
            d.iter().find(|d| {
                let s = format!(
                    "{} {}",
                    d["name"].as_str().unwrap_or(""),
                    d["kind"].as_str().unwrap_or("")
                )
                .to_lowercase();
                s.contains("camera") || s.contains("webcam") || s.contains("image")
            })
        })
    {
        out.push(device_problem(d));
    }
    out.push(Cause {
        id: "camera-privacy-or-app",
        text: "The camera may be blocked by a privacy cover, a key, or a permission setting.".into(),
        evidence: vec![
            "These are the most common reasons a camera shows black or says it cannot be found."
                .into(),
        ],
        verdict: VerdictKind::Software,
        fix: hands(
            &[
                "Look at the top of the screen for a small slider covering the lens, and check the top row of the keyboard for a camera key.",
                "Close other video apps (Zoom, Teams, browser tabs) — only one app can use the camera at a time.",
                "Open Camera privacy settings and make sure camera access is switched on for your apps.",
                "Restart the PC if it still shows black.",
            ],
            Some(Place::Camera),
        ),
    });
    out
}

fn updates(case: &Case) -> Vec<Cause> {
    let mut out = vec![];
    let net = case.reading(&Check::Internet);
    if is(net, "reaches_internet", false) || is(net, "apps_can_browse", false) {
        out.push(Cause {
            id: "updates-no-internet",
            text: "System updates cannot download without a working internet connection.".into(),
            evidence: vec!["The connection check could not open websites right now.".into()],
            verdict: VerdictKind::Software,
            fix: hands(
                &[
                    "Start a new problem saying \"my internet is not working\" so AutoMend can fix your connection first.",
                    "Once websites open normally, open System Updates and try again.",
                ],
                Some(Place::Network),
            ),
        });
        return out;
    }
    let free = case
        .reading(&Check::Performance)
        .and_then(|p| p["system_drive_free_percent"].as_u64());
    if let Some(f) = free.filter(|f| *f < 15) {
        out.push(Cause {
            id: "updates-low-space",
            text: "Your main drive does not have enough free space to unpack system updates.".into(),
            evidence: vec![format!("Only {f}% of the main drive is free.")],
            verdict: VerdictKind::Software,
            fix: hands(
                &[
                    "Open Storage settings and clear Temporary files (leave Downloads unticked unless you're sure).",
                    "Aim for at least 15–20% free space on the main drive.",
                    "Restart the PC, then check for updates again.",
                ],
                Some(Place::Storage),
            ),
        });
    }
    out.push(Cause {
        id: "updates-restart-and-retry",
        text: "A waiting restart or temporary download error can hold updates back.".into(),
        evidence: vec!["Internet and basic drive checks look okay.".into()],
        verdict: VerdictKind::Software,
        fix: hands(
            &[
                "Save your work and choose Restart (not Shut down) so waiting updates can finish.",
                "Plug in the charger so the update does not pause for low battery.",
                "Open System Updates and press Check for updates or Retry.",
            ],
            Some(Place::Updates),
        ),
    });
    out
}

fn app_crash(case: &Case) -> Vec<Cause> {
    let mut out: Vec<_> = slow(case)
        .into_iter()
        .filter(|c| ["failing-drive", "disk-full", "memory-full"].contains(&c.id))
        .collect();
    let hw = case
        .reading(&Check::HardwareErrors)
        .and_then(|f| f["hardware_faults"].as_u64())
        .unwrap_or(0);
    if hw >= 2 {
        out.push(Cause {
            id: "app-crash-hardware",
            text: "The PC itself has been recording hardware faults, which can make apps crash."
                .into(),
            evidence: vec![format!(
                "The hardware reported {hw} serious faults in the last 30 days."
            )],
            verdict: VerdictKind::Workshop,
            fix: hands(
                &[
                    "Copy your important files to another drive or cloud storage now.",
                    "Ask a service center to check the drive and memory.",
                ],
                None,
            ),
        });
    }
    out.push(Cause {
        id: "app-repair-steps",
        text: "The problem looks limited to that app rather than the whole PC.".into(),
        evidence: vec!["Drive health and memory checks did not show a blocking fault.".into()],
        verdict: VerdictKind::Software,
        fix: hands(
            &[
                "Save your work in other apps and restart the PC to clear stuck background files.",
                "Check if that app has an update waiting in the app store or inside its own menu.",
                here(
                    "In Windows Settings → Apps → Installed apps, click the three dots next to the app, choose Advanced options (if shown), and pick Repair.",
                    "Quit the app completely (Command + Q) and open it again, or reinstall the latest version from its official site or App Store.",
                    "Close the app completely and open it again, or update it from your software manager.",
                ),
            ],
            Some(Place::Updates),
        ),
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Engine, Reply};
    use crate::sim::{Fault, SimPc};
    use crate::store::Store;
    use std::sync::Arc;

    #[test]
    fn detects_new_playbook_areas() {
        assert_eq!(area("My webcam is not working on Zoom"), Area::Camera);
        assert_eq!(area("Windows update stuck at 0%"), Area::Updates);
        assert_eq!(area("My browser app keeps crashing"), Area::AppCrash);
        // Existing areas remain unchanged
        assert_eq!(area("My PC keeps crashing with a blue screen"), Area::Crash);
        assert_eq!(area("My internet is not working"), Area::Internet);
    }

    #[test]
    fn camera_playbook_flags_device_error() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(dir.path()).unwrap());
        let engine = Engine::new(
            Arc::new(SimPc::new(Fault::CameraDeviceError)),
            store,
            |_| {},
        );
        let mut case = Case::new("My camera is not working");
        let mut brain = Playbook::default();
        engine.run(&mut case, &mut brain, &Stop::default());
        assert!(
            case.theories
                .iter()
                .any(|t| t.text.contains("Integrated Webcam")),
            "expected camera device theory, got {:?}",
            case.theories
        );
    }

    #[test]
    fn updates_playbook_flags_low_disk_space() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(dir.path()).unwrap());
        let engine = Engine::new(Arc::new(SimPc::new(Fault::LowDisk)), store, |_| {});
        let mut case = Case::new("Windows update fails every time");
        let mut brain = Playbook::default();
        engine.run(&mut case, &mut brain, &Stop::default());
        assert!(
            case.theories.iter().any(|t| t.text.contains("free space")),
            "expected low-space update theory, got {:?}",
            case.theories
        );
    }

    #[test]
    fn app_crash_playbook_prioritizes_failing_drive() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(dir.path()).unwrap());
        let engine = Engine::new(Arc::new(SimPc::new(Fault::FailingDrive)), store, |_| {});
        let mut case = Case::new("Word app keeps crashing");
        let mut brain = Playbook::default();
        engine.run(&mut case, &mut brain, &Stop::default());
        assert!(
            case.events.iter().any(|e| matches!(
                e,
                Event::Verdict {
                    verdict: VerdictKind::Workshop,
                    ..
                }
            )),
            "expected Workshop verdict for failing drive, got {:?}",
            case.events
        );
        // Saying "not working" after a workshop verdict safely leaves the case valid
        engine.confirm(&mut case, &mut brain, Reply::NotFixed, &Stop::default());
    }
}
