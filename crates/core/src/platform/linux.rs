//! Linux looks and fixes. The looks need no administrator rights.

use super::bounded;
use super::unix::*;
use crate::action::*;
use crate::case::Place;
use crate::parts::{Kind, Part};
use crate::pc::*;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

fn text(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p).unwrap_or_default().trim().to_string()
}

fn folders(p: &str) -> Vec<std::path::PathBuf> {
    let mut all: Vec<_> = fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    all.sort();
    all
}

/// Memory and motherboard numbers need administrator rights here, so they are
/// listed without one and never decide anything.
pub fn parts(stop: &Stop) -> PcResult<Vec<Part>> {
    bounded(stop, QUICK, all_parts)
}

fn all_parts() -> Vec<Part> {
    let mut out = vec![];
    for d in folders("/sys/block") {
        let dev = d.join("device");
        let place = fs::canonicalize(&d).unwrap_or_default();
        let place = place.to_string_lossy();
        if !dev.exists() || place.contains("/usb") || text(d.join("removable")) == "1" {
            continue;
        }
        let gb = text(d.join("size")).parse::<u64>().unwrap_or(0) * 512 / 1_000_000_000;
        let model = text(dev.join("model"));
        if gb == 0 || model.is_empty() {
            continue;
        }
        let how = if place.contains("/nvme") {
            "nvme"
        } else {
            "sata"
        };
        let serial = match text(dev.join("serial")) {
            // SATA drives keep it in a small binary page.
            s if s.is_empty() => fs::read(dev.join("vpd_pg80"))
                .map(|b| String::from_utf8_lossy(b.get(4..).unwrap_or_default()).into_owned())
                .unwrap_or_default(),
            s => s,
        };
        let name = format!("{model} {gb} GB");
        out.push(Part::new(Kind::Drive, &name, &serial, how));
    }
    for n in folders("/sys/class/net") {
        let place = fs::canonicalize(n.join("device")).unwrap_or_default();
        let place = place.to_string_lossy().into_owned();
        if !place.contains("/pci") || place.contains("/usb") || place.contains("virtio") {
            continue;
        }
        // 0 means the address is the one from the factory. Many systems use a
        // random one for privacy, which says nothing about the part.
        let real = text(n.join("addr_assign_type")) == "0";
        let name = format!(
            "Network part {}:{}",
            text(n.join("device/vendor")).trim_start_matches("0x"),
            text(n.join("device/device")).trim_start_matches("0x")
        );
        let mac = if real {
            text(n.join("address"))
        } else {
            String::new()
        };
        out.push(Part::new(Kind::Wifi, &name, &mac, "adapter"));
    }
    for b in folders("/sys/class/power_supply") {
        if text(b.join("type")) != "Battery" || text(b.join("scope")) == "Device" {
            continue;
        }
        let name = format!(
            "{} {}",
            text(b.join("manufacturer")),
            text(b.join("model_name"))
        );
        out.push(Part::new(
            Kind::Battery,
            &name,
            &text(b.join("serial_number")),
            "report",
        ));
    }
    let board = format!(
        "{} {}",
        text("/sys/class/dmi/id/board_vendor"),
        text("/sys/class/dmi/id/board_name")
    );
    if board.trim().len() > 1 {
        let serial = text("/sys/class/dmi/id/board_serial");
        out.push(Part::new(Kind::Motherboard, &board, &serial, "smbios"));
    }
    let cpu = text("/proc/cpuinfo");
    if let Some(name) = cpu
        .lines()
        .find_map(|l| l.strip_prefix("model name")?.split_once(':'))
    {
        out.push(Part::new(Kind::Processor, name.1, "", "system"));
    }
    out
}

/// A laptop, by the chassis number from the SMBIOS standard.
pub fn laptop() -> Option<bool> {
    match text("/sys/class/dmi/id/chassis_type").parse().ok()? {
        8..=10 | 14 | 31 | 32 => Some(true),
        3..=7 | 13 | 35 | 36 => Some(false),
        _ => None,
    }
}

fn battery_wear() -> Option<u64> {
    folders("/sys/class/power_supply")
        .into_iter()
        .filter(|b| text(b.join("type")) == "Battery" && text(b.join("scope")) != "Device")
        .find_map(|b| {
            let n = |k: &str| text(b.join(k)).parse::<u64>().ok();
            let (d, f) = n("energy_full_design")
                .zip(n("energy_full"))
                .or(n("charge_full_design").zip(n("charge_full")))?;
            super::wear(d, f)
        })
}

/// The type and size of single memory sticks need administrator rights, so
/// they stay unknown.
pub fn specs(stop: &Stop) -> PcResult<Value> {
    bounded(stop, QUICK, all_specs)
}

fn all_specs() -> Value {
    let root = text("/proc/mounts")
        .lines()
        .find_map(|l| {
            let mut w = l.split_whitespace();
            let dev = w.next()?;
            (w.next()? == "/").then(|| dev.trim_start_matches("/dev/").to_string())
        })
        .unwrap_or_default();
    let drives: Vec<_> = folders("/sys/block")
        .into_iter()
        .filter_map(|d| {
            let id = d.file_name()?.to_string_lossy().into_owned();
            let place = fs::canonicalize(&d).ok()?;
            let place = place.to_string_lossy();
            let model = text(d.join("device/model"));
            if model.is_empty() || place.contains("/usb") {
                return None;
            }
            let hdd = text(d.join("queue/rotational")) == "1";
            Some(json!({
                "name": model,
                "kind": if hdd { "HDD" } else { "SSD" },
                "bus": if place.contains("/nvme") { "NVMe" } else if place.contains("/ata") { "SATA" } else { "" },
                "gb": text(d.join("size")).parse::<u64>().unwrap_or(0) * 512 / 1_000_000_000,
                "system": root.starts_with(&id),
            }))
        })
        .collect();
    let cpu = text("/proc/cpuinfo");
    let perf = super::performance();
    json!({
        "laptop": laptop(),
        "maker": text("/sys/class/dmi/id/sys_vendor"),
        "model": text("/sys/class/dmi/id/product_name"),
        "processor": cpu.lines().find_map(|l| l.strip_prefix("model name")?.split_once(':')).map(|x| x.1.trim()).unwrap_or(""),
        "drives": drives,
        "free_percent": perf["system_drive_free_percent"],
        "memory_percent": perf["memory_percent"],
        "battery_percent": battery_wear(),
    })
}

// ---- Settings ----

/// PulseAudio and PipeWire both answer to this program.
fn pactl(args: &[&str]) -> PcResult<String> {
    ask("pactl", args)
}

fn sink() -> PcResult<String> {
    let s = pactl(&["get-default-sink"])?;
    if s.is_empty() || s == "auto_null" || s == "@DEFAULT_SINK@" {
        return Err(not_here("no sound output was found"));
    }
    Ok(s)
}

/// Every channel's volume, such as 40 and 40.
fn volumes(s: &str) -> Vec<u64> {
    s.lines()
        .next()
        .unwrap_or("")
        .split_whitespace()
        .filter_map(|w| w.strip_suffix('%')?.parse().ok())
        .collect()
}

fn muted() -> PcResult<bool> {
    match &*pactl(&["get-sink-mute", &sink()?])? {
        "Mute: yes" => Ok(true),
        "Mute: no" => Ok(false),
        _ => Err(PcError::Failed("unreadable answer".into())),
    }
}

pub fn audio(_: &Stop) -> PcResult<Value> {
    let name = match sink() {
        Ok(n) => n,
        Err(PcError::NotAvailable(_)) => {
            return Ok(json!({"service_running": true, "has_output": false}))
        }
        Err(e) => return Err(e),
    };
    let all = pactl(&["list", "sinks"])?;
    let mut mine = all
        .lines()
        .map(str::trim)
        .skip_while(|l| l.strip_prefix("Name: ") != Some(&name));
    let plain = mine.find_map(|l| l.strip_prefix("Description: "));
    Ok(json!({
        "service_running": true,
        "has_output": true,
        "device": plain.unwrap_or(&name),
        "muted": muted()?,
        "volume": volumes(&pactl(&["get-sink-volume", &name])?).into_iter().max(),
    }))
}

const PROXY: &str = "org.gnome.system.proxy";

fn proxy_mode() -> PcResult<String> {
    // Only these desktops use this setting. On others it would do nothing.
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let known = ["GNOME", "Unity", "Cinnamon", "Budgie", "Pantheon", "MATE"];
    if !known.iter().any(|d| desktop.contains(d)) {
        return Err(not_here("this desktop keeps its proxy elsewhere"));
    }
    Ok(ask("gsettings", &["get", PROXY, "mode"])?
        .trim_matches('\'')
        .to_string())
}

pub fn proxy(_: &Stop) -> PcResult<Value> {
    let on = proxy_mode()? == "manual";
    let server = ["https", "http"].iter().find_map(|p| {
        let part = format!("{PROXY}.{p}");
        let host = ask("gsettings", &["get", &part, "host"]).ok()?;
        let host = host.trim_matches('\'');
        let port = ask("gsettings", &["get", &part, "port"]).ok()?;
        (!host.is_empty() && port != "0").then(|| format!("{host}:{port}"))
    });
    Ok(json!({"enabled": on, "server": server}))
}

struct Net {
    id: String,
    device: String,
    up: bool,
    name: String,
}

/// Cable and Wi-Fi connections that NetworkManager looks after.
fn nets(list: &str) -> Vec<Net> {
    list.lines()
        .filter_map(|l| {
            // The name comes last, because it may contain a colon.
            let mut p = l.splitn(5, ':');
            let (id, kind, device) = (p.next()?, p.next()?, p.next()?);
            let (state, name) = (p.next()?, p.next()?);
            ["802-3-ethernet", "802-11-wireless"]
                .contains(&kind)
                .then(|| Net {
                    id: id.into(),
                    device: device.into(),
                    up: state == "activated",
                    name: name.into(),
                })
        })
        .collect()
}

fn active() -> PcResult<Vec<Net>> {
    let a = "-t -e no -f UUID,TYPE,DEVICE,STATE,NAME connection show --active";
    ask("nmcli", &a.split(' ').collect::<Vec<_>>()).map(|l| nets(&l))
}

fn field(id: &str, f: &str) -> PcResult<String> {
    ask("nmcli", &["-g", f, "connection", "show", "uuid", id])
}

/// Fixed DNS servers of a connection. Mixed states are refused, because undo
/// could not bring them back.
fn dns(id: &str) -> PcResult<Vec<String>> {
    let all: Vec<String> = field(id, "ipv4.dns")?
        .split([',', ' '])
        .filter(|s| !s.is_empty())
        .map(Into::into)
        .collect();
    let only_these = field(id, "ipv4.ignore-auto-dns")? == "yes";
    if field(id, "ipv4.method")? == "auto" && only_these == all.is_empty() {
        return Err(not_here("this connection has an unusual DNS setup"));
    }
    Ok(all)
}

pub fn adapters(_: &Stop) -> PcResult<Vec<Value>> {
    let on: Vec<_> = active()?
        .iter()
        .map(|n| json!({"name": n.name, "connected": n.up, "dns": dns(&n.id).unwrap_or_default()}))
        .collect();
    if !on.is_empty() {
        return Ok(on);
    }
    let a = "-t -e no -f TYPE,STATE,DEVICE device";
    let off = ask("nmcli", &a.split(' ').collect::<Vec<_>>())?;
    Ok(off
        .lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, ':');
            let (kind, state, device) = (p.next()?, p.next()?, p.next()?);
            // An unmanaged one may well be connected by something else.
            (["ethernet", "wifi"].contains(&kind) && state != "unmanaged")
                .then(|| json!({"name": device, "connected": false, "dns": []}))
        })
        .collect())
}

/// The one active connection with this name. Two of the same name are refused.
fn net(name: &str) -> PcResult<Net> {
    let mut all: Vec<_> = active()?.into_iter().filter(|n| n.name == name).collect();
    match (all.pop(), all.is_empty()) {
        (Some(n), true) => Ok(n),
        _ => Err(not_here("no such network connection")),
    }
}

fn unit(s: Service) -> PcResult<&'static str> {
    match s {
        Service::Printing => Ok("cups.service"),
        Service::Bluetooth => Ok("bluetooth.service"),
        _ => Err(not_here("this service is not handled on Linux")),
    }
}

fn unit_running(u: &str) -> PcResult<bool> {
    let v = ask(
        "systemctl",
        &["show", "--property=LoadState,ActiveState", u],
    )?;
    if !v.lines().any(|l| l == "LoadState=loaded") {
        return Err(not_here("this service is not installed"));
    }
    Ok(v.lines().any(|l| l == "ActiveState=active"))
}

/// Printing may sleep until the first document arrives, and that is healthy.
fn service(s: Service) -> PcResult<bool> {
    let on = unit_running(unit(s)?)?;
    Ok(on || (s == Service::Printing && unit_running("cups.socket").unwrap_or(false)))
}

pub fn printing() -> Option<bool> {
    service(Service::Printing).ok()
}

pub fn bluetooth(_: &Stop) -> PcResult<Value> {
    let radios = folders("/sys/class/bluetooth");
    // A switch or airplane mode turns the radio off without removing it.
    let blocked = folders("/sys/class/rfkill").iter().any(|r| {
        text(r.join("type")) == "bluetooth"
            && (text(r.join("soft")) == "1" || text(r.join("hard")) == "1")
    });
    Ok(json!({
        "radio": !radios.is_empty(),
        "radio_ok": !radios.is_empty() && !blocked,
        "service_running": service(Service::Bluetooth).ok(),
    }))
}

pub fn battery(_: &Stop) -> PcResult<Value> {
    let Some(b) = folders("/sys/class/power_supply")
        .into_iter()
        .find(|b| text(b.join("type")) == "Battery" && text(b.join("scope")) != "Device")
    else {
        return Ok(json!({"present": false}));
    };
    let plugged = folders("/sys/class/power_supply")
        .iter()
        .filter(|p| text(p.join("type")) != "Battery")
        .any(|p| text(p.join("online")) == "1");
    // "Full" and "Not charging" near 100 % are both normal.
    let charging = match &*text(b.join("status")) {
        "Charging" | "Full" => Some(true),
        "Discharging" | "Not charging" => Some(false),
        _ => None,
    };
    Ok(json!({
        "present": true,
        "health_percent": battery_wear(),
        "charge_percent": text(b.join("capacity")).parse::<u64>().ok(),
        "plugged_in": plugged,
        "charging": charging,
    }))
}

/// Drive health from the system's own drive service, without administrator
/// rights.
pub fn drives(stop: &Stop) -> PcResult<Vec<Value>> {
    let a = "--system --json=short call org.freedesktop.UDisks2 /org/freedesktop/UDisks2 org.freedesktop.DBus.ObjectManager GetManagedObjects";
    let v = tool("busctl", &a.split(' ').collect::<Vec<_>>(), QUICK, stop)?;
    let v: Value =
        serde_json::from_str(&v).map_err(|e| PcError::Failed(format!("unreadable answer: {e}")))?;
    Ok(drive_health(&v["data"][0]))
}

fn drive_health(objects: &Value) -> Vec<Value> {
    let mut out = vec![];
    for o in objects.as_object().into_iter().flat_map(|o| o.values()) {
        let d = &o["org.freedesktop.UDisks2.Drive"];
        let is = |k: &str| d[k]["data"] == true;
        if !d.is_object() || is("Removable") || d["ConnectionBus"]["data"] == "usb" {
            continue;
        }
        let ata = &o["org.freedesktop.UDisks2.Drive.Ata"];
        let nvme = &o["org.freedesktop.UDisks2.NVMe.Controller"];
        let read = |x: &Value| x["SmartUpdated"]["data"].as_u64().unwrap_or(0) > 0;
        let health = if read(ata) {
            if ata["SmartFailing"]["data"] == true {
                "Unhealthy"
            } else {
                "Healthy"
            }
        } else if read(nvme) {
            let worn = nvme["SmartCriticalWarning"]["data"]
                .as_array()
                .into_iter()
                .flatten()
                // Heat alone passes and is no reason to replace a drive.
                .any(|w| ["spare", "degraded", "readonly"].contains(&w.as_str().unwrap_or("")));
            if worn {
                "Warning"
            } else {
                "Healthy"
            }
        } else {
            "Unknown"
        };
        out.push(json!({
            "name": d["Model"]["data"],
            "health": health,
            "gb": d["Size"]["data"].as_u64().unwrap_or(0) / 1_000_000_000,
        }));
    }
    out
}

pub fn read(s: &Setting) -> PcResult<Value> {
    Ok(match s {
        Setting::OutputMuted => json!(muted()?),
        Setting::OutputVolume => {
            let v = volumes(&pactl(&["get-sink-volume", &sink()?])?);
            match v.first() {
                // One number can't bring back a left-right balance.
                Some(a) if v.iter().all(|x| x == a) => json!(a),
                _ => return Err(not_here("left and right have different volumes")),
            }
        }
        Setting::SystemProxy => match &*proxy_mode()? {
            "manual" => json!(true),
            "none" => json!(false),
            _ => return Err(not_here("the proxy is set up automatically")),
        },
        Setting::DnsServers { adapter } => json!(dns(&net(adapter)?.id)?),
        Setting::ServiceRunning { service: s } => json!(service(*s)?),
        _ => return Err(not_here("this setting is only on other systems")),
    })
}

/// A connection with a fixed address has no automatic servers to go back to.
pub fn can(s: &Setting, now: &Value, value: &Value) -> bool {
    match s {
        Setting::DnsServers { adapter } if *value == json!([]) && *now != json!([]) => {
            net(adapter).and_then(|n| field(&n.id, "ipv4.method")) == Ok("auto".into())
        }
        _ => true,
    }
}

pub fn write(s: &Setting, value: &Value) -> PcResult<()> {
    let on = value.as_bool() == Some(true);
    match s {
        Setting::OutputMuted => {
            pactl(&["set-sink-mute", &sink()?, if on { "1" } else { "0" }])?;
        }
        Setting::OutputVolume => {
            pactl(&["set-sink-volume", &sink()?, &format!("{value}%")])?;
        }
        Setting::SystemProxy => {
            let mode = if on { "manual" } else { "none" };
            ask("gsettings", &["set", PROXY, "mode", mode])?;
        }
        Setting::DnsServers { adapter } => {
            let n = net(adapter)?;
            let list: Vec<&str> = value
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let list = list.join(" ");
            let mut a = vec!["connection", "modify", "uuid", &n.id, "ipv4.dns", &list];
            if field(&n.id, "ipv4.method")? == "auto" {
                let only_these = if list.is_empty() { "no" } else { "yes" };
                a.extend(["ipv4.ignore-auto-dns", only_these]);
            }
            tool("nmcli", &a, ASKS, &Stop::default())?;
            tool(
                "nmcli",
                &["device", "reapply", &n.device],
                ASKS,
                &Stop::default(),
            )?;
        }
        Setting::ServiceRunning { service } => {
            let mut a = vec![if on { "start" } else { "stop" }];
            if *service == Service::Printing && !on {
                // Otherwise the next document would start it again.
                a.push("cups.socket");
            }
            a.push(unit(*service)?);
            tool("systemctl", &a, ASKS, &Stop::default())?;
        }
        _ => return Err(not_here("this setting is only on other systems")),
    }
    Ok(())
}

pub fn can_run(a: &Action) -> bool {
    match a {
        Action::RestartService { service: s } => service(*s).is_ok(),
        Action::ClearDnsCache => unit_running("systemd-resolved.service") == Ok(true),
        Action::Set { .. } => false,
    }
}

pub fn run_once(a: &Action) -> PcResult<()> {
    match a {
        Action::RestartService { service } => {
            let a = ["restart", unit(*service)?];
            tool("systemctl", &a, ASKS, &Stop::default()).map(|_| ())
        }
        Action::ClearDnsCache => ask("resolvectl", &["flush-caches"]).map(|_| ()),
        Action::Set { .. } => Err(PcError::Failed("not a one-time action".into())),
    }
}

pub fn settings_page(p: Place) -> (&'static str, &'static str) {
    (
        "gnome-control-center",
        match p {
            Place::Sound => "sound",
            Place::Network => "network",
            Place::Bluetooth => "bluetooth",
            Place::Printers => "printers",
            Place::Battery => "power",
            Place::Updates | Place::Storage => "info-overview",
            Place::StartupApps => "applications",
            Place::Camera => "privacy",
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_computer() {
        for p in super::parts(&Stop::default()).unwrap() {
            println!("{p:?}");
        }
    }

    #[test]
    fn reads_answers_of_the_tools() {
        assert_eq!(
            volumes("Volume: front-left: 26214 /  40% / -23.88 dB,   front-right: 19661 /  30% / -31.37 dB\n        balance -0.25"),
            [40, 30]
        );
        let n = nets("u1:802-11-wireless:wlan0:activated:Home: upstairs\nu2:bridge:docker0:activated:docker0\nu3:802-3-ethernet:eth0:activating:Wired");
        assert_eq!(n.len(), 2);
        assert_eq!((n[0].up, n[1].up), (true, false));
        assert_eq!((&*n[0].device, &*n[0].name), ("wlan0", "Home: upstairs"));
    }

    #[test]
    fn a_warm_or_unread_drive_is_not_failing() {
        let drive = |extra: Value| {
            let mut o = json!({"org.freedesktop.UDisks2.Drive": {
                "Model": {"type": "s", "data": "X"}, "Size": {"type": "t", "data": 512_000_000_000u64},
                "Removable": {"type": "b", "data": false}, "ConnectionBus": {"type": "s", "data": ""}}});
            for (k, v) in extra.as_object().unwrap() {
                o[format!("org.freedesktop.UDisks2.{k}")] = v.clone();
            }
            drive_health(&json!({ "/d": o }))[0]["health"].clone()
        };
        let ata = |t: u64, f: bool| json!({"Drive.Ata": {"SmartUpdated": {"data": t}, "SmartFailing": {"data": f}}});
        let nvme = |w: Value| json!({"NVMe.Controller": {"SmartUpdated": {"data": 5}, "SmartCriticalWarning": {"data": w}}});
        assert_eq!(drive(json!({})), "Unknown");
        assert_eq!(drive(ata(0, true)), "Unknown");
        assert_eq!(drive(ata(9, false)), "Healthy");
        assert_eq!(drive(ata(9, true)), "Unhealthy");
        assert_eq!(drive(nvme(json!(["temperature"]))), "Healthy");
        assert_eq!(drive(nvme(json!(["spare"]))), "Warning");
    }
}
