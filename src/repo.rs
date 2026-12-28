//! What a repository says about itself: its name and its origin remote.
//!
//! The name is the directory name. A manifest often declares something else -
//! the crate `sample-cli` for the product `sample`, a `*-workspace` root for a
//! monorepo - and that is the publishing name, not the one the owner uses in
//! conversation. `--name` overrides when the directory is not it either.
//!
//! The remote is read from `.git/config` directly; history and tags are read
//! through furca-core (see `git`), never through a spawned `git`.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// The project name: the repository's directory name.
pub fn detect_name(root: &Path) -> String {
    root.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "project".to_string())
}

/// The URL of the `origin` remote, if the repository has one.
pub fn detect_remote(root: &Path) -> Option<String> {
    let config = git_config(root)?;
    let mut in_origin = false;
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_origin = line == "[remote \"origin\"]";
            continue;
        }
        if !in_origin {
            continue;
        }
        if let Some((key, value)) = line.split_once('=')
            && key.trim() == "url"
        {
            return Some(value.trim().to_string());
        }
    }
    None
}

fn git_config(root: &Path) -> Option<String> {
    std::fs::read_to_string(git_dirs(root)?.shared.join("config")).ok()
}

/// The directories git keeps a checkout in.
struct GitDirs {
    /// The checkout's own: its `HEAD`.
    own: PathBuf,
    /// The one every worktree of the repository shares: references, settings.
    shared: PathBuf,
}

/// `.git` is a directory in a plain checkout and a pointer file in a worktree
/// or a submodule. A worktree's own directory names the shared one in turn; a
/// submodule's is both.
fn git_dirs(root: &Path) -> Option<GitDirs> {
    let dot_git = root.join(".git");
    let own = if dot_git.is_dir() {
        dot_git
    } else {
        let pointer = std::fs::read_to_string(&dot_git).ok()?;
        root.join(pointer.trim().strip_prefix("gitdir:")?.trim())
    };
    let shared = match std::fs::read_to_string(own.join("commondir")) {
        Ok(shared) => own.join(shared.trim()),
        Err(_) => own.clone(),
    };
    Some(GitDirs { own, shared })
}

/// Who works in a checkout, by what git wrote down about it.
#[derive(Debug, PartialEq, Eq)]
pub struct Hand {
    pub name: String,
    pub email: String,
    /// Whether anything was committed here.
    pub committed: bool,
}

/// Every move of a checkout's `HEAD` is signed in its log, the clone among
/// them, with the name git found for whoever made it. `None` when there is no
/// log to tell by.
pub fn hand(root: &Path) -> Option<Hand> {
    let log = std::fs::read(git_dirs(root)?.own.join("logs").join("HEAD")).ok()?;
    let log = String::from_utf8_lossy(&log);
    // `<from> <to> Ada Lovelace <ada@example.com> 1700000000 +0300\tcommit: ...`
    let (signed, _) = log.lines().last()?.split_once('\t')?;
    let (before, _) = signed.rsplit_once('>')?;
    let (before, email) = before.rsplit_once('<')?;
    let name = before.splitn(3, ' ').nth(2)?.trim();
    let committed = log.lines().filter_map(|line| line.split_once('\t')).any(|(_, did)| did.starts_with("commit"));
    Some(Hand {
        name: name.to_string(),
        email: email.to_string(),
        committed,
    })
}

/// Where every reference of a repository points and how it is set up, as one
/// number: the same number, and a read of its history says what the last one
/// did. `None` when that cannot be told, so that the history is read.
///
/// By what the files say rather than by when they were written: two pushes in
/// a second are one moment to a file system and two states of a repository.
pub fn state(root: &Path) -> Option<u64> {
    let GitDirs { own, shared } = git_dirs(root)?;
    // References in a table are not in files to be read here.
    if shared.join("reftable").exists() {
        return None;
    }
    let mut state = DefaultHasher::new();
    std::fs::read(own.join("HEAD")).ok()?.hash(&mut state);
    for file in ["packed-refs", "config", "shallow"] {
        match std::fs::read(shared.join(file)) {
            Ok(said) => Some(said).hash(&mut state),
            Err(e) if e.kind() == ErrorKind::NotFound => None::<Vec<u8>>.hash(&mut state),
            Err(_) => return None,
        }
    }
    loose_refs(&shared.join("refs"), &mut state).ok()?;
    Some(state.finish())
}

/// The references kept a file each, in the order of their names.
fn loose_refs(directory: &Path, state: &mut DefaultHasher) -> std::io::Result<()> {
    let mut entries = std::fs::read_dir(directory)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        entry.path().hash(state);
        if entry.file_type()?.is_dir() {
            loose_refs(&entry.path(), state)?;
        } else {
            std::fs::read(entry.path())?.hash(state);
        }
    }
    Ok(())
}

/// The one line about a project that is in force: its manifest's, else the
/// one the record holds.
///
/// Every screen that names what a project is reads it here - the skill, the
/// line's skill, `show`, the registry - so that a project described in two
/// places cannot be described two ways. The record's line is written only
/// where the manifest is silent (`project set --about` refuses otherwise),
/// and the manifest still wins should it gain a description later.
pub fn about(project: &crate::db::Project) -> Option<String> {
    let manifest = if project.kind.has_a_place() {
        detect_about(Path::new(&project.path))
    } else {
        None
    };
    manifest.or_else(|| project.about.clone())
}

/// One line about the project, from the manifest that publishes it.
///
/// The `description` of a `Cargo.toml` or a `package.json` - written once by
/// the owner for the registry, and good enough for a skill's front matter to
/// say what the name stands for. Nothing is guessed when none says anything.
///
/// Every manifest at the root is read before any member's. A root speaks
/// for the repository; a member speaks for its crate or package, and picking
/// one does not say "no description" - it says something confidently wrong.
/// A desktop app built with Tauri keeps the product's line in the root
/// `package.json` beside a Cargo workspace with none, and reading the
/// workspace's members first named one product after its command-line crate
/// and another after its scanning engine.
pub fn detect_about(root: &Path) -> Option<String> {
    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).ok();
    let npm = std::fs::read_to_string(root.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    if let Some(text) = &cargo {
        if let Some(about) = section_description(text, "[package]") {
            return Some(about);
        }
        // A workspace states what its members share in `[workspace.package]`,
        // and that is where a product split into crates keeps its own line:
        // members inherit it with `description.workspace = true`. Read before
        // any member, because a member speaks for its crate - a relay
        // came back as "The wire format of the relay", true of the first member and
        // false of the product.
        if let Some(about) = section_description(text, "[workspace.package]") {
            return Some(about);
        }
    }
    if let Some(about) = npm.as_ref().and_then(json_description) {
        return Some(about);
    }
    // A workspace root has no description of its own, and the product's
    // lives in one of its members. Reading only the root gave five projects
    // of this line no description at all - in the skill an assistant reads,
    // in the public registry, and on the project's own screen - and nothing
    // said so, because a project genuinely without a description looks
    // exactly the same.
    if let Some(text) = &cargo
        && let Some(about) = workspace_description(root, text)
    {
        return Some(about);
    }
    npm_workspace_description(root, npm.as_ref())
}

/// The `description` of a parsed `package.json`, if it states one.
fn json_description(json: &serde_json::Value) -> Option<String> {
    let about = json.get("description")?.as_str()?.trim();
    (!about.is_empty()).then(|| about.to_string())
}

/// The description of the npm package that is the product, in a workspace
/// whose root says nothing: the member named after the project, or
/// `<project>-cli`.
///
/// Only a member named so is an answer. The first member that describes
/// itself is a guess the Cargo side makes for a workspace of one crate that
/// speaks; a package workspace is a design system's primitives or an app's
/// plugins, and the first of those is never the product.
fn npm_workspace_description(root: &Path, npm: Option<&serde_json::Value>) -> Option<String> {
    let name = root.file_name()?.to_string_lossy().to_string();
    let mut patterns: Vec<String> = Vec::new();
    // pnpm keeps the list in its own file; npm and yarn in `workspaces`.
    if let Ok(text) = std::fs::read_to_string(root.join("pnpm-workspace.yaml")) {
        patterns.extend(pnpm_packages(&text));
    }
    if let Some(list) = npm.and_then(|j| j.get("workspaces")).and_then(|w| w.as_array()) {
        patterns.extend(list.iter().filter_map(|p| p.as_str()).map(str::to_string));
    }
    for wanted in [name.clone(), format!("{name}-cli")] {
        for pattern in &patterns {
            // `packages/*` names a directory of members; anything else names
            // one member. The member is found by its directory, as a crate is.
            let dir = match pattern.strip_suffix("/*") {
                Some(parent) => root.join(parent).join(&wanted),
                None if pattern.rsplit('/').next() == Some(wanted.as_str()) => root.join(pattern),
                None => continue,
            };
            let about = std::fs::read_to_string(dir.join("package.json"))
                .ok()
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
                .and_then(|json| json_description(&json));
            if about.is_some() {
                return about;
            }
        }
    }
    None
}

/// The entries of the `packages:` list in a `pnpm-workspace.yaml`.
///
/// Read by hand, as the Cargo lists are: the list is a run of `- 'glob'`
/// lines under one key, and a YAML parser for that would be a dependency
/// for twenty lines.
fn pnpm_packages(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_list = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if !line.starts_with([' ', '\t', '-']) && !trimmed.is_empty() {
            in_list = trimmed == "packages:";
            continue;
        }
        if in_list && let Some(item) = trimmed.strip_prefix('-') {
            let item = item.trim().trim_matches(['"', '\'']).trim();
            if !item.is_empty() && !item.starts_with('!') {
                out.push(item.to_string());
            }
        }
    }
    out
}

/// The `description` a manifest states in one section, such as its own
/// `[package]` or the `[workspace.package]` its members share.
///
/// Only a written string counts. A member that inherits - spelt
/// `description.workspace = true` or `description = { workspace = true }` -
/// says nothing of its own rather than something wrong; the second form
/// came back as the text `{ workspace = true }` before strings were asked
/// for.
fn section_description(text: &str, section: &str) -> Option<String> {
    let mut in_section = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_section = line == section;
            continue;
        }
        if in_section
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "description"
        {
            let value = value.trim();
            let Some(quote) = value.chars().next().filter(|c| *c == '"' || *c == '\'') else {
                continue;
            };
            let value = value.trim_matches(quote).trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

/// The description of the member that is the product.
///
/// A workspace splits a product into crates, and only one of them is the
/// product - the rest are the library it is built on and the plugins it
/// loads. Their descriptions describe those parts, so picking the wrong
/// member does not say "no description": it says something confidently
/// wrong. widget came back as "Core library for widget", which is true of the
/// crate and false of the product.
///
/// So the member is chosen, in order: the one named after the project,
/// then the one named `<project>-cli`, which is how this line names the
/// crate that ships. Only if neither is there does it fall back to the
/// first member that describes itself - a guess, but a guess in a
/// workspace that has not said which crate is the product.
fn workspace_description(root: &Path, text: &str) -> Option<String> {
    let members = workspace_members(text);
    if members.is_empty() {
        return None;
    }
    let name = root.file_name()?.to_string_lossy().to_string();
    let described = |member: &String| -> Option<String> {
        let text = std::fs::read_to_string(root.join(member).join("Cargo.toml")).ok()?;
        section_description(&text, "[package]")
    };
    let basename = |member: &String| member.rsplit(['/', '\\']).next().unwrap_or(member).to_string();
    for wanted in [name.clone(), format!("{name}-cli")] {
        if let Some(about) = members.iter().find(|m| basename(m) == wanted).and_then(described) {
            return Some(about);
        }
    }
    members.iter().find_map(&described)
}

/// The paths a `[workspace]` lists as members.
///
/// Read by hand rather than with a TOML parser, as the rest of this module
/// is: the list is written on one line or over many, and both forms are in
/// this line's repositories.
fn workspace_members(text: &str) -> Vec<String> {
    let mut members = Vec::new();
    let mut in_workspace = false;
    let mut in_list = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') && !in_list {
            in_workspace = line == "[workspace]";
            continue;
        }
        if !in_workspace {
            continue;
        }
        let rest = match line.split_once('=') {
            Some((key, rest)) if key.trim() == "members" => {
                in_list = true;
                rest.trim()
            }
            _ if in_list => line,
            _ => continue,
        };
        for piece in rest.trim_start_matches('[').trim_end_matches(']').split(',') {
            let piece = piece.trim().trim_matches('"').trim();
            if !piece.is_empty() {
                members.push(piece.to_string());
            }
        }
        if rest.contains(']') {
            in_list = false;
        }
    }
    members
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A checkout and a worktree of it, as git lays them out.
    fn checkout_and_worktree() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (root, tree) = (dir.path().join("sample"), dir.path().join("sample-next"));
        let git = root.join(".git");
        let own = git.join("worktrees").join("sample-next");
        for made in [git.join("refs").join("heads"), git.join("refs").join("tags"), own.clone(), tree.clone()] {
            std::fs::create_dir_all(made).unwrap();
        }
        let config = "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = https://github.com/acme/sample.git\n";
        std::fs::write(git.join("config"), config).unwrap();
        std::fs::write(git.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(own.join("HEAD"), "ref: refs/heads/next\n").unwrap();
        std::fs::write(own.join("commondir"), "../..\n").unwrap();
        std::fs::write(tree.join(".git"), format!("gitdir: {}\n", own.display())).unwrap();
        (dir, root, tree)
    }

    #[test]
    fn a_checkout_tells_who_works_in_it() {
        let (_dir, root, tree) = checkout_and_worktree();
        assert_eq!(hand(&root), None);
        let logs = root.join(".git/logs");
        std::fs::create_dir_all(&logs).unwrap();
        let cloned = "0000 1111 Ada Lovelace <ada@example.com> 1700000000 +0300\tclone: from https://github.com/acme/sample.git\n";
        std::fs::write(logs.join("HEAD"), cloned).unwrap();
        let ada = |committed| {
            Some(Hand {
                name: "Ada Lovelace".into(),
                email: "ada@example.com".into(),
                committed,
            })
        };
        assert_eq!(hand(&root), ada(false));
        let worked = "1111 2222 Ada Lovelace <ada@example.com> 1700000100 +0300\tcommit (amend): Read a sheet\n";
        let pulled = "2222 3333 Ada Lovelace <ada@example.com> 1700000200 +0300\tpull: Fast-forward\n";
        std::fs::write(logs.join("HEAD"), format!("{cloned}{worked}{pulled}")).unwrap();
        assert_eq!(hand(&root), ada(true));
        // A worktree has a log of its own.
        assert_eq!(hand(&tree), None);
    }

    #[test]
    fn a_worktree_has_the_address_of_its_repository() {
        let (_dir, root, tree) = checkout_and_worktree();
        assert_eq!(detect_remote(&root).as_deref(), Some("https://github.com/acme/sample.git"));
        assert_eq!(detect_remote(&tree), detect_remote(&root));
    }

    #[test]
    fn a_state_is_told_from_the_one_before_it() {
        let (_dir, root, tree) = checkout_and_worktree();
        let git = root.join(".git");
        let mut seen = vec![state(&root).unwrap()];
        assert_eq!(state(&root), Some(seen[0]), "nothing has changed");
        assert_ne!(state(&tree), Some(seen[0]), "a worktree is on a branch of its own");

        // Each is a commit, a tag, a branch by another name, a packed tag, an
        // address: what the record is told from a repository.
        std::fs::write(git.join("refs/heads/main"), "1111\n").unwrap();
        seen.push(state(&root).unwrap());
        std::fs::write(git.join("refs/heads/main"), "2222\n").unwrap();
        seen.push(state(&root).unwrap());
        std::fs::write(git.join("refs/tags/v0.1.0"), "2222\n").unwrap();
        seen.push(state(&root).unwrap());
        std::fs::rename(git.join("refs/tags/v0.1.0"), git.join("refs/tags/v0.1.1")).unwrap();
        seen.push(state(&root).unwrap());
        std::fs::write(git.join("packed-refs"), "2222 refs/tags/v0.1.0\n").unwrap();
        seen.push(state(&root).unwrap());
        std::fs::write(git.join("config"), "[remote \"origin\"]\n\turl = https://github.com/acme/widget.git\n").unwrap();
        seen.push(state(&root).unwrap());
        let told: std::collections::HashSet<u64> = seen.iter().copied().collect();
        assert_eq!(told.len(), seen.len(), "{seen:?}");

        assert_eq!(state(&root.join("nowhere")), None);
        // References that are not in files are not read here.
        std::fs::create_dir(git.join("reftable")).unwrap();
        assert_eq!(state(&root), None);
    }

    /// Five projects of this line are workspaces whose root states no
    /// description, and every one came back as "a project recorded in
    /// rigger". Nothing said so, because a project genuinely without a
    /// description looks the same.
    #[test]
    fn a_workspace_is_described_by_the_member_that_is_the_product() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("sample");
        std::fs::create_dir_all(root.join("crates").join("sample")).unwrap();
        std::fs::create_dir_all(root.join("crates").join("sample-core")).unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/sample\", \"crates/sample-core\"]\nresolver = \"3\"\n\n[workspace.package]\nversion = \"0.2.0\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("crates").join("sample").join("Cargo.toml"),
            "[package]\nname = \"sample\"\ndescription = \"Local semantic search\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("crates").join("sample-core").join("Cargo.toml"),
            "[package]\nname = \"sample-core\"\ndescription = \"The library behind it\"\n",
        )
        .unwrap();

        assert_eq!(detect_about(&root).as_deref(), Some("Local semantic search"));
    }

    /// The crate that ships wins over the library it is built on, however
    /// the list is ordered - and the list is read whether it was written
    /// on one line or over many, both of which are in this line's
    /// repositories.
    ///
    /// Picking the wrong member is worse than picking none: widget came back
    /// as "Core library for widget", which is true of the crate and false of
    /// the product, and reads as an answer rather than as a gap.
    #[test]
    fn the_crate_that_ships_wins_over_the_library_it_sits_on() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("widget");
        for member in ["widget-core", "widget-cli"] {
            std::fs::create_dir_all(root.join("crates").join(member)).unwrap();
        }
        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = [\n    \"crates/widget-core\",\n    \"crates/widget-cli\",\n]\nresolver = \"2\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("crates").join("widget-core").join("Cargo.toml"),
            "[package]\nname = \"widget-core\"\ndescription = \"Core library for widget\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("crates").join("widget-cli").join("Cargo.toml"),
            "[package]\nname = \"widget-cli\"\ndescription = \"An inconspicuous encrypted store\"\n",
        )
        .unwrap();
        assert_eq!(detect_about(&root).as_deref(), Some("An inconspicuous encrypted store"));

        // And a member named exactly after the project outranks even that.
        let named = dir.path().join("sample");
        for member in ["sample-cli", "sample"] {
            std::fs::create_dir_all(named.join("crates").join(member)).unwrap();
        }
        std::fs::write(named.join("Cargo.toml"), "[workspace]\nmembers = [\"crates/sample-cli\", \"crates/sample\"]\n").unwrap();
        std::fs::write(
            named.join("crates").join("sample-cli").join("Cargo.toml"),
            "[package]\nname = \"sample-cli\"\ndescription = \"The wrapper\"\n",
        )
        .unwrap();
        std::fs::write(
            named.join("crates").join("sample").join("Cargo.toml"),
            "[package]\nname = \"sample\"\ndescription = \"The product\"\n",
        )
        .unwrap();
        assert_eq!(detect_about(&named).as_deref(), Some("The product"));
    }

    /// A workspace whose product is named otherwise still says something:
    /// the one member that describes itself is the answer.
    #[test]
    fn a_workspace_with_one_described_member_means_that_one() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("gadget");
        std::fs::create_dir_all(root.join("crates").join("api")).unwrap();
        std::fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = [\"crates/api\"]\n").unwrap();
        std::fs::write(
            root.join("crates").join("api").join("Cargo.toml"),
            "[package]\nname = \"api\"\ndescription = \"Household bookkeeping\"\n",
        )
        .unwrap();
        assert_eq!(detect_about(&root).as_deref(), Some("Household bookkeeping"));

        // A workspace whose members say nothing is still nothing, rather
        // than an error or an invented line.
        let bare = dir.path().join("bare");
        std::fs::create_dir_all(bare.join("crates").join("x")).unwrap();
        std::fs::write(bare.join("Cargo.toml"), "[workspace]\nmembers = [\"crates/x\"]\n").unwrap();
        std::fs::write(bare.join("crates").join("x").join("Cargo.toml"), "[package]\nname = \"x\"\n").unwrap();
        assert_eq!(detect_about(&bare), None);
    }

    /// A workspace that keeps the product's line in `[workspace.package]`
    /// is described by it, ahead of any member: the first member speaks for
    /// its own crate. Before, the members were read and the first one that
    /// described itself won - "the wire format", true of a crate and false
    /// of the product - while the member that inherits the workspace's line
    /// was passed over as silent.
    #[test]
    fn the_workspace_package_speaks_for_the_product_before_any_member() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("relay");
        for member in ["relay-proto", "relay-server"] {
            std::fs::create_dir_all(root.join("crates").join(member)).unwrap();
        }
        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/relay-proto\", \"crates/relay-server\"]\n\n[workspace.package]\nversion = \"0.5.0\"\ndescription = \"A sync relay\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("crates").join("relay-proto").join("Cargo.toml"),
            "[package]\nname = \"relay-proto\"\ndescription = \"The wire format of relay\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("crates").join("relay-server").join("Cargo.toml"),
            "[package]\nname = \"relay-server\"\ndescription.workspace = true\n",
        )
        .unwrap();
        assert_eq!(detect_about(&root).as_deref(), Some("A sync relay"));

        // The root's own package still comes first.
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname = \"relay\"\ndescription = \"The root\"\n\n[workspace]\nmembers = [\"crates/relay-proto\"]\n\n[workspace.package]\ndescription = \"A sync relay\"\n",
        )
        .unwrap();
        assert_eq!(detect_about(&root).as_deref(), Some("The root"));
    }

    /// A desktop app keeps the product's line in the root `package.json`,
    /// beside a Cargo workspace that says nothing. Its members describe
    /// themselves - the command-line crate, the engine - and reading them
    /// first named the product after one of its parts.
    #[test]
    fn a_root_package_json_speaks_before_any_member() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("fork");
        for member in ["fork-core", "fork-cli"] {
            std::fs::create_dir_all(root.join("crates").join(member)).unwrap();
        }
        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/fork-core\", \"crates/fork-cli\"]\n\n[workspace.package]\nversion = \"0.5.0\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("crates").join("fork-core").join("Cargo.toml"),
            "[package]\nname = \"fork-core\"\ndescription = \"The engine behind fork\"\n",
        )
        .unwrap();
        std::fs::write(
            root.join("crates").join("fork-cli").join("Cargo.toml"),
            "[package]\nname = \"fork\"\ndescription = \"fork: a headless CLI\"\n",
        )
        .unwrap();
        std::fs::write(root.join("package.json"), "{\"name\":\"fork\",\"description\":\"A fast git client\"}").unwrap();
        assert_eq!(detect_about(&root).as_deref(), Some("A fast git client"));

        // Without it, the member that ships is still the answer.
        std::fs::remove_file(root.join("package.json")).unwrap();
        assert_eq!(detect_about(&root).as_deref(), Some("fork: a headless CLI"));
    }

    /// A package workspace is described by the member named after the
    /// project - and by nothing else: its other members are a design
    /// system's primitives or an app's plugins, never the product.
    #[test]
    fn a_package_workspace_is_described_by_the_member_named_after_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("kit");
        for member in ["icons", "kit"] {
            std::fs::create_dir_all(root.join("packages").join(member)).unwrap();
        }
        std::fs::write(root.join("package.json"), "{\"name\":\"kit-workspace\",\"private\":true}").unwrap();
        std::fs::write(
            root.join("pnpm-workspace.yaml"),
            "packages:\n  - 'packages/*'\n  - '!packages/ignored'\nonlyBuiltDependencies:\n  - esbuild\n",
        )
        .unwrap();
        std::fs::write(
            root.join("packages").join("icons").join("package.json"),
            "{\"name\":\"kit-icons\",\"description\":\"The icons\"}",
        )
        .unwrap();
        std::fs::write(
            root.join("packages").join("kit").join("package.json"),
            "{\"name\":\"kit-ui\",\"description\":\"A design system\"}",
        )
        .unwrap();
        assert_eq!(detect_about(&root).as_deref(), Some("A design system"));

        // No member named so: nothing, rather than the first that speaks.
        std::fs::remove_dir_all(root.join("packages").join("kit")).unwrap();
        assert_eq!(detect_about(&root), None);

        // npm's own list is read the same way.
        let npm = dir.path().join("deck");
        std::fs::create_dir_all(npm.join("apps").join("deck")).unwrap();
        std::fs::write(npm.join("package.json"), "{\"name\":\"deck-root\",\"workspaces\":[\"apps/deck\"]}").unwrap();
        std::fs::write(npm.join("apps").join("deck").join("package.json"), "{\"description\":\"Slides\"}").unwrap();
        assert_eq!(detect_about(&npm).as_deref(), Some("Slides"));
    }

    #[test]
    fn the_packages_of_a_pnpm_workspace_are_its_list_and_no_other() {
        let text = "packages:\n  - packages/*\n  - \"apps/web\"\n  - '!**/test/**'\ncatalog:\n  react: ^19\n";
        assert_eq!(pnpm_packages(text), ["packages/*", "apps/web"]);
    }

    /// An inherited description, in either spelling, is not a description:
    /// the inline-table form used to come back as its own text.
    #[test]
    fn an_inherited_description_says_nothing_rather_than_its_own_syntax() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("relay");
        std::fs::create_dir_all(root.join("crates").join("relay")).unwrap();
        std::fs::create_dir_all(root.join("crates").join("relay-core")).unwrap();
        std::fs::write(root.join("Cargo.toml"), "[workspace]\nmembers = [\"crates/relay\", \"crates/relay-core\"]\n").unwrap();
        std::fs::write(
            root.join("crates").join("relay").join("Cargo.toml"),
            "[package]\nname = \"relay\"\ndescription = { workspace = true }\n",
        )
        .unwrap();
        std::fs::write(
            root.join("crates").join("relay-core").join("Cargo.toml"),
            "[package]\nname = \"relay-core\"\ndescription = 'Core of relay'\n",
        )
        .unwrap();
        assert_eq!(detect_about(&root).as_deref(), Some("Core of relay"));
    }

    #[test]
    fn about_comes_from_the_package_section_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("Cargo.toml"),
            "[package]\nname = \"x\"\ndescription = \"A thing\"\n[dependencies]\ndescription = \"not this\"\n",
        )
        .unwrap();
        assert_eq!(detect_about(dir.path()).as_deref(), Some("A thing"));
    }

    #[test]
    fn about_falls_back_to_package_json_then_to_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(detect_about(dir.path()), None);
        std::fs::write(dir.path().join("package.json"), "{\"name\":\"x\",\"description\":\"From npm\"}").unwrap();
        assert_eq!(detect_about(dir.path()).as_deref(), Some("From npm"));
    }

    #[test]
    fn the_name_is_the_directory_name_whatever_the_manifest_says() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("product");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("Cargo.toml"), "[package]\nname = \"product-cli\"\n").unwrap();
        assert_eq!(detect_name(&root), "product");
    }

    #[test]
    fn remote_is_read_from_the_origin_section_only() {
        let dir = tempfile::tempdir().unwrap();
        let git = dir.path().join(".git");
        std::fs::create_dir(&git).unwrap();
        std::fs::write(
            git.join("config"),
            "[core]\n\tbare = false\n[remote \"upstream\"]\n\turl = https://example.com/upstream.git\n[remote \"origin\"]\n\turl = https://example.com/origin.git\n",
        )
        .unwrap();
        assert_eq!(detect_remote(dir.path()).as_deref(), Some("https://example.com/origin.git"));
    }

    #[test]
    fn a_worktree_pointer_file_is_followed() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real-git");
        std::fs::create_dir(&real).unwrap();
        std::fs::write(real.join("config"), "[remote \"origin\"]\n\turl = git@example.com:o/r.git\n").unwrap();
        let tree = dir.path().join("tree");
        std::fs::create_dir(&tree).unwrap();
        std::fs::write(tree.join(".git"), format!("gitdir: {}\n", real.display())).unwrap();
        assert_eq!(detect_remote(&tree).as_deref(), Some("git@example.com:o/r.git"));
    }

    #[test]
    fn no_git_means_no_remote() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(detect_remote(dir.path()), None);
    }
}
