//! Projects: what each is, where it lives, and how it is set.

use std::hash::{DefaultHasher, Hash, Hasher};

use anyhow::{Context, Result, bail};
use rusqlite::types::ValueRef;
use rusqlite::{OptionalExtension, Rows, params};
use serde::Serialize;

use super::{Change, Db, day_of, now};

/// The place a desk keeps its cards: a project the record keeps for
/// itself, made on first use.
pub const DESK: &str = "desk";

/// Folds what rows say into a number, each value with its kind, so that one
/// column's end is never taken for the next one's beginning.
fn hash_rows(mut rows: Rows<'_>, into: &mut DefaultHasher) -> Result<()> {
    while let Some(row) = rows.next()? {
        for column in 0..row.as_ref().column_count() {
            let value = row.get_ref(column)?;
            value.data_type().to_string().hash(into);
            match value {
                ValueRef::Null => {}
                ValueRef::Integer(number) => number.hash(into),
                ValueRef::Real(number) => number.to_bits().hash(into),
                ValueRef::Text(bytes) | ValueRef::Blob(bytes) => bytes.hash(into),
            }
        }
    }
    "the end".hash(into);
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub remote: Option<String>,
    pub created_at: String,
    /// Where the project sits in the release rotation, once someone says.
    /// How often it comes round in the queue; 0 leaves it out.
    pub weight: u32,
    /// What kind of thing this is: a repository, or a place the record
    /// keeps for itself.
    pub kind: Kind,
    /// Where its hub is, once a hub has been imported or exported. Not
    /// guessed: the hubs of this line live in a notes vault, nowhere near
    /// the repositories they describe.
    pub hub_path: Option<String>,
    /// The command that says this project is fit to commit, as the record holds
    /// it. A `release.toml` that states one outranks this: `gate::of` says which
    /// is in force.
    pub gate: Option<String>,
    /// The two-letter code of its mark, unique across the line.
    pub mark_code: Option<String>,
    /// The colour the product owns, as `#RRGGBB`.
    pub accent: Option<String>,
    /// The second colour, for a mark drawn as a pair.
    pub accent2: Option<String>,
    /// What shape of thing this is: `cli`, `desktop`, `web`, `library`.
    pub form: Option<String>,
    /// Where its documentation lives, when it has a site.
    pub docs_url: Option<String>,
    /// What to run when a sitting on this project closes, if anything.
    ///
    /// A library of texts ends a session by publishing them through a
    /// linter. The record cannot know such a thing, and a ritual
    /// that depends on an assistant remembering it at the end of a session
    /// is a ritual that stops happening - which is the argument `session`
    /// was built on in the first place.
    pub on_session_end: Option<String>,
    /// When it was taken out of the work, if it was. A retired project
    /// leaves every list that looks ahead and keeps its history.
    pub retired_at: Option<String>,
    /// The decision that retired it, which says why.
    pub retired_by: Option<i64>,
    /// One line about it, as the record holds it - only for a project whose
    /// manifest says nothing. What is in force, manifest or record, is read
    /// in one place: `repo::about`.
    pub about: Option<String>,
}

impl Project {
    /// Refuses a project taken out of the work, by name and with the day
    /// it left. The commands that would add to its history say so before
    /// the schema does, because a trigger cannot name the project.
    pub fn ensure_working(&self) -> Result<()> {
        if let Some(at) = &self.retired_at {
            let day = day_of(at);
            bail!(
                "{} is retired since {day}: its history reads, but nothing new is recorded against it; `rigger project unretire {}` brings it back",
                self.name,
                self.name
            );
        }
        Ok(())
    }
}

/// What a project is, as far as the parts of rigger that read git care.
///
/// Almost everything recorded is a repository. One exception is the line
/// itself - somewhere for a retro to leave its summary that is not one of
/// the projects it looked at. Such a place has no repository and never
/// will, and saying so is cheaper than every reader guessing.
///
/// The other is work that lives in a folder with no repository: a library
/// of texts written in a notes vault, with a hub, decisions and sittings
/// like any product, and nothing for git to say about it. Recorded as a
/// repository it made `sync` warn on every run; recorded as a service it
/// vanished from the line's skill, which is where a session looks for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A checkout on disk, which `sync` reads.
    Repo,
    /// A directory of work with no repository: worked on, never synced.
    Folder,
    /// A place the record keeps for itself; git is never asked about it.
    Service,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Repo => "repo",
            Kind::Folder => "folder",
            Kind::Service => "service",
        }
    }

    /// Whether `sync` and `doctor` should expect git to answer for it.
    pub fn reads_git(self) -> bool {
        self == Kind::Repo
    }

    /// Whether there is a directory to work in: a repository or a folder,
    /// but not a place the record keeps for itself.
    pub fn has_a_place(self) -> bool {
        self != Kind::Service
    }

    /// The kind a directory on disk is: a repository when git is there.
    ///
    /// Read from the directory rather than asked for, so the kind cannot
    /// disagree with the disk at the moment it is written.
    pub fn of_directory(root: &std::path::Path) -> Kind {
        if root.join(".git").exists() { Kind::Repo } else { Kind::Folder }
    }
}

impl From<String> for Kind {
    /// An unknown kind reads as a repository: that is what every row was
    /// before the column existed, and a newer rigger writing a kind this
    /// one does not know should not make the project vanish from a list.
    fn from(text: String) -> Kind {
        match text.as_str() {
            "folder" => Kind::Folder,
            "service" => Kind::Service,
            _ => Kind::Repo,
        }
    }
}

/// How a product looks from outside: its mark, its colours, its shape.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Mark {
    pub code: Option<String>,
    pub accent: Option<String>,
    pub accent2: Option<String>,
    pub form: Option<String>,
    pub docs_url: Option<String>,
}

/// What git said about a project when it was last read.
#[derive(Debug, Clone, Serialize)]
pub struct Activity {
    pub commits_since_tag: u32,
    pub last_commit_at: Option<String>,
}

#[derive(Debug, Default, Serialize)]
pub struct Counts {
    pub projects: u64,
    /// Of those, how many are retired.
    pub retired: u64,
    pub versions: u64,
    pub tasks: u64,
    pub sessions: u64,
    pub events: u64,
}

pub(super) const PROJECT_COLUMNS: &str = "id, name, path, remote, created_at, weight, kind, hub_path, gate, mark_code, accent, accent2, form, docs_url, on_session_end, retired_at, retired_by, about";

pub(super) fn row_to_project(row: &rusqlite::Row) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get(0)?,
        name: row.get(1)?,
        path: row.get(2)?,
        remote: row.get(3)?,
        created_at: row.get(4)?,
        weight: row.get(5)?,
        kind: row.get::<_, String>(6)?.into(),
        hub_path: row.get(7)?,
        gate: row.get(8)?,
        mark_code: row.get(9)?,
        accent: row.get(10)?,
        accent2: row.get(11)?,
        form: row.get(12)?,
        docs_url: row.get(13)?,
        on_session_end: row.get(14)?,
        retired_at: row.get(15)?,
        retired_by: row.get(16)?,
        about: row.get(17)?,
    })
}

impl Db {
    pub fn add_project(&self, name: &str, path: &str, remote: Option<&str>, kind: Kind) -> Result<Project> {
        if let Some(existing) = self.project_by_path(path)? {
            bail!("{} is already recorded as project '{}'", path, existing.name);
        }
        if self.project_by_name(name)?.is_some() {
            bail!("a project named '{name}' already exists; pick another with --name");
        }
        let created_at = now();
        self.conn.execute(
            "INSERT INTO projects (name, path, remote, created_at, kind) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![name, path, remote, created_at, kind.as_str()],
        )?;
        // Read back rather than assembled here: a hand-built row is a second
        // place the shape of a project is spelt, and it goes stale the next
        // time a column is added.
        self.project_by_name(name)?
            .with_context(|| format!("the project '{name}' was recorded but cannot be read back"))
    }

    /// The projects in the work: every one recorded, less the retired.
    ///
    /// The short name is the working list on purpose. Fifteen screens walk
    /// the projects - the line's skill, the calendar, the signals, `sync`,
    /// the inbox - and every one of them means the projects being worked
    /// on. A filter each of them had to remember is a filter the sixteenth
    /// would forget; asking for the retired as well takes a longer name.
    pub fn projects(&self) -> Result<Vec<Project>> {
        let mut stmt = self
            .conn
            .prepare(&format!("SELECT {PROJECT_COLUMNS} FROM projects WHERE retired_at IS NULL ORDER BY name"))?;
        let rows = stmt.query_map([], row_to_project)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Every project recorded, the retired among them: for the screens that
    /// read history rather than plan work.
    pub fn all_projects(&self) -> Result<Vec<Project>> {
        let mut stmt = self.conn.prepare(&format!("SELECT {PROJECT_COLUMNS} FROM projects ORDER BY name"))?;
        let rows = stmt.query_map([], row_to_project)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Takes a project out of the work, recording why as a decision.
    ///
    /// The decision is written first and the project retired after, in one
    /// transaction: once retired, the project takes no new events, and the
    /// one that says why it was retired has to get in before the door
    /// closes. Retiring a retired project changes nothing and says so.
    pub fn retire(&self, project_id: i64, why: &str) -> Result<Change> {
        let tx = self.conn.unchecked_transaction()?;
        let retired: Option<String> = tx.query_row("SELECT retired_at FROM projects WHERE id = ?1", [project_id], |r| r.get(0))?;
        if retired.is_some() {
            return Ok(Change::Unchanged);
        }
        let at = now();
        tx.execute(
            "INSERT INTO events (project_id, kind, body, author, created_at) VALUES (?1, 'decision', ?2, 'owner', ?3)",
            params![project_id, format!("Retired: {why}"), at],
        )?;
        let decision = tx.last_insert_rowid();
        tx.execute(
            "UPDATE projects SET retired_at = ?2, retired_by = ?3 WHERE id = ?1",
            params![project_id, at, decision],
        )?;
        tx.commit()?;
        Ok(Change::Updated)
    }

    /// Brings a retired project back into the work, recording that it came
    /// back - and why, when that is said - as a decision. The door opens
    /// before the decision is written, the reverse of `retire`.
    pub fn unretire(&self, project_id: i64, why: Option<&str>) -> Result<Change> {
        let tx = self.conn.unchecked_transaction()?;
        let retired: Option<String> = tx.query_row("SELECT retired_at FROM projects WHERE id = ?1", [project_id], |r| r.get(0))?;
        let Some(since) = retired else {
            return Ok(Change::Unchanged);
        };
        tx.execute("UPDATE projects SET retired_at = NULL, retired_by = NULL WHERE id = ?1", [project_id])?;
        let day = day_of(&since);
        let body = match why {
            Some(why) => format!("Back in the work, retired since {day}: {why}"),
            None => format!("Back in the work, retired since {day}."),
        };
        tx.execute(
            "INSERT INTO events (project_id, kind, body, author, created_at) VALUES (?1, 'decision', ?2, 'owner', ?3)",
            params![project_id, body, now()],
        )?;
        tx.commit()?;
        Ok(Change::Updated)
    }

    pub fn project_by_name(&self, name: &str) -> Result<Option<Project>> {
        Ok(self
            .conn
            .query_row(&format!("SELECT {PROJECT_COLUMNS} FROM projects WHERE name = ?1"), [name], row_to_project)
            .optional()?)
    }

    /// The name of a project already in hand by its id.
    pub(crate) fn project_name(&self, id: i64) -> Result<String> {
        Ok(self.conn.query_row("SELECT name FROM projects WHERE id = ?1", [id], |r| r.get(0))?)
    }

    /// The project of a name somebody gave. One the record does not have is a
    /// slip and not an empty answer, so it says which it may have been.
    pub fn project_named(&self, name: &str) -> Result<Project> {
        if let Some(project) = self.project_by_name(name)? {
            return Ok(project);
        }
        if let Some(card) = self.card_by_ref(name)?.filter(|_| name.parse::<i64>().is_err()) {
            bail!(
                "{} is a card, and this is asked of a project; `rigger task --help` lists what is asked of a card",
                card.key
            );
        }
        let known = self.all_projects()?;
        let known: Vec<&str> = known.iter().map(|project| project.name.as_str()).collect();
        match crate::nearest::did_you_mean(name, &known).as_str() {
            "" => bail!("no project named '{name}'; `rigger project list` lists them"),
            meant => bail!("no project named '{name}'{meant}"),
        }
    }

    /// The place the record keeps for itself: the project named after the
    /// profile, if one has been made.
    ///
    /// Named rather than "the first service project there is". A desk keeps
    /// its cards under a service project too, so `kind = 'service' LIMIT 1`
    /// was a coin toss the moment a record held both - and the loser was a
    /// retro about the whole line filed silently under the ticket desk.
    /// The profile's name is what a line-wide fact belongs to, so that is
    /// what is asked for.
    pub fn service_project(&self) -> Result<Option<Project>> {
        Ok(self
            .project_by_name(&crate::profile::Config::load()?.current_name())?
            .filter(|p| p.kind == Kind::Service))
    }

    /// The same place, made if it is not there yet.
    ///
    /// The rituals of a line are not the rituals of any one project, and a
    /// document has to hang off a project, so the profile has one of its
    /// own. Made on demand the way a desk is: nobody should have to know
    /// about it before writing down how the line works.
    pub fn profile_project(&self) -> Result<Project> {
        let name = crate::profile::Config::load()?.current_name();
        match self.project_by_name(&name)? {
            Some(existing) if existing.kind == Kind::Service => Ok(existing),
            // A repository of the same name as the profile: the line-wide
            // texts would land in a product's record, where nobody would
            // look for them. Said rather than guessed around.
            Some(other) => bail!(
                "'{name}' is the profile's name and also a repository at {};                  rename one of them, or the rituals of the line would be filed under a product",
                other.path
            ),
            None => self.add_project(&name, &format!("service:{name}"), None, Kind::Service),
        }
    }

    pub fn project_by_path(&self, path: &str) -> Result<Option<Project>> {
        Ok(self
            .conn
            .query_row(&format!("SELECT {PROJECT_COLUMNS} FROM projects WHERE path = ?1"), [path], row_to_project)
            .optional()?)
    }

    /// Remembers where a project's hub is, so a later check can find it.
    ///
    /// The hub of a project need not sit beside its repository - every hub
    /// of this line lives in a notes vault - and a check that guesses looks
    /// at nothing and says everything matches.
    /// Has the record keep no hub for a project: nothing is written outside
    /// of it any more.
    pub fn forget_hub(&self, project_id: i64) -> Result<()> {
        self.conn.execute("UPDATE projects SET hub_path = NULL WHERE id = ?1", [project_id])?;
        Ok(())
    }

    pub fn set_hub_path(&self, project_id: i64, dir: &std::path::Path) -> Result<()> {
        self.conn
            .execute("UPDATE projects SET hub_path = ?2 WHERE id = ?1", params![project_id, dir.to_string_lossy()])?;
        Ok(())
    }

    /// The digest of what the record last accounted for in one file of a
    /// project's hub: the text an export wrote there, or a document an
    /// import took in from there. `None` for a file the record has not
    /// written or read since it began keeping these.
    pub fn hub_file_digest(&self, project_id: i64, file: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT digest FROM hub_files WHERE project_id = ?1 AND file = ?2",
                params![project_id, file],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Remembers that the record now accounts for a hub file as it stands.
    pub fn set_hub_file_digest(&self, project_id: i64, file: &str, digest: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO hub_files (project_id, file, digest, at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (project_id, file) DO UPDATE SET digest = excluded.digest, at = excluded.at",
            params![project_id, file, digest, now()],
        )?;
        Ok(())
    }

    /// The project an event was recorded against.
    pub fn project_of_sitting(&self, id: i64) -> Result<Project> {
        Ok(self.conn.query_row(
            &format!("SELECT {PROJECT_COLUMNS} FROM projects WHERE id = (SELECT project_id FROM sessions WHERE id = ?1)"),
            [id],
            row_to_project,
        )?)
    }

    pub fn project_of_event(&self, id: i64) -> Result<Project> {
        self.conn
            .query_row(
                &format!("SELECT {PROJECT_COLUMNS} FROM projects WHERE id = (SELECT project_id FROM events WHERE id = ?1)"),
                [id],
                row_to_project,
            )
            .optional()?
            .with_context(|| format!("no event [{id}] in the record; the packet and `rigger inbox` list the ids"))
    }

    /// How often a project comes round in the queue.
    pub fn set_weight(&self, project_id: i64, weight: u32) -> Result<()> {
        self.conn
            .execute("UPDATE projects SET weight = ?2 WHERE id = ?1", params![project_id, weight])?;
        Ok(())
    }

    /// Puts projects at other paths, each with its hub, all or none.
    pub fn set_places(&self, places: &[(i64, String, Option<String>)]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        // Out of the way first: one may take the place another is leaving.
        for (id, ..) in places {
            tx.execute("UPDATE projects SET path = 'moving:' || id WHERE id = ?1", [id])?;
        }
        for (id, path, hub) in places {
            let taken: Option<String> = tx.query_row("SELECT name FROM projects WHERE path = ?1", [path], |row| row.get(0)).optional()?;
            if let Some(name) = taken {
                bail!("{path} is '{name}' in the record already; nothing was moved");
            }
            tx.execute("UPDATE projects SET path = ?2, hub_path = ?3 WHERE id = ?1", params![id, path, hub])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Sets the command that says a project is fit to commit, or clears it
    /// when given `None`.
    pub fn set_gate(&self, project_id: i64, gate: Option<&str>) -> Result<()> {
        self.conn.execute("UPDATE projects SET gate = ?2 WHERE id = ?1", params![project_id, gate])?;
        Ok(())
    }

    /// Records how a product looks from outside.
    ///
    /// Every field is replaced by what is given, `None` clearing it, so
    /// that one command states the whole mark rather than leaving half of
    /// a previous one behind.
    pub fn set_mark(&self, project_id: i64, mark: &Mark) -> Result<()> {
        self.conn.execute(
            "UPDATE projects SET mark_code = ?2, accent = ?3, accent2 = ?4, form = ?5, docs_url = ?6 WHERE id = ?1",
            params![project_id, mark.code, mark.accent, mark.accent2, mark.form, mark.docs_url],
        )?;
        Ok(())
    }

    /// Sets the command a closing sitting runs, or clears it.
    pub fn set_on_session_end(&self, project_id: i64, command: Option<&str>) -> Result<()> {
        self.conn
            .execute("UPDATE projects SET on_session_end = ?2 WHERE id = ?1", params![project_id, command])?;
        Ok(())
    }

    /// Sets the line the record holds about a project, or clears it.
    pub fn set_about(&self, project_id: i64, about: Option<&str>) -> Result<()> {
        self.conn.execute("UPDATE projects SET about = ?2 WHERE id = ?1", params![project_id, about])?;
        Ok(())
    }

    /// Records where a project's repository is.
    pub fn set_remote(&self, project_id: i64, remote: &str) -> Result<()> {
        self.conn
            .execute("UPDATE projects SET remote = ?2 WHERE id = ?1", params![project_id, remote])?;
        Ok(())
    }

    /// Records what a folder became once git arrived in it, along with the
    /// remote it now has.
    pub fn set_kind(&self, project_id: i64, kind: Kind, remote: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE projects SET kind = ?2, remote = ?3 WHERE id = ?1",
            params![project_id, kind.as_str(), remote],
        )?;
        Ok(())
    }

    /// What git said about the project's activity when it was last read.
    /// Reading it again and hearing the same is no change of the record:
    /// whoever watches the record for one would look again, read git again,
    /// and never be done.
    pub fn record_activity(&self, project_id: i64, commits: u32, last_commit_at: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE projects SET commits_since_tag = ?1, last_commit_at = ?2, synced_at = ?3 \
             WHERE id = ?4 AND (synced_at IS NULL OR commits_since_tag IS NOT ?1 OR last_commit_at IS NOT ?2)",
            params![commits, last_commit_at, now(), project_id],
        )?;
        Ok(())
    }

    /// What a read of git is written against, as one number: the versions its
    /// tags are matched with, the changes its commits are, and the cards their
    /// names are looked for by. Any of them changed by hand, and the same
    /// history has something else to say.
    pub fn read_against(&self, project_id: i64) -> Result<u64> {
        let mut against = DefaultHasher::new();
        let of_the_project = [
            "SELECT name, status, shipped_ts, shipped_source FROM versions WHERE project_id = ?1 ORDER BY id",
            "SELECT name, shipped_at, shipped_ts, source FROM early_builds WHERE project_id = ?1 ORDER BY name",
            "SELECT COUNT(*), MAX(id), COUNT(authored_at) FROM events WHERE project_id = ?1 AND commit_hash IS NOT NULL",
        ];
        for rows in of_the_project {
            hash_rows(self.conn.prepare(rows)?.query([project_id])?, &mut against)?;
        }
        let cards = "SELECT id, key, aliases FROM tasks WHERE key IS NOT NULL ORDER BY id";
        hash_rows(self.conn.prepare(cards)?.query([])?, &mut against)?;
        Ok(against.finish())
    }

    /// What git said when the project's history was last read whole.
    pub fn git_read(&self, project_id: i64) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT git_read FROM projects WHERE id = ?1", [project_id], |r| r.get(0))?)
    }

    pub fn set_git_read(&self, project_id: i64, said: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE projects SET git_read = ?1 WHERE id = ?2 AND git_read IS NOT ?1",
            params![said, project_id],
        )?;
        Ok(())
    }

    /// The activity recorded by the last sync, if there was one.
    pub fn activity(&self, project_id: i64) -> Result<Option<Activity>> {
        Ok(self
            .conn
            .query_row(
                "SELECT commits_since_tag, last_commit_at FROM projects WHERE id = ?1 AND synced_at IS NOT NULL",
                [project_id],
                |r| {
                    Ok(Activity {
                        commits_since_tag: r.get(0)?,
                        last_commit_at: r.get(1)?,
                    })
                },
            )
            .optional()?)
    }

    /// The desk: where cards live, made the first time one is needed.
    pub fn desk_project(&self) -> Result<Project> {
        if let Some(desk) = self.project_by_name(DESK)? {
            return Ok(desk);
        }
        self.add_project(DESK, &format!("service:{DESK}"), None, Kind::Service)
    }

    /// A project's own value for a setting.
    pub fn project_setting(&self, project_id: i64, key: &str) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM project_settings WHERE project_id = ?1 AND key = ?2",
                params![project_id, key],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Gives a project its own value for a setting, or takes it away.
    pub fn set_project_setting(&self, project_id: i64, key: &str, value: Option<i64>) -> Result<()> {
        match value {
            Some(value) => self.conn.execute(
                "INSERT INTO project_settings (project_id, key, value) VALUES (?1, ?2, ?3)
                 ON CONFLICT (project_id, key) DO UPDATE SET value = excluded.value",
                params![project_id, key, value],
            )?,
            None => self
                .conn
                .execute("DELETE FROM project_settings WHERE project_id = ?1 AND key = ?2", params![project_id, key])?,
        };
        Ok(())
    }

    pub fn counts(&self) -> Result<Counts> {
        // SQLite counts are signed integers; a count is never negative.
        let count = |table: &str| -> Result<u64> {
            let n: i64 = self.conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?;
            Ok(n.unsigned_abs())
        };
        Ok(Counts {
            projects: count("projects")?,
            retired: count("projects WHERE retired_at IS NOT NULL")?,
            versions: count("versions")?,
            tasks: count("tasks")?,
            sessions: count("sessions")?,
            events: count("events")?,
        })
    }
}
