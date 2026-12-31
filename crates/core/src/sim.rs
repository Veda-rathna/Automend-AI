//! The practice PC: faults behave like real ones, and fixes really change the
//! measurements. Used by the tests and by the app's practice mode.

use crate::action::*;
use crate::gate::Permit;
use crate::parts::{Kind, Part};
use crate::pc::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    None,
    DeadProxy,
    /// The proxy is dead too, but the DNS server is the reason sites still fail.
    ProxyAndDns,
    Muted,
    /// The example from the project brief.
    RearSpeakers,
    FailingDrive,
    WornBattery,
    Crashes,
    PrintingStopped,
    LowDisk,
    CameraDeviceError,
}

pub struct SimPc {
    fault: Fault,
    state: Mutex<BTreeMap<String, Value>>,
    /// Every change that reached the PC, for the tests.
    pub writes: Mutex<Vec<String>>,
    /// Text that shows up in the system log.
    pub log_text: Mutex<String>,
    /// Pretend that Windows ignores writes.
    pub ignore_writes: Mutex<bool>,
    pub parts: Mutex<Vec<Part>>,
}

fn key(s: &Setting) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

pub const ADAPTER: &str = "Wi-Fi";

impl SimPc {
    pub fn new(fault: Fault) -> Self {
        let pc = Self {
            fault,
            state: Mutex::default(),
            writes: Mutex::default(),
            log_text: Mutex::new("The driver \\Driver\\WudfRd failed to load.".into()),
            ignore_writes: Mutex::new(false),
            parts: Mutex::new(vec![
                Part::new(Kind::Drive, "Practice SSD 512GB", "S5GXNF0R718234", "nvme"),
                Part::new(Kind::Memory, "8 GB Practice RAM", "4A7C21D9", "smbios"),
                Part::new(
                    Kind::Motherboard,
                    "Practice board",
                    "PKLWD0B8JFX3C1",
                    "smbios",
                ),
                Part::new(Kind::Battery, "Practice battery", "To be filled", "report"),
                Part::new(Kind::Wifi, "Practice Wi-Fi 6", "A4B1C1927F3E", "adapter"),
                Part::new(Kind::Processor, "Practice processor", "", "system"),
            ]),
        };
        let proxy = matches!(fault, Fault::DeadProxy | Fault::ProxyAndDns);
        let dns = if fault == Fault::ProxyAndDns {
            json!(["10.0.0.99"])
        } else {
            json!([])
        };
        pc.poke(&Setting::SystemProxy, json!(proxy));
        pc.poke(
            &Setting::DnsServers {
                adapter: ADAPTER.into(),
            },
            dns,
        );
        for service in [
            Service::Audio,
            Service::Wifi,
            Service::Dhcp,
            Service::Printing,
            Service::Bluetooth,
        ] {
            let on = service != Service::Printing || fault != Fault::PrintingStopped;
            pc.poke(&Setting::ServiceRunning { service }, json!(on));
        }
        pc.poke(&Setting::OutputMuted, json!(fault == Fault::Muted));
        pc.poke(&Setting::OutputVolume, json!(60));
        pc.poke(&Setting::PowerPlan, json!(PLAN_BALANCED));
        pc.poke(
            &Setting::StartupApp {
                name: "Spotify".into(),
            },
            json!(true),
        );
        pc.poke(&Setting::EqualizerConfig, json!(""));
        pc
    }

    /// Changes the state behind AutoMend's back, like the user or another app.
    pub fn poke(&self, s: &Setting, v: Value) {
        self.state.lock().unwrap().insert(key(s), v);
    }

    pub fn peek(&self, s: &Setting) -> Value {
        self.state
            .lock()
            .unwrap()
            .get(&key(s))
            .cloned()
            .unwrap_or(Value::Null)
    }

    /// Puts another part in, like a workshop would.
    pub fn swap(&self, kind: Kind, name: &str, serial: &str) {
        let mut all = self.parts.lock().unwrap();
        if let Some(p) = all.iter_mut().find(|p| p.kind == kind) {
            *p = Part::new(kind, name, serial, &p.how.clone());
        }
    }

    pub fn write_count(&self) -> usize {
        self.writes.lock().unwrap().len()
    }

    fn on(&self, s: &Setting) -> bool {
        self.peek(s) == true
    }

    fn internet(&self) -> Value {
        let names = self.peek(&Setting::DnsServers {
            adapter: ADAPTER.into(),
        }) != json!(["10.0.0.99"]);
        json!({
            "reaches_internet": true,
            "finds_names": names,
            "apps_can_browse": names && !self.on(&Setting::SystemProxy),
        })
    }

    /// Stereo music on a 5.1 set. Rears only sound when the equalizer copies
    /// the fronts to them.
    fn levels(&self, tone: Option<u8>) -> Value {
        const NAMES: [&str; 6] = [
            "Front left",
            "Front right",
            "Center",
            "Subwoofer",
            "Rear left",
            "Rear right",
        ];
        let eq = self.peek(&Setting::EqualizerConfig);
        let copied = eq.as_str().unwrap_or("").contains("Copy: RL=L RR=R");
        let vol = self.peek(&Setting::OutputVolume).as_f64().unwrap_or(0.0) / 100.0;
        let vol = if self.on(&Setting::OutputMuted) {
            0.0
        } else {
            vol
        };
        let list: Vec<Value> = NAMES
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let l = match (tone, i) {
                    (Some(c), i) => f64::from(u8::from(c as usize == i)) * 0.5,
                    (None, 0 | 1) => 0.8,
                    (None, 3) => 0.5,
                    (None, 4 | 5) if copied => 0.8,
                    _ => 0.0,
                };
                json!({"name": n, "level": (l * vol * 100.0).round() / 100.0})
            })
            .collect();
        json!({ "channels": list })
    }
}

impl Pc for SimPc {
    fn check(&self, check: &Check, stop: &Stop) -> PcResult<Value> {
        if stop.is_set() {
            return Err(PcError::Stopped);
        }
        Ok(match check {
            Check::SystemInfo => {
                json!({"maker": "HP", "model": "Practice laptop", "laptop": true, "os": "Windows 11", "memory_gb": 8})
            }
            Check::Internet => self.internet(),
            Check::Proxy => {
                let on = self.on(&Setting::SystemProxy);
                json!({"enabled": on, "server": "10.0.0.50:8080", "server_answers": if on { json!(false) } else { Value::Null }})
            }
            Check::Dns => json!({
                "wifi_service_running": self.on(&Setting::ServiceRunning { service: Service::Wifi }),
                "adapters": [{"name": ADAPTER, "connected": true, "dns": self.peek(&Setting::DnsServers { adapter: ADAPTER.into() })}],
            }),
            Check::Audio => json!({
                "service_running": self.on(&Setting::ServiceRunning { service: Service::Audio }),
                "has_output": true,
                "device": "Speakers (Practice Audio)",
                "channels": if self.fault == Fault::RearSpeakers { 6 } else { 2 },
                "muted": self.on(&Setting::OutputMuted),
                "volume": self.peek(&Setting::OutputVolume),
            }),
            Check::SpeakerTone { channel } => self.levels(Some(*channel)),
            Check::SpeakerLevels => self.levels(None),
            Check::Equalizer => {
                json!({"installed": self.fault == Fault::RearSpeakers, "config": self.peek(&Setting::EqualizerConfig)})
            }
            Check::Performance => json!({
                "cpu_percent": 12,
                "memory_percent": 61,
                "system_drive_free_percent": if self.fault == Fault::LowDisk { 6 } else { 40 },
                "uptime_days": 2,
                "power_plan": self.peek(&Setting::PowerPlan),
                "top_memory": [{"name": "chrome.exe", "mb": 1900}],
                "top_cpu": [{"name": "chrome.exe", "percent": 6}],
            }),
            Check::StartupApps => {
                json!({"apps": [{"name": "Spotify", "enabled": self.on(&Setting::StartupApp { name: "Spotify".into() })}]})
            }
            Check::DiskHealth => {
                json!({"drives": [{"name": "Practice SSD 512GB", "health": if self.fault == Fault::FailingDrive { "Warning" } else { "Healthy" }}]})
            }
            Check::Battery => {
                let full = if self.fault == Fault::WornBattery {
                    18_000
                } else {
                    39_000
                };
                json!({"present": true, "design": 41_000, "full": full, "health_percent": full * 100 / 41_000,
                    "charge_percent": 64, "plugged_in": false, "charging": false})
            }
            Check::HardwareErrors => {
                let n = if self.fault == Fault::Crashes { 4 } else { 0 };
                json!({"days": 30, "hardware_faults": n, "crashes": n, "power_losses": 0})
            }
            Check::ProblemDevices => {
                let devices = if self.fault == Fault::CameraDeviceError {
                    json!([{"name": "Integrated Webcam", "kind": "Camera", "code": 43}])
                } else {
                    json!([])
                };
                json!({"devices": devices})
            }
            Check::Printers => json!({
                "service_running": self.on(&Setting::ServiceRunning { service: Service::Printing }),
                "printers": [{"name": "Practice Printer", "default": true, "offline": false, "waiting": 1}],
            }),
            Check::Bluetooth => json!({
                "service_running": self.on(&Setting::ServiceRunning { service: Service::Bluetooth }),
                "radio": true, "radio_ok": true,
            }),
            Check::Specs => json!({
                "laptop": true, "maker": "HP", "model": "HP Practice 15-ab100", "processor": "Practice processor",
                "graphics": ["Practice graphics"], "sticks": [{"gb": 8, "ddr": "DDR4"}],
                "drives": [{"name": "Practice hard disk", "kind": "HDD", "bus": "SATA", "gb": 1000, "system": true}],
                "free_percent": 40, "memory_percent": 86, "battery_percent": 58,
            }),
            Check::RecentUpdates => {
                let updates = if matches!(self.fault, Fault::Crashes | Fault::LowDisk) {
                    json!([
                        {"date": "2026-12-28", "text": "2026-12 Cumulative Update for Windows 11"},
                        {"date": "2026-12-21", "text": "Security Intelligence Update for Microsoft Defender"}
                    ])
                } else {
                    json!([])
                };
                json!({"updates": updates})
            }
            Check::SystemErrors => json!({"errors": [{"text": *self.log_text.lock().unwrap()}]}),
        })
    }

    fn read(&self, setting: &Setting) -> PcResult<Value> {
        match self.peek(setting) {
            Value::Null => Err(PcError::NotAvailable("no such setting".into())),
            v => Ok(v),
        }
    }

    fn parts(&self, _: &Stop) -> PcResult<Vec<Part>> {
        Ok(self.parts.lock().unwrap().clone())
    }

    fn supports(&self, action: &Action) -> bool {
        action.setting().is_none_or(|s| !self.peek(s).is_null())
    }

    fn write(
        &self,
        _: &Permit,
        setting: &Setting,
        expected: &Value,
        value: &Value,
    ) -> PcResult<()> {
        if self.peek(setting) != *expected {
            return Err(PcError::Failed("state changed".into()));
        }
        self.writes
            .lock()
            .unwrap()
            .push(format!("{} = {value}", key(setting)));
        if !*self.ignore_writes.lock().unwrap() {
            self.poke(setting, value.clone());
        }
        Ok(())
    }

    fn run(&self, _: &Permit, action: &Action) -> PcResult<()> {
        self.writes.lock().unwrap().push(format!("{action:?}"));
        Ok(())
    }
}
