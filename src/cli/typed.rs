//! What was typed, read as it was meant: a project by its folder, a second
//! word that is a name, and a refusal that says what to type instead.

use clap::CommandFactory;
use clap::error::{ContextKind, ContextValue, ErrorKind};

use super::{Cli, PROJECT, PROJECT_OR_TASK};

/// The commands a person types. The rest are how an assistant reads and writes
/// the record: they work the same, and `--help --all` lists them.
pub(super) const OWNER_COMMANDS: [&str; 14] = [
    "go", "today", "queue", "priority", "inbox", "ideas", "show", "config", "init", "connect", "project", "doctor", "update", "help",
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
pub(super) const FREE_TEXT: [&str; 9] = ["TEXT", "NOTE", "TITLE", "BODY", "SUMMARY", "WHY", "ANSWER", "ROLE", "QUERY"];

/// What a value is called in the help: the name it was given, or for a
/// positional without one, its id the way the help prints it.
pub(super) fn value_name(arg: &clap::Arg) -> String {
    match arg.get_value_names().and_then(|names| names.first()) {
        Some(name) => name.to_string(),
        None => arg.get_id().as_str().to_uppercase(),
    }
}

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
