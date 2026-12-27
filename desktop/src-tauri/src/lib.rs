//! The window on the record of rigger
//! (docs/adr/0014-the-command-line-and-the-window-are-one-library.md).
//!
//! `main.rs` is thin, so that tests reach the application without a window.
//! What the page may ask for is in `commands`; the releases, and which of the
//! two lines this machine follows, in `releases`; bringing one down in
//! `updates`; why something did not come about in `problem`.

pub mod commands;
pub mod problem;
pub mod releases;
pub mod updates;

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use tauri::{AppHandle, Manager};
use tauri_plugin_window_state::StateFlags;

/// How long the page is waited for before the window is shown without it.
const PAINTED_WITHIN: Duration = Duration::from_secs(5);

/// Runs the application until its window is closed.
///
/// # Panics
///
/// When the application cannot be built at all, which leaves no window to say
/// so in.
pub fn run() {
    let mut context = tauri::generate_context!();
    if let Some(name) = scratch_identifier(&context.config().identifier) {
        context.config_mut().identifier = name;
    }
    tauri::Builder::default()
        // First, as the plugin asks: a second start ends inside it.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| come_forward(app)))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        // The window is made hidden and shown once the page has painted: a
        // restored "visible" would show it a moment early, and white.
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::all() - StateFlags::VISIBLE)
                .build(),
        )
        .setup(|app| {
            show_in_the_end(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::show_painted,
            commands::record,
            commands::prepare_record,
            updates::update_channel,
            updates::set_update_channel,
            updates::new_rigger,
            updates::update_rigger,
        ])
        .run(context)
        .expect("the application could not be started");
}

/// What a window on a record of `RIGGER_DATA_DIR` runs under: its own single
/// instance, its own size and place, its own storage of the page - so a
/// rehearsal on a copy stands beside the owner's window rather than in it.
fn scratch_identifier(base: &str) -> Option<String> {
    if !rigger::window::on_a_scratch_record() {
        return None;
    }
    let mut hasher = DefaultHasher::new();
    std::env::var_os("RIGGER_DATA_DIR").hash(&mut hasher);
    Some(format!("{base}.copy{:x}", hasher.finish()))
}

/// Brings the window that is already open in front of the others.
fn come_forward(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Shows the window even when the page never says it has painted: a page that
/// broke on its way is to be seen, not waited for.
fn show_in_the_end(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(PAINTED_WITHIN);
        if let Some(window) = app.get_webview_window("main")
            && !window.is_visible().unwrap_or(true)
        {
            let _ = window.show();
        }
    });
}
