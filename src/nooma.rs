//! nooma, the line's offline search, as what rigger knows of the code.
//!
//! rigger builds no index of a repository (ADR 0006). nooma has one, and says of
//! every module what it is in its own words: the comment the file opens with.
//! That is the one thing about a module no list of names carries, and it is what
//! an assistant otherwise opens file after file to find out.
//!
//! ```text
//! nooma repo summary <repository> --json --no-refresh
//! nooma repo index <repository>
//! ```
//!
//! The first is asked for the packet, and only of what the index already holds:
//! a session must not begin by waiting for a large repository to be read. The
//! second brings the index up to date when a sitting ends, which is when the
//! code has just changed and nobody is waiting. A machine without nooma, or a
//! repository it has not read yet, is a packet that says nothing of the code.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;

use crate::db::{Db, Kind, Project};
use crate::neighbour::{self, Ran};

/// The environment variable naming the nooma to run; see `neighbour::program`.
pub const NOOMA_ENV: &str = "RIGGER_NOOMA";

/// How long the packet waits for what the index holds.
const PATIENCE: Duration = Duration::from_secs(5);

/// How long the end of a sitting waits for the index. A repository of a few
/// thousand files takes half a minute the first time and a moment after that.
const READING: Duration = Duration::from_secs(120);

/// How many of the latest recorded changes say where the work is. Reading what
/// a commit changed is the dear part of the section - every line of it is
/// counted - and the last twenty say as much as the last hundred.
const LATELY: u32 = 20;

/// What nooma prints of a repository: the fields rigger reads. The rest are
/// ignored, so nooma may say more.
#[derive(Debug, Deserialize)]
pub struct Summary {
    /// The commit the index was read at.
    pub commit: String,
    pub modules: Vec<Module>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Module {
    /// From the root of the repository, with `/` between the parts.
    pub path: String,
    /// The comment the file opens with; `null` where it has none.
    #[serde(default)]
    pub header: Option<String>,
}

fn ask(args: &[&str], patience: Duration) -> Option<String> {
    let program = neighbour::program("nooma", NOOMA_ENV)?;
    match neighbour::run(&program, args, patience) {
        Ran::Said(text) => Some(text),
        Ran::Absent | Ran::Refused(_) => None,
    }
}

/// Whether there is code to ask of.
fn has_code(project: &Project) -> bool {
    project.kind == Kind::Repo && Path::new(&project.path).is_dir()
}

/// What nooma knows of a project's modules, the ones worked on lately first.
///
/// Only the modules that say what they are, and not the tests: what a test holds
/// follows from what it is a test of.
pub fn modules(db: &Db, project: &Project) -> Option<Summary> {
    if !has_code(project) {
        return None;
    }
    let said = ask(&["repo", "summary", &project.path, "--json", "--no-refresh"], PATIENCE)?;
    let mut summary: Summary = serde_json::from_str(&said).ok()?;
    summary
        .modules
        .retain(|module| module.header.as_deref().is_some_and(|h| !h.trim().is_empty()) && !is_test(&module.path));
    by_work(&mut summary.modules, &touched_lately(db, project));
    Some(summary)
}

/// Brings nooma's index of a project up to date. What it comes to is nobody's
/// to act on at the end of a sitting, so nothing is said of it.
pub fn refresh(project: &Project) {
    if has_code(project) {
        let _ = ask(&["repo", "index", &project.path], READING);
    }
}

/// The paths each of the latest changes touched, the newest change first.
fn touched_lately(db: &Db, project: &Project) -> Vec<Vec<String>> {
    let Ok(repo) = crate::git::open(&project.path) else {
        return Vec::new();
    };
    let hashes = db.latest_commits(project.id, LATELY).unwrap_or_default();
    // A commit a rewritten history no longer holds says nothing, and costs
    // nothing but its own word.
    hashes.iter().filter_map(|hash| crate::git::paths_of(&repo, hash).ok()).collect()
}

/// Puts the modules in the order of the work on them: the most of the latest
/// changes first, then the one changed last, then the path.
fn by_work(modules: &mut [Module], lately: &[Vec<String>]) {
    let mut work: HashMap<&str, (usize, usize)> = HashMap::new();
    for (age, paths) in lately.iter().enumerate() {
        for path in paths {
            work.entry(path.as_str()).or_insert((0, age)).0 += 1;
        }
    }
    let rank = |module: &Module| match work.get(module.path.as_str()) {
        Some((times, age)) => (usize::MAX - times, *age),
        None => (usize::MAX, usize::MAX),
    };
    modules.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.path.cmp(&b.path)));
}

/// Whether a path is a test's, by the names the common languages give them.
fn is_test(path: &str) -> bool {
    let mut parts: Vec<&str> = path.split('/').collect();
    let file = parts.pop().unwrap_or_default();
    let stem = file.split('.').next().unwrap_or_default();
    parts
        .iter()
        .any(|dir| matches!(*dir, "tests" | "test" | "__tests__" | "e2e" | "spec" | "fixtures"))
        || file.contains(".test.")
        || file.contains(".spec.")
        || stem == "tests"
        || stem.ends_with("_test")
        || stem.starts_with("test_")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module(path: &str) -> Module {
        Module {
            path: path.to_string(),
            header: Some("What it is.".to_string()),
        }
    }

    /// Where the work is comes first, by how much of it there was, then by how
    /// recent; what nobody touched keeps the order of its paths.
    #[test]
    fn modules_come_in_the_order_of_the_work_on_them() {
        let mut modules: Vec<Module> = ["src/a.rs", "src/b.rs", "src/c.rs", "src/d.rs"].iter().map(|p| module(p)).collect();
        let lately = [
            vec!["src/d.rs".to_string(), "README.md".to_string()],
            vec!["src/c.rs".to_string()],
            vec!["src/c.rs".to_string()],
        ];
        by_work(&mut modules, &lately);
        let order: Vec<&str> = modules.iter().map(|m| m.path.as_str()).collect();
        assert_eq!(order, ["src/c.rs", "src/d.rs", "src/a.rs", "src/b.rs"]);
    }

    #[test]
    fn a_test_is_known_by_where_it_is_and_what_it_is_called() {
        for path in [
            "tests/queue.rs",
            "src/lib/chat.test.ts",
            "pkg/server_test.go",
            "a/__tests__/b.js",
            "src/db/tests.rs",
            "test_api.py",
        ] {
            assert!(is_test(path), "{path}");
        }
        for path in ["src/queue.rs", "src/latest.rs", "src/testament.rs", "contest/main.go"] {
            assert!(!is_test(path), "{path}");
        }
    }
}
