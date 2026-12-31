//! The complete list of things AutoMend can change. If it is not here, neither
//! the AI nor a playbook can do it. There is deliberately no "run a command"
//! action, and nothing that weakens security software.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::net::Ipv4Addr;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Service {
    Audio,
    Wifi,
    Dhcp,
    Printing,
    Bluetooth,
}

impl Service {
    pub fn windows_name(self) -> &'static str {
        match self {
            Service::Audio => "Audiosrv",
            Service::Wifi => "WlanSvc",
            Service::Dhcp => "Dhcp",
            Service::Printing => "Spooler",
            Service::Bluetooth => "bthserv",
        }
    }
    /// The name on this system, for the exact line of a card.
    fn exact_name(self) -> &'static str {
        match self {
            Service::Printing if !cfg!(windows) => "cups",
            Service::Bluetooth if !cfg!(windows) => "bluetooth",
            s => s.windows_name(),
        }
    }
    pub fn plain(self) -> &'static str {
        match self {
            Service::Audio => "sound service",
            Service::Wifi => "Wi-Fi service",
            Service::Dhcp => "network address service",
            Service::Printing => "printing service",
            Service::Bluetooth => "Bluetooth service",
        }
    }
}

/// A setting that can be read, changed and put back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "setting", rename_all = "snake_case")]
pub enum Setting {
    /// bool: is the manual proxy switched on for this user
    SystemProxy,
    /// list of "web", "secure_web" and "socks": the proxies that are on for one
    /// network service. A Mac keeps them apart, so undo needs each of them.
    NetworkProxy { adapter: String },
    /// list of IPv4 strings, empty = automatic
    DnsServers { adapter: String },
    /// bool: is the service running
    ServiceRunning { service: Service },
    /// bool: does this app start when the user signs in
    StartupApp { name: String },
    /// bool
    OutputMuted,
    /// whole number 0 to 100
    OutputVolume,
    /// plan GUID
    PowerPlan,
    /// full text of the Equalizer APO config file
    EqualizerConfig,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Set {
        #[serde(flatten)]
        setting: Setting,
        value: Value,
    },
    /// One-shot: leaves no setting behind, so there is nothing to undo.
    RestartService { service: Service },
    /// One-shot: The system rebuilds the list by itself.
    ClearDnsCache,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Normal,
    /// Registry, services and network configuration: shown with a stronger warning.
    Strong,
}

/// What the approval card shows. Written by code, never by the AI.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub title: String,
    pub exact: String,
    pub before: String,
    pub after: String,
    pub side_effects: String,
    pub undo: String,
    pub risk: Risk,
    pub admin_reason: Option<String>,
}

pub const PLAN_BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
pub const PLAN_HIGH: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";
pub const PLAN_SAVER: &str = "a1841308-3541-4fab-bc81-f71556f20b4a";

/// Only well-known public resolvers may be proposed, so a poisoned log or web
/// page cannot talk the AI into sending the user's traffic somewhere else.
pub const KNOWN_DNS: [(&str, [&str; 2]); 3] = [
    ("Cloudflare", ["1.1.1.1", "1.0.0.1"]),
    ("Google", ["8.8.8.8", "8.8.4.4"]),
    ("Quad9", ["9.9.9.9", "149.112.112.112"]),
];

impl Setting {
    pub fn risk(&self) -> Risk {
        match self {
            Setting::OutputMuted
            | Setting::OutputVolume
            | Setting::PowerPlan
            | Setting::EqualizerConfig => Risk::Normal,
            _ => Risk::Strong,
        }
    }

    pub fn admin_reason(&self) -> Option<&'static str> {
        match self {
            Setting::DnsServers { .. } | Setting::NetworkProxy { .. } => {
                Some("The system only lets administrators change network address settings.")
            }
            Setting::ServiceRunning { .. } => {
                Some("The system only lets administrators start or stop services.")
            }
            _ => None,
        }
    }

    /// Checks the shape of a value. Used for restores, where any value that
    /// was really on the PC before is acceptable.
    pub fn check_shape(&self, v: &Value) -> Result<(), String> {
        let ok = match self {
            Setting::SystemProxy
            | Setting::ServiceRunning { .. }
            | Setting::StartupApp { .. }
            | Setting::OutputMuted => v.is_boolean(),
            Setting::OutputVolume => v.as_u64().is_some_and(|n| n <= 100),
            Setting::DnsServers { .. } => v.as_array().is_some_and(|a| {
                a.len() <= 8
                    && a.iter()
                        .all(|x| x.as_str().is_some_and(|s| s.parse::<Ipv4Addr>().is_ok()))
            }),
            Setting::NetworkProxy { .. } => v.as_array().is_some_and(|a| {
                a.len() <= 3
                    && a.iter()
                        .all(|x| ["web", "secure_web", "socks"].iter().any(|k| x == k))
            }),
            Setting::PowerPlan => v.as_str().is_some_and(is_guid),
            Setting::EqualizerConfig => v.as_str().is_some_and(|s| s.len() <= 64 * 1024),
        };
        ok.then_some(())
            .ok_or_else(|| format!("{v} is not a valid value for this setting"))
    }

    /// Stricter check for new values that a playbook or the AI proposes.
    pub fn check_proposal(&self, v: &Value) -> Result<(), String> {
        self.check_shape(v)?;
        match self {
            Setting::DnsServers { .. } => {
                let list: Vec<&str> = v
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect();
                if list.is_empty() || KNOWN_DNS.iter().any(|(_, k)| k[..] == list[..]) {
                    Ok(())
                } else {
                    Err("only automatic, Cloudflare, Google or Quad9 DNS can be proposed".into())
                }
            }
            Setting::NetworkProxy { .. } if *v != json!([]) => {
                Err("a proxy can only be turned off here".into())
            }
            Setting::PowerPlan => {
                if [PLAN_BALANCED, PLAN_HIGH, PLAN_SAVER].contains(&v.as_str().unwrap_or("")) {
                    Ok(())
                } else {
                    Err("only the built-in power plans can be proposed".into())
                }
            }
            Setting::EqualizerConfig => check_equalizer(v.as_str().unwrap_or("")),
            _ => Ok(()),
        }
    }

    pub fn show(&self, v: &Value) -> String {
        match (self, v) {
            (_, Value::Null) => "not set".into(),
            (Setting::OutputMuted, Value::Bool(b)) => if *b { "Muted" } else { "Not muted" }.into(),
            (Setting::ServiceRunning { .. }, Value::Bool(b)) => {
                if *b { "Running" } else { "Stopped" }.into()
            }
            (_, Value::Bool(b)) => if *b { "On" } else { "Off" }.into(),
            (Setting::OutputVolume, n) => format!("{n}%"),
            (Setting::DnsServers { .. }, Value::Array(a)) => {
                if a.is_empty() {
                    return "Automatic (from your router)".into();
                }
                let list: Vec<&str> = a.iter().filter_map(Value::as_str).collect();
                match KNOWN_DNS.iter().find(|(_, k)| k[..] == list[..]) {
                    Some((n, _)) => format!("{n} ({})", list.join(", ")),
                    None => list.join(", "),
                }
            }
            (Setting::NetworkProxy { .. }, Value::Array(a)) => {
                if a.is_empty() {
                    return "Off".into();
                }
                let list: Vec<&str> = a.iter().filter_map(Value::as_str).collect();
                format!("On ({})", list.join(", ").replace('_', " "))
            }
            (Setting::PowerPlan, Value::String(s)) => match s.as_str() {
                PLAN_BALANCED => "Balanced".into(),
                PLAN_HIGH => "High performance".into(),
                PLAN_SAVER => "Power saver".into(),
                other => format!("Custom plan {other}"),
            },
            (_, Value::String(s)) if s.trim().is_empty() => "Empty".into(),
            (_, Value::String(s)) => s.clone(),
            (_, other) => other.to_string(),
        }
    }
}

fn is_guid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// Equalizer APO's file can include other files and load plugins. Only plain
/// level, channel and filter lines are allowed in a proposal.
fn check_equalizer(text: &str) -> Result<(), String> {
    if text.len() > 4096 {
        return Err("equalizer text is too long".into());
    }
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if line.starts_with('#') {
            continue;
        }
        let key = line.split(':').next().unwrap_or("").to_ascii_lowercase();
        let known = ["preamp", "channel", "copy", "filter"].contains(&key.as_str())
            || key
                .strip_prefix("filter ")
                .is_some_and(|n| n.trim().parse::<u32>().is_ok());
        if !known || !line.contains(':') {
            return Err(format!("equalizer line not allowed: {line}"));
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        for (i, w) in words.iter().enumerate() {
            if w.eq_ignore_ascii_case("db") && i > 0 {
                let gain: f64 = words[i - 1]
                    .parse()
                    .map_err(|_| format!("equalizer level not understood: {line}"))?;
                if gain > 6.0 {
                    return Err("equalizer boost is limited to 6 dB to protect speakers".into());
                }
            }
        }
    }
    Ok(())
}

impl Action {
    pub fn risk(&self) -> Risk {
        match self {
            Action::Set { setting, .. } => setting.risk(),
            Action::RestartService { .. } => Risk::Strong,
            Action::ClearDnsCache => Risk::Normal,
        }
    }

    pub fn admin_reason(&self) -> Option<&'static str> {
        match self {
            Action::Set { setting, .. } => setting.admin_reason(),
            Action::RestartService { .. } => {
                Some("The system only lets administrators restart services.")
            }
            Action::ClearDnsCache => None,
        }
    }

    pub fn setting(&self) -> Option<&Setting> {
        match self {
            Action::Set { setting, .. } => Some(setting),
            _ => None,
        }
    }

    pub fn check_proposal(&self) -> Result<(), String> {
        match self {
            Action::Set { setting, value } => setting.check_proposal(value),
            _ => Ok(()),
        }
    }

    /// Builds the approval card from the action and what is on the PC now.
    pub fn card(&self, before: &Value) -> Card {
        let (title, exact, effects): (String, String, &str) = match self {
            Action::RestartService { service } => (
                format!("Restart the {}", service.plain()),
                format!("Restart service {}", service.exact_name()),
                match service {
                    Service::Audio => "Sound stops for a few seconds. Some apps may need reopening to play sound again.",
                    Service::Printing => "Printing pauses for a few seconds. Documents that are waiting may print again.",
                    Service::Bluetooth => "Bluetooth devices disconnect for a few seconds.",
                    Service::Wifi | Service::Dhcp => "Your connection drops for a few seconds.",
                },
            ),
            Action::ClearDnsCache => (
                "Clear the saved list of website addresses".into(),
                if cfg!(windows) { "ipconfig /flushdns" } else { "resolvectl flush-caches" }.into(),
                "The first visit to each website may be slightly slower.",
            ),
            Action::Set { setting, value } => {
                let on = value.as_bool() == Some(true);
                match setting {
                    Setting::SystemProxy => (
                        format!("Turn the proxy {}", if on { "on" } else { "off" }),
                        if cfg!(windows) {
                            format!("HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings, ProxyEnable = {}", on as u8)
                        } else {
                            format!("org.gnome.system.proxy, mode = {}", if on { "manual" } else { "none" })
                        },
                        "If your workplace or college requires this proxy, its internal sites may stop opening until you undo this.",
                    ),
                    Setting::NetworkProxy { adapter } => (
                        format!("Turn the proxy off for {adapter}"),
                        format!("Proxies that are on for \"{adapter}\" = {}", setting.show(value)),
                        "If your workplace or college requires this proxy, its internal sites may stop opening until you undo this.",
                    ),
                    Setting::DnsServers { adapter } => (
                        format!("Change the address lookup (DNS) for {adapter}"),
                        format!("DNS servers for adapter \"{adapter}\" = {}", setting.show(value)),
                        "Work, college or family-filter sites that depend on your current DNS may stop opening until you undo this.",
                    ),
                    Setting::ServiceRunning { service } => (
                        format!("{} the {}", if on { "Start" } else { "Stop" }, service.plain()),
                        format!("{} service {}", if on { "Start" } else { "Stop" }, service.exact_name()),
                        if on { "Nothing." } else { "Features that depend on this service stop working." },
                    ),
                    Setting::StartupApp { name } => (
                        format!("{} {name} opening when you sign in", if on { "Allow" } else { "Stop" }),
                        format!("HKCU\\...\\Explorer\\StartupApproved\\Run, \"{name}\" = {}", if on { "enabled" } else { "disabled" }),
                        "The app stays installed. You open it yourself when you need it.",
                    ),
                    Setting::OutputMuted => (
                        if on { "Mute the sound" } else { "Unmute the sound" }.into(),
                        format!("Default sound output, mute = {on}"),
                        "Anything playing now may be heard right away.",
                    ),
                    Setting::OutputVolume => (
                        format!("Set the volume to {value}%"),
                        format!("Default sound output, master volume = {value}%"),
                        "Anything playing now changes loudness right away.",
                    ),
                    Setting::PowerPlan => (
                        format!("Use the {} power plan", setting.show(value)),
                        format!("powercfg /setactive {}", value.as_str().unwrap_or("")),
                        "On a laptop, the battery may drain faster.",
                    ),
                    Setting::EqualizerConfig => (
                        "Change the Equalizer APO settings".into(),
                        value.as_str().unwrap_or("").to_string(),
                        "Changes how all sound on this PC is played.",
                    ),
                }
            }
        };
        let (b, a, undo) = match self {
            Action::Set { setting, value } => (
                setting.show(before),
                setting.show(value),
                format!("One click puts it back to: {}", setting.show(before)),
            ),
            _ => (
                "No setting is changed".into(),
                "No setting is changed".into(),
                "There is nothing to undo, because no setting is changed.".into(),
            ),
        };
        Card {
            title,
            exact,
            before: b,
            after: a,
            side_effects: effects.into(),
            undo,
            risk: self.risk(),
            admin_reason: self.admin_reason().map(Into::into),
        }
    }
}

/// JSON schema of [`Action`] for AI tool definitions.
pub fn action_schema() -> Value {
    json!({
        "type": "object",
        "description": "Exactly one action. Values: system_proxy bool; network_proxy [] with adapter (Mac only, when the proxy check names an adapter); dns_servers list ([] = automatic, or [\"1.1.1.1\",\"1.0.0.1\"], [\"8.8.8.8\",\"8.8.4.4\"], [\"9.9.9.9\",\"149.112.112.112\"]) with adapter; service_running bool with service; startup_app bool with name; output_muted bool; output_volume 0-100; power_plan GUID; equalizer_config full file text using only Preamp, Channel, Copy and Filter lines.",
        "properties": {
            "type": {"type": "string", "enum": ["set", "restart_service", "clear_dns_cache"]},
            "setting": {"type": "string", "enum": ["system_proxy", "network_proxy", "dns_servers", "service_running", "startup_app", "output_muted", "output_volume", "power_plan", "equalizer_config"]},
            "service": {"type": "string", "enum": ["audio", "wifi", "dhcp", "printing", "bluetooth"]},
            "adapter": {"type": "string"},
            "name": {"type": "string"},
            "value": {"description": "New value, only for type set"}
        },
        "required": ["type"]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_round_trip() {
        let a: Action = serde_json::from_value(
            json!({"type":"set","setting":"dns_servers","adapter":"Wi-Fi","value":["1.1.1.1","1.0.0.1"]}),
        )
        .unwrap();
        assert!(a.check_proposal().is_ok());
        let back: Action = serde_json::from_value(serde_json::to_value(&a).unwrap()).unwrap();
        assert_eq!(a, back);
    }

    #[test]
    fn dangerous_values_are_refused() {
        let dns = Setting::DnsServers {
            adapter: "Wi-Fi".into(),
        };
        assert!(dns.check_proposal(&json!(["6.6.6.6"])).is_err());
        assert!(
            dns.check_shape(&json!(["6.6.6.6"])).is_ok(),
            "restoring an old value is fine"
        );
        let eq = Setting::EqualizerConfig;
        assert!(eq.check_proposal(&json!("Include: C:\\evil.txt")).is_err());
        assert!(eq.check_proposal(&json!("Preamp: 20 dB")).is_err());
        assert!(eq
            .check_proposal(&json!("Copy: RL=L RR=R\nPreamp: -3 dB"))
            .is_ok());
        assert!(Setting::OutputVolume.check_proposal(&json!(150)).is_err());
        assert!(serde_json::from_value::<Action>(json!({"type":"run","command":"del *"})).is_err());
        assert!(serde_json::from_value::<Action>(
            json!({"type":"set","setting":"windows_defender","value":false})
        )
        .is_err());
    }
}
