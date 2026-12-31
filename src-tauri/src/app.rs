//! Connects the window to the repair engine.

use crate::chatgpt::ChatGpt;
use automend_core::ai::{AiBrain, Connection, Provider};
use automend_core::case::{Case, Place};
use automend_core::checkup::{self, ActivityReport, CheckupReport};
use automend_core::engine::{Brain, Engine, Reply};
use automend_core::gate::Change;
use automend_core::pc::{Pc, Stop};
use automend_core::platform;
use automend_core::playbooks::{area, Area, Playbook};
use automend_core::redact::Redactor;
use automend_core::service;
use automend_core::sim::{Fault, SimPc};
use automend_core::store::Store;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, State};

pub(crate) type Res<T> = Result<T, String>;

struct Work {
    case: Case,
    brain: Box<dyn Brain>,
    brain_gen: u64,
}

#[derive(Clone)]
struct Session {
    engine: Arc<Engine>,
    work: Arc<Mutex<Work>>,
    stop: Stop,
    busy: Arc<AtomicBool>,
    practice: bool,
}

/// Stores AI API keys outside `settings.json`.
trait KeyStore: Send + Sync {
    fn get(&self, slot: &str) -> Option<String>;
    fn set(&self, slot: &str, key: &str) -> bool;
    fn delete(&self, slot: &str);
}

struct OsKeyStore;

impl KeyStore for OsKeyStore {
    fn get(&self, slot: &str) -> Option<String> {
        keyring::Entry::new("AutoMend", slot)
            .ok()?
            .get_password()
            .ok()
    }

    fn set(&self, slot: &str, key: &str) -> bool {
        keyring::Entry::new("AutoMend", slot)
            .and_then(|e| e.set_password(key))
            .is_ok()
    }

    fn delete(&self, slot: &str) {
        if let Ok(e) = keyring::Entry::new("AutoMend", slot) {
            let _ = e.delete_credential();
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Settings {
    #[serde(default)]
    connections: Vec<Connection>,
    /// Slot id (`App::slot(&c)`) of the active connection. `None` = No AI.
    #[serde(default)]
    active: Option<String>,
}

#[derive(Deserialize)]
struct RawSettings {
    #[serde(default)]
    connection: Option<Connection>,
    #[serde(default)]
    connections: Option<Vec<Connection>>,
    #[serde(default)]
    active: Option<String>,
}

fn normalize_connection(mut c: Connection) -> Connection {
    c.model = c.model.trim().to_string();
    c.url = if c.provider == Provider::Custom {
        c.url.trim().to_string()
    } else {
        String::new()
    };
    c
}

/// Reads either the current multi-connection format or the legacy single-connection
/// format. Damaged files fall back cleanly to "No AI" instead of crashing.
fn parse_settings(bytes: &[u8]) -> Settings {
    let Ok(raw) = serde_json::from_slice::<RawSettings>(bytes) else {
        return Settings::default();
    };
    if let Some(list) = raw.connections {
        let mut connections: Vec<Connection> = Vec::new();
        for item in list {
            let c = normalize_connection(item);
            let slot = App::slot(&c);
            if let Some(existing) = connections.iter_mut().find(|x| App::slot(x) == slot) {
                *existing = c;
            } else {
                connections.push(c);
            }
        }
        let active = raw
            .active
            .filter(|id| connections.iter().any(|c| App::slot(c) == *id));
        Settings {
            connections,
            active,
        }
    } else if let Some(c) = raw.connection {
        let c = normalize_connection(c);
        let active = Some(App::slot(&c));
        Settings {
            connections: vec![c],
            active,
        }
    } else {
        Settings::default()
    }
}

fn write_settings(root: &std::path::Path, settings: &Settings) -> Res<()> {
    let text = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    let path = root.join("settings.json");
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct SavedConnection {
    id: String,
    provider: Provider,
    model: String,
    url: String,
    has_key: bool,
}

#[derive(Serialize)]
struct Info {
    connections: Vec<SavedConnection>,
    active: Option<String>,
    data_folder: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct SaveResult {
    id: String,
    kept: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct RemoveResult {
    was_active: bool,
    told_openai: bool,
}

#[cfg(test)]
type BrainMaker = Arc<dyn Fn(Option<Connection>) -> Box<dyn Brain> + Send + Sync>;

struct BrainSource {
    chatgpt: Arc<ChatGpt>,
    settings: Mutex<Settings>,
    /// Keys that the system's password store refused to keep. Gone on exit.
    session_keys: Mutex<HashMap<String, String>>,
    key_store: Arc<dyn KeyStore>,
    brain_gen: AtomicU64,
    #[cfg(test)]
    maker: Option<BrainMaker>,
}

impl BrainSource {
    fn new(chatgpt: Arc<ChatGpt>, settings: Settings, key_store: Arc<dyn KeyStore>) -> Arc<Self> {
        Arc::new(Self {
            chatgpt,
            settings: Mutex::new(settings),
            session_keys: Mutex::default(),
            key_store,
            brain_gen: AtomicU64::new(1),
            #[cfg(test)]
            maker: None,
        })
    }

    fn key(&self, c: &Connection) -> String {
        if c.provider.local() {
            return String::new();
        }
        let slot = App::slot(c);
        lock(&self.session_keys)
            .get(&slot)
            .cloned()
            .or_else(|| self.key_store.get(&slot))
            .unwrap_or_default()
    }

    fn current_gen(&self) -> u64 {
        self.brain_gen.load(Ordering::SeqCst)
    }

    fn bump_gen(&self) -> u64 {
        let _guard = lock(&self.settings);
        self.brain_gen.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn build_brain(&self, active: Option<Connection>) -> Box<dyn Brain> {
        #[cfg(test)]
        if let Some(maker) = &self.maker {
            return maker(active);
        }
        match active {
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

    fn snapshot_brain(&self) -> (Box<dyn Brain>, u64) {
        let (active, gen) = {
            let s = lock(&self.settings);
            (App::active_connection(&s), self.current_gen())
        };
        (self.build_brain(active), gen)
    }
}

pub(crate) struct App {
    pub(crate) root: PathBuf,
    /// One parts reading at a time.
    pub(crate) parts: Mutex<()>,
    pub(crate) chatgpt: Arc<ChatGpt>,
    real: Arc<Engine>,
    sessions: Mutex<HashMap<String, Session>>,
    brain_source: Arc<BrainSource>,
    checkup_stop: Stop,
    checkup_busy: AtomicBool,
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
        self.brain_source.key(c)
    }

    fn active_connection(settings: &Settings) -> Option<Connection> {
        let id = settings.active.as_deref()?;
        settings
            .connections
            .iter()
            .find(|c| Self::slot(c) == id)
            .cloned()
    }

    fn persist_and_apply(&self, s: Settings) -> Res<()> {
        write_settings(&self.root, &s)?;
        {
            *lock(&self.brain_source.settings) = s;
        }
        self.refresh_brains();
        Ok(())
    }

    fn info_inner(&self) -> Info {
        let settings = lock(&self.brain_source.settings).clone();
        let connections = settings
            .connections
            .iter()
            .map(|c| {
                let has_key = match c.provider {
                    Provider::ChatGpt => self.chatgpt.session().is_some(),
                    Provider::Ollama | Provider::LmStudio => false,
                    _ => !self.key(c).is_empty(),
                };
                SavedConnection {
                    id: Self::slot(c),
                    provider: c.provider,
                    model: c.model.clone(),
                    url: c.url.clone(),
                    has_key,
                }
            })
            .collect();
        Info {
            connections,
            active: settings.active,
            data_folder: self.root.display().to_string(),
        }
    }

    fn save_connection_inner(
        &self,
        connection: Connection,
        key: String,
        activate: bool,
    ) -> Res<SaveResult> {
        let c = normalize_connection(connection);
        if c.model.is_empty() {
            return Err("Please choose a model.".into());
        }
        if c.provider == Provider::Custom {
            c.check_address()?;
        }
        if c.provider == Provider::ChatGpt && self.chatgpt.session().is_none() {
            return Err("Please sign in to ChatGPT first.".into());
        }
        let slot = Self::slot(&c);
        let key = key.trim();
        let needs_key = matches!(
            c.provider,
            Provider::OpenAi | Provider::Anthropic | Provider::Gemini
        );
        if needs_key && key.is_empty() && self.key(&c).is_empty() {
            return Err("Please enter your API key first.".into());
        }
        let mut kept = true;
        if !key.is_empty() && !c.provider.local() && c.provider != Provider::ChatGpt {
            kept = self.brain_source.key_store.set(&slot, key);
            let mut keys = lock(&self.brain_source.session_keys);
            if kept {
                keys.remove(&slot);
            } else {
                keys.insert(slot.clone(), key.to_string());
            }
        }
        let mut s = lock(&self.brain_source.settings).clone();
        if let Some(existing) = s.connections.iter_mut().find(|x| Self::slot(x) == slot) {
            *existing = c;
        } else {
            s.connections.push(c);
        }
        if activate {
            s.active = Some(slot.clone());
        }
        self.persist_and_apply(s)?;
        Ok(SaveResult { id: slot, kept })
    }

    fn select_connection_inner(&self, id: Option<String>) -> Res<()> {
        let mut s = lock(&self.brain_source.settings).clone();
        if let Some(ref target) = id {
            if !s.connections.iter().any(|c| Self::slot(c) == *target) {
                return Err("That AI connection could not be found.".into());
            }
        }
        s.active = id;
        self.persist_and_apply(s)
    }

    fn remove_connection_inner(&self, id: String) -> Res<RemoveResult> {
        let mut s = lock(&self.brain_source.settings).clone();
        let Some(idx) = s.connections.iter().position(|c| Self::slot(c) == id) else {
            return Err("That AI connection could not be found.".into());
        };
        let removed = s.connections.remove(idx);
        lock(&self.brain_source.session_keys).remove(&id);
        self.brain_source.key_store.delete(&id);
        let told_openai = if removed.provider == Provider::ChatGpt {
            self.chatgpt.sign_out_account()
        } else {
            true
        };
        let was_active = s.active.as_deref() == Some(id.as_str());
        if was_active {
            s.active = None;
        }
        self.persist_and_apply(s)?;
        Ok(RemoveResult {
            was_active,
            told_openai,
        })
    }

    /// After signing out, the app goes on without AI while keeping the entry
    /// so Settings shows it as signed out.
    pub(crate) fn chatgpt_gone(&self) -> Res<()> {
        let mut s = lock(&self.brain_source.settings).clone();
        let used = Self::active_connection(&s).is_some_and(|c| c.provider == Provider::ChatGpt);
        if used {
            s.active = None;
            self.persist_and_apply(s)?;
        }
        Ok(())
    }

    /// Idle conversations pick up the new AI immediately. Busy ones finish the
    /// current step on the old AI, then swap on their next action via `brain_gen`.
    pub(crate) fn refresh_brains(&self) {
        self.brain_source.bump_gen();
        for s in lock(&self.sessions).values() {
            if !s.practice {
                if let Ok(mut w) = s.work.try_lock() {
                    let (brain, gen) = self.brain_source.snapshot_brain();
                    w.brain = brain;
                    w.brain_gen = gen;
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
        let (brain, brain_gen) = self.brain_source.snapshot_brain();
        let s = Session {
            engine: self.real.clone(),
            work: Arc::new(Mutex::new(Work {
                case,
                brain,
                brain_gen,
            })),
            stop: Stop::default(),
            busy: Arc::default(),
            practice: false,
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
        let brain_source = self.brain_source.clone();
        std::thread::spawn(move || {
            let _free = Free(&s.busy);
            let ended = catch_unwind(AssertUnwindSafe(|| {
                let mut w = lock(&s.work);
                if !s.practice && w.brain_gen != brain_source.current_gen() {
                    let (brain, gen) = brain_source.snapshot_brain();
                    w.brain = brain;
                    w.brain_gen = gen;
                }
                f(&s, &mut w);
            }));
            if ended.is_err() {
                s.engine.interrupted(&mut lock(&s.work).case);
            }
        });
        Ok(())
    }

    fn case_summary_inner(&self, id: &str) -> Res<String> {
        let case = if let Some(s) = lock(&self.sessions).get(id).cloned() {
            lock(&s.work).case.clone()
        } else {
            self.real
                .store
                .case(id)
                .map_err(|_| "This conversation could not be found.".to_string())?
        };
        Ok(checkup::case_summary_text(&case, &Redactor::for_this_pc()))
    }
}

fn practice_fault(text: &str, scenario: Option<&str>) -> Fault {
    match scenario
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "auto")
    {
        Some("internet") => Fault::DeadProxy,
        Some("sound") => Fault::Muted,
        Some("failing_drive") => Fault::FailingDrive,
        Some("worn_battery") => Fault::WornBattery,
        Some("low_disk") => Fault::LowDisk,
        Some("printer") => Fault::PrintingStopped,
        Some("camera") => Fault::CameraDeviceError,
        Some("crashes") => Fault::Crashes,
        Some("healthy") => Fault::None,
        _ => match area(text) {
            Area::Internet => Fault::DeadProxy,
            Area::Slow | Area::Storage | Area::AppCrash => Fault::FailingDrive,
            Area::Battery => Fault::WornBattery,
            Area::Crash => Fault::Crashes,
            Area::Printer => Fault::PrintingStopped,
            Area::Camera => Fault::CameraDeviceError,
            Area::Updates => Fault::LowDisk,
            _ => Fault::Muted,
        },
    }
}

fn checkup_pc(practice: bool, scenario: Option<&str>) -> Arc<dyn Pc> {
    if practice {
        let fault = match scenario
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "auto")
        {
            Some(s) => practice_fault("", Some(s)),
            None => Fault::WornBattery,
        };
        Arc::new(SimPc::new(fault))
    } else {
        automend_core::platform::this_pc()
    }
}

fn activity_pc(practice: bool) -> Arc<dyn Pc> {
    if practice {
        Arc::new(SimPc::new(Fault::Crashes))
    } else {
        automend_core::platform::this_pc()
    }
}

#[tauri::command]
fn start_case(
    app: AppHandle,
    state: State<App>,
    text: String,
    practice: bool,
    scenario: Option<String>,
) -> Res<Case> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Please describe the problem.".into());
    }
    let case = Case::new(text);
    let (engine, brain, brain_gen): (_, Box<dyn Brain>, u64) = if practice {
        let fault = practice_fault(text, scenario.as_deref());
        let dir = state.root.join("practice").join(&case.id);
        let e = engine(&app, Arc::new(SimPc::new(fault)), dir).map_err(|e| e.to_string())?;
        // Practice never spends the user's AI credit.
        (e, Box::<Playbook>::default(), 0)
    } else {
        let (brain, gen) = state.brain_source.snapshot_brain();
        (state.real.clone(), brain, gen)
    };
    let id = case.id.clone();
    let s = Session {
        engine,
        work: Arc::new(Mutex::new(Work {
            case: case.clone(),
            brain,
            brain_gen,
        })),
        stop: Stop::default(),
        busy: Arc::default(),
        practice,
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

#[tauri::command(async)]
fn info(state: State<App>) -> Info {
    state.info_inner()
}

#[tauri::command(async)]
fn list_models(state: State<App>, connection: Connection, key: String) -> Res<Vec<String>> {
    if connection.provider == Provider::ChatGpt {
        return state.chatgpt.models();
    }
    let key = key.trim();
    let key = if key.is_empty() {
        state.key(&connection)
    } else {
        key.to_string()
    };
    connection.models(&key)
}

/// Saves or updates an AI connection. `kept` is false when the key is only kept until exit.
#[tauri::command(async)]
fn save_connection(
    state: State<App>,
    connection: Connection,
    key: String,
    activate: bool,
) -> Res<SaveResult> {
    state.save_connection_inner(connection, key, activate)
}

/// Chooses which saved connection is in use. `None` switches to "No AI".
#[tauri::command(async)]
fn select_connection(state: State<App>, id: Option<String>) -> Res<()> {
    state.select_connection_inner(id)
}

/// Removes a saved connection and deletes its key (and signs out for ChatGPT).
#[tauri::command(async)]
fn remove_connection(state: State<App>, id: String) -> Res<RemoveResult> {
    state.remove_connection_inner(id)
}

#[tauri::command]
fn open_place(place: Place) -> Res<()> {
    platform::open(place).map_err(|e| e.to_string())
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

#[tauri::command(async)]
fn run_checkup(
    app: AppHandle,
    state: State<App>,
    practice: bool,
    scenario: Option<String>,
) -> Res<CheckupReport> {
    if state.checkup_busy.swap(true, Ordering::SeqCst) {
        return Err("A check-up is already running.".into());
    }
    let _free = Free(&state.checkup_busy);
    state.checkup_stop.clear();
    let pc = checkup_pc(practice, scenario.as_deref());
    Ok(checkup::run_checkup(
        &*pc,
        &state.checkup_stop,
        |progress| {
            let _ = app.emit("checkup-progress", progress);
        },
    ))
}

#[tauri::command]
fn stop_checkup(state: State<App>) {
    state.checkup_stop.set();
}

#[tauri::command(async)]
fn recent_activity(state: State<App>, practice: bool) -> ActivityReport {
    let pc = activity_pc(practice);
    let changes = if practice {
        Vec::new()
    } else {
        state.real.store.changes()
    };
    checkup::recent_activity(&*pc, &changes, &Stop::default())
}

#[tauri::command(async)]
fn case_summary(state: State<App>, id: String) -> Res<String> {
    state.case_summary_inner(&id)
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
                .map(|b| parse_settings(&b))
                .unwrap_or_default();
            let chatgpt = Arc::new(ChatGpt::open(root.clone()));
            let brain_source = BrainSource::new(chatgpt.clone(), settings, Arc::new(OsKeyStore));
            app.manage(App {
                chatgpt,
                root,
                parts: Mutex::default(),
                real,
                sessions: Mutex::default(),
                brain_source,
                checkup_stop: Stop::default(),
                checkup_busy: AtomicBool::new(false),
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
            save_connection,
            select_connection,
            remove_connection,
            open_place,
            open_page,
            open_map,
            run_checkup,
            stop_checkup,
            recent_activity,
            case_summary,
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

#[cfg(test)]
mod tests {
    use super::*;

    struct MemKeyStore {
        fail_set: bool,
        keys: Mutex<HashMap<String, String>>,
    }

    impl MemKeyStore {
        fn new(fail_set: bool) -> Arc<Self> {
            Arc::new(Self {
                fail_set,
                keys: Mutex::default(),
            })
        }
    }

    impl KeyStore for MemKeyStore {
        fn get(&self, slot: &str) -> Option<String> {
            lock(&self.keys).get(slot).cloned()
        }

        fn set(&self, slot: &str, key: &str) -> bool {
            if self.fail_set {
                return false;
            }
            lock(&self.keys).insert(slot.to_string(), key.to_string());
            true
        }

        fn delete(&self, slot: &str) {
            lock(&self.keys).remove(slot);
        }
    }

    fn test_app(dir: &std::path::Path, key_store: Arc<dyn KeyStore>) -> App {
        let store = Arc::new(Store::open(dir.to_path_buf()).unwrap());
        let real = Arc::new(Engine::new(
            Arc::new(SimPc::new(Fault::None)),
            store,
            |_| {},
        ));
        let chatgpt = Arc::new(ChatGpt::open(dir.to_path_buf()));
        let brain_source = BrainSource::new(chatgpt.clone(), Settings::default(), key_store);
        App {
            chatgpt,
            root: dir.to_path_buf(),
            parts: Mutex::default(),
            real,
            sessions: Mutex::default(),
            brain_source,
            checkup_stop: Stop::default(),
            checkup_busy: AtomicBool::new(false),
        }
    }

    #[test]
    fn loads_old_settings_format() {
        let old = br#"{"connection":{"provider":"open_ai","model":" gpt-4o ","url":""}}"#;
        let s = parse_settings(old);
        assert_eq!(s.connections.len(), 1);
        assert_eq!(s.connections[0].provider, Provider::OpenAi);
        assert_eq!(s.connections[0].model, "gpt-4o");
        assert_eq!(s.active.as_deref(), Some("OpenAi "));

        let empty = br#"{"connection":null}"#;
        let s = parse_settings(empty);
        assert!(s.connections.is_empty());
        assert!(s.active.is_none());
    }

    #[test]
    fn damaged_settings_falls_back_to_no_ai() {
        assert_eq!(parse_settings(b"{not valid json"), Settings::default());
        assert_eq!(
            parse_settings(br#"{"connections":"wrong"}"#),
            Settings::default()
        );
        let orphan = br#"{"connections":[{"provider":"ollama","model":"llama3","url":""}],"active":"OpenAi "}"#;
        let s = parse_settings(orphan);
        assert_eq!(s.connections.len(), 1);
        assert!(s.active.is_none());
    }

    #[test]
    fn add_update_select_and_remove_connections_deletes_keys() {
        let dir = tempfile::tempdir().unwrap();
        let ks = MemKeyStore::new(false);
        let app = test_app(dir.path(), ks.clone());

        let ollama = app
            .save_connection_inner(
                Connection {
                    provider: Provider::Ollama,
                    model: "llama3.2".into(),
                    url: String::new(),
                },
                String::new(),
                true,
            )
            .unwrap();
        assert!(ollama.kept);

        let openai = app
            .save_connection_inner(
                Connection {
                    provider: Provider::OpenAi,
                    model: "gpt-4o-mini".into(),
                    url: String::new(),
                },
                "sk-test-12345".into(),
                true,
            )
            .unwrap();
        assert!(openai.kept);

        let custom = app
            .save_connection_inner(
                Connection {
                    provider: Provider::Custom,
                    model: "my-model".into(),
                    url: "https://ai.example.com/v1".into(),
                },
                "custom-secret-99".into(),
                false,
            )
            .unwrap();
        assert!(custom.kept);

        // Updating model in place keeps one row per provider+url.
        app.save_connection_inner(
            Connection {
                provider: Provider::OpenAi,
                model: "gpt-4.1-mini".into(),
                url: String::new(),
            },
            String::new(),
            false,
        )
        .unwrap();

        let info = app.info_inner();
        assert_eq!(info.connections.len(), 3);
        assert_eq!(info.active.as_deref(), Some(openai.id.as_str()));
        let saved_openai = info.connections.iter().find(|c| c.id == openai.id).unwrap();
        assert_eq!(saved_openai.model, "gpt-4.1-mini");
        assert!(saved_openai.has_key);

        // No key ever appears in settings.json or Info JSON.
        let disk = std::fs::read_to_string(dir.path().join("settings.json")).unwrap();
        let info_json = serde_json::to_string(&info).unwrap();
        assert!(!disk.contains("sk-test-12345") && !disk.contains("custom-secret-99"));
        assert!(!info_json.contains("sk-test-12345") && !info_json.contains("custom-secret-99"));

        // Selecting No AI and back works.
        app.select_connection_inner(None).unwrap();
        assert!(app.info_inner().active.is_none());
        app.select_connection_inner(Some(openai.id.clone()))
            .unwrap();
        assert_eq!(app.info_inner().active.as_deref(), Some(openai.id.as_str()));

        // Removing the active connection falls back to No AI and deletes the key.
        let res = app.remove_connection_inner(openai.id.clone()).unwrap();
        assert!(res.was_active);
        assert!(res.told_openai);
        assert!(app.info_inner().active.is_none());
        assert!(ks.get(&openai.id).is_none());
        assert!(!lock(&app.brain_source.session_keys).contains_key(&openai.id));
    }

    #[test]
    fn session_only_key_when_keyring_unavailable() {
        let dir = tempfile::tempdir().unwrap();
        let ks = MemKeyStore::new(true);
        let app = test_app(dir.path(), ks);

        let saved = app
            .save_connection_inner(
                Connection {
                    provider: Provider::Gemini,
                    model: "gemini-2.5-flash".into(),
                    url: String::new(),
                },
                "gem-temp-key".into(),
                true,
            )
            .unwrap();
        assert!(!saved.kept);
        let info = app.info_inner();
        assert!(info.connections[0].has_key);

        let disk = std::fs::read_to_string(dir.path().join("settings.json")).unwrap();
        assert!(!disk.contains("gem-temp-key"));

        app.remove_connection_inner(saved.id.clone()).unwrap();
        assert!(!lock(&app.brain_source.session_keys).contains_key(&saved.id));
    }

    struct TaggedBrain {
        tag: String,
        used: Arc<Mutex<Vec<String>>>,
        enter_tx: Option<std::sync::mpsc::Sender<()>>,
        release_rx: Option<std::sync::mpsc::Receiver<()>>,
    }

    impl Brain for TaggedBrain {
        fn next(
            &mut self,
            _case: &mut Case,
            _stop: &Stop,
        ) -> Result<automend_core::engine::Step, String> {
            lock(&self.used).push(self.tag.clone());
            if let Some(tx) = self.enter_tx.take() {
                let _ = tx.send(());
            }
            if let Some(rx) = self.release_rx.take() {
                let _ = rx.recv_timeout(std::time::Duration::from_secs(5));
            }
            Ok(automend_core::engine::Step::Ask {
                question: format!("from {}", self.tag),
            })
        }

        fn observe(&mut self, _result: serde_json::Value) {}
        fn user(&mut self, _text: &str) {}
    }

    #[test]
    fn busy_session_picks_up_new_ai_on_next_action() {
        let dir = tempfile::tempdir().unwrap();
        let ks = MemKeyStore::new(false);
        let store = Arc::new(Store::open(dir.path().to_path_buf()).unwrap());
        let real = Arc::new(Engine::new(
            Arc::new(SimPc::new(Fault::None)),
            store,
            |_| {},
        ));
        let chatgpt = Arc::new(ChatGpt::open(dir.path().to_path_buf()));
        let used: Arc<Mutex<Vec<String>>> = Arc::default();
        let used2 = used.clone();
        let brain_source = BrainSource {
            chatgpt: chatgpt.clone(),
            settings: Mutex::new(Settings::default()),
            session_keys: Mutex::default(),
            key_store: ks,
            brain_gen: AtomicU64::new(1),
            maker: Some(Arc::new(move |active| {
                let tag = active.map(|c| c.model).unwrap_or_else(|| "none".into());
                Box::new(TaggedBrain {
                    tag,
                    used: used2.clone(),
                    enter_tx: None,
                    release_rx: None,
                })
            })),
        };
        let brain_source = Arc::new(brain_source);
        let app = App {
            chatgpt,
            root: dir.path().to_path_buf(),
            parts: Mutex::default(),
            real: real.clone(),
            sessions: Mutex::default(),
            brain_source: brain_source.clone(),
            checkup_stop: Stop::default(),
            checkup_busy: AtomicBool::new(false),
        };

        let first = app
            .save_connection_inner(
                Connection {
                    provider: Provider::Ollama,
                    model: "brain-one".into(),
                    url: String::new(),
                },
                String::new(),
                true,
            )
            .unwrap();
        let second = app
            .save_connection_inner(
                Connection {
                    provider: Provider::LmStudio,
                    model: "brain-two".into(),
                    url: String::new(),
                },
                String::new(),
                false,
            )
            .unwrap();
        app.select_connection_inner(Some(first.id)).unwrap();

        let (enter_tx, enter_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let case = Case::new("Slow computer");
        let id = case.id.clone();
        let start_gen = brain_source.current_gen();
        lock(&app.sessions).insert(
            id.clone(),
            Session {
                engine: real,
                work: Arc::new(Mutex::new(Work {
                    case,
                    brain: Box::new(TaggedBrain {
                        tag: "brain-one".into(),
                        used: used.clone(),
                        enter_tx: Some(enter_tx),
                        release_rx: Some(release_rx),
                    }),
                    brain_gen: start_gen,
                })),
                stop: Stop::default(),
                busy: Arc::default(),
                practice: false,
            },
        );

        // Step 1 starts on brain-one and blocks while holding the session lock.
        app.act(&id, |s, w| {
            s.engine.run(&mut w.case, w.brain.as_mut(), &s.stop)
        })
        .unwrap();
        enter_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();

        // Switch AI while Step 1 is busy.
        app.select_connection_inner(Some(second.id)).unwrap();

        // Release Step 1 and wait for the session to become idle.
        release_tx.send(()).unwrap();
        let s = app.session(&id).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while s.busy.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!s.busy.load(Ordering::SeqCst));

        // Step 2 must pick up brain-two even though try_lock skipped it earlier.
        app.act(&id, |s, w| {
            s.engine
                .message(&mut w.case, w.brain.as_mut(), "next message", &s.stop)
        })
        .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while s.busy.load(Ordering::SeqCst) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(lock(&used).as_slice(), &["brain-one", "brain-two"]);
    }

    #[test]
    fn waiting_approval_survives_ai_switch_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let ks = MemKeyStore::new(false);
        let pc = Arc::new(SimPc::new(Fault::Muted));
        let store = Arc::new(Store::open(dir.path().to_path_buf()).unwrap());
        let real = Arc::new(Engine::new(pc.clone(), store, |_| {}));
        let chatgpt = Arc::new(ChatGpt::open(dir.path().to_path_buf()));
        let brain_source = BrainSource::new(chatgpt.clone(), Settings::default(), ks);
        let app = App {
            chatgpt,
            root: dir.path().to_path_buf(),
            parts: Mutex::default(),
            real: real.clone(),
            sessions: Mutex::default(),
            brain_source: brain_source.clone(),
            checkup_stop: Stop::default(),
            checkup_busy: AtomicBool::new(false),
        };

        let one = app
            .save_connection_inner(
                Connection {
                    provider: Provider::Ollama,
                    model: "model-a".into(),
                    url: String::new(),
                },
                String::new(),
                true,
            )
            .unwrap();
        let two = app
            .save_connection_inner(
                Connection {
                    provider: Provider::LmStudio,
                    model: "model-b".into(),
                    url: String::new(),
                },
                String::new(),
                false,
            )
            .unwrap();
        app.select_connection_inner(Some(one.id)).unwrap();

        let mut case = Case::new("There is no sound");
        let mut pb = Playbook::default();
        real.run(&mut case, &mut pb, &Stop::default());
        assert_eq!(case.waiting, automend_core::case::Waiting::Approval);
        let before = case.events.iter().rev().find_map(|e| match e {
            automend_core::case::Event::Proposal {
                proposal,
                answer: None,
                ..
            } => Some((**proposal).clone()),
            _ => None,
        });
        let before = before.expect("proposal is waiting");

        let id = case.id.clone();
        let (brain, gen) = brain_source.snapshot_brain();
        lock(&app.sessions).insert(
            id.clone(),
            Session {
                engine: real.clone(),
                work: Arc::new(Mutex::new(Work {
                    case,
                    brain,
                    brain_gen: gen,
                })),
                stop: Stop::default(),
                busy: Arc::default(),
                practice: false,
            },
        );

        // Switch AI while the approval card is waiting.
        app.select_connection_inner(Some(two.id)).unwrap();

        let s = app.session(&id).unwrap();
        {
            let mut guard = lock(&s.work);
            let w = &mut *guard;
            assert_eq!(w.case.waiting, automend_core::case::Waiting::Approval);
            let after = w
                .case
                .events
                .iter()
                .rev()
                .find_map(|e| match e {
                    automend_core::case::Event::Proposal {
                        proposal,
                        answer: None,
                        ..
                    } => Some((**proposal).clone()),
                    _ => None,
                })
                .expect("proposal still waiting");
            assert_eq!(after.id, before.id);
            assert_eq!(after.fingerprint, before.fingerprint);
            assert_eq!(after.card, before.card);

            // Wrong fingerprint still does nothing.
            real.approve(&mut w.case, w.brain.as_mut(), "wrong-fp", &Stop::default());
            assert_eq!(pc.write_count(), 0);
            assert_eq!(w.case.waiting, automend_core::case::Waiting::Approval);

            // Original fingerprint applies that exact change.
            real.approve(
                &mut w.case,
                w.brain.as_mut(),
                &before.fingerprint,
                &Stop::default(),
            );
            assert_eq!(pc.write_count(), 1);
            assert_eq!(
                pc.peek(&automend_core::action::Setting::OutputMuted),
                serde_json::json!(false)
            );
        }
    }

    #[test]
    fn practice_scenarios_map_cleanly() {
        assert_eq!(
            practice_fault("anything", Some("camera")),
            Fault::CameraDeviceError
        );
        assert_eq!(practice_fault("anything", Some("low_disk")), Fault::LowDisk);
        assert_eq!(practice_fault("anything", Some("healthy")), Fault::None);
        assert_eq!(
            practice_fault("My webcam is blank", Some("auto")),
            Fault::CameraDeviceError
        );
        assert_eq!(practice_fault("Windows update fails", None), Fault::LowDisk);
    }

    #[test]
    fn checkup_and_activity_run_safely_on_practice_pc() {
        let pc = checkup_pc(true, None);
        let mut seen = 0usize;
        let report = checkup::run_checkup(&*pc, &Stop::default(), |_| seen += 1);
        assert!(!report.stopped);
        assert!(seen >= 8);
        assert!(report.items.iter().any(|i| i.id == "battery"));

        let act_pc = activity_pc(true);
        let act = checkup::recent_activity(&*act_pc, &[], &Stop::default());
        assert!(!act.updates.is_empty());
        assert!(!act.errors.is_empty());
    }

    #[test]
    fn case_summary_redacts_personal_details_and_reads_stored_cases() {
        let dir = tempfile::tempdir().unwrap();
        let ks = MemKeyStore::new(false);
        let app = test_app(dir.path(), ks);

        let case = Case::new("My email doctor.mehta@clinic.example does not load");
        let id = case.id.clone();
        app.real.store.save_case(&case).unwrap();

        let summary = app.case_summary_inner(&id).unwrap();
        assert!(summary.contains("AutoMend case summary:"));
        assert!(!summary.contains("doctor.mehta@clinic.example"));
        assert!(summary.contains("[email]"));

        assert!(app.case_summary_inner("missing-id").is_err());
    }
}
