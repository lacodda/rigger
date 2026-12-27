//! Questions for the owner: what each asks of them, and what there is to
//! choose from.
//!
//! A question used to be a paragraph, and everything a person needs to answer
//! it - what the choices are, which one the assistant would take, what the
//! answer lets through - had to be found in it. They are parts of the question
//! now, so that a list of them can be answered from the list.

use anyhow::{Context, Result, bail};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::{Change, Db, Resolved, asleep_until, now, today};

/// What a question asks of the owner: the group it stands in, because a
/// choice is made in a minute and a week of use is not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, clap::ValueEnum)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum AskKind {
    /// Choose, or say what they think
    #[default]
    Decide,
    /// Look at something and say whether it will do: a mockup, a page
    Look,
    /// Give what only they have: a key, an account, money, a file
    Give,
    /// Try something by hand that no check can try
    Check,
}

impl AskKind {
    pub const ALL: [AskKind; 4] = [AskKind::Decide, AskKind::Look, AskKind::Give, AskKind::Check];

    pub fn as_str(self) -> &'static str {
        match self {
            AskKind::Decide => "decide",
            AskKind::Look => "look",
            AskKind::Give => "give",
            AskKind::Check => "check",
        }
    }

    pub fn parse(word: &str) -> Option<AskKind> {
        AskKind::ALL.into_iter().find(|kind| kind.as_str() == word)
    }

    /// The heading its questions stand under.
    pub fn heading(self) -> &'static str {
        match self {
            AskKind::Decide => "To decide",
            AskKind::Look => "To look at",
            AskKind::Give => "To give",
            AskKind::Check => "To check by hand",
        }
    }
}

/// The parts of a question beside its text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Ask {
    pub kind: AskKind,
    /// The answers there are to choose from, in the order they are numbered.
    pub options: Vec<String>,
    /// Which one the assistant would take, and why.
    pub advice: Option<String>,
    /// What an answer lets through.
    pub opens: Vec<String>,
    /// The day it comes back, while the owner has put it off.
    pub put_off_until: Option<String>,
}

/// What is said of a question as it is asked. A part left out of a question
/// asked again keeps what it had.
#[derive(Debug, Default)]
pub struct Asking<'a> {
    pub kind: Option<AskKind>,
    pub options: &'a [String],
    pub advice: Option<&'a str>,
    pub opens: &'a [String],
    /// The day the answer is needed by, `YYYY-MM-DD`.
    pub due: Option<&'a str>,
}

impl Db {
    /// Asks the owner something. The same text is the same question, and what
    /// is said of it this time is added to what was said before.
    pub fn ask(&self, project_id: i64, text: &str, shape: &Asking, author: &str) -> Result<(i64, Change)> {
        let text = text.trim();
        if text.is_empty() {
            bail!("a question needs its text");
        }
        let write = self.conn.unchecked_transaction()?;
        let change = self.record_event(project_id, "question", text, &now(), author)?;
        let id = self
            .question_by_text(project_id, text)?
            .context("the question just asked is not in the record")?;
        let changed = self.shape_question(id, shape)?;
        write.commit()?;
        Ok((id, if change == Change::Unchanged && changed { Change::Updated } else { change }))
    }

    /// Gives an open question the parts named. Says whether it changed.
    pub fn shape_question(&self, id: i64, shape: &Asking) -> Result<bool> {
        let before = (self.ask_of(id)?, self.due_of(id)?);
        self.conn.execute(
            "INSERT INTO asks (event_id, kind, advice) VALUES (?1, COALESCE(?2, 'decide'), ?3)
             ON CONFLICT (event_id) DO UPDATE SET kind = COALESCE(?2, kind), advice = COALESCE(?3, advice)",
            params![id, shape.kind.map(AskKind::as_str), shape.advice.map(str::trim).filter(|a| !a.is_empty())],
        )?;
        for (what, lines) in [("option", shape.options), ("opens", shape.opens)] {
            if lines.is_empty() {
                continue;
            }
            self.conn
                .execute("DELETE FROM ask_lines WHERE event_id = ?1 AND what = ?2", params![id, what])?;
            for (at, line) in lines.iter().enumerate() {
                let line = line.trim();
                if line.is_empty() || line.contains(['\n', '\r']) {
                    bail!("an option, and what an answer opens, is one line that says something");
                }
                self.conn
                    .execute(
                        "INSERT INTO ask_lines (event_id, what, position, body) VALUES (?1, ?2, ?3, ?4)",
                        params![id, what, at as i64 + 1, line],
                    )
                    .with_context(|| format!("'{line}' is said twice"))?;
            }
        }
        if let Some(due) = shape.due {
            self.set_due(id, Some(due))?;
        }
        Ok(before != (self.ask_of(id)?, self.due_of(id)?))
    }

    fn due_of(&self, id: i64) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT due FROM events WHERE id = ?1", [id], |r| r.get(0))?)
    }

    /// The parts of a question. One read out of a hub has none written down,
    /// and is a question to decide.
    pub fn ask_of(&self, id: i64) -> Result<Ask> {
        let row: Option<(String, Option<String>, Option<String>)> = self
            .conn
            .prepare_cached("SELECT kind, advice, put_off_until FROM asks WHERE event_id = ?1")?
            .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        let Some((kind, advice, until)) = row else { return Ok(Ask::default()) };
        let lines = |what: &str| -> Result<Vec<String>> {
            let mut stmt = self
                .conn
                .prepare_cached("SELECT body FROM ask_lines WHERE event_id = ?1 AND what = ?2 ORDER BY position")?;
            Ok(stmt.query_map(params![id, what], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
        };
        Ok(Ask {
            kind: AskKind::parse(&kind).with_context(|| format!("[{id}] asks for '{kind}', which is no kind of question"))?,
            options: lines("option")?,
            advice,
            opens: lines("opens")?,
            put_off_until: asleep_until(until, &today()),
        })
    }

    /// The words of the option of this number.
    pub fn option_of(&self, id: i64, number: usize) -> Result<String> {
        self.waits_for_an_answer(id)?;
        let options = self.ask_of(id)?.options;
        if options.is_empty() {
            bail!("[{id}] offers no options; answer it in words");
        }
        match number.checked_sub(1).and_then(|at| options.get(at)) {
            Some(option) => Ok(option.clone()),
            None => bail!("[{id}] has no option {number}; there are {}", options.len()),
        }
    }

    /// Puts a question out of the owner's sight until a day; until today, it
    /// is back. It stays open, and as old as it was.
    pub fn put_off(&self, id: i64, until: &str) -> Result<Resolved> {
        let (project, body) = self.waits_for_an_answer(id)?;
        if until < today().as_str() {
            bail!("{until} is gone; name a day to come, or today to have the question back");
        }
        self.conn.execute(
            "INSERT INTO asks (event_id, kind, put_off_until) VALUES (?1, 'decide', ?2)
             ON CONFLICT (event_id) DO UPDATE SET put_off_until = ?2",
            params![id, until],
        )?;
        Ok(Resolved {
            project,
            kind: "question".to_string(),
            body,
        })
    }

    /// The project and the words of a question still open. Said of anything
    /// else, what follows from a question would be said of the wrong thing.
    pub(super) fn waits_for_an_answer(&self, id: i64) -> Result<(String, String)> {
        let project = self.project_of_event(id)?.name;
        match self.kind_and_body(id)? {
            (kind, body) if kind == "question" => Ok((project, body)),
            _ => bail!("[{id}] is no open question; `rigger inbox` lists what waits for an answer"),
        }
    }
}
