//! The commands of the plan: tasks, versions, themes, milestones, and what
//! waits outside it.

use clap::Subcommand;

use super::{NoteKind, PROJECT, event_id};
use crate::context;
use crate::db::LaterKind;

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
    /// Close cards or tasks of a plan: done by default, or the status given
    Close {
        /// Card key, alias, or the id the packet or `plan` lists; several at once; the open card when omitted
        #[arg(value_name = "TASK")]
        tasks: Vec<String>,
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
    /// Give tasks a status: new, active, waiting-handoff, frozen, done or dropped
    Status {
        /// Card key, alias, or the id the packet or `plan` lists; several at once
        #[arg(value_name = "TASK", required = true)]
        tasks: Vec<String>,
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
pub(crate) enum VersionCommand {
    /// The whole plan of a project: every version to come, in order
    List {
        /// Project name; the project of the current directory when omitted
        project: Option<String>,
        /// With the versions already shipped
        #[arg(long)]
        all: bool,
    },
    /// Versions whole: the number, the week it is aimed at, how far it got, its tasks
    Show {
        /// Project name
        project: String,
        /// Version, as the record spells it; several at once; the stage being built when omitted
        #[arg(value_name = "VERSION")]
        versions: Vec<String>,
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
        /// What there is to know about it beyond its tasks, or `-` to read it from standard input; an empty text takes it away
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
        /// What there is to know about it beyond its tasks, or `-` to read it from standard input; an empty text takes it away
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
