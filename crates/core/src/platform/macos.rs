//! macOS looks and fixes. The looks go through Apple's own report program.

use super::run;
use super::unix::*;
use crate::action::*;
use crate::case::Place;
use crate::parts::{Kind, Part};
use crate::pc::*;
use serde_json::{json, Value};
use std::process::Command;
use std::time::Duration;

fn report(kinds: &[&str], stop: &Stop) -> PcResult<Value> {
    let mut c = Command::new("/usr/sbin/system_profiler");
    c.args(["-json", "-detailLevel", "full"]).args(kinds);
    serde_json::from_str(&run(c, stop, Duration::from_secs(60))?)
        .map_err(|e| PcError::Failed(format!("unreadable answer: {e}")))
}

/// Entries sit at different depths, depending on the Mac.
fn each<'a>(v: &'a Value, f: &mut dyn FnMut(&'a Value)) {
    match v {
        Value::Array(a) => a.iter().for_each(|x| each(x, f)),
        Value::Object(o) => {
            f(v);
            o.values().filter(|x| x.is_array()).for_each(|x| each(x, f));
        }
        _ => {}
    }
}

pub fn parts(stop: &Stop) -> PcResult<Vec<Part>> {
    let v = report(
        &[
            "SPHardwareDataType",
            "SPNVMeDataType",
            "SPMemoryDataType",
            "SPPowerDataType",
        ],
        stop,
    )?;
    Ok(from_report(&v))
}

fn from_report(v: &Value) -> Vec<Part> {
    let t = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let mut out = vec![];
    each(&v["SPHardwareDataType"], &mut |h| {
        // On a Mac the number belongs to the main board.
        if !t(h, "serial_number").is_empty() {
            let name = format!("{} {}", t(h, "machine_name"), t(h, "machine_model"));
            out.push(Part::new(
                Kind::Motherboard,
                &name,
                &t(h, "serial_number"),
                "system",
            ));
            let chip = [t(h, "chip_type"), t(h, "cpu_type")].concat();
            out.push(Part::new(Kind::Processor, &chip, "", "system"));
        }
    });
    each(&v["SPNVMeDataType"], &mut |d| {
        if !t(d, "device_serial").is_empty() {
            let name = format!("{} {}", t(d, "device_model"), t(d, "size"));
            out.push(Part::new(
                Kind::Drive,
                &name,
                &t(d, "device_serial"),
                "nvme",
            ));
        }
    });
    each(&v["SPMemoryDataType"], &mut |m| {
        let size = [t(m, "dimm_size"), t(m, "SPMemoryDataType")].concat();
        if !size.is_empty() && size != "empty" {
            let name = format!("{size} {}", t(m, "dimm_part_number"));
            out.push(Part::new(
                Kind::Memory,
                &name,
                &t(m, "dimm_serial_number"),
                "system",
            ));
        }
    });
    each(&v["SPPowerDataType"], &mut |b| {
        let i = &b["sppower_battery_model_info"];
        if i.is_object() {
            out.push(Part::new(
                Kind::Battery,
                &t(i, "sppower_battery_device_name"),
                &t(i, "sppower_battery_serial_number"),
                "report",
            ));
        }
    });
    out
}

/// Apple's own numbers. The memory of Apple silicon is part of the chip.
pub fn specs(stop: &Stop) -> PcResult<Value> {
    let v = report(&["SPHardwareDataType", "SPPowerDataType"], stop)?;
    let h = &v["SPHardwareDataType"][0];
    let t = |k: &str| h[k].as_str().unwrap_or("");
    let gb = t("physical_memory")
        .split_whitespace()
        .next()
        .and_then(|n| n.parse::<u32>().ok());
    let ddr = (!t("chip_type").is_empty()).then_some("LPDDR (built into the chip)");
    let sticks: Vec<_> = gb.iter().map(|gb| json!({"gb": gb, "ddr": ddr})).collect();
    let name = t("machine_name");
    let mut wear = None;
    each(&v["SPPowerDataType"], &mut |b| {
        wear = wear.or(capacity(b));
    });
    let perf = super::performance();
    Ok(json!({
        "laptop": name.contains("MacBook"),
        "maker": "Apple",
        "model": format!("{name} {}", t("machine_model")),
        "processor": format!("{}{}", t("chip_type"), t("cpu_type")),
        "sticks": sticks,
        "free_percent": perf["system_drive_free_percent"],
        "memory_percent": perf["memory_percent"],
        "battery_percent": wear,
    }))
}

// ---- Settings ----

const NET: &str = "/usr/sbin/networksetup";

fn script(lines: &[&str], args: &[&str], limit: Duration) -> PcResult<String> {
    let mut a: Vec<&str> = lines.iter().flat_map(|l| ["-e", l]).collect();
    a.extend(args);
    tool("/usr/bin/osascript", &a, limit, &Stop::default())
}

/// Volume and mute. Some outputs, such as HDMI, have neither.
fn sound() -> PcResult<(Option<u64>, Option<bool>)> {
    let s = script(&["get volume settings"], &[], QUICK)?;
    Ok(read_sound(&s))
}

fn read_sound(s: &str) -> (Option<u64>, Option<bool>) {
    let f = |k: &str| {
        s.split(", ")
            .find_map(|p| p.strip_prefix(k)?.strip_prefix(':'))
            .map(str::trim)
    };
    (
        f("output volume").and_then(|v| v.parse().ok()),
        f("output muted").and_then(|v| v.parse().ok()),
    )
}

pub fn audio(stop: &Stop) -> PcResult<Value> {
    let v = report(&["SPAudioDataType"], stop)?;
    let mut device = None;
    each(&v["SPAudioDataType"], &mut |d| {
        if d["coreaudio_default_audio_output_device"] == "spaudio_yes" {
            device = d["_name"].as_str();
        }
    });
    let (volume, muted) = sound()?;
    Ok(json!({
        "service_running": true,
        "has_output": device.is_some(),
        "device": device,
        "volume": volume,
        "muted": muted,
    }))
}

struct Net {
    name: String,
    device: String,
}

/// Cable and Wi-Fi services, in the order the Mac prefers them.
fn services(list: &str) -> Vec<Net> {
    let mut out = vec![];
    let mut name = None;
    for l in list.lines() {
        if let Some((_, d)) = l
            .strip_prefix("(Hardware Port: ")
            .and_then(|l| l.trim_end_matches(')').rsplit_once("Device: "))
        {
            if let Some(name) = name.take().filter(|_| d.starts_with("en")) {
                out.push(Net {
                    name,
                    device: d.into(),
                });
            }
        } else {
            // "(1) Wi-Fi". A switched-off service has "(*)" instead.
            name = l
                .strip_prefix('(')
                .and_then(|l| l.split_once(") "))
                .filter(|(n, _)| n.parse::<u32>().is_ok())
                .map(|(_, n)| n.to_string());
        }
    }
    out
}

fn nets() -> PcResult<Vec<Net>> {
    ask(NET, &["-listnetworkserviceorder"]).map(|l| services(&l))
}

fn connected(device: &str) -> bool {
    ask("/sbin/ifconfig", &[device])
        .is_ok_and(|s| s.contains("status: active") && s.contains("inet "))
}

/// Fixed DNS servers. The command answers with a sentence when there is none.
fn dns(answer: &str) -> PcResult<Vec<String>> {
    if answer.starts_with("There aren't any") {
        return Ok(vec![]);
    }
    answer
        .lines()
        .map(|l| {
            l.trim()
                .parse::<std::net::IpAddr>()
                .map(|a| a.to_string())
                .map_err(|_| PcError::Failed("unreadable answer".into()))
        })
        .collect()
}

pub fn adapters(_: &Stop) -> PcResult<Vec<Value>> {
    Ok(nets()?
        .iter()
        .map(|n| {
            let dns = ask(NET, &["-getdnsservers", &n.name]).and_then(|a| dns(&a));
            json!({"name": n.name, "connected": connected(&n.device), "dns": dns.unwrap_or_default()})
        })
        .collect())
}

/// The three proxies that a Mac keeps for each network service.
const PROXIES: [(&str, &str, &str); 3] = [
    ("web", "-getwebproxy", "-setwebproxystate"),
    (
        "secure_web",
        "-getsecurewebproxy",
        "-setsecurewebproxystate",
    ),
    (
        "socks",
        "-getsocksfirewallproxy",
        "-setsocksfirewallproxystate",
    ),
];

/// Whether it is on, and its address.
fn read_proxy(answer: &str) -> (bool, Option<String>) {
    let f = |k: &str| {
        answer
            .lines()
            .find_map(|l| l.strip_prefix(k))
            .map(str::trim)
    };
    let server = f("Server:").filter(|s| !s.is_empty());
    (
        f("Enabled:") == Some("Yes"),
        server.map(|s| format!("{s}:{}", f("Port:").unwrap_or("80"))),
    )
}

pub fn proxy(_: &Stop) -> PcResult<Value> {
    for n in nets()?.iter().filter(|n| connected(&n.device)) {
        for (_, get, _) in PROXIES {
            if let (true, server) = read_proxy(&ask(NET, &[get, &n.name])?) {
                return Ok(json!({"enabled": true, "server": server, "adapter": n.name}));
            }
        }
    }
    Ok(json!({"enabled": false, "server": null}))
}

pub fn printing() -> Option<bool> {
    // macOS starts printing by itself when it is needed.
    Some(true)
}

pub fn bluetooth(stop: &Stop) -> PcResult<Value> {
    let v = report(&["SPBluetoothDataType"], stop)?;
    let mut state = None;
    each(&v["SPBluetoothDataType"], &mut |b| {
        state = state.or(b["controller_properties"]["controller_state"].as_str());
    });
    Ok(json!({
        "radio": state.is_some(),
        "radio_ok": state == Some("attrib_on"),
    }))
}

pub fn battery(stop: &Stop) -> PcResult<Value> {
    let v = report(&["SPPowerDataType"], stop)?;
    let mut out = json!({"present": false});
    let mut plugged = None;
    each(&v["SPPowerDataType"], &mut |b| {
        if let Some(c) = b["sppower_battery_charger_connected"].as_str() {
            plugged = Some(c == "TRUE");
        }
        let c = &b["sppower_battery_charge_info"];
        if c.is_object() {
            let yes = |k: &str| c[k].as_str().map(|s| s == "TRUE");
            out = json!({
                "present": true,
                "charge_percent": c["sppower_battery_state_of_charge"],
                // A full battery rests, and that is no fault.
                "charging": yes("sppower_battery_is_charging")
                    .zip(yes("sppower_battery_fully_charged"))
                    .map(|(c, full)| c || full),
                "health_percent": capacity(b),
            });
        }
    });
    out["plugged_in"] = json!(plugged);
    Ok(out)
}

/// Apple's own measure of what the battery still holds.
fn capacity(b: &Value) -> Option<u64> {
    b["sppower_battery_health_info"]["sppower_battery_health_maximum_capacity"]
        .as_str()?
        .trim_end_matches('%')
        .parse()
        .ok()
}

pub fn drives(stop: &Stop) -> PcResult<Vec<Value>> {
    let v = report(&["SPNVMeDataType", "SPSerialATADataType"], stop)?;
    let mut out = vec![];
    for k in ["SPNVMeDataType", "SPSerialATADataType"] {
        each(&v[k], &mut |d| {
            if d["device_model"].is_string() {
                out.push(json!({
                    "name": d["device_model"],
                    "size": d["size"],
                    "health": match d["smart_status"].as_str() {
                        Some("Verified") => "Healthy",
                        Some("Failing") => "Unhealthy",
                        _ => "Unknown",
                    },
                }));
            }
        });
    }
    Ok(out)
}

pub fn read(s: &Setting) -> PcResult<Value> {
    Ok(match s {
        Setting::OutputMuted => json!(sound()?
            .1
            .ok_or_else(|| not_here("this output can't be muted from here"))?),
        Setting::OutputVolume => json!(sound()?
            .0
            .ok_or_else(|| not_here("this output has its own volume control"))?),
        Setting::DnsServers { adapter } => {
            known(adapter)?;
            json!(dns(&ask(NET, &["-getdnsservers", adapter])?)?)
        }
        Setting::NetworkProxy { adapter } => {
            known(adapter)?;
            let mut on = vec![];
            for (name, get, _) in PROXIES {
                if read_proxy(&ask(NET, &[get, adapter])?).0 {
                    on.push(name);
                }
            }
            json!(on)
        }
        _ => return Err(not_here("this setting is only on other systems")),
    })
}

fn known(name: &str) -> PcResult<()> {
    let found = nets()?.iter().any(|n| n.name == name);
    found
        .then_some(())
        .ok_or_else(|| not_here("no such network connection"))
}

pub fn can(_: &Setting, _: &Value, _: &Value) -> bool {
    true
}

/// Changes a network setting. A Mac allows that for some accounts right away.
/// For the others, macOS shows its own password prompt for this one command.
fn network(args: &[&str], done: impl Fn() -> bool) -> PcResult<()> {
    if ask(NET, args).is_ok() && done() {
        return Ok(());
    }
    // The script is fixed. Values arrive as arguments and are quoted by macOS.
    let r = script(
        &[
            "on run argv",
            "set c to \"/usr/sbin/networksetup\"",
            "repeat with a in argv",
            "set c to c & \" \" & quoted form of (a as text)",
            "end repeat",
            "do shell script c with administrator privileges",
            "end run",
        ],
        args,
        ASKS,
    );
    match r {
        Err(PcError::Failed(e)) if e.contains("(-128)") => Err(PcError::PermissionDeclined),
        r => r.map(|_| ()),
    }
}

pub fn write(s: &Setting, value: &Value) -> PcResult<()> {
    let list: Vec<&str> = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    match s {
        Setting::OutputMuted => {
            let on = value.as_bool() == Some(true);
            let line = if on {
                "set volume with output muted"
            } else {
                "set volume without output muted"
            };
            script(&[line], &[], QUICK)?;
        }
        Setting::OutputVolume => {
            script(
                &[
                    "on run argv",
                    "set volume output volume ((item 1 of argv) as integer)",
                    "end run",
                ],
                &[&value.to_string()],
                QUICK,
            )?;
        }
        Setting::DnsServers { adapter } => {
            let mut a = vec!["-setdnsservers", adapter];
            if list.is_empty() {
                a.push("Empty");
            }
            a.extend(&list);
            network(&a, || read(s).as_ref() == Ok(value))?;
        }
        Setting::NetworkProxy { adapter } => {
            for (name, get, set) in PROXIES {
                let want = list.contains(&name);
                let is = || ask(NET, &[get, adapter]).map(|a| read_proxy(&a).0);
                if is()? != want {
                    let state = if want { "on" } else { "off" };
                    network(&[set, adapter, state], || is() == Ok(want))?;
                }
            }
        }
        _ => return Err(not_here("this setting is only on other systems")),
    }
    Ok(())
}

pub fn can_run(_: &Action) -> bool {
    false
}

pub fn run_once(_: &Action) -> PcResult<()> {
    Err(not_here("this step is only on other systems"))
}

pub fn settings_page(p: Place) -> (&'static str, &'static str) {
    (
        "/usr/bin/open",
        match p {
            Place::Sound => "x-apple.systempreferences:com.apple.Sound-Settings.extension",
            Place::Network => "x-apple.systempreferences:com.apple.Network-Settings.extension",
            Place::Storage => "x-apple.systempreferences:com.apple.settings.Storage",
            Place::StartupApps => {
                "x-apple.systempreferences:com.apple.LoginItems-Settings.extension"
            }
            Place::Updates => {
                "x-apple.systempreferences:com.apple.Software-Update-Settings.extension"
            }
            Place::Bluetooth => "x-apple.systempreferences:com.apple.BluetoothSettings",
            Place::Printers => "x-apple.systempreferences:com.apple.Print-Scan-Settings.extension",
            Place::Battery => "x-apple.systempreferences:com.apple.Battery-Settings.extension",
            Place::Camera => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Camera"
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_mac() {
        let p = super::parts(&Stop::default()).unwrap();
        println!("{p:#?}");
        assert!(!p.is_empty());
        let s = super::specs(&Stop::default()).unwrap();
        println!("{s:#}");
        assert!(crate::upgrade::Specs::from_reading(&s).is_some());
    }

    #[test]
    fn reads_answers_of_the_tools() {
        assert_eq!(
            read_sound("output volume:50, input volume:75, alert volume:100, output muted:false"),
            (Some(50), Some(false))
        );
        assert_eq!(
            read_sound("output volume:missing value, input volume:75, alert volume:100, output muted:missing value"),
            (None, None)
        );
        let n = services("An asterisk (*) denotes that a network service is disabled.\n(1) USB 10/100 LAN\n(Hardware Port: USB 10/100 LAN, Device: en5)\n\n(*) Old\n(Hardware Port: Old, Device: en7)\n\n(2) Wi-Fi\n(Hardware Port: Wi-Fi, Device: en0)\n\n(3) Thunderbolt Bridge\n(Hardware Port: Thunderbolt Bridge, Device: bridge0)");
        let n: Vec<_> = n.iter().map(|n| (&*n.name, &*n.device)).collect();
        assert_eq!(n, [("USB 10/100 LAN", "en5"), ("Wi-Fi", "en0")]);
        assert_eq!(
            dns("There aren't any DNS Servers set on Wi-Fi."),
            Ok(vec![])
        );
        assert_eq!(dns("1.1.1.1\n1.0.0.1").unwrap().len(), 2);
        assert!(dns("** Error").is_err());
        assert_eq!(
            read_proxy(
                "Enabled: Yes\nServer: 10.0.0.5\nPort: 8080\nAuthenticated Proxy Enabled: 0"
            ),
            (true, Some("10.0.0.5:8080".into()))
        );
        assert_eq!(read_proxy("Enabled: No\nServer: \nPort: 0"), (false, None));
    }
}
