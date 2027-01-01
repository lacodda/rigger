//! What went out: when a version shipped, who said so, and how far it got.

use anyhow::{Result, bail};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use super::{Change, Db, version_order};

/// A version the plan calls shipped and no tag has confirmed.
#[derive(Debug, Clone, Serialize)]
pub struct Untagged {
    pub version: String,
    /// The first tag after it.
    pub next_tag: Option<String>,
}

/// An early build of a version still being built: `v2.0.0-alpha.1`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EarlyBuild {
    pub version: String,
    /// The day it went out.
    pub shipped_at: String,
}

/// Whether a version went out by itself, as against in another's release: a tag
/// says so, or an engine that took it further than a tag. A tag the engine
/// spoke of and `sync` has never seen was taken back, or never left.
pub(super) const OWN_RELEASE: &str = "(shipped_source IS 'tag' OR COALESCE(delivery, 'tag-only') <> 'tag-only')";

/// A shipped version and how far it got past its tag.
#[derive(Debug, Clone, Serialize)]
pub struct Delivered {
    #[serde(skip)]
    pub id: i64,
    pub version: String,
    /// What it is called in its repository, and on GitHub.
    #[serde(skip)]
    pub tag: String,
    /// `None` when nobody has looked: no engine reported it and `sync` has
    /// not read GitHub for it.
    pub delivery: Option<crate::delivery::Delivery>,
    pub registries: Option<String>,
    /// `engine` or `github`: who said so.
    pub by: Option<String>,
    pub shipped_at: Option<String>,
    /// When the release engine said it was installed for the owner.
    pub installed_at: Option<String>,
    /// When the release engine said it was deployed.
    pub deployed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct VersionFacts {
    pub name: String,
    pub title: Option<String>,
    pub status: String,
    pub shipped_at: Option<String>,
    /// The moment the tag was made, where one is known. Several versions of
    /// this line ship on one day, so the day cannot bound their work.
    pub shipped_ts: Option<String>,
}

/// A version row as `mark_shipped` needs to see it: what the record
/// currently holds, before a tag overrules it.
struct VersionRow {
    id: i64,
    status: String,
    shipped_at: Option<String>,
    shipped_ts: Option<String>,
    source: Option<String>,
}

/// Words that lead to a version, as they stand after its numbers without a
/// hyphen: Python's `6.1rc1`, `3.2.0.dev0`, `3.9.0b2`.
const LEADS: [&str; 9] = ["alpha", "beta", "preview", "pre", "rc", "dev", "a", "b", "c"];

/// Whether a name is that of an early build: a version's numbers with a
/// hyphen and a word after them, as `v2.0.0-alpha.1` and `v1.0.0-rc1`, or with
/// one of the words that say so by themselves. A letter alone is a release of
/// its own: `v3.8a` came after `v3.8`.
///
/// `version_order` reads the numbers alone, and by them an early build is the
/// version it leads to. So whatever takes a tag for a version asks this first.
pub fn is_early(name: &str) -> bool {
    let after = name.trim_start_matches(['v', 'V']).trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    if after.len() == name.len() {
        return false;
    }
    if let Some(word) = after.strip_prefix('-') {
        return !word.is_empty();
    }
    let after = after.trim_start_matches('_').to_ascii_lowercase();
    LEADS.iter().any(|word| {
        let counted = after.strip_prefix(word).map(|rest| rest.trim_start_matches(['-', '.', '_']));
        counted.is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()) || (rest.is_empty() && word.len() > 1))
    })
}

/// The version an early build leads to.
pub fn leads_to(early: &str) -> &str {
    let word = early
        .trim_start_matches(['v', 'V'])
        .trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    early[..early.len() - word.len()].trim_end_matches('.')
}

/// An early build ships no version, whoever says it went out.
fn refuse_early(version: &str) -> Result<()> {
    if is_early(version) {
        bail!("{version} is an early build, not a version: {} is what it leads to", leads_to(version));
    }
    Ok(())
}

/// The numbers of a version somebody named, to find it by. The name of an early
/// build is refused: by its numbers alone, striking `v2.0.0-alpha.1` struck the
/// milestone.
pub fn named_order(name: &str) -> Result<(u32, u32, u32)> {
    refuse_early(name)?;
    Ok(version_order(name))
}

impl Db {
    /// The version by that name, with the release before it.
    ///
    /// "Before it" is by number, not by date: two versions often ship on one
    /// day, and the plan's order is what "the work that led here" means.
    pub fn version_and_predecessor(&self, project_id: i64, name: &str) -> Result<Option<(VersionFacts, Option<VersionFacts>)>> {
        let mut all = self.version_facts(project_id)?;
        all.sort_by_key(|v| version_order(&v.name));

        let wanted = named_order(name)?;
        let at = all.iter().position(|v| version_order(&v.name) == wanted);
        let Some(at) = at else { return Ok(None) };

        // The previous *shipped* release, not merely the previous row: a
        // planned version in between never bounded any work.
        let before = all[..at].iter().rev().find(|v| v.shipped_at.is_some()).cloned();
        Ok(Some((all[at].clone(), before)))
    }

    /// The newest version the record says shipped, with its date.
    ///
    /// Ordered by the version number, not by the row: a hub lists its
    /// changelog newest-first, so the highest row id belongs to the *oldest*
    /// entry, and several versions often share one shipping date. Sorting by
    /// date and id answered "v0.1.0" for a project that had reached v0.10.0.
    pub fn last_shipped_version(&self, project_id: i64) -> Result<Option<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT name, shipped_at FROM versions WHERE project_id = ?1 AND shipped_at IS NOT NULL")?;
        let rows = stmt.query_map([project_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut shipped: Vec<(String, String)> = rows.collect::<rusqlite::Result<_>>()?;
        // The date breaks ties the other way round: a version numbered lower
        // but shipped later is genuinely the more recent release.
        shipped.sort_by(|a, b| version_order(&a.0).cmp(&version_order(&b.0)).then(a.1.cmp(&b.1)));
        Ok(shipped.pop())
    }

    /// Records that a version shipped, because a tag proves it.
    ///
    /// A tag outranks the plan: the status is set whatever the plan said,
    /// and the date comes from the tag's commit rather than from prose.
    /// A version the plan never mentioned is added - the release happened
    /// whether or not anyone wrote it down - and reported as `Added` so the
    /// caller can say so.
    ///
    /// `tag` is what the release is called in the repository, kept where the
    /// version is called something else here.
    pub fn mark_shipped(&self, project_id: i64, version: &str, tag: &str, date: &str, moment: &str) -> Result<Change> {
        let change = self.close_by_tag(project_id, version, date, moment)?;
        if let Some(row) = self.version_id(project_id, Some(version))? {
            self.name_the_tag(row, tag)?;
        }
        Ok(change)
    }

    /// Keeps what a release is called in its repository.
    pub fn name_the_tag(&self, version_id: i64, tag: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE versions SET tag = NULLIF(?2, name) WHERE id = ?1 AND tag IS NOT NULLIF(?2, name)",
            params![version_id, tag],
        )?;
        Ok(())
    }

    fn close_by_tag(&self, project_id: i64, version: &str, date: &str, moment: &str) -> Result<Change> {
        refuse_early(version)?;
        // Matched by number, not by text: hubs spell one version several
        // ways (`v1.9` for the stage, `v1.9.0` for the release), and a tag
        // must land on the row that already exists rather than beside it.
        let existing: Option<VersionRow> = self
            .conn
            .query_row(
                "SELECT id, status, shipped_at, shipped_ts, shipped_source FROM versions WHERE project_id = ?1 AND name = ?2",
                params![project_id, version],
                |r| {
                    Ok(VersionRow {
                        id: r.get(0)?,
                        status: r.get(1)?,
                        shipped_at: r.get(2)?,
                        shipped_ts: r.get(3)?,
                        source: r.get(4)?,
                    })
                },
            )
            .optional()?
            .or(self.version_by_number(project_id, version)?);

        match existing {
            Some(VersionRow {
                id,
                status,
                shipped_at,
                shipped_ts,
                source,
            }) => {
                // The moment is part of "unchanged": a version recorded
                // before rigger kept the moment has the right day and no
                // way to be told apart from its same-day neighbours.
                if status == "shipped" && shipped_ts.as_deref() == Some(moment) && source.as_deref() == Some("tag") {
                    // The same release under another day is a day that was
                    // worked out otherwise once: put right, and not news.
                    if shipped_at.as_deref() != Some(date) {
                        self.conn.execute("UPDATE versions SET shipped_at = ?1 WHERE id = ?2", params![date, id])?;
                    }
                    return Ok(Change::Unchanged);
                }
                self.conn.execute(
                    "UPDATE versions SET status = 'shipped', shipped_at = ?1, shipped_ts = ?2, shipped_source = 'tag', shipped_in = NULL WHERE id = ?3",
                    params![date, moment, id],
                )?;
                // A stage that just shipped leaves the plan, and the shape
                // it had there - its heading, depth and place among the
                // plan's stages - says nothing about where it stands in
                // the changelog. Cleared, it is written where the next
                // entry goes; kept, it sorted among the changelog's ranks
                // by a number from another file.
                if status != "shipped" {
                    self.conn.execute(
                        "UPDATE versions SET heading = NULL, heading_depth = NULL, rank = NULL, after_prose = NULL, gap_after = NULL WHERE id = ?1",
                        [id],
                    )?;
                }
                Ok(Change::Updated)
            }
            None => {
                self.conn.execute(
                    "INSERT INTO versions (project_id, name, status, shipped_at, shipped_ts, shipped_source) VALUES (?1, ?2, 'shipped', ?3, ?4, 'tag')",
                    params![project_id, version, date, moment],
                )?;
                Ok(Change::Added)
            }
        }
    }

    /// Records that a version shipped because the release engine says so.
    ///
    /// The engine's word closes a version the tag has not reached yet - the
    /// engine tags, publishes and reports in one run, and `sync` may not
    /// have read the tag. It does not move a version a tag already proved:
    /// the tag's day and moment stay, because `why` bounds a version's work
    /// by them and the engine's clock is the moment it finished, not the
    /// commit it tagged. When `sync` reads the tag later, the tag's facts
    /// replace these, as they replace anything written by hand.
    pub fn mark_released(&self, project_id: i64, version: &str, date: &str, moment: &str) -> Result<(String, Change)> {
        refuse_early(version)?;
        let existing: Option<(i64, String, String)> = self
            .conn
            .query_row(
                "SELECT id, name, status FROM versions WHERE project_id = ?1 AND name = ?2",
                params![project_id, version],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let existing = match existing {
            Some(found) => Some(found),
            None => match self.version_by_number(project_id, version)? {
                Some(row) => {
                    let name: String = self.conn.query_row("SELECT name FROM versions WHERE id = ?1", [row.id], |r| r.get(0))?;
                    Some((row.id, name, row.status))
                }
                None => None,
            },
        };
        match existing {
            Some((_, name, status)) if status == "shipped" => Ok((name, Change::Unchanged)),
            Some((id, name, _)) => {
                self.conn.execute(
                    "UPDATE versions SET status = 'shipped', shipped_at = ?1, shipped_ts = ?2, shipped_source = 'release',
                        heading = NULL, heading_depth = NULL, rank = NULL, after_prose = NULL, gap_after = NULL
                     WHERE id = ?3",
                    params![date, moment, id],
                )?;
                Ok((name, Change::Updated))
            }
            None => {
                self.conn.execute(
                    "INSERT INTO versions (project_id, name, status, shipped_at, shipped_ts, shipped_source) VALUES (?1, ?2, 'shipped', ?3, ?4, 'release')",
                    params![project_id, version, date, moment],
                )?;
                Ok((version.to_string(), Change::Added))
            }
        }
    }

    /// Records that an early build went out. The version it leads to stays
    /// where the plan has it.
    ///
    /// `source` is `tag` or `release`, and the tag outranks the engine as it
    /// does for a version: its day and moment are the commit's.
    pub fn mark_early(&self, project_id: i64, name: &str, date: &str, moment: &str, source: &str) -> Result<Change> {
        if !is_early(name) {
            bail!("{name} is not an early build; it is a version");
        }
        let had: Option<(String, String)> = self
            .conn
            .query_row(
                "SELECT shipped_ts, source FROM early_builds WHERE project_id = ?1 AND name = ?2",
                params![project_id, name],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        match had {
            None => {
                self.conn.execute(
                    "INSERT INTO early_builds (project_id, name, shipped_at, shipped_ts, source) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![project_id, name, date, moment, source],
                )?;
                Ok(Change::Added)
            }
            Some((had_moment, had_source)) if had_moment == moment && had_source == source => {
                self.conn.execute(
                    "UPDATE early_builds SET shipped_at = ?3 WHERE project_id = ?1 AND name = ?2 AND shipped_at <> ?3",
                    params![project_id, name, date],
                )?;
                Ok(Change::Unchanged)
            }
            Some((_, had_source)) if had_source == "tag" && source != "tag" => Ok(Change::Unchanged),
            Some(_) => {
                self.conn.execute(
                    "UPDATE early_builds SET shipped_at = ?3, shipped_ts = ?4, source = ?5 WHERE project_id = ?1 AND name = ?2",
                    params![project_id, name, date, moment, source],
                )?;
                Ok(Change::Updated)
            }
        }
    }

    /// Takes back the versions an early build closed, and names them.
    ///
    /// A rigger older than v0.55 read `v2.0.0-alpha.1` as v2.0.0. One is easily
    /// still at work after an update: a server a session started keeps the
    /// program it was started from for as long as the session lives, and its
    /// next reading of the repository closes the milestone again.
    ///
    /// Such a version has no tag of its own among `tags`, and the moment it is
    /// said to have shipped is that of an early build of it. The heading and
    /// the place its closing took from it are not in the record any more: it
    /// goes back where its number stands. One the plan never had was made by
    /// that reading, and there is nothing in it to go back to.
    pub fn reopen_closed_by_early(&self, project_id: i64, tags: &[&str]) -> Result<Vec<String>> {
        let closed: Vec<(i64, String, bool)> = {
            let mut stmt = self.conn.prepare(
                "SELECT v.id, v.name,
                        v.title IS NULL AND v.notes IS NULL AND v.promise IS NULL
                        AND NOT EXISTS (SELECT 1 FROM tasks t WHERE t.version_id = v.id)
                        AND NOT EXISTS (SELECT 1 FROM conditions c WHERE c.version_id = v.id),
                        e.name
                 FROM versions v JOIN early_builds e ON e.project_id = v.project_id AND e.shipped_ts = v.shipped_ts
                 WHERE v.project_id = ?1 AND v.status = 'shipped' AND v.shipped_source = 'tag' AND v.shipped_in IS NULL
                 ORDER BY v.id",
            )?;
            let rows = stmt.query_map([project_id], |r| Ok((r.get(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get::<_, String>(3)?)))?;
            let mut closed: Vec<(i64, String, bool)> = Vec::new();
            for row in rows {
                let (id, name, hollow, early) = row?;
                let order = version_order(&name);
                if version_order(&early) == order && !tags.iter().any(|tag| version_order(tag) == order) && !closed.iter().any(|(had, ..)| *had == id) {
                    closed.push((id, name, hollow));
                }
            }
            closed
        };
        for (id, _, hollow) in &closed {
            let sql = match hollow {
                true => "DELETE FROM versions WHERE id = ?1",
                false => {
                    "UPDATE versions SET status = 'planned', shipped_at = NULL, shipped_ts = NULL, shipped_source = NULL, tag = NULL,
                            delivery = NULL, registries = NULL, delivered_by = NULL, installed_at = NULL, deployed_at = NULL, went_out_at = NULL
                     WHERE id = ?1"
                }
            };
            self.conn.execute(sql, [id])?;
        }
        Ok(closed.into_iter().filter(|(_, _, hollow)| !hollow).map(|(_, name, _)| name).collect())
    }

    /// Every early build of a project, in the order they went out.
    pub fn early_builds(&self, project_id: i64) -> Result<Vec<EarlyBuild>> {
        let mut stmt = self
            .conn
            .prepare("SELECT name, shipped_at FROM early_builds WHERE project_id = ?1 ORDER BY shipped_ts, id")?;
        let rows = stmt.query_map([project_id], |r| {
            Ok(EarlyBuild {
                version: r.get(0)?,
                shipped_at: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The newest early build of a version that has not shipped. Once the
    /// version itself is out, what led to it is history.
    pub fn early_ahead(&self, project_id: i64) -> Result<Option<EarlyBuild>> {
        let out = self.last_shipped_version(project_id)?.map(|(name, _)| version_order(&name));
        let ahead = |build: &EarlyBuild| out.is_none_or(|out| version_order(&build.version) > out);
        Ok(self.early_builds(project_id)?.into_iter().rfind(ahead))
    }

    /// Records how far a shipped version got past its tag.
    ///
    /// What the engine said is not overwritten by what GitHub was seen to
    /// say: the engine is the thing that did it, and a look at GitHub is
    /// how the record learns when there was no engine. Returns whether the
    /// record changed, so `sync` reports a state once rather than on every
    /// run.
    ///
    /// `IS`, not `=`, against the columns: they start out NULL, and
    /// `NULL = 'engine'` is neither true nor false - it is NULL, its `NOT`
    /// is NULL too, and a WHERE that is NULL matches nothing. Written with
    /// `=` the first look at GitHub never landed.
    pub fn set_delivery(&self, version_id: i64, delivery: crate::delivery::Delivery, registries: &[String], by: &str) -> Result<Change> {
        let joined = (!registries.is_empty()).then(|| registries.join(", "));
        let changed = self.conn.execute(
            "UPDATE versions SET delivery = ?2, registries = COALESCE(?3, registries), delivered_by = ?4
             WHERE id = ?1
               AND NOT (?4 = 'github' AND delivered_by IS 'engine')
               AND (delivery IS NOT ?2 OR delivered_by IS NOT ?4 OR (?3 IS NOT NULL AND registries IS NOT ?3))",
            params![version_id, delivery.as_str(), joined, by],
        )?;
        Ok(if changed > 0 { Change::Updated } else { Change::Unchanged })
    }

    /// Says a shipped version was installed, deployed, or both. Only ever adds:
    /// a word about one says nothing about the other, and the first moment stays,
    /// so a release resumed and recorded again does not move it.
    pub fn set_past_publish(&self, version_id: i64, installed: bool, deployed: bool, moment: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE versions SET
                 installed_at = CASE WHEN ?2 THEN COALESCE(installed_at, ?4) ELSE installed_at END,
                 deployed_at = CASE WHEN ?3 THEN COALESCE(deployed_at, ?4) ELSE deployed_at END
             WHERE id = ?1",
            params![version_id, installed, deployed, moment],
        )?;
        Ok(())
    }

    /// The newest shipped version, with what is known of its delivery.
    pub fn latest_delivery(&self, project_id: i64) -> Result<Option<Delivered>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, delivery, registries, delivered_by, shipped_at, installed_at, deployed_at, COALESCE(tag, name) FROM versions
             WHERE project_id = ?1 AND status = 'shipped'",
        )?;
        let rows = stmt.query_map([project_id], |r| {
            Ok(Delivered {
                id: r.get(0)?,
                version: r.get(1)?,
                tag: r.get(8)?,
                delivery: r.get::<_, Option<String>>(2)?.as_deref().and_then(crate::delivery::Delivery::parse),
                registries: r.get(3)?,
                by: r.get(4)?,
                shipped_at: r.get(5)?,
                installed_at: r.get(6)?,
                deployed_at: r.get(7)?,
            })
        })?;
        let mut all: Vec<Delivered> = rows.collect::<rusqlite::Result<_>>()?;
        all.sort_by(|a, b| version_order(&a.version).cmp(&version_order(&b.version)).then(a.shipped_at.cmp(&b.shipped_at)));
        Ok(all.pop())
    }

    /// A version of this project whose number matches, however it is spelt.
    fn version_by_number(&self, project_id: i64, version: &str) -> Result<Option<VersionRow>> {
        let wanted = version_order(version);
        let mut stmt = self
            .conn
            .prepare("SELECT id, name, status, shipped_at, shipped_ts, shipped_source FROM versions WHERE project_id = ?1")?;
        let rows = stmt.query_map([project_id], |r| {
            Ok((
                r.get::<_, String>(1)?,
                VersionRow {
                    id: r.get(0)?,
                    status: r.get(2)?,
                    shipped_at: r.get(3)?,
                    shipped_ts: r.get(4)?,
                    source: r.get(5)?,
                },
            ))
        })?;
        for row in rows {
            let (name, version_row) = row?;
            if version_order(&name) == wanted {
                return Ok(Some(version_row));
            }
        }
        Ok(None)
    }

    /// Every version the record claims shipped, newest first.
    pub fn shipped_versions(&self, project_id: i64) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT name FROM versions WHERE project_id = ?1 AND status = 'shipped'")?;
        let rows = stmt.query_map([project_id], |r| r.get::<_, String>(0))?;
        let mut names: Vec<String> = rows.collect::<rusqlite::Result<_>>()?;
        names.sort_by_key(|n| std::cmp::Reverse(version_order(n)));
        Ok(names)
    }

    /// Versions the record calls shipped that no tag has confirmed.
    ///
    /// The date cannot answer this on its own: an imported hub carries dates
    /// written by hand, and they look exactly like a tag's. Only the
    /// provenance `sync` stamps separates a proven release from a claimed
    /// one. Read from the record rather than by walking history - `doctor`
    /// reports what the last `sync` found, and does not go looking itself.
    ///
    /// A version that went out in another is not one of them: the other's tag
    /// is its own. Each comes with the tag after it, the release it most likely
    /// went out in - unless it had one, which the engine that made it said.
    pub fn shipped_without_a_tag(&self, project_id: i64) -> Result<Vec<Untagged>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT name, shipped_source IS 'tag', {OWN_RELEASE} FROM versions
             WHERE project_id = ?1 AND status = 'shipped' AND shipped_in IS NULL"
        ))?;
        let rows = stmt.query_map([project_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        let mut shipped: Vec<(String, bool, bool)> = rows.collect::<rusqlite::Result<_>>()?;
        shipped.sort_by_key(|(name, ..)| std::cmp::Reverse(version_order(name)));
        let mut next_tag = None;
        let mut untagged = Vec::new();
        for (version, tagged, own_release) in shipped {
            match tagged {
                true => next_tag = Some(version),
                false => untagged.push(Untagged {
                    version,
                    next_tag: next_tag.clone().filter(|_| !own_release),
                }),
            }
        }
        Ok(untagged)
    }

    /// Where the plan and the tags look one step apart: a version closed
    /// without a tag sitting right beside a tag the plan never named.
    ///
    /// Either alone is ordinary - a tag not fetched yet, a release older
    /// than the plan. Side by side they are the shape of a plan that ran a
    /// step ahead of its tags: a stage v0.10.0 took the tag of the
    /// stage before it, and the record read both as true. Each pair comes
    /// back as (closed without a tag, tagged without a stage), neighbours in
    /// version order.
    pub fn one_step_apart(&self, project_id: i64) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT name, status, shipped_source, title IS NULL AND heading IS NULL FROM versions WHERE project_id = ?1 AND shipped_in IS NULL")?;
        let mut versions: Vec<(String, bool, bool)> = stmt
            .query_map([project_id], |r| {
                let name: String = r.get(0)?;
                let status: String = r.get(1)?;
                let source: Option<String> = r.get(2)?;
                let unnamed: bool = r.get(3)?;
                let tagged = source.as_deref() == Some("tag");
                // (name, closed without a tag, tagged without a stage)
                Ok((name, status == "shipped" && !tagged, tagged && unnamed))
            })?
            .collect::<rusqlite::Result<_>>()?;
        versions.sort_by_key(|(name, _, _)| version_order(name));
        let mut out = Vec::new();
        for pair in versions.windows(2) {
            let [(a, a_closed, a_unnamed), (b, b_closed, b_unnamed)] = pair else {
                continue;
            };
            if *a_closed && *b_unnamed {
                out.push((a.clone(), b.clone()));
            } else if *b_closed && *a_unnamed {
                out.push((b.clone(), a.clone()));
            }
        }
        Ok(out)
    }

    /// How many versions a project has shipped since a moment.
    pub fn versions_shipped_since(&self, project_id: i64, since: &str) -> Result<usize> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM versions WHERE project_id = ?1 AND shipped_at IS NOT NULL AND shipped_in IS NULL AND COALESCE(shipped_ts, shipped_at) > ?2",
            params![project_id, since],
            |r| r.get(0),
        )?;
        Ok(n as usize)
    }

    /// Versions that went out after a moment, the earliest first. What went out
    /// in its very second is not after it: a step is left when a release ends.
    pub fn out_after(&self, project_id: i64, at: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT name FROM versions WHERE project_id = ?1 AND shipped_ts > ?2")?;
        let rows = stmt.query_map(params![project_id, at], |r| r.get::<_, String>(0))?;
        let mut names: Vec<String> = rows.collect::<rusqlite::Result<_>>()?;
        names.sort_by_key(|n| version_order(n));
        Ok(names)
    }

    /// Versions whose tag landed in a sitting: from the second it began to
    /// the second it ended, both included.
    ///
    /// The first second is the sitting's. Moments are kept to the second, and
    /// a strict boundary lost what was made in the second a sitting opened -
    /// which `rigger go` makes a likely second, since it opens the sitting and
    /// starts the assistant at once.
    pub fn shipped_between(&self, project_id: i64, from: &str, until: &str) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT name FROM versions              WHERE project_id = ?1 AND shipped_ts IS NOT NULL AND shipped_ts >= ?2 AND shipped_ts <= ?3")?;
        let rows = stmt.query_map(params![project_id, from, until], |r| r.get::<_, String>(0))?;
        let mut names: Vec<String> = rows.collect::<rusqlite::Result<_>>()?;
        names.sort_by_key(|n| version_order(n));
        Ok(names)
    }

    /// The changes git recorded after a moment - all of them for `None` -
    /// oldest first, each with its moment and its subject line.
    pub fn changes_after(&self, project_id: i64, after: Option<&str>) -> Result<Vec<(String, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT created_at, body FROM events
             WHERE project_id = ?1 AND commit_hash IS NOT NULL AND created_at > ?2
             ORDER BY created_at, id",
        )?;
        let rows = stmt.query_map(params![project_id, after.unwrap_or("")], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        Ok(rows
            .collect::<rusqlite::Result<Vec<(String, String)>>>()?
            .into_iter()
            .map(|(at, body)| (at, body.lines().next().unwrap_or_default().trim().to_string()))
            .collect())
    }

    /// When the newest release was made: its tag's moment, or its day where
    /// the record knows no more than the day a changelog gave it.
    pub fn last_release_moment(&self, project_id: i64) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT MAX(COALESCE(shipped_ts, shipped_at)) FROM versions WHERE project_id = ?1 AND shipped_at IS NOT NULL",
                [project_id],
                |r| r.get(0),
            )
            .optional()?
            .flatten())
    }

    /// When the newest release got out: the engine's word that it went out,
    /// where that came after the commit its tag points at, and the commit's
    /// moment where it did not or where no engine spoke.
    ///
    /// Two moments, because they answer two questions. Whether a commit is in
    /// a release goes by the commit (`last_release_moment`): one made after the
    /// tagged commit is not in it, however soon the tag followed. Whether
    /// something said in the record was settled by a release - a blocker, a
    /// request to come first - goes by this one: what was said while the
    /// release was on its way is what it got past.
    pub fn last_out_moment(&self, project_id: i64) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT MAX(MAX(COALESCE(shipped_ts, shipped_at), COALESCE(went_out_at, '')))
                   FROM versions WHERE project_id = ?1 AND shipped_at IS NOT NULL",
                [project_id],
                |r| r.get(0),
            )
            .optional()?
            .flatten())
    }

    /// Says a shipped version went out, at the first word of it: a release
    /// resumed and recorded again does not move it.
    pub fn set_went_out(&self, version_id: i64, moment: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE versions SET went_out_at = COALESCE(went_out_at, ?2) WHERE id = ?1",
            params![version_id, moment],
        )?;
        Ok(())
    }

    /// How many versions a project has tagged that sort above the anchored
    /// one, when the anchored one is itself still to come.
    ///
    /// Zero for an anchor that has shipped: the question "how far has this
    /// end run ahead of where the pair was agreed" only makes sense while
    /// the agreed version is still ahead of the project, and counting past
    /// a shipped anchor would report every pair that ever worked.
    pub(super) fn shipped_past(&self, project_id: i64, version_id: Option<i64>) -> Result<u32> {
        let Some(version_id) = version_id else {
            return Ok(0);
        };
        let anchored: Option<(String, Option<String>)> = self
            .conn
            .query_row("SELECT name, shipped_at FROM versions WHERE id = ?1", [version_id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        let Some((name, shipped_at)) = anchored else {
            return Ok(0);
        };
        if shipped_at.is_some() {
            return Ok(0);
        }
        // Compared as numbers rather than as text: `v0.10.0` sorts below
        // `v0.9.0` as a string, which would have made the busiest projects
        // of this line look like the ones standing still.
        let anchor = version_order(&name);
        let mut stmt = self
            .conn
            .prepare("SELECT name FROM versions WHERE project_id = ?1 AND shipped_at IS NOT NULL")?;
        let names = stmt.query_map([project_id], |r| r.get::<_, String>(0))?;
        let mut past = 0;
        for shipped in names {
            if version_order(&shipped?) > anchor {
                past += 1;
            }
        }
        Ok(past)
    }
}

#[cfg(test)]
mod tests {
    use super::{is_early, leads_to};
    use crate::db::tests::scratch;
    use crate::db::version_order;

    #[test]
    fn an_early_build_is_told_from_the_version_it_leads_to() {
        assert_eq!(version_order("v2.0.0-alpha.1"), version_order("v2.0.0"));
        for (early, version) in [
            ("v2.0.0-alpha.1", "v2.0.0"),
            ("v1.0.0-rc1", "v1.0.0"),
            ("2.0-beta", "2.0"),
            ("v6.1rc1", "v6.1"),
            ("v3.2.0.dev0", "v3.2.0"),
            ("v3.9.0b2", "v3.9.0"),
            ("v1.0beta", "v1.0"),
            ("v1.0.0_rc.2", "v1.0.0"),
        ] {
            assert!(is_early(early), "{early}");
            assert_eq!(leads_to(early), version);
        }
        // `+` is how a hub writes a stage that shipped as two releases, and how
        // the record puts a struck stage aside.
        for version in [
            "v2.0.0",
            "v1.9",
            "v3.8a",
            "v1.0.2k",
            "v1.0.0post1",
            "v0.19.0+",
            "v0.5.0+struck-12",
            "v1.0.0-",
            "alpha-1",
            "-1",
        ] {
            assert!(!is_early(version), "{version}");
        }
    }

    #[test]
    fn an_early_build_never_closes_a_version() {
        let (_dir, db, project) = scratch();
        db.add_version(project, "v2.0.0", Some("The window")).unwrap();
        for refused in [
            db.mark_shipped(project, "v2.0.0-alpha.1", "v2.0.0-alpha.1", "2026-12-27", "2026-12-27T10:00:00Z")
                .err(),
            db.mark_released(project, "v2.0.0-alpha.1", "2026-12-27", "2026-12-27T10:00:00Z").err(),
        ] {
            assert!(refused.unwrap().to_string().contains("is an early build"));
        }
        assert!(db.mark_early(project, "v2.0.0", "2026-12-27", "2026-12-27T10:00:00Z", "tag").is_err());
        assert_eq!(db.count_versions(project, "shipped").unwrap(), 0);
    }
}
