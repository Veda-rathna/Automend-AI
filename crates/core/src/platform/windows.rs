//! Windows looks and fixes.
//!
//! PowerShell scripts here are fixed text. Anything variable goes in through
//! environment variables, so a strange adapter or app name can never become
//! part of a command.

use super::{answers, bounded, common, run, wear};
use crate::action::*;
use crate::gate::Permit;
use crate::parts::{Kind, Part};
use crate::pc::*;
use base64::{prelude::BASE64_URL_SAFE_NO_PAD, Engine as _};
use serde_json::{json, Value};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::Duration;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;

pub struct WindowsPc;

const QUICK: Duration = Duration::from_secs(30);

fn system32(exe: &str) -> String {
    // Full paths, so a planted program with the same name is never run. Windows
    // itself is asked for the folder: the SystemRoot variable can be changed
    // without administrator rights, and this also runs with them.
    let mut b = [0u16; 260];
    // SAFETY: the buffer's length is passed along with it.
    let n = unsafe { windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut b)) };
    let dir = match n as usize {
        n if n > 0 && n < b.len() => String::from_utf16_lossy(&b[..n]),
        _ => "C:\\Windows\\System32".into(),
    };
    format!("{dir}\\{exe}")
}

fn hidden(exe: &str) -> Command {
    let mut c = Command::new(system32(exe));
    c.creation_flags(CREATE_NO_WINDOW.0);
    // These can make .NET programs such as PowerShell load a foreign library.
    for (k, _) in std::env::vars_os() {
        let name = k.to_string_lossy().to_ascii_uppercase();
        if ["COR_", "CORECLR_", "COMPLUS_"]
            .iter()
            .any(|p| name.starts_with(p))
        {
            c.env_remove(&k);
        }
    }
    c
}

/// Runs one fixed script. Only Windows' own modules are used, never ones from
/// the user's folders, which another program could have placed there.
fn ps(script: &str, vars: &[(&str, &str)], stop: &Stop) -> PcResult<String> {
    let mut c = hidden("WindowsPowerShell\\v1.0\\powershell.exe");
    c.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]);
    c.arg(format!(
        "$env:PSModulePath=\"$PSHOME\\Modules\"; $ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; {script}"
    ));
    c.envs(vars.iter().copied());
    run(c, stop, QUICK)
}

fn ps_json(script: &str, vars: &[(&str, &str)], stop: &Stop) -> PcResult<Value> {
    let out = ps(script, vars, stop)?;
    if out.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&out).map_err(|e| PcError::Failed(format!("unreadable answer: {e}")))
}

/// PowerShell turns a list of one into a single object. This undoes that.
fn list(v: Value) -> Vec<Value> {
    match v {
        Value::Null => vec![],
        Value::Array(a) => a,
        one => vec![one],
    }
}

const PROXY: &str = "$p=Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings'; \
    @{enabled=($p.ProxyEnable -eq 1); server=[string]$p.ProxyServer; auto_config=[string]$p.AutoConfigURL} | ConvertTo-Json -Compress";

/// Adapters that Windows does not use for internet traffic itself are left out,
/// such as one that only serves a virtual switch. They have no DNS setting.
///
/// Fixed DNS servers live in the registry. The normal command also lists the
/// automatic ones, which would make undo wrong.
const ADAPTERS: &str =
    "$r='HKLM:\\SYSTEM\\CurrentControlSet\\Services\\Tcpip\\Parameters\\Interfaces\\'; \
    $ip=@(Get-DnsClientServerAddress -AddressFamily IPv4).InterfaceIndex; \
    $a=@(Get-NetAdapter -Physical | Where-Object {$ip -contains $_.ifIndex} | ForEach-Object { \
      $n=(Get-ItemProperty ($r+$_.InterfaceGuid) -ErrorAction SilentlyContinue).NameServer; \
      @{name=$_.Name; kind=[string]$_.MediaType; connected=($_.Status -eq 'Up'); \
        dns=@([string]$n -split '[, ]' | Where-Object {$_})} }); \
    ConvertTo-Json -Compress -Depth 4 -InputObject $a";

const STARTUP: &str = "$run='HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run'; \
    $ok='HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run'; \
    $k=Get-Item $run -ErrorAction SilentlyContinue; $s=Get-Item $ok -ErrorAction SilentlyContinue; \
    $a=@(if($k){$k.GetValueNames() | Where-Object {$_} | ForEach-Object { \
      $b=if($s){$s.GetValue($_)}else{$null}; \
      @{name=$_; enabled=(-not $b -or ($b[0] % 2 -eq 0))} }}); \
    ConvertTo-Json -Compress -InputObject $a";

/// Windows' own battery report. It works without administrator rights, unlike
/// some of the driver values it is made from.
const BATTERY: &str = "$b=@(Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue)[0]; \
    if(-not $b){'{}'; return}; $f=[IO.Path]::GetTempFileName(); try { \
      & \"$PSHOME\\..\\..\\powercfg.exe\" /batteryreport /xml /output $f | Out-Null; \
      if($LASTEXITCODE -ne 0){throw 'no battery report'}; \
      $x=[xml](Get-Content -LiteralPath $f -Raw); \
      $r=@($x.BatteryReport.Batteries.Battery | Where-Object {$_} | ForEach-Object { \
        @{design=[string]$_.DesignCapacity; full=[string]$_.FullChargeCapacity; cycles=[string]$_.CycleCount} }) \
    } finally { Remove-Item -LiteralPath $f -ErrorAction SilentlyContinue }; \
    $s=@(Get-CimInstance -Namespace root/wmi BatteryStatus -ErrorAction SilentlyContinue)[0]; \
    @{packs=$r; charge=$b.EstimatedChargeRemaining; plugged=$s.PowerOnline; charging=$s.Charging} | ConvertTo-Json -Compress -Depth 4";

/// Only faults that stopped the PC are counted. Windows also logs small ones
/// that it corrected, and many healthy PCs have those.
const FAULTS: &str = "$t=(Get-Date).AddDays(-30); \
    $c={param($p,$i) try{@(Get-WinEvent -FilterHashtable @{LogName='System';ProviderName=$p;Id=$i;StartTime=$t} -MaxEvents 50 -ErrorAction SilentlyContinue).Count}catch{0}}; \
    @{days=30; hardware_faults=(& $c 'Microsoft-Windows-WHEA-Logger' @(18,20)); \
      crashes=(& $c 'Microsoft-Windows-WER-SystemErrorReporting' @(1001)); \
      power_losses=(& $c 'Microsoft-Windows-Kernel-Power' @(41))} | ConvertTo-Json -Compress";

const PROBLEMS: &str = "ConvertTo-Json -Compress -InputObject @(Get-CimInstance Win32_PnPEntity -Filter 'ConfigManagerErrorCode<>0' | \
    Select-Object -First 15 | ForEach-Object { @{name=[string]$_.Name; kind=[string]$_.PNPClass; code=[int]$_.ConfigManagerErrorCode} })";

const PRINTERS: &str = "ConvertTo-Json -Compress -InputObject @(Get-CimInstance Win32_Printer | ForEach-Object { $n=$_.Name; \
    @{name=$n; default=$_.Default; offline=$_.WorkOffline; \
      waiting=@(Get-CimInstance Win32_PrintJob | Where-Object {$_.Name.StartsWith($n+',')}).Count} })";

const BLUETOOTH: &str = "$r=@(Get-CimInstance Win32_PnPEntity -Filter \"PNPClass='Bluetooth'\" | Where-Object {$_.PNPDeviceID -match '^(USB|PCI|ACPI)'}); \
    @{radio=($r.Count -gt 0); radio_ok=(@($r | Where-Object {$_.ConfigManagerErrorCode -eq 0}).Count -gt 0)} | ConvertTo-Json -Compress";

/// Every number together with how it was read. USB parts are left out, because
/// they come and go. A list that Windows refuses becomes an empty list.
const PARTS: &str = "$r=@{}; function Get-Part($k,[scriptblock]$s){ try{$script:r[$k]=@(& $s)}catch{$script:r[$k]=@()} }; \
    Get-Part 'drive' { Get-PhysicalDisk | Where-Object {[string]$_.BusType -in 'NVMe','SATA','ATA','RAID','SAS','SD','MMC','UFS'} | \
      ForEach-Object { @{name=\"$($_.FriendlyName) $([math]::Round($_.Size/1e9)) GB\"; serial=[string]$_.SerialNumber; how=[string]$_.BusType} } }; \
    Get-Part 'memory' { Get-CimInstance Win32_PhysicalMemory | ForEach-Object { \
      @{name=\"$([math]::Round($_.Capacity/1GB)) GB $($_.Manufacturer) $($_.PartNumber)\"; serial=[string]$_.SerialNumber; how='smbios'} } }; \
    Get-Part 'motherboard' { Get-CimInstance Win32_BaseBoard | ForEach-Object { \
      @{name=\"$($_.Manufacturer) $($_.Product)\"; serial=[string]$_.SerialNumber; how='smbios'} } }; \
    Get-Part 'wifi' { Get-NetAdapter -Physical | Where-Object {$_.PnPDeviceID -like 'PCI*'} | ForEach-Object { \
      @{name=($_.InterfaceDescription -replace ' #\\d+$',''); serial=[string]$_.PermanentAddress; how='adapter'} } }; \
    Get-Part 'screen' { $in=@(Get-CimInstance -Namespace root/wmi WmiMonitorConnectionParams | \
        Where-Object {$_.VideoOutputTechnology -in 6,11,13,2147483648}).InstanceName; \
      Get-CimInstance -Namespace root/wmi WmiMonitorID | Where-Object {$in -contains $_.InstanceName} | ForEach-Object { \
        $t={param($a) -join ($a | Where-Object {$_} | ForEach-Object {[char]$_})}; \
        @{name=\"$(& $t $_.ManufacturerName) $(& $t $_.ProductCodeID)\"; serial=(& $t $_.SerialNumberID); how='edid'} } }; \
    Get-Part 'processor' { Get-CimInstance Win32_Processor | ForEach-Object { @{name=[string]$_.Name; serial=''; how='system'} } }; \
    Get-Part 'graphics' { Get-CimInstance Win32_PnPEntity -Filter \"PNPClass='Display'\" | Where-Object {$_.PNPDeviceID -like 'PCI*'} | \
      ForEach-Object { @{name=[string]$_.Name; serial=''; how='system'} } }; \
    Get-Part 'battery' { if(@(Get-CimInstance Win32_Battery).Count){ $f=[IO.Path]::GetTempFileName(); try { \
        & \"$PSHOME\\..\\..\\powercfg.exe\" /batteryreport /xml /output $f | Out-Null; \
        ([xml](Get-Content -LiteralPath $f -Raw)).BatteryReport.Batteries.Battery | Where-Object {$_} | ForEach-Object { \
          @{name=\"$($_.Manufacturer) $($_.Id)\"; serial=[string]$_.SerialNumber; how='report'} } \
      } finally { Remove-Item -LiteralPath $f -ErrorAction SilentlyContinue } } }; \
    ConvertTo-Json -Compress -Depth 4 -InputObject $r";

fn parts(v: &Value) -> Vec<Part> {
    [
        ("drive", Kind::Drive),
        ("memory", Kind::Memory),
        ("motherboard", Kind::Motherboard),
        ("wifi", Kind::Wifi),
        ("screen", Kind::Screen),
        ("processor", Kind::Processor),
        ("graphics", Kind::Graphics),
        ("battery", Kind::Battery),
    ]
    .into_iter()
    .flat_map(|(k, kind)| {
        list(v[k].clone()).into_iter().map(move |p| {
            let t = |k: &str| p[k].as_str().unwrap_or("").to_string();
            Part::new(kind, &t("name"), &t("serial"), &t("how"))
        })
    })
    .collect()
}

/// The model is the name people know. Lenovo keeps it in another place.
const SPECS: &str = "$c=Get-CimInstance Win32_ComputerSystem; $m=[string]$c.Model; \
    if($c.Manufacturer -match 'lenovo'){ $v=[string](Get-CimInstance Win32_ComputerSystemProduct).Version; if($v){$m=$v} }; \
    $n=try{(Get-Partition -DriveLetter $env:SystemDrive[0]).DiskNumber}catch{-1}; \
    @{laptop=$(switch($c.PCSystemType){1{$false}2{$true}default{$null}}); maker=[string]$c.Manufacturer; model=$m; \
      processor=[string]@(Get-CimInstance Win32_Processor)[0].Name; \
      graphics=@(Get-CimInstance Win32_VideoController | ForEach-Object {[string]$_.Name}); \
      sticks=@(Get-CimInstance Win32_PhysicalMemory | ForEach-Object { @{gb=[int]($_.Capacity/1GB); ddr=[int]$_.SMBIOSMemoryType} }); \
      drives=@(Get-PhysicalDisk | Where-Object {[string]$_.BusType -ne 'USB'} | ForEach-Object { \
        @{name=[string]$_.FriendlyName; kind=[string]$_.MediaType; bus=[string]$_.BusType; gb=[int]($_.Size/1e9); system=([string]$_.DeviceId -eq [string]$n)} })} | \
    ConvertTo-Json -Compress -Depth 4";

/// Numbers from the SMBIOS standard. Anything else stays unknown.
fn memory_type(n: Option<u64>) -> Option<&'static str> {
    Some(match n? {
        24 => "DDR3",
        26 => "DDR4",
        34 => "DDR5",
        27 => "LPDDR",
        28 => "LPDDR2",
        29 => "LPDDR3",
        30 => "LPDDR4",
        35 => "LPDDR5",
        _ => return None,
    })
}

/// Adds up the packs, and leaves the wear out when the numbers make no sense.
fn battery(v: Value) -> Value {
    let packs = list(v["packs"].clone());
    let sum = |k: &str| -> Option<u64> {
        packs
            .iter()
            .map(|p| p[k].as_str().and_then(|s| s.trim().parse::<u64>().ok()))
            .sum()
    };
    let (design, full) = (sum("design").unwrap_or(0), sum("full").unwrap_or(0));
    json!({
        "present": !packs.is_empty(),
        "design": design,
        "full": full,
        "health_percent": wear(design, full),
        "charge_percent": v["charge"],
        "plugged_in": v["plugged"],
        "charging": v["charging"],
    })
}

fn proxy(stop: &Stop) -> PcResult<Value> {
    ps_json(PROXY, &[], stop)
}

/// "host:port" of the web proxy. The setting may hold one per protocol.
fn proxy_address(p: &Value) -> Option<String> {
    if p["enabled"] != true {
        return None;
    }
    let s = p["server"].as_str()?;
    let one = s
        .split(';')
        .find_map(|x| x.strip_prefix("https=").or(x.strip_prefix("http=")))
        .unwrap_or(s);
    let one = one.trim_start_matches("http://").trim_end_matches('/');
    (!one.is_empty()).then(|| {
        if one.contains(':') {
            one.into()
        } else {
            format!("{one}:80")
        }
    })
}

fn service_running(s: Service, stop: &Stop) -> PcResult<bool> {
    let out = ps(
        "[string](Get-Service -Name $env:AM_NAME).Status",
        &[("AM_NAME", s.windows_name())],
        stop,
    )?;
    Ok(out == "Running")
}

// ---- Sound ----

struct Com;
impl Com {
    fn start() -> PcResult<Self> {
        // SAFETY: balanced by CoUninitialize in Drop on the same thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .map_err(win)?;
        Ok(Com)
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: only built after a successful CoInitializeEx.
        unsafe { CoUninitialize() }
    }
}

fn win(e: windows::core::Error) -> PcError {
    PcError::Failed(e.message())
}

fn no_output() -> PcError {
    PcError::NotAvailable("no sound output was found".into())
}

/// Runs work with the default sound output on its own thread, so COM setup
/// never clashes with the app's window thread.
fn with_output<T: Send + 'static>(
    stop: &Stop,
    work: impl FnOnce(&IMMDevice) -> windows::core::Result<T> + Send + 'static,
) -> PcResult<T> {
    bounded(stop, QUICK, move || {
        let _com = Com::start()?;
        // SAFETY: plain COM calls on an initialized thread; the interfaces are
        // reference counted and released before `_com`.
        unsafe {
            let all: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(win)?;
            let dev = all
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(|_| no_output())?;
            work(&dev).map_err(win)
        }
    })?
}

fn volume(dev: &IMMDevice) -> windows::core::Result<IAudioEndpointVolume> {
    // SAFETY: activates a documented interface on a live device.
    unsafe { dev.Activate(CLSCTX_ALL, None) }
}

fn device_name(dev: &IMMDevice) -> windows::core::Result<String> {
    use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
    // SAFETY: the property value is owned and converted to a string right away.
    unsafe {
        let store = dev.OpenPropertyStore(STGM_READ)?;
        Ok(store.GetValue(&PKEY_Device_FriendlyName)?.to_string())
    }
}

fn mix_format(dev: &IMMDevice) -> windows::core::Result<(u16, u32)> {
    // SAFETY: GetMixFormat returns memory that we read once and then free.
    unsafe {
        let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
        let f = client.GetMixFormat()?;
        let r = ((*f).nChannels, (*f).nSamplesPerSec);
        CoTaskMemFree(Some(f as *const _));
        Ok(r)
    }
}

fn channel_name(i: usize, total: usize) -> &'static str {
    let names: &[&str] = match total {
        1 => &["Speaker"],
        4 => &["Front left", "Front right", "Rear left", "Rear right"],
        _ => &[
            "Front left",
            "Front right",
            "Center",
            "Subwoofer",
            "Rear left",
            "Rear right",
            "Side left",
            "Side right",
        ],
    };
    names.get(i).copied().unwrap_or("Speaker")
}

/// Highest level seen on each channel over about 1.8 seconds.
fn peaks(dev: &IMMDevice) -> windows::core::Result<Value> {
    // SAFETY: the buffer length matches the channel count the meter reports.
    unsafe {
        let meter: IAudioMeterInformation = dev.Activate(CLSCTX_ALL, None)?;
        let n = meter.GetMeteringChannelCount()? as usize;
        let (mut top, mut now) = (vec![0f32; n], vec![0f32; n]);
        for _ in 0..60 {
            meter.GetChannelsPeakValues(&mut now)?;
            for (t, v) in top.iter_mut().zip(&now) {
                *t = t.max(*v);
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let ch: Vec<Value> = top
            .iter()
            .enumerate()
            .map(|(i, l)| json!({"name": channel_name(i, n), "level": (f64::from(*l) * 1000.0).round() / 1000.0}))
            .collect();
        Ok(json!({ "channels": ch }))
    }
}

/// A quiet two-second tone on one channel, in the device's own format.
fn tone(channel: usize, channels: usize, rate: u32) -> Vec<f32> {
    let frames = rate as usize * 2;
    let mut v = vec![0f32; frames * channels];
    for i in 0..frames {
        let t = i as f32 / rate as f32;
        // Short fade at both ends avoids a click.
        let fade = (t * 20.0).min((2.0 - t) * 20.0).clamp(0.0, 1.0);
        v[i * channels + channel] = (t * 440.0 * std::f32::consts::TAU).sin() * 0.1 * fade;
    }
    v
}

fn play(dev: &IMMDevice, channel: u8) -> windows::core::Result<()> {
    // SAFETY: shared-mode playback in the mix format. Windows uses 32-bit float
    // for that format; anything else is refused below before writing. Copies
    // stay inside the frame count returned by GetBuffer.
    unsafe {
        let client: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
        let f = client.GetMixFormat()?;
        let (n, rate, bits) = (
            (*f).nChannels as usize,
            (*f).nSamplesPerSec,
            (*f).wBitsPerSample,
        );
        let init = client.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 10_000_000, 0, f, None);
        CoTaskMemFree(Some(f as *const _));
        init?;
        if bits != 32 || channel as usize >= n {
            return Err(E_INVALIDARG.into());
        }
        let size = client.GetBufferSize()?;
        let out: IAudioRenderClient = client.GetService()?;
        let data = tone(channel as usize, n, rate);
        let (mut at, frames) = (0usize, data.len() / n);
        client.Start()?;
        while at < frames {
            let room = (size - client.GetCurrentPadding()?) as usize;
            let k = room.min(frames - at);
            if k > 0 {
                let p = out.GetBuffer(k as u32)? as *mut f32;
                std::ptr::copy_nonoverlapping(data[at * n..].as_ptr(), p, k * n);
                out.ReleaseBuffer(k as u32, 0)?;
                at += k;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        while client.GetCurrentPadding()? > 0 {
            std::thread::sleep(Duration::from_millis(20));
        }
        client.Stop()
    }
}

fn equalizer_file(stop: &Stop) -> PcResult<std::path::PathBuf> {
    let dir = ps("[string](Get-ItemProperty 'HKLM:\\SOFTWARE\\EqualizerAPO' -ErrorAction SilentlyContinue).ConfigPath", &[], stop)?;
    let f = std::path::Path::new(&dir).join("config.txt");
    if dir.is_empty() || !f.is_file() {
        return Err(PcError::NotAvailable(
            "Equalizer APO is not installed".into(),
        ));
    }
    Ok(f)
}

fn read_equalizer(stop: &Stop) -> PcResult<String> {
    String::from_utf8(
        std::fs::read(equalizer_file(stop)?).map_err(|e| PcError::Failed(e.to_string()))?,
    )
    .map_err(|_| PcError::NotAvailable("the equalizer file has an unusual format".into()))
}

fn power_plan(stop: &Stop) -> PcResult<String> {
    let mut c = hidden("powercfg.exe");
    c.arg("/getactivescheme");
    run(c, stop, QUICK)?
        .split_whitespace()
        .find(|w| w.len() == 36 && w.matches('-').count() == 4)
        .map(str::to_lowercase)
        .ok_or_else(|| PcError::Failed("could not read the power plan".into()))
}

impl Pc for WindowsPc {
    fn check(&self, check: &Check, stop: &Stop) -> PcResult<Value> {
        match check {
            Check::Internet => {
                let via = proxy(stop).ok().as_ref().and_then(proxy_address);
                return common(check, via, stop).expect("common check");
            }
            Check::Performance => {
                let mut v = common(check, None, stop).expect("common check")?;
                v["power_plan"] = power_plan(stop).map(Value::from).unwrap_or(Value::Null);
                return Ok(v);
            }
            Check::SystemInfo => {
                let mut v = common(check, None, stop).expect("common check")?;
                if let Ok(m) = ps_json("Get-CimInstance Win32_ComputerSystem | Select-Object Manufacturer,Model,PCSystemType | ConvertTo-Json -Compress", &[], stop) {
                    v["maker"] = m["Manufacturer"].clone();
                    v["model"] = m["Model"].clone();
                    // 1 is a desktop, 2 is a laptop. The rest are rare.
                    v["laptop"] = match m["PCSystemType"].as_u64() {
                        Some(2) => json!(true),
                        Some(1) => json!(false),
                        _ => Value::Null,
                    };
                }
                return Ok(v);
            }
            _ => {}
        }
        Ok(match check {
            Check::Proxy => {
                let mut p = proxy(stop)?;
                p["server_answers"] = match proxy_address(&p) {
                    Some(a) => json!(bounded(stop, QUICK, move || answers(&a))?),
                    None => Value::Null,
                };
                p
            }
            Check::Dns => json!({
                // PCs without Wi-Fi have no such service.
                "wifi_service_running": service_running(Service::Wifi, stop).ok(),
                "adapters": list(ps_json(ADAPTERS, &[], stop)?),
            }),
            Check::Audio => {
                let running = service_running(Service::Audio, stop)?;
                let v = with_output(stop, |d| {
                    // SAFETY: getters on a live interface.
                    unsafe {
                        let v = volume(d)?;
                        let (channels, rate) = mix_format(d)?;
                        Ok(json!({
                            "device": device_name(d)?,
                            "muted": v.GetMute()?.as_bool(),
                            "volume": percent(v.GetMasterVolumeLevelScalar()?),
                            "channels": channels,
                            "sample_rate": rate,
                        }))
                    }
                });
                let (mut v, has) = match v {
                    Ok(v) => (v, true),
                    Err(PcError::NotAvailable(_)) => (json!({}), false),
                    Err(e) if running => return Err(e),
                    Err(_) => (json!({}), false),
                };
                v["service_running"] = json!(running);
                v["has_output"] = json!(has);
                v
            }
            Check::SpeakerLevels => with_output(stop, peaks)?,
            Check::SpeakerTone { channel } => {
                let c = *channel;
                let s = stop.clone();
                let player = std::thread::spawn(move || with_output(&s, move |d| play(d, c)));
                std::thread::sleep(Duration::from_millis(200));
                let levels = with_output(stop, peaks);
                player
                    .join()
                    .map_err(|_| PcError::Failed("the test tone crashed".into()))??;
                levels?
            }
            Check::Equalizer => match read_equalizer(stop) {
                Ok(t) => json!({"installed": true, "config": t}),
                Err(PcError::NotAvailable(_)) => json!({"installed": false}),
                Err(e) => return Err(e),
            },
            Check::StartupApps => json!({"apps": list(ps_json(STARTUP, &[], stop)?)}),
            Check::DiskHealth => {
                let d = list(ps_json(
                    "ConvertTo-Json -Compress -InputObject @(Get-PhysicalDisk | ForEach-Object { @{name=$_.FriendlyName; health=[string]$_.HealthStatus; kind=[string]$_.MediaType; gb=[math]::Round($_.Size/1GB)} })",
                    &[], stop)?);
                json!({ "drives": d })
            }
            Check::RecentUpdates => {
                let d = list(ps_json(
                    "ConvertTo-Json -Compress -InputObject @(Get-WinEvent -FilterHashtable @{LogName='System';ProviderName='Microsoft-Windows-WindowsUpdateClient';Id=19} -MaxEvents 15 -ErrorAction SilentlyContinue | ForEach-Object { @{date=$_.TimeCreated.ToString('yyyy-MM-dd'); text=[string]$_.Properties[0].Value} })",
                    &[], stop)?);
                json!({ "updates": d })
            }
            Check::SystemErrors => {
                let d = list(ps_json(
                    "ConvertTo-Json -Compress -InputObject @(Get-WinEvent -FilterHashtable @{LogName='System';Level=1,2;StartTime=(Get-Date).AddDays(-2)} -MaxEvents 15 -ErrorAction SilentlyContinue | ForEach-Object { $m=[string]$_.Message; @{date=$_.TimeCreated.ToString('yyyy-MM-dd HH:mm'); from=$_.ProviderName; text=$m.Substring(0,[math]::Min(200,$m.Length))} })",
                    &[], stop)?);
                json!({ "errors": d })
            }
            Check::Battery => battery(ps_json(BATTERY, &[], stop)?),
            Check::HardwareErrors => ps_json(FAULTS, &[], stop)?,
            Check::ProblemDevices => json!({
                "devices": list(ps_json(PROBLEMS, &[], stop)?),
            }),
            Check::Printers => json!({
                "service_running": service_running(Service::Printing, stop)?,
                // Windows cannot list printers while the service is stopped.
                "printers": ps_json(PRINTERS, &[], stop).map(list).unwrap_or_default(),
            }),
            Check::Specs => {
                let mut v = ps_json(SPECS, &[], stop)?;
                for k in ["sticks", "drives", "graphics"] {
                    v[k] = json!(list(v[k].clone()));
                }
                for s in v["sticks"].as_array_mut().into_iter().flatten() {
                    s["ddr"] = json!(memory_type(s["ddr"].as_u64()));
                }
                let perf = common(&Check::Performance, None, stop)
                    .expect("common check")
                    .ok();
                let perf = |k: &str| perf.as_ref().map(|p| p[k].clone()).unwrap_or_default();
                v["free_percent"] = perf("system_drive_free_percent");
                v["memory_percent"] = perf("memory_percent");
                v["battery_percent"] = ps_json(BATTERY, &[], stop)
                    .map(|b| battery(b)["health_percent"].clone())
                    .unwrap_or_default();
                v
            }
            Check::Bluetooth => {
                let mut v = ps_json(BLUETOOTH, &[], stop)?;
                v["service_running"] = json!(service_running(Service::Bluetooth, stop).ok());
                v
            }
            Check::Internet | Check::Performance | Check::SystemInfo => {
                unreachable!("handled above")
            }
        })
    }

    fn read(&self, setting: &Setting) -> PcResult<Value> {
        let stop = &Stop::default();
        Ok(match setting {
            Setting::SystemProxy => proxy(stop)?["enabled"].clone(),
            Setting::DnsServers { adapter } => list(ps_json(ADAPTERS, &[], stop)?)
                .into_iter()
                .find(|a| a["name"] == adapter.as_str())
                .map(|a| a["dns"].clone())
                .ok_or_else(|| PcError::NotAvailable("no such network adapter".into()))?,
            Setting::ServiceRunning { service } => json!(service_running(*service, stop)?),
            Setting::StartupApp { name } => list(ps_json(STARTUP, &[], stop)?)
                .into_iter()
                .find(|a| a["name"] == name.as_str())
                .map(|a| a["enabled"].clone())
                .ok_or_else(|| PcError::NotAvailable("no such startup app".into()))?,
            // SAFETY: getters on a live interface.
            Setting::OutputMuted => json!(with_output(stop, |d| unsafe {
                Ok(volume(d)?.GetMute()?.as_bool())
            })?),
            Setting::OutputVolume => json!(percent(with_output(stop, |d| unsafe {
                volume(d)?.GetMasterVolumeLevelScalar()
            })?)),
            Setting::PowerPlan => json!(power_plan(stop)?),
            Setting::NetworkProxy { .. } => return Err(only_mac()),
            Setting::EqualizerConfig => json!(read_equalizer(stop)?),
        })
    }

    fn parts(&self, stop: &Stop) -> PcResult<Vec<Part>> {
        Ok(parts(&ps_json(PARTS, &[], stop)?))
    }

    fn supports(&self, action: &Action) -> bool {
        action.setting().is_none_or(|s| self.read(s).is_ok())
    }

    fn write(
        &self,
        _: &Permit,
        setting: &Setting,
        expected: &Value,
        value: &Value,
    ) -> PcResult<()> {
        if setting.admin_reason().is_some() && !is_admin() {
            return elevate(&Request::Write {
                setting: setting.clone(),
                expected: expected.clone(),
                value: value.clone(),
            });
        }
        write_now(self, setting, expected, value)
    }

    fn run(&self, _: &Permit, action: &Action) -> PcResult<()> {
        match action {
            Action::ClearDnsCache => {
                let mut c = hidden("ipconfig.exe");
                c.arg("/flushdns");
                run(c, &Stop::default(), QUICK).map(|_| ())
            }
            Action::RestartService { service } if is_admin() => restart(*service),
            Action::RestartService { service } => elevate(&Request::Restart { service: *service }),
            Action::Set { .. } => Err(PcError::Failed("not a one-time action".into())),
        }
    }
}

fn only_mac() -> PcError {
    PcError::NotAvailable("this setting is only on a Mac".into())
}

fn percent(f: f32) -> u64 {
    (f.clamp(0.0, 1.0) * 100.0).round() as u64
}

fn restart(s: Service) -> PcResult<()> {
    ps(
        "Restart-Service -Name $env:AM_NAME -Force",
        &[("AM_NAME", s.windows_name())],
        &Stop::default(),
    )
    .map(|_| ())
}

fn write_now(pc: &WindowsPc, setting: &Setting, expected: &Value, value: &Value) -> PcResult<()> {
    setting.check_shape(value).map_err(PcError::Failed)?;
    if pc.read(setting)? != *expected {
        return Err(PcError::Failed(
            "the setting changed in the meantime".into(),
        ));
    }
    let stop = &Stop::default();
    let on = value.as_bool() == Some(true);
    let bit = if on { "1" } else { "0" };
    match setting {
        Setting::SystemProxy => {
            ps("Set-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings' ProxyEnable ([int]$env:AM_VALUE) -Type DWord", &[("AM_VALUE", bit)], stop)?;
            use windows::Win32::Networking::WinInet::*;
            // Tells running apps to read the proxy setting again.
            // SAFETY: both options take no buffer.
            unsafe {
                let _ = InternetSetOptionW(None, INTERNET_OPTION_SETTINGS_CHANGED, None, 0);
                let _ = InternetSetOptionW(None, INTERNET_OPTION_REFRESH, None, 0);
            }
        }
        Setting::DnsServers { adapter } => {
            let servers: Vec<&str> = value
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            // By number, because this command treats a name as a search pattern.
            ps("$i=(Get-NetAdapter -Physical | Where-Object {$_.Name -eq $env:AM_NAME}).ifIndex; if(-not $i){throw 'no such network adapter'}; if($env:AM_VALUE){Set-DnsClientServerAddress -InterfaceIndex $i -ServerAddresses ($env:AM_VALUE -split ',')}else{Set-DnsClientServerAddress -InterfaceIndex $i -ResetServerAddresses}",
                &[("AM_NAME", adapter), ("AM_VALUE", &servers.join(","))], stop)?;
        }
        Setting::ServiceRunning { service } => {
            ps("if($env:AM_VALUE -eq '1'){Start-Service -Name $env:AM_NAME}else{Stop-Service -Name $env:AM_NAME -Force}",
                &[("AM_NAME", service.windows_name()), ("AM_VALUE", bit)], stop)?;
        }
        Setting::StartupApp { name } => {
            ps("$k='HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run'; if(-not(Test-Path $k)){New-Item $k -Force|Out-Null}; $b=[byte[]]::new(12); if($env:AM_VALUE -eq '1'){$b[0]=2}else{$b[0]=3; [BitConverter]::GetBytes([DateTime]::UtcNow.ToFileTimeUtc()).CopyTo($b,4)}; (Get-Item $k).OpenSubKey('',$true).SetValue($env:AM_NAME,$b,'Binary')",
                &[("AM_NAME", name), ("AM_VALUE", bit)], stop)?;
        }
        // SAFETY: setters on a live interface; the event context may be null.
        Setting::OutputMuted => with_output(stop, move |d| unsafe {
            volume(d)?.SetMute(on, std::ptr::null())
        })?,
        Setting::OutputVolume => {
            let v = value.as_u64().unwrap_or(0) as f32 / 100.0;
            // SAFETY: as above; the value is within 0 and 1.
            with_output(stop, move |d| unsafe {
                volume(d)?.SetMasterVolumeLevelScalar(v, std::ptr::null())
            })?
        }
        Setting::NetworkProxy { .. } => return Err(only_mac()),
        Setting::PowerPlan => {
            let mut c = hidden("powercfg.exe");
            c.args(["/setactive", value.as_str().unwrap_or("")]);
            run(c, stop, QUICK)?;
        }
        Setting::EqualizerConfig => {
            std::fs::write(equalizer_file(stop)?, value.as_str().unwrap_or(""))
                .map_err(|e| PcError::Failed(e.to_string()))?
        }
    }
    Ok(())
}

// ---- Administrator rights, one action at a time ----

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
enum Request {
    Write {
        setting: Setting,
        expected: Value,
        value: Value,
    },
    Restart {
        service: Service,
    },
}

const FLAG: &str = "--elevated-action";

fn is_admin() -> bool {
    // SAFETY: no arguments, no side effects.
    unsafe { IsUserAnAdmin() }.as_bool()
}

/// Starts this same program again with Windows' own permission prompt, for one
/// typed action, and waits for it to finish.
fn elevate(r: &Request) -> PcResult<()> {
    let fail = |e: String| PcError::Failed(e);
    let exe = std::env::current_exe().map_err(|e| fail(e.to_string()))?;
    let text = serde_json::to_vec(r).map_err(|e| fail(e.to_string()))?;
    let args = HSTRING::from(format!("{FLAG} {}", BASE64_URL_SAFE_NO_PAD.encode(text)));
    let (exe, verb) = (HSTRING::from(exe.as_os_str()), HSTRING::from("runas"));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        ..Default::default()
    };
    // SAFETY: all strings outlive the call; the process handle is closed below.
    unsafe {
        if let Err(e) = ShellExecuteExW(&mut info) {
            return Err(if e.code() == ERROR_CANCELLED.to_hresult() {
                PcError::PermissionDeclined
            } else {
                win(e)
            });
        }
        let done = WaitForSingleObject(info.hProcess, 90_000);
        let mut code = 1u32;
        let got = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        if done != WAIT_OBJECT_0 {
            return Err(PcError::TimedOut);
        }
        got.map_err(win)?;
        if code == 0 {
            Ok(())
        } else {
            Err(fail("the administrator step failed".into()))
        }
    }
}

/// Entry point of the elevated helper. Returns the exit code, or `None` when
/// the program was started normally. Accepts only typed actions that really
/// need administrator rights, and checks the current state again.
pub fn elevated_main() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    if args.next()? != FLAG {
        return None;
    }
    let r = args
        .next()
        .and_then(|a| BASE64_URL_SAFE_NO_PAD.decode(a).ok())
        .and_then(|b| serde_json::from_slice::<Request>(&b).ok());
    let _permit = Permit::for_elevated_helper();
    let ok = match r {
        Some(Request::Write {
            setting,
            expected,
            value,
        }) if setting.admin_reason().is_some() => {
            write_now(&WindowsPc, &setting, &expected, &value).is_ok()
        }
        Some(Request::Restart { service }) => restart(service).is_ok(),
        _ => false,
    };
    Some(if ok { 0 } else { 1 })
}

pub fn open(place: crate::case::Place) {
    use crate::case::Place::*;
    shell_open(match place {
        Sound => "ms-settings:sound",
        Network => "ms-settings:network-status",
        Storage => "ms-settings:storagesense",
        StartupApps => "ms-settings:startupapps",
        Updates => "ms-settings:windowsupdate",
        Bluetooth => "ms-settings:bluetooth",
        Printers => "ms-settings:printers",
        Battery => "ms-settings:batterysaver",
        Camera => "ms-settings:privacy-webcam",
    });
}

pub fn browse(url: &str) {
    shell_open(url)
}

fn shell_open(link: &str) {
    let page = HSTRING::from(link);
    // SAFETY: a link that the app wrote itself, no parameters.
    unsafe {
        ShellExecuteW(
            None,
            windows::core::w!("open"),
            &page,
            PCWSTR::null(),
            PCWSTR::null(),
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
}
