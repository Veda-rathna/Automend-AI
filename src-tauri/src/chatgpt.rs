//! Commands for "Sign in with ChatGPT", and where the sign-in is kept.

use crate::app::{lock, App, Res};
use automend_core::chatgpt::{self, Account, Servers, Session};
use automend_core::pc::Stop;
use automend_core::platform;
use base64::{prelude::BASE64_STANDARD, Engine as _};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::State;

/// Not secret. Kept after signing out, as OpenAI asks.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Known {
    host: String,
    client_id: String,
    sub: String,
    email: String,
}

pub struct ChatGpt {
    root: PathBuf,
    session: Mutex<Option<Arc<Session>>>,
    /// Stops a sign-in that is waiting for the browser.
    stop: Mutex<Option<Stop>>,
}

fn entry() -> Option<keyring::Entry> {
    keyring::Entry::new("AutoMend", "ChatGPT").ok()
}

fn key(make: bool) -> Option<[u8; 32]> {
    let e = entry()?;
    if let Ok(k) = e.get_password() {
        return BASE64_STANDARD.decode(k).ok()?.try_into().ok();
    }
    if !make {
        return None;
    }
    let mut k = [0u8; 32];
    getrandom::fill(&mut k).ok()?;
    e.set_password(&BASE64_STANDARD.encode(k)).ok()?;
    Some(k)
}

fn write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(tmp, path)
}

/// False when it could not be kept safely. Then it lasts until exit.
fn save(root: &Path, a: &Account) -> bool {
    key(true)
        .and_then(|k| a.seal(&k).ok())
        .is_some_and(|b| write(&root.join("chatgpt.bin"), &b).is_ok())
}

impl ChatGpt {
    pub fn open(root: PathBuf) -> Self {
        let account = std::fs::read(root.join("chatgpt.bin"))
            .ok()
            .and_then(|b| Account::unseal(&b, &key(false)?));
        let me = Self {
            root,
            session: Mutex::default(),
            stop: Mutex::default(),
        };
        if let Some(a) = account {
            me.start(a);
        }
        me
    }

    fn start(&self, a: Account) {
        let root = self.root.clone();
        let s = Session::new(Servers::default(), a, move |a| {
            save(&root, a);
        });
        *lock(&self.session) = Some(Arc::new(s));
    }

    pub fn session(&self) -> Option<Arc<Session>> {
        lock(&self.session).clone()
    }

    pub fn models(&self) -> Res<Vec<String>> {
        self.session().ok_or("Please sign in first.")?.models()
    }

    fn known(&self) -> Known {
        std::fs::read(self.root.join("chatgpt.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn remember(&self, k: &Known) -> Res<()> {
        let b = serde_json::to_vec_pretty(k).map_err(|e| e.to_string())?;
        write(&self.root.join("chatgpt.json"), &b).map_err(|e| e.to_string())
    }
}

#[derive(Serialize)]
pub struct Status {
    /// The signed-in account.
    email: Option<String>,
    /// The account of an earlier sign-in.
    earlier: Option<String>,
}

#[tauri::command(async)]
pub fn chatgpt_status(state: State<App>) -> Status {
    let k = state.chatgpt.known();
    Status {
        email: state.chatgpt.session().map(|s| s.email()),
        earlier: (!k.client_id.is_empty()).then_some(k.email),
    }
}

/// Opens the browser and waits. Returns false when the sign-in lasts only
/// until the app is closed.
#[tauri::command(async)]
pub fn chatgpt_sign_in(state: State<App>, other: bool) -> Res<bool> {
    let c = &state.chatgpt;
    let stop = Stop::default();
    if let Some(old) = lock(&c.stop).replace(stop.clone()) {
        old.set();
    }
    let mut k = c.known();
    if k.host.is_empty() {
        k.host = chatgpt::new_host()?;
        c.remember(&k)?;
    }
    let known = (!other && !k.client_id.is_empty()).then_some((&*k.client_id, &*k.sub));
    let a = chatgpt::sign_in(
        &Servers::default(),
        &k.host,
        known,
        |url| platform::browse(url).map_err(|e| e.to_string()),
        &stop,
    )?;
    c.remember(&Known {
        host: k.host.clone(),
        client_id: a.client_id.clone(),
        sub: a.sub.clone(),
        email: a.email.clone(),
    })?;
    let kept = save(&c.root, &a);
    c.start(a);
    state.refresh_brains();
    Ok(kept)
}

#[tauri::command]
pub fn chatgpt_cancel(state: State<App>) {
    if let Some(s) = lock(&state.chatgpt.stop).take() {
        s.set();
    }
}

impl ChatGpt {
    /// Clears the saved session and key locally, then tells OpenAI if possible.
    pub fn sign_out_account(&self) -> bool {
        let s = lock(&self.session).take();
        let _ = std::fs::remove_file(self.root.join("chatgpt.bin"));
        if let Some(e) = entry() {
            let _ = e.delete_credential();
        }
        s.is_none_or(|s| s.sign_out())
    }
}

/// Always signs out here. Returns false when OpenAI could not be told.
#[tauri::command(async)]
pub fn chatgpt_sign_out(state: State<App>) -> Res<bool> {
    let told = state.chatgpt.sign_out_account();
    state.chatgpt_gone()?;
    Ok(told)
}
