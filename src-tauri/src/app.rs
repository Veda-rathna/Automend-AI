//! Connects the window to the repair engine.

use crate::chatgpt::ChatGpt;
use automend_core::ai::{AiBrain, Connection, Provider};
use automend_core::case::{Case, Place};
use automend_core::engine::{Brain, Engine, Reply};
use automend_core::gate::Change;
use automend_core::pc::{Pc, Stop};
use automend_core::platform;
use automend_core::playbooks::{area, Area, Playbook};
use automend_core::service;
use automend_core::sim::{Fault, SimPc};
use automend_core::store::Store;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, State};

pub(crate) type Res<T> = Result<T, String>;

struct Work {
    case: Case,
    brain: Box<dyn Brain>,
}

#[derive(Clone)]
struct Session {
    engine: Arc<Engine>,
    work: Arc<Mutex<Work>>,
    stop: Stop,
    busy: Arc<AtomicBool>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Settings {
    /// `None` = work without AI.
    connection: Option<Connection>,
}

pub(crate) struct App {
    pub(crate) root: PathBuf,
    /// One parts reading at a time.
    pub(crate) parts: Mutex<()>,
    pub(crate) chatgpt: ChatGpt,
    real: Arc<Engine>,
    sessions: Mutex<HashMap<String, Session>>,
    settings: Mutex<Settings>,
    /// Keys that the system's password store refused to keep. Gone on exit.
    session_keys: Mutex<HashMap<String, String>>,
}

const BUSY: &str = "I'm still working on the last step.";

/// Marks a session as free again, whatever happened.
struct Free<'a>(&'a AtomicBool);
impl Drop for Free<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn engine(app: &AppHandle, pc: Arc<dyn Pc>, dir: PathBuf) -> std::io::Result<Arc<Engine>> {
    let app = app.clone();
    Ok(Arc::new(Engine::new(
        pc,
        Arc::new(Store::open(dir)?),
        move |c| {
            let _ = app.emit("case", c);
        },
    )))
}

impl App {
    fn slot(c: &Connection) -> String {
        // A key belongs to one address, so it is never sent to another one.
        format!("{:?} {}", c.provider, c.url.trim())
    }

    fn key(&self, c: &Connection) -> String {
        if c.provider.local() {
            return String::new();
        }
        let slot = Self::slot(c);
        lock(&self.session_keys)
            .get(&slot)
            .cloned()
            .or_else(|| {
                keyring::Entry::new("AutoMend", &slot)
                    .ok()?
                    .get_password()
                    .ok()
            })
            .unwrap_or_default()
    }

    fn brain(&self) -> Box<dyn Brain> {
        match lock(&self.settings).connection.clone() {
            Some(c) if c.provider == Provider::ChatGpt => match self.chatgpt.session() {
                Some(s) => Box::new(AiBrain::with_chatgpt(c, s)),
                None => Box::<Playbook>::default(),
            },
            Some(c) => {
                let key = self.key(&c);
                Box::new(AiBrain::new(c, key))
            }
            None => Box::<Playbook>::default(),
        }
    }

    fn choose(&self, connection: Option<Connection>) -> Res<()> {
        let s = Settings { connection };
        let text = serde_json::to_vec_pretty(&s).map_err(|e| e.to_string())?;
        std::fs::write(self.root.join("settings.json"), text).map_err(|e| e.to_string())?;
        *lock(&self.settings) = s;
        self.refresh_brains();
        Ok(())
    }

    /// After signing out, the app goes on without AI.
    pub(crate) fn chatgpt_gone(&self) -> Res<()> {
        let used = lock(&self.settings)
            .connection
            .as_ref()
            .is_some_and(|c| c.provider == Provider::ChatGpt);
        if used {
            self.choose(None)?;
        }
        Ok(())
    }

    /// Open conversations pick up the new AI. Busy ones keep the old one.
    pub(crate) fn refresh_brains(&self) {
        for s in lock(&self.sessions).values() {
            if Arc::ptr_eq(&s.engine, &self.real) {
                if let Ok(mut w) = s.work.try_lock() {
                    w.brain = self.brain();
                }
            }
        }
    }

    fn session(&self, id: &str) -> Res<Session> {
        if let Some(s) = lock(&self.sessions).get(id) {
            return Ok(s.clone());
        }
        let mut case = self
            .real
            .store
            .case(id)
            .map_err(|_| "This conversation could not be opened.".to_string())?;
        self.real.interrupted(&mut case);
        let s = Session {
            engine: self.real.clone(),
            work: Arc::new(Mutex::new(Work {
                case,
                brain: self.brain(),
            })),
            stop: Stop::default(),
            busy: Arc::default(),
        };
        lock(&self.sessions).insert(id.into(), s.clone());
        Ok(s)
    }

    /// Runs one user action in the background. Refuses while the case is busy.
    fn act(&self, id: &str, f: impl FnOnce(&Session, &mut Work) + Send + 'static) -> Res<()> {
        let s = self.session(id)?;
        // Claimed here, not in the thread, so a double click can't queue a
        // second answer that would land on a later question.
        if s.busy.swap(true, Ordering::SeqCst) {
            return Err(BUSY.into());
        }
        s.stop.clear();
        std::thread::spawn(move || {
            let _free = Free(&s.busy);
            let ended = catch_unwind(AssertUnwindSafe(|| f(&s, &mut lock(&s.work))));
            if ended.is_err() {
                s.engine.interrupted(&mut lock(&s.work).case);
            }
        });
        Ok(())
    }
}

#[tauri::command]
fn start_case(app: AppHandle, state: State<App>, text: String, practice: bool) -> Res<Case> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Please describe the problem.".into());
    }
    let case = Case::new(text);
    let (engine, brain): (_, Box<dyn Brain>) = if practice {
        let fault = match area(text) {
            Area::Internet => Fault::ProxyAndDns,
            Area::Slow | Area::Storage => Fault::FailingDrive,
            Area::Battery => Fault::WornBattery,
            Area::Crash => Fault::Crashes,
            Area::Printer => Fault::PrintingStopped,
            _ => Fault::Muted,
        };
        let dir = state.root.join("practice").join(&case.id);
        let e = engine(&app, Arc::new(SimPc::new(fault)), dir).map_err(|e| e.to_string())?;
        // Practice never spends the user's AI credit.
        (e, Box::<Playbook>::default())
    } else {
        (state.real.clone(), state.brain())
    };
    let id = case.id.clone();
    let s = Session {
        engine,
        work: Arc::new(Mutex::new(Work {
            case: case.clone(),
            brain,
        })),
        stop: Stop::default(),
        busy: Arc::default(),
    };
    lock(&state.sessions).insert(id.clone(), s);
    state.act(&id, |s, w| {
        s.engine.run(&mut w.case, w.brain.as_mut(), &s.stop)
    })?;
    Ok(case)
}

#[tauri::command]
fn send_message(state: State<App>, id: String, text: String) -> Res<()> {
    state.act(&id, move |s, w| {
        s.engine
            .message(&mut w.case, w.brain.as_mut(), text.trim(), &s.stop)
    })
}

/// Called only by the Approve button on a card.
#[tauri::command]
fn approve(state: State<App>, id: String, fingerprint: String) -> Res<()> {
    state.act(&id, move |s, w| {
        s.engine
            .approve(&mut w.case, w.brain.as_mut(), &fingerprint, &s.stop)
    })
}

#[tauri::command]
fn decline(state: State<App>, id: String) -> Res<()> {
    state.act(&id, |s, w| {
        s.engine.decline(&mut w.case, w.brain.as_mut(), &s.stop)
    })
}

#[tauri::command]
fn sound_test(state: State<App>, id: String, yes: bool) -> Res<()> {
    state.act(&id, move |s, w| {
        s.engine
            .sound_test(&mut w.case, w.brain.as_mut(), yes, &s.stop)
    })
}

#[tauri::command]
fn confirm(state: State<App>, id: String, reply: Reply) -> Res<()> {
    state.act(&id, move |s, w| {
        s.engine
            .confirm(&mut w.case, w.brain.as_mut(), reply, &s.stop)
    })
}

#[tauri::command]
fn stop(state: State<App>, id: String) {
    if let Some(s) = lock(&state.sessions).get(&id) {
        s.stop.set();
    }
}

/// Undo from the chat or the Changes list.
#[tauri::command(async)]
fn undo(state: State<App>, case_id: String, change_id: String) -> Res<()> {
    match state.session(&case_id) {
        Ok(s) => {
            if s.busy.swap(true, Ordering::SeqCst) {
                return Err(BUSY.into());
            }
            let _free = Free(&s.busy);
            let mut w = lock(&s.work);
            s.engine.undo(Some(&mut w.case), &change_id)
        }
        // The conversation is gone, but its change can still be undone.
        Err(_) => state.real.undo(None, &change_id),
    }
}

/// Removes a conversation. Its changes keep their undo.
#[tauri::command(async)]
fn delete_case(state: State<App>, id: String) -> Res<()> {
    let s = state.session(&id)?;
    if s.busy.swap(true, Ordering::SeqCst) {
        return Err(BUSY.into());
    }
    let _free = Free(&s.busy);
    s.engine
        .store
        .delete_case(&id)
        .map_err(|_| "This conversation could not be deleted.".to_string())?;
    lock(&state.sessions).remove(&id);
    Ok(())
}

#[tauri::command]
fn cases(state: State<App>) -> Vec<Case> {
    let mut all = state.real.store.cases();
    let open = lock(&state.sessions);
    for c in all.iter_mut().filter(|c| !open.contains_key(&c.id)) {
        state.real.interrupted(c);
    }
    all
}

#[tauri::command]
fn changes(state: State<App>) -> Vec<Change> {
    state.real.store.changes()
}

#[derive(Serialize)]
struct Info {
    settings: Settings,
    has_key: bool,
    /// Fixes run on Windows only in this version.
    can_fix: bool,
    data_folder: String,
}

#[tauri::command(async)]
fn info(state: State<App>) -> Info {
    let settings = lock(&state.settings).clone();
    Info {
        has_key: settings
            .connection
            .as_ref()
            .is_some_and(|c| !state.key(c).is_empty()),
        settings,
        can_fix: cfg!(windows),
        data_folder: state.root.display().to_string(),
    }
}

#[tauri::command(async)]
fn list_models(state: State<App>, connection: Connection, key: String) -> Res<Vec<String>> {
    if connection.provider == Provider::ChatGpt {
        return state.chatgpt.models();
    }
    let key = if key.is_empty() {
        state.key(&connection)
    } else {
        key
    };
    connection.models(&key)
}

/// Saves the AI choice. Returns false when the key is only kept until exit.
#[tauri::command(async)]
fn save_settings(state: State<App>, connection: Option<Connection>, key: String) -> Res<bool> {
    let mut kept = true;
    if let Some(c) = &connection {
        if c.model.trim().is_empty() {
            return Err("Please choose a model.".into());
        }
        if !key.is_empty() {
            let slot = App::slot(c);
            kept = keyring::Entry::new("AutoMend", &slot)
                .and_then(|e| e.set_password(&key))
                .is_ok();
            let mut keys = lock(&state.session_keys);
            if kept {
                keys.remove(&slot);
            } else {
                keys.insert(slot, key);
            }
        }
    }
    state.choose(connection)?;
    Ok(kept)
}

#[tauri::command(async)]
fn forget_key(state: State<App>, connection: Connection) {
    let slot = App::slot(&connection);
    lock(&state.session_keys).remove(&slot);
    if let Ok(e) = keyring::Entry::new("AutoMend", &slot) {
        let _ = e.delete_credential();
    }
}

#[tauri::command]
fn open_place(place: Place) {
    #[cfg(windows)]
    automend_core::platform::windows::open(place);
    #[cfg(not(windows))]
    let _ = place;
}

/// Opens a page in the user's browser. Only pages written into the app.
#[tauri::command]
fn open_page(url: String) -> Res<()> {
    if !service::known_page(&url) {
        return Err("AutoMend doesn't know this page.".into());
    }
    platform::browse(&url).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_map(words: String, city: String) -> Res<()> {
    platform::browse(&service::map_link(&words, &city)).map_err(|e| e.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let root = app.path().app_local_data_dir()?;
            // Practice runs are thrown away on every start.
            let _ = std::fs::remove_dir_all(root.join("practice"));
            let h = app.handle();
            let real = engine(h, automend_core::platform::this_pc(), root.clone())?;
            let settings = std::fs::read(root.join("settings.json"))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            app.manage(App {
                chatgpt: ChatGpt::open(root.clone()),
                root,
                parts: Mutex::default(),
                real,
                sessions: Mutex::default(),
                settings: Mutex::new(settings),
                session_keys: Mutex::default(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            start_case,
            send_message,
            approve,
            decline,
            sound_test,
            confirm,
            stop,
            undo,
            cases,
            delete_case,
            changes,
            info,
            list_models,
            save_settings,
            forget_key,
            open_place,
            open_page,
            open_map,
            crate::chatgpt::chatgpt_status,
            crate::chatgpt::chatgpt_sign_in,
            crate::chatgpt::chatgpt_cancel,
            crate::chatgpt::chatgpt_sign_out,
            crate::parts::parts_status,
            crate::parts::parts_start,
            crate::parts::parts_cancel,
            crate::parts::parts_finish,
            crate::parts::parts_export,
            crate::parts::parts_compare,
            crate::parts::parts_example,
            crate::parts::print_page,
            crate::upgrade::my_pc,
            crate::upgrade::upgrade_answer,
            crate::upgrade::open_specs_search,
            crate::upgrade::save_maker_page
        ])
        .run(tauri::generate_context!())
        .expect("AutoMend could not start");
}
