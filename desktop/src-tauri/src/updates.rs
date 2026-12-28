//! The window updating itself: the newest release of the channel read with
//! what it says of itself, brought down, held to its signature, and installed
//! over this one, which starts again. Never without a press.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use rigger::releases::{self, Channel, is_newer};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Url};
use tauri_plugin_updater::{Error as Cause, Update, UpdaterExt};

use crate::problem::{Problem, Result, aside};

/// The event a download says how far it is on: a share from 0 to 1.
const EVENT: &str = "update-progress";
/// The file of a release that says what window it brings and how that is
/// signed. A release without one is the command line alone, as every 1.x is.
const FEED: &str = "latest.json";
/// How often it says so.
const SAY_EVERY: Duration = Duration::from_millis(200);

/// A rigger newer than this one.
#[derive(Debug, Clone, Serialize, ts_rs::TS)]
pub struct NewRigger {
    pub version: String,
    /// What is new since this one, version by version, as markdown.
    pub notes: String,
    /// The page to take it from by hand.
    pub page: String,
    /// Whether this copy can install it: one built by hand was put here by no
    /// installer and is not replaced, and one built before there was a key has
    /// nothing to hold an update to.
    pub installs: bool,
}

fn app_dir(app: &AppHandle) -> Result<PathBuf> {
    app.path().app_local_data_dir().map_err(|cause| Problem::Refused { said: cause.to_string() })
}

fn version_of(app: &AppHandle) -> String {
    app.package_info().version.to_string()
}

pub(crate) fn installs() -> bool {
    tauri::utils::platform::bundle_type().is_some()
}

/// Whether an update can be told from a file somebody else made: a window
/// trusts the key it was built with, and the first early builds have none.
fn knows_the_key(plugins: &tauri::utils::config::PluginConfig) -> bool {
    let key = plugins.0.get("updater").and_then(|updater| updater.get("pubkey")).and_then(|key| key.as_str());
    key.is_some_and(|key| !key.trim().is_empty())
}

fn updates_itself(app: &AppHandle) -> bool {
    installs() && knows_the_key(&app.config().plugins)
}

/// What an update did not come for, for a person: no answer is told from an
/// update that cannot be trusted or put in place.
fn problem_of(cause: Cause) -> Problem {
    match cause {
        Cause::Reqwest(_) | Cause::Network(_) | Cause::ReleaseNotFound => Problem::NoAnswer { cause: cause.to_string() },
        Cause::Minisign(_) | Cause::Base64(_) | Cause::SignatureUtf8(_) => Problem::NotSigned,
        _ => Problem::NotPutInPlace { cause: cause.to_string() },
    }
}

#[tauri::command]
pub fn update_channel(app: AppHandle) -> Result<Channel> {
    Ok(releases::followed(&app_dir(&app)?, &version_of(&app)))
}

#[tauri::command]
pub fn set_update_channel(app: AppHandle, channel: Channel) -> Result<Channel> {
    releases::follow(&app_dir(&app)?, channel).map_err(|cause| Problem::Refused { said: cause.to_string() })?;
    Ok(channel)
}

/// The newest release of the channel, when it is newer than this window.
async fn newer(app: &AppHandle) -> Result<Option<Update>> {
    let current = version_of(app);
    let channel = update_channel(app.clone())?;
    let newest = aside(move || Ok(releases::newest_of(channel, &|_, file| file == FEED)?)).await?;
    let Some(newest) = newest.filter(|newest| is_newer(newest, &current)) else {
        return Ok(None);
    };
    let feed = Url::parse(&releases::file_of(&newest, FEED)).map_err(|cause| Problem::NoAnswer { cause: cause.to_string() })?;
    let updater = app.updater_builder().endpoints(vec![feed]).and_then(|builder| builder.build());
    updater.map_err(problem_of)?.check().await.map_err(problem_of)
}

/// Asks for the newest rigger and what it brings; none when this is it.
#[tauri::command]
pub async fn new_rigger(app: AppHandle) -> Result<Option<NewRigger>> {
    let current = version_of(&app);
    Ok(newer(&app).await?.map(|update| NewRigger {
        notes: since(update.body.as_deref().unwrap_or_default(), &current),
        page: releases::page_of(&update.version),
        version: update.version,
        installs: updates_itself(&app),
    }))
}

/// Brings the newest rigger down and installs it. This window ends, and the
/// new one opens in its place.
#[tauri::command]
pub async fn update_rigger(app: AppHandle) -> Result<()> {
    if !updates_itself(&app) {
        return Err(Problem::NotInstalled);
    }
    let update = newer(&app).await?.ok_or(Problem::NothingNewer)?;
    let mut done = 0;
    let mut said = Instant::now();
    let telling = app.clone();
    let on_chunk = |count: usize, whole: Option<u64>| {
        done += count as u64;
        let Some(whole) = whole.filter(|whole| *whole > 0) else {
            return;
        };
        if said.elapsed() >= SAY_EVERY || done >= whole {
            said = Instant::now();
            let _ = telling.emit(EVENT, done as f64 / whole as f64);
        }
    };
    let bytes = update.download(on_chunk, || {}).await.map_err(problem_of)?;
    aside(move || update.install(bytes).map_err(problem_of)).await?;
    // Reached where the new one was put in place by this one; on Windows the
    // installer took over, and this process is gone by now.
    app.restart();
}

/// A section's heading in the changelog, `## [x.y.z] - ...`: the version, and
/// what stands after its brackets.
fn heading(line: &str) -> Option<(&str, &str)> {
    line.strip_prefix("## [")?.split_once(']')
}

/// The versions of the changelog `text` that came out after `current`, in the
/// order written, each version out of its brackets.
///
/// After, and not above in number: the changelog is written newest first, so
/// what is new is what stands over this version's own section. Two lines come
/// out side by side - 1.2.0 after 2.0.0-alpha.3 - and the numbers would hide
/// the one. They decide only where this version has no section: it lies
/// further back than the notes reach, or was never released.
fn since(text: &str, current: &str) -> String {
    let known = text.lines().any(|line| heading(line).is_some_and(|(version, _)| version == current));
    let mut out = String::new();
    let mut later = true;
    for line in text.lines() {
        let mut line = line.to_owned();
        if let Some((version, rest)) = heading(&line) {
            if known && version == current {
                break;
            }
            later = known || is_newer(version, current);
            line = format!("## {version}{rest}");
        }
        if later {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_built_before_there_was_a_key_takes_no_update_by_itself() {
        let with = |updater: serde_json::Value| {
            let config = serde_json::json!({ "updater": updater });
            serde_json::from_value::<tauri::utils::config::PluginConfig>(config).unwrap()
        };
        assert!(knows_the_key(&with(serde_json::json!({ "pubkey": "dW50cnVzdGVk" }))));
        assert!(!knows_the_key(&with(serde_json::json!({ "pubkey": "" }))));
        assert!(!knows_the_key(&with(serde_json::json!({}))));
    }

    #[test]
    fn what_is_new_goes_by_the_order_versions_came_out_in() {
        let text = "## [2.0.0-alpha.4] - 2027-02-03\n- Four\n\n\
                    ## [1.2.0] - 2027-02-02\n- Two\n\n\
                    ## [2.0.0-alpha.3] - 2027-02-01\n- Three\n\n\
                    ## [1.1.0] - 2027-01-30\n- Known\n";
        assert_eq!(
            since(text, "2.0.0-alpha.3"),
            "## 2.0.0-alpha.4 - 2027-02-03\n- Four\n\n## 1.2.0 - 2027-02-02\n- Two"
        );
        assert_eq!(since(text, "2.0.0-alpha.4"), "");
        // One with no section of its own goes by the number.
        assert!(since(text, "1.1.5").ends_with("- Three"));
        assert_eq!(since(text, "2.0.0"), "");
        // Words of a release that are no changelog are shown as they are.
        assert_eq!(since("Mended.", "1.1.0"), "Mended.");
    }
}
