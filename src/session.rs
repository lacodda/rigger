//! A session: the events of one sitting, gathered under one roof.
//!
//! Until now an event knew its project and its day and nothing else, so
//! "what did we do last time" could only be answered by a window of days -
//! which is wrong in both directions. Two sessions in an evening became one
//! blur; a session spanning midnight became two.
//!
//! A session fixes the boundary by recording it. Everything written while
//! one is open belongs to it, `end` says what that was, and the next
//! packet can open with the difference rather than with a fixed number of
//! recent events.
//!
//! The end-of-session ritual is the thing this replaces. It has always been
//! a list in a skill file that the assistant had to remember at exactly the
//! moment it was running out of context - which is when it is least likely
//! to remember anything. A ritual that depends on remembering is a ritual
//! that stops happening.

use serde::Serialize;

use crate::context::headline;
use crate::db::{NextStep, RecentEvent, Session, ToNeighbour};

/// What one session turned out to hold.
#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub project: String,
    pub session: i64,
    pub started_at: String,
    pub ended_at: String,
    pub decisions: Vec<String>,
    pub findings: Vec<String>,
    pub pitfalls: Vec<String>,
    pub changes: Vec<String>,
    /// Questions raised for the owner during the session.
    pub questions: Vec<String>,
    /// The line the next session starts from, if one was set.
    pub next_step: Option<NextStep>,
    /// What it wrote about other projects.
    pub to_neighbours: Vec<ToNeighbour>,
    /// Versions whose tags landed inside the session.
    pub shipped: Vec<String>,
    /// What it said about where the work stands: the state lines it wrote,
    /// oldest first.
    pub state: Vec<String>,
    /// Tasks closed while it was open.
    pub tasks_closed: Vec<String>,
    /// Commits made while it was open, by their subject line.
    ///
    /// Not counted as recorded - git wrote them, not the session - but they
    /// are what the session did, and the diary's "done" is the one place
    /// where the work matters more than who wrote it down.
    pub commits: Vec<String>,
}

impl Summary {
    /// Whether anything at all was recorded.
    ///
    /// A session that recorded nothing is not a failure - some sittings are
    /// reading - but it is the one case where `end` has nothing to say and
    /// should say so in a line rather than print empty headings.
    pub fn empty(&self) -> bool {
        self.decisions.is_empty()
            && self.findings.is_empty()
            && self.pitfalls.is_empty()
            && self.changes.is_empty()
            && self.questions.is_empty()
            && self.shipped.is_empty()
            && self.state.is_empty()
            && self.tasks_closed.is_empty()
            && self.commits.is_empty()
            && self.to_neighbours.is_empty()
    }

    /// What the session did, for the diary's "done": the tasks it closed,
    /// the changes it recorded, and the commits it made - each said once.
    ///
    /// The three overlap: a change recorded by hand often repeats the commit
    /// it describes. A line already said, by any of them, is not said again.
    pub fn done(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for line in self.tasks_closed.iter().chain(&self.changes).chain(&self.commits) {
            let line = line.trim();
            if !line.is_empty() && !out.iter().any(|seen| seen.eq_ignore_ascii_case(line)) {
                out.push(line.to_string());
            }
        }
        out
    }

    pub fn recorded(&self) -> usize {
        self.decisions.len() + self.findings.len() + self.pitfalls.len() + self.changes.len() + self.questions.len() + self.state.len()
    }

    /// What the ritual asks the assistant to check before it stops.
    ///
    /// Not a scolding and not a gate: `end` closes the session either way.
    /// These are the two things the written ritual asks for by name and the
    /// two most often missing, because they are the last steps of a session
    /// and a session ends when attention has run out.
    pub fn missing(&self) -> Vec<String> {
        let mut out = Vec::new();
        match &self.next_step {
            None => out.push("no next step - the next session will open without a first line".to_string()),
            // One of an earlier sitting says nothing of this one's work.
            Some(next) if next.at < self.started_at && !self.empty() => {
                out.push(format!("a next step of its own - the one there is was {}", next.standing()));
            }
            Some(_) => {}
        }
        // Work with nothing written down about why is work the record cannot
        // explain later. A session that shipped or changed something and
        // recorded no reasoning is the shape this is looking for.
        if !self.changes.is_empty() && self.decisions.is_empty() && self.findings.is_empty() && self.pitfalls.is_empty() {
            out.push("changes but no decision, finding or pitfall - nothing says why".to_string());
        }
        out
    }
}

/// Sorts a session's events into the summary's lists.
pub fn summarise(
    project: &str,
    session: &Session,
    events: &[RecentEvent],
    shipped: Vec<String>,
    tasks_closed: Vec<String>,
    commits: Vec<String>,
    next_step: Option<NextStep>,
) -> Summary {
    let mut summary = Summary {
        project: project.to_string(),
        session: session.id,
        started_at: session.started_at.clone(),
        ended_at: session.ended_at.clone().unwrap_or_default(),
        decisions: Vec::new(),
        findings: Vec::new(),
        pitfalls: Vec::new(),
        changes: Vec::new(),
        questions: Vec::new(),
        next_step,
        to_neighbours: Vec::new(),
        shipped,
        state: Vec::new(),
        tasks_closed,
        commits,
    };
    for event in events {
        // The chronicle read out of commit messages is not what a session
        // did - it is what git already says, and `sync` writes it whenever
        // it runs. Counting it here would make every session look busy.
        if event.from_git {
            continue;
        }
        let into = match event.kind.as_str() {
            "decision" => &mut summary.decisions,
            "finding" => &mut summary.findings,
            // A blocker is a trap that happens to stop the tag: the diary
            // reads it among the others.
            "pitfall" | "blocker" => &mut summary.pitfalls,
            "change" => &mut summary.changes,
            "question" => &mut summary.questions,
            _ => continue,
        };
        into.push(event.body.clone());
    }
    summary
}

/// The diary entry a session leaves behind.
///
/// Composed from what the session recorded, not written for it. rigger has
/// no opinion about the day and inventing one would put words in the
/// owner's diary that nobody said - so the entry is the session's own
/// sentences, arranged, with the headings the hub already uses.
///
/// It is a draft as much as an entry: `session draft` prints it before the
/// sitting closes, the assistant edits it rather than writing one from a
/// blank page, and `session end --entry` puts the edited text in its place.
pub fn diary_entry(summary: &Summary, day: &str, heading: Option<&str>) -> String {
    let mut out = format!("{}\n", entry_heading(day, heading));

    let section = |out: &mut String, label: &str, items: &[String]| {
        if items.is_empty() {
            return;
        }
        out.push_str(&format!("\n**{label}**\n"));
        for item in items {
            // One bullet per event, kept whole: the entry is a record, and
            // a summary of a summary loses the thing worth keeping.
            out.push_str(&format!("\n- {}\n", item.trim()));
        }
    };

    if !summary.shipped.is_empty() {
        out.push_str(&format!("\n**Выпущено.** {}\n", summary.shipped.join(", ")));
    }
    // Where the work stood, beside the work: a stage that begins with a line
    // about where it begins is read in the diary next to what followed.
    section(&mut out, "Где стоит.", &summary.state);
    section(&mut out, "Сделано.", &summary.done());
    section(&mut out, "Решения.", &summary.decisions);
    section(&mut out, "Находки.", &summary.findings);
    section(&mut out, "Грабли.", &summary.pitfalls);
    section(&mut out, "Ждёт владельца.", &summary.questions);
    section(&mut out, "Соседям.", &summary.to_neighbours.iter().filter_map(to_neighbour).collect::<Vec<_>>());

    // One left by an earlier sitting is in the entry of that one.
    if let Some(next) = summary.next_step.as_ref().filter(|next| next.at >= summary.started_at) {
        out.push_str(&format!("\n**Следующий шаг.** {}\n", next.text.trim()));
    }
    out
}

/// One line of what a sitting left its neighbours: their own diaries and
/// packets have it whole. Nothing for what is bookkeeping.
fn to_neighbour(left: &ToNeighbour) -> Option<String> {
    let kind = match left.kind.as_str() {
        "decision" => "решение",
        "finding" => "находка",
        "pitfall" => "грабля",
        "blocker" => "блокер",
        "change" => "изменение",
        "question" | "answered" => "вопрос владельцу",
        "wish" | "sorted" | "built" => "заказ",
        "shipped" => "выпуск",
        _ => return None,
    };
    Some(format!("{} · {kind} [{}]: {}", left.project, left.id, headline(&left.body)))
}

/// The heading line a diary entry of a day opens with: the date, and the
/// title after it when there is one.
pub fn entry_heading(day: &str, heading: Option<&str>) -> String {
    match heading {
        Some(text) if !text.trim().is_empty() => format!("## {day} · {}", text.trim()),
        _ => format!("## {day}"),
    }
}

/// An entry split into its heading - the words after `## ` - and what was
/// written under it.
///
/// The one place the heading of an entry is read from, for the record and
/// the file alike. It used to come from two: the file got the heading the
/// entry's text carried, the record got one composed from `--heading`, and
/// after any sitting that gave one but not the other the hub's diary read
/// differently from the record it was generated from.
pub fn split_entry(text: &str) -> (String, &str) {
    let text = text.trim_start();
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    match first.trim_end().strip_prefix("## ") {
        Some(heading) => (heading.trim().to_string(), rest.trim()),
        None => (String::new(), text.trim()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The heading of an entry is read from its text, once, for the record
    /// and the file alike.
    #[test]
    fn an_entry_splits_into_its_heading_and_its_body() {
        let (heading, body) = split_entry("## 2026-10-20 · Title\n\nWhat happened.\n");
        assert_eq!(heading, "2026-10-20 · Title");
        assert_eq!(body, "What happened.");
        let (heading, body) = split_entry("No heading at all.");
        assert_eq!(heading, "");
        assert_eq!(body, "No heading at all.");
        assert_eq!(entry_heading("2026-10-20", Some(" ")), "## 2026-10-20");
    }

    /// A next step left while the session was open.
    fn next(text: &str) -> NextStep {
        NextStep {
            text: text.to_string(),
            day: "2026-09-05".to_string(),
            shipped_since: Vec::new(),
            at: session().started_at,
        }
    }

    fn session() -> Session {
        Session {
            card: None,
            id: 7,
            project_id: 1,
            started_at: "2026-09-05T09:00:00Z".to_string(),
            ended_at: Some("2026-09-05T17:00:00Z".to_string()),
            conversation: None,
        }
    }

    fn event(kind: &str, body: &str, from_git: bool) -> RecentEvent {
        RecentEvent {
            id: 0,
            kind: kind.to_string(),
            date: "2026-09-05".to_string(),
            body: body.to_string(),
            from_git,
        }
    }

    #[test]
    fn events_are_sorted_by_what_they_are() {
        let events = vec![
            event("decision", "the tier carries its rhythm", false),
            event("finding", "the grid wraps at 46 releases", false),
            event("pitfall", "a byte index panics on a dash", false),
            event("change", "added the calendar", false),
            event("question", "which tier for widget?", false),
        ];
        let summary = summarise("alpha", &session(), &events, vec![], vec![], vec![], None);
        assert_eq!(summary.decisions.len(), 1);
        assert_eq!(summary.findings.len(), 1);
        assert_eq!(summary.pitfalls.len(), 1);
        assert_eq!(summary.changes.len(), 1);
        assert_eq!(summary.questions.len(), 1);
        assert_eq!(summary.recorded(), 5);
    }

    /// The chronicle read out of commit messages is what git already says,
    /// not what the session did. Counting it would make every session that
    /// happened to run `sync` look productive.
    #[test]
    fn the_chronicle_from_git_is_not_what_a_session_did() {
        let events = vec![
            event("change", "feat: read tags into facts", true),
            event("change", "wrote the session summary", false),
        ];
        let summary = summarise("alpha", &session(), &events, vec![], vec![], vec![], None);
        assert_eq!(summary.changes, vec!["wrote the session summary"]);
        assert_eq!(summary.recorded(), 1);
    }

    #[test]
    fn a_session_that_recorded_nothing_says_so() {
        let summary = summarise("alpha", &session(), &[], vec![], vec![], vec![], None);
        assert!(summary.empty());
        // And a session that only shipped is not empty: the tag is the work.
        let shipped = summarise("alpha", &session(), &[], vec!["v0.1.0".to_string()], vec![], vec![], None);
        assert!(!shipped.empty());
    }

    /// The two things the written ritual asks for by name, and the two most
    /// often missing - because they are the last steps of a session, and a
    /// session ends when attention has run out.
    #[test]
    fn the_end_names_what_the_ritual_asks_for_and_did_not_get() {
        let bare = summarise("alpha", &session(), &[event("change", "did a thing", false)], vec![], vec![], vec![], None);
        let missing = bare.missing();
        assert!(missing.iter().any(|m| m.contains("next step")), "{missing:?}");
        assert!(missing.iter().any(|m| m.contains("nothing says why")), "{missing:?}");

        // With a reason recorded and a next step set, nothing is missing.
        let whole = summarise(
            "alpha",
            &session(),
            &[event("change", "did a thing", false), event("decision", "because", false)],
            vec![],
            vec![],
            vec![],
            Some(next("carry on")),
        );
        assert!(whole.missing().is_empty(), "{:?}", whole.missing());
    }

    /// A session with reasoning but no change has nothing to explain, so the
    /// "why" complaint must not fire - otherwise a day spent deciding gets
    /// told off for deciding.
    #[test]
    fn a_session_that_only_decided_is_not_asked_why() {
        let summary = summarise(
            "alpha",
            &session(),
            &[event("decision", "we will use ISO weeks", false)],
            vec![],
            vec![],
            vec![],
            Some(next("start on it")),
        );
        assert!(summary.missing().is_empty(), "{:?}", summary.missing());
    }

    #[test]
    fn the_diary_entry_is_the_sessions_own_sentences() {
        let summary = summarise(
            "alpha",
            &session(),
            &[
                event("change", "added the calendar", false),
                event("decision", "the tier carries its rhythm", false),
                event("pitfall", "the grid wraps at 46 releases", false),
            ],
            vec!["v0.10.0".to_string()],
            vec!["a task".to_string()],
            vec!["feat(calendar): the grid".to_string()],
            Some(next("ship the retro")),
        );
        let entry = diary_entry(&summary, "2026-09-05", Some("v0.10.0 «Календарь»"));

        assert!(entry.starts_with("## 2026-09-05 · v0.10.0 «Календарь»"), "{entry}");
        assert!(entry.contains("**Выпущено.** v0.10.0"), "{entry}");
        assert!(entry.contains("added the calendar"), "{entry}");
        assert!(entry.contains("the tier carries its rhythm"), "{entry}");
        assert!(entry.contains("the grid wraps at 46 releases"), "{entry}");
        // The closed task and the commit are part of what was done, in the
        // same list as the recorded change, rather than a count beside it.
        assert!(entry.contains("- a task"), "{entry}");
        assert!(entry.contains("- feat(calendar): the grid"), "{entry}");
        assert!(entry.contains("**Следующий шаг.** ship the retro"), "{entry}");
        // An empty section is not printed as an empty heading.
        assert!(!entry.contains("**Находки.**"), "{entry}");
    }

    /// A line about where the work stands is the sitting's, and its diary
    /// says it beside the work: a stage begun with "began at 71c2514" was in
    /// the hub's state block and nowhere in the diary of the sitting.
    #[test]
    fn where_the_work_stands_is_in_the_diary_beside_the_work() {
        let mut summary = summarise("alpha", &session(), &[], vec![], vec![], vec![], None);
        assert!(summary.empty());
        summary.state = vec!["Stage v0.2.0 began at 71c2514".to_string()];
        assert!(!summary.empty(), "a sitting that said where the work stands is not empty");
        assert_eq!(summary.recorded(), 1);
        summary.commits = vec!["feat: the grid".to_string()];

        let entry = diary_entry(&summary, "2026-09-05", None);
        let stands = entry.find("**Где стоит.**").unwrap_or_else(|| panic!("{entry}"));
        let line = entry.find("- Stage v0.2.0 began at 71c2514").unwrap_or_else(|| panic!("{entry}"));
        let done = entry.find("**Сделано.**").unwrap_or_else(|| panic!("{entry}"));
        assert!(stands < line && line < done, "{entry}");
    }

    #[test]
    fn a_diary_entry_without_a_heading_still_names_its_day() {
        let summary = summarise("alpha", &session(), &[event("change", "a thing", false)], vec![], vec![], vec![], None);
        let entry = diary_entry(&summary, "2026-09-05", None);
        assert!(entry.starts_with("## 2026-09-05\n"), "{entry}");
        // A heading of nothing but spaces is the same as none.
        let blank = diary_entry(&summary, "2026-09-05", Some("   "));
        assert!(blank.starts_with("## 2026-09-05\n"), "{blank}");
    }

    /// A change recorded by hand usually repeats the commit it describes,
    /// and the diary is read by a person: the same line twice reads as two
    /// things done.
    #[test]
    fn what_was_done_is_said_once() {
        let summary = summarise(
            "alpha",
            &session(),
            &[event("change", "feat: the grid", false)],
            vec![],
            vec!["close the grid".to_string()],
            vec!["feat: the grid".to_string(), "fix: a typo".to_string()],
            None,
        );
        assert_eq!(summary.done(), vec!["close the grid", "feat: the grid", "fix: a typo"]);
        // Commits alone are work: the session is not empty, and nothing it
        // recorded is invented from them.
        let only = summarise("alpha", &session(), &[], vec![], vec![], vec!["fix: a typo".to_string()], None);
        assert!(!only.empty());
        assert_eq!(only.recorded(), 0);
    }
}
