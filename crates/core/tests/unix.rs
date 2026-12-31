//! Runs on real macOS and Linux systems. The changes only run on CI runners.
#![cfg(unix)]

use automend_core::action::*;
use automend_core::gate::Gate;
use automend_core::pc::*;
use automend_core::platform::unix::UnixPc;
use automend_core::store::Store;
use serde_json::{json, Value};
use std::sync::Arc;

const CHECKS: [Check; 10] = [
    Check::SystemInfo,
    Check::Internet,
    Check::Performance,
    Check::Proxy,
    Check::Dns,
    Check::Audio,
    Check::Battery,
    Check::DiskHealth,
    Check::Printers,
    Check::Bluetooth,
];

#[test]
fn looks_work_or_say_that_they_cannot() {
    let stop = Stop::default();
    for c in CHECKS {
        let r = UnixPc.check(&c, &stop);
        println!("{c:?}: {r:?}");
        // A small Linux system may lack sound, NetworkManager or a drive service.
        let may_lack = cfg!(target_os = "linux")
            && matches!(
                c,
                Check::Proxy | Check::Dns | Check::Audio | Check::DiskHealth
            );
        assert!(r.is_ok() || may_lack, "{c:?}: {r:?}");
    }
}

fn there_and_back(setting: Setting, value: Value) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Gate::new(Arc::new(UnixPc), Arc::new(Store::open(dir.path()).unwrap()));
    let before = UnixPc.read(&setting).unwrap();
    let p = gate
        .propose(
            "ci",
            Action::Set {
                setting: setting.clone(),
                value: value.clone(),
            },
        )
        .unwrap_or_else(|e| panic!("{setting:?}: {e}"));
    let f = p.fingerprint.clone();
    let c = gate
        .apply(p, &f)
        .unwrap_or_else(|e| panic!("{setting:?}: {e}"));
    assert_eq!(UnixPc.read(&setting).unwrap(), value);
    gate.undo(&c.id)
        .unwrap_or_else(|e| panic!("undo {setting:?}: {e}"));
    assert_eq!(UnixPc.read(&setting).unwrap(), before);
    println!("changed and undone: {setting:?}");
}

#[test]
fn real_changes_and_undo() {
    if std::env::var("AUTOMEND_TEST_WRITES").is_err() {
        return;
    }
    match UnixPc.read(&Setting::OutputMuted) {
        Ok(now) => there_and_back(Setting::OutputMuted, json!(now != true)),
        Err(e) => println!("no mute here: {e}"),
    }
    match UnixPc.read(&Setting::OutputVolume) {
        Ok(now) => there_and_back(
            Setting::OutputVolume,
            json!(if now == 40 { 30 } else { 40 }),
        ),
        Err(e) => println!("no volume here: {e}"),
    }
    match UnixPc.read(&Setting::SystemProxy) {
        Ok(now) => there_and_back(Setting::SystemProxy, json!(now != true)),
        Err(e) => println!("no desktop proxy here: {e}"),
    }
    let dns = UnixPc.check(&Check::Dns, &Stop::default());
    let adapter = dns.as_ref().ok().and_then(|d| {
        let a = d["adapters"].as_array()?;
        Some(
            a.iter().find(|a| a["connected"] == true)?["name"]
                .as_str()?
                .to_string(),
        )
    });
    let Some(adapter) = adapter else {
        if cfg!(target_os = "macos") {
            panic!("no network found: {dns:?}");
        }
        return;
    };
    there_and_back(
        Setting::DnsServers {
            adapter: adapter.clone(),
        },
        json!(["1.1.1.1", "1.0.0.1"]),
    );
    if cfg!(target_os = "macos") {
        let set = |a: &[&str]| {
            let ok = std::process::Command::new("sudo")
                .arg("/usr/sbin/networksetup")
                .args(a)
                .status();
            assert!(ok.unwrap().success());
        };
        set(&["-setsecurewebproxy", &adapter, "127.0.0.1", "9"]);
        let p = UnixPc.check(&Check::Proxy, &Stop::default()).unwrap();
        println!("{p}");
        assert_eq!(p["server_answers"], false);
        assert_eq!(p["adapter"], adapter.as_str());
        let s = Setting::NetworkProxy {
            adapter: adapter.clone(),
        };
        assert_eq!(UnixPc.read(&s).unwrap(), json!(["secure_web"]));
        there_and_back(s, json!([]));
        set(&["-setsecurewebproxystate", &adapter, "off"]);
    }
}
