//! Linux looks. Everything here is readable without administrator rights.

use crate::parts::{Kind, Part};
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
pub fn parts() -> Vec<Part> {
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

/// The type and size of single memory sticks need administrator rights, so
/// they stay unknown.
pub fn specs() -> Value {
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
    let battery = folders("/sys/class/power_supply")
        .into_iter()
        .filter(|b| text(b.join("type")) == "Battery" && text(b.join("scope")) != "Device")
        .find_map(|b| {
            let n = |k: &str| text(b.join(k)).parse::<u64>().ok();
            let (d, f) = n("energy_full_design")
                .zip(n("energy_full"))
                .or(n("charge_full_design").zip(n("charge_full")))?;
            super::wear(d, f)
        });
    let perf = super::performance();
    json!({
        "laptop": laptop(),
        "maker": text("/sys/class/dmi/id/sys_vendor"),
        "model": text("/sys/class/dmi/id/product_name"),
        "processor": cpu.lines().find_map(|l| l.strip_prefix("model name")?.split_once(':')).map(|x| x.1.trim()).unwrap_or(""),
        "drives": drives,
        "free_percent": perf["system_drive_free_percent"],
        "memory_percent": perf["memory_percent"],
        "battery_percent": battery,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_this_computer() {
        for p in super::parts() {
            println!("{p:?}");
        }
    }
}
