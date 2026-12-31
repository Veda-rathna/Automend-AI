//! Commands of the upgrades page.

use crate::app::{App, Res};
use automend_core::now_ms;
use automend_core::pc::{Check, Pc, Stop};
use automend_core::platform::{self, this_pc};
use automend_core::service::specs_link;
use automend_core::sim::{Fault, SimPc};
use automend_core::upgrade::{self, MakerFacts, Reply, Specs};
use serde::Serialize;
use tauri::State;

#[derive(Serialize)]
pub struct MyPc {
    specs: Specs,
    page: Option<MakerFacts>,
}

fn read(practice: bool) -> Res<Specs> {
    let v = if practice {
        SimPc::new(Fault::None).check(&Check::Specs, &Stop::default())
    } else {
        this_pc().check(&Check::Specs, &Stop::default())
    };
    let v = v.map_err(|e| e.to_string())?;
    Specs::from_reading(&v).ok_or("I couldn't read this PC's parts.".into())
}

/// Facts from the maker's page, only for this exact model.
fn page(app: &App, model: &str) -> Option<MakerFacts> {
    let b = std::fs::read(app.root.join("maker-page.json")).ok()?;
    let p: MakerFacts = serde_json::from_slice(&b).ok()?;
    (p.model == model).then_some(p)
}

#[tauri::command(async)]
pub fn my_pc(state: State<App>, practice: bool) -> Res<MyPc> {
    let specs = read(practice)?;
    Ok(MyPc {
        page: page(&state, &specs.model),
        specs,
    })
}

/// The reading comes back from the window, so nothing is measured twice. It
/// only leads to advice, never to a change.
#[tauri::command]
pub fn upgrade_answer(state: State<App>, question: String, specs: Specs) -> Reply {
    let p = page(&state, &specs.model);
    upgrade::answer(&question, &specs, p.as_ref())
}

#[tauri::command]
pub fn open_specs_search(model: String) -> Res<()> {
    platform::browse(&specs_link(&model)).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn save_maker_page(state: State<App>, text: String, model: String) -> Res<MakerFacts> {
    let facts = upgrade::read_page(&text, &model, now_ms())?;
    let b = serde_json::to_vec(&facts).map_err(|e| e.to_string())?;
    std::fs::write(state.root.join("maker-page.json"), b).map_err(|e| e.to_string())?;
    Ok(facts)
}
