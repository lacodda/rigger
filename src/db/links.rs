//! Links between projects, and the principles their events stand on.

use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::{Change, Db, now};

/// What `link` is asked to record.
///
/// A struct rather than seven arguments: the two projects and their two
/// versions are the same two types in the same order, and a call that
/// swapped a pair of them would compile.
pub struct NewLink<'a> {
    pub kind: crate::link::Kind,
    pub from_project: i64,
    pub from_version: Option<&'a str>,
    pub to_project: i64,
    pub to_version: Option<&'a str>,
    pub note: Option<&'a str>,
}

/// An event standing on a named principle, with the project it came from.
#[derive(Debug, Clone, Serialize)]
pub struct PrincipleEvent {
    pub project: String,
    pub kind: String,
    pub at: String,
    pub body: String,
    /// The version it was recorded against, when it was recorded against one.
    pub version: Option<String>,
}

/// The versions a link was anchored to, as the record spells them.
pub struct Anchored {
    pub from: Option<String>,
    pub to: Option<String>,
}

/// A link as its row comes back, with the ids the distance is counted from.
struct LinkRow {
    link: crate::link::Link,
    near_project: i64,
    near_version: Option<i64>,
    far_project: i64,
    far_version: Option<i64>,
}

/// One end of a link, read out of three columns of a joined row.
fn end_from(row: &rusqlite::Row, project: usize, version: usize, shipped: usize) -> rusqlite::Result<crate::link::End> {
    let version: Option<String> = row.get(version)?;
    Ok(crate::link::End {
        project: row.get(project)?,
        // The flag is only meaningful when a version is anchored: SQLite
        // answers `shipped_at IS NOT NULL` with a false for a row that the
        // outer join did not find, and a false there reads as "not shipped
        // yet" rather than "there is nothing here".
        shipped: version.as_ref().map(|_| row.get(shipped)).transpose()?,
        version,
    })
}

/// The areas of a tie as `group_concat` gives them, sorted: an area holds
/// no comma (the schema says so), so the comma is a safe seam.
fn areas_from(joined: Option<String>) -> Vec<String> {
    let mut areas: Vec<String> = joined.map(|j| j.split(',').map(str::to_string).collect()).unwrap_or_default();
    areas.sort();
    areas
}

impl Db {
    /// Ties two projects together, optionally anchoring a version on each
    /// side.
    ///
    /// Recording the same link twice is not an error: the unique index says
    /// a link exists once, and a session that states a tie it already stated
    /// should be told nothing happened rather than made to check first. The
    /// same holds for the tie written from its other end: it is kept one way
    /// round (see migration 38), so a donor is the consumer it mirrors and a
    /// pair in the other order is the pair.
    pub fn add_link(&self, link: &NewLink<'_>) -> Result<(i64, Change, Anchored)> {
        let from_version = self.version_id(link.from_project, link.from_version)?;
        let to_version = self.version_id(link.to_project, link.to_version)?;
        // What was anchored, as the record spells it. A version is matched
        // by value, so the words typed are not always the words recorded,
        // and a confirmation that echoed the typing would hide exactly the
        // disagreement between hubs that the matching exists to absorb.
        let anchored = Anchored {
            from: self.version_name(from_version)?,
            to: self.version_name(to_version)?,
        };
        // Kept one way round: a donor as the consumer it mirrors, a pair with
        // the lower id first. The table refuses any other shape.
        let (kind, from_project, from_version, to_project, to_version) = match link.kind {
            crate::link::Kind::Donor => (crate::link::Kind::Consumer, link.to_project, to_version, link.from_project, from_version),
            crate::link::Kind::Pair if link.from_project > link.to_project => {
                (crate::link::Kind::Pair, link.to_project, to_version, link.from_project, from_version)
            }
            kind => (kind, link.from_project, from_version, link.to_project, to_version),
        };
        let seen: Option<i64> = self
            .conn
            .query_row(
                "SELECT id FROM links WHERE kind = ?1 AND from_project = ?2 AND COALESCE(from_version, -1) = COALESCE(?3, -1) \
                 AND to_project = ?4 AND COALESCE(to_version, -1) = COALESCE(?5, -1)",
                params![kind.as_str(), from_project, from_version, to_project, to_version],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = seen {
            // A note added to a link that was recorded bare is the one
            // thing worth changing in place: the tie is the same tie, and
            // refusing the sentence would send it to a second row.
            if link.note.is_some() {
                self.conn
                    .execute("UPDATE links SET note = ?1 WHERE id = ?2 AND note IS NULL", params![link.note, id])?;
            }
            return Ok((id, Change::Unchanged, anchored));
        }
        self.conn.execute(
            "INSERT INTO links (kind, from_project, from_version, to_project, to_version, note, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![kind.as_str(), from_project, from_version, to_project, to_version, link.note, now()],
        )?;
        Ok((self.conn.last_insert_rowid(), Change::Added, anchored))
    }

    /// Removes a link by its id, saying whether there was one.
    pub fn remove_link(&self, id: i64) -> Result<bool> {
        Ok(self.conn.execute("DELETE FROM links WHERE id = ?1", [id])? > 0)
    }

    /// Every link one project has, read from that project's side.
    ///
    /// The row is written once and matched from either column, so a pair
    /// recorded by the neighbour reads here the same way round as one
    /// recorded here. A directed kind is turned about when it is found in
    /// the far column: what the other end recorded as a consumer is a donor
    /// seen from this side.
    pub fn links_of(&self, project_id: i64) -> Result<Vec<crate::link::Link>> {
        // A consumer's own end is `from` (see migration 38), and a version
        // anchored there that is not out yet is a reading still to come.
        let sql = "
            SELECT l.id, l.kind, l.note,
                   np.name, nv.name, nv.shipped_at IS NOT NULL,
                   fp.name, fv.name, fv.shipped_at IS NOT NULL,
                   l.from_project = ?1,
                   l.waits = 1 OR (l.kind = 'consumer' AND cv.id IS NOT NULL AND cv.shipped_at IS NULL),
                   (SELECT group_concat(r.area, ',') FROM link_reads r WHERE r.link_id = l.id)
              FROM links l
              JOIN projects np ON np.id = CASE WHEN l.from_project = ?1 THEN l.from_project ELSE l.to_project END
              JOIN projects fp ON fp.id = CASE WHEN l.from_project = ?1 THEN l.to_project ELSE l.from_project END
         LEFT JOIN versions nv ON nv.id = CASE WHEN l.from_project = ?1 THEN l.from_version ELSE l.to_version END
         LEFT JOIN versions fv ON fv.id = CASE WHEN l.from_project = ?1 THEN l.to_version ELSE l.from_version END
         LEFT JOIN versions cv ON cv.id = l.from_version
             WHERE l.from_project = ?1 OR l.to_project = ?1
          ORDER BY l.kind, fp.name, l.id";
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map([project_id], |row| {
            let kind: String = row.get(1)?;
            let near_side: bool = row.get(9)?;
            let kind = crate::link::Kind::parse(&kind).unwrap_or(crate::link::Kind::Pair);
            Ok(crate::link::Link {
                id: row.get(0)?,
                kind: if near_side { kind } else { kind.flipped() },
                note: row.get(2)?,
                near: end_from(row, 3, 4, 5)?,
                far: end_from(row, 6, 7, 8)?,
                waits: row.get(10)?,
                reads: areas_from(row.get(11)?),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Says what the consumer of a tie reads of its supplier, whole: the areas
    /// it reads, none for all of it, and whether that reading is still to
    /// come with no version of the consumer named for it.
    ///
    /// The areas are what `link::area` made of what was typed. A pair reads
    /// nothing, and a reading a version is anchored for waits for that
    /// version, so neither can be said to wait; the schema refuses both, and
    /// this says why in words first.
    pub fn set_link_reads(&self, id: i64, areas: &[String], waits: bool) -> Result<crate::link::Link> {
        let found: Option<(String, i64, Option<String>, i64)> = self
            .conn
            .query_row(
                "SELECT l.kind, l.from_project, v.name, l.to_project FROM links l LEFT JOIN versions v ON v.id = l.from_version WHERE l.id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((kind, consumer, anchored, supplier)) = found else {
            bail!("the record has no link [{id}]; `rigger link list` prints the ids");
        };
        let name = |project: i64| -> Result<String> { Ok(self.conn.query_row("SELECT name FROM projects WHERE id = ?1", [project], |r| r.get(0))?) };
        if kind != "consumer" {
            bail!(
                "[{id}] is a pair: {} and {} are two halves of one capability, and neither reads the other; what a project reads is said of a consumer",
                name(consumer)?,
                name(supplier)?
            );
        }
        if waits && let Some(version) = anchored {
            bail!(
                "[{id}] is anchored at {} {version}: its reading comes with that version and waits until it is out, so there is nothing more to say",
                name(consumer)?
            );
        }
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM link_reads WHERE link_id = ?1", [id])?;
        for area in areas {
            tx.execute("INSERT OR IGNORE INTO link_reads (link_id, area) VALUES (?1, ?2)", params![id, area])?;
        }
        tx.execute("UPDATE links SET waits = ?1 WHERE id = ?2", params![waits, id])?;
        tx.commit()?;
        self.links_of(consumer)?
            .into_iter()
            .find(|l| l.id == id)
            .ok_or_else(|| anyhow::anyhow!("link [{id}] went missing while it was written"))
    }

    /// Every link of the record between two projects in the work, each read
    /// from the side it is kept from, with the distance each end has
    /// travelled past its anchor. A pair with a retired half has parted for
    /// good, and saying so every week would be a warning nobody can act on.
    ///
    /// The distance is what tells a pair being built from a pair forgotten:
    /// an anchored version that is still to come, with three shipped
    /// versions past it, is an end that moved on without its other half.
    pub fn pairs(&self) -> Result<Vec<crate::link::Pair>> {
        let sql = "
            SELECT l.id, l.kind, l.note,
                   fp.name, fv.name, fv.shipped_at IS NOT NULL,
                   tp.name, tv.name, tv.shipped_at IS NOT NULL,
                   l.from_project, l.to_project, fv.id, tv.id
              FROM links l
              JOIN projects fp ON fp.id = l.from_project
              JOIN projects tp ON tp.id = l.to_project
         LEFT JOIN versions fv ON fv.id = l.from_version
         LEFT JOIN versions tv ON tv.id = l.to_version
             WHERE fp.retired_at IS NULL AND tp.retired_at IS NULL
          ORDER BY l.id";
        let mut stmt = self.conn.prepare(sql)?;
        let rows: Vec<LinkRow> = stmt
            .query_map([], |row| {
                let kind: String = row.get(1)?;
                Ok(LinkRow {
                    link: crate::link::Link {
                        id: row.get(0)?,
                        kind: crate::link::Kind::parse(&kind).unwrap_or(crate::link::Kind::Pair),
                        note: row.get(2)?,
                        near: end_from(row, 3, 4, 5)?,
                        far: end_from(row, 6, 7, 8)?,
                        // Only pairs drift, and a pair reads nothing.
                        reads: Vec::new(),
                        waits: false,
                    },
                    near_project: row.get(9)?,
                    near_version: row.get(11)?,
                    far_project: row.get(10)?,
                    far_version: row.get(12)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        // The distance is counted after the rows are read rather than in
        // the closure: `shipped_past` prepares a statement of its own, and
        // a connection cannot be borrowed again while one is being stepped.
        let mut out = Vec::new();
        for row in rows {
            out.push(crate::link::Pair {
                near_ahead: self.shipped_past(row.near_project, row.near_version)?,
                far_ahead: self.shipped_past(row.far_project, row.far_version)?,
                link: row.link,
            });
        }
        Ok(out)
    }

    /// The principles a profile has used, each with how often.
    ///
    /// The vocabulary is the set of names already written down rather than
    /// a list someone keeps: a principle has no properties beyond its name,
    /// and a list to maintain is a list that goes stale.
    pub fn principles(&self) -> Result<Vec<(String, u64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT principle, COUNT(*) FROM events WHERE principle IS NOT NULL \
             GROUP BY principle ORDER BY COUNT(*) DESC, principle",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?.unsigned_abs())))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Names a principle on the most recent event of a project, which is
    /// the one just recorded.
    ///
    /// Written as a second statement rather than a parameter of
    /// `record_event` because an event that was already there gets no
    /// second principle: a re-imported hub would otherwise relabel a
    /// decision made months ago with whatever the current session believes.
    pub fn name_principle(&self, event_id: i64, principle: &str) -> Result<()> {
        self.conn
            .execute("UPDATE events SET principle = ?1 WHERE id = ?2", params![principle, event_id])?;
        Ok(())
    }

    /// Every event standing on one principle, across every project.
    ///
    /// Ordered oldest first: a principle is read as the story of how it
    /// came to be believed, and a story is read forwards.
    pub fn on_principle(&self, principle: &str) -> Result<Vec<PrincipleEvent>> {
        let mut stmt = self.conn.prepare(
            "SELECT p.name, e.kind, e.created_at, e.body, v.name \
               FROM events e \
               JOIN projects p ON p.id = e.project_id \
          LEFT JOIN versions v ON v.id = e.version_id \
              WHERE e.principle = ?1 COLLATE NOCASE \
           ORDER BY e.created_at, e.id",
        )?;
        let rows = stmt.query_map([principle], |r| {
            Ok(PrincipleEvent {
                project: r.get(0)?,
                kind: r.get(1)?,
                at: r.get(2)?,
                body: r.get(3)?,
                version: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}
