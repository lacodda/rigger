//! Mockups: what a theme with a screen in it begins with.
//!
//! A screen is cheap to change while it is a picture and dear once it is code,
//! so a theme that adds one is drawn first, and taken into code on the owner's
//! word. Whether a picture is still to be drawn, waits to be looked at or was
//! approved is not written down as a state: it is read from the picture, the
//! question asked about it and the answer, and cannot disagree with them.

use anyhow::{Context, Result, bail};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::{AskKind, Asking, Db, Resolved, Theme, now};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum MockupState {
    /// Still to be drawn, or drawn again after what the owner said.
    Needed,
    /// Drawn, and waiting for the owner to look at it.
    Waits,
    Approved,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Mockup {
    pub state: MockupState,
    /// Where it is, once there is one.
    pub url: Option<String>,
}

/// The columns `mockup_from` reads, for a query that has `MOCKUP_JOIN`.
pub(super) const MOCKUP_COLUMNS: &str = "m.theme_id, m.url, m.approved_at, asked.kind";
pub(super) const MOCKUP_JOIN: &str = "LEFT JOIN mockups m ON m.theme_id = h.id LEFT JOIN events asked ON asked.id = m.asked";

/// The mockup in a row whose `MOCKUP_COLUMNS` begin at `at`.
pub(super) fn mockup_from(r: &rusqlite::Row, at: usize) -> rusqlite::Result<Option<Mockup>> {
    if r.get::<_, Option<i64>>(at)?.is_none() {
        return Ok(None);
    }
    let approved: Option<String> = r.get(at + 2)?;
    let asked: Option<String> = r.get(at + 3)?;
    Ok(Some(Mockup {
        state: match (approved, asked.as_deref()) {
            (Some(_), _) => MockupState::Approved,
            (None, Some("question")) => MockupState::Waits,
            (None, _) => MockupState::Needed,
        },
        url: r.get(at + 1)?,
    }))
}

impl Theme {
    pub fn waits_for_a_look(&self) -> bool {
        self.mockup.as_ref().is_some_and(|m| m.state == MockupState::Waits)
    }

    /// What is said of its mockup beside its title; nothing when it has none.
    pub fn mockup_mark(&self) -> Option<String> {
        let mockup = self.mockup.as_ref()?;
        Some(match (mockup.state, &mockup.url) {
            (MockupState::Needed, None) => "mockup first".to_string(),
            (MockupState::Needed, Some(url)) => format!("mockup to be redrawn: {url}"),
            (MockupState::Waits, _) => "mockup waits for the owner".to_string(),
            (MockupState::Approved, Some(url)) => format!("mockup approved: {url}"),
            (MockupState::Approved, None) => "mockup approved".to_string(),
        })
    }

    /// Its title, with what is said of its mockup.
    pub fn marked(&self) -> String {
        match self.mockup_mark() {
            Some(mark) => format!("{} ({mark})", self.title),
            None => self.title.clone(),
        }
    }
}

impl Db {
    /// Says that themes begin with a mockup. One that has a mockup already
    /// keeps it.
    pub fn want_mockup(&self, themes: &[i64]) -> Result<Vec<Theme>> {
        let write = self.conn.unchecked_transaction()?;
        self.themes_of_one_project(themes)?;
        for theme in themes {
            self.conn
                .execute("INSERT INTO mockups (theme_id) VALUES (?1) ON CONFLICT (theme_id) DO NOTHING", [theme])?;
        }
        write.commit()?;
        self.themes(themes)
    }

    /// Shows the owner a mockup of these themes: one question about them all,
    /// in the words given or in words of its own. Returns the question's id.
    pub fn show_mockup(&self, themes: &[i64], url: &str, words: Option<&str>) -> Result<(Vec<Theme>, i64)> {
        let url = url.trim();
        if url.is_empty() || url.contains(char::is_whitespace) {
            bail!("a mockup is shown by a link or a path without spaces");
        }
        let write = self.conn.unchecked_transaction()?;
        let project = self.themes_of_one_project(themes)?;
        let text = match words.map(str::trim).filter(|w| !w.is_empty()) {
            Some(words) if words.contains(url) => words.to_string(),
            Some(words) => format!("{words}\n\n{url}"),
            None => format!("The mockup of {}: {url}", names(&self.themes(themes)?)),
        };
        let shape = Asking {
            kind: Some(AskKind::Look),
            ..Asking::default()
        };
        self.record_event(project, "question", &text, &now(), "assistant")?;
        let question = self.question_by_text(project, &text)?.context("the question just asked is not in the record")?;
        self.shape_question(question, &shape)?;
        let before = self.asked_about(themes)?;
        for theme in themes {
            self.conn.execute(
                "INSERT INTO mockups (theme_id, url, asked) VALUES (?1, ?2, ?3)
                 ON CONFLICT (theme_id) DO UPDATE SET url = ?2, asked = ?3, approved_at = NULL",
                params![theme, url, question],
            )?;
        }
        self.withdraw_asked_of_nothing(&before)?;
        write.commit()?;
        Ok((self.themes(themes)?, question))
    }

    /// The owner's yes to the mockup of these themes, given somewhere else than
    /// in answer to its question.
    pub fn approve_mockup(&self, themes: &[i64], url: Option<&str>) -> Result<Vec<Theme>> {
        let write = self.conn.unchecked_transaction()?;
        let project = self.themes_of_one_project(themes)?;
        let before = self.asked_about(themes)?;
        for (id, theme) in themes.iter().zip(self.themes(themes)?) {
            let url = url.map(str::to_string).or(theme.mockup.and_then(|m| m.url));
            let Some(url) = url else {
                bail!("there is no mockup of '{}' to approve; say where it is with --url", theme.title);
            };
            self.conn.execute(
                "INSERT INTO mockups (theme_id, url, approved_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (theme_id) DO UPDATE SET url = ?2, approved_at = ?3, asked = NULL",
                params![id, url, now()],
            )?;
        }
        self.withdraw_asked_of_nothing(&before)?;
        let approved = self.themes(themes)?;
        let url = approved.first().and_then(|t| t.mockup.as_ref()).and_then(|m| m.url.clone()).unwrap_or_default();
        self.record_event(
            project,
            "decision",
            &format!("The mockup of {} is approved: {url}", names(&approved)),
            &now(),
            "owner",
        )?;
        write.commit()?;
        Ok(approved)
    }

    /// The owner's yes in answer to the question about a mockup: every theme it
    /// was asked about may go into code.
    pub fn approve_asked(&self, question: i64, words: &str) -> Result<(Resolved, Vec<Theme>)> {
        self.waits_for_an_answer(question)?;
        let mut stmt = self.conn.prepare("SELECT theme_id FROM mockups WHERE asked = ?1 ORDER BY theme_id")?;
        let themes: Vec<i64> = stmt.query_map([question], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        if themes.is_empty() {
            bail!("[{question}] asks about no mockup, so there is nothing to approve; answer it in words");
        }
        let write = self.conn.unchecked_transaction()?;
        let resolved = self.resolve_event(question, Some(words), false)?;
        self.conn
            .execute("UPDATE mockups SET approved_at = ?1 WHERE asked = ?2", params![now(), question])?;
        write.commit()?;
        Ok((resolved, self.themes(&themes)?))
    }

    /// Says that themes need no mockup after all.
    pub fn forget_mockup(&self, themes: &[i64]) -> Result<Vec<Theme>> {
        let write = self.conn.unchecked_transaction()?;
        self.themes_of_one_project(themes)?;
        let before = self.asked_about(themes)?;
        for theme in themes {
            self.conn.execute("DELETE FROM mockups WHERE theme_id = ?1", [theme])?;
        }
        self.withdraw_asked_of_nothing(&before)?;
        write.commit()?;
        self.themes(themes)
    }

    /// Refuses to take up a task whose theme begins with a mockup the owner has
    /// not said yes to.
    pub(super) fn ensure_drawn(&self, task: i64) -> Result<()> {
        let theme: Option<i64> = self
            .conn
            .query_row("SELECT theme_id FROM tasks WHERE id = ?1", [task], |r| r.get(0))
            .optional()?
            .flatten();
        match theme {
            Some(theme) => self.theme(theme)?.ensure_drawn(),
            None => Ok(()),
        }
    }

    /// Where the mockup is that a question asks the owner to look at.
    pub(super) fn asked_url(&self, question: i64) -> Result<Option<String>> {
        Ok(self
            .conn
            .prepare_cached("SELECT url FROM mockups WHERE asked = ?1 ORDER BY theme_id LIMIT 1")?
            .query_row([question], |r| r.get(0))
            .optional()?
            .flatten())
    }

    fn themes(&self, ids: &[i64]) -> Result<Vec<Theme>> {
        ids.iter().map(|id| self.theme(*id)).collect()
    }

    /// The project these themes are of: one question is asked in one.
    fn themes_of_one_project(&self, themes: &[i64]) -> Result<i64> {
        let mut project = None;
        for id in themes {
            self.theme(*id)?;
            let of: i64 = self.conn.query_row("SELECT project_id FROM themes WHERE id = ?1", [id], |r| r.get(0))?;
            if *project.get_or_insert(of) != of {
                bail!("theme {id} belongs to another project than the ones before it");
            }
        }
        project.context("name the themes the mockup is of: `rigger version show` lists their ids")
    }

    fn asked_about(&self, themes: &[i64]) -> Result<Vec<i64>> {
        let mut asked = Vec::new();
        for theme in themes {
            let of: Option<Option<i64>> = self
                .conn
                .query_row("SELECT asked FROM mockups WHERE theme_id = ?1", [theme], |r| r.get(0))
                .optional()?;
            asked.extend(of.flatten());
        }
        Ok(asked)
    }

    /// Takes back the questions among these that no mockup is asked about any
    /// more: the owner is not to look at a picture nobody will build.
    fn withdraw_asked_of_nothing(&self, questions: &[i64]) -> Result<()> {
        for question in questions {
            self.conn.execute(
                "UPDATE events SET kind = 'withdrawn' WHERE id = ?1 AND kind = 'question' AND NOT EXISTS (SELECT 1 FROM mockups WHERE asked = ?1)",
                [question],
            )?;
        }
        Ok(())
    }
}

impl Theme {
    /// Refuses the work of a theme whose mockup has no yes from the owner.
    pub(super) fn ensure_drawn(&self) -> Result<()> {
        match self.mockup.as_ref().map(|m| m.state) {
            None | Some(MockupState::Approved) => Ok(()),
            Some(MockupState::Waits) => bail!(
                "the mockup of '{}' waits for the owner, and its code for their word: take another theme meanwhile",
                self.title
            ),
            Some(MockupState::Needed) => bail!(
                "'{}' begins with a mockup: draw it, then show it with `rigger theme mockup {} --url <URL>`",
                self.title,
                self.id
            ),
        }
    }
}

/// Themes by their titles, in one breath.
pub fn names(themes: &[Theme]) -> String {
    themes.iter().map(|t| format!("'{}'", t.title)).collect::<Vec<_>>().join(", ")
}
