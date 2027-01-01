//! Events: what was decided, found, broken, asked and wished for.

use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::blockers::waits_for;
use super::{Ask, Change, Correction, Db, Found, On, Project, day_of, is_past, lf, now, today, version_order};
use crate::blocker::WaitsFor;
use crate::owner::Said;

/// A question waiting for the owner, and where it came from.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Waiting {
    pub project: String,
    /// The card it is asked about, by its key.
    pub card: Option<String>,
    pub id: i64,
    pub date: String,
    pub body: String,
    /// The day an answer is needed by, when the question has one.
    pub due: Option<String>,
    /// Whether that day has gone by. Read against today when the question
    /// is fetched, so every screen that shows it agrees on the answer.
    pub overdue: bool,
    #[serde(flatten)]
    pub ask: Ask,
    /// Where the mockup is that it asks about.
    pub url: Option<String>,
    #[serde(flatten)]
    pub said: Said,
}

impl Waiting {
    /// What it is asked about: a card, or the project.
    pub fn whose(&self) -> &str {
        self.card.as_deref().unwrap_or(&self.project)
    }
}

/// What a window holds for one project.
#[derive(Debug, Clone, Serialize)]
pub struct DigestFacts {
    pub shipped: Vec<String>,
    pub decisions: u32,
    pub findings: u32,
    pub changes: u32,
    pub waiting: u32,
}

/// What `resolve` closed: the event as it was, and the project it is of.
#[derive(Debug, Clone)]
pub struct Resolved {
    pub project: String,
    pub kind: String,
    pub body: String,
}

/// An answer of the owner's that opens something nobody has taken up yet.
#[derive(Debug, Clone)]
pub struct Opened {
    /// The decision the answer was recorded as.
    pub id: i64,
    pub body: String,
    /// The day it was given, `YYYY-MM-DD`.
    pub date: String,
    /// What the question said an answer lets through.
    pub opens: Vec<String>,
}

/// An event as a write reports it: the row, with its project, its card and
/// the neighbour that asked named rather than numbered.
#[derive(Debug, Clone, Serialize)]
pub struct EventWritten {
    pub id: i64,
    pub project: String,
    /// The card it was written against, when it was.
    pub card: Option<String>,
    /// The task of a plan it is about, by id.
    pub task: Option<i64>,
    pub kind: String,
    pub body: String,
    pub created_at: String,
    pub principle: Option<String>,
    pub asked_by: Option<String>,
    pub due: Option<String>,
    /// The commit it was read from, for a change `sync` read out of git.
    pub commit_hash: Option<String>,
    /// Whom a blocker waits for.
    pub waits_for: Option<WaitsFor>,
    /// What a question asks of the owner, open or answered.
    pub ask: Option<Ask>,
    /// The question it was put into, and is asked in now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asked_in: Option<i64>,
    /// The decision that answers it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<Beside>,
    /// What it is the answer to: a question, or a wish or a blocker it closed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answers: Option<Beside>,
    /// What it said before it was put right, oldest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub corrected: Vec<Correction>,
}

/// What the packet's "recent" section draws on.
const RECENT: &str = "kind NOT IN ('question', 'wish', 'next', 'withdrawn', 'idea', 'declined')
     AND NOT EXISTS (SELECT 1 FROM events said WHERE said.answers = e.id)";

/// The event at the other end of an answer, whole.
#[derive(Debug, Clone, Serialize)]
pub struct Beside {
    pub id: i64,
    pub kind: String,
    pub body: String,
}

/// The line a sitting left for the next one.
#[derive(Debug, Clone, Serialize)]
pub struct NextStep {
    pub text: String,
    /// The day it was left.
    pub day: String,
    /// The versions that have gone out since, the earliest first.
    pub shipped_since: Vec<String>,
    #[serde(skip)]
    pub at: String,
}

impl NextStep {
    /// What has to be known of it before it is followed.
    pub fn standing(&self) -> String {
        match self.shipped_since.as_slice() {
            [] => format!("left {}", self.day),
            [one] => format!("left {}, before {one} went out: read it beside the plan above", self.day),
            [first, .., last] => format!("left {}, before {first} to {last} went out: read it beside the plan above", self.day),
        }
    }
}

/// An event as one text among others.
pub struct EventText {
    pub id: i64,
    pub project: String,
    pub kind: String,
    pub body: String,
    pub created_at: String,
}

/// A big idea waiting for the owner.
#[derive(Debug, Clone, Serialize)]
pub struct Idea {
    pub id: i64,
    pub project: String,
    pub body: String,
    /// The day it was raised, `YYYY-MM-DD`.
    pub date: String,
}

/// A wish a neighbour placed, with who placed it.
#[derive(Debug, Clone, Serialize)]
pub struct Asked {
    pub id: i64,
    pub body: String,
    pub asked_by: String,
}

/// The same, read across the line, so it carries who it was asked of.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct AskedOf {
    pub id: i64,
    pub body: String,
    pub asked_by: String,
    /// The project being asked.
    pub project: String,
    pub date: String,
    #[serde(flatten)]
    pub said: Said,
}

/// An event as the packet reads it back.
pub struct RecentEvent {
    /// The id `rigger event` reads it whole by.
    pub id: i64,
    pub kind: String,
    pub date: String,
    pub body: String,
    /// Read from a commit message rather than written by a person.
    pub from_git: bool,
}

/// An event of this kind in a sentence: "a decision", "an idea".
fn a(kind: &str) -> String {
    match kind {
        "next" => "a next step".into(),
        "moved" => "a project put first".into(),
        kind if kind.starts_with(['a', 'e', 'i', 'o', 'u']) => format!("an {kind}"),
        kind => format!("a {kind}"),
    }
}

/// What an event that waited for somebody has become. Its kind is one word in
/// the record - `sorted` - and says nothing on its own to whoever names the id
/// of something settled last week.
fn settled(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "answered" => "a question answered",
        "sorted" => "a wish sorted into the plan",
        "built" => "a wish built",
        "cleared" => "a blocker cleared",
        "returned" => "a project put first and returned to its place",
        "declined" => "an idea declined",
        _ => return None,
    })
}

pub(super) fn what_it_is(kind: &str) -> String {
    settled(kind).map_or_else(|| a(kind), |settled| format!("{settled} already"))
}

impl Db {
    /// Whether the record holds this decision: on this moment, with this
    /// text. How an import found one already recorded, asked from outside
    /// it - `doctor` vouches for a decisions journal only when every entry
    /// in it is in the record.
    pub fn holds_decision(&self, project_id: i64, at: &str, body: &str) -> Result<bool> {
        if self.said_before(project_id, &["decision"], &lf(body))?.is_some() {
            return Ok(true);
        }
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM events WHERE project_id = ?1 AND kind = 'decision' AND created_at = ?2 AND body = ?3 LIMIT 1",
                params![project_id, at, &*lf(body)],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// Records an event unless the same one is already there.
    ///
    /// Events carry no natural key, and the right one depends on where the
    /// event's date comes from. A decision read from the hub carries the date
    /// the owner wrote, so project, kind, date and body identify it, and a
    /// re-import produces the same four. A question or a wish has no date of
    /// its own - the timestamp is the moment it was recorded, which differs
    /// on every run - so the text alone identifies it, and re-importing a hub
    /// does not pile up copies of the same open question.
    pub fn record_event(&self, project_id: i64, kind: &str, body: &str, created_at: &str, author: &str) -> Result<Change> {
        let body = &*lf(body);
        // A gate run is a measurement, not a statement: two runs of the
        // same command with the same result are two facts, and collapsing
        // them would lose the one that says the gate is still green today.
        if kind == "gate" {
            let session = self.open_session_in(project_id)?.map(|s| s.id);
            self.conn.execute(
                "INSERT INTO events (project_id, session_id, kind, body, author, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![project_id, session, kind, body, author, created_at],
            )?;
            return Ok(Change::Added);
        }
        let dated = !matches!(kind, "question" | "wish");
        let seen: Option<i64> = if dated {
            self.conn
                .query_row(
                    "SELECT id FROM events WHERE project_id = ?1 AND kind = ?2 AND created_at = ?3 AND body = ?4",
                    params![project_id, kind, created_at, body],
                    |r| r.get(0),
                )
                .optional()?
        } else {
            self.conn
                .query_row(
                    "SELECT id FROM events WHERE project_id = ?1 AND kind = ?2 AND body = ?3",
                    params![project_id, kind, body],
                    |r| r.get(0),
                )
                .optional()?
        };
        if seen.is_some() || self.said_before(project_id, &[kind], body)?.is_some() {
            return Ok(Change::Unchanged);
        }
        // Written under whatever session is open, which is what makes a
        // session a container rather than a pair of timestamps. Nothing has
        // to be told to do this: the assistant records as it always has, and
        // the boundary is applied by the record.
        let session = self.sitting(project_id)?;
        let task = match author {
            "assistant" if crate::why::REASONS.contains(&kind) => self.theme_in_hand(project_id)?,
            _ => None,
        };
        self.conn.execute(
            "INSERT INTO events (project_id, session_id, task_id, kind, body, author, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![project_id, session, task, kind, body, author, created_at],
        )?;
        Ok(Change::Added)
    }

    /// The card an event is about, when it is about one.
    fn card_of_event(&self, id: i64) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT t.id FROM events e JOIN tasks t ON t.id = e.task_id WHERE e.id = ?1 AND t.key IS NOT NULL",
                [id],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Closes an open question or wish, optionally recording the answer.
    ///
    /// The event is not deleted: the record is a history, and a question
    /// that was asked stays asked. It changes kind, so it leaves the
    /// packet's "waiting for the owner" list, and an answer becomes a
    /// decision in its own right - which is what an answer to a question
    /// about a project actually is.
    ///
    /// Its id is the whole address. A project beside it could only repeat what
    /// the record knows or contradict it.
    pub fn resolve_event(&self, id: i64, answer: Option<&str>, built: bool) -> Result<Resolved> {
        let project = self.project_of_event(id)?;
        // A retired project's wishes and questions can still be put away - that
        // is tidying what it holds - but an answer is a new decision.
        if answer.is_some() {
            project.ensure_working()?;
        }
        let (kind, body) = self.kind_and_body(id)?;
        if kind == "decision"
            && let Some(resolved) = self.take_up_answer(&project, id, &body, answer)?
        {
            return Ok(resolved);
        }
        // A neighbour's order usually goes through the plan: sorted when it
        // finds a stage, built when that stage is done. Sorting is not the end of
        // it, or an order that waited its turn in a plan could never move up who
        // asked for it.
        let built_after_sorting = built && kind == "sorted";
        // Closed without a word it is gone from the inbox, and what the owner
        // thinks is nowhere: whoever asked reads that it was answered.
        if kind == "question" && answer.is_none() && !built {
            bail!(
                "[{id}] is a question, and it is closed by its answer: `rigger resolve {id} \"<answer>\"`, or `--later <day>` to put it off; one nobody needs any more is answered with that"
            );
        }
        if !built_after_sorting && !matches!(kind.as_str(), "question" | "wish" | "blocker" | "moved") {
            if let Some(other) = self.asked_within(id)? {
                bail!("[{id}] is asked in [{other}] now; that is the one to answer");
            }
            if let Some(settled) = settled(&kind) {
                let when = self
                    .conn
                    .query_row("SELECT resolved_at FROM events WHERE id = ?1", [id], |r| r.get::<_, Option<String>>(0))?;
                let when = when.map(|at| format!(" on {}", super::day_of(&at))).unwrap_or_default();
                let unsaid = answer.map(|_| {
                    format!(
                        "; what you say of it is a record of its own: `rigger note {} <text> --kind decision`",
                        project.name
                    )
                });
                bail!(
                    "[{id}] is {settled}{when} already{}",
                    unsaid.unwrap_or_else(|| "; there is nothing left to resolve".to_string())
                );
            }
            bail!("[{id}] is {}, not a question, a wish or a blocker; only those are resolved", a(&kind));
        }

        // `answered`, `sorted` and `cleared` keep the kind readable in the
        // record: the owner replied, a wish found its place in the plan, what
        // stopped the tag stopped stopping it.
        if built && !matches!(kind.as_str(), "wish" | "sorted") {
            bail!("[{id}] is {}; only a wish is built", a(&kind));
        }
        let resolved = match kind.as_str() {
            "question" => "answered",
            "wish" | "sorted" if built => "built",
            "wish" => "sorted",
            "moved" => "returned",
            _ => "cleared",
        };
        self.conn
            .execute("UPDATE events SET kind = ?1, resolved_at = ?2 WHERE id = ?3", params![resolved, now(), id])?;

        match answer {
            // What was built is a change, and nobody's decision.
            Some(built_what) if built => {
                let text = format!("{built_what}\n\nBuilt for the wish [{id}]: {}", crate::context::headline(&body));
                self.record_event(project.id, "change", &text, &now(), "assistant")?;
            }
            Some(answer) => {
                let text = crate::context::answer_to(answer, &kind, id, &body);
                let added = match self.card_of_event(id)? {
                    Some(card) => self.record_task_event(project.id, card, "decision", &text, &now(), "owner")?,
                    None => self.record_event(project.id, "decision", &text, &now(), "owner")?,
                };
                if added == Change::Added {
                    let decision = self.conn.last_insert_rowid();
                    self.conn.execute("UPDATE events SET answers = ?2 WHERE id = ?1", params![decision, id])?;
                }
            }
            None => {}
        }
        Ok(Resolved {
            project: project.name,
            kind,
            body,
        })
    }

    /// The answers of the owner's that wait to be taken up, oldest first.
    ///
    /// A question says what an answer to it lets through. Answered, it leaves
    /// every list of what waits, and the answer is one decision among the
    /// others: where to keep the second copy of the record was told on a
    /// Monday and done on Friday, by somebody who came upon it. So an answer
    /// that opens something waits in its turn, until it is done or the plan
    /// holds it.
    pub fn answers_to_take_up(&self, project_id: i64) -> Result<Vec<Opened>> {
        let mut stmt = self.conn.prepare(
            "SELECT said.id, said.body, said.created_at, l.body
             FROM events said JOIN ask_lines l ON l.event_id = said.answers AND l.what = 'opens'
             WHERE said.project_id = ?1 AND said.kind = 'decision' AND said.resolved_at IS NULL
             ORDER BY said.created_at, said.id, l.position",
        )?;
        let rows = stmt.query_map([project_id], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?, r.get(3)?)))?;
        let mut out: Vec<Opened> = Vec::new();
        for row in rows {
            let (id, body, at, opens) = row?;
            match out.last_mut().filter(|last| last.id == id) {
                Some(last) => last.opens.push(opens),
                None => out.push(Opened {
                    id,
                    body,
                    date: super::day_of(&at),
                    opens: vec![opens],
                }),
            }
        }
        Ok(out)
    }

    /// Takes up an answer: what it opens is done, or the plan holds it. None
    /// when the decision is no such answer.
    fn take_up_answer(&self, project: &super::Project, id: i64, body: &str, done: Option<&str>) -> Result<Option<Resolved>> {
        let taken: Option<Option<String>> = self
            .conn
            .query_row(
                "SELECT resolved_at FROM events
                 WHERE id = ?1 AND EXISTS (SELECT 1 FROM ask_lines l WHERE l.event_id = events.answers AND l.what = 'opens')",
                [id],
                |r| r.get(0),
            )
            .optional()?;
        match taken {
            None => return Ok(None),
            Some(Some(at)) => bail!("[{id}] was taken up on {} already; there is nothing left to resolve", super::day_of(&at)),
            Some(None) => {}
        }
        self.conn.execute("UPDATE events SET resolved_at = ?2 WHERE id = ?1", params![id, now()])?;
        if let Some(done) = done {
            let text = format!("{done}\n\nTaken up from the answer [{id}]: {}", crate::context::headline(body));
            self.record_event(project.id, "change", &text, &now(), "assistant")?;
        }
        Ok(Some(Resolved {
            project: project.name.clone(),
            kind: "answer".to_string(),
            body: body.to_string(),
        }))
    }

    pub(super) fn kind_and_body(&self, id: i64) -> Result<(String, String)> {
        Ok(self
            .conn
            .query_row("SELECT kind, body FROM events WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?)
    }

    /// Events recorded in a window of time, oldest first.
    ///
    /// The window is how a version and its events are joined: no event
    /// carries a version of its own, and the work that went into a release
    /// is what happened between the release before it and itself.
    pub fn events_between(&self, project_id: i64, after: Option<&str>, until: Option<&str>) -> Result<Vec<Found>> {
        let mut sql = String::from(
            "SELECT e.id, p.name, e.kind, e.created_at, e.body, e.author, e.commit_hash, (SELECT key FROM tasks WHERE id = e.task_id)
             FROM events e JOIN projects p ON p.id = e.project_id
             WHERE e.project_id = ?1 AND e.kind NOT IN ('next', 'withdrawn')",
        );
        // Both ends are compared as text, which sorts correctly for RFC 3339.
        // A bound may be a whole timestamp (from a tag) or a bare day (from a
        // hub, which writes dates by hand): a day is padded so that "the work
        // up to and including that day" still means what it says.
        //
        // The lower bound is exclusive and the upper inclusive, and that is
        // not symmetry for its own sake: a tag points *at* a commit, so a
        // release and its last commit share a moment. Inclusive at the top
        // keeps that commit in the release it shipped; exclusive at the
        // bottom keeps it out of the next one.
        if after.is_some() {
            sql.push_str(" AND e.created_at > ?2");
        }
        if until.is_some() {
            sql.push_str(if after.is_some() {
                " AND e.created_at <= ?3"
            } else {
                " AND e.created_at <= ?2"
            });
        }
        sql.push_str(" ORDER BY e.created_at, e.id");

        let mut params: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(project_id)];
        if let Some(after) = after {
            params.push(Box::new(after.to_string()));
        }
        if let Some(until) = until {
            params.push(Box::new(until.to_string()));
        }
        self.found(&sql, &params)
    }

    /// Every question waiting for an answer, across the projects in the
    /// work. A retired project's questions wait for nobody: they stay in
    /// its history, unanswered, and leave the inbox.
    ///
    /// Oldest first: a question that has waited three weeks is more overdue
    /// than one asked this morning, and the order should say so.
    pub fn open_questions(&self) -> Result<Vec<Waiting>> {
        let today = today();
        let mut stmt = self.conn.prepare(
            "SELECT p.name, e.id, e.created_at, e.body, e.due, (SELECT key FROM tasks WHERE id = e.task_id)
             FROM events e JOIN projects p ON p.id = e.project_id
             WHERE e.kind = 'question' AND p.retired_at IS NULL
             ORDER BY e.created_at, p.name, e.id",
        )?;
        let rows = stmt.query_map([], |r| {
            let date: String = r.get(2)?;
            let body: String = r.get(3)?;
            let due: Option<String> = r.get(4)?;
            Ok(Waiting {
                project: r.get(0)?,
                card: r.get(5)?,
                id: r.get(1)?,
                date: day_of(&date),
                said: Said::of(&body),
                body,
                overdue: due.as_deref().is_some_and(|d| is_past(d, &today)),
                due,
                ask: Ask::default(),
                url: None,
            })
        })?;
        let mut waiting: Vec<Waiting> = rows.collect::<rusqlite::Result<_>>()?;
        for question in &mut waiting {
            question.ask = self.ask_of(question.id)?;
            question.url = self.asked_url(question.id)?;
        }
        Ok(waiting)
    }

    /// What happened to one project inside a window: releases, the events
    /// worth a line, and how much of the rest there was.
    pub fn digest(&self, project_id: i64, since: &str) -> Result<DigestFacts> {
        let shipped: Vec<String> = {
            let mut stmt = self.conn.prepare(
                "SELECT name FROM versions
                 WHERE project_id = ?1 AND status = 'shipped' AND shipped_in IS NULL AND shipped_at >= ?2",
            )?;
            let rows = stmt.query_map(params![project_id, since], |r| r.get::<_, String>(0))?;
            let mut names: Vec<String> = rows.collect::<rusqlite::Result<_>>()?;
            names.sort_by_key(|n| version_order(n));
            names
        };

        // Counted by kind: a digest says how much was decided, not what.
        let mut decisions = 0u32;
        let mut findings = 0u32;
        let mut changes = 0u32;
        let mut stmt = self.conn.prepare(
            "SELECT kind, COUNT(*) FROM events
             WHERE project_id = ?1 AND day(created_at) >= ?2 AND kind NOT IN ('next', 'withdrawn')
             GROUP BY kind",
        )?;
        let rows = stmt.query_map(params![project_id, since], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?)))?;
        for row in rows {
            let (kind, n) = row?;
            match kind.as_str() {
                "decision" => decisions += n,
                "finding" | "pitfall" => findings += n,
                "change" => changes += n,
                _ => {}
            }
        }

        Ok(DigestFacts {
            shipped,
            decisions,
            findings,
            changes,
            waiting: self.count_open_events(project_id, "question")?,
        })
    }

    /// How many events of a kind are open for a project.
    pub fn count_open_events(&self, project_id: i64, kind: &str) -> Result<u32> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM events WHERE project_id = ?1 AND kind = ?2",
            params![project_id, kind],
            |r| r.get(0),
        )?;
        Ok(n.unsigned_abs() as u32)
    }

    /// Events of a kind that are still open - questions and wishes are
    /// answered by being resolved, which a later release will do.
    /// Withdraws the owner's questions a hub no longer lists.
    ///
    /// A question the owner struck from the hub by hand was settled or let
    /// go, and the record used to keep asking it in every packet. Only the
    /// owner's own questions - read from a hub - are withdrawn this way; a
    /// question an assistant asked through `ask_owner` has never been in
    /// the file, and the file cannot strike what it never held.
    pub fn withdraw_questions_not_in(&self, project_id: i64, keep: &[String]) -> Result<u32> {
        let marks = std::iter::repeat_n("?", keep.len()).collect::<Vec<_>>().join(",");
        let sql = format!(
            "UPDATE events SET kind = 'withdrawn' WHERE project_id = ?1 AND kind = 'question' AND author = 'owner' \
             AND body NOT IN ({marks})"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let mut args: Vec<&dyn rusqlite::ToSql> = vec![&project_id];
        args.extend(keep.iter().map(|k| k as &dyn rusqlite::ToSql));
        Ok(stmt.execute(args.as_slice())? as u32)
    }

    /// Gives a question the day an answer is needed by, or takes it away.
    ///
    /// Only a question has one: a wish is sorted into the plan when the plan
    /// gets to it, and a decision has already happened.
    pub fn set_due(&self, event_id: i64, due: Option<&str>) -> Result<()> {
        let kind: Option<String> = self
            .conn
            .query_row("SELECT kind FROM events WHERE id = ?1", [event_id], |r| r.get(0))
            .optional()?;
        match kind.as_deref() {
            Some("question") => {}
            Some(other) => bail!("[{event_id}] is {}; only a question has a day it is due", what_it_is(other)),
            None => bail!("there is no event [{event_id}]"),
        }
        self.conn.execute("UPDATE events SET due = ?2 WHERE id = ?1", params![event_id, due])?;
        Ok(())
    }

    /// The open question with exactly this text. A question is identified by
    /// its text - recording it twice is recording it once - so this is how
    /// the one just asked is found again.
    pub fn question_by_text(&self, on: impl Into<On>, body: &str) -> Result<Option<i64>> {
        let on = on.into();
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM events WHERE project_id = ?1 AND kind = 'question' AND body = ?2 AND task_id IS ?3 ORDER BY id DESC LIMIT 1",
                params![on.project, body, on.card],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Big ideas waiting for the owner, across every project in the work, oldest first.
    pub fn open_ideas(&self) -> Result<Vec<Idea>> {
        let mut stmt = self.conn.prepare(
            "SELECT e.id, p.name, e.body, day(e.created_at) FROM events e JOIN projects p ON p.id = e.project_id
              WHERE e.kind = 'idea' AND p.retired_at IS NULL
              ORDER BY e.created_at, e.id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(Idea {
                id: r.get(0)?,
                project: r.get(1)?,
                body: r.get(2)?,
                date: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The owner's answer to a big idea: taken, it joins the wishes to be given a
    /// place in the plan; declined, it stays in the record and leaves the list.
    /// A note goes with it as a decision, as an answer to a question does.
    pub fn answer_idea(&self, project: &Project, id: i64, take: bool, note: Option<&str>) -> Result<String> {
        let (kind, body) = self.kind_and_body(id)?;
        if kind != "idea" {
            bail!("[{id}] is {}, not an idea; `rigger ideas` lists them", what_it_is(&kind));
        }
        let (to, verdict) = if take { ("wish", "Taken") } else { ("declined", "Declined") };
        self.conn
            .execute("UPDATE events SET kind = ?1, resolved_at = ?2 WHERE id = ?3", params![to, now(), id])?;
        if let Some(note) = note {
            let text = format!("{body}\n\n{verdict}: {note}");
            self.record_event(project.id, "decision", &text, &now(), "owner")?;
        }
        Ok(body)
    }

    pub fn open_events(&self, project_id: i64, kind: &str) -> Result<Vec<(i64, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, body FROM events WHERE project_id = ?1 AND kind = ?2 ORDER BY created_at, id")?;
        let rows = stmt.query_map(params![project_id, kind], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The line the last sitting left for the next one, the day it was left,
    /// and what has gone out since: a step that says to release a version is
    /// done once that version is out, and used to read as if it were not.
    pub fn next_step(&self, on: impl Into<On>) -> Result<Option<NextStep>> {
        let On { project: project_id, card } = on.into();
        let step: Option<(String, String)> = self
            .conn
            .query_row(
                "SELECT body, created_at FROM events WHERE project_id = ?1 AND (?2 IS NULL OR task_id = ?2) AND kind = 'next' ORDER BY created_at DESC, id DESC LIMIT 1",
                params![project_id, card],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((text, at)) = step else { return Ok(None) };
        Ok(Some(NextStep {
            day: super::day_of(&at),
            shipped_since: self.out_after(project_id, &at)?,
            text,
            at,
        }))
    }

    /// The most recent events worth reading at the start of a session:
    /// what was decided, found, tripped over or changed. Questions and
    /// wishes have their own sections, and the next step its own line. What
    /// was answered is read in its answer.
    pub fn recent_events(&self, project_id: i64, limit: u32) -> Result<Vec<RecentEvent>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT kind, created_at, body, author, id FROM events e WHERE project_id = ?1 AND {RECENT} ORDER BY created_at DESC, id DESC LIMIT ?2"
        ))?;
        let rows = stmt.query_map(params![project_id, limit], |r| {
            let date: String = r.get(1)?;
            let author: String = r.get(3)?;
            Ok(RecentEvent {
                id: r.get(4)?,
                kind: r.get(0)?,
                // Timestamps are stored whole; a packet only needs the day.
                date: day_of(&date),
                body: r.get(2)?,
                // A change read from a commit can be read again in git; one
                // written by hand exists nowhere else. The packet needs to
                // tell them apart to decide what to drop first.
                from_git: author == "git",
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The commits of the latest changes read from git, newest first.
    pub fn latest_commits(&self, project_id: i64, limit: u32) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT commit_hash FROM events WHERE project_id = ?1 AND commit_hash IS NOT NULL
             ORDER BY created_at DESC, id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![project_id, limit], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Events recorded after a moment, for the packet's "since last time".
    ///
    /// The boundary includes its own second. Timestamps are kept to the
    /// second, so an event written in the same second as the session closed
    /// is not strictly after it - and with a strict `>` the first thing
    /// recorded after a sitting could vanish from "since last time", which
    /// is precisely the thing the line exists to report. A session's own
    /// events are excluded by their `session_id`, not by the clock, so
    /// including the boundary cannot pull them back in. What a neighbour's
    /// session wrote about this project is news to it, and counts.
    pub fn events_since(&self, project_id: i64, after: &str) -> Result<Vec<RecentEvent>> {
        let mut stmt = self.conn.prepare(
            "SELECT kind, day(created_at), body, commit_hash IS NOT NULL, id              FROM events WHERE project_id = ?1 AND created_at >= ?2
                 AND (session_id IS NULL OR session_id NOT IN (SELECT id FROM sessions WHERE project_id = ?1))
                 AND kind NOT IN ('wish', 'next', 'withdrawn') ORDER BY created_at DESC, id DESC",
        )?;
        let rows = stmt.query_map(params![project_id, after], |r| {
            Ok(RecentEvent {
                id: r.get(4)?,
                kind: r.get(0)?,
                date: r.get(1)?,
                body: r.get(2)?,
                from_git: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// When anything was last recorded about a project, of any kind.
    pub fn last_event_at(&self, project_id: i64) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT MAX(created_at) FROM events WHERE project_id = ?1", [project_id], |r| r.get(0))
            .optional()?
            .flatten())
    }

    /// How many events the packet's "recent" section could draw on, so that
    /// it can say how many it left out rather than quietly ending its list.
    pub fn count_recent_events(&self, project_id: i64) -> Result<u64> {
        let n: i64 = self.conn.query_row(
            &format!("SELECT COUNT(*) FROM events e WHERE project_id = ?1 AND {RECENT}"),
            [project_id],
            |r| r.get(0),
        )?;
        Ok(n.unsigned_abs())
    }

    /// The newest event of a project - or of one of its tasks - with this
    /// kind and this text: how a write finds the row it just made, or the
    /// one that already held what it was asked to write.
    pub fn event_id_by_body(&self, project_id: i64, task_id: Option<i64>, kind: &str, body: &str) -> Result<Option<i64>> {
        // Spelt the way the write stored it, or a body that came in with
        // CRLF would never find the row it had just made.
        let body = &*lf(body);
        Ok(self
            .conn
            .query_row(
                "SELECT id FROM events WHERE project_id = ?1 AND (?2 IS NULL OR task_id = ?2) AND kind = ?3 AND body = ?4 ORDER BY id DESC LIMIT 1",
                params![project_id, task_id, kind, body],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Every event of these kinds with its whole text, across the projects, the
    /// oldest first.
    pub fn events_said(&self, kinds: &[&str]) -> Result<Vec<EventText>> {
        let mut found = self.conn.prepare(
            "SELECT e.id, p.name, e.kind, e.body, e.created_at FROM events e JOIN projects p ON p.id = e.project_id
             WHERE e.kind IN (SELECT value FROM json_each(?1)) ORDER BY e.created_at, e.id",
        )?;
        let rows = found.query_map([serde_json::to_string(kinds)?], |row| {
            Ok(EventText {
                id: row.get(0)?,
                project: row.get(1)?,
                kind: row.get(2)?,
                body: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// One event whole, with its project and card named rather than
    /// numbered: what a write prints under `--json`.
    pub fn event_written(&self, id: i64) -> Result<Option<EventWritten>> {
        let row = self
            .conn
            .query_row(
                "SELECT e.id, p.name, e.task_id, e.kind, e.body, e.created_at, e.principle, a.name, e.due, e.commit_hash, e.waits_for
                 FROM events e JOIN projects p ON p.id = e.project_id LEFT JOIN projects a ON a.id = e.asked_by
                 WHERE e.id = ?1",
                [id],
                |r| {
                    Ok((
                        EventWritten {
                            id: r.get(0)?,
                            project: r.get(1)?,
                            card: None,
                            task: None,
                            kind: r.get(3)?,
                            body: r.get(4)?,
                            created_at: r.get(5)?,
                            principle: r.get(6)?,
                            asked_by: r.get(7)?,
                            due: r.get(8)?,
                            commit_hash: r.get(9)?,
                            waits_for: waits_for(r, 10)?,
                            ask: None,
                            asked_in: None,
                            answer: None,
                            answers: None,
                            corrected: Vec::new(),
                        },
                        r.get::<_, Option<i64>>(2)?,
                    ))
                },
            )
            .optional()?;
        let Some((mut event, task_id)) = row else { return Ok(None) };
        if let Some(task_id) = task_id {
            event.card = self.card(task_id)?.map(|c| c.key);
            event.task = event.card.is_none().then_some(task_id);
        }
        if matches!(event.kind.as_str(), "question" | "answered") {
            event.ask = Some(self.ask_of(event.id)?);
            event.asked_in = self.asked_within(event.id)?;
        }
        event.answer = self.beside("e.answers = ?1", event.id)?;
        event.answers = self.beside("e.id = (SELECT answers FROM events WHERE id = ?1)", event.id)?;
        event.corrected = self.corrections_of(event.id)?;
        Ok(Some(event))
    }

    fn beside(&self, which: &str, id: i64) -> Result<Option<Beside>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT e.id, e.kind, e.body FROM events e WHERE {which} ORDER BY e.id DESC LIMIT 1"),
                [id],
                |r| {
                    Ok(Beside {
                        id: r.get(0)?,
                        kind: r.get(1)?,
                        body: r.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    /// Whether the record holds a wish with this text, open or sorted. A wish
    /// sorted into the plan is still one the record took in: read again from
    /// a hub's wishes file, it must not come back to be sorted twice, and the
    /// file holding it is not a file with something left to take.
    pub fn holds_wish(&self, project_id: i64, body: &str) -> Result<bool> {
        if self.said_before(project_id, &["wish", "sorted"], body)?.is_some() {
            return Ok(true);
        }
        Ok(self
            .conn
            .query_row(
                "SELECT 1 FROM events WHERE project_id = ?1 AND kind IN ('wish', 'sorted') AND body = ?2 LIMIT 1",
                params![project_id, body],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// Records which neighbour asked for a wish that was just recorded.
    pub fn name_asker(&self, event_id: i64, asked_by: i64) -> Result<()> {
        self.conn
            .execute("UPDATE events SET asked_by = ?1 WHERE id = ?2", params![asked_by, event_id])?;
        Ok(())
    }

    /// Every open wish of the record that a neighbour asked for, with the
    /// project it was asked of - when that project is still in the work.
    /// A wish asked by a project since retired is still a wish of the one
    /// it was asked of.
    ///
    /// One query rather than one per project: the inbox is read across the
    /// whole line, and eighteen round trips to answer one screen is how a
    /// screen becomes slow enough that it stops being opened.
    pub fn all_asked_wishes(&self) -> Result<Vec<AskedOf>> {
        let mut stmt = self.conn.prepare(
            "SELECT e.id, e.body, asker.name, target.name, day(e.created_at) FROM events e \
               JOIN projects asker ON asker.id = e.asked_by \
               JOIN projects target ON target.id = e.project_id \
              WHERE e.kind = 'wish' AND target.retired_at IS NULL \
           ORDER BY target.name, e.created_at, e.id",
        )?;
        let rows = stmt.query_map([], |r| {
            let body: String = r.get(1)?;
            Ok(AskedOf {
                id: r.get(0)?,
                said: Said::of(&body),
                body,
                asked_by: r.get(2)?,
                project: r.get(3)?,
                date: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// The open wishes of a project that a neighbour asked for.
    ///
    /// A neighbour's wish is still a wish - the same row, the same
    /// `resolve`, the same place in the plan - so this is a reading of the
    /// wishes rather than a second list beside them.
    pub fn asked_wishes(&self, project_id: i64) -> Result<Vec<Asked>> {
        let mut stmt = self.conn.prepare(
            "SELECT e.id, e.body, p.name FROM events e \
               JOIN projects p ON p.id = e.asked_by \
              WHERE e.project_id = ?1 AND e.kind = 'wish' \
           ORDER BY e.created_at, e.id",
        )?;
        let rows = stmt.query_map([project_id], |r| {
            Ok(Asked {
                id: r.get(0)?,
                body: r.get(1)?,
                asked_by: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}
