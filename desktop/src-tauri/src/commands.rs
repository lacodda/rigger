//! What the page may ask for.

use rigger::window::{self, RecordAt};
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
