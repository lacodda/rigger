use super::typed::{FREE_TEXT, OWNER_COMMANDS, value_name};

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
const WORDS: [&str; 47] = [
    "ABOUT",
    "ACCENT",
    "ACCENT2",
    "ALIAS",
    "AREA",
    "ASSISTANT",
    "BRANCH",
    "BUDGET",
    "CHANGE",
    "CHANNEL",
    "CODE",
    "COMMAND",
    "COPY",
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
            let name = value_name(arg);
            let free = FREE_TEXT.contains(&name.as_str());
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
    for owner in OWNER_COMMANDS {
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
