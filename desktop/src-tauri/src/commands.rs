//! What the page may ask for.

use rigger::window::{self, Answer, Edit, Face, Inbox, Journal, Kept, Lane, OfTask, Plan, Reading, RecordAt, Row, Shelf, Stood, Turn, Went, Whole};
use tauri::WebviewWindow;

use crate::problem::{Result, aside};

/// The page has painted: the window can be seen.
#[tauri::command]
pub fn show_painted(window: WebviewWindow) {
    let _ = window.show();
    let _ = window.set_focus();
}

/// Where the record is, and whether it can be worked on.
#[tauri::command]
pub async fn record() -> Result<RecordAt> {
    aside(|| Ok(window::record()?)).await
}

/// Makes the record, or brings an older one up to this rigger.
#[tauri::command]
pub async fn prepare_record() -> Result<RecordAt> {
    aside(|| Ok(window::prepare()?)).await
}

/// The projects, with the marks they are drawn by.
#[tauri::command]
pub async fn faces() -> Result<Vec<Face>> {
    aside(|| Ok(window::faces()?)).await
}

/// What waits for the owner.
#[tauri::command]
pub async fn inbox() -> Result<Inbox> {
    aside(|| Ok(window::inbox()?)).await
}

/// Where every project stands.
#[tauri::command]
pub async fn line() -> Result<Vec<Row>> {
    aside(|| Ok(window::line()?)).await
}

/// The turns ahead and why.
#[tauri::command]
pub async fn next_turns() -> Result<Vec<Turn>> {
    aside(|| Ok(window::next()?)).await
}

/// Records what the owner said to a question or a blocker.
#[tauri::command]
pub async fn answer(id: i64, answer: Answer) -> Result<()> {
    aside(move || Ok(window::answer(id, &answer)?)).await
}

/// Puts a question off until a day; until `today`, it is back.
#[tauri::command]
pub async fn put_off(id: i64, day: String) -> Result<String> {
    aside(move || Ok(window::put_off(id, &day)?)).await
}

/// The plan of a project, whole.
#[tauri::command]
pub async fn plan(project: String) -> Result<Plan> {
    aside(move || Ok(window::plan(&project)?)).await
}

/// Where a line of a plan came from.
#[tauri::command]
pub async fn why(task: i64) -> Result<OfTask> {
    aside(move || Ok(window::why(task)?)).await
}

/// Brings the theme of a line into a version. Answers with where it stood.
#[tauri::command]
pub async fn move_theme(project: String, line: i64, version: String, place: Option<usize>) -> Result<Option<Stood>> {
    aside(move || Ok(window::move_theme(&project, line, &version, place)?)).await
}

/// Puts a version among its neighbours. Answers with where it stood.
#[tauri::command]
pub async fn move_version(project: String, version: String, place: usize) -> Result<Stood> {
    aside(move || Ok(window::move_version(&project, &version, place)?)).await
}

#[tauri::command]
pub async fn name_version(project: String, version: String, title: String) -> Result<()> {
    aside(move || Ok(window::name_version(&project, &version, &title)?)).await
}

/// Says that a condition of a milestone is met, or that it is not after all.
#[tauri::command]
pub async fn meet_condition(condition: i64, met: bool) -> Result<()> {
    aside(move || Ok(window::meet(condition, met)?)).await
}

/// Puts what waits outside the plan among its kind. Answers with its old place.
#[tauri::command]
pub async fn move_later(id: i64, place: usize) -> Result<usize> {
    aside(move || Ok(window::move_later(id, place)?)).await
}

/// The texts a project has written down, and its newest decisions.
#[tauri::command]
pub async fn documents(project: String) -> Result<Shelf> {
    aside(move || Ok(window::documents(&project)?)).await
}

#[tauri::command]
pub async fn document(project: String, slug: String) -> Result<Reading> {
    aside(move || Ok(window::document(&project, &slug)?)).await
}

/// The edits of a document, the newest first.
#[tauri::command]
pub async fn edits(project: String, slug: String) -> Result<Vec<Edit>> {
    aside(move || Ok(window::edits(&project, &slug)?)).await
}

/// One edit, with what it changed and the text it left.
#[tauri::command]
pub async fn edit(project: String, slug: String, number: usize) -> Result<Whole> {
    aside(move || Ok(window::edit(&project, &slug, number)?)).await
}

/// Keeps what the owner wrote over the edit it began from.
#[tauri::command]
pub async fn write_document(project: String, slug: String, body: String, over: usize) -> Result<Kept> {
    aside(move || Ok(window::write_document(&project, &slug, &body, over)?)).await
}

/// Every decision of a project, by the version it led to.
#[tauri::command]
pub async fn journal(project: String) -> Result<Journal> {
    aside(move || Ok(window::journal(&project)?)).await
}

/// The releases of the line, project by project.
#[tauri::command]
pub async fn calendar() -> Result<Vec<Lane>> {
    aside(|| Ok(window::calendar()?)).await
}

/// Everything that went out of a project, the newest first.
#[tauri::command]
pub async fn went_out(project: String) -> Result<Vec<Went>> {
    aside(move || Ok(window::went_out(&project)?)).await
}
