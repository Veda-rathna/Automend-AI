//! macOS looks, through Apple's own report program.

use super::run;
use crate::parts::{Kind, Part};
use crate::pc::*;
use serde_json::Value;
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

#[cfg(test)]
mod tests {
    #[test]
    fn reads_this_mac() {
        let p = super::parts(&crate::pc::Stop::default()).unwrap();
        println!("{p:#?}");
        assert!(!p.is_empty());
    }
}
