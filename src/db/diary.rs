//! The diary: what each sitting left behind in writing.

use anyhow::Result;
use rusqlite::params;

use super::prose::heading_sans_date;
use super::{Db, lf, now, written_heading};

/// A diary entry as the record already holds it: its id, its heading, what
/// was written under it, whether a rule followed it, how many blank lines
/// came after that rule, and its rank. Named because an upsert compares
/// all of it at once.
type RecordedEntry = (i64, Option<String>, Option<String>, Option<bool>, Option<i64>, Option<i64>);

/// One way a diary entry read from a file can be the entry a row holds.
type Criterion<'a> = &'a dyn Fn(&RecordedEntry, &crate::hub::DiaryEntry) -> bool;

impl Db {
    /// Records a diary entry read from a hub as a session that already ended.
    ///
    /// A hub's diary is one entry per sitting, written before rigger knew
    /// what a sitting was. Importing them as sessions is what lets an export
    /// put the diary back: the entry has nowhere else to live, and inventing
    /// a second table for "diary entries" beside `sessions` would leave the
    /// record with two answers to what a sitting is.
    ///
    /// Identified within its day, one entry to one row: importing the same
    /// hub twice is quiet, and a day may hold any number of entries - two
    /// with the same heading included.
    ///
    /// Matched a day at a time rather than an entry at a time, because the
    /// match has to be one-to-one. Entry by entry, the second of two
    /// sittings headed `2026-09-24` found the first one's row, and a branch
    /// that merged "the same entry under another spelling" then deleted the
    /// row of the second: the release sitting of a real project vanished on
    /// an ordinary import. Now a row is taken once, the closest match takes
    /// it first, and nothing an import reads can delete a sitting - a row
    /// the file does not name stays, as everything else in the record does.
    ///
    /// Returns how many entries were added and how many updated.
    pub fn import_diary(&self, project_id: i64, entries: &[crate::hub::DiaryEntry]) -> Result<(u32, u32)> {
        let mut days: Vec<&str> = entries.iter().map(|e| e.date.as_str()).collect();
        days.sort_unstable();
        days.dedup();
        // The row each entry is, by the entry's place in the file.
        let mut found: Vec<Option<RecordedEntry>> = vec![None; entries.len()];
        for day in days {
            let mut stmt = self.conn.prepare(
                "SELECT id, heading, notes, followed_by_rule, gap_after, rank FROM sessions \
                 WHERE project_id = ?1 AND COALESCE(day, substr(started_at, 1, 10)) = ?2 AND notes IS NOT NULL ORDER BY id",
            )?;
            let rows: Vec<RecordedEntry> = stmt
                .query_map(params![project_id, day], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            let wanted: Vec<usize> = (0..entries.len()).filter(|&i| entries[i].date == day).collect();

            // Closest first: the same heading over the same text, then the
            // same text under a heading edited in the file, then the same
            // heading over edited text, and last the heading an earlier
            // reader spelt without its date.
            let heading = |h: &Option<String>| written_heading(h.as_deref(), day).to_string();
            let body = |b: Option<&str>| b.map(|b| lf(b).trim().to_string()).unwrap_or_default();
            let criteria: [Criterion; 4] = [
                &|r, e| heading(&r.1) == heading(&e.heading) && body(r.2.as_deref()) == body(Some(&e.body)),
                &|r, e| body(r.2.as_deref()) == body(Some(&e.body)),
                &|r, e| heading(&r.1) == heading(&e.heading),
                &|r, e| heading_sans_date(r.1.as_deref()) == heading_sans_date(e.heading.as_deref()),
            ];
            let mut taken = vec![false; rows.len()];
            for criterion in criteria {
                for &i in &wanted {
                    if found[i].is_some() {
                        continue;
                    }
                    if let Some(j) = (0..rows.len()).find(|&j| !taken[j] && criterion(&rows[j], &entries[i])) {
                        taken[j] = true;
                        found[i] = Some(rows[j].clone());
                    }
                }
            }
        }

        // Whether the file is the whole diary: every sitting the record
        // keeps an entry for is named in it. Only then does it speak for the
        // diary's shape - the order of the entries and what separates them.
        // A file that names some of them - one an older `--diary` appended
        // to, one that was handed a single entry to take in - places each
        // entry among the entries it holds, not among the record's, and
        // reading its order as the diary's moved every sitting it did not
        // name above every one it did.
        let recorded: i64 = self
            .conn
            .query_row("SELECT count(*) FROM sessions WHERE project_id = ?1 AND notes IS NOT NULL", [project_id], |r| {
                r.get(0)
            })?;
        let whole = found.iter().filter(|f| f.is_some()).count() as i64 == recorded;
        let newest = self
            .conn
            .query_row(
                "SELECT MIN(COALESCE(rank, 0)) FROM sessions WHERE project_id = ?1 AND notes IS NOT NULL",
                [project_id],
                |r| r.get::<_, Option<i64>>(0),
            )?
            .unwrap_or(0);

        let (mut added, mut updated) = (0, 0);
        // The rank of the entry above, in a file that is not the whole
        // diary: an entry it brings in goes right after it.
        let mut above: Option<i64> = None;
        for (entry, held) in entries.iter().zip(found) {
            let notes = (!entry.body.trim().is_empty()).then(|| lf(&entry.body).into_owned());
            let (rule, gap) = (entry.followed_by_rule, entry.gap_after as i64);
            let Some((id, held_heading, was, held_rule, held_gap, held_rank)) = held else {
                let rank = match whole {
                    true => entry.rank as i64,
                    false => above.unwrap_or(newest - 1),
                };
                self.conn.execute(
                    "INSERT INTO sessions (project_id, started_at, ended_at, day, heading, notes, followed_by_rule, gap_after, rank) \
                     VALUES (?1, ?2, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        project_id,
                        format!("{}T00:00:00Z", entry.date),
                        entry.date,
                        entry.heading,
                        notes,
                        rule,
                        gap,
                        rank
                    ],
                )?;
                above = Some(rank);
                added += 1;
                continue;
            };
            // The shape is the file's only when the file is the diary.
            let (rule, gap, rank) = match whole {
                true => (Some(rule), Some(gap), Some(entry.rank as i64)),
                false => (held_rule, held_gap, held_rank),
            };
            above = rank.or(above);
            if held_heading == entry.heading && was == notes && held_rule == rule && held_gap == gap && held_rank == rank {
                continue;
            }
            self.conn.execute(
                "UPDATE sessions SET day = ?2, heading = ?3, notes = ?4, followed_by_rule = ?5, gap_after = ?6, rank = ?7 WHERE id = ?1",
                params![id, entry.date, entry.heading, notes, rule, gap, rank],
            )?;
            updated += 1;
        }
        Ok((added, updated))
    }

    /// Leaves a session's diary entry in the record, where an export of the
    /// diary reads it.
    ///
    /// Until this, `end` could only append the entry to a file - and once a
    /// hub is written from the record, that file is generated, so the
    /// entry went into a file the next export would rewrite without it.
    /// The entry takes the newest rank, and the rule and spacing the diary
    /// already uses between its entries.
    pub fn write_session_diary(&self, session_id: i64, project_id: i64, day: &str, heading: Option<&str>, notes: &str) -> Result<()> {
        let notes = lf(notes);
        // The separator is the one the diary writes between two entries,
        // read off its newest entry - unless that entry is also its last,
        // which has nothing after it: its gap is the end of the file, and
        // copying it glued the new entry to the old one with no blank line.
        let entries = self.diary_entries(project_id)?;
        let (rule, gap) = match entries.as_slice() {
            [newest, _, ..] => (newest.followed_by_rule, newest.gap_after as i64),
            _ => (false, 1),
        };
        let rank = entries.iter().map(|e| e.rank as i64).min().map(|r| r - 1).unwrap_or(0);
        self.conn.execute(
            "UPDATE sessions SET day = ?2, heading = ?3, notes = ?4, followed_by_rule = ?5, gap_after = ?6, rank = ?7 WHERE id = ?1",
            params![session_id, day, heading, notes, rule, gap, rank],
        )?;
        Ok(())
    }

    /// Puts a line at the top of a README's state block.
    ///
    /// The block is the owner's summary of where things stand, newest
    /// first, and a hub written from the record had no way to grow it: the
    /// lines came in with an import and never after. Now a sitting that
    /// shifts the state says so with one line, the way the ritual always
    /// asked, and the export writes it where the hub keeps them.
    ///
    /// Written under the sitting that is open, as an event is: the line is
    /// what that sitting says about where the work stands, and its diary
    /// reads it from there.
    ///
    /// A README whose list has never been taken in - its lines stand in the
    /// prose of the block and nowhere else - has it taken in first. The
    /// block is written from the record as soon as the record holds one
    /// line of it, so the first line recorded used to stand in the place of
    /// every line before it.
    pub fn add_state_line(&self, project_id: i64, stamp: &str, body: &str) -> Result<()> {
        if self.state_lines(project_id)?.is_empty()
            && let Some(block) = self
                .hub_prose(project_id, "README.md")?
                .iter()
                .find(|run| crate::export::holds_state(run) && crate::export::lists_state(&run.body))
        {
            let text = format!(
                "{}

{}",
                block.heading.as_deref().unwrap_or_default(),
                block.body
            );
            self.set_state_lines(project_id, &crate::hub::parse_state(&text))?;
        }
        let session = self.open_session(project_id)?.map(|s| s.id);
        let gap: i64 = self
            .conn
            .query_row("SELECT gap_after FROM state_lines WHERE project_id = ?1 AND position = 0", [project_id], |r| {
                r.get(0)
            })
            .unwrap_or(0);
        // Shifted from the bottom up: the column is unique per position,
        // and moving the top line first would land on the one below it.
        self.conn
            .execute("UPDATE state_lines SET position = -position - 1 WHERE project_id = ?1", [project_id])?;
        self.conn
            .execute("UPDATE state_lines SET position = -position WHERE project_id = ?1", [project_id])?;
        self.conn.execute(
            "INSERT INTO state_lines (project_id, position, stamp, body, gap_after, session_id) VALUES (?1, 0, ?2, ?3, ?4, ?5)",
            params![project_id, stamp, body, gap, session],
        )?;
        self.state_block_changed(project_id)
    }

    /// Dates the state block of a README now.
    ///
    /// Its lines are the record's, so a line written, corrected or struck
    /// changes what the block says while the prose around it stays as it
    /// was - and the day of the piece is the day of what it says.
    pub(super) fn state_block_changed(&self, project_id: i64) -> Result<()> {
        const README: &str = "README.md";
        if let Some(block) = self.hub_prose(project_id, README)?.iter().find(|run| crate::export::holds_state(run)) {
            self.conn.execute(
                "UPDATE hub_prose SET updated_at = ?4 WHERE project_id = ?1 AND file = ?2 AND position = ?3",
                params![project_id, README, block.position as i64, now()],
            )?;
        }
        Ok(())
    }

    /// The state lines written in one sitting, in the order they were written.
    pub fn session_state_lines(&self, session_id: i64) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT body FROM state_lines WHERE session_id = ?1 ORDER BY position DESC")?;
        let rows = stmt.query_map([session_id], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every diary entry the record holds for a project, newest first.
    ///
    /// A day holds several entries - a hub writes `2026-09-03 (вечер)` and
    /// `2026-09-03 (ночь, позже)` on the same date - and they are all
    /// stamped with that day's midnight, so the day cannot order them. The
    /// row id can: entries were read from the file top-down, so ascending
    /// id within a day is the order they were written in. Descending would
    /// reverse every busy day, which is what the first live run did.
    pub fn diary_entries(&self, project_id: i64) -> Result<Vec<crate::hub::DiaryEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT COALESCE(day, substr(started_at, 1, 10)), heading, notes, followed_by_rule, gap_after, rank FROM sessions \
             WHERE project_id = ?1 AND notes IS NOT NULL \
             ORDER BY COALESCE(rank, 0) ASC, started_at DESC, id ASC",
        )?;
        let rows = stmt.query_map([project_id], |r| {
            Ok(crate::hub::DiaryEntry {
                date: r.get(0)?,
                heading: r.get(1)?,
                body: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                followed_by_rule: r.get::<_, Option<bool>>(3)?.unwrap_or(false),
                gap_after: r.get::<_, Option<i64>>(4)?.unwrap_or(1) as usize,
                rank: r.get::<_, Option<i64>>(5)?.unwrap_or(0) as usize,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
