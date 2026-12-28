//! The command line: what a person or an assistant types, and how clap reads it.

use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{CommandFactory, Parser, Subcommand};
use std::path::PathBuf;

use crate::commands::profile::KEEP_BACKUPS;
use crate::context;
use crate::db::LaterKind;
use crate::link;
use crate::profile;
use crate::tray;

/// Reads the id of an event. An id is one count across the record, so nothing
/// but the id is asked for: a project named beside it, as was the form before
/// v0.55.0, is refused with the form there is.
fn event_id(word: &str) -> Result<i64, String> {
    word.parse()
        .map_err(|_| "an id is a number, as the packet lists it in brackets, and says which project it is of by itself: name no project".to_string())
}

#[derive(Parser)]
#[command(name = "rigger", version, about, long_about = None)]
pub(crate) struct Cli {
    #[command(subcommand)]
    pub(crate) command: Option<Command>,
    /// Print what the command shows or wrote as JSON, one document on stdout
    #[arg(long, global = true)]
    pub(crate) json: bool,
}

#[derive(Subcommand)]
pub(crate) enum Command {
    /// Create the database and the default profile
    Init,
    /// Add, list and show projects
    Project {
        #[command(subcommand)]
        command: Option<ProjectCommand>,
    },
    /// Read a notes hub into versions, tasks and events
    Import {
        /// Project name
        project: String,
        /// Directory of the hub to read; the one the record knows when omitted
        #[arg(long, conflicts_with = "answers")]
        hub: Option<PathBuf>,
        /// A questionnaire the owner answered, as JSON: its choices become decisions and wishes
        #[arg(long, value_name = "FILE")]
        answers: Option<PathBuf>,
        /// Say what would be recorded, and write nothing
        #[arg(long)]
        check: bool,
    },
    /// Switch, list and add profiles: one record per way of working
    Profile {
        #[command(subcommand)]
        command: Option<ProfileCommand>,
    },
    /// Task cards: make, find and show them, take them from kasl's inbox, give a task a status
    Task {
        #[command(subcommand)]
        command: Option<TaskCommand>,
    },
    /// A card's tray: the material that arrives for a task, and where it goes once sorted
    Tray {
        #[command(subcommand)]
        command: Option<TrayCommand>,
    },
    /// Record every repository under a directory, with its hub and its tags
    Adopt {
        /// Directory whose children are repositories; the profile's roots when omitted
        root: Option<PathBuf>,
        /// Directory whose children are hubs, one per project name; the profile's when omitted
        #[arg(long)]
        hubs: Option<PathBuf>,
        /// Say what would be recorded, and write nothing
        #[arg(long)]
        check: bool,
    },
    /// Write the assistant's one skill for every project, from a template and the record
    Skill {
        /// Write it into the assistant's skills directory instead of printing it
        #[arg(long)]
        install: bool,
        /// Write it under this directory instead; implies --install
        #[arg(long, value_name = "DIR")]
        dir: Option<PathBuf>,
        /// Overwrite a skill file that was written by hand
        #[arg(long)]
        replace: bool,
        /// Read the template from this file instead of the data directory
        #[arg(long, value_name = "FILE")]
        template: Option<PathBuf>,
        /// Print the built-in template, to start one of your own from
        #[arg(long)]
        print_template: bool,
    },
    /// The project's screen: what it is, where it stands, what it has written
    Show {
        /// Project name; the project of the current directory when omitted
        project: Option<String>,
    },
    /// Print what an assistant needs to start a session on a project
    Context {
        /// Project name; the project of the current directory when omitted
        project: Option<String>,
        /// Show what each section of the packet costs
        #[arg(long)]
        explain: bool,
        /// Token budget for the packet
        #[arg(long, default_value_t = context::DEFAULT_BUDGET)]
        budget: usize,
    },
    /// Record an event: a decision, a finding, a pitfall, a change, a next step
    Note {
        /// Project name
        project: String,
        /// What happened, or `-` to read it from standard input; a release may leave it out and be described by its flags
        text: Option<String>,
        /// Kind of event
        #[arg(long, value_name = "KIND", default_value = "finding")]
        kind: NoteKind,
        /// The principle this decision stands on
        #[arg(long, value_name = "NAME")]
        principle: Option<String>,
        /// The tag a release went out under
        #[arg(long, value_name = "TAG")]
        tag: Option<String>,
        /// The release was published with its archives
        #[arg(long)]
        release: bool,
        /// A registry the release reached; repeat for each
        #[arg(long = "registry", value_name = "NAME")]
        registries: Vec<String>,
        /// The release was installed for the owner
        #[arg(long)]
        installed: bool,
        /// The release was deployed
        #[arg(long)]
        deployed: bool,
        /// Whom a blocker waits for; one that waits for a service comes back to the queue in a few days to be looked at again
        #[arg(long, value_name = "WHOM")]
        waits_for: Option<crate::blocker::WaitsFor>,
    },
    /// Ask the owner something only they can settle; it waits in the inbox until answered
    Ask {
        /// Project name
        project: String,
        /// The question, with enough around it to be answered cold, or `-` to read it from standard input
        text: String,
        /// What it asks of the owner; a choice unless said otherwise
        #[arg(long, value_name = "KIND")]
        kind: Option<crate::db::AskKind>,
        /// An answer to choose from; repeat for each
        #[arg(long = "option", value_name = "ANSWER")]
        options: Vec<String>,
        /// Which answer you would take, and why
        #[arg(long, value_name = "TEXT")]
        advice: Option<String>,
        /// What an answer lets through; repeat for each
        #[arg(long, value_name = "TEXT")]
        opens: Vec<String>,
        /// The day the answer is needed by: 2026-09-25, tomorrow, +3d, friday
        #[arg(long, value_name = "DAY")]
        due: Option<String>,
    },
    /// Work on what comes next: the project, its stage, your assistant started on it
    Go {
        /// Work on this project instead of the one that comes next
        project: Option<String>,
        /// Go past the projects left unfinished, to the next one with nothing left over
        #[arg(long)]
        force: bool,
    },
    /// Read tags and commits into facts: what shipped, and what has happened since
    Sync {
        /// Project name; every project when omitted
        project: Option<String>,
    },
    /// Questions waiting for your answer, across every project
    Inbox {
        /// Project name; every project when omitted
        project: Option<String>,
    },
    /// The morning of the line: what goes out, what is red, what comes next, and where every project stands
    Today,
    /// What moved lately, five lines per project
    Digest {
        /// Project name; every project that moved when omitted
        project: Option<String>,
        /// How far back to look, as days: 7d, 30d
        #[arg(long, default_value = "7d")]
        since: String,
        /// Write the digest into this markdown note - a daily note, say - instead of printing it
        #[arg(long, value_name = "FILE")]
        md: Option<PathBuf>,
    },
    /// Search the record: where was this decided, when was that fixed
    #[command(alias = "search")]
    Find {
        /// What to look for, one word or several; FTS5 syntax, so `budget OR packet` works. Without it, the newest events
        query: Option<String>,
        /// The words after the first
        #[arg(hide = true)]
        more: Vec<String>,
        /// Only this project
        #[arg(long)]
        project: Option<String>,
        /// Only this kind of event; may be given more than once
        #[arg(long, value_name = "KIND")]
        kind: Vec<String>,
        /// Only what was recorded on this day or after: 2026-11-06, or back from today - 30d, 4w
        #[arg(long)]
        since: Option<String>,
        /// How many results to show
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// What led to a version, to a task, or to a project as it is: what was decided, found and hit
    Why {
        /// Project name, or a task: the id `plan` lists or a card's key. Omitted when reading a principle across the line
        #[arg(value_name = PROJECT_OR_TASK)]
        project: Option<String>,
        /// Version, as the record spells it; without one, a project's decisions by version and theme, the latest of them
        version: Option<String>,
        /// Every decision of the project, from the first
        #[arg(long, requires = "project", conflicts_with_all = ["version", "principle", "principles"])]
        all: bool,
        /// Read one principle across every project instead of one version
        #[arg(long, value_name = "NAME")]
        principle: Option<String>,
        /// List the principles the record has used
        #[arg(long)]
        principles: bool,
    },
    /// One version whole, and adding stages to the plan
    #[command(alias = "plan")]
    Version {
        #[command(subcommand)]
        command: Option<VersionCommand>,
    },
    /// What a major version promises, when it is ready, and which one is the alpha
    Milestone {
        #[command(subcommand)]
        command: MilestoneCommand,
    },
    /// What waits outside the plan: milestones, events and a reserve of small things
    Later {
        #[command(subcommand)]
        command: Option<LaterCommand>,
    },
    /// Which tasks of a plan make up one theme: one coherent thing, done in one turn
    Theme {
        #[command(subcommand)]
        command: ThemeCommand,
    },
    /// What comes next: every project in the order it gets a turn, and why
    Queue {
        #[command(subcommand)]
        command: Option<QueueCommand>,
        /// Project name, to see its place alone; the whole order when omitted
        #[arg(conflicts_with = "ahead")]
        project: Option<String>,
        /// Play it forward this many turns: who comes when, and on which stage
        #[arg(long, value_name = "TURNS", num_args = 0..=1, default_missing_value = "40")]
        ahead: Option<usize>,
    },
    /// How often each project comes round: `rigger priority sample up`, `rigger priority sample 6`
    Priority {
        /// Project name; every project's weight when omitted
        project: Option<String>,
        /// `up`, `down`, or a weight: 3 comes round three times as often as 1, 0 leaves the queue
        change: Option<String>,
    },
    /// How much of each plan is left, and whether a turn should start by growing or sorting it
    #[command(args_conflicts_with_subcommands = true)]
    Tail {
        #[command(subcommand)]
        command: Option<TailCommand>,
        /// Project name; every project when omitted
        project: Option<String>,
    },
    /// Whose turn it is to be refactored, one at a time across the line
    Refactor {
        #[command(subcommand)]
        command: Option<RefactorCommand>,
    },
    /// Big ideas waiting for your answer, asked about together
    Ideas {
        #[command(subcommand)]
        command: Option<IdeasCommand>,
        /// Project name; every project when omitted
        project: Option<String>,
    },
    /// The numbers you can set: how plans grow, and when
    Config {
        /// The setting; every setting when omitted
        key: Option<String>,
        /// Its new value
        value: Option<i64>,
        /// For this project alone
        #[arg(long)]
        project: Option<String>,
        /// Take the value away, back to what stood before it
        #[arg(long, conflicts_with = "value", requires = "key")]
        clear: bool,
    },
    /// Open and close a sitting, so its events belong together
    Session {
        #[command(subcommand)]
        command: SessionCommand,
    },
    /// Write a hub back out of the record
    Export {
        /// Project name; omitted with --line or --all
        #[arg(required_unless_present_any = ["line", "all"], conflicts_with_all = ["line", "all"])]
        project: Option<String>,
        /// Directory of the hub to write; the one the record knows when omitted
        #[arg(long, conflicts_with_all = ["line", "all"])]
        hub: Option<PathBuf>,
        /// Write every hub the record knows, each where it lies, making the ones that are gone
        #[arg(long, conflicts_with = "line")]
        all: bool,
        /// Write the line's public registry instead of a hub
        #[arg(long)]
        line: bool,
        /// Where the registry goes; standard output when omitted
        #[arg(long, value_name = "FILE", requires = "line")]
        to: Option<PathBuf>,
        /// Say what would change without writing anything
        #[arg(long)]
        check: bool,
        /// Take over files written by hand, so the record owns them from now on
        #[arg(long)]
        adopt: bool,
        /// Also write the handwritten texts and the kept files back out: vision, rituals, research, attachments
        #[arg(long)]
        docs: bool,
        /// Stop writing the hub, once the record is found to hold every file in it
        #[arg(long, conflicts_with_all = ["hub", "line", "adopt", "docs"])]
        forget: bool,
    },
    /// Connect your coding assistant: the record, the MCP server, the skill, the hook that closes a sitting
    Connect,
    /// Serve the record over MCP, on stdin and stdout
    Mcp,
    /// Read one recorded event whole: a wish, a question, a decision the packet shortened
    Event {
        /// Ids of the events, as the packet, the queue or a search lists them in brackets
        #[arg(value_parser = event_id, required = true, value_name = "ID")]
        ids: Vec<i64>,
    },
    /// Answer a question, sort a wish or clear a blocker, so it leaves the packet
    Resolve {
        /// Id of the question, wish or blocker, as the packet lists it
        #[arg(value_parser = event_id)]
        id: i64,
        /// The answer, or `-` to read it from standard input; a question answered this way becomes a decision
        answer: Option<String>,
        /// A neighbour's order is built, not only sorted into the plan: the neighbour moves up once it has waited its share. Words beside it say what was built
        #[arg(long)]
        built: bool,
        /// The blocker was looked at and still stands: it stays open, and its project out of the queue
        #[arg(long, conflicts_with_all = ["answer", "built"])]
        still: bool,
        /// Answer with an option of the question, by its number; words beside it are added to it
        #[arg(long, value_name = "N", conflicts_with_all = ["built", "still"])]
        option: Option<usize>,
        /// The mockup the question asks about will do: its themes may go into code
        #[arg(long, conflicts_with_all = ["built", "still", "option"])]
        approve: bool,
        /// Not now: the question is out of the inbox until this day
        #[arg(long, value_name = "DAY", conflicts_with_all = ["answer", "built", "still", "option", "approve"])]
        later: Option<String>,
    },
    /// Record a wish: something to sort into the plan later
    Wish {
        /// Project name
        project: String,
        /// What you want, or `-` to read it from standard input
        text: String,
        /// The neighbour asking for it, when a wish comes from one
        #[arg(long = "from", value_name = "PROJECT")]
        from_project: Option<String>,
        /// The neighbour's stage is waiting for this: the project asked moves up until it is resolved
        #[arg(long, requires = "from_project")]
        waits: bool,
    },
    /// Tie two projects together: a pair, what one draws on, what draws on it
    #[command(alias = "links")]
    Link {
        #[command(subcommand)]
        command: Option<LinkCommand>,
    },
    /// The handwritten texts of a project: vision, rituals, research
    Doc {
        #[command(subcommand)]
        command: Option<DocCommand>,
    },
    /// Run the command that says a project is fit to commit, and record how it went
    Gate {
        /// Project name; the one the working directory sits in when omitted
        project: Option<String>,
        /// Print what would be run, and run nothing
        #[arg(long)]
        check: bool,
    },
    /// How the work is done: the rituals of the line, and of one project
    Rules {
        /// Project name; the line's own rituals alone when omitted
        project: Option<String>,
        /// Only the passages that say these words, each whole and under its heading
        about: Vec<String>,
    },
    /// Copy the database aside, stamped with the moment and its schema
    Backup {
        /// How many copies to keep; older ones are deleted
        #[arg(long, default_value_t = KEEP_BACKUPS, value_name = "N")]
        keep: usize,
        /// List the copies instead of taking one
        #[arg(long)]
        list: bool,
    },
    /// Bring this rigger up to the newest release
    Update {
        /// Only say whether there is a newer one
        #[arg(long)]
        check: bool,
        /// Follow another channel from now on: stable, or alpha for the early builds of the next major version as well
        #[arg(long)]
        channel: Option<crate::releases::Channel>,
    },
    /// Show the database path, schema version and record counts
    Doctor {
        /// Also check the hubs the record generates against what is on disk
        #[arg(long)]
        hubs: bool,
    },
}

/// The kinds a `note` can record.
///
/// A question was once left out, on the grounds that it is addressed to the
/// owner and arrives through the assistant's `ask_owner`. That made MCP the
/// only door to the inbox: a script, an assistant without the server, or the
/// owner at a terminal had no way to put a question there - while `inbox`,
/// which reads them, was a command all along.
#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum NoteKind {
    /// A decision and its reason
    Decision,
    /// Something learnt about the code or the domain
    Finding,
    /// A trap worth remembering
    Pitfall,
    /// Something that changed in the product
    Change,
    /// The one line the next session starts from
    Next,
    /// A line for the hub's state block: where things stand, in one sentence
    State,
    /// A step of the plan of edits, for a card
    Plan,
    /// What stops the tag and is out of reach: the queue goes on without the project until it is cleared
    Blocker,
    /// A release that went out, as the release engine saw it
    Shipped,
}

impl NoteKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            NoteKind::Decision => "decision",
            NoteKind::Finding => "finding",
            NoteKind::Pitfall => "pitfall",
            NoteKind::Change => "change",
            NoteKind::Next => "next",
            NoteKind::State => "state",
            NoteKind::Plan => "plan",
            NoteKind::Blocker => "blocker",
            NoteKind::Shipped => "shipped",
        }
    }
}

/// What a link between two projects says.
///
/// Mirrors `link::Kind` rather than being it: `clap` wants an enum it can
/// derive a value parser on, and the domain type should not have to know
/// what a command line is.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub(crate) enum LinkKind {
    /// Two halves of one capability; neither ships alone
    Pair,
    /// This project draws on the other
    Consumer,
    /// The other project draws on this one
    Donor,
}

impl LinkKind {
    pub(crate) fn to_domain(self) -> link::Kind {
        match self {
            LinkKind::Pair => link::Kind::Pair,
            LinkKind::Consumer => link::Kind::Consumer,
            LinkKind::Donor => link::Kind::Donor,
        }
    }
}

#[derive(Subcommand)]
pub(crate) enum LinkCommand {
    /// Record a tie between two projects, or two of their versions
    ///
    /// Each side is a project, or a project and a version written
    /// `sample@v1.13.0`. The version is part of one argument rather than a
    /// positional of its own: with two optional versions between two
    /// projects, `rigger link sample v1.13.0 gadget` has two readings
    /// and a command line that guesses would anchor the wrong half.
    Add {
        /// Project on this side, optionally `project@version`
        from: String,
        /// Project on the other side, optionally `project@version`
        to: String,
        /// What the tie is
        #[arg(long, value_name = "KIND", default_value = "pair")]
        kind: LinkKind,
        /// A sentence saying what the two share
        #[arg(long)]
        note: Option<String>,
        /// What the consumer reads of the other: commit scopes and paths of its
        /// repository, by commas; all of it when none are named. See `link reads`
        #[arg(long, value_name = "AREA", value_delimiter = ',')]
        reads: Vec<String>,
        /// The consumer reads none of it yet, and no version of the consumer is
        /// named for the reading. See `link reads`
        #[arg(long)]
        waits: bool,
    },
    /// Say what a consumer reads of what it draws on, by the id `link list` prints
    ///
    /// A breaking release moves a consumer when it reaches what the tie names:
    /// a commit whose scope is named - `feat(version)!` reaches `version` - or
    /// one that changed a file under a named path, written with a `/`, such as
    /// `src/line.rs`, or `./release.toml` for a file at the root. A commit with
    /// no scope, or whose files cannot be read, reaches the tie. Naming no area
    /// says it reads all of it. What is said replaces what was said before.
    Reads {
        /// Id of the link
        id: i64,
        /// Commit scopes and paths of the supplier's repository
        #[arg(value_name = "AREA", value_delimiter = ',')]
        areas: Vec<String>,
        /// The reading is still to come, and no version of the consumer is named
        /// for it: no breaking release moves the consumer until this is said
        /// again without it. A reading a version brings is anchored there
        /// instead, `project@version`, and waits until that version is out
        #[arg(long)]
        waits: bool,
    },
    /// The ties one project has, read from its side
    List {
        /// Project name; every link of the record when omitted
        project: Option<String>,
    },
    /// Forget a tie, by the id `link list` prints
    Remove {
        /// Id of the link
        id: i64,
    },
    /// The pairs whose halves have parted company
    Drift {},
    /// What the projects build against, read from their manifests
    Uses {
        /// Only what touches this project; every project when omitted
        project: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum DocCommand {
    /// List the documents of a project, and the prose of its hub's own files
    List {
        /// Project name; the project of the current directory when omitted
        project: Option<String>,
        /// Only this kind: vision, decisions, research, rituals, other, prose
        #[arg(long)]
        kind: Option<String>,
    },
    /// Print a document, or a piece of the prose in the hub's own files
    Show {
        /// Project name
        project: String,
        /// The text's address, as `list` prints it; the start of a heading is enough
        slug: String,
        /// Only the passages that say these words, each whole and under its heading
        about: Vec<String>,
        /// The document as an earlier edit left it, by the number `history` gives it
        #[arg(long, value_name = "EDIT")]
        at: Option<usize>,
    },
    /// Say who edited a document, when and in which sections, or what one edit changed
    History {
        /// Project name
        project: String,
        /// The document's address, as `list` prints it
        slug: String,
        /// The number of an edit, to see the lines it added and removed
        edit: Option<usize>,
    },
    /// Write a new document, in $EDITOR unless a body is given
    Add {
        /// Project name
        project: String,
        /// What it is called
        title: String,
        /// Kind: vision, decisions, research, rituals, other
        #[arg(long, default_value = "other")]
        kind: String,
        /// The address to give it; made from the title when omitted
        #[arg(long)]
        slug: Option<String>,
        /// The body, instead of opening an editor; `-` reads standard input
        #[arg(long)]
        body: Option<String>,
    },
    /// Edit a document, or a piece of the prose in the hub's own files, in $EDITOR
    Edit {
        /// Project name
        project: String,
        /// The text's address, as `list` prints it; the start of a heading is enough
        slug: String,
        /// A new title for it
        #[arg(long)]
        title: Option<String>,
        /// The body, instead of opening an editor; `-` reads standard input
        #[arg(long)]
        body: Option<String>,
    },
    /// Remove a document, a piece of prose or a kept file from the record
    Remove {
        /// Project name
        project: String,
        /// The text's address, as `list` prints it, or a file's path, as `files` prints it
        slug: String,
    },
    /// List the files the record keeps for a project's hub that are not texts
    Files {
        /// Project name
        project: String,
    },
    /// The skeleton a new document of a kind starts from
    Template {
        /// Kind: vision, decisions, research, rituals, other
        kind: String,
        /// Write it to the profile's directory, to edit into your own
        #[arg(long)]
        write: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum ProfileCommand {
    /// List the profiles, marking the one in use
    List {},
    /// Show one profile; the one in use when no name is given
    Show {
        /// Profile name
        name: Option<String>,
    },
    /// Make a profile the one every command uses
    Use {
        /// Profile name
        name: String,
    },
    /// Add a profile, with a database of its own
    Add {
        /// Profile name
        name: String,
        /// What the unit of work is
        #[arg(long, value_enum, default_value_t = profile::Kind::Line)]
        kind: profile::Kind,
        /// A directory whose children are repositories; may be given more than once
        #[arg(long = "root", value_name = "DIR")]
        roots: Vec<PathBuf>,
        /// The directory whose children are hubs, one per project name
        #[arg(long, value_name = "DIR")]
        hubs: Option<PathBuf>,
        /// Where the trays of the cards are kept; `trays/` in the profile's directory when omitted
        #[arg(long, value_name = "DIR")]
        trays: Option<PathBuf>,
        /// Switch to it right away
        #[arg(long)]
        r#use: bool,
    },
    /// Change what a profile says about itself; a field given replaces what it had
    Set {
        /// Profile name; the one in use when omitted
        name: Option<String>,
        /// A directory whose children are repositories; may be given more than once, replaces the roots
        #[arg(long = "root", value_name = "DIR")]
        roots: Vec<PathBuf>,
        /// The directory whose children are hubs, one per project name
        #[arg(long, value_name = "DIR")]
        hubs: Option<PathBuf>,
        /// Where the trays of the cards are kept; `trays/` in the profile's directory when omitted
        #[arg(long, value_name = "DIR")]
        trays: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
pub(crate) enum TaskCommand {
    /// Make a card for a task: a ticket id, or a local key until one is given
    New {
        /// The task's title
        title: String,
        /// Ticket id, such as ACME-7310; a local key is made when omitted
        #[arg(long = "id", value_name = "KEY")]
        key: Option<String>,
        /// Another name the task goes by; may be given more than once
        #[arg(long = "alias", value_name = "TEXT")]
        aliases: Vec<String>,
        /// A project the task is worked in; may be given more than once
        #[arg(long = "project", value_name = PROJECT)]
        projects: Vec<String>,
        /// The branch it is worked on, in every project given
        #[arg(long)]
        branch: Option<String>,
        /// What the task is, in one paragraph
        #[arg(long)]
        summary: Option<String>,
    },
    /// Find the card a line of text means: by id, by title, by case number
    Find {
        /// The task as it was handed over: id, title, numbers, any of them
        query: String,
        /// The words after the first
        #[arg(hide = true)]
        more: Vec<String>,
    },
    /// Make a card the open one, so that the record knows what is in hand
    Open {
        /// Card key, alias or id
        task: String,
    },
    /// The card in hand, if one is open
    Active {},
    /// Close a card: done by default, or the status given
    Close {
        /// Card key, alias or id; the open card when omitted
        task: Option<String>,
        /// The status to leave it in
        #[arg(long, default_value = "done")]
        status: String,
    },
    /// Show a card: what it is, where it is worked, what was written
    Show {
        /// Card key, alias or id
        task: String,
    },
    /// The packet an assistant starts a task from
    Context {
        /// Card key, alias or id
        task: String,
        /// Token budget for the packet
        #[arg(long, default_value_t = context::DEFAULT_BUDGET)]
        budget: usize,
    },
    /// Link a card to a project, with the branch it is worked on there
    Link {
        /// Card key, alias or id
        task: String,
        /// Project name
        project: String,
        /// The branch
        #[arg(long)]
        branch: Option<String>,
        /// What the project is to the task: where it is fixed, or only read
        #[arg(long)]
        role: Option<String>,
    },
    /// List cards
    List {
        /// open (the default), all, or one status
        #[arg(long, default_value = "open")]
        status: String,
        /// Include the cards that are asleep, each with the day it is due back
        #[arg(long)]
        snoozed: bool,
    },
    /// Give a card a new key; the old one stays as an alias
    Rename {
        /// Card key, alias or id
        task: String,
        /// The new key
        key: String,
    },
    /// Add a name a card goes by
    Alias {
        /// Card key, alias or id
        task: String,
        /// The alias
        alias: String,
    },
    /// Say what a card is, in one paragraph
    Summary {
        /// Card key, alias or id
        task: String,
        /// The paragraph
        text: String,
    },
    /// Record an event about a card or a line of a plan: a decision, a finding, a pitfall, a change; about a card also a step of its plan or the next step
    Note {
        /// Card key, alias, or the id the packet or `plan` lists
        task: String,
        /// What happened, or `-` to read it from standard input
        text: String,
        /// Kind of event
        #[arg(long, value_name = "KIND", default_value = "finding")]
        kind: NoteKind,
        /// The principle this decision stands on
        #[arg(long, value_name = "NAME")]
        principle: Option<String>,
    },
    /// Give a task a status: new, active, waiting-handoff, frozen, done or dropped
    Status {
        /// Card key, alias, or the id the packet or `plan` lists
        task: String,
        /// The status
        status: String,
    },
    /// Put a task out of sight until a day: out of the packet, the list and the hand
    Snooze {
        /// Card key, alias, or the id the packet or `plan` lists
        task: String,
        /// The day it comes back: 2026-10-05, monday, +3d, 3d, 2w
        #[arg(long, value_name = "DAY")]
        until: String,
    },
    /// Wake a sleeping task now
    Unsnooze {
        /// Card key, alias, or the id the packet or `plan` lists
        task: String,
    },
    /// Set a task aside on purpose, saying why; `task status <task> active` takes it up again
    Freeze {
        /// Card key, alias, or the id the packet or `plan` lists
        task: String,
        /// Why it is set aside; recorded as a decision against it
        #[arg(long, value_name = "TEXT")]
        why: Option<String>,
    },
    /// Write a text for the team that owns the fix, and hand the card over to it
    Handoff {
        /// Card key, alias or id; the open card when omitted
        task: Option<String>,
        /// Who it goes to: a product or a team, as one word
        #[arg(long, value_name = "WHO")]
        to: String,
    },
    /// The tickets in kasl's inbox that have no card, and the cards whose ticket has gone
    Incoming {
        /// Every ticket without a card, not only the first ones
        #[arg(long)]
        all: bool,
    },
    /// Make a card from a ticket in kasl's inbox: its key and title come from there
    Take {
        /// The ticket's key, such as ACME-7310
        key: String,
        /// A project the task is worked in; may be given more than once
        #[arg(long = "project", value_name = PROJECT)]
        projects: Vec<String>,
        /// The branch it is worked on, in every project given
        #[arg(long)]
        branch: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum TrayCommand {
    /// The tray of a card: its form and its files; made, with a blank form, the first time
    Show {
        /// Card key, alias or id; the card in hand when omitted
        task: Option<String>,
    },
    /// Open the tray's form in $EDITOR
    Edit {
        /// Card key, alias or id; the card in hand when omitted
        task: Option<String>,
    },
    /// Copy a folder's files - a tester's, a share's - into the tray
    Fetch {
        /// Card key, alias or id; the card in hand when omitted
        task: Option<String>,
        /// The folder or file to copy; may be given more than once. The folders the form lists under "Links to files" when omitted
        #[arg(long = "from", value_name = "PATH")]
        from: Vec<PathBuf>,
        /// Leave behind files larger than this, in megabytes
        #[arg(long, value_name = "MB", default_value_t = tray::MAX_MB)]
        max_mb: u64,
        /// Take recordings too; they are listed and left where they are otherwise
        #[arg(long)]
        video: bool,
    },
    /// Take the screenshots, downloads and desktop files written lately
    Intake {
        /// Card key, alias or id; the card in hand when omitted
        task: Option<String>,
        /// How far back: 4h, 90m, 1d, or a number of hours
        #[arg(long, default_value = "4h")]
        since: String,
        /// Leave behind files larger than this, in megabytes
        #[arg(long, value_name = "MB", default_value_t = tray::MAX_MB)]
        max_mb: u64,
        /// Take recordings too; they are listed and left where they are otherwise
        #[arg(long)]
        video: bool,
    },
    /// Lay a screen recording out as one picture in the tray, nine frames of it side by side
    Video {
        /// The recording: a path, or the name of one in the tray
        file: PathBuf,
        /// Card key, alias or id; the card in hand when omitted
        task: Option<String>,
        /// Take the frame at this moment whole instead: 1:23, or a number of seconds; may be given more than once
        #[arg(long, value_name = "MOMENT", value_parser = crate::recording::moment)]
        at: Vec<f64>,
    },
    /// Sorting is over: the material goes to the card's archive, and the form back to blank
    Done {
        /// Card key, alias or id; the card in hand when omitted
        task: Option<String>,
    },
    /// Every tray with something waiting in it
    List {},
}

#[derive(Subcommand)]
pub(crate) enum ProjectCommand {
    /// Record a repository as a project, or a folder of work with no repository
    Add {
        /// Path to the repository root, or to the folder the work lives in
        path: PathBuf,
        /// Project name; defaults to the name the repository declares
        #[arg(long)]
        name: Option<String>,
    },
    /// Record a place the record keeps for itself, with no repository
    Service {
        /// Project name
        name: String,
    },
    /// List recorded projects
    List {},
    /// Show one project
    Show {
        /// Project name
        #[arg(value_name = PROJECT)]
        name: String,
    },
    /// Set what the record keeps about a project
    Set {
        /// Project name
        #[arg(value_name = PROJECT)]
        name: String,
        /// The command that says the project is fit to commit, as a shell would run it
        #[arg(long, value_name = "COMMAND")]
        gate: Option<String>,
        /// Forget the gate
        #[arg(long, conflicts_with = "gate")]
        no_gate: bool,
        /// The command to run when a sitting on this project closes
        #[arg(long, value_name = "COMMAND")]
        on_session_end: Option<String>,
        /// Forget the end-of-session command
        #[arg(long, conflicts_with = "on_session_end")]
        no_on_session_end: bool,
        /// One line about the project, for one whose manifest says nothing
        #[arg(long, value_name = "TEXT")]
        about: Option<String>,
        /// Forget the line about the project
        #[arg(long, conflicts_with = "about")]
        no_about: bool,
    },
    /// Record how a product looks from outside: its mark, colours, form and docs
    Mark {
        /// Project name
        #[arg(value_name = PROJECT)]
        name: String,
        /// The two-letter code of its mark
        #[arg(long)]
        code: Option<String>,
        /// The colour it owns, as #RRGGBB
        #[arg(long)]
        accent: Option<String>,
        /// The second colour, for a mark drawn as a pair
        #[arg(long)]
        accent2: Option<String>,
        /// What shape of thing it is: cli, desktop, web, library, service
        #[arg(long)]
        form: Option<String>,
        /// Where its documentation lives
        #[arg(long, value_name = "URL")]
        docs: Option<String>,
        /// Forget the mark entirely
        #[arg(long, conflicts_with_all = ["code", "accent", "accent2", "form", "docs"])]
        clear: bool,
    },
    /// Take a project out of the work for good, keeping its history readable
    Retire {
        /// Project name
        #[arg(value_name = PROJECT)]
        name: String,
        /// Why it leaves the work; recorded as a decision against it
        #[arg(long, value_name = "TEXT")]
        why: String,
    },
    /// Bring a retired project back into the work
    Unretire {
        /// Project name
        #[arg(value_name = PROJECT)]
        name: String,
        /// Why it comes back; recorded as a decision against it
        #[arg(long, value_name = "TEXT")]
        why: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum SessionCommand {
    /// Open a sitting; everything recorded until `end` belongs to it
    Start {
        /// Project name; the project of the working directory when omitted
        project: Option<String>,
    },
    /// Close the sitting and say what it held
    End {
        /// Project name; the project of the working directory when omitted
        project: Option<String>,
        /// A title for the diary entry, if one is being written
        #[arg(long, value_name = "TEXT")]
        heading: Option<String>,
        /// Put the entry into this diary file: one kept by hand gets it at the top, a generated one is written from the record
        #[arg(long, value_name = "FILE")]
        diary: Option<PathBuf>,
        /// Use this entry instead of the composed one - an edited `session draft`; `-` reads standard input
        #[arg(long, value_name = "FILE")]
        entry: Option<PathBuf>,
        /// Say nothing unless something is worth saying, for a hook
        #[arg(long)]
        remind: bool,
    },
    /// Show the diary entry the open sitting would leave, to edit before `end`
    Draft {
        /// Project name; the project of the working directory when omitted
        project: Option<String>,
        /// A title for the entry
        #[arg(long, value_name = "TEXT")]
        heading: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum VersionCommand {
    /// The whole plan of a project: every version to come, in order
    List {
        /// Project name; the project of the current directory when omitted
        project: Option<String>,
        /// With the versions already shipped
        #[arg(long)]
        all: bool,
    },
    /// One version: its number, the week it is aimed at, how far it got, its tasks
    Show {
        /// Project name
        project: String,
        /// Version, as the record spells it; the stage being built when omitted
        version: Option<String>,
    },
    /// Add a stage to the plan, with its tasks; or tasks to a stage already there
    Add {
        /// Project name
        project: String,
        /// Version, such as v0.3.0; the next free number when omitted, and the stage is known by its title
        version: Option<String>,
        /// Without a number: the next major, for a milestone
        #[arg(long, conflicts_with = "version")]
        milestone: bool,
        /// What the stage is about, in a few words
        #[arg(long)]
        title: Option<String>,
        /// What there is to know about it beyond its tasks; an empty text takes it away
        #[arg(long, value_name = "TEXT")]
        notes: Option<String>,
        /// A task of the stage; may be given more than once
        #[arg(long = "task", value_name = "TEXT")]
        tasks: Vec<String>,
        /// The theme these tasks make up
        #[arg(long, value_name = "TEXT", requires = "tasks")]
        theme: Option<String>,
    },
    /// Give a stage still to come another number, keeping its tasks and history
    Move {
        /// Project name
        project: String,
        /// The stage's number now
        from: String,
        /// The number it should have
        to: String,
        /// When another stage holds that number, move it up too, and whatever stands in its way
        #[arg(long)]
        shift: bool,
    },
    /// Close the gaps in the numbers of the plan, keeping its order
    Renumber {
        /// Project name
        project: String,
    },
    /// Say that versions went out in another's release, or make them part of one still to come
    Fold {
        /// Project name
        project: String,
        /// The versions with no release of their own
        #[arg(value_name = "VERSION", required = true)]
        versions: Vec<String>,
        /// The version whose release carries them
        #[arg(long, value_name = "VERSION")]
        into: String,
        /// What the version that carries them is called from now on
        #[arg(long)]
        title: Option<String>,
    },
    /// Bring themes into a version still to come: from another one, from what waits outside the plan, or from another place in it
    Take {
        /// Project name
        project: String,
        /// The version they are to be in
        version: String,
        /// The themes, each by the id of any task in it, as `version show` prints them
        #[arg(value_name = "ID", required = true)]
        tasks: Vec<i64>,
        /// Which place among its themes the first of them takes, from 1; last when omitted
        #[arg(long, value_name = "PLACE", value_parser = clap::value_parser!(u32).range(1..))]
        at: Option<u32>,
    },
    /// Strike a version nobody will build, with its tasks
    Drop {
        /// Project name
        project: String,
        /// Version, as the plan spells it
        version: String,
    },
    /// The tasks releases left open: list them, or settle them in one go
    Leftovers {
        /// Project name; every project when omitted
        project: Option<String>,
        /// Only these versions
        #[arg(value_name = "VERSION")]
        versions: Vec<String>,
        /// They were done in the release that left them open
        #[arg(long, requires = "project", conflicts_with_all = ["drop", "to"])]
        done: bool,
        /// Nobody will do them
        #[arg(long, requires = "project", conflicts_with = "to")]
        drop: bool,
        /// They are still to be done, in this version
        #[arg(long, value_name = "VERSION", requires = "project")]
        to: Option<String>,
    },
}

#[derive(Subcommand)]
pub(crate) enum MilestoneCommand {
    /// Say what a milestone promises, and add conditions it is ready by
    Set {
        /// Project name
        project: String,
        /// The milestone: a major version of the plan, such as v2.0.0
        version: String,
        /// What it will be, in one line
        #[arg(long, value_name = "TEXT")]
        promise: Option<String>,
        /// Something that has to be true for it to go out; may be given more than once
        #[arg(long = "condition", value_name = "TEXT")]
        conditions: Vec<String>,
    },
    /// Say that a condition is met
    Met {
        /// The condition, by the id `version show` prints
        id: i64,
        /// It is not met after all
        #[arg(long)]
        not: bool,
    },
    /// Take a condition off its milestone
    Drop {
        /// The condition, by the id `version show` prints
        id: i64,
    },
    /// Build a milestone beside the stable line, as the project's alpha
    Alpha {
        /// Project name
        project: String,
        /// The milestone: a major version of the plan
        #[arg(required_unless_present = "off")]
        version: Option<String>,
        /// Build no alpha: the milestone goes back into the stable line's order
        #[arg(long, conflicts_with = "version")]
        off: bool,
    },
}

#[derive(Subcommand)]
pub(crate) enum LaterCommand {
    /// What waits outside the plan, for one project or for all
    List {
        /// Project name; every project when omitted
        project: Option<String>,
        /// Only this kind
        #[arg(long, value_enum)]
        kind: Option<LaterKind>,
    },
    /// Keep something for later: a milestone, an event or a reserve of small things
    Add {
        /// Project name
        project: String,
        /// What it is, in a few words; the same title again is the same thing
        #[arg(value_name = "TITLE")]
        title: String,
        /// What it waits as
        #[arg(long, value_enum)]
        kind: LaterKind,
        /// What there is to know about it beyond its tasks; an empty text takes it away
        #[arg(long, value_name = "TEXT")]
        notes: Option<String>,
        /// A task of it; may be given more than once
        #[arg(long = "task", value_name = "TEXT")]
        tasks: Vec<String>,
    },
    /// Take a version nobody has begun out of the plan, to wait
    Put {
        /// Project name
        project: String,
        /// Version, as the plan spells it
        version: String,
        /// What it waits as
        #[arg(long, value_enum)]
        kind: LaterKind,
        /// What it is called from now on; its title in the plan when omitted
        #[arg(long)]
        title: Option<String>,
    },
    /// Give it a place in the plan: the next free number, or a version that is there
    Plan {
        /// It, by the id `later list` prints
        id: i64,
        /// The version it goes into
        #[arg(long, value_name = "VERSION")]
        into: Option<String>,
    },
    /// Put it at another place among its kind
    Move {
        /// It, by the id `later list` prints
        id: i64,
        /// The place, counted from 1
        #[arg(value_name = "PLACE", value_parser = clap::value_parser!(u32).range(1..))]
        place: u32,
    },
    /// Say that an event happened
    Done {
        /// The event, by the id `later list` prints
        id: i64,
    },
    /// Strike it, with its tasks
    Drop {
        /// It, by the id `later list` prints
        id: i64,
    },
}

#[derive(Subcommand)]
pub(crate) enum ThemeCommand {
    /// Put tasks of one version under a theme: the one of this title, or a new one
    Set {
        /// The theme's title, in a few words
        #[arg(value_name = "TITLE")]
        title: String,
        /// The tasks, by the ids `version show` prints
        #[arg(value_name = "ID", required = true)]
        tasks: Vec<i64>,
    },
    /// Take tasks out of the theme they are in
    Clear {
        /// The tasks, by the ids `version show` prints
        #[arg(value_name = "ID", required = true)]
        tasks: Vec<i64>,
    },
    /// Give a theme another title
    Rename {
        /// The theme, by the id `version show` prints after its title
        id: i64,
        /// What it is called from now on
        #[arg(value_name = "TITLE")]
        title: String,
    },
    /// Say that themes begin with a mockup, show the owner one, or say they approved it
    Mockup {
        /// The themes it is of, by the ids `version show` prints after their titles
        #[arg(value_name = "ID", required = true)]
        themes: Vec<i64>,
        /// Where the mockup is: the owner is asked to look at it, and the work waits for their word
        #[arg(long, value_name = "URL")]
        url: Option<String>,
        /// What to ask of them, in your own words
        #[arg(long, value_name = "TEXT", requires = "url", conflicts_with = "approved")]
        text: Option<String>,
        /// The owner has said yes already: the work may begin
        #[arg(long)]
        approved: bool,
        /// These themes need no mockup after all
        #[arg(long, conflicts_with_all = ["url", "approved"])]
        none: bool,
    },
    /// Mark every open task of a theme done
    Close {
        /// The theme, by the id `version show` prints after its title
        id: i64,
    },
}

#[derive(Subcommand)]
pub(crate) enum TailCommand {
    /// Print how a plan is grown and sorted
    Ritual {
        /// Project whose plan it is; its name stands in the commands then
        project: Option<String>,
    },
    /// Say the plan has been gone through, so this turn does not ask again
    Done {
        /// Project name
        project: String,
        /// What changed: versions added, wishes sorted, ideas raised
        text: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum RefactorCommand {
    /// Print how a refactoring is done
    Ritual,
    /// Say a project was refactored, or looked at and did not need it
    Done {
        /// Project name
        project: String,
        /// The theme: what was measured, before and after
        text: String,
    },
}

#[derive(Subcommand)]
pub(crate) enum IdeasCommand {
    /// Raise a big idea: what, why, what it would cost, and where it came from
    Add {
        /// Project name
        project: String,
        /// The idea
        text: String,
    },
    /// Take an idea: it joins the wishes, to be given a place in the plan
    Take {
        /// Id of the idea, as `rigger ideas` lists it
        #[arg(value_parser = event_id)]
        id: i64,
        /// Anything to go with the answer; recorded as a decision
        #[arg(long)]
        note: Option<String>,
    },
    /// Decline an idea: it stays in the record and leaves the list
    Drop {
        /// Id of the idea, as `rigger ideas` lists it
        #[arg(value_parser = event_id)]
        id: i64,
        /// Why not; recorded as a decision
        #[arg(long)]
        note: Option<String>,
    },
    /// Say the owner has been asked, which starts the count to the next time
    Asked,
}

#[derive(Subcommand)]
pub(crate) enum QueueCommand {
    /// Put a project first, until its next release
    First {
        /// Project name
        project: String,
        /// Why it cannot wait for its turn
        #[arg(long)]
        why: Option<String>,
    },
    /// Put a project back in its turn: what moved it up no longer holds
    Back {
        /// Project name
        project: String,
    },
}

/// The commands a person types. The rest are how an assistant reads and writes
/// the record: they work the same, and `--help --all` lists them.
const OWNER_COMMANDS: [&str; 11] = [
    "go", "queue", "priority", "inbox", "ideas", "config", "init", "connect", "project", "doctor", "help",
];

/// The names of the values that are somebody's own words: a note, a title,
/// an answer, a query.
///
/// Words may begin with a dash - a task about `--with`, an answer that starts
/// with a minus - and clap reads a value that does as a flag it does not know,
/// so the stage that held one was not recorded and the error named the text
/// as the mistake. Every value of these names takes what it is given instead;
/// a flag the command does know is still read as one, except straight after
/// an option of these names, whose next word is its value.
const FREE_TEXT: [&str; 9] = ["TEXT", "NOTE", "TITLE", "BODY", "SUMMARY", "WHY", "ANSWER", "ROLE", "QUERY"];

/// What a value is called in the help: the name it was given, or for a
/// positional without one, its id the way the help prints it.
fn value_name(arg: &clap::Arg) -> String {
    match arg.get_value_names().and_then(|names| names.first()) {
        Some(name) => name.to_string(),
        None => arg.get_id().as_str().to_uppercase(),
    }
}

/// What a project is called where one is asked for.
const PROJECT: &str = "PROJECT";
/// Where a task will do as well.
const PROJECT_OR_TASK: &str = "PROJECT_OR_TASK";

/// A project's name as it was typed, or for `.` the name of the project the
/// current directory is in.
fn project_name(typed: &str) -> anyhow::Result<String> {
    match typed {
        "." => Ok(crate::commands::project_here(&crate::db::Db::current()?, None)?.name),
        name => Ok(name.to_string()),
    }
}

/// The whole command line, every free text taking what it is given and every
/// project taking `.` for the one here.
pub(crate) fn full_command_line() -> clap::Command {
    fn read_as_meant(command: clap::Command) -> clap::Command {
        command
            .mut_args(|arg| match (arg.get_action().takes_values(), value_name(&arg).as_str()) {
                (true, PROJECT | PROJECT_OR_TASK) => arg.value_parser(project_name),
                (true, name) if FREE_TEXT.contains(&name) => arg.allow_hyphen_values(true),
                _ => arg,
            })
            .mut_subcommands(read_as_meant)
    }
    read_as_meant(Cli::command())
}

/// The words as they were typed, with the second word put in where a name
/// stands in its place: `version sample` is `version list sample`, and
/// `task 12` is `why 12`.
///
/// Only a name the record has is read so, whole; anything else is left for
/// clap to refuse. The record is opened for a word that is no command alone.
pub(crate) fn as_meant(mut args: Vec<std::ffi::OsString>) -> Vec<std::ffi::OsString> {
    let words: Vec<(usize, String)> = args
        .iter()
        .enumerate()
        .filter_map(|(at, arg)| Some((at, arg.to_str().filter(|arg| !arg.starts_with('-'))?.to_string())))
        .collect();
    let [(group_at, group), (at, name), more @ ..] = words.as_slice() else {
        return args;
    };
    let line = Cli::command();
    let Some(group) = line.find_subcommand(group).filter(|group| group.has_subcommands()) else {
        return args;
    };
    if name == "help" || group.find_subcommand(name).is_some() {
        return args;
    }
    if name == "list" && !group.is_subcommand_required_set() {
        // `ideas` says what it has by itself.
        args.remove(*at);
        return args;
    }
    // How many words a command takes, when the first of them is a project.
    let takes = |second: &str| -> usize {
        let Some(command) = group.find_subcommand(second) else { return 0 };
        let mut taken = command.get_positionals().peekable();
        match taken.peek().is_some_and(|first| value_name(first) == PROJECT) {
            true => taken.count(),
            false => 0,
        }
    };
    let second = if group.get_name() == "task" {
        if is_a_card(name) {
            Some("show")
        } else if name.bytes().all(|b| b.is_ascii_digit()) {
            // A line of a plan has no card to show.
            args[*group_at] = "why".into();
            None
        } else {
            None
        }
    } else if name == "." || is_a_project(name) {
        match (takes("list"), takes("show")) {
            (_, 2..) if !more.is_empty() => Some("show"),
            (1.., _) => Some("list"),
            (0, 1..) => Some("show"),
            (0, 0) => None,
        }
    } else {
        None
    };
    if let Some(second) = second {
        args.insert(*at, second.into());
    }
    args
}

/// What clap could not read, with a word about what was meant where the
/// command line alone does not know it.
pub(crate) fn explained(mut err: clap::Error, args: &[std::ffi::OsString]) -> clap::Error {
    let word = |err: &clap::Error, kind| match err.get(kind) {
        Some(ContextValue::String(word)) => Some(word.clone()),
        _ => None,
    };
    let tip = match err.kind() {
        ErrorKind::InvalidSubcommand => word(&err, ContextKind::InvalidSubcommand).and_then(|word| {
            let first = args.iter().find(|arg| !arg.to_string_lossy().starts_with('-'))?;
            match (first.to_str()?, word.as_str()) {
                ("task", "add") => {
                    Some("a line of a plan is added by `rigger version add <project> <version> --task <title>`, a card by `rigger task new`".to_string())
                }
                ("task", status) if crate::db::TASK_STATUSES.contains(&status) => Some(format!("`rigger task status <task> {status}`")),
                (first, "stage" | "stages") if first == word => Some("a stage is a version: `rigger version`".to_string()),
                (first, "status") if first == word => Some("`rigger today` says how things stand, `rigger queue` what comes next".to_string()),
                (first, _) if first == word => is_a_project(&word).then(|| format!("{word} is a project: `rigger show {word}`")),
                // A group is asked about a project by its name alone.
                _ if err.get(ContextKind::SuggestedSubcommand).is_none() => near_a_project(&word),
                _ => None,
            }
        }),
        ErrorKind::UnknownArgument => word(&err, ContextKind::InvalidArg)
            .filter(|word| !word.starts_with('-') && ends_in_a_text(args))
            .map(|_| "the text is one argument: put it in quotes".to_string()),
        _ => None,
    };
    if let Some(tip) = tip {
        // The command spelt most like a project's name is not what was meant.
        err.remove(ContextKind::SuggestedSubcommand);
        err.insert(ContextKind::Suggested, ContextValue::StyledStrs(vec![tip.into()]));
    }
    err
}

/// Whether the record holds a project of this name. A record that is not there,
/// or does not open, is no reason to say anything but what was asked.
fn is_a_project(name: &str) -> bool {
    crate::db::Db::current().is_ok_and(|db| matches!(db.project_by_name(name), Ok(Some(_))))
}

/// The project a word is a slip of, as a question.
fn near_a_project(word: &str) -> Option<String> {
    let projects = crate::db::Db::current().and_then(|db| db.all_projects()).ok()?;
    let known: Vec<&str> = projects.iter().map(|project| project.name.as_str()).collect();
    match crate::nearest::nearest(word, &known).as_slice() {
        [one] => Some(format!("did you mean {one}?")),
        _ => None,
    }
}

/// Whether the record holds a card this word names.
fn is_a_card(word: &str) -> bool {
    crate::db::Db::current().is_ok_and(|db| matches!(db.card_by_ref(word), Ok(Some(_))))
}

/// Whether the command that was typed takes a text of somebody's own last.
fn ends_in_a_text(args: &[std::ffi::OsString]) -> bool {
    let mut command = full_command_line();
    for arg in args {
        match arg.to_str().and_then(|arg| command.find_subcommand(arg)) {
            Some(next) => command = next.clone(),
            None => break,
        }
    }
    command
        .get_positionals()
        .last()
        .is_some_and(|last| FREE_TEXT.contains(&value_name(last).as_str()))
}

/// The command line, with the help showing what a person needs of it.
pub(crate) fn short_command_line() -> clap::Command {
    full_command_line()
        .mut_subcommands(|command| {
            let hide = !OWNER_COMMANDS.contains(&command.get_name());
            command.hide(hide)
        })
        .after_help("`rigger --help --all` lists the commands an assistant uses.")
}

/// The short help for a person at a terminal, the whole list for a program
/// reading it: the line's own checks hold what the docs show to what `--help`
/// lists, and a list cut for a person's sake would fail them.
pub(crate) fn command_line() -> clap::Command {
    match std::io::IsTerminal::is_terminal(&std::io::stdout()) {
        true => short_command_line(),
        false => full_command_line(),
    }
}

#[cfg(test)]
mod tests {
    /// Quoted to say what not to type, each with why it is quoted.
    const COUNTEREXAMPLES: [&str; 1] = [
        // The reason a version is written `sample@v1.13.0`: two optional
        // positionals would have two readings.
        "rigger link sample v1.13.0 gadget",
    ];

    /// What a quoted command would be typed as: placeholders filled with a
    /// word, the first of alternatives, optional parts in, and the shell's
    /// part cut off. `None` for what is not a whole command: an elided one.
    fn typed(quoted: &str) -> Option<Vec<String>> {
        let mut text = quoted.replace("{{name}}", "alpha");
        for shell in [" | ", " > ", " && ", " 2>"] {
            if let Some(at) = text.find(shell) {
                text.truncate(at);
            }
        }
        if text.contains("...") || text.contains('…') {
            return None;
        }
        // `<project>`, `<ID>` and `{id}` of a format string are all a word.
        let mut filled = String::new();
        let mut inside: Option<char> = None;
        for c in text.chars() {
            match (inside, c) {
                (None, '<') => inside = Some('>'),
                (None, '{') => inside = Some('}'),
                (Some(end), c) if c == end => {
                    inside = None;
                    filled.push_str("alpha");
                }
                (Some(_), _) => {}
                (None, '[' | ']') => {}
                (None, c) => filled.push(c),
            }
        }
        let mut words = Vec::new();
        let mut word = String::new();
        let mut quote: Option<char> = None;
        let mut started = false;
        for c in filled.chars() {
            match (quote, c) {
                (None, '"' | '\'') => {
                    quote = Some(c);
                    started = true;
                }
                (Some(q), c) if c == q => quote = None,
                (None, c) if c.is_whitespace() => {
                    if started {
                        words.push(std::mem::take(&mut word));
                        started = false;
                    }
                }
                (_, c) => {
                    word.push(c);
                    started = true;
                }
            }
        }
        if started {
            words.push(word);
        }
        // `open|all` offers a choice: the first is a command as good as any.
        Some(
            words
                .into_iter()
                .map(|w| match w.split_once('|') {
                    Some((first, _)) if !w.contains(' ') => first.to_string(),
                    _ => w,
                })
                .collect(),
        )
    }

    /// Every `rigger ...` the binary's own texts tell somebody to type is a
    /// command the command line takes.
    ///
    /// The ritual for growing a plan said `rigger tail <project>` from the day
    /// it was written, while `tail` took a project only as `--project`: every
    /// assistant that followed it word for word got an error, and nothing
    /// checked the text against the parser. So every source file is read -
    /// the rituals, the skill templates and forms the binary carries, and the
    /// hints its Rust code prints - and each quoted command is parsed, with
    /// `--help` after it so a fragment that leaves out a required argument is
    /// still a command. A placeholder that is not a valid value (a number, a
    /// kind) is a placeholder; an unknown command or flag is a text that lies.
    #[test]
    fn every_command_the_texts_name_is_one_the_command_line_takes() {
        use clap::error::ErrorKind;
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        // Every file under src, however deep: a module moved into a directory
        // keeps its hints checked.
        let mut files = Vec::new();
        let mut dirs = vec![src.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                } else if matches!(path.extension().and_then(|e| e.to_str()), Some("rs" | "md")) {
                    files.push(path);
                }
            }
        }
        let mut checked = 0;
        let mut wrong = Vec::new();
        for path in files {
            let text = std::fs::read_to_string(&path).unwrap();
            for (at, _) in text.match_indices("`rigger ") {
                let rest = &text[at + 1..];
                let Some(end) = rest.find(['`', '\n']) else {
                    continue;
                };
                let quoted = &rest[..end];
                if !rest[end..].starts_with('`') || COUNTEREXAMPLES.contains(&quoted) {
                    continue;
                }
                let Some(mut args) = typed(quoted) else {
                    continue;
                };
                args.push("--help".to_string());
                checked += 1;
                let Err(err) = super::full_command_line().try_get_matches_from(&args) else {
                    continue;
                };
                if !matches!(
                    err.kind(),
                    ErrorKind::DisplayHelp
                        | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
                        | ErrorKind::DisplayVersion
                        | ErrorKind::InvalidValue
                        | ErrorKind::ValueValidation
                ) {
                    let file = path.strip_prefix(&src).unwrap_or(&path).display();
                    let why = err.to_string();
                    wrong.push(format!("{file}: `{quoted}` - {}", why.lines().next().unwrap_or_default()));
                }
            }
        }
        // Fewer than this means the files went unread, not that the texts
        // stopped naming commands.
        assert!(checked >= 80, "only {checked} quoted commands found under {}", src.display());
        assert!(wrong.is_empty(), "texts that name a command the CLI refuses:\n{}", wrong.join("\n"));
    }

    /// The names of values that are not somebody's words: a name, a number, a
    /// path, a day, a word from a vocabulary. A dash before one is a mistake
    /// worth an error.
    const WORDS: [&str; 45] = [
        "ABOUT",
        "ACCENT",
        "ACCENT2",
        "ALIAS",
        "AREA",
        "BRANCH",
        "BUDGET",
        "CHANGE",
        "CHANNEL",
        "CODE",
        "COMMAND",
        "DAY",
        "DIR",
        "EDIT",
        "FILE",
        "FORM",
        "FROM",
        "HUB",
        "HUBS",
        "ID",
        "KEY",
        "KIND",
        "LIMIT",
        "MB",
        "MOMENT",
        "MORE",
        "N",
        "NAME",
        "PATH",
        "PLACE",
        "PROJECT",
        "PROJECT_OR_TASK",
        "ROOT",
        "SINCE",
        "SLUG",
        "STATUS",
        "TAG",
        "TASK",
        "TO",
        "TURNS",
        "URL",
        "VALUE",
        "VERSION",
        "WHO",
        "WHOM",
    ];

    /// Every value the command line takes is named as free text or as a word,
    /// and every free text takes a leading dash. A value of a new name is a
    /// question this test asks once - which of the two is it? - rather than a
    /// text that one day begins with a dash and is refused.
    #[test]
    fn every_value_is_free_text_or_a_word() {
        fn walk(command: &clap::Command, path: &str, out: &mut Vec<String>) {
            for arg in command.get_arguments() {
                if !arg.get_action().takes_values() {
                    continue;
                }
                let name = super::value_name(arg);
                let free = super::FREE_TEXT.contains(&name.as_str());
                if free && !arg.is_allow_hyphen_values_set() {
                    out.push(format!("{path}: <{name}> is free text and refuses a leading dash"));
                } else if !free && !WORDS.contains(&name.as_str()) {
                    out.push(format!("{path}: <{name}> is neither free text nor a word: put it in FREE_TEXT or WORDS"));
                }
            }
            for sub in command.get_subcommands() {
                walk(sub, &format!("{path} {}", sub.get_name()), out);
            }
        }
        let mut out = Vec::new();
        walk(&super::full_command_line(), "rigger", &mut out);
        assert!(out.is_empty(), "{}", out.join("\n"));
    }

    /// The task that could not be recorded: its text began with `--with`.
    #[test]
    fn a_text_that_begins_with_a_dash_is_a_text() {
        let parse = |args: &[&str]| super::full_command_line().try_get_matches_from(args).unwrap();

        let m = parse(&[
            "rigger",
            "version",
            "add",
            "alpha",
            "v1.0.0",
            "--task",
            "--with block:list",
            "--title",
            "Blocks",
        ]);
        let add = m.subcommand_matches("version").unwrap().subcommand_matches("add").unwrap();
        let tasks: Vec<&String> = add.get_many::<String>("tasks").unwrap().collect();
        assert_eq!(tasks, ["--with block:list"]);
        assert_eq!(add.get_one::<String>("title").unwrap(), "Blocks");

        // A positional text: a dash or a minus is its own, a known flag
        // after it is still the flag, before it or after.
        let m = parse(&["rigger", "note", "alpha", "--with is gone", "--kind", "decision"]);
        let note = m.subcommand_matches("note").unwrap();
        assert_eq!(note.get_one::<String>("text").unwrap(), "--with is gone");
        assert_eq!(note.get_raw("kind").unwrap().next().unwrap(), "decision");
        let m = parse(&["rigger", "note", "alpha", "--kind", "pitfall", "-1 is not a count"]);
        assert_eq!(m.subcommand_matches("note").unwrap().get_one::<String>("text").unwrap(), "-1 is not a count");

        // An optional answer leaves a flag the command knows alone.
        let m = parse(&["rigger", "resolve", "7", "--built"]);
        let resolve = m.subcommand_matches("resolve").unwrap();
        assert!(resolve.get_flag("built"));
        assert!(resolve.get_one::<String>("answer").is_none());
        let m = parse(&["rigger", "resolve", "7", "-- no, never"]);
        assert_eq!(m.subcommand_matches("resolve").unwrap().get_one::<String>("answer").unwrap(), "-- no, never");

        // And a word is still refused a dash: a project is a name.
        assert!(super::full_command_line().try_get_matches_from(["rigger", "show", "--alpha"]).is_err());
    }

    #[test]
    fn a_placeholder_is_a_word_and_the_shell_is_cut_off() {
        assert_eq!(
            typed("rigger tail done <project> \"<what changed>\"").unwrap(),
            ["rigger", "tail", "done", "alpha", "alpha"]
        );
        assert_eq!(typed("rigger link remove {id}").unwrap(), ["rigger", "link", "remove", "alpha"]);
        assert_eq!(typed("rigger session start {{name}}").unwrap(), ["rigger", "session", "start", "alpha"]);
        assert_eq!(
            typed("rigger task list [--status open|all]").unwrap(),
            ["rigger", "task", "list", "--status", "open"]
        );
        assert_eq!(typed("rigger doctor | head -3").unwrap(), ["rigger", "doctor"]);
        assert!(typed("rigger note ... --kind finding").is_none());
    }

    /// A person at a terminal sees what they type; the rest stay callable.
    #[test]
    fn the_short_help_lists_what_a_person_types() {
        let help = super::short_command_line().render_help().to_string();
        let listed = |name: &str| help.lines().any(|line| line.trim_start().starts_with(&format!("{name} ")));
        for owner in super::OWNER_COMMANDS {
            assert!(
                listed(owner),
                "{owner} missing:
{help}"
            );
        }
        for hidden in ["note", "context", "session", "export"] {
            assert!(
                !listed(hidden),
                "{hidden} listed:
{help}"
            );
        }
        assert!(help.contains("--help --all"), "{help}");
    }
}
