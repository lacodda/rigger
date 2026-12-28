//! How the checks of a project's main branch stand, as GitHub says.
//!
//! A red branch is work nobody chose and everybody is held up by: the next
//! release cannot be tagged, and a session that does not know builds on top of
//! it. So it is asked about and kept in the record, where the packet, the queue
//! and the screens read one answer.
//!
//! The whole line is one question: GitHub gives the newest commit of every
//! main branch, with its checks, for the price of a single request. It is
//! asked by `sync`, and by whatever begins work - `session start`, `go` - when
//! the last answer has grown old.

use std::collections::BTreeMap;

use anyhow::Result;
use serde::Serialize;
use serde_json::Value;

use crate::db::{Db, Project};
use crate::github::{self, Unread};

/// How a branch's checks stand, taken together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum Standing {
    /// Its newest commit has none.
    Unchecked,
    Running,
    Green,
    Red,
}

/// How a check that did not pass ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum End {
    Failed,
    /// Nobody checked: it was stopped, or never given a machine.
    Cancelled,
    TimedOut,
}

impl End {
    pub const ALL: [End; 3] = [End::Failed, End::Cancelled, End::TimedOut];

    /// The word the record keeps.
    pub fn word(self) -> &'static str {
        match self {
            End::Failed => "failed",
            End::Cancelled => "cancelled",
            End::TimedOut => "timed-out",
        }
    }

    pub fn parse(word: &str) -> Option<End> {
        End::ALL.into_iter().find(|end| end.word() == word)
    }
}

/// A check that did not pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Failed {
    /// The workflow it is a job of; a status another service set has none.
    pub workflow: Option<String>,
    pub job: String,
    pub how: End,
    pub url: Option<String>,
}

impl Failed {
    fn line(&self) -> String {
        let name = match &self.workflow {
            Some(workflow) => format!("{workflow} · {}", self.job),
            None => self.job.clone(),
        };
        match self.how {
            End::Failed => name,
            End::Cancelled => format!("{name} (cancelled)"),
            End::TimedOut => format!("{name} (timed out)"),
        }
    }
}

/// What GitHub said of one main branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub branch: String,
    pub commit: String,
    pub subject: String,
    pub done: usize,
    pub total: usize,
    pub failed: Vec<Failed>,
    /// When the first of those that failed ended.
    pub failed_at: Option<String>,
}

/// The same as the record holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Checks {
    pub standing: Standing,
    pub branch: String,
    /// The newest commit of the branch: its hash and its subject.
    pub commit: String,
    pub subject: String,
    /// How many of its checks have ended, and how many there are.
    pub done: usize,
    pub total: usize,
    pub failed: Vec<Failed>,
    /// Since when it has been red. It stays while the checks of a newer commit
    /// run: they have not said it is mended.
    pub red_since: Option<String>,
    pub read_at: String,
}

impl Checks {
    pub fn standing_of(failed: usize, done: usize, total: usize) -> Standing {
        match (failed, total) {
            (1.., _) => Standing::Red,
            (0, 0) => Standing::Unchecked,
            (0, _) if done < total => Standing::Running,
            (0, _) => Standing::Green,
        }
    }

    pub fn is_red(&self) -> bool {
        self.standing == Standing::Red
    }

    /// What failed, a few of them by name.
    pub fn failures(&self) -> String {
        const NAMED: usize = 3;
        let named: Vec<String> = self.failed.iter().take(NAMED).map(Failed::line).collect();
        match self.failed.len().saturating_sub(NAMED) {
            0 => named.join(", "),
            more => format!("{} and {more} more", named.join(", ")),
        }
    }

    /// Where it stands, in a line.
    pub fn line(&self) -> String {
        let branch = &self.branch;
        let since = |red: &str| format!("since {}", red.split('T').next().unwrap_or(red));
        match self.standing {
            Standing::Unchecked => format!("{branch} has no checks"),
            Standing::Green => format!("{branch} is green"),
            Standing::Red => {
                let since = self.red_since.as_deref().map(|red| format!(" {}", since(red))).unwrap_or_default();
                format!("{branch} is red{since}: {}", self.failures())
            }
            Standing::Running => {
                let red = self
                    .red_since
                    .as_deref()
                    .map(|red| format!("; red {} before that", since(red)))
                    .unwrap_or_default();
                format!("{branch} is being checked, {} of {} done{red}", self.done, self.total)
            }
        }
    }
}

/// What a check that ended says of the branch: nothing, or that it is red.
fn end_of(conclusion: &str) -> Option<End> {
    match conclusion {
        "SUCCESS" | "NEUTRAL" | "SKIPPED" => None,
        "CANCELLED" => Some(End::Cancelled),
        "TIMED_OUT" => Some(End::TimedOut),
        _ => Some(End::Failed),
    }
}

/// One check as GitHub lists it.
struct Check<'a> {
    started: &'a str,
    ended: Option<&'a str>,
    /// `None` while it runs.
    result: Option<Option<End>>,
    url: Option<&'a str>,
}

/// Reads what GitHub said of one repository; nothing for one it could not
/// find, and for one with no commits.
fn seen(repository: &Value) -> Option<Seen> {
    let head = &repository["defaultBranchRef"];
    let commit = &head["target"];
    let text = |value: &Value| value.as_str().map(str::to_string);

    // Run again, or by the clock every night on one commit, a check is listed
    // once for each run: the newest is the one that counts.
    let mut newest: BTreeMap<(Option<&str>, &str), Check> = BTreeMap::new();
    for node in commit["statusCheckRollup"]["contexts"]["nodes"].as_array().into_iter().flatten() {
        let (name, check) = match node["context"].as_str() {
            Some(context) => (
                (None, context),
                Check {
                    started: node["createdAt"].as_str().unwrap_or_default(),
                    ended: node["createdAt"].as_str(),
                    result: match node["state"].as_str() {
                        Some("PENDING" | "EXPECTED") | None => None,
                        Some("SUCCESS") => Some(None),
                        Some(_) => Some(Some(End::Failed)),
                    },
                    url: node["targetUrl"].as_str(),
                },
            ),
            None => (
                (node["checkSuite"]["workflowRun"]["workflow"]["name"].as_str(), node["name"].as_str()?),
                Check {
                    started: node["startedAt"].as_str().unwrap_or_default(),
                    ended: node["completedAt"].as_str(),
                    result: node["conclusion"].as_str().filter(|_| node["status"] == "COMPLETED").map(end_of),
                    url: node["detailsUrl"].as_str(),
                },
            ),
        };
        match newest.get(&name) {
            Some(known) if known.started > check.started => {}
            _ => {
                newest.insert(name, check);
            }
        }
    }

    let failures = || newest.iter().filter_map(|(name, check)| Some((name, check, check.result??)));
    Some(Seen {
        branch: text(&head["name"])?,
        commit: text(&commit["oid"])?,
        subject: text(&commit["messageHeadline"])?,
        done: newest.values().filter(|check| check.result.is_some()).count(),
        total: newest.len(),
        failed: failures()
            .map(|((workflow, job), check, how)| Failed {
                workflow: workflow.map(str::to_string),
                job: job.to_string(),
                how,
                url: check.url.map(str::to_string),
            })
            .collect(),
        failed_at: failures().filter_map(|(_, check, _)| check.ended).min().map(str::to_string),
    })
}

/// The question about these repositories, each `owner/name`.
fn question(repos: &[&str]) -> String {
    let asked: String = repos
        .iter()
        .enumerate()
        .filter_map(|(n, repo)| {
            let (owner, name) = repo.split_once('/')?;
            let quoted = |text: &str| Value::from(text).to_string();
            Some(format!("r{n}: repository(owner: {}, name: {}) {{ ...Head }}\n", quoted(owner), quoted(name)))
        })
        .collect();
    format!(
        "query {{\n{asked}}}\n\
         fragment Head on Repository {{ defaultBranchRef {{ name target {{ ... on Commit {{ oid messageHeadline statusCheckRollup {{ contexts(first: 100) {{ nodes {{\n\
         ... on CheckRun {{ name status conclusion startedAt completedAt detailsUrl checkSuite {{ workflowRun {{ workflow {{ name }} }} }} }}\n\
         ... on StatusContext {{ context state createdAt targetUrl }}\n\
         }} }} }} }} }} }} }}"
    )
}

/// What came of asking about one project.
#[derive(Debug, Clone, Serialize)]
pub struct Read {
    #[serde(flatten)]
    pub checks: Checks,
    /// Whether it stands otherwise than the record had it.
    pub newly: bool,
    #[serde(skip)]
    pub was_red: bool,
    #[serde(skip)]
    pub project: i64,
}

/// Asks GitHub about the main branches of these projects and records what it
/// says. One whose answer is younger than `age` is left as it is.
pub fn read(db: &Db, projects: &[Project], age: jiff::SignedDuration) -> Result<Result<Vec<Read>, Unread>> {
    let old = jiff::Timestamp::now() - age;
    let mut asked = Vec::new();
    for project in projects.iter().filter(|p| p.kind.reads_git() && p.retired_at.is_none()) {
        let Some(repo) = project.remote.as_deref().and_then(github::repo_of) else {
            continue;
        };
        let known = db.checks(project.id)?;
        let fresh = known
            .as_ref()
            .and_then(|checks| checks.read_at.parse::<jiff::Timestamp>().ok())
            .is_some_and(|read| read > old);
        if !fresh {
            asked.push((project.id, repo, known));
        }
    }
    if asked.is_empty() {
        return Ok(Ok(Vec::new()));
    }
    let answer = match github::graphql(&question(&asked.iter().map(|(_, repo, _)| repo.as_str()).collect::<Vec<_>>())) {
        Ok(answer) => answer,
        Err(unread) => return Ok(Err(unread)),
    };
    let mut read = Vec::new();
    for (n, (project, _, stood)) in asked.into_iter().enumerate() {
        let Some(seen) = seen(&answer[format!("r{n}")]) else {
            continue;
        };
        let checks = db.set_checks(project, &seen)?;
        read.push(Read {
            newly: stood.as_ref().map(|stood| stood.standing) != Some(checks.standing),
            was_red: stood.is_some_and(|stood| stood.red_since.is_some()),
            checks,
            project,
        });
    }
    Ok(Ok(read))
}

/// The same where work begins and the answer is a help, not the question: no
/// `gh` and no network are a way of working, and nothing is said of them.
pub fn look(db: &Db, projects: &[Project], age: jiff::SignedDuration) -> Result<()> {
    read(db, projects, age)?.map(drop).or(Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn run(workflow: &str, name: &str, started: &str, conclusion: Option<&str>) -> Value {
        json!({
            "name": name,
            "status": if conclusion.is_some() { "COMPLETED" } else { "IN_PROGRESS" },
            "conclusion": conclusion,
            "startedAt": started,
            "completedAt": conclusion.map(|_| started),
            "detailsUrl": format!("https://example.com/{name}"),
            "checkSuite": { "workflowRun": { "workflow": { "name": workflow } } },
        })
    }

    fn repository(nodes: &[Value]) -> Value {
        json!({ "defaultBranchRef": { "name": "main", "target": {
            "oid": "c0ffee", "messageHeadline": "feat: draw the header",
            "statusCheckRollup": { "contexts": { "nodes": nodes } },
        } } })
    }

    #[test]
    fn a_check_run_again_is_read_by_its_newest_run() {
        let night = |day: &str, end: &str| run("Audit", "crates", &format!("2026-12-{day}T03:00:00Z"), Some(end));
        let red = seen(&repository(&[night("21", "SUCCESS"), night("22", "FAILURE")])).unwrap();
        assert_eq!((red.done, red.total, red.failed.len()), (1, 1, 1));
        assert_eq!(red.failed_at.as_deref(), Some("2026-12-22T03:00:00Z"));
        // Listed the other way round, it is the same history.
        let mended = seen(&repository(&[night("23", "SUCCESS"), night("22", "FAILURE")])).unwrap();
        assert!(mended.failed.is_empty(), "{:?}", mended.failed);
        // A job of the same name in another workflow is another check.
        let two = seen(&repository(&[
            night("22", "FAILURE"),
            run("CI", "crates", "2026-12-23T03:00:00Z", Some("SUCCESS")),
        ]))
        .unwrap();
        assert_eq!((two.total, two.failed.len()), (2, 1));
    }

    #[test]
    fn what_did_not_check_did_not_pass() {
        for (conclusion, end) in [
            ("SUCCESS", None),
            ("SKIPPED", None),
            ("NEUTRAL", None),
            ("FAILURE", Some(End::Failed)),
            ("STARTUP_FAILURE", Some(End::Failed)),
            ("CANCELLED", Some(End::Cancelled)),
            ("TIMED_OUT", Some(End::TimedOut)),
        ] {
            let seen = seen(&repository(&[run("CI", "linux", "2026-12-22T03:00:00Z", Some(conclusion))])).unwrap();
            assert_eq!(seen.failed.first().map(|failed| failed.how), end, "{conclusion}");
            assert_eq!(seen.done, 1);
        }
    }

    #[test]
    fn a_status_another_service_sets_is_a_check_too() {
        let status = |state: &str| json!({ "context": "preview", "state": state, "createdAt": "2026-12-22T03:00:00Z", "targetUrl": null });
        for (state, done, failed) in [("PENDING", 0, 0), ("SUCCESS", 1, 0), ("ERROR", 1, 1)] {
            let seen = seen(&repository(&[status(state)])).unwrap();
            assert_eq!((seen.done, seen.failed.len()), (done, failed), "{state}");
        }
    }

    #[test]
    fn a_repository_that_did_not_answer_says_nothing() {
        assert_eq!(seen(&Value::Null), None);
        assert_eq!(seen(&json!({ "defaultBranchRef": null })), None);
        let unchecked = seen(&json!({ "defaultBranchRef": { "name": "main", "target": {
            "oid": "c0ffee", "messageHeadline": "feat: begin", "statusCheckRollup": null,
        } } }))
        .unwrap();
        assert_eq!(unchecked.total, 0);
    }

    #[test]
    fn a_name_cannot_step_out_of_the_question() {
        let asked = question(&["acme/widget", "acme/a\"b"]);
        assert!(asked.contains(r#"r0: repository(owner: "acme", name: "widget")"#), "{asked}");
        assert!(asked.contains(r#"r1: repository(owner: "acme", name: "a\"b")"#), "{asked}");
    }
}
