//! What a hub's files say around what the record keeps in fields.

use anyhow::Result;
use rusqlite::params;

use super::{Change, Db, now, version_order};

/// Where the prose handed to the record comes from, which decides what its
/// day can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProseFrom {
    /// Read out of a hub. The first reading of a file finds words written on
    /// any day before it, so their day is not known; a later one finds what
    /// was changed since the reading before.
    Hub,
    /// Written here, through `doc`, and so written now.
    Record,
}

/// A diary heading as the export writes it: the date alone when the entry
/// has none of its own.
///
/// So that `## 2026-10-19` read back from a file is the same heading as a
/// sitting the record holds with no title - which is how the export came
/// to write that line in the first place.
pub fn written_heading<'a>(heading: Option<&'a str>, date: &'a str) -> &'a str {
    heading.map(str::trim).filter(|h| !h.is_empty()).unwrap_or(date)
}

/// A diary heading without the date it opens with, for telling one entry
/// from another when the same entry was read with and without its date.
pub(super) fn heading_sans_date(heading: Option<&str>) -> String {
    let text = heading.unwrap_or("").trim();
    let date_len = text.chars().take_while(|c| c.is_ascii_digit() || *c == '-' || *c == '.').count();
    let rest = if date_len >= 8 { &text[date_len..] } else { text };
    rest.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, '·' | '—' | '-' | ':' | '–'))
        .to_string()
}

impl Db {
    /// Replaces the prose the record holds for one file of a hub.
    ///
    /// Replaced wholesale rather than merged: these runs are identified by
    /// where they sit in a file, and a paragraph inserted at the top would
    /// otherwise renumber everything below it into a pile of updates. The
    /// file is the unit a person edits, so the file is the unit that is
    /// written back.
    ///
    /// The day is a piece's own all the same: one whose text reads as it did
    /// keeps the day it had, wherever it stands now. What is compared is the
    /// text `doc show` gives, not the row: the row carries a copy of the
    /// questions or the state lines as the file last held them, and a
    /// question answered since is no change to the prose around it.
    pub fn set_hub_prose(&self, project_id: i64, file: &str, runs: &[crate::hub::Prose], from: ProseFrom) -> Result<Change> {
        let before = self.hub_prose_dated(project_id, file)?;
        if before.iter().map(|(run, _)| run).eq(runs) {
            return Ok(Change::Unchanged);
        }
        let lists = crate::export::Lists {
            state: self.state_lines(project_id)?,
            ..Default::default()
        };
        let says = |run: &crate::hub::Prose| crate::export::piece(run, file, &lists);
        let unread = before.is_empty() && from == ProseFrom::Hub;
        let mut held: Vec<(String, Option<String>)> = before.iter().map(|(run, at)| (says(run), at.clone())).collect();
        self.conn
            .execute("DELETE FROM hub_prose WHERE project_id = ?1 AND file = ?2", params![project_id, file])?;
        for run in runs {
            let text = says(run);
            let updated_at = match held.iter().position(|(was, _)| *was == text) {
                Some(twin) => held.remove(twin).1,
                None if unread => None,
                None => Some(now()),
            };
            self.conn.execute(
                "INSERT INTO hub_prose (project_id, file, position, heading, body, gap_after, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![project_id, file, run.position as i64, run.heading, run.body, run.gap_after as i64, updated_at],
            )?;
        }
        Ok(if before.is_empty() { Change::Added } else { Change::Updated })
    }

    /// Moves the stages of one hub file along with its prose: every stage
    /// that stood after `from` runs or more now stands after `by` more.
    ///
    /// A stage says how many runs of prose stand before it, so a run added
    /// or taken out above it changes that count, and without this the stage
    /// would slip into the block beside its own. A stage the file never
    /// held has no count and takes its neighbour's.
    pub fn shift_stages(&self, project_id: i64, shipped: bool, from: usize, by: i64) -> Result<()> {
        self.conn.execute(
            "UPDATE versions SET after_prose = after_prose + ?4 WHERE project_id = ?1 AND (status = 'shipped') = ?2 AND after_prose >= ?3",
            params![project_id, shipped, from as i64, by],
        )?;
        Ok(())
    }

    /// The state lines a project's README carries, in the order it had them.
    pub fn set_state_lines(&self, project_id: i64, lines: &[crate::hub::StateLine]) -> Result<Change> {
        let before = self.state_lines(project_id)?;
        if before == lines {
            return Ok(Change::Unchanged);
        }
        // The file knows nothing of sittings, so a line read back keeps the
        // sitting its twin in the record was written in: a hub edited above
        // a line must not take that line out of its sitting's diary.
        let mut sittings: Vec<(Option<String>, String, Option<i64>)> = {
            let mut stmt = self
                .conn
                .prepare("SELECT stamp, body, session_id FROM state_lines WHERE project_id = ?1 ORDER BY position")?;
            let rows = stmt.query_map([project_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        self.conn.execute("DELETE FROM state_lines WHERE project_id = ?1", [project_id])?;
        for (position, line) in lines.iter().enumerate() {
            let twin = sittings.iter().position(|(stamp, body, _)| *stamp == line.stamp && *body == line.body);
            let session = twin.and_then(|at| sittings.remove(at).2);
            self.conn.execute(
                "INSERT INTO state_lines (project_id, position, stamp, body, gap_after, session_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![project_id, position as i64, line.stamp, line.body, line.gap_after as i64, session],
            )?;
        }
        // The first lines taken in are the ones the prose of the block has
        // said all along, so they are no change to it.
        if before.is_empty() {
            return Ok(Change::Added);
        }
        self.state_block_changed(project_id)?;
        Ok(Change::Updated)
    }

    pub fn state_lines(&self, project_id: i64) -> Result<Vec<crate::hub::StateLine>> {
        let mut stmt = self
            .conn
            .prepare("SELECT stamp, body, gap_after FROM state_lines WHERE project_id = ?1 ORDER BY position")?;
        let rows = stmt.query_map([project_id], |r| {
            Ok(crate::hub::StateLine {
                stamp: r.get(0)?,
                body: r.get(1)?,
                gap_after: r.get::<_, i64>(2)? as usize,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The prose the record holds for one file of a hub, in file order.
    pub fn hub_prose(&self, project_id: i64, file: &str) -> Result<Vec<crate::hub::Prose>> {
        Ok(self.hub_prose_dated(project_id, file)?.into_iter().map(|(run, _)| run).collect())
    }

    /// The same, each run with the moment its text last changed: nothing
    /// where the record does not know it.
    ///
    /// Beside the run and not in it: a run is what a file says, and is
    /// compared with what the file says now, where a day has no place.
    pub fn hub_prose_dated(&self, project_id: i64, file: &str) -> Result<Vec<(crate::hub::Prose, Option<String>)>> {
        let mut stmt = self.conn.prepare(
            "SELECT file, position, heading, body, gap_after, updated_at FROM hub_prose \
             WHERE project_id = ?1 AND file = ?2 ORDER BY position",
        )?;
        let rows = stmt.query_map(params![project_id, file], |r| {
            let run = crate::hub::Prose {
                file: r.get(0)?,
                position: r.get::<_, i64>(1)? as usize,
                heading: r.get(2)?,
                body: r.get(3)?,
                gap_after: r.get::<_, Option<i64>>(4)?.unwrap_or(1) as usize,
            };
            Ok((run, r.get(5)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every version of a project as a stage, for the export to write back.
    pub fn stages(&self, project_id: i64, shipped: bool) -> Result<Vec<crate::hub::Stage>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, title, shipped_at, notes, heading_depth, notes_after, heading, after_prose, rank, gap_after FROM versions \
             WHERE project_id = ?1 AND status = ?2 \
             ORDER BY COALESCE(rank, 0), id",
        )?;
        let status = if shipped { "shipped" } else { "planned" };
        let rows = stmt.query_map(params![project_id, status], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<i64>>(9)?,
                crate::hub::Stage {
                    version: r.get(1)?,
                    title: r.get(2)?,
                    later: None,
                    shipped_on: r.get(3)?,
                    promise: None,
                    conditions: Vec::new(),
                    tasks: Vec::new(),
                    notes: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                    // A stage recorded before the hub was read for shape
                    // has no depth of its own: `##` is what a hub writes
                    // by default.
                    depth: r.get::<_, Option<i64>>(5)?.unwrap_or(2) as usize,
                    notes_after: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                    heading: r.get::<_, Option<String>>(7)?.unwrap_or_default(),
                    after_prose: r.get::<_, Option<i64>>(8)?.unwrap_or(i64::MAX) as usize,
                    rank: r.get::<_, Option<i64>>(9)?.unwrap_or(0) as usize,
                    gap_after: r.get::<_, Option<i64>>(10)?.unwrap_or(1) as usize,
                },
            ))
        })?;

        let mut stages: Vec<(i64, Option<i64>, crate::hub::Stage)> = rows.collect::<rusqlite::Result<_>>()?;
        // The order a hub had, when the record knows it. A hub does not
        // always run by version number: one changelog writes v0.17.0 above
        // v0.17.1, because the patch was written up after the release it
        // patched, and sorting by number transposed the two on every run.
        //
        // Guessing is for stages the record has never seen in a file -
        // recorded by a command rather than read from a hub. Newest first
        // for the changelog, oldest first for the plan: a hub reads its
        // history backwards and its future forwards.
        let known = stages.iter().any(|(_, rank, _)| rank.is_some());
        if known {
            // A stage the file never held is put where its number says,
            // among the stages the file did hold, in the same run of prose
            // as the neighbour it goes before. A version a tag closed after
            // the hub was last read used to land below the oldest entry,
            // under the prose that ends the file; put at the top instead,
            // a patch of an old release would have led the changelog.
            let (mut ranked, fresh): (Vec<_>, Vec<_>) = stages.into_iter().partition(|(_, rank, _)| rank.is_some());
            ranked.sort_by_key(|(_, rank, _)| rank.unwrap_or(0));
            for (id, rank, mut stage) in fresh {
                let order = version_order(&stage.version);
                let at = ranked.iter().position(|(_, _, s)| {
                    let other = version_order(&s.version);
                    if shipped { other < order } else { other > order }
                });
                let neighbour = at.map(|i| &ranked[i].2).or(ranked.last().map(|(_, _, s)| s));
                if let Some(neighbour) = neighbour {
                    stage.after_prose = neighbour.after_prose;
                }
                ranked.insert(at.unwrap_or(ranked.len()), (id, rank, stage));
            }
            stages = ranked;
        } else {
            stages.sort_by_key(|(_, _, s)| version_order(&s.version));
            if shipped {
                stages.reverse();
            }
        }
        let mut out = Vec::new();
        for (id, _, mut stage) in stages {
            stage.tasks = self.tasks_of_version(id)?;
            if let Some(milestone) = self.milestone(id)? {
                stage.promise = milestone.promise;
                stage.conditions = milestone
                    .conditions
                    .into_iter()
                    .map(|condition| crate::hub::Condition {
                        met: condition.met_at.is_some(),
                        text: condition.text,
                    })
                    .collect();
            }
            out.push(stage);
        }
        // A version the record knows only from a tag has nothing to write
        // up: no title, no prose, no tasks. It is a fact for the calendar
        // and for `why`, not an entry - and writing a bare heading for
        // each put forty empty releases into one changelog of this line.
        if shipped {
            out.retain(|s| {
                !s.heading.trim().is_empty() || s.title.is_some() || !s.notes.trim().is_empty() || !s.notes_after.trim().is_empty() || !s.tasks.is_empty()
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use crate::db::tests::scratch;

    /// A state line written in a sitting is that sitting's, and stays so when
    /// the hub is read back with a line added above it: the file knows nothing
    /// of sittings, so the line keeps what its twin in the record had.
    #[test]
    fn a_state_line_keeps_its_sitting_when_the_hub_is_read_back() {
        let (_dir, db, project) = scratch();
        db.add_state_line(project, "2026-11-01", "before any sitting").unwrap();
        let (sitting, _) = db.start_session(project, "2026-11-02T10:00:00Z").unwrap();
        db.add_state_line(project, "2026-11-02", "Stage v0.2.0 began at 71c2514").unwrap();
        assert_eq!(db.session_state_lines(sitting.id).unwrap(), vec!["Stage v0.2.0 began at 71c2514"]);

        // The hub, read back with a line somebody wrote above the others.
        let mut lines = db.state_lines(project).unwrap();
        lines.insert(
            0,
            crate::hub::StateLine {
                stamp: Some("2026-11-03".into()),
                body: "written in the file".into(),
                gap_after: 0,
            },
        );
        db.set_state_lines(project, &lines).unwrap();
        assert_eq!(db.session_state_lines(sitting.id).unwrap(), vec!["Stage v0.2.0 began at 71c2514"]);
    }
}
