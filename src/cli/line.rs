//! The commands of the line: its projects, their ties, the profiles.

use std::path::PathBuf;

use clap::Subcommand;

use super::PROJECT;
use crate::link;
use crate::profile;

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
        /// A second place for the copies of the record: a folder on another disk, or one a cloud takes away
        #[arg(long, value_name = "DIR")]
        copies: Option<PathBuf>,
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
        /// A second place for the copies of the record: a folder on another disk, or one a cloud takes away
        #[arg(long, value_name = "DIR")]
        copies: Option<PathBuf>,
    },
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
    /// Say that the folder projects lie in is at another path now
    Moved {
        /// The folder as the record knows it: one project's, or the one many lie in
        from: String,
        /// Where it is now
        to: PathBuf,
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
