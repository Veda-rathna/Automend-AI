//! Commands of the parts check page.

use crate::app::{lock, App, Res};
use automend_core::now_ms;
use automend_core::parts::{self, Pending, Record, Report};
use automend_core::pc::{Check, Stop};
use automend_core::platform::this_pc;
use serde::Serialize;
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

const PAUSE: Duration = Duration::from_millis(1500);

#[derive(Serialize)]
pub struct Status {
    /// First reading taken, waiting for the restart. True once it happened.
    pending: Option<bool>,
    /// When the copy on this PC was saved.
    saved: Option<u64>,
}

#[derive(Serialize)]
pub struct Saved {
    key: String,
    restarted: bool,
    /// Kinds of parts with a reliable number, and those without.
    strong: Vec<&'static str>,
    weak: Vec<&'static str>,
}

fn pending_file(app: &App) -> PathBuf {
    app.root.join("parts-pending.json")
}
fn record_file(app: &App) -> PathBuf {
    app.root.join("parts-record.automend")
}

fn pending(app: &App) -> Option<Pending> {
    let b = std::fs::read(pending_file(app)).ok()?;
    serde_json::from_slice(&b).ok()
}

fn read_now(stop: &Stop) -> Res<Vec<parts::Part>> {
    let list = parts::read(this_pc().as_ref(), stop, PAUSE).map_err(|e| e.to_string())?;
    if list.is_empty() {
        return Err("I couldn't read any parts on this PC.".into());
    }
    Ok(list)
}

#[tauri::command(async)]
pub fn parts_status(state: State<App>) -> Status {
    Status {
        pending: pending(&state).map(|p| p.restarted(parts::system_started())),
        saved: std::fs::read(record_file(&state))
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| v["saved"].as_u64()),
    }
}

#[tauri::command(async)]
pub fn parts_start(state: State<App>) -> Res<()> {
    let _one = lock(&state.parts);
    let stop = Stop::default();
    let list = read_now(&stop)?;
    let pc = this_pc()
        .check(&Check::SystemInfo, &stop)
        .ok()
        .map(|v| {
            [&v["maker"], &v["model"]]
                .iter()
                .filter_map(|x| x.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("This PC".into());
    let p = Pending {
        time: now_ms(),
        pc,
        started: parts::system_started(),
        parts: list,
    };
    let text = serde_json::to_vec(&p).map_err(|e| e.to_string())?;
    std::fs::write(pending_file(&state), text).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn parts_cancel(state: State<App>) {
    let _ = std::fs::remove_file(pending_file(&state));
}

/// Second reading. Locks the record and hands out its key once.
#[tauri::command(async)]
pub fn parts_finish(state: State<App>) -> Res<Saved> {
    let _one = lock(&state.parts);
    let p = pending(&state).ok_or("Please start the record again.")?;
    let record: Record = p.finish(read_now(&Stop::default())?, parts::system_started());
    let (text, key) = parts::lock(&record)?;
    // A record that can't be opened again would be worthless at the shop.
    if parts::unlock(&text, &key)? != record {
        return Err("The record could not be checked. Please try again.".into());
    }
    std::fs::write(record_file(&state), text).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(pending_file(&state));
    let pick = |strong: bool| -> Vec<&'static str> {
        let mut v: Vec<_> = record
            .parts
            .iter()
            .filter(|x| x.serial.is_some() == strong)
            .map(|x| x.kind.plain())
            .collect();
        v.dedup();
        v
    };
    let strong = pick(true);
    let mut weak = pick(false);
    weak.retain(|w| !strong.contains(w));
    Ok(Saved {
        key,
        restarted: record.restarted,
        strong,
        weak,
    })
}

/// Lets the user put a copy somewhere outside this PC. False = cancelled.
#[tauri::command(async)]
pub fn parts_export(app: AppHandle, state: State<App>) -> Res<bool> {
    let text = std::fs::read(record_file(&state)).map_err(|_| "There is no record yet.")?;
    let Some(to) = app
        .dialog()
        .file()
        .set_title("Save the parts record")
        .set_file_name("AutoMend parts record.automend")
        .blocking_save_file()
    else {
        return Ok(false);
    };
    let to = to.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&to, &text).map_err(|e| format!("The file could not be saved: {e}"))?;
    if std::fs::read(&to).is_ok_and(|b| b == text) {
        Ok(true)
    } else {
        Err("The saved file could not be read back. Please try another place.".into())
    }
}

/// `file` is the text of a chosen file. Without it, the copy on this PC is used.
#[tauri::command(async)]
pub fn parts_compare(state: State<App>, file: Option<String>, key: String) -> Res<Report> {
    let _one = lock(&state.parts);
    let text = match file {
        Some(t) => t,
        None => std::fs::read_to_string(record_file(&state))
            .map_err(|_| "There is no record on this PC. Please choose your saved file.")?,
    };
    let record = parts::unlock(&text, &key)?;
    Ok(parts::compare(&record, &read_now(&Stop::default())?))
}

#[tauri::command]
pub fn print_page(window: tauri::WebviewWindow) -> Res<()> {
    window.print().map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn parts_example() -> Report {
    parts::example()
}
