//! Runs against the real Windows machine. Looks only, unless
//! AUTOMEND_TEST_WRITES is set, which only the disposable CI machine does.
#![cfg(windows)]

use automend_core::action::*;
use automend_core::gate::*;
use automend_core::pc::*;
use automend_core::platform::windows::WindowsPc;
use automend_core::store::Store;
use serde_json::{json, Value};
use std::sync::Arc;

#[test]
fn every_look_works() {
    let stop = Stop::default();
    for c in [
        Check::SystemInfo,
        Check::Internet,
        Check::Proxy,
        Check::Dns,
        Check::Audio,
        Check::Equalizer,
        Check::Performance,
        Check::StartupApps,
        Check::DiskHealth,
        Check::RecentUpdates,
        Check::SystemErrors,
        Check::Battery,
        Check::HardwareErrors,
        Check::ProblemDevices,
        Check::Printers,
        Check::Bluetooth,
        Check::Specs,
    ] {
        let r = WindowsPc.check(&c, &stop);
        println!("{c:?}: {r:?}");
        assert!(r.is_ok(), "{c:?}: {r:?}");
    }
    let dns = WindowsPc.check(&Check::Dns, &stop).unwrap();
    assert!(dns["adapters"].is_array());
    let specs = WindowsPc.check(&Check::Specs, &stop).unwrap();
    let specs = automend_core::upgrade::Specs::from_reading(&specs).expect("readable specs");
    assert!(specs.drives.iter().any(|d| d.system), "{specs:?}");
    let net = WindowsPc.check(&Check::Internet, &stop).unwrap();
    assert_eq!(net["finds_names"], true, "{net}");
}

#[test]
fn parts_are_the_same_twice() {
    use automend_core::parts::*;
    let stop = Stop::default();
    let pause = std::time::Duration::from_millis(200);
    let a = read(&WindowsPc, &stop, pause).unwrap();
    println!("{a:#?}");
    assert!(a.iter().any(|p| p.kind == Kind::Processor));
    assert!(a.iter().any(|p| p.kind == Kind::Motherboard));
    let record = Record {
        version: 1,
        time: 0,
        pc: "CI".into(),
        restarted: true,
        parts: a,
    };
    let r = compare(&record, &read(&WindowsPc, &stop, pause).unwrap());
    assert!(
        r.lines
            .iter()
            .all(|l| matches!(l.answer, Answer::Same | Answer::CantTell)),
        "{r:#?}"
    );
}

fn there_and_back(setting: Setting, value: Value) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Gate::new(
        Arc::new(WindowsPc),
        Arc::new(Store::open(dir.path()).unwrap()),
    );
    let before = WindowsPc.read(&setting).unwrap();
    let p = gate
        .propose(
            "ci",
            Action::Set {
                setting: setting.clone(),
                value: value.clone(),
            },
        )
        .unwrap();
    let f = p.fingerprint.clone();
    let c = gate
        .apply(p, &f)
        .unwrap_or_else(|e| panic!("{setting:?}: {e}"));
    assert_eq!(WindowsPc.read(&setting).unwrap(), value);
    gate.undo(&c.id)
        .unwrap_or_else(|e| panic!("undo {setting:?}: {e}"));
    assert_eq!(WindowsPc.read(&setting).unwrap(), before);
}

#[test]
fn real_changes_and_undo() {
    if std::env::var("AUTOMEND_TEST_WRITES").is_err() {
        return;
    }
    let flip = |s: &Setting| json!(WindowsPc.read(s).unwrap() != true);
    there_and_back(Setting::SystemProxy, flip(&Setting::SystemProxy));

    let ok = std::process::Command::new("reg")
        .args([
            "add",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v",
            "AutoMend [Test] 'app'",
            "/d",
            "notepad.exe",
            "/f",
        ])
        .status()
        .unwrap();
    assert!(ok.success());
    there_and_back(
        Setting::StartupApp {
            name: "AutoMend [Test] 'app'".into(),
        },
        json!(false),
    );

    let now = WindowsPc.read(&Setting::PowerPlan).unwrap();
    let other = if now == PLAN_HIGH {
        PLAN_BALANCED
    } else {
        PLAN_HIGH
    };
    there_and_back(Setting::PowerPlan, json!(other));

    let audio = Setting::ServiceRunning {
        service: Service::Audio,
    };
    let target = flip(&audio);
    there_and_back(audio, target);

    let dns = WindowsPc.check(&Check::Dns, &Stop::default()).unwrap();
    if let Some(a) = dns["adapters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["connected"] == true)
    {
        let adapter = a["name"].as_str().unwrap().to_string();
        there_and_back(
            Setting::DnsServers { adapter },
            json!(["1.1.1.1", "1.0.0.1"]),
        );
    }
}
