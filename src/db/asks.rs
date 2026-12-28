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

use super::{Change, Db, On, Resolved, asleep_until, now, today};
use crate::words::folded;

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
    /// Where the owner has to be to answer it: a computer, a room, a device.
    /// None for one that can be answered anywhere.
    pub place: Option<String>,
    /// The questions put into this one, by id: an answer to it is theirs too.
    pub also_asks: Vec<i64>,
    /// The day it comes back, while the owner has put it off.
    pub put_off_until: Option<String>,
}

impl Ask {
    /// What there is beside the text, part by part, as a correction keeps it.
    fn parts(&self, due: Option<&str>) -> [(&'static str, String); 6] {
        [
            ("asks", self.kind.as_str().to_string()),
            ("options", self.options.join("; ")),
            ("advice", self.advice.clone().unwrap_or_default()),
            ("opens", self.opens.join("; ")),
            ("at", self.place.clone().unwrap_or_default()),
            ("due", due.unwrap_or_default().to_string()),
        ]
    }
}

/// What is said of a question as it is asked. A part left out of a question
/// asked again keeps what it had, and one given empty is taken off it.
#[derive(Debug, Default)]
pub struct Asking<'a> {
    pub kind: Option<AskKind>,
    pub options: &'a [String],
    pub advice: Option<&'a str>,
    pub opens: &'a [String],
    /// Where it can be answered.
    pub place: Option<&'a str>,
    /// The day the answer is needed by, `YYYY-MM-DD`.
    pub due: Option<&'a str>,
}

impl Asking<'_> {
    /// Whether it says nothing beside the text.
    pub fn is_empty(&self) -> bool {
        self.kind.is_none() && self.options.is_empty() && self.advice.is_none() && self.opens.is_empty() && self.place.is_none() && self.due.is_none()
    }
}

/// A place questions wait in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Place {
    pub name: String,
    /// The open questions of each project that can be answered there.
    pub waiting: Vec<(String, i64)>,
}

/// A part as it is to be: what it was when nothing is said of it, and nothing
/// when it is given empty.
fn part<'a>(said: Option<&'a str>, had: Option<&'a str>) -> Option<&'a str> {
    match said {
        Some(text) => Some(text.trim()).filter(|text| !text.is_empty()),
        None => had,
    }
}

impl Db {
    /// Asks the owner something. The same text is the same question, and what
    /// is said of it this time is added to what was said before.
    pub fn ask(&self, on: impl Into<On>, text: &str, shape: &Asking, author: &str) -> Result<(i64, Change)> {
        let on = on.into();
        let text = text.trim();
        if text.is_empty() {
            bail!("a question needs its text");
        }
        let write = self.conn.unchecked_transaction()?;
        let change = match on.card {
            Some(card) => self.record_task_event(on.project, card, "question", text, &now(), author)?,
            None => self.record_event(on.project, "question", text, &now(), author)?,
        };
        let id = self.question_by_text(on, text)?.context("the question just asked is not in the record")?;
        let changed = self.shape_question(id, shape)?;
        write.commit()?;
        Ok((id, if change == Change::Unchanged && changed { Change::Updated } else { change }))
    }

    /// Gives an open question the parts named. Says whether it changed.
    pub fn shape_question(&self, id: i64, shape: &Asking) -> Result<bool> {
        let before = (self.ask_of(id)?, self.due_of(id)?);
        let had = &before.0;
        let place = match part(shape.place, had.place.as_deref()) {
            Some(place) if place.contains(['\n', '\r']) => bail!("a place is a name of a few words, on one line"),
            Some(place) => Some(self.place_as_known(place)?),
            None => None,
        };
        self.conn.execute(
            "INSERT INTO asks (event_id, kind, advice, place) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (event_id) DO UPDATE SET kind = ?2, advice = ?3, place = ?4",
            params![id, shape.kind.unwrap_or(had.kind).as_str(), part(shape.advice, had.advice.as_deref()), place],
        )?;
        for (what, lines) in [("option", shape.options), ("opens", shape.opens)] {
            if lines.is_empty() {
                continue;
            }
            self.conn
                .execute("DELETE FROM ask_lines WHERE event_id = ?1 AND what = ?2", params![id, what])?;
            if matches!(lines, [only] if only.trim().is_empty()) {
                continue;
            }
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
        if shape.due.is_some() {
            self.set_due(id, part(shape.due, None))?;
        }
        Ok(before != (self.ask_of(id)?, self.due_of(id)?))
    }

    /// Puts right what an open question says beside its text, and keeps what
    /// it said.
    pub fn correct_question(&self, id: i64, shape: &Asking, author: &str) -> Result<Change> {
        self.waits_for_an_answer(id)?;
        self.at_once(|| {
            let parts = || -> Result<_> { Ok(self.ask_of(id)?.parts(self.due_of(id)?.as_deref())) };
            let before = parts()?;
            if !self.shape_question(id, shape)? {
                return Ok(Change::Unchanged);
            }
            let changed = before.into_iter().zip(parts()?).filter(|(was, is)| was != is);
            let said: Vec<String> = changed
                .map(|((part, was), _)| format!("{part}: {}", if was.is_empty() { "nothing" } else { &was }))
                .collect();
            self.keep_what_was_said(id, &said.join("\n"), author)?;
            Ok(Change::Updated)
        })
    }

    /// The places open questions wait in, each with who waits there.
    pub fn places(&self) -> Result<Vec<Place>> {
        let mut found: Vec<Place> = Vec::new();
        for question in self.open_questions()? {
            let Some(name) = question.ask.place else { continue };
            let asked = (question.card.unwrap_or(question.project), question.id);
            match found.iter_mut().find(|place| place.name == name) {
                Some(place) => place.waiting.push(asked),
                None => found.push(Place { name, waiting: vec![asked] }),
            }
        }
        Ok(found)
    }

    /// The name a place goes by in the record, when one is known by the same
    /// letters: two spellings of it would part the questions asked there.
    fn place_as_known(&self, place: &str) -> Result<String> {
        let mut known = self
            .conn
            .prepare_cached("SELECT place FROM asks WHERE place IS NOT NULL GROUP BY place ORDER BY MIN(event_id)")?;
        let known: Vec<String> = known.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let same = known.into_iter().find(|name| folded(name) == folded(place));
        Ok(same.unwrap_or_else(|| place.to_string()))
    }

    /// Puts a question into another of the same project: it is asked there
    /// now, waits no longer, and the answer to that one is the answer to it.
    pub fn ask_within(&self, id: i64, other: i64) -> Result<Resolved> {
        let (project, body) = self.waits_for_an_answer(id)?;
        let (theirs, _) = self.waits_for_an_answer(other)?;
        if id == other {
            bail!("[{id}] cannot be put into itself");
        }
        if project != theirs {
            bail!("[{id}] is asked by {project} and [{other}] by {theirs}; an answer is written down in one project");
        }
        self.at_once(|| {
            self.conn.execute(
                "INSERT INTO asks (event_id, kind, within) VALUES (?1, 'decide', ?2)
                 ON CONFLICT (event_id) DO UPDATE SET within = ?2",
                params![id, other],
            )?;
            self.conn.execute("UPDATE asks SET within = ?2 WHERE within = ?1", params![id, other])?;
            self.conn
                .execute("UPDATE events SET kind = 'answered', resolved_at = ?2 WHERE id = ?1", params![id, now()])?;
            Ok(())
        })?;
        Ok(Resolved {
            project,
            kind: "question".to_string(),
            body,
        })
    }

    /// The question this one was put into.
    pub(super) fn asked_within(&self, id: i64) -> Result<Option<i64>> {
        let within = self
            .conn
            .prepare_cached("SELECT within FROM asks WHERE event_id = ?1")?
            .query_row([id], |r| r.get(0))
            .optional()?;
        Ok(within.flatten())
    }

    fn due_of(&self, id: i64) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT due FROM events WHERE id = ?1", [id], |r| r.get(0))?)
    }

    /// The parts of a question. One read out of a hub has none written down,
    /// and is a question to decide.
    pub fn ask_of(&self, id: i64) -> Result<Ask> {
        type Row = (String, Option<String>, Option<String>, Option<String>);
        let row: Option<Row> = self
            .conn
            .prepare_cached("SELECT kind, advice, put_off_until, place FROM asks WHERE event_id = ?1")?
            .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()?;
        // Another may have been put into a question that has no parts itself.
        let also_asks = self
            .conn
            .prepare_cached("SELECT event_id FROM asks WHERE within = ?1 ORDER BY event_id")?
            .query_map([id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let Some((kind, advice, until, place)) = row else {
            return Ok(Ask { also_asks, ..Ask::default() });
        };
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
            place,
            also_asks,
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
            _ if let Some(other) = self.asked_within(id)? => bail!("[{id}] is asked in [{other}] now; that is the one to answer"),
            _ => bail!("[{id}] is no open question; `rigger inbox` lists what waits for an answer"),
        }
    }
}
