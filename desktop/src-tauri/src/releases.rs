//! The releases of rigger that carry a window, and which of its two lines
//! this machine follows.
//!
//! The stable line is what everybody gets. The alpha is early builds of the
//! next major version, numbered `2.0.0-alpha.3`, for whoever asked for them.
//! Both lie among the project's releases on GitHub, an alpha marked there as a
//! pre-release: "the latest release" is always a stable one, and an alpha is
//! looked for in the list.
//!
//! A release may well carry no window: every 1.x is the command line alone. It
//! is told by the file a window is updated from.

use std::io;
use std::path::Path;
use std::time::Duration;

use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::problem::Problem;

/// The project's releases as a person sees them.
const PAGES: &str = "https://github.com/lacodda/rigger/releases";
/// The releases put out last, of both lines.
const RECENT: &str = "https://api.github.com/repos/lacodda/rigger/releases?per_page=30";
/// The file of a release that says what it brings and how it is signed.
const FEED: &str = "latest.json";
/// Where what is followed is kept, in the application's own directory.
const FILE: &str = "updates.json";

/// Which of rigger's lines this machine is given updates from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "kebab-case")]
pub enum Channel {
    /// Releases of the present major version.
    #[default]
    Stable,
    /// Early builds of the next one as well: whichever is newer.
    Alpha,
}

/// The channel this machine chose. A window that is itself an early build, on
/// a machine that never chose, came from the alpha and goes on with it.
pub fn followed(app_dir: &Path, current: &str) -> Channel {
    #[derive(Deserialize)]
    struct Kept {
        channel: Channel,
    }
    std::fs::read_to_string(app_dir.join(FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<Kept>(&text).ok())
        .map_or_else(|| if is_early(current) { Channel::Alpha } else { Channel::Stable }, |kept| kept.channel)
}

pub fn follow(app_dir: &Path, channel: Channel) -> io::Result<()> {
    std::fs::create_dir_all(app_dir)?;
    std::fs::write(app_dir.join(FILE), format!("{:#}\n", serde_json::json!({ "channel": channel })))
}

/// The version a tag names. The repository holds the releases of a crate too,
/// under tags of its own, and those are none of the window's.
fn number(tag: &str) -> Option<Version> {
    Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()
}

/// Whether `latest` is a later version than `current`: `2.0.0` after
/// `2.0.0-alpha.3`, and that after every `1.x`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    number(latest).zip(number(current)).is_some_and(|(latest, current)| latest > current)
}

/// Whether `version` is an early build: one numbered `-alpha.3`.
pub fn is_early(version: &str) -> bool {
    number(version).is_some_and(|version| !version.pre.is_empty())
}

/// The newest version in GitHub's list of releases that `channel` gives and
/// that carries a window. By its number, not by its day: a mend of the stable
/// line put out after an alpha is behind it.
fn newest(releases: &Value, channel: Channel) -> Option<String> {
    let carries_a_window = |release: &Value| {
        let files = release.get("assets").and_then(Value::as_array).into_iter().flatten();
        files.filter_map(|file| file.get("name")?.as_str()).any(|name| name == FEED)
    };
    releases
        .as_array()?
        .iter()
        .filter(|release| carries_a_window(release))
        .filter_map(|release| number(release.get("tag_name")?.as_str()?))
        .filter(|version| channel == Channel::Alpha || version.pre.is_empty())
        .max()
        .map(|version| version.to_string())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        // A refusal comes with its reason, and where a page leads is read
        // rather than followed.
        .http_status_as_error(false)
        .max_redirects(0)
        .user_agent("rigger")
        .build()
        .new_agent()
}

fn no_answer(cause: impl ToString) -> Problem {
    Problem::NoAnswer { cause: cause.to_string() }
}

/// The newest version `channel` gives, whether or not it is newer than this
/// one.
///
/// The stable line is read off the address the page of the latest release
/// leads to. The API is asked only for the early builds, which no page names:
/// it takes sixty questions an hour from one address on the network, everybody
/// behind it together.
pub fn newest_of(channel: Channel) -> Result<Option<String>, Problem> {
    match channel {
        Channel::Stable => {
            let answer = agent().head(format!("{PAGES}/latest")).call().map_err(no_answer)?;
            let led = answer.headers().get("location").and_then(|to| to.to_str().ok());
            match led {
                Some(to) => Ok(tag_of(to)),
                None => Err(no_answer(answer.status())),
            }
        }
        Channel::Alpha => {
            let asked = agent().get(RECENT).header("Accept", "application/vnd.github+json").call();
            let mut answer = asked.map_err(no_answer)?;
            if !answer.status().is_success() {
                let left = answer.headers().get("x-ratelimit-remaining");
                return Err(match left.is_some_and(|left| left == "0") {
                    true => Problem::AskedTooOften,
                    false => no_answer(answer.status()),
                });
            }
            let text = answer.body_mut().read_to_string().map_err(no_answer)?;
            let releases = serde_json::from_str(&text).map_err(no_answer)?;
            Ok(newest(&releases, channel))
        }
    }
}

/// The version a release's page is of, by its address. None when the page of
/// the latest release leads to the list: nothing was released yet.
fn tag_of(page: &str) -> Option<String> {
    let tag = page.strip_prefix(PAGES)?.strip_prefix("/tag/")?;
    number(tag).map(|version| version.to_string())
}

/// Where the release `version` says what it brings and how it is signed.
pub fn feed_of(version: &str) -> String {
    format!("{PAGES}/download/v{version}/{FEED}")
}

/// The page of the release `version`.
pub fn page_of(version: &str) -> String {
    format!("{PAGES}/tag/v{version}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, files: &[&str]) -> Value {
        let assets: Vec<_> = files.iter().map(|name| serde_json::json!({ "name": name })).collect();
        serde_json::json!({ "tag_name": tag, "assets": assets })
    }

    #[test]
    fn early_builds_stand_between_two_majors_in_their_own_order() {
        let order = ["1.99.0", "2.0.0-alpha.1", "2.0.0-alpha.2", "2.0.0-alpha.10", "2.0.0", "2.0.1"];
        for pair in order.windows(2) {
            assert!(is_newer(pair[1], pair[0]), "{pair:?}");
            assert!(!is_newer(pair[0], pair[1]), "{pair:?}");
        }
        assert!(!is_newer("2.0.0", "2.0.0"));
        assert!(is_early("2.0.0-alpha.1") && !is_early("2.0.0"));
    }

    #[test]
    fn a_channel_gives_the_newest_by_number_among_those_with_a_window() {
        // As GitHub lists them: a mend of the stable line after an alpha, the
        // command line alone, a crate of the same repository.
        let out = Value::from(vec![
            release("v2.0.1", &[FEED]),
            release("v3.0.0-alpha.2", &["rigger-x86_64.zip"]),
            release("v3.0.0-alpha.1", &[FEED]),
            release("lacodda-mcp-v9.0.0", &[FEED]),
            release("v2.0.0", &[FEED]),
        ]);
        assert_eq!(newest(&out, Channel::Alpha).as_deref(), Some("3.0.0-alpha.1"));
        assert_eq!(newest(&out, Channel::Stable).as_deref(), Some("2.0.1"));
        // The major out, the alpha channel gives it.
        let out = Value::from(vec![release("v2.0.0-alpha.9", &[FEED]), release("v2.0.0", &[FEED])]);
        assert_eq!(newest(&out, Channel::Alpha).as_deref(), Some("2.0.0"));
        assert_eq!(newest(&Value::from(Vec::<Value>::new()), Channel::Alpha), None);
    }

    #[test]
    fn the_newest_stable_is_read_off_the_address_its_page_leads_to() {
        assert_eq!(tag_of(&page_of("2.0.0")).as_deref(), Some("2.0.0"));
        for none in [PAGES, "https://example.com/releases/tag/v9.0.0"] {
            assert_eq!(tag_of(none), None, "{none}");
        }
    }

    #[test]
    fn a_machine_that_never_chose_goes_on_with_the_line_its_window_came_from() {
        let dir = tempfile::tempdir().unwrap();
        let of = |version| followed(dir.path(), version);
        assert_eq!(of("2.0.0"), Channel::Stable);
        assert_eq!(of("2.0.0-alpha.1"), Channel::Alpha);
        for chosen in [Channel::Alpha, Channel::Stable] {
            follow(dir.path(), chosen).unwrap();
            assert_eq!((of("2.0.0"), of("2.0.0-alpha.1")), (chosen, chosen));
        }
    }
}
