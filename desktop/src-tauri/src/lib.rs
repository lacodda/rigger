//! The window on the record of rigger
//! (docs/adr/0014-the-command-line-and-the-window-are-one-library.md).
//!
//! `main.rs` is thin, so that tests reach the application without a window.
//! What the page may ask for is in `commands`; bringing a newer rigger down in
//! `updates`; why something did not come about in `problem`.

pub mod command_line;
pub mod commands;
pub mod problem;
pub mod updates;

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_window_state::StateFlags;

/// How long the page is waited for before the window is shown without it.
const PAINTED_WITHIN: Duration = Duration::from_secs(5);

/// How often the record is looked at for what others wrote in it.
const LOOKED_AT_EVERY: Duration = Duration::from_secs(1);

/// How often it is seen to whether GitHub has to be asked about the checks.
const CHECKS_ASKED_EVERY: Duration = Duration::from_secs(60);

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
            tell_of_changes(app.handle());
            look_at_the_checks();
            command_line::bring_at_start();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::show_painted,
            commands::record,
            commands::prepare_record,
            commands::faces,
            commands::inbox,
            commands::line,
            commands::next_turns,
            commands::answer,
            commands::put_off,
            commands::plan,
            commands::why,
            commands::move_theme,
            commands::move_version,
            commands::name_version,
            commands::meet_condition,
            commands::move_later,
            commands::documents,
            commands::document,
            commands::edits,
            commands::edit,
            commands::write_document,
            commands::journal,
            commands::calendar,
            commands::went_out,
            command_line::command_line,
            command_line::bring_command_line,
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

/// Tells the page when anybody wrote in the record - a session, a command, the
/// page itself - so that it never shows what is not so any more.
fn tell_of_changes(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut seen = rigger::window::stamp();
        loop {
            std::thread::sleep(LOOKED_AT_EVERY);
            let now = rigger::window::stamp();
            if now != seen {
                seen = now;
                let _ = app.emit("record-changed", ());
            }
        }
    });
}

/// Keeps the record's word on the checks fresh while the window is open. What
/// it learns reaches the page as any other change of the record does.
fn look_at_the_checks() {
    std::thread::spawn(|| {
        loop {
            // A record that is not ready yet, or no network: the next time.
            let _ = rigger::window::look();
            std::thread::sleep(CHECKS_ASKED_EVERY);
        }
    });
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
