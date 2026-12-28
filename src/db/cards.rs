//! Cards: the tasks that live on a desk rather than in a plan, with their
//! files, links and what git says of them.

use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::{Change, Db, On, RecentEvent, asleep_until, lf, now, today, woke_on};

/// What one read of a repository added to a card.
#[derive(Debug, Default, Clone, serde::Serialize)]
pub struct CardRead {
    #[serde(skip)]
    pub task_id: i64,
    pub key: String,
    /// Branches of this repository whose name carries the card's.
    pub branches: u32,
    /// Commits naming the card that the record did not have.
    pub new_commits: u32,
    /// Whether this read is what tied the card to the repository.
    pub linked_now: bool,
}

/// A file of a hub that is not a text, as the record keeps it - its bytes
/// are read apart, when the file is written back out.
#[derive(Debug, Clone, Serialize)]
pub struct Attachment {
    /// Where it lies in the hub, with `/` between directories.
    pub path: String,
    /// Its size.
    pub bytes: u64,
    #[serde(skip)]
    pub digest: String,
    /// When the record last took it in.
    pub updated_at: String,
}

impl Db {
    /// Every file a project's hub keeps that is not a text, by path, without
    /// the bytes: a listing is for finding one, and the bytes of a hub can
    /// run to megabytes.
    pub fn attachments(&self, project_id: i64) -> Result<Vec<Attachment>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, length(bytes), digest, updated_at FROM attachments WHERE project_id = ?1 ORDER BY path")?;
        let rows = stmt.query_map([project_id], |r| {
            Ok(Attachment {
                path: r.get(0)?,
                bytes: r.get::<_, i64>(1)?.unsigned_abs(),
                digest: r.get(2)?,
                updated_at: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The bytes of one file the record keeps for a hub.
    pub fn attachment_bytes(&self, project_id: i64, path: &str) -> Result<Option<Vec<u8>>> {
        Ok(self
            .conn
            .query_row(
                "SELECT bytes FROM attachments WHERE project_id = ?1 AND path = ?2",
                params![project_id, path],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Keeps a hub's file, or replaces the one kept at that path when its
    /// bytes changed. Says which, so a second import of an unchanged hub
    /// reports nothing.
    ///
    /// By the digest rather than by the bytes: the digest is how the record
    /// knows what it holds without reading it back.
    pub fn write_attachment(&self, project_id: i64, path: &str, bytes: &[u8], digest: &str) -> Result<Change> {
        let held: Option<String> = self
            .conn
            .query_row(
                "SELECT digest FROM attachments WHERE project_id = ?1 AND path = ?2",
                params![project_id, path],
                |r| r.get(0),
            )
            .optional()?;
        let at = now();
        match held {
            Some(digest_held) if digest_held == digest => Ok(Change::Unchanged),
            Some(_) => {
                self.conn.execute(
                    "UPDATE attachments SET bytes = ?3, digest = ?4, updated_at = ?5 WHERE project_id = ?1 AND path = ?2",
                    params![project_id, path, bytes, digest, at],
                )?;
                Ok(Change::Updated)
            }
            None => {
                self.conn.execute(
                    "INSERT INTO attachments (project_id, path, bytes, digest, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                    params![project_id, path, bytes, digest, at],
                )?;
                Ok(Change::Added)
            }
        }
    }

    pub fn delete_attachment(&self, project_id: i64, path: &str) -> Result<bool> {
        Ok(self
            .conn
            .execute("DELETE FROM attachments WHERE project_id = ?1 AND path = ?2", params![project_id, path])?
            > 0)
    }

    /// Makes a card. Without a key it gets a local one, `LOCAL-<day>-<n>`,
    /// to be renamed when a tracker names the task.
    pub fn new_card(&self, key: Option<&str>, title: &str, aliases: &[String]) -> Result<crate::card::Card> {
        let desk = self.desk_project()?;
        let key = match key {
            Some(key) => key.trim().to_ascii_uppercase(),
            None => {
                let day = today().replace('-', "");
                let n: i64 = self
                    .conn
                    .query_row("SELECT COUNT(*) FROM tasks WHERE key LIKE ?1", [format!("LOCAL-{day}-%")], |r| r.get(0))?;
                format!("LOCAL-{day}-{}", n + 1)
            }
        };
        if key.is_empty() {
            bail!("a card needs a key or none at all; an empty one is neither");
        }
        if let Some(taken) = self.card_by_ref(&key)? {
            bail!("'{key}' already names a card: {}", taken.title);
        }
        let at = now();
        let aliases = serde_json::to_string(aliases)?;
        self.conn.execute(
            "INSERT INTO tasks (project_id, title, status, created_at, key, aliases, updated_at) VALUES (?1, ?2, 'new', ?3, ?4, ?5, ?3)",
            params![desk.id, title.trim(), at, key, aliases],
        )?;
        let id = self.conn.last_insert_rowid();
        Ok(self.card(id)?.expect("the card just made"))
    }

    fn row_to_card(r: &rusqlite::Row) -> rusqlite::Result<crate::card::Card> {
        let aliases: Option<String> = r.get(4)?;
        let until: Option<String> = r.get(8)?;
        let today = today();
        Ok(crate::card::Card {
            id: r.get(0)?,
            key: r.get(1)?,
            title: r.get(2)?,
            status: r.get(3)?,
            aliases: aliases.and_then(|a| serde_json::from_str(&a).ok()).unwrap_or_default(),
            summary: r.get(5)?,
            created_at: r.get(6)?,
            updated_at: r.get(7)?,
            woke: woke_on(until.as_deref(), &today),
            snoozed_until: asleep_until(until, &today),
        })
    }

    const CARD_COLUMNS: &'static str = "id, key, title, status, aliases, summary, created_at, updated_at, snoozed_until";

    pub fn card(&self, id: i64) -> Result<Option<crate::card::Card>> {
        Ok(self
            .conn
            .query_row(
                &format!("SELECT {} FROM tasks WHERE id = ?1 AND key IS NOT NULL", Self::CARD_COLUMNS),
                [id],
                Self::row_to_card,
            )
            .optional()?)
    }

    /// A card by whatever names it: its numeric id, its key, or an alias -
    /// case does not matter.
    pub fn card_by_ref(&self, text: &str) -> Result<Option<crate::card::Card>> {
        let text = text.trim();
        if let Ok(id) = text.parse::<i64>()
            && let Some(card) = self.card(id)?
        {
            return Ok(Some(card));
        }
        let upper = text.to_ascii_uppercase();
        if let Some(card) = self
            .conn
            .query_row(
                &format!("SELECT {} FROM tasks WHERE key IS NOT NULL AND UPPER(key) = ?1", Self::CARD_COLUMNS),
                [&upper],
                Self::row_to_card,
            )
            .optional()?
        {
            return Ok(Some(card));
        }
        Ok(self.cards(None)?.into_iter().find(|c| c.aliases.iter().any(|a| a.eq_ignore_ascii_case(text))))
    }

    /// Every card, newest first; `status` narrows it - `open` is everything
    /// short of done and dropped.
    pub fn cards(&self, status: Option<&str>) -> Result<Vec<crate::card::Card>> {
        let filter = match status {
            None | Some("all") => String::new(),
            Some("open") => " AND status NOT IN ('done', 'dropped')".to_string(),
            Some(s) => format!(" AND status = '{}'", s.replace('\'', "")),
        };
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {} FROM tasks WHERE key IS NOT NULL{filter} ORDER BY COALESCE(updated_at, created_at) DESC, id DESC",
            Self::CARD_COLUMNS
        ))?;
        let rows = stmt.query_map([], Self::row_to_card)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Gives a card a new key, keeping the old one as an alias: tasks move
    /// between trackers, and the folder of a card is not renamed because
    /// things link to it.
    pub fn rename_card(&self, id: i64, key: &str) -> Result<crate::card::Card> {
        let Some(card) = self.card(id)? else { bail!("no card [{id}]") };
        let key = key.trim().to_ascii_uppercase();
        if let Some(taken) = self.card_by_ref(&key)?
            && taken.id != id
        {
            bail!("'{key}' already names a card: {}", taken.title);
        }
        let mut aliases = card.aliases.clone();
        if !aliases.iter().any(|a| a.eq_ignore_ascii_case(&card.key)) {
            aliases.push(card.key.clone());
        }
        self.conn.execute(
            "UPDATE tasks SET key = ?2, aliases = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, key, serde_json::to_string(&aliases)?, now()],
        )?;
        Ok(self.card(id)?.expect("the card just renamed"))
    }

    pub fn add_alias(&self, id: i64, alias: &str) -> Result<crate::card::Card> {
        let Some(card) = self.card(id)? else { bail!("no card [{id}]") };
        let alias = alias.trim();
        let mut aliases = card.aliases.clone();
        if !aliases.iter().any(|a| a.eq_ignore_ascii_case(alias)) {
            aliases.push(alias.to_string());
        }
        self.conn.execute(
            "UPDATE tasks SET aliases = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, serde_json::to_string(&aliases)?, now()],
        )?;
        Ok(self.card(id)?.expect("the card just changed"))
    }

    pub fn set_card_summary(&self, id: i64, summary: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE tasks SET summary = ?2, updated_at = ?3 WHERE id = ?1 AND key IS NOT NULL",
            params![id, summary.trim(), now()],
        )?;
        Ok(())
    }

    pub fn touch_card(&self, id: i64) -> Result<()> {
        self.conn.execute("UPDATE tasks SET updated_at = ?2 WHERE id = ?1", params![id, now()])?;
        Ok(())
    }

    /// The cards done since a day: the key, the title and the day of each, the
    /// latest first.
    pub fn cards_closed_since(&self, day: &str) -> Result<Vec<(String, String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT key, title, day(closed_at) FROM tasks
             WHERE key IS NOT NULL AND status = 'done' AND day(closed_at) >= ?1 ORDER BY closed_at DESC, id DESC",
        )?;
        let rows = stmt.query_map([day], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The first lines of the commits that name a card, made in a stretch of
    /// time, oldest first.
    pub fn commits_of_card(&self, id: i64, from: &str, until: &str) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT subject FROM task_commits WHERE task_id = ?1 AND at >= ?2 AND at <= ?3 ORDER BY at, hash")?;
        let rows = stmt.query_map(params![id, from, until], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// When anything last happened on a card: something written, a commit that
    /// names it, a session begun, or the card itself.
    pub fn card_moved_at(&self, id: i64) -> Result<String> {
        Ok(self.conn.query_row(
            "SELECT MAX(at) FROM (
                 SELECT created_at AS at FROM tasks WHERE id = ?1
                 UNION ALL SELECT created_at FROM events WHERE task_id = ?1
                 UNION ALL SELECT at FROM task_commits WHERE task_id = ?1
                 UNION ALL SELECT started_at FROM sessions WHERE task_id = ?1)",
            [id],
            |r| r.get(0),
        )?)
    }

    /// Links a card to a repository, with the branch it is worked on
    /// there. Linking again replaces the branch and the role.
    pub fn link_card(&self, task_id: i64, project_id: i64, branch: Option<&str>, role: Option<&str>) -> Result<()> {
        self.conn.execute(
            "INSERT INTO task_projects (task_id, project_id, branch, role) VALUES (?1, ?2, ?3, ?4) \
             ON CONFLICT (task_id, project_id) DO UPDATE SET branch = COALESCE(excluded.branch, branch), role = COALESCE(excluded.role, role)",
            params![task_id, project_id, branch, role],
        )?;
        self.touch_card(task_id)
    }

    pub fn card_links(&self, task_id: i64) -> Result<Vec<crate::card::Link>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.name, p.path, tp.branch, tp.role FROM task_projects tp JOIN projects p ON p.id = tp.project_id \
             WHERE tp.task_id = ?1 ORDER BY p.name",
        )?;
        let rows = stmt.query_map([task_id], |r| {
            Ok(crate::card::Link {
                project: r.get(0)?,
                path: r.get(1)?,
                branch: r.get(2)?,
                role: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Writes what one repository's git says about the cards: its branches
    /// replace the ones read before, its commits join the ones already
    /// known, and a card found there is linked to it. The branch found
    /// first becomes the link's branch only where the link has none - a
    /// branch somebody named with `task link` is theirs to change.
    ///
    /// Returns, per card that git named, what this read added.
    pub fn record_card_activity(&self, project_id: i64, seen: &crate::activity::Seen) -> Result<Vec<CardRead>> {
        fn entry(out: &mut Vec<CardRead>, task_id: i64) -> &mut CardRead {
            if let Some(i) = out.iter().position(|r| r.task_id == task_id) {
                return &mut out[i];
            }
            out.push(CardRead {
                task_id,
                ..CardRead::default()
            });
            out.last_mut().expect("just pushed")
        }
        let tx = self.conn.unchecked_transaction()?;
        let mut out: Vec<CardRead> = Vec::new();
        for b in &seen.branches {
            entry(&mut out, b.task_id).branches += 1;
        }
        // One name of a card's branch, however many remotes have it: the
        // first seen.
        let branches: std::collections::BTreeMap<_, _> = seen.branches.iter().rev().map(|b| ((b.task_id, b.name.clone()), b.clone())).collect();
        let known = tx
            .prepare("SELECT task_id, name, remote, tip, tip_at, subject, empty FROM task_branches WHERE project_id = ?1 ORDER BY task_id, name")?
            .query_map([project_id], |r| {
                Ok(crate::activity::BranchSeen {
                    task_id: r.get(0)?,
                    name: r.get(1)?,
                    remote: r.get(2)?,
                    tip: r.get(3)?,
                    tip_at: r.get(4)?,
                    subject: r.get(5)?,
                    empty: r.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if !known.iter().eq(branches.values()) {
            tx.execute("DELETE FROM task_branches WHERE project_id = ?1", [project_id])?;
            for b in branches.values() {
                tx.execute(
                    "INSERT INTO task_branches (task_id, project_id, name, remote, tip, tip_at, subject, empty) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![b.task_id, project_id, b.name, b.remote, b.tip, b.tip_at, b.subject, b.empty],
                )?;
            }
        }
        for c in &seen.commits {
            let added = tx.execute(
                "INSERT INTO task_commits (task_id, project_id, hash, at, subject, authored_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT DO UPDATE SET authored_at = excluded.authored_at WHERE authored_at IS NULL",
                params![c.task_id, project_id, c.hash, c.at, c.subject, c.authored_at],
            )?;
            entry(&mut out, c.task_id).new_commits += added as u32;
        }
        for task_id in super::commits::forget_rewritten(&tx, project_id, &seen.commits)? {
            let read = entry(&mut out, task_id);
            read.new_commits = read.new_commits.saturating_sub(1);
        }
        for read in &mut out {
            let branch = seen.branches.iter().find(|b| b.task_id == read.task_id).map(|b| b.name.as_str());
            let linked: bool = tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM task_projects WHERE task_id = ?1 AND project_id = ?2)",
                params![read.task_id, project_id],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO task_projects (task_id, project_id, branch) VALUES (?1, ?2, ?3) \
                 ON CONFLICT (task_id, project_id) DO UPDATE SET branch = excluded.branch \
                 WHERE branch IS NULL AND excluded.branch IS NOT NULL",
                params![read.task_id, project_id, branch],
            )?;
            read.linked_now = !linked;
            if read.linked_now || read.new_commits > 0 {
                // A card with work in it is not one nobody has begun.
                tx.execute(
                    "UPDATE tasks SET updated_at = ?2, status = CASE status WHEN 'new' THEN 'active' ELSE status END WHERE id = ?1",
                    params![read.task_id, now()],
                )?;
            }
            read.key = tx
                .query_row("SELECT key FROM tasks WHERE id = ?1", [read.task_id], |r| r.get::<_, Option<String>>(0))?
                .unwrap_or_default();
        }
        tx.commit()?;
        Ok(out)
    }

    /// What git said about a card, per repository, by the repository's name.
    pub fn card_activity(&self, task_id: i64) -> Result<Vec<crate::card::Activity>> {
        let mut out = Vec::new();
        let mut projects = self.conn.prepare(
            "SELECT p.id, p.name FROM projects p WHERE p.id IN \
             (SELECT project_id FROM task_branches WHERE task_id = ?1 UNION SELECT project_id FROM task_commits WHERE task_id = ?1) \
             ORDER BY p.name",
        )?;
        let projects: Vec<(i64, String)> = projects
            .query_map([task_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (project_id, project) in projects {
            let mut stmt = self.conn.prepare(
                "SELECT name, remote, tip, tip_at, subject, empty FROM task_branches WHERE task_id = ?1 AND project_id = ?2 \
                 ORDER BY remote IS NOT NULL, tip_at DESC, name",
            )?;
            let rows: Vec<(crate::card::Branch, String)> = stmt
                .query_map(params![task_id, project_id], |r| {
                    Ok((
                        crate::card::Branch {
                            name: r.get(0)?,
                            remote: r.get(1)?,
                            tip: r.get(2)?,
                            tip_at: r.get(3)?,
                            empty: r.get(5)?,
                        },
                        r.get(4)?,
                    ))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let commits: i64 = self.conn.query_row(
                "SELECT COUNT(*) FROM task_commits WHERE task_id = ?1 AND project_id = ?2",
                params![task_id, project_id],
                |r| r.get(0),
            )?;
            let newest_commit: Option<crate::card::Commit> = self
                .conn
                .query_row(
                    "SELECT hash, at, subject FROM task_commits WHERE task_id = ?1 AND project_id = ?2 ORDER BY at DESC, hash LIMIT 1",
                    params![task_id, project_id],
                    |r| {
                        Ok(crate::card::Commit {
                            hash: r.get(0)?,
                            at: r.get(1)?,
                            subject: r.get(2)?,
                        })
                    },
                )
                .optional()?;
            // A branch tip is movement too: most commits on a ticket's
            // branch do not repeat its id. The commit a branch was made from
            // is not.
            let newest_tip = rows
                .iter()
                .filter(|(b, _)| !b.empty)
                .max_by(|a, b| a.0.tip_at.cmp(&b.0.tip_at))
                .map(|(b, subject)| crate::card::Commit {
                    hash: b.tip.clone(),
                    at: b.tip_at.clone(),
                    subject: subject.clone(),
                });
            // Moments are whole seconds, and a commit and the tip made after
            // it can share one; the tip is where the branch stands, so a tie
            // goes to it.
            let last_commit = match (newest_commit, newest_tip) {
                (Some(c), Some(t)) => Some(if t.at >= c.at { t } else { c }),
                (c, t) => c.or(t),
            };
            out.push(crate::card::Activity {
                project,
                branches: rows.into_iter().map(|(b, _)| b).collect(),
                commits: commits.unsigned_abs() as u32,
                last_commit,
            });
        }
        Ok(out)
    }

    /// The events written against a card, oldest first.
    pub fn task_events(&self, task_id: i64) -> Result<Vec<RecentEvent>> {
        let mut stmt = self.conn.prepare(
            "SELECT kind, day(created_at), body, commit_hash IS NOT NULL, id FROM events \
             WHERE task_id = ?1 AND kind NOT IN ('withdrawn') ORDER BY created_at, id",
        )?;
        let rows = stmt.query_map([task_id], |r| {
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

    /// Cards other than the one given whose events mention a needle - an
    /// id or a case number. The weak trail: a task that moved leaves its
    /// old number in the text of the card that took it over.
    pub fn cards_mentioning(&self, needle: &str, except: &[String]) -> Result<Vec<(String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT t.key, t.title FROM events e JOIN tasks t ON t.id = e.task_id \
             WHERE t.key IS NOT NULL AND instr(e.body, ?1) > 0 ORDER BY t.key",
        )?;
        let rows = stmt.query_map([needle], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .filter(|(k, _)| !except.contains(k))
            .collect())
    }

    /// Records an event against a card as well as a project.
    pub fn record_task_event(&self, project_id: i64, task_id: i64, kind: &str, body: &str, at: &str, author: &str) -> Result<Change> {
        let body = &*lf(body);
        let seen: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM events WHERE task_id = ?1 AND kind = ?2 AND body = ?3",
                params![task_id, kind, body],
                |r| r.get(0),
            )
            .optional()?;
        if seen.is_some() {
            return Ok(Change::Unchanged);
        }
        // A line of a plan has no sittings of its own.
        let on = On {
            project: project_id,
            card: self.card(task_id)?.map(|card| card.id),
        };
        let session = self.sitting(on)?;
        self.conn.execute(
            "INSERT INTO events (project_id, session_id, task_id, kind, body, author, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![project_id, session, task_id, kind, body, author, at],
        )?;
        self.touch_card(task_id)?;
        Ok(Change::Added)
    }
}
