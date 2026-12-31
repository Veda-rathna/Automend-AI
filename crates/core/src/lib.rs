//! AutoMend's repair engine.
//!
//! The rule that matters most: nothing outside [`gate`] can change the PC.
//! Every write needs a [`gate::Permit`], and only the gate can create one,
//! after the user approved that exact action and a backup was verified.

pub mod action;
pub mod ai;
pub mod case;
pub mod chatgpt;
pub mod checkup;
pub mod engine;
pub mod gate;
pub mod parts;
pub mod pc;
pub mod platform;
pub mod playbooks;
pub mod redact;
pub mod service;
pub mod sim;
pub mod store;
pub mod upgrade;

/// The system's name as people know it.
pub const OS: &str = here("Windows", "macOS", "Linux");

/// Picks the text for this system.
pub const fn here(windows: &'static str, mac: &'static str, linux: &'static str) -> &'static str {
    if cfg!(windows) {
        windows
    } else if cfg!(target_os = "macos") {
        mac
    } else {
        linux
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}
