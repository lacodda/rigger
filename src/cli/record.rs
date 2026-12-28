//! The commands that write down what happened: notes, texts, sittings, the
//! tray of a card.

use std::path::PathBuf;

use clap::Subcommand;

use crate::tray;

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

#[derive(Subcommand)]
pub(crate) enum DocCommand {
    /// List the documents of a project, and the prose of its hub's own files
    List {
        /// Project name; the project of the current directory when omitted
        project: Option<String>,
        /// Only this kind: vision, decisions, research, rituals, template, other, prose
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
        /// One part of a text too long to arrive whole, by its number
        #[arg(long, value_name = "N", conflicts_with = "json")]
        part: Option<usize>,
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
pub(crate) enum SessionCommand {
    /// Open a sitting; everything recorded until `end` belongs to it
    Start {
        /// Project name, or a card's key; what the working directory is in when omitted: the card of its branch at a desk, or else the project
        project: Option<String>,
    },
    /// Close the sitting and say what it held
    End {
        /// Project name, or a card's key; what the working directory is in when omitted: the card of its branch at a desk, or else the project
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
        /// Project name, or a card's key; what the working directory is in when omitted: the card of its branch at a desk, or else the project
        project: Option<String>,
        /// A title for the entry
        #[arg(long, value_name = "TEXT")]
        heading: Option<String>,
    },
    /// Say what this conversation has done, over all its sittings and projects: what its report is written from
    Report {
        /// Only this project, or this card by its key; everything it worked on when omitted
        project: Option<String>,
        /// Only from this day on: 2026-11-06, 7d, today
        #[arg(long, value_name = "DAY")]
        since: Option<String>,
        /// Everybody's work, not this conversation's alone; of today, unless --since says from when
        #[arg(long)]
        all: bool,
    },
    /// Say what this conversation is in the middle of, for a hook to tell it when its beginning has been cut off
    Recall,
}
