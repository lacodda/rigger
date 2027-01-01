//! The command line: what a person or an assistant types, and how clap reads it.

mod line;
mod plan;
mod record;
mod typed;

#[cfg(test)]
mod tests;

use std::path::PathBuf;

use clap::{Parser, Subcommand};

pub(crate) use line::{LinkCommand, LinkKind, ProfileCommand, ProjectCommand};
pub(crate) use plan::{IdeasCommand, LaterCommand, MilestoneCommand, QueueCommand, RefactorCommand, TailCommand, TaskCommand, ThemeCommand, VersionCommand};
pub(crate) use record::{DocCommand, NoteKind, SessionCommand, TrayCommand};
pub(crate) use typed::{as_meant, command_line, explained, full_command_line, short_command_line};

use crate::assistant::Assistant;
use crate::context;
use crate::copies;

/// What a project is called where one is asked for.
const PROJECT: &str = "PROJECT";

/// Where a task will do as well.
const PROJECT_OR_TASK: &str = "PROJECT_OR_TASK";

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
        /// Write it where the assistants of this machine read their skills, instead of printing it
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
        /// Project name, or a card's key; what the working directory is in when omitted: the card of its branch at a desk, or else the project
        project: Option<String>,
    },
    /// Print what an assistant needs to start a session on a project or a card
    Context {
        /// Project name, or a card's key; what the working directory is in when omitted: the card of its branch at a desk, or else the project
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
        /// Project name, or a card's key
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
        /// Project name, or a card's key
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
        /// Where the owner has to be to answer it: a computer, a device, a room
        #[arg(long = "at", value_name = "PLACE")]
        place: Option<String>,
        /// The day the answer is needed by: 2026-09-25, tomorrow, +3d, friday
        #[arg(long, value_name = "DAY")]
        due: Option<String>,
    },
    /// Work on what comes next: the project and its stage, or the card at a desk, with your assistant started on it
    Go {
        /// Work on this project, or this card by its key, instead of what comes next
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
        /// What can be answered in this place alone, with every question whole
        #[arg(long = "at", value_name = "PLACE")]
        place: Option<String>,
        /// Write the questions whole into a markdown file, to take where the record is not
        #[arg(long, value_name = "FILE")]
        md: Option<PathBuf>,
    },
    /// The morning: what goes out, what is red, what comes next, and where every project stands; at a desk, the cards
    Today,
    /// What moved lately, five lines per project
    Digest {
        /// Project name; every project that moved when omitted
        project: Option<String>,
        /// From which day: 2026-11-06, 7d, 4w, today
        #[arg(long, value_name = "DAY", default_value = "7d")]
        since: String,
        /// Write the digest into this markdown note - a daily note, say - instead of printing it
        #[arg(long, value_name = "FILE")]
        md: Option<PathBuf>,
    },
    /// Search the record: where was this decided, when was that fixed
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
        /// The events whole, as `event` prints them, and what each text says of it
        #[arg(long)]
        whole: bool,
        /// The lessons met on more than one day, the most often met first
        #[arg(long, conflicts_with_all = ["query", "whole"])]
        again: bool,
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
    /// What is open in the stage being built and in the alpha beside it, each line with its id
    Plan {
        /// Project name; the one the working directory sits in when omitted
        project: Option<String>,
    },
    /// The versions of a project: one whole, all to come, and adding one to them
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
    /// What comes next, and why: every project in the order it gets a turn, or every card at a desk
    Queue {
        #[command(subcommand)]
        command: Option<QueueCommand>,
        /// Project name, or a card's key, to see its place alone; the whole order when omitted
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
        /// Move the hub: the directory of --hub is the project's hub from now on
        #[arg(long = "move", requires = "hub")]
        moved: bool,
        /// Write every hub the record knows, each where it lies, making the ones that are gone
        #[arg(long, conflicts_with = "line")]
        all: bool,
        /// Write the line's public registry instead of a hub
        #[arg(long)]
        line: bool,
        /// With a project, a new or empty directory for a copy of its files, the hub left as it is; with --line, the file of the registry
        #[arg(long, value_name = "PATH", conflicts_with_all = ["hub", "all", "adopt", "forget"])]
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
    /// Connect your coding assistants: the record, the MCP server, the skill, the hooks that close a sitting and recall it
    Connect {
        /// Which of them; every one found on this machine when omitted
        #[arg(value_name = "ASSISTANT")]
        assistants: Vec<Assistant>,
    },
    /// Serve the record over MCP, on stdin and stdout
    Mcp,
    /// Read one recorded event whole: a wish, a question, a decision the packet shortened
    Event {
        /// Ids of the events, as the packet, the queue or a search lists them in brackets
        #[arg(value_parser = event_id, required = true, value_name = "ID")]
        ids: Vec<i64>,
    },
    /// Put a record right: it says the new words in place of the old, which are kept beside it
    Correct {
        /// Id of the event, as the packet lists it
        #[arg(value_parser = event_id)]
        id: i64,
        /// What is true, whole, or `-` to read it from standard input
        #[arg(required_unless_present_any = ["kind", "options", "advice", "opens", "place", "due"])]
        text: Option<String>,
        /// Of an open question: what it asks of the owner
        #[arg(long, value_name = "KIND")]
        kind: Option<crate::db::AskKind>,
        /// The answers to choose from, in place of those it had; repeat for each. Empty takes them off, as with the parts below
        #[arg(long = "option", value_name = "ANSWER")]
        options: Vec<String>,
        /// Which answer you would take, and why
        #[arg(long, value_name = "TEXT")]
        advice: Option<String>,
        /// What an answer lets through; repeat for each
        #[arg(long, value_name = "TEXT")]
        opens: Vec<String>,
        /// Where the owner has to be to answer it
        #[arg(long = "at", value_name = "PLACE")]
        place: Option<String>,
        /// The day the answer is needed by
        #[arg(long, value_name = "DAY")]
        due: Option<String>,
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
        /// It is asked in another question of the project now: this one is closed, and the answer to that one is its answer
        #[arg(long, value_name = "ID", value_parser = event_id, conflicts_with_all = ["answer", "built", "still", "option", "approve", "later"])]
        into: Option<i64>,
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
        /// One part of a text too long to arrive whole, by its number
        #[arg(long, value_name = "N", conflicts_with = "json")]
        part: Option<usize>,
    },
    /// Copy the record aside, and to the second place its profile names
    Backup {
        /// How many of the newest copies to keep; of the older ones the last of each day stays for a week and of each week for two months
        #[arg(long, default_value_t = copies::KEEP, value_name = "N")]
        keep: usize,
        /// List the copies instead of taking one
        #[arg(long)]
        list: bool,
    },
    /// Put a copy of the record in place of the record, which is kept aside; with no copy named, list what there is
    Restore {
        /// The copy: its name, its path, or a folder of copies for the newest in it
        copy: Option<String>,
        /// Only prove the copy, and say what it holds
        #[arg(long)]
        check: bool,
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
