//! What the page may ask for.

use rigger::window::{self, Answer, Face, Inbox, RecordAt, Row, Turn};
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
