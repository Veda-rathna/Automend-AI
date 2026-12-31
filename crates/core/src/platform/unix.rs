//! What macOS and Linux have in common. The details live in `macos.rs` and
//! `linux.rs`.

#[cfg(not(target_os = "macos"))]
use super::linux as sys;
#[cfg(target_os = "macos")]
use super::macos as sys;
use super::{answers, bounded, common, run};
use crate::action::*;
use crate::case::Place;
use crate::gate::Permit;
use crate::parts::Part;
use crate::pc::*;
use serde_json::{json, Value};
use std::process::{Command, Stdio};
use std::time::Duration;

pub struct UnixPc;

pub(super) const QUICK: Duration = Duration::from_secs(20);
/// Long enough to type a password into the system's own prompt.
pub(super) const ASKS: Duration = Duration::from_secs(120);

/// Runs one program with fixed words. Values are always separate arguments,
/// never part of a command line.
pub(super) fn tool(exe: &str, args: &[&str], limit: Duration, stop: &Stop) -> PcResult<String> {
    let mut c = Command::new(exe);
    // Answers in English, so they can be read.
    c.args(args).env("LC_ALL", "C");
    run(c, stop, limit)
}

pub(super) fn ask(exe: &str, args: &[&str]) -> PcResult<String> {
    tool(exe, args, QUICK, &Stop::default())
}

pub(super) fn not_here(what: &str) -> PcError {
    PcError::NotAvailable(what.into())
}

/// Both systems print with CUPS.
fn printers(stop: &Stop) -> PcResult<Vec<Value>> {
    let q = |a: &[&str]| tool("/usr/bin/lpstat", a, QUICK, stop);
    // It reports an error when there is no printer at all.
    let all = q(&["-e"]).unwrap_or_default();
    let state = q(&["-p"]).unwrap_or_default();
    let jobs = q(&["-o"]).unwrap_or_default();
    let default = q(&["-d"]).unwrap_or_default();
    Ok(printer_list(&all, &state, &jobs, &default))
}

fn printer_list(all: &str, state: &str, jobs: &str, default: &str) -> Vec<Value> {
    all.lines()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(|n| {
            let waiting = jobs
                .lines()
                .filter_map(|l| l.split_whitespace().next()?.rsplit_once('-'))
                .filter(|(name, _)| *name == n)
                .count();
            let paused = state
                .lines()
                .any(|l| l.starts_with(&format!("printer {n} disabled")));
            json!({
                "name": n,
                "default": default.ends_with(&format!(": {n}")),
                "offline": paused,
                "waiting": waiting,
            })
        })
        .collect()
}

impl Pc for UnixPc {
    fn check(&self, check: &Check, stop: &Stop) -> PcResult<Value> {
        match check {
            Check::Internet => {
                let via = sys::proxy(stop)
                    .ok()
                    .filter(|p| p["enabled"] == true)
                    .and_then(|p| p["server"].as_str().map(String::from));
                common(check, via, stop).expect("common check")
            }
            Check::Proxy => {
                let mut p = sys::proxy(stop)?;
                p["server_answers"] = match (p["enabled"] == true, p["server"].as_str()) {
                    (true, Some(a)) => {
                        let a = a.to_string();
                        json!(bounded(stop, QUICK, move || answers(&a))?)
                    }
                    _ => Value::Null,
                };
                Ok(p)
            }
            Check::Dns => Ok(json!({ "adapters": sys::adapters(stop)? })),
            Check::Audio => sys::audio(stop),
            Check::Battery => sys::battery(stop),
            Check::DiskHealth => Ok(json!({ "drives": sys::drives(stop)? })),
            Check::Printers => Ok(json!({
                "service_running": sys::printing(),
                "printers": printers(stop)?,
            })),
            Check::Bluetooth => sys::bluetooth(stop),
            Check::Specs => sys::specs(stop),
            _ => common(check, None, stop)
                .unwrap_or_else(|| Err(not_here("this check needs Windows for now"))),
        }
    }

    fn read(&self, setting: &Setting) -> PcResult<Value> {
        let v = sys::read(setting)?;
        // A state that could not be put back exactly must not be changed.
        setting
            .check_shape(&v)
            .map_err(|_| not_here("this setting is in a state that can't be undone safely"))?;
        Ok(v)
    }

    fn parts(&self, stop: &Stop) -> PcResult<Vec<Part>> {
        sys::parts(stop)
    }

    fn supports(&self, action: &Action) -> bool {
        match action {
            Action::Set { setting, value } => self
                .read(setting)
                .is_ok_and(|now| sys::can(setting, &now, value)),
            other => sys::can_run(other),
        }
    }

    fn write(
        &self,
        _: &Permit,
        setting: &Setting,
        expected: &Value,
        value: &Value,
    ) -> PcResult<()> {
        setting.check_shape(value).map_err(PcError::Failed)?;
        if self.read(setting)? != *expected {
            return Err(PcError::Failed(
                "the setting changed in the meantime".into(),
            ));
        }
        sys::write(setting, value)
    }

    fn run(&self, _: &Permit, action: &Action) -> PcResult<()> {
        sys::run_once(action)
    }
}

/// Opens a page of the system settings.
pub fn open(place: Place) -> PcResult<()> {
    let (exe, arg) = sys::settings_page(place);
    Command::new(exe)
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|_| PcError::Failed("Please open your system settings yourself.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_printer_lists() {
        let l = printer_list(
            "HP_Laser-1\nCanon",
            "printer HP_Laser-1 is idle.  enabled since Mon\nprinter Canon disabled since Tue -\n\treason",
            "HP_Laser-1-12   ana  1024 Mon\nHP_Laser-1-13   ana  1024 Mon",
            "system default destination: Canon",
        );
        assert_eq!(l[0]["waiting"], 2);
        assert_eq!(l[0]["offline"], false);
        assert_eq!(l[1]["waiting"], 0);
        assert_eq!(l[1]["offline"], true);
        assert_eq!(l[1]["default"], true);
        assert!(printer_list("", "", "", "").is_empty());
    }
}
