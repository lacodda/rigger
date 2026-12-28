//! The schema of the record, one migration at a time.
//!
//! Kept apart from the rest of the database code, and free of anything but
//! the SQL, so that the tests can run the same list up to any schema: a
//! record an older rigger left behind is built by migrating a new file up to
//! that schema, not by taking every later migration away from a current one
//! by hand - a list each new migration had to be added to, in five places,
//! and that only CI found short.
//!
//! An applied migration is frozen: a change is a new migration.

/// The migrations a program of an older schema cannot work past, by the schema
/// they bring the record to (docs/adr/0017).
///
/// Every other one from the first of these on only adds - a table, an index, a
/// column with a default or without a value - and a session or a window that was
/// open before the update goes on with the record as it is. One that changes
/// what is there already, or adds a trigger, is listed here.
pub const LOCKING: &[u32] = &[60];

/// Migrations in order. Index + 1 is the schema version they bring the
/// database to.
pub const MIGRATIONS: &[&str] = &[
    // v1: the five entities of the model.
    "
    CREATE TABLE projects (
        id         INTEGER PRIMARY KEY,
        name       TEXT NOT NULL UNIQUE,
        path       TEXT NOT NULL UNIQUE,
        remote     TEXT,
        tier       TEXT,
        created_at TEXT NOT NULL
    );
    CREATE TABLE versions (
        id           INTEGER PRIMARY KEY,
        project_id   INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        name         TEXT NOT NULL,
        title        TEXT,
        status       TEXT NOT NULL DEFAULT 'planned',
        planned_week TEXT,
        shipped_at   TEXT,
        UNIQUE (project_id, name)
    );
    CREATE TABLE tasks (
        id         INTEGER PRIMARY KEY,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        version_id INTEGER REFERENCES versions(id) ON DELETE SET NULL,
        title      TEXT NOT NULL,
        status     TEXT NOT NULL DEFAULT 'open',
        created_at TEXT NOT NULL,
        closed_at  TEXT
    );
    CREATE TABLE sessions (
        id         INTEGER PRIMARY KEY,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        started_at TEXT NOT NULL,
        ended_at   TEXT
    );
    CREATE TABLE events (
        id         INTEGER PRIMARY KEY,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        session_id INTEGER REFERENCES sessions(id) ON DELETE SET NULL,
        version_id INTEGER REFERENCES versions(id) ON DELETE SET NULL,
        task_id    INTEGER REFERENCES tasks(id) ON DELETE SET NULL,
        kind       TEXT NOT NULL,
        body       TEXT NOT NULL,
        author     TEXT NOT NULL DEFAULT 'assistant',
        created_at TEXT NOT NULL
    );
    CREATE INDEX events_by_project ON events (project_id, created_at);
    ",
    // v2: what git says about a project, refreshed by `sync`. Kept on the
    // project rather than derived on every read: a walk of history costs
    // more than a column, and the packet wants the number, not the walk.
    "
    ALTER TABLE projects ADD COLUMN commits_since_tag INTEGER;
    ALTER TABLE projects ADD COLUMN last_commit_at TEXT;
    ALTER TABLE projects ADD COLUMN synced_at TEXT;
    -- Where a shipped version's date came from. 'tag' is proof; anything
    -- else is a claim read from a plan, and the difference is the whole
    -- point of `sync` - a date alone cannot tell them apart, because an
    -- imported hub carries dates too.
    ALTER TABLE versions ADD COLUMN shipped_source TEXT;
    ",
    // v3: the commit an event came from. A commit is read again on every
    // sync, so the hash - not the text - is what makes recording it twice
    // impossible; a rewritten message would otherwise arrive as a second
    // event about the same change.
    "
    ALTER TABLE events ADD COLUMN commit_hash TEXT;
    CREATE UNIQUE INDEX events_by_commit ON events (project_id, commit_hash) WHERE commit_hash IS NOT NULL;
    -- Where a task sits in its stage. A plan is edited: rewording a line
    -- used to add a second task and leave the first one open for ever,
    -- because the text was the only thing identifying it.
    ALTER TABLE tasks ADD COLUMN position INTEGER;
    ",
    // v4: a full-text index over event bodies, kept in step with the table
    // by triggers rather than by remembering to write to both.
    //
    // `content=` makes it an external-content index: the text is not stored
    // twice, the index holds only what it needs to search. `unicode61`
    // folds case and strips diacritics for Cyrillic as well as Latin, which
    // matters because these events are written in both.
    "
    -- The moment a version shipped, beside the day it shipped on.
    -- `shipped_at` is a day because that is what a changelog and a calendar
    -- speak in; but this line ships several versions on one day, and `why`
    -- has to know which events belong to which release. The day cannot tell
    -- them apart, so the tag's own timestamp is kept as well.
    ALTER TABLE versions ADD COLUMN shipped_ts TEXT;
    CREATE VIRTUAL TABLE events_fts USING fts5(
        body,
        content='events',
        content_rowid='id',
        tokenize='unicode61'
    );
    INSERT INTO events_fts(rowid, body) SELECT id, body FROM events;
    CREATE TRIGGER events_fts_insert AFTER INSERT ON events BEGIN
        INSERT INTO events_fts(rowid, body) VALUES (new.id, new.body);
    END;
    CREATE TRIGGER events_fts_delete AFTER DELETE ON events BEGIN
        INSERT INTO events_fts(events_fts, rowid, body) VALUES ('delete', old.id, old.body);
    END;
    CREATE TRIGGER events_fts_update AFTER UPDATE OF body ON events BEGIN
        INSERT INTO events_fts(events_fts, rowid, body) VALUES ('delete', old.id, old.body);
        INSERT INTO events_fts(rowid, body) VALUES (new.id, new.body);
    END;
    ",
    // v5: how fast a project is meant to release. `tier` has been a column
    // since v1 and was never written to - a place kept for the rotation the
    // owner's calendar described. The rhythm joins it, because a tier alone
    // cannot say a project has fallen behind: A is "every two or three
    // weeks", and the number is what a check can be made of.
    //
    // Nullable on purpose. A project with no tier is not in the rotation by
    // omission rather than by decision, and the calendar says so instead of
    // inventing a default that would make it look scheduled.
    "
    ALTER TABLE projects ADD COLUMN rhythm_weeks INTEGER;
    ",
    // v6: what kind of thing a project is. Everything recorded so far has
    // been a repository, and every part of rigger assumed so - `sync` asks
    // git about it, `doctor` lists it as never synced until git answers.
    //
    // A retro needs somewhere to leave its summary that is not one of the
    // projects it looked at, and that place has no repository and never
    // will. Recording it as a repo-less repository made `sync` warn about
    // it on every run and `doctor` advise a command that could not help:
    // the record would have been nagging about a project working exactly
    // as intended. So the kind is written down instead of assumed.
    //
    // `NOT NULL DEFAULT` rather than nullable: every existing row is a
    // repository, and there is no third state where the kind is unknown.
    "
    ALTER TABLE projects ADD COLUMN kind TEXT NOT NULL DEFAULT 'repo';
    ",
    // v7: the prose of a hub, which until now lived only in markdown.
    //
    // The import read a hub's skeleton - version headings, checkboxes,
    // dated decisions, questions - and left the rest on disk. Measured on
    // this project's own hub before the export was written: the changelog
    // is 88% prose the record had never held, and the plan 42%. Generating
    // those files from the record would therefore have deleted most of
    // them, which is the opposite of what an export is for.
    //
    // So the prose comes into the record first. A version keeps the entry
    // written about it, a session keeps its diary entry, and the plan keeps
    // the parts that are neither a stage nor a task - a preamble, a map,
    // the headings that group stages into blocks.
    "
    ALTER TABLE versions ADD COLUMN notes TEXT;
    -- How the hub wrote the stage: how deep its heading sat, and whether
    -- its prose came before the tasks or after them. Both are shape rather
    -- than content, and both are lost the moment an export guesses.
    ALTER TABLE versions ADD COLUMN heading_depth INTEGER;
    ALTER TABLE versions ADD COLUMN notes_first INTEGER;
    -- The stage heading exactly as the hub wrote it. An export cannot
    -- compose one: the same hub writes both `выпущен` and `выпущена`,
    -- because the word agrees with whatever noun the owner had in mind.
    ALTER TABLE versions ADD COLUMN heading TEXT;
    -- How many runs of prose stood before the stage in its file. A plan
    -- groups stages under block headings, and the blocks are prose; without
    -- this an export can only pile every stage below every heading.
    ALTER TABLE versions ADD COLUMN after_prose INTEGER;
    ALTER TABLE sessions ADD COLUMN heading TEXT;
    ALTER TABLE sessions ADD COLUMN notes TEXT;
    -- Whether a rule stood between this entry and the next. It belongs to
    -- neither entry, and dropping it lost a separator from every busy day.
    ALTER TABLE sessions ADD COLUMN followed_by_rule INTEGER;
    -- Prose of a project's plan that belongs to no single stage, kept by
    -- the section it was found in so that the export can put it back where
    -- it was rather than in one lump at the top.
    CREATE TABLE hub_prose (
        id         INTEGER PRIMARY KEY,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        file       TEXT NOT NULL,
        position   INTEGER NOT NULL,
        heading    TEXT,
        body       TEXT NOT NULL,
        UNIQUE (project_id, file, position)
    );
    ",
    // Prose written after a stage's list, kept apart from the prose written
    // before it. A stage is explained first and concluded afterwards, and
    // 123 stages across this line's hubs do both; a single field with a
    // flag for its side could hold one half or the other, so the closing
    // line of each of them was written above its own list. The flag stays
    // in the table, unread: it belongs to a shipped migration.
    "
    ALTER TABLE versions ADD COLUMN notes_after TEXT;
    ",
    // Where a stage stood among the stages of its file, so an export can
    // put the stages of one block back in the order they were written in.
    // `after_prose` names the block and no more: all seven stages of one
    // hub's changelog follow the same single run, and without this the
    // export fell back on the order the rows happened to come out of the
    // table - which is not an order, and wrote that changelog backwards.
    // A rank rather than a line number: the export writes its marker above
    // everything, so line numbers would drift by two on every run.
    "
    ALTER TABLE versions ADD COLUMN rank INTEGER;
    ",
    // How many blank lines a diary left after the rule between two entries.
    // Not a constant and not a habit of a hub: one diary writes one after
    // most of its rules and two after four of them, and two others write
    // none, so writing one for everybody moved every line below the first
    // entry that disagreed.
    "
    ALTER TABLE sessions ADD COLUMN gap_after INTEGER;
    ",
    // The same for a run of prose: a hub separates its blocks with a rule,
    // and the blank lines around it are the hub's own. Most write one, one
    // writes two, and two put the next heading straight under the rule.
    "
    ALTER TABLE hub_prose ADD COLUMN gap_after INTEGER;
    ",
    // And the same for a stage: the rule that separates two of them, and
    // the blank lines after it, are written by the hub and not by a rule
    // of the export's own.
    "
    ALTER TABLE versions ADD COLUMN gap_after INTEGER;
    ",
    // Where a diary entry stood among the entries of its file. A date is
    // not an order: several sittings share a day, and ordering by date
    // alone left them to whatever order the rows came out of the table.
    "
    ALTER TABLE sessions ADD COLUMN rank INTEGER;
    ",
    // Where a project's hub is. `doctor --hubs` used to guess it beside the
    // repository, and the hubs of this line live in a notes vault instead -
    // so the check found no files to compare and reported that every
    // generated file matched the record, on a hub it had never read.
    // Recorded when a hub is imported or exported, because that is when the
    // directory is actually in hand.
    "
    ALTER TABLE projects ADD COLUMN hub_path TEXT;
    ",
    // The "Состояние" block a hub keeps in its README: one dated line per
    // thing worth telling, newest first. Not a field on a version, because
    // 32 of the 310 lines across this line's hubs name no version at all -
    // a project founded, a plan reground, a stand brought up. The date
    // carries the hub's own mark beside it ("2026-09-05 (ночь)"), which is
    // how a hub tells apart three sittings in one day.
    "
    CREATE TABLE state_lines (
        id         INTEGER PRIMARY KEY,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        position   INTEGER NOT NULL,
        stamp      TEXT,
        body       TEXT NOT NULL,
        gap_after  INTEGER NOT NULL DEFAULT 0,
        UNIQUE (project_id, position)
    );
    ",
    // v16: the day a session's diary entry is dated. A sitting read from a
    // hub started at that day's midnight, but a sitting the record opened
    // itself started when it started - and may end days later, which is
    // the day its entry belongs to. Without a day of its own, the entry a
    // session leaves could not be told apart from the same entry read
    // back from the file.
    "
    ALTER TABLE sessions ADD COLUMN day TEXT;
    UPDATE sessions SET day = substr(started_at, 1, 10) WHERE notes IS NOT NULL;
    ",
    // v17: a task's status is a word from a vocabulary rather than one of
    // two. `open` becomes `new`; `active`, `waiting-handoff` and `frozen`
    // join `done` and `dropped`. The ticket profile lives on these: a
    // ticket handed to another team is neither open nor done.
    "
    UPDATE tasks SET status = 'new' WHERE status = 'open';
    ",
    // v18: a task can be a card - the unit of work at a desk. A card has a
    // key (the ticket id, or a local one until a tracker gives it one),
    // aliases (the ids it went by before it moved), a summary, and links
    // to the repositories it is worked in, each with a branch. Events
    // already carried a task id; now they have something to point at.
    // `settings` holds what the desk needs to remember between commands:
    // which card is open.
    "
    ALTER TABLE tasks ADD COLUMN key TEXT;
    ALTER TABLE tasks ADD COLUMN aliases TEXT;
    ALTER TABLE tasks ADD COLUMN summary TEXT;
    ALTER TABLE tasks ADD COLUMN updated_at TEXT;
    CREATE INDEX tasks_by_key ON tasks (key);
    CREATE TABLE task_projects (
        task_id    INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        branch     TEXT,
        role       TEXT,
        PRIMARY KEY (task_id, project_id)
    );
    CREATE TABLE settings (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    ",
    // v19: a project's handwritten texts, which until now lived only as
    // files in a hub: the vision, the prose of the decisions journal, the
    // rituals only that project can state, and its research notes. The
    // record is the truth for everything else already; a text that lives
    // only in a file is a text the record cannot show, search or carry to
    // another machine.
    //
    // A document is addressed by project and slug, so `doc show rigger
    // vision` is stable while the title is free to change. `kind` groups
    // them - a project has one vision and many research notes - and the
    // unique index is on the slug rather than the kind for that reason.
    "
    CREATE TABLE documents (
        id         INTEGER PRIMARY KEY,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        kind       TEXT NOT NULL,
        slug       TEXT NOT NULL,
        title      TEXT NOT NULL,
        body       TEXT NOT NULL,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE (project_id, slug)
    );
    CREATE INDEX documents_by_kind ON documents (project_id, kind);
    ",
    // v20: the file a document was read from, so an export writes it back
    // to the same place. Without it the filename was composed from the
    // title, and a research note whose title is not its filename came back
    // as a second file beside the first - found on this project's own hub,
    // where one note became two on the first `export --docs`.
    "ALTER TABLE documents ADD COLUMN source_file TEXT;",
    // v21: the command that says a project is fit to commit. Until now it
    // lived in seventeen skill files, one copy each, and drifted from the
    // workflow it was supposed to mirror. A project states it once, the
    // packet prints it, and `rigger gate` runs it - so "the gate is green"
    // stops being something an assistant reports and becomes something the
    // record witnessed.
    "ALTER TABLE projects ADD COLUMN gate TEXT;",
    // v22: documents are searchable, and a project can name a command to
    // run when a sitting closes.
    //
    // The search index is the same arrangement events have had since v5 -
    // an external-content FTS5 table kept by triggers - because `find`
    // should not have to know which of the two it is reading. A document
    // carries its title into the index as well as its body: a vision is
    // found by its name as often as by a sentence inside it.
    //
    // The hook is a column on the project rather than a setting of the
    // profile: what has to happen when a sitting on one project ends (publish
    // the texts) has nothing to do with what has to happen on another.
    "
    ALTER TABLE projects ADD COLUMN on_session_end TEXT;
    CREATE VIRTUAL TABLE documents_fts USING fts5(
        title,
        body,
        content = 'documents',
        content_rowid = 'id'
    );
    INSERT INTO documents_fts(rowid, title, body) SELECT id, title, body FROM documents;
    CREATE TRIGGER documents_fts_insert AFTER INSERT ON documents BEGIN
        INSERT INTO documents_fts(rowid, title, body) VALUES (new.id, new.title, new.body);
    END;
    CREATE TRIGGER documents_fts_delete AFTER DELETE ON documents BEGIN
        INSERT INTO documents_fts(documents_fts, rowid, title, body) VALUES ('delete', old.id, old.title, old.body);
    END;
    CREATE TRIGGER documents_fts_update AFTER UPDATE OF title, body ON documents BEGIN
        INSERT INTO documents_fts(documents_fts, rowid, title, body) VALUES ('delete', old.id, old.title, old.body);
        INSERT INTO documents_fts(rowid, title, body) VALUES (new.id, new.title, new.body);
    END;
    ",
    // v23: what a product looks like from outside - its mark, its colours,
    // what shape of thing it is, and where its shopfronts are.
    //
    // This existed in three places and agreed in none: a table in a notes
    // vault, a constant in lyrn that `lyrn new` reads, and whatever a
    // README happened to say. lyrn's copy was five products behind on the
    // day this was written, and nothing could have told anyone - a
    // hardcoded list does not know it is stale. The record holds it once
    // and `export --line` publishes it, so the list a generator reads is
    // the list a session updates.
    //
    // A column apiece rather than a blob: `code` is unique across the line
    // by the rule of the mark, and a rule the schema can hold is a rule
    // that cannot be broken by a careless write.
    "
    ALTER TABLE projects ADD COLUMN mark_code TEXT;
    ALTER TABLE projects ADD COLUMN accent TEXT;
    ALTER TABLE projects ADD COLUMN accent2 TEXT;
    ALTER TABLE projects ADD COLUMN form TEXT;
    ALTER TABLE projects ADD COLUMN docs_url TEXT;
    CREATE UNIQUE INDEX projects_by_mark ON projects (mark_code) WHERE mark_code IS NOT NULL;
    ",
    // v24: the line as a graph - what a project is tied to, what principle
    // a decision stands on, and which neighbour asked for a wish.
    //
    // Eighteen projects were eighteen separate lists, and everything they
    // share lived in prose: that an agent and its server are two halves of one
    // thing, that an application draws on a library, that the door one product
    // built is what another is waiting for. Prose cannot be checked, so the halves drifted
    // and only a review caught it - twice.
    //
    // A table of its own rather than a column on `versions`. A pair is
    // symmetric and a consumer is directed, and both are needed at once; a
    // "paired version" column could hold one link per version and could not
    // tell the two apart. Versions are optional on each side on purpose: a
    // tie between products outlives any pair of versions, and demanding a
    // version would mean inventing one.
    //
    // `CHECK` rather than a check in Rust: a kind the schema refuses is a
    // kind that cannot be written by a careless caller, and this table is
    // written by the CLI, by MCP and by the import.
    "
    CREATE TABLE links (
        id             INTEGER PRIMARY KEY,
        kind           TEXT NOT NULL CHECK (kind IN ('pair', 'consumer', 'donor')),
        from_project   INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        from_version   INTEGER REFERENCES versions(id) ON DELETE SET NULL,
        to_project     INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        to_version     INTEGER REFERENCES versions(id) ON DELETE SET NULL,
        note           TEXT,
        created_at     TEXT NOT NULL,
        CHECK (from_project <> to_project)
    );
    CREATE INDEX links_by_from ON links (from_project);
    CREATE INDEX links_by_to ON links (to_project);
    -- One link per pair of ends. A version anchor is part of the identity:
    -- kasl v1.12 <-> kasl-server v0.22 and kasl v1.13 <-> kasl-server v0.23
    -- are two links, not one rewritten. `COALESCE` because a NULL never
    -- equals a NULL, and without it the unversioned tie could be recorded
    -- as many times as it was mentioned.
    CREATE UNIQUE INDEX links_once ON links (
        kind, from_project, COALESCE(from_version, -1), to_project, COALESCE(to_version, -1)
    );
    -- The principle a decision stands on, by name. A column rather than a
    -- table of its own: a principle has no properties beyond its name, and
    -- the vocabulary is the set of names already used - which is what makes
    -- it the profile's own dictionary rather than a list someone maintains.
    ALTER TABLE events ADD COLUMN principle TEXT;
    CREATE INDEX events_by_principle ON events (principle) WHERE principle IS NOT NULL;
    -- The neighbour who asked for a wish. A wish from a neighbour is still a
    -- wish - same table, same `resolve`, same place in the plan - so this is
    -- a field on it rather than a kind of its own, which would have doubled
    -- every query that already reads wishes.
    ALTER TABLE events ADD COLUMN asked_by INTEGER REFERENCES projects(id) ON DELETE SET NULL;
    ",
    // v25: the rhythm and the facts - when a question has to be answered by,
    // and what the outside world says about a version the tag called shipped.
    //
    // A question with no date waits for ever and looks the same on its
    // fortieth day as on its first. Some of them hold up a release, and
    // those have a day after which the answer is too late - the day is what
    // lets the inbox tell the two apart.
    //
    // Delivery sits beside `status` rather than replacing it. The tag is the
    // fact the calendar counts (ADR 0005): it says the work was finished.
    // Whether the shopfront got it - a release with its archives, a green
    // publish, the registries - is a second fact about the same version, and
    // v0.4.0 of this very product showed the two part company: tagged,
    // counted as shipped, and missing from crates.io. Folding the second
    // into the first would un-ship every project that tags without making
    // GitHub releases, which is a way of working and not a failure.
    //
    // `CHECK` for the same reason the links table has one: the states are
    // written by `sync`, by `note --kind shipped` and by MCP.
    "
    ALTER TABLE events ADD COLUMN due TEXT;
    ALTER TABLE versions ADD COLUMN delivery TEXT CHECK (delivery IN ('tag-only', 'no-assets', 'released', 'publish-running', 'publish-failed', 'published'));
    ALTER TABLE versions ADD COLUMN registries TEXT;
    ALTER TABLE versions ADD COLUMN delivered_by TEXT CHECK (delivered_by IN ('engine', 'github'));
    ",
    // v26: a card's activity, read from git. Branches whose name carries a
    // card's name, and commits whose message does - facts `sync` finds, not
    // entries anybody writes. Branches are the repository's state and are
    // replaced on every read, so a branch deleted after its merge leaves the
    // card; commits are history and stay, so a card keeps what was done for
    // it after its branch is gone. Tables of their own rather than events:
    // an event is something the record was told, and a commit is looked up
    // by its hash, which is what makes reading it twice a no-op.
    "
    CREATE TABLE task_branches (
        task_id    INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        name       TEXT NOT NULL,
        remote     TEXT,
        tip        TEXT NOT NULL,
        tip_at     TEXT NOT NULL,
        subject    TEXT NOT NULL,
        PRIMARY KEY (task_id, project_id, name)
    );
    CREATE INDEX task_branches_by_project ON task_branches (project_id);
    CREATE TABLE task_commits (
        task_id    INTEGER NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        hash       TEXT NOT NULL,
        at         TEXT NOT NULL,
        subject    TEXT NOT NULL,
        PRIMARY KEY (task_id, project_id, hash)
    );
    ",
    // v27: the day a task sleeps until. Beside the status rather than one
    // of its words: the status says what state the work is in, sleep says
    // when to come back to it, and a status of `snoozed` would have erased
    // the one it replaced - nobody could say what a woken task goes back
    // to. A day rather than a moment: a task is put down until Monday, not
    // until 09:14.
    "ALTER TABLE tasks ADD COLUMN snoozed_until TEXT;",
    // v28: a project can be retired - taken out of the work for good, with
    // its history kept. The tier `out` was the nearest thing, and it is not
    // this: `out` means "worked on when asked", so the line's skill went on
    // offering the project, the calendar went on giving it a row, and the
    // inbox went on asking about it.
    //
    // A moment rather than a flag, because "since when" is the first thing
    // asked of a retirement; and the decision that says why, by id, so the
    // reason is read from the history rather than kept twice. `SET NULL`
    // on that id leaves the project retired: losing the note of why must
    // not quietly bring a project back.
    //
    // Triggers rather than a check in Rust: the record is written by the
    // CLI, by MCP and by the import, and a project taken out of the work
    // that went on gathering events, sittings, stages and tasks would be
    // back in it by the side door. What it already holds can still be
    // edited - a wish sorted, a task closed - so it can be tidied; nothing
    // new is added. The message names no project because a trigger cannot
    // spell one; the commands that know the name say it first.
    "
    ALTER TABLE projects ADD COLUMN retired_at TEXT;
    ALTER TABLE projects ADD COLUMN retired_by INTEGER REFERENCES events(id) ON DELETE SET NULL;
    CREATE TRIGGER events_not_into_retired BEFORE INSERT ON events
    WHEN (SELECT retired_at FROM projects WHERE id = NEW.project_id) IS NOT NULL
    BEGIN
        SELECT RAISE(ABORT, 'the project is retired: its history reads, but nothing new is recorded against it - `rigger project unretire` brings it back');
    END;
    CREATE TRIGGER sessions_not_into_retired BEFORE INSERT ON sessions
    WHEN (SELECT retired_at FROM projects WHERE id = NEW.project_id) IS NOT NULL
    BEGIN
        SELECT RAISE(ABORT, 'the project is retired: its history reads, but nothing new is recorded against it - `rigger project unretire` brings it back');
    END;
    CREATE TRIGGER versions_not_into_retired BEFORE INSERT ON versions
    WHEN (SELECT retired_at FROM projects WHERE id = NEW.project_id) IS NOT NULL
    BEGIN
        SELECT RAISE(ABORT, 'the project is retired: its history reads, but nothing new is recorded against it - `rigger project unretire` brings it back');
    END;
    CREATE TRIGGER tasks_not_into_retired BEFORE INSERT ON tasks
    WHEN (SELECT retired_at FROM projects WHERE id = NEW.project_id) IS NOT NULL
    BEGIN
        SELECT RAISE(ABORT, 'the project is retired: its history reads, but nothing new is recorded against it - `rigger project unretire` brings it back');
    END;
    ",
    // v29: one line about a project, for the projects whose manifest says
    // nothing. The description has always come from the `Cargo.toml` or
    // `package.json` that publishes the product, and that stays the truth
    // where there is one. A project worked on in a folder with no manifest
    // - a library of texts, a set of notes - had no line at all, and its
    // skill told every session it was "a project recorded in rigger".
    //
    // Nullable, and written only where the manifest is silent: a second
    // copy beside the manifest's would be a second truth, and the first
    // edit to either would make them disagree without saying so.
    "ALTER TABLE projects ADD COLUMN about TEXT;",
    // v30: what the record last accounted for in each file of a hub - the
    // digest of the text an export wrote there, or an import took in.
    //
    // Without it a hub file that differed from the record could mean two
    // opposite things, and `doctor --hubs` could not tell them apart: the
    // record moved on since the export (nothing to lose, export again), or
    // somebody wrote in the file (an edit the next export throws away).
    // Measured on the line's hubs: of 66 files it named, two held an edit.
    // A digest rather than the text: "was this file touched" needs nothing
    // more, and a copy of every hub would double the record for a diff that
    // `export --check` already prints.
    //
    // And the text the record holds, rid of carriage returns. A document
    // read from a CRLF file kept them, and the export, converting the line
    // endings the file used, wrote each one back as `\r\r\n`. The record
    // keeps LF; the ending is a property of the file, applied on the way out.
    "
    CREATE TABLE hub_files (
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        file       TEXT NOT NULL,
        digest     TEXT NOT NULL,
        at         TEXT NOT NULL,
        PRIMARY KEY (project_id, file)
    );
    UPDATE documents SET body = replace(body, char(13) || char(10), char(10)) WHERE instr(body, char(13)) > 0;
    UPDATE documents SET body = rtrim(body, char(13) || char(10) || char(32) || char(9))
        WHERE body <> rtrim(body, char(13) || char(10) || char(32) || char(9));
    UPDATE sessions SET notes = replace(notes, char(13) || char(10), char(10)) WHERE instr(notes, char(13)) > 0;
    UPDATE events SET body = replace(body, char(13) || char(10), char(10)) WHERE instr(body, char(13)) > 0;
    ",
    // v31: the files of a hub that are not texts - kept byte for byte.
    //
    // The record took in every markdown file of a hub by v0.31.0, and a hub
    // still held what lived nowhere else: voice samples beside a research
    // note, the raw scrape a seed list was cut from, the scripts an import
    // was run with, the queries a benchmark was measured on. Moving them
    // into the repositories was the other way out, and the wrong one: they
    // are the owner's material - private by the rule of the line - and a
    // retired project has no repository to move them into.
    //
    // The bytes rather than a path to them: a record that points at a file
    // in the vault is a record that loses it with the vault. The size is
    // not a column - `length(bytes)` is the size, and a second copy of it
    // is a second truth. The digest is one: it is what tells a file on disk
    // that says what the record holds from one somebody has changed, and
    // reading every blob to answer that would read the whole record.
    "
    CREATE TABLE attachments (
        id         INTEGER PRIMARY KEY,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        path       TEXT NOT NULL,
        bytes      BLOB NOT NULL,
        digest     TEXT NOT NULL,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE (project_id, path)
    );
    ",
    // v32: a place in a queue instead of a calendar. A project has a weight,
    // and how often it comes round follows from it; the tiers and rhythms that
    // described a calendar nobody aimed anything at go, and so does the week a
    // version was aimed at.
    "
    ALTER TABLE projects ADD COLUMN weight INTEGER NOT NULL DEFAULT 2;
    UPDATE projects SET weight = CASE tier WHEN 'A' THEN 3 WHEN 'B' THEN 2 WHEN 'C' THEN 1 WHEN 'out' THEN 0 ELSE 2 END;
    ALTER TABLE projects DROP COLUMN rhythm_weeks;
    ALTER TABLE projects DROP COLUMN tier;
    ALTER TABLE versions DROP COLUMN planned_week;
    DELETE FROM settings WHERE key = 'week_toast';
    ",
    // v33: what moves the queue. A wish a neighbour placed can be built, which
    // says more than `sorted` does and has a moment the neighbour can be held
    // to; and it can say that the neighbour's stage is waiting for it.
    "
    ALTER TABLE events ADD COLUMN resolved_at TEXT;
    ALTER TABLE events ADD COLUMN waits INTEGER NOT NULL DEFAULT 0;
    ",
    // v34: a number set for one project, where the record's own is not right
    // for it.
    "
    CREATE TABLE project_settings (
        project_id INTEGER NOT NULL REFERENCES projects (id),
        key        TEXT NOT NULL,
        value      INTEGER NOT NULL,
        PRIMARY KEY (project_id, key)
    );
    ",
    // v35: a shipped version installed for the owner, and deployed. The release
    // engine proved both and could only say so in the text of an event, so
    // "released, not installed" took reading prose to see. What it already said
    // is read out of that text here, once: only its own two sentences, and not
    // what a person wrote about a release in other words.
    "
    ALTER TABLE versions ADD COLUMN installed_at TEXT;
    ALTER TABLE versions ADD COLUMN deployed_at TEXT;
    UPDATE versions SET installed_at = (
        SELECT MIN(e.created_at) FROM events e
         WHERE e.project_id = versions.project_id AND e.kind = 'shipped'
           AND substr(e.body, 1, length(versions.name) + 9) = versions.name || ' went out'
           AND instr(e.body, 'installed from the release and proven by its hash') > 0
    ) WHERE status = 'shipped';
    UPDATE versions SET deployed_at = (
        SELECT MIN(e.created_at) FROM events e
         WHERE e.project_id = versions.project_id AND e.kind = 'shipped'
           AND substr(e.body, 1, length(versions.name) + 9) = versions.name || ' went out'
           AND instr(e.body, 'deployed by turnout') > 0
    ) WHERE status = 'shipped';
    ",
    // v36: the sitting a state line was written in. A line saying where the
    // work stands at the start of a stage was kept apart from the sitting
    // that wrote it, so the sitting's diary had the work and not where it
    // began. Lines read in from a hub belong to no sitting, as before.
    "
    ALTER TABLE state_lines ADD COLUMN session_id INTEGER REFERENCES sessions(id) ON DELETE SET NULL;
    ",
    // v37: the moment a release went out, beside the moment of its commit.
    // `shipped_ts` is the commit the tag points at, which is what a commit is
    // in a release or not by; but a release goes out later - after its CI and
    // its tag - and a blocker said in between was settled by it. The engine's
    // word is when the record learnt it went out, so its first word that the
    // version went out is read out of the text of what it said, once, as v35
    // read the install and the deploy.
    "
    ALTER TABLE versions ADD COLUMN went_out_at TEXT;
    UPDATE versions SET went_out_at = (
        SELECT MIN(e.created_at) FROM events e
         WHERE e.project_id = versions.project_id AND e.kind = 'shipped'
           AND substr(e.body, 1, length(versions.name) + 9) = versions.name || ' went out'
    ) WHERE status = 'shipped';
    ",
    // v38: a tie is held one way round. A donor is a consumer written from the
    // other end, and a pair reads the same in either order, but the row kept
    // them as typed - so `link add widget gadget --kind donor` beside `gadget
    // widget --kind consumer` was a second row for one tie, and the index that
    // says a link exists once could not see it. Every tie is now kept as a
    // consumer, or as a pair with the lower project id first, and the table
    // refuses any other shape: a double from the far end cannot be written.
    // Rows are rewritten under their own ids, which the list prints and
    // `link remove` takes; of two rows that turn out to be one tie the older
    // is kept, with the other's note if it had none.
    "
    CREATE TEMP TABLE links_turned AS
    SELECT id,
           CASE kind WHEN 'donor' THEN 'consumer' ELSE kind END AS kind,
           CASE WHEN kind = 'donor' OR (kind = 'pair' AND from_project > to_project) THEN to_project ELSE from_project END AS from_project,
           CASE WHEN kind = 'donor' OR (kind = 'pair' AND from_project > to_project) THEN to_version ELSE from_version END AS from_version,
           CASE WHEN kind = 'donor' OR (kind = 'pair' AND from_project > to_project) THEN from_project ELSE to_project END AS to_project,
           CASE WHEN kind = 'donor' OR (kind = 'pair' AND from_project > to_project) THEN from_version ELSE to_version END AS to_version,
           note, created_at
      FROM links;
    DROP TABLE links;
    CREATE TABLE links (
        id             INTEGER PRIMARY KEY,
        kind           TEXT NOT NULL CHECK (kind IN ('pair', 'consumer')),
        from_project   INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        from_version   INTEGER REFERENCES versions(id) ON DELETE SET NULL,
        to_project     INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        to_version     INTEGER REFERENCES versions(id) ON DELETE SET NULL,
        note           TEXT,
        created_at     TEXT NOT NULL,
        CHECK (from_project <> to_project),
        CHECK (kind = 'consumer' OR from_project < to_project)
    );
    CREATE INDEX links_by_from ON links (from_project);
    CREATE INDEX links_by_to ON links (to_project);
    CREATE UNIQUE INDEX links_once ON links (
        kind, from_project, COALESCE(from_version, -1), to_project, COALESCE(to_version, -1)
    );
    INSERT OR IGNORE INTO links (id, kind, from_project, from_version, to_project, to_version, note, created_at)
    SELECT id, kind, from_project, from_version, to_project, to_version, note, created_at FROM links_turned ORDER BY id;
    UPDATE links SET note = (
        SELECT t.note FROM links_turned t
         WHERE t.note IS NOT NULL AND t.kind = links.kind
           AND t.from_project = links.from_project AND COALESCE(t.from_version, -1) = COALESCE(links.from_version, -1)
           AND t.to_project = links.to_project AND COALESCE(t.to_version, -1) = COALESCE(links.to_version, -1)
         ORDER BY t.id LIMIT 1
    ) WHERE note IS NULL;
    DROP TABLE links_turned;
    ",
    // v39: what a consumer reads of the project it draws on, and whether it
    // reads it yet.
    //
    // A tie in the record named no package, so a breaking release of its
    // supplier moved its consumer whatever the release changed: a change to
    // one command moved every project that reads another, and a tie written
    // for a reading still to be built moved its consumer for a release it
    // could not have been touched by. Now a tie can name what it reads -
    // commit scopes, or paths of the supplier's repository - the way a
    // package names its directory, and can say its reading is still to come.
    //
    // A table of its own for the areas rather than a list in a column: an
    // area is said once per tie and never empty, and the schema holds both.
    // Only a consumer reads: a pair is two halves of one capability, and the
    // trigger refuses an area on one for the same reason the links table
    // refuses a donor - it is written by the CLI and by MCP.
    //
    // `waits` is the reading no version of the consumer names yet. A reading
    // a version names is anchored there instead - the consumer's end of the
    // tie - and waits until that version is out, which needs nobody to come
    // back and say so; the check keeps the two from being said at once, so a
    // tie cannot go on waiting past the release that brought its reading.
    "
    ALTER TABLE links ADD COLUMN waits INTEGER NOT NULL DEFAULT 0
        CHECK (waits IN (0, 1) AND (waits = 0 OR (kind = 'consumer' AND from_version IS NULL)));
    CREATE TABLE link_reads (
        link_id INTEGER NOT NULL REFERENCES links(id) ON DELETE CASCADE,
        area    TEXT NOT NULL CHECK (length(area) > 0 AND area = trim(area) AND instr(area, ',') = 0),
        PRIMARY KEY (link_id, area)
    );
    CREATE TRIGGER link_reads_only_a_consumer BEFORE INSERT ON link_reads
    WHEN (SELECT kind FROM links WHERE id = NEW.link_id) IS NOT 'consumer'
    BEGIN
        SELECT RAISE(ABORT, 'only a consumer reads what it draws on: a pair is two halves of one capability');
    END;
    ",
    // v40: the early builds of a version that is not out yet.
    //
    // `v2.0.0-alpha.1` has the numbers of `v2.0.0`, and versions are matched
    // by their numbers, so its tag shipped the milestone it was a step
    // towards. An early build is a fact of its own: it went out, on a day, and
    // the version it leads to goes on being built.
    //
    // A table of its own rather than a row among the versions, with a status
    // every reader of a version would have to remember to leave out. Which
    // version it leads to is what its name says, so no column repeats it.
    "
    CREATE TABLE early_builds (
        id         INTEGER PRIMARY KEY,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        name       TEXT NOT NULL,
        shipped_at TEXT NOT NULL,
        shipped_ts TEXT NOT NULL,
        source     TEXT NOT NULL CHECK (source IN ('tag', 'release')),
        UNIQUE (project_id, name)
    );
    CREATE TRIGGER early_builds_not_into_retired BEFORE INSERT ON early_builds
    WHEN (SELECT retired_at FROM projects WHERE id = NEW.project_id) IS NOT NULL
    BEGIN
        SELECT RAISE(ABORT, 'the project is retired: its history reads, but nothing new is recorded against it - `rigger project unretire` brings it back');
    END;
    ",
    // v41: whom a blocker waits for, and when somebody last looked at it.
    //
    // A blocker kept its project out of the queue for as long as nobody
    // cleared it, and one whose cause had gone the same day kept it out for
    // four weeks. What waits for a service ends by itself and has to be looked
    // at again; what waits for the owner does not, and belongs in the inbox.
    //
    // One still open from before says neither. It is taken as waiting for a
    // service: wrong, that costs one look, where the other mistake would leave
    // the project out until somebody noticed.
    "
    ALTER TABLE events ADD COLUMN waits_for TEXT CHECK (waits_for IN ('owner', 'service'));
    ALTER TABLE events ADD COLUMN looked_at TEXT;
    UPDATE events SET waits_for = 'service' WHERE kind = 'blocker';
    CREATE TRIGGER events_blocker_says_whom BEFORE INSERT ON events
    WHEN NEW.kind = 'blocker' AND NEW.waits_for IS NULL
    BEGIN
        SELECT RAISE(ABORT, 'a blocker says whom it waits for: the owner or a service');
    END;
    ",
    // v42: themes, the level of a plan between a version and its lines.
    //
    // A line of a plan was the only thing smaller than a version, so what
    // belongs together - one thing, done in one sitting - was told by the
    // order of the lines and by whoever remembered it.
    //
    // A theme names no version: its lines have one. Two answers to one
    // question come apart the first time a line moves on without the rest.
    "
    CREATE TABLE themes (
        id         INTEGER PRIMARY KEY,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        title      TEXT NOT NULL CHECK (trim(title) <> '')
    );
    ALTER TABLE tasks ADD COLUMN theme_id INTEGER REFERENCES themes(id) ON DELETE SET NULL;
    CREATE INDEX tasks_by_theme ON tasks(theme_id) WHERE theme_id IS NOT NULL;
    CREATE TRIGGER themes_not_into_retired BEFORE INSERT ON themes
    WHEN (SELECT retired_at FROM projects WHERE id = NEW.project_id) IS NOT NULL
    BEGIN
        SELECT RAISE(ABORT, 'the project is retired: its history reads, but nothing new is recorded against it - `rigger project unretire` brings it back');
    END;
    CREATE TRIGGER themes_of_the_same_project BEFORE UPDATE OF theme_id ON tasks
    WHEN NEW.theme_id IS NOT NULL AND (SELECT project_id FROM themes WHERE id = NEW.theme_id) <> NEW.project_id
    BEGIN
        SELECT RAISE(ABORT, 'a theme belongs to one project, and this line to another');
    END;
    ",
    // v43: milestones, and the second line a project builds.
    //
    // A major version was a stage like any other, and when it was ready was
    // written in its prose, where nothing could count what was still missing.
    // A condition is a state and not a day, so what is kept is when somebody
    // saw it met.
    //
    // Which milestone is the alpha is the project's to say, in one place: a
    // mark on each version could have been on two.
    //
    // What nobody has given a place in the order - a milestone that waits for
    // its turn, an event, a reserve of small things - stood in the plan under
    // a number made up for it, and the numbers promised an order nobody had
    // decided on. It waits outside the plan now, under its title.
    "
    ALTER TABLE versions ADD COLUMN promise TEXT CHECK (trim(promise) <> '');
    CREATE TABLE later (
        id         INTEGER PRIMARY KEY,
        project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        kind       TEXT NOT NULL CHECK (kind IN ('candidate', 'event', 'reserve')),
        title      TEXT NOT NULL CHECK (trim(title) <> ''),
        notes      TEXT,
        promise    TEXT CHECK (trim(promise) <> ''),
        position   INTEGER NOT NULL,
        done_at    TEXT CHECK (done_at IS NULL OR kind = 'event')
    );
    CREATE UNIQUE INDEX later_by_title ON later(project_id, title) WHERE done_at IS NULL;
    CREATE TRIGGER later_not_into_retired BEFORE INSERT ON later
    WHEN (SELECT retired_at FROM projects WHERE id = NEW.project_id) IS NOT NULL
    BEGIN
        SELECT RAISE(ABORT, 'the project is retired: its history reads, but nothing new is recorded against it - `rigger project unretire` brings it back');
    END;
    ALTER TABLE tasks ADD COLUMN later_id INTEGER REFERENCES later(id) ON DELETE SET NULL;
    CREATE INDEX tasks_by_later ON tasks(later_id) WHERE later_id IS NOT NULL;
    CREATE TRIGGER tasks_wait_or_are_planned BEFORE UPDATE OF version_id, later_id ON tasks
    WHEN NEW.version_id IS NOT NULL AND NEW.later_id IS NOT NULL
    BEGIN
        SELECT RAISE(ABORT, 'a task stands in the plan or waits outside it, and not both');
    END;
    CREATE TABLE conditions (
        id         INTEGER PRIMARY KEY,
        version_id INTEGER REFERENCES versions(id) ON DELETE CASCADE,
        later_id   INTEGER REFERENCES later(id) ON DELETE CASCADE,
        body       TEXT NOT NULL CHECK (trim(body) <> ''),
        position   INTEGER NOT NULL,
        met_at     TEXT,
        CHECK ((version_id IS NULL) <> (later_id IS NULL)),
        UNIQUE (version_id, body),
        UNIQUE (later_id, body)
    );
    ALTER TABLE projects ADD COLUMN alpha_id INTEGER REFERENCES versions(id) ON DELETE SET NULL;
    CREATE TRIGGER projects_alpha_is_its_own BEFORE UPDATE OF alpha_id ON projects
    WHEN NEW.alpha_id IS NOT NULL AND (SELECT project_id FROM versions WHERE id = NEW.alpha_id) <> NEW.id
    BEGIN
        SELECT RAISE(ABORT, 'a project builds a version of its own as its alpha');
    END;
    ",
    // v44: the release a version went out in, when it was not its own.
    //
    // Two versions can wait for one release and go out together under one tag.
    // The record knew of the tag and of a version closed without one, and
    // asked for the missing tag for ever.
    "
    ALTER TABLE versions ADD COLUMN shipped_in INTEGER REFERENCES versions(id) ON DELETE SET NULL;
    CREATE TRIGGER versions_go_out_in_their_own BEFORE UPDATE OF shipped_in ON versions
    WHEN NEW.shipped_in IS NOT NULL
         AND (NEW.shipped_in = NEW.id OR (SELECT project_id FROM versions WHERE id = NEW.shipped_in) <> NEW.project_id)
    BEGIN
        SELECT RAISE(ABORT, 'a version goes out in another version of the same project');
    END;
    ",
    // v45: the moment a piece of a hub's prose was last changed.
    //
    // A document has had its day since the record held one; a preamble had
    // none, and one went on stating a cancelled rule for a year with nothing
    // on any screen to say how old it was.
    //
    // Null means the record does not know, and that is what every piece it
    // already holds says: the day of this migration is not the day anybody
    // wrote them, and no other column tells it. A piece gets its day the
    // next time it changes.
    "
    ALTER TABLE hub_prose ADD COLUMN updated_at TEXT;
    ",
    // v46: what a question asks of the owner, and the mockups they look at.
    //
    // A question was a paragraph: the choices, the advice and what an answer
    // lets through were somewhere in it, and a list of questions could be read
    // but not answered from.
    //
    // A theme with a screen in it begins with a mockup and goes into code on
    // the owner's word. Whether it is still to be drawn, waits or was approved
    // is not kept: it follows from the picture, the question about it and the
    // answer, and a state beside them would be a second account of the same.
    "
    CREATE TABLE asks (
        event_id      INTEGER PRIMARY KEY REFERENCES events(id) ON DELETE CASCADE,
        kind          TEXT NOT NULL CHECK (kind IN ('decide', 'look', 'give', 'check')),
        advice        TEXT CHECK (trim(advice) <> ''),
        put_off_until TEXT
    );
    CREATE TABLE ask_lines (
        event_id INTEGER NOT NULL REFERENCES asks(event_id) ON DELETE CASCADE,
        what     TEXT NOT NULL CHECK (what IN ('option', 'opens')),
        position INTEGER NOT NULL,
        body     TEXT NOT NULL CHECK (trim(body) <> ''),
        PRIMARY KEY (event_id, what, position),
        UNIQUE (event_id, what, body)
    );
    CREATE TABLE mockups (
        theme_id    INTEGER PRIMARY KEY REFERENCES themes(id) ON DELETE CASCADE,
        url         TEXT CHECK (trim(url) <> ''),
        asked       INTEGER REFERENCES events(id) ON DELETE SET NULL,
        approved_at TEXT,
        CHECK (url IS NOT NULL OR (asked IS NULL AND approved_at IS NULL))
    );
    CREATE INDEX mockups_by_question ON mockups(asked) WHERE asked IS NOT NULL;
    ",
    // v47: a sitting is found by its times without reading its diary.
    //
    // Every closed task asks which sitting it was closed in. With no index
    // each of them read every sitting of its project, and a sitting's row
    // holds its diary, which lies on pages of its own: on a record of a
    // thousand sittings the queue took eleven seconds to answer.
    "
    CREATE INDEX sessions_by_time ON sessions (project_id, started_at, ended_at);
    ",
    // v48: how the checks of a project's main branch stand, as GitHub last said.
    //
    // A red check was seen by whoever opened the page of the repository, and a
    // session began by adding to a branch that did not build. What it stands
    // at follows from the rows and is not kept: something failed, or not every
    // check is done, or they all passed.
    "
    CREATE TABLE checks (
        project_id  INTEGER PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
        branch      TEXT NOT NULL,
        commit_hash TEXT NOT NULL,
        subject     TEXT NOT NULL,
        done        INTEGER NOT NULL,
        total       INTEGER NOT NULL,
        red_since   TEXT,
        read_at     TEXT NOT NULL,
        CHECK (done BETWEEN 0 AND total)
    );
    CREATE TABLE failed_checks (
        project_id INTEGER NOT NULL REFERENCES checks(project_id) ON DELETE CASCADE,
        position   INTEGER NOT NULL,
        workflow   TEXT,
        job        TEXT NOT NULL,
        how        TEXT NOT NULL CHECK (how IN ('failed', 'cancelled', 'timed-out')),
        url        TEXT,
        PRIMARY KEY (project_id, position)
    );
    ",
    // v49: when a commit was authored, beside its hash. A rebase or a filter over
    // the history gives a commit another hash, and by the hash alone the record
    // took each for another change: one filter left a project with a hundred of
    // them twice. The author's moment is what a rewrite leaves alone. Nothing
    // where it was not kept; `sync` fills it in from git.
    "
    ALTER TABLE events ADD COLUMN authored_at TEXT;
    ALTER TABLE task_commits ADD COLUMN authored_at TEXT;
    ",
    // v50: what a document said before each edit, and whose edit it was.
    //
    // The vaults these texts came from were never under version control, and
    // neither was the record: an edit replaced the text, and the one before it
    // lived on in a backup if at all. The text a document has stays where it was
    // and the ones it had stand beside it, so that neither is a copy of the
    // other. A trigger puts them there: whoever writes a document, today or in a
    // later version, cannot forget to.
    "
    ALTER TABLE documents ADD COLUMN written_by TEXT CHECK (written_by IN ('person', 'assistant', 'hub'));
    CREATE TABLE earlier_texts (
        id          INTEGER PRIMARY KEY,
        document_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
        title       TEXT NOT NULL,
        body        TEXT NOT NULL,
        written_at  TEXT NOT NULL,
        written_by  TEXT CHECK (written_by IN ('person', 'assistant', 'hub'))
    );
    CREATE INDEX earlier_texts_by_document ON earlier_texts (document_id, id);
    CREATE TRIGGER documents_keep_earlier BEFORE UPDATE OF title, body ON documents
    WHEN old.title <> new.title OR old.body <> new.body BEGIN
        INSERT INTO earlier_texts (document_id, title, body, written_at, written_by)
        VALUES (old.id, old.title, old.body, old.updated_at, old.written_by);
    END;
    ",
    // v51: the checks of the branch a milestone is built in, beside those of the
    // main one. A red alpha was found out when its build was due, as a red main
    // branch had been before v48. And a check that was stopped is no longer one
    // that failed: it is kept as it ended, with those that did not pass, and a
    // branch with nothing worse has never been red.
    "
    CREATE TABLE branch_checks (
        project_id  INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
        branch      TEXT NOT NULL,
        main        INTEGER NOT NULL CHECK (main IN (0, 1)),
        commit_hash TEXT NOT NULL,
        subject     TEXT NOT NULL,
        done        INTEGER NOT NULL,
        total       INTEGER NOT NULL,
        red_since   TEXT,
        read_at     TEXT NOT NULL,
        PRIMARY KEY (project_id, branch),
        CHECK (done BETWEEN 0 AND total)
    );
    CREATE TABLE unpassed_checks (
        project_id INTEGER NOT NULL,
        branch     TEXT NOT NULL,
        position   INTEGER NOT NULL,
        workflow   TEXT,
        job        TEXT NOT NULL,
        how        TEXT NOT NULL CHECK (how IN ('failed', 'cancelled', 'timed-out')),
        url        TEXT,
        PRIMARY KEY (project_id, branch, position),
        FOREIGN KEY (project_id, branch) REFERENCES branch_checks(project_id, branch) ON DELETE CASCADE
    );
    INSERT INTO branch_checks (project_id, branch, main, commit_hash, subject, done, total, red_since, read_at)
    SELECT c.project_id, c.branch, 1, c.commit_hash, c.subject, c.done, c.total,
           CASE WHEN EXISTS (SELECT 1 FROM failed_checks f WHERE f.project_id = c.project_id)
                 AND NOT EXISTS (SELECT 1 FROM failed_checks f WHERE f.project_id = c.project_id AND f.how <> 'cancelled')
                THEN NULL ELSE c.red_since END,
           c.read_at
      FROM checks c;
    INSERT INTO unpassed_checks (project_id, branch, position, workflow, job, how, url)
    SELECT f.project_id, c.branch, f.position, f.workflow, f.job, f.how, f.url
      FROM failed_checks f JOIN checks c ON c.project_id = f.project_id;
    DROP TABLE failed_checks;
    DROP TABLE checks;
    ",
    // Every list of a project's versions counts the tasks of each: without
    // this the whole table was read twice for every version.
    "CREATE INDEX tasks_by_version ON tasks(version_id) WHERE version_id IS NOT NULL;",
    // What git said when a project's history was last read, and what it was
    // written against: while neither has changed there is nothing to read. And
    // the paths a breaking commit touched, which it will never change. The task
    // a project closed last is asked for on every screen that knows whose turn
    // it is.
    "
    ALTER TABLE projects ADD COLUMN git_read TEXT;
    ALTER TABLE events ADD COLUMN commit_paths TEXT;
    CREATE INDEX tasks_by_project ON tasks(project_id, status, closed_at);
    ",
    // What a record said before it was put right. The event keeps its id, its
    // day and what it is about, so whatever names it names the truth.
    "
    CREATE TABLE corrections (
        id           INTEGER PRIMARY KEY,
        event_id     INTEGER NOT NULL REFERENCES events(id) ON DELETE CASCADE,
        said         TEXT NOT NULL,
        author       TEXT NOT NULL,
        corrected_at TEXT NOT NULL
    );
    CREATE INDEX corrections_by_event ON corrections(event_id);
    ",
    // Which record this is: a folder that holds the copies of several tells
    // them apart by it. A copy has the name of what it is a copy of, and the
    // settings of the profile, which are in a file beside the database.
    "
    CREATE TABLE identity (name TEXT NOT NULL, settings TEXT);
    INSERT INTO identity (name) VALUES (lower(hex(randomblob(4))));
    ",
    // 56: whose sitting it is. An assistant names the conversation it is in to
    // every program it starts, and what it writes about a neighbour belongs to
    // the sitting of that conversation.
    "
    ALTER TABLE sessions ADD COLUMN conversation TEXT;
    ",
    // 57: where the owner has to be to answer - a computer, a room, a device -
    // so that one who is there finds every question of that place. And the
    // question another was put into: it is asked there now.
    "
    ALTER TABLE asks ADD COLUMN place TEXT CHECK (trim(place) <> '');
    ALTER TABLE asks ADD COLUMN within INTEGER REFERENCES events(id) ON DELETE SET NULL;
    CREATE INDEX asks_within ON asks(within) WHERE within IS NOT NULL;
    ",
    // 58: what a release is called in its repository, where that is not what
    // the version is called here: `1.60.0`, `jq-1.8.2`. And a stage read from
    // `(as v0.4.1)` is not called `v0.4.1)`.
    "
    ALTER TABLE versions ADD COLUMN tag TEXT;
    UPDATE OR IGNORE versions SET name = rtrim(name, ')],;:.') WHERE name <> rtrim(name, ')],;:.');
    ",
    // 59: what a decision is the answer to. An answer used to be kept as the
    // question with the answer under it, so every list of decisions showed the
    // question again; now the decision is what was said, and it knows of what.
    // Found by the moment: an answer is written as its question closes. Walking
    // the decisions for the texts took seventeen seconds on a grown record.
    "
    ALTER TABLE events ADD COLUMN answers INTEGER REFERENCES events(id) ON DELETE SET NULL;
    CREATE INDEX events_by_answered ON events(answers) WHERE answers IS NOT NULL;
    CREATE TEMP TABLE said AS
        SELECT given.id AS decision, max(asked.id) AS asked
        FROM events asked CROSS JOIN events given
        WHERE asked.kind IN ('answered', 'sorted', 'cleared', 'returned')
          AND given.project_id = asked.project_id
          AND given.created_at BETWEEN asked.resolved_at AND strftime('%Y-%m-%dT%H:%M:%SZ', asked.resolved_at, '+5 seconds')
          AND given.kind = 'decision'
          AND length(given.body) > length(asked.body) + 2
          AND substr(given.body, 1, length(asked.body) + 2) = asked.body || char(10) || char(10)
        GROUP BY given.id;
    UPDATE events SET answers = (SELECT asked FROM said WHERE decision = events.id)
        WHERE id IN (SELECT decision FROM said);
    DROP TABLE said;
    UPDATE events SET body = (
        SELECT answer_to(substr(events.body, length(asked.body) + 3), asked.kind, asked.id, asked.body)
        FROM events asked WHERE asked.id = events.answers)
    WHERE answers IS NOT NULL;
    ",
    // 60: the card a sitting is about, where it is about one: a desk has a
    // sitting on each of its cards, and not one on all of them. And whether a
    // card's branch has nothing of its own, its tip being the commit it was
    // made from. And the oldest schema whose programs may work on the record,
    // for one that finds it newer than itself.
    "
    ALTER TABLE sessions ADD COLUMN task_id INTEGER REFERENCES tasks(id) ON DELETE SET NULL;
    ALTER TABLE task_branches ADD COLUMN empty INTEGER NOT NULL DEFAULT 0;
    CREATE TABLE open_to (schema INTEGER NOT NULL);
    INSERT INTO open_to (schema) VALUES (60);
    ",
];
