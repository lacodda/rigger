//! How the checks of a project's branches stand, as GitHub says: of the main
//! one, and of the one a milestone is built in beside it.
//!
//! A red branch is work nobody chose and everybody is held up by: the next
//! release cannot be tagged, and a session that does not know builds on top of
//! it. So it is asked about and kept in the record, where the packet, the queue
//! and the screens read one answer.
//!
//! The whole line is one question: GitHub gives the newest commit of every
//! branch, with its checks, for the price of a single request. It is
//! asked by `sync`, and by whatever begins work - `session start`, `go` - when
//! the last answer has grown old.

use std::collections::BTreeMap;

use anyhow::Result;
use serde::Serialize;
use serde_json::Value;

use crate::db::{Db, Project};
use crate::github::{self, Unread};

/// The branch a milestone is built in while the main one goes on.
pub const NEXT: &str = "next";

/// How a branch's checks stand, taken together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Standing {
    /// Its newest commit has none.
    Unchecked,
    Running,
    Green,
    /// None failed, and one was stopped before it said anything: GitHub had no
    /// machine for it, or somebody cancelled it.
    CutShort,
    Red,
}

/// How a check that did not pass ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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

/// A check that ended and did not pass.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Unpassed {
    /// The workflow it is a job of; a status another service set has none.
    pub workflow: Option<String>,
    pub job: String,
    pub how: End,
    pub url: Option<String>,
}

impl Unpassed {
    fn name(&self) -> String {
        match &self.workflow {
            Some(workflow) => format!("{workflow} · {}", self.job),
            None => self.job.clone(),
        }
    }

    /// The run it is a job of, by the number `gh` takes.
    fn run(&self) -> Option<&str> {
        let (_, after) = self.url.as_deref()?.split_once("/actions/runs/")?;
        let run = after.split('/').next()?;
        (!run.is_empty() && run.bytes().all(|b| b.is_ascii_digit())).then_some(run)
    }
}

/// What GitHub said of one branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seen {
    pub branch: String,
    /// Whether it is the main one, and not [`NEXT`].
    pub main: bool,
    pub commit: String,
    pub subject: String,
    pub done: usize,
    pub total: usize,
    pub unpassed: Vec<Unpassed>,
    /// When the first of those that failed ended.
    pub failed_at: Option<String>,
}

/// The same as the record holds it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Checks {
    pub standing: Standing,
    pub branch: String,
    /// Whether it is the main one, and not the one a milestone is built in.
    pub main: bool,
    /// The newest commit of the branch: its hash and its subject.
    pub commit: String,
    pub subject: String,
    /// How many of its checks have ended, and how many there are.
    pub done: usize,
    pub total: usize,
    pub unpassed: Vec<Unpassed>,
    /// Since when it has been red. It stays while the checks of a newer commit
    /// run: they have not said it is mended.
    pub red_since: Option<String>,
    pub read_at: String,
}

impl Checks {
    pub fn standing_of(unpassed: &[Unpassed], done: usize, total: usize) -> Standing {
        if unpassed.iter().any(|check| check.how != End::Cancelled) {
            Standing::Red
        } else if done < total {
            Standing::Running
        } else if !unpassed.is_empty() {
            Standing::CutShort
        } else if total == 0 {
            Standing::Unchecked
        } else {
            Standing::Green
        }
    }

    /// Whether somebody has work to do before the branch is green: to mend it,
    /// or to run again what was stopped.
    pub fn call_for_work(&self) -> bool {
        matches!(self.standing, Standing::Red | Standing::CutShort)
    }

    /// Those that did not pass, a few of them by name.
    fn named(&self, name: impl Fn(&Unpassed) -> String) -> String {
        const NAMED: usize = 3;
        let named: Vec<String> = self.unpassed.iter().take(NAMED).map(name).collect();
        match self.unpassed.len().saturating_sub(NAMED) {
            0 => named.join(", "),
            more => format!("{} and {more} more", named.join(", ")),
        }
    }

    /// What starts again the runs that were cut short.
    fn again(&self) -> String {
        let mut runs: Vec<&str> = self.unpassed.iter().filter_map(Unpassed::run).collect();
        runs.sort_unstable();
        runs.dedup();
        match runs.as_slice() {
            [] => String::new(),
            [run] => format!("; `gh run rerun {run} --failed` runs it again"),
            [run, ..] => format!("; `gh run rerun {run} --failed` runs the first of them again"),
        }
    }

    /// Where it stands, in a line.
    pub fn line(&self) -> String {
        let branch = &self.branch;
        let since = |red: &str| format!("since {}", red.split('T').next().unwrap_or(red));
        let before = || {
            let red = self.red_since.as_deref();
            red.map(|red| format!("; red {} before that", since(red))).unwrap_or_default()
        };
        match self.standing {
            Standing::Unchecked => format!("{branch} has no checks"),
            Standing::Green => format!("{branch} is green"),
            Standing::Red => {
                let since = self.red_since.as_deref().map(|red| format!(" {}", since(red))).unwrap_or_default();
                let named = self.named(|check| match check.how {
                    End::Failed => check.name(),
                    End::Cancelled => format!("{} (cancelled)", check.name()),
                    End::TimedOut => format!("{} (timed out)", check.name()),
                });
                format!("{branch} is red{since}: {named}")
            }
            Standing::CutShort => format!(
                "{branch} was not checked to the end, GitHub cancelled {}{}{}",
                self.named(Unpassed::name),
                before(),
                self.again()
            ),
            Standing::Running => format!("{branch} is being checked, {} of {} done{}", self.done, self.total, before()),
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

/// Reads what GitHub said of one repository, the main branch first; nothing for
/// one it could not find, and for one with no commits.
///
/// The other branch counts for as long as it holds something the main one does
/// not: a milestone out was merged, and what the branch left behind says stands
/// on is nobody's work any more.
fn seen(repository: &Value) -> Vec<Seen> {
    let main = &repository["defaultBranchRef"];
    let next = Some(&repository["next"]).filter(|_| main["compare"]["aheadBy"].as_u64().is_some_and(|ahead| ahead > 0));
    let Some(main) = head_of(main, true) else {
        return Vec::new();
    };
    std::iter::once(main).chain(next.and_then(|next| head_of(next, false))).collect()
}

/// Reads what GitHub said of the newest commit of one branch.
fn head_of(head: &Value, main: bool) -> Option<Seen> {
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

    let unpassed = || newest.iter().filter_map(|(name, check)| Some((name, check, check.result??)));
    Some(Seen {
        branch: text(&head["name"])?,
        main,
        commit: text(&commit["oid"])?,
        subject: text(&commit["messageHeadline"])?,
        done: newest.values().filter(|check| check.result.is_some()).count(),
        total: newest.len(),
        unpassed: unpassed()
            .map(|((workflow, job), check, how)| Unpassed {
                workflow: workflow.map(str::to_string),
                job: job.to_string(),
                how,
                url: check.url.map(str::to_string),
            })
            .collect(),
        failed_at: unpassed()
            .filter(|(_, _, how)| *how != End::Cancelled)
            .filter_map(|(_, check, _)| check.ended)
            .min()
            .map(str::to_string),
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
            Some(format!(
                "r{n}: repository(owner: {}, name: {}) {{ ...Branches }}\n",
                quoted(owner),
                quoted(name)
            ))
        })
        .collect();
    format!(
        "query {{\n{asked}}}\n\
         fragment Branches on Repository {{\n\
         defaultBranchRef {{ ...Head compare(headRef: \"{NEXT}\") {{ aheadBy }} }}\n\
         next: ref(qualifiedName: \"refs/heads/{NEXT}\") {{ ...Head }} }}\n\
         fragment Head on Ref {{ name target {{ ... on Commit {{ oid messageHeadline statusCheckRollup {{ contexts(first: 100) {{ nodes {{\n\
         ... on CheckRun {{ name status conclusion startedAt completedAt detailsUrl checkSuite {{ workflowRun {{ workflow {{ name }} }} }} }}\n\
         ... on StatusContext {{ context state createdAt targetUrl }}\n\
         }} }} }} }} }} }}"
    )
}

/// What came of asking about one branch.
#[derive(Debug, Clone, Serialize)]
pub struct Read {
    #[serde(flatten)]
    pub checks: Checks,
    /// Whether it stands otherwise than the record had it.
    pub newly: bool,
    /// Whether it was red until now, or cut short.
    #[serde(skip)]
    pub called_for_work: bool,
    #[serde(skip)]
    pub project: i64,
}

impl Read {
    /// Whether it is green again.
    pub fn mended(&self) -> bool {
        self.called_for_work && self.checks.standing == Standing::Green
    }
}

/// Asks GitHub about the branches of these projects and records what it says.
/// One whose answer is younger than `age` is left as it is.
pub fn read(db: &Db, projects: &[Project], age: jiff::SignedDuration) -> Result<Result<Vec<Read>, Unread>> {
    let old = jiff::Timestamp::now() - age;
    let mut asked = Vec::new();
    for project in projects.iter().filter(|p| p.kind.reads_git() && p.retired_at.is_none()) {
        let Some(repo) = project.remote.as_deref().and_then(github::repo_of) else {
            continue;
        };
        let known = db.checks(project.id)?;
        let fresh = known
            .first()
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
        let seen = seen(&answer[format!("r{n}")]);
        if seen.is_empty() {
            continue;
        }
        for checks in db.set_checks(project, &seen)? {
            let stood = stood.iter().find(|stood| stood.branch == checks.branch);
            read.push(Read {
                newly: stood.map(|stood| stood.standing) != Some(checks.standing),
                called_for_work: stood.is_some_and(|stood| stood.red_since.is_some() || stood.call_for_work()),
                checks,
                project,
            });
        }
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

    fn head(name: &str, nodes: &[Value]) -> Value {
        json!({ "name": name, "target": {
            "oid": "c0ffee", "messageHeadline": "feat: draw the header",
            "statusCheckRollup": { "contexts": { "nodes": nodes } },
        } })
    }

    fn main_of(nodes: &[Value]) -> Seen {
        seen(&json!({ "defaultBranchRef": head("main", nodes) })).remove(0)
    }

    /// The same as the record gives it back.
    fn checks(seen: Seen) -> Checks {
        Checks {
            standing: Checks::standing_of(&seen.unpassed, seen.done, seen.total),
            branch: seen.branch,
            main: seen.main,
            commit: seen.commit,
            subject: seen.subject,
            done: seen.done,
            total: seen.total,
            unpassed: seen.unpassed,
            red_since: seen.failed_at,
            read_at: "2026-12-23T03:00:00Z".into(),
        }
    }

    #[test]
    fn a_check_run_again_is_read_by_its_newest_run() {
        let night = |day: &str, end: &str| run("Audit", "crates", &format!("2026-12-{day}T03:00:00Z"), Some(end));
        let red = main_of(&[night("21", "SUCCESS"), night("22", "FAILURE")]);
        assert_eq!((red.done, red.total, red.unpassed.len()), (1, 1, 1));
        assert_eq!(red.failed_at.as_deref(), Some("2026-12-22T03:00:00Z"));
        // Listed the other way round, it is the same history.
        let mended = main_of(&[night("23", "SUCCESS"), night("22", "FAILURE")]);
        assert!(mended.unpassed.is_empty(), "{:?}", mended.unpassed);
        // A job of the same name in another workflow is another check.
        let two = main_of(&[night("22", "FAILURE"), run("CI", "crates", "2026-12-23T03:00:00Z", Some("SUCCESS"))]);
        assert_eq!((two.total, two.unpassed.len()), (2, 1));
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
            let seen = main_of(&[run("CI", "linux", "2026-12-22T03:00:00Z", Some(conclusion))]);
            assert_eq!(seen.unpassed.first().map(|check| check.how), end, "{conclusion}");
            assert_eq!(seen.done, 1);
        }
    }

    #[test]
    fn a_check_stopped_is_run_again_and_not_mended() {
        let ended = |job: &str, conclusion| {
            let mut run = run("CI", job, "2026-12-22T03:00:00Z", conclusion);
            run["detailsUrl"] = "https://github.com/acme/widget/actions/runs/71/job/8".into();
            run
        };
        let stopped = ended("macos", Some("CANCELLED"));
        let cut = checks(main_of(&[ended("linux", Some("SUCCESS")), stopped.clone()]));
        assert_eq!((cut.standing, cut.red_since.as_deref()), (Standing::CutShort, None));
        assert_eq!(
            cut.line(),
            "main was not checked to the end, GitHub cancelled CI · macos; `gh run rerun 71 --failed` runs it again"
        );
        // Beside one that failed it is told apart from it.
        let red = checks(main_of(&[ended("linux", Some("FAILURE")), stopped.clone()]));
        assert_eq!(red.line(), "main is red since 2026-12-22: CI · linux, CI · macos (cancelled)");
        // While another still runs nobody has to do anything yet.
        assert!(!checks(main_of(&[ended("linux", None), stopped])).call_for_work());
    }

    #[test]
    fn a_milestone_built_beside_the_main_branch_is_asked_about_too() {
        let failed = [run("CI", "linux", "2026-12-22T03:00:00Z", Some("FAILURE"))];
        let branches = |ahead: Value| {
            let mut main = head("main", &[]);
            main["compare"] = ahead;
            let seen = seen(&json!({ "defaultBranchRef": main, "next": head("next", &failed) }));
            seen.into_iter().map(|seen| (seen.branch, seen.main, seen.unpassed.len())).collect::<Vec<_>>()
        };
        let main = ("main".to_string(), true, 0);
        assert_eq!(branches(json!({ "aheadBy": 3 })), [main.clone(), ("next".to_string(), false, 1)]);
        // Merged, it is history; and most projects have none.
        assert_eq!(branches(json!({ "aheadBy": 0 })), [main.clone()]);
        assert_eq!(branches(Value::Null), [main]);
    }

    #[test]
    fn a_status_another_service_sets_is_a_check_too() {
        let status = |state: &str| json!({ "context": "preview", "state": state, "createdAt": "2026-12-22T03:00:00Z", "targetUrl": null });
        for (state, done, failed) in [("PENDING", 0, 0), ("SUCCESS", 1, 0), ("ERROR", 1, 1)] {
            let seen = main_of(&[status(state)]);
            assert_eq!((seen.done, seen.unpassed.len()), (done, failed), "{state}");
        }
    }

    #[test]
    fn a_repository_that_did_not_answer_says_nothing() {
        assert_eq!(seen(&Value::Null), []);
        assert_eq!(seen(&json!({ "defaultBranchRef": null })), []);
        let mut unchecked = head("main", &[]);
        unchecked["target"]["statusCheckRollup"] = Value::Null;
        assert_eq!(seen(&json!({ "defaultBranchRef": unchecked }))[0].total, 0);
    }

    #[test]
    fn a_name_cannot_step_out_of_the_question() {
        let asked = question(&["acme/widget", "acme/a\"b"]);
        assert!(asked.contains(r#"r0: repository(owner: "acme", name: "widget")"#), "{asked}");
        assert!(asked.contains(r#"r1: repository(owner: "acme", name: "a\"b")"#), "{asked}");
    }
}
