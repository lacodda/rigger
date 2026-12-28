//! The releases of rigger, and which of its two lines this machine follows.
//!
//! The stable line is what everybody gets. The alpha is early builds of the
//! next major version, numbered `2.0.0-alpha.3`, for whoever asked for them.
//! Both lie among the project's releases on GitHub, an alpha marked there as a
//! pre-release: "the latest release" is always a stable one, and an alpha is
//! looked for in the list.
//!
//! Not every release carries everything: a 1.x has no window, and an early
//! build may go out for some machines only. So whoever asks for the newest says
//! by which file a release has it.

use std::io;
use std::path::Path;
use std::time::Duration;

use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The project's releases as a person sees them.
const PAGES: &str = "https://github.com/lacodda/rigger/releases";
/// The same as GitHub lists them to a program.
const LIST: &str = "https://api.github.com/repos/lacodda/rigger/releases";
/// Names another place that answers for both, for a run that is not to ask the
/// real one.
pub const PLACE_ENV: &str = "RIGGER_RELEASES";
/// Where what is followed is kept.
const FILE: &str = "updates.json";

/// Why the newest release is not known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unanswered {
    /// Nothing answered, or not as GitHub does.
    NoAnswer(String),
    /// GitHub takes no more questions from this address for now.
    AskedTooOften,
}

impl std::fmt::Display for Unanswered {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Unanswered::NoAnswer(cause) => write!(f, "GitHub did not say what the newest rigger is: {cause}"),
            Unanswered::AskedTooOften => f.write_str("GitHub takes no more questions from this address for now; it does again within the hour"),
        }
    }
}

/// Which of rigger's lines this machine is given updates from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum Channel {
    /// Releases of the present major version.
    #[default]
    Stable,
    /// Early builds of the next one as well: whichever is newer.
    Alpha,
}

impl Channel {
    pub fn word(self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Alpha => "alpha",
        }
    }
}

/// The channel chosen here, where `dir` keeps it. A program that is itself an
/// early build, on a machine that never chose, came from the alpha and goes on
/// with it.
pub fn followed(dir: &Path, current: &str) -> Channel {
    #[derive(Deserialize)]
    struct Kept {
        channel: Channel,
    }
    std::fs::read_to_string(dir.join(FILE))
        .ok()
        .and_then(|text| serde_json::from_str::<Kept>(&text).ok())
        .map_or_else(|| if is_early(current) { Channel::Alpha } else { Channel::Stable }, |kept| kept.channel)
}

pub fn follow(dir: &Path, channel: Channel) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    std::fs::write(dir.join(FILE), format!("{:#}\n", serde_json::json!({ "channel": channel })))
}

/// The version a tag names. The repository holds the releases of a crate too,
/// under tags of its own, and those are none of rigger's.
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

/// Whether a release has what is asked for: by its version and the name of one
/// of its files.
pub type Carries<'a> = &'a dyn Fn(&str, &str) -> bool;

/// The newest version in GitHub's list of releases that `channel` gives and
/// that carries what is asked for. By its number, not by its day: a mend of the
/// stable line put out after an alpha is behind it.
fn newest(releases: &Value, channel: Channel, carries: Carries) -> Option<String> {
    let has_it = |release: &Value, version: &Version| {
        let version = version.to_string();
        let files = release.get("assets").and_then(Value::as_array).into_iter().flatten();
        files.filter_map(|file| file.get("name")?.as_str()).any(|name| carries(&version, name))
    };
    releases
        .as_array()?
        .iter()
        .filter_map(|release| Some((release, number(release.get("tag_name")?.as_str()?)?)))
        .filter(|(_, version)| channel == Channel::Alpha || version.pre.is_empty())
        .filter(|(release, version)| has_it(release, version))
        .map(|(_, version)| version)
        .max()
        .map(|version| version.to_string())
}

/// Where the releases are, by their pages and by their list.
fn places() -> (String, String) {
    match std::env::var(PLACE_ENV) {
        Ok(place) => (place.clone(), place),
        Err(_) => (PAGES.to_string(), LIST.to_string()),
    }
}

fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig};
    // The certificates this machine trusts, as its browser does: behind a
    // proxy that opens what goes through it, a list of our own trusts nobody.
    let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        // A refusal comes with its reason, and where a page leads is read
        // rather than followed.
        .http_status_as_error(false)
        .max_redirects(0)
        .user_agent("rigger")
        .tls_config(tls)
        .build()
        .new_agent()
}

fn no_answer(cause: impl ToString) -> Unanswered {
    Unanswered::NoAnswer(cause.to_string())
}

/// The newest version `channel` gives, whether or not it is newer than this
/// one.
///
/// The stable line is read off the address the page of the latest release
/// leads to. The list is asked for only for the early builds, which no page
/// names: GitHub takes sixty such questions an hour from one address on the
/// network, everybody behind it together.
pub fn newest_of(channel: Channel, carries: Carries) -> Result<Option<String>, Unanswered> {
    let (pages, list) = places();
    match channel {
        Channel::Stable => {
            let answer = agent().head(format!("{pages}/latest")).call().map_err(no_answer)?;
            let led = answer.headers().get("location").and_then(|to| to.to_str().ok());
            match led {
                Some(to) => Ok(tag_of(&pages, to)),
                None => Err(no_answer(answer.status())),
            }
        }
        Channel::Alpha => {
            let asked = agent()
                .get(format!("{list}?per_page=30"))
                .header("Accept", "application/vnd.github+json")
                .call();
            let mut answer = asked.map_err(no_answer)?;
            if !answer.status().is_success() {
                let left = answer.headers().get("x-ratelimit-remaining");
                return Err(match left.is_some_and(|left| left == "0") {
                    true => Unanswered::AskedTooOften,
                    false => no_answer(answer.status()),
                });
            }
            let text = answer.body_mut().read_to_string().map_err(no_answer)?;
            let releases = serde_json::from_str(&text).map_err(no_answer)?;
            Ok(newest(&releases, channel, carries))
        }
    }
}

/// The version a release's page is of, by its address. None when the page of
/// the latest release leads to the list: nothing was released yet.
fn tag_of(pages: &str, page: &str) -> Option<String> {
    let tag = page.strip_prefix(pages)?.strip_prefix("/tag/")?;
    number(tag).map(|version| version.to_string())
}

/// The address of a file of the release `version`.
pub fn file_of(version: &str, file: &str) -> String {
    format!("{}/download/v{version}/{file}", places().0)
}

/// The page of the release `version`.
pub fn page_of(version: &str) -> String {
    format!("{}/tag/v{version}", places().0)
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
    fn a_channel_gives_the_newest_by_number_among_those_that_carry_it() {
        const FEED: &str = "latest.json";
        let newest = |out: &Value, channel| newest(out, channel, &|_, file| file == FEED);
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
        // The name of a file may have the version in it.
        let out = Value::from(vec![release("v2.1.0", &["rigger-v2.0.0.zip"]), release("v2.0.0", &["rigger-v2.0.0.zip"])]);
        let named = |version: &str, file: &str| file == format!("rigger-v{version}.zip");
        assert_eq!(super::newest(&out, Channel::Alpha, &named).as_deref(), Some("2.0.0"));
    }

    #[test]
    fn the_newest_stable_is_read_off_the_address_its_page_leads_to() {
        assert_eq!(tag_of(PAGES, &format!("{PAGES}/tag/v2.0.0")).as_deref(), Some("2.0.0"));
        for none in [PAGES, "https://example.com/releases/tag/v9.0.0"] {
            assert_eq!(tag_of(PAGES, none), None, "{none}");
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
