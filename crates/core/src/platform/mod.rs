//! Real PCs. Looks that work the same everywhere live here; Windows adds its
//! own looks and is the only system with fixes in this version.

#[cfg(all(unix, not(target_os = "macos")))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
pub mod windows;

#[cfg(not(windows))]
use crate::parts::Part;
use crate::pc::*;
use serde_json::{json, Value};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub fn this_pc() -> std::sync::Arc<dyn Pc> {
    #[cfg(windows)]
    return std::sync::Arc::new(windows::WindowsPc);
    #[cfg(not(windows))]
    return std::sync::Arc::new(OtherPc);
}

/// macOS and Linux: looks only.
#[cfg(not(windows))]
pub struct OtherPc;

#[cfg(not(windows))]
impl Pc for OtherPc {
    fn check(&self, check: &Check, stop: &Stop) -> PcResult<Value> {
        if *check == Check::Specs {
            #[cfg(target_os = "macos")]
            return macos::specs(stop);
            #[cfg(not(target_os = "macos"))]
            return bounded(stop, Duration::from_secs(20), linux::specs);
        }
        common(check, None, stop).unwrap_or_else(|| {
            Err(PcError::NotAvailable(
                "this check works on Windows only for now".into(),
            ))
        })
    }
    fn read(&self, _: &crate::action::Setting) -> PcResult<Value> {
        Err(PcError::NotAvailable(
            "fixes work on Windows only for now".into(),
        ))
    }
    fn parts(&self, stop: &Stop) -> PcResult<Vec<Part>> {
        #[cfg(target_os = "macos")]
        return macos::parts(stop);
        #[cfg(not(target_os = "macos"))]
        bounded(stop, Duration::from_secs(20), linux::parts)
    }
    fn supports(&self, _: &crate::action::Action) -> bool {
        false
    }
    fn write(
        &self,
        _: &crate::gate::Permit,
        _: &crate::action::Setting,
        _: &Value,
        _: &Value,
    ) -> PcResult<()> {
        Err(PcError::NotAvailable(
            "fixes work on Windows only for now".into(),
        ))
    }
    fn run(&self, _: &crate::gate::Permit, _: &crate::action::Action) -> PcResult<()> {
        Err(PcError::NotAvailable(
            "fixes work on Windows only for now".into(),
        ))
    }
}

/// Opens a web page in the user's own browser. Callers pass only addresses
/// that this app wrote itself.
pub fn browse(url: &str) -> PcResult<()> {
    if !url.starts_with("https://") {
        return Err(PcError::Failed("not a web address".into()));
    }
    #[cfg(windows)]
    {
        windows::browse(url);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let exe = if cfg!(target_os = "macos") {
            "/usr/bin/open"
        } else {
            "xdg-open"
        };
        Command::new(exe)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|_| PcError::Failed("The browser could not be opened.".into()))
    }
}

/// Runs work that may block and gives up on stop or timeout.
pub(crate) fn bounded<T: Send + 'static>(
    stop: &Stop,
    limit: Duration,
    work: impl FnOnce() -> T + Send + 'static,
) -> PcResult<T> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(work());
    });
    let end = Instant::now() + limit;
    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(v) => return Ok(v),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(PcError::Failed("the check crashed".into()))
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if stop.is_set() {
                    return Err(PcError::Stopped);
                }
                if Instant::now() >= end {
                    return Err(PcError::TimedOut);
                }
            }
        }
    }
}

/// Runs one fixed program with a time limit. Never goes through a shell.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn run(mut cmd: Command, stop: &Stop, limit: Duration) -> PcResult<String> {
    use std::io::Read;
    let fail = |e: std::io::Error| PcError::Failed(e.to_string());
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(fail)?;
    // Read both pipes on their own threads, or a chatty program would block.
    let mut out = child.stdout.take().expect("piped");
    let mut err = child.stderr.take().expect("piped");
    let out = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = out.read_to_end(&mut b);
        b
    });
    let err = std::thread::spawn(move || {
        let mut b = vec![];
        let _ = err.read_to_end(&mut b);
        b
    });
    let end = Instant::now() + limit;
    let status = loop {
        if let Some(s) = child.try_wait().map_err(fail)? {
            break s;
        }
        let why = if stop.is_set() {
            Some(PcError::Stopped)
        } else if Instant::now() >= end {
            Some(PcError::TimedOut)
        } else {
            None
        };
        if let Some(e) = why {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let text = |h: std::thread::JoinHandle<Vec<u8>>| {
        String::from_utf8_lossy(&h.join().unwrap_or_default())
            .trim()
            .to_string()
    };
    let (out, err) = (text(out), text(err));
    if status.success() {
        Ok(out)
    } else {
        Err(PcError::Failed(
            err.lines()
                .next()
                .unwrap_or("the command failed")
                .to_string(),
        ))
    }
}

/// Checks that need nothing system-specific. `proxy` is the active proxy, if
/// the system could tell. `None` when the check is not a common one.
pub(crate) fn common(check: &Check, proxy: Option<String>, stop: &Stop) -> Option<PcResult<Value>> {
    let slow = Duration::from_secs(25);
    Some(match check {
        Check::Internet => bounded(stop, slow, move || internet(proxy)),
        Check::Performance => bounded(stop, slow, performance),
        Check::SystemInfo => bounded(stop, slow, || {
            use sysinfo::System;
            let s = System::new_all();
            json!({
                "os": System::long_os_version(),
                "processor": s.cpus().first().map(|c| c.brand().trim().to_string()),
                "memory_gb": (s.total_memory() as f64 / 1e9).round(),
            })
        }),
        _ => return None,
    })
}

/// Percent of its first capacity that a battery still holds. Drivers sometimes
/// report nonsense, and then the answer is "unknown", never a guess.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn wear(design: u64, full: u64) -> Option<u64> {
    let p = (full * 100).checked_div(design)?;
    (3..=130).contains(&p).then(|| p.min(100))
}

pub(crate) fn answers(addr: &str) -> bool {
    let limit = Duration::from_secs(3);
    addr.to_socket_addrs()
        .map(|a| {
            a.take(3)
                .any(|a: SocketAddr| TcpStream::connect_timeout(&a, limit).is_ok())
        })
        .unwrap_or(false)
}

fn internet(proxy: Option<String>) -> Value {
    // Well-known addresses, reached without any name lookup.
    let route = ["1.1.1.1:443", "8.8.8.8:443", "9.9.9.9:443"]
        .iter()
        .any(|a| answers(a));
    let names = ["example.com:443", "www.microsoft.com:443"]
        .iter()
        .filter(|h| h.to_socket_addrs().is_ok_and(|mut a| a.next().is_some()))
        .count();
    let page = |via: Option<&str>| -> bool {
        let p = match via.map(|v| ureq::Proxy::new(&format!("http://{v}"))) {
            None => None,
            Some(Ok(p)) => Some(p),
            Some(Err(_)) => return false,
        };
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(6)))
            .proxy(p)
            .build()
            .into();
        agent
            .get("http://www.msftconnecttest.com/connecttest.txt")
            .call()
            .ok()
            .and_then(|mut r| r.body_mut().read_to_string().ok())
            .is_some_and(|t| t.contains("Microsoft Connect Test"))
    };
    json!({
        "reaches_internet": route,
        "finds_names": names > 0,
        "apps_can_browse": page(proxy.as_deref()),
    })
}

fn performance() -> Value {
    use sysinfo::*;
    let mut s = System::new_all();
    std::thread::sleep(Duration::from_millis(1200));
    s.refresh_all();
    let cores = s.cpus().len().max(1) as f32;
    // Group helper processes, so a browser shows up once.
    let mut apps: std::collections::BTreeMap<String, (u64, f32)> = Default::default();
    for p in s.processes().values().filter(|p| p.thread_kind().is_none()) {
        let e = apps
            .entry(p.name().to_string_lossy().into_owned())
            .or_default();
        e.0 += p.memory();
        e.1 += p.cpu_usage() / cores;
    }
    apps.retain(|n, _| n != "System Idle Process" && n != "Idle" && !n.is_empty());
    let mut list: Vec<_> = apps.into_iter().collect();
    list.sort_by_key(|(_, (m, _))| std::cmp::Reverse(*m));
    let mem: Vec<_> = list
        .iter()
        .take(5)
        .map(|(n, (m, _))| json!({"name": n, "mb": m / 1_000_000}))
        .collect();
    list.sort_by(|a, b| b.1 .1.total_cmp(&a.1 .1));
    let cpu: Vec<_> = list
        .iter()
        .take(5)
        .map(|(n, (_, c))| json!({"name": n, "percent": c.round()}))
        .collect();

    let root = if cfg!(windows) {
        std::env::var("SystemDrive").unwrap_or("C:".into()) + "\\"
    } else {
        "/".into()
    };
    let disks = Disks::new_with_refreshed_list();
    let free = disks
        .iter()
        .find(|d| d.mount_point() == std::path::Path::new(&root) && d.total_space() > 0)
        .map(|d| d.available_space() * 100 / d.total_space());
    json!({
        "cpu_percent": s.global_cpu_usage().round() as u64,
        "memory_percent": s.used_memory() * 100 / s.total_memory().max(1),
        "system_drive_free_percent": free,
        "uptime_days": System::uptime() / 86_400,
        "top_memory": mem,
        "top_cpu": cpu,
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn commands_time_out_and_stop() {
        let mut c = Command::new("sleep");
        c.arg("20");
        let t = Instant::now();
        assert_eq!(
            run(c, &Stop::default(), Duration::from_millis(200)),
            Err(PcError::TimedOut)
        );
        let stop = Stop::default();
        let s = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            s.set()
        });
        let mut c = Command::new("sleep");
        c.arg("20");
        assert_eq!(
            run(c, &stop, Duration::from_secs(10)),
            Err(PcError::Stopped)
        );
        assert!(t.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn odd_battery_numbers_are_not_trusted() {
        assert_eq!(wear(40_000, 20_000), Some(50));
        assert_eq!(wear(40_000, 41_000), Some(100));
        assert_eq!(wear(0, 20_000), None);
        assert_eq!(wear(40_000, 0), None);
        assert_eq!(wear(4, 40_000), None);
    }

    #[test]
    fn performance_reads_this_machine() {
        let v = performance();
        assert!(v["memory_percent"].as_u64().unwrap() <= 100);
        assert!(!v["top_memory"].as_array().unwrap().is_empty());
    }
}
