//! One call of a tool: what came beside its name, and what carries it out.

use anyhow::{Result, bail};
use serde_json::{Map, Value};

use super::{line, plan, record, texts};
use crate::commands::note::{About, about};
use crate::commands::place;
use crate::context;
use crate::db::{Db, Project};

/// The record a call is about, and the arguments it came with.
pub(super) struct Call<'a> {
    pub(super) db: &'a Db,
    pub(super) args: &'a Map<String, Value>,
}

impl<'a> Call<'a> {
    /// A text as it was sent.
    pub(super) fn said(&self, key: &str) -> Option<&'a str> {
        self.args.get(key).and_then(Value::as_str)
    }

    /// A text that says something: an empty one counts as not sent.
    pub(super) fn word(&self, key: &str) -> Option<&'a str> {
        self.said(key).map(str::trim).filter(|word| !word.is_empty())
    }

    pub(super) fn words(&self, key: &str) -> Vec<String> {
        let sent = self.args.get(key).and_then(Value::as_array);
        sent.into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
    }

    pub(super) fn number(&self, key: &str) -> Option<i64> {
        self.args.get(key).and_then(Value::as_i64)
    }

    pub(super) fn numbers(&self, key: &str) -> Vec<i64> {
        let sent = self.args.get(key).and_then(Value::as_array);
        sent.into_iter().flatten().filter_map(Value::as_i64).collect()
    }

    pub(super) fn flag(&self, key: &str) -> bool {
        self.args.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    /// How long the packet may be.
    pub(super) fn budget(&self) -> usize {
        let sent = self.args.get("budget").and_then(Value::as_u64);
        sent.map_or(context::DEFAULT_BUDGET, |budget| budget as usize)
    }

    pub(super) fn project(&self) -> Result<Project> {
        let Some(name) = self.said("project") else {
            bail!("this tool needs a `project`");
        };
        self.db.project_named(name)
    }

    /// The project, refused when it has been retired: for the tools that
    /// add to its history. Reading tools take a retired project as they
    /// take any other - its history stays readable by name.
    pub(super) fn working(&self) -> Result<Project> {
        let project = self.project()?;
        project.ensure_working()?;
        Ok(project)
    }

    pub(super) fn text(&self) -> Result<&'a str> {
        match self.said("text").map(str::trim) {
            Some("") => bail!("`text` is empty; a record with nothing in it helps nobody"),
            Some(text) => crate::commands::doc::says_something(text).map(|()| text),
            None => bail!("this tool needs a `text`"),
        }
    }

    /// What `task` names, as it was sent: a card is named by words and a line
    /// of a plan by a number, and either is sent as either.
    pub(super) fn named_task(&self) -> Option<String> {
        match self.args.get("task") {
            Some(Value::Number(id)) => Some(id.to_string()),
            _ => self.word("task").map(str::to_string),
        }
    }

    /// What a record is about, when it is not a project as a whole: a card,
    /// whose event goes under the desk the cards live in, or a line of a plan.
    /// A card may stand where a project does.
    pub(super) fn on_task(&self) -> Result<Option<About>> {
        if let Some(task) = self.named_task() {
            return about(self.db, &task).map(Some);
        }
        let Some(name) = self.word("project") else { return Ok(None) };
        match place::named(self.db, name) {
            Ok(place) if place.card.is_some() => about(self.db, name).map(Some),
            // Whoever needs the project says what is wrong with its name.
            _ => Ok(None),
        }
    }
}

/// Carries out a call, and gives back what is said of it.
pub(super) fn run_tool(db: &Db, name: &str, args: &Map<String, Value>) -> Result<String> {
    let call = &Call { db, args };
    match name {
        "context" => record::context(call),
        "event" => record::event(call),
        "correct" => record::correct(call),
        "record_blocker" => record::record_blocker(call),
        "record_shipped" => record::record_shipped(call),
        "resolve" => record::resolve(call),
        "principles" => record::principles(call),
        "why_principle" => record::why_principle(call),
        "plan" => plan::plan(call),
        "task_find" => plan::task_find(call),
        "task_context" => plan::task_context(call),
        "set_task_status" => plan::set_task_status(call),
        "snooze_task" => plan::snooze_task(call),
        "close_task" => plan::close_task(call),
        "theme_mockup" => plan::theme_mockup(call),
        "close_theme" => plan::close_theme(call),
        "meet_condition" => plan::meet_condition(call),
        "doc_show" => texts::doc_show(call),
        "doc_write" => texts::doc_write(call),
        "queue" => line::queue(call),
        "set_priority" => line::set_priority(call),
        "move_first" => line::move_first(call),
        "raise_idea" => line::raise_idea(call),
        "refactor_done" => line::refactor_done(call),
        "tail_done" => line::tail_done(call),
        "link" => line::link(call),
        "links" => line::links(call),
        _ => record::record(name, call),
    }
}
