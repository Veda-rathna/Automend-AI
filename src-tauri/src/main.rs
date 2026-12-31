#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod chatgpt;
mod parts;
mod upgrade;

fn main() {
    // The elevated helper is this same program with one typed action. It must
    // finish before any window is created.
    #[cfg(windows)]
    if let Some(code) = automend_core::platform::windows::elevated_main() {
        std::process::exit(code);
    }
    app::run();
}
