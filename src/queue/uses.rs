//! Who draws on whom across the work, and whether what one of them broke
//! reaches the other: the packages the manifests ask for, and the ties the
//! record keeps for what no manifest says.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use anyhow::Result;
use serde::Serialize;

use crate::db::Db;

/// One project drawing on another: what `deps` reads from the manifests, and the
/// ties the record keeps for what no manifest says, such as a command's output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Use {
    pub consumer: String,
    pub supplier: String,
    /// The package, or `None` for a tie the record keeps.
    pub package: Option<String>,
    /// The version the manifest asks for.
    pub requirement: Option<String>,
    /// Where the package's manifest is in the supplier's repository, from its
    /// root, `.` for the root; `None` for a tie the record keeps.
    pub directory: Option<String>,
    /// What the record says about the tie.
    pub note: Option<String>,
    /// The tie's id, which `link reads` takes; `None` for a manifest.
    pub link: Option<i64>,
    /// What a tie says the consumer reads of its supplier: commit scopes and
    /// paths. Empty for all of it, and for a manifest, whose package says.
    pub reads: Vec<String>,
    /// Whether the reading is still to come, so that no break reaches it yet.
    pub waits: bool,
    /// The version of the consumer it waits for, when one is named.
    #[serde(skip)]
    pub until: Option<String>,
}

/// Who draws on whom across the work, each pair once, a manifest over a tie.
pub fn uses(db: &Db) -> Result<Vec<Use>> {
    let projects = db.projects()?;
    let repos: Vec<(String, std::path::PathBuf)> = projects
        .iter()
        .filter(|p| p.kind.reads_git())
        .map(|p| (p.name.clone(), std::path::PathBuf::from(&p.path)))
        .collect();
    let mut out: Vec<Use> = crate::deps::uses(&repos)
        .into_iter()
        .map(|u| Use {
            consumer: u.consumer,
            supplier: u.supplier,
            package: Some(u.package),
            requirement: Some(u.requirement),
            directory: Some(u.directory),
            note: None,
            link: None,
            reads: Vec::new(),
            waits: false,
            until: None,
        })
        .collect();
    let working = |name: &str| projects.iter().any(|p| p.name == name);
    let mut ties = Vec::new();
    for project in &projects {
        for link in db.links_of(project.id)? {
            // Seen from both ends, each saying which it is: the consumer's end
            // is the one to read.
            if link.kind != crate::link::Kind::Consumer || !working(&link.far.project) {
                continue;
            }
            // A manifest says more about the same two than a tie that names
            // nothing of what it reads; a tie that names what it reads says
            // what no manifest can, such as the commands one program runs.
            let manifest = out.iter().any(|u| u.consumer == link.near.project && u.supplier == link.far.project);
            if manifest && link.reads.is_empty() {
                continue;
            }
            ties.push(Use {
                consumer: link.near.project.clone(),
                supplier: link.far.project.clone(),
                package: None,
                requirement: None,
                directory: None,
                note: link.note.clone(),
                link: Some(link.id),
                until: link.near.version.clone().filter(|_| link.waits && link.near.shipped == Some(false)),
                reads: link.reads,
                waits: link.waits,
            });
        }
    }
    out.extend(ties);
    out.sort_by(|a, b| {
        a.consumer
            .cmp(&b.consumer)
            .then_with(|| a.supplier.cmp(&b.supplier))
            .then_with(|| a.package.cmp(&b.package))
            .then_with(|| a.link.cmp(&b.link))
    });
    Ok(out)
}

/// One use, in a line.
pub fn use_line(item: &Use) -> String {
    let through = match (&item.package, &item.requirement, &item.note) {
        (Some(package), Some(requirement), _) => format!("{package} {requirement}"),
        (Some(package), None, _) => package.clone(),
        (None, _, Some(note)) => note.clone(),
        (None, _, None) => "a tie in the record".to_string(),
    };
    let mut line = match item.link {
        Some(id) => format!("{} uses {} [{id}] - {through}", item.consumer, item.supplier),
        None => format!("{} uses {} - {through}", item.consumer, item.supplier),
    };
    if !item.reads.is_empty() {
        line.push_str(&format!(" · reads {}", item.reads.join(", ")));
    }
    match (&item.until, item.waits) {
        (Some(version), _) => line.push_str(&format!(" · waits for {} {version}, which brings the reading", item.consumer)),
        (None, true) => line.push_str(" · waits: not read yet"),
        (None, false) => {}
    }
    line
}

/// What a consumer draws on of one supplier, gathered from every way it does:
/// the packages its manifests ask for, and what the record's ties say it
/// reads. What waits is left out: it reads nothing yet.
#[derive(Debug, Default)]
pub(super) struct Drawn {
    /// A tie that names nothing it reads: all of the supplier.
    whole: bool,
    /// The directories of the packages it uses.
    packages: std::collections::BTreeSet<String>,
    /// The commit scopes its ties name.
    scopes: std::collections::BTreeSet<String>,
    /// The paths its ties name, from the root of the supplier's repository.
    paths: Vec<String>,
}

impl Drawn {
    /// What `consumer` draws on of `supplier`, or `None` when every way it
    /// does still waits for its reading.
    pub(super) fn of(uses: &[Use], consumer: &str, supplier: &str) -> Option<Drawn> {
        let mut drawn = Drawn::default();
        let mut any = false;
        for item in uses.iter().filter(|u| u.consumer == consumer && u.supplier == supplier && !u.waits) {
            any = true;
            match &item.directory {
                Some(directory) => {
                    drawn.packages.insert(directory.clone());
                }
                None if item.reads.is_empty() => drawn.whole = true,
                None => {
                    for area in &item.reads {
                        match crate::link::Area::of(area) {
                            crate::link::Area::Scope(scope) => {
                                drawn.scopes.insert(scope.to_ascii_lowercase());
                            }
                            crate::link::Area::Path(path) => drawn.paths.push(path.to_string()),
                        }
                    }
                }
            }
        }
        any.then_some(drawn)
    }

    /// What a breaking commit's scope settles before its files are read:
    /// `Some(true)` when it reaches this, `Some(false)` when it cannot, and
    /// `None` when its files decide. A commit with no scope may have touched
    /// anything a scope names, so it reaches every named scope - a missed
    /// break costs more than a turn spent finding nothing to do.
    fn by_scope(&self, scope: Option<&str>) -> Option<bool> {
        if self.whole {
            return Some(true);
        }
        if !self.scopes.is_empty() {
            let named = match scope {
                None => true,
                // `feat(queue,next)!` is written for a commit with two.
                Some(scope) => scope.split(',').any(|part| self.scopes.contains(&part.trim().to_ascii_lowercase())),
            };
            if named {
                return Some(true);
            }
        }
        if self.packages.is_empty() && self.paths.is_empty() {
            Some(false)
        } else {
            None
        }
    }

    /// Whether a commit that changed `changed` reached a package used or a
    /// path named, given the directory of every package in the supplier.
    fn by_paths(&self, homes: &std::collections::BTreeSet<String>, changed: &[String]) -> bool {
        crate::deps::reaches(homes, &self.packages, changed) || changed.iter().any(|path| self.paths.iter().any(|named| crate::deps::within(named, path)))
    }
}

/// The scope a breaking change's commit names, read from the event it was
/// recorded as.
fn scope_of(body: &str) -> Option<String> {
    let head = body.lines().next().unwrap_or_default().trim_start_matches("breaking: ");
    crate::commit::parse(head).and_then(|c| c.scope)
}

/// What the breaking commits of the work changed, read once each however many
/// projects use their supplier: a design system's break is asked about by
/// every product that draws on it.
#[derive(Default)]
pub(super) struct Touched {
    /// Every package's directory, by supplier.
    homes: HashMap<i64, std::collections::BTreeSet<String>>,
    /// The paths of a breaking commit, by the change it is recorded as; `None`
    /// where they could not be read.
    paths: HashMap<i64, Option<Vec<String>>>,
}

impl Touched {
    /// Whether a supplier's breaking change reached what is drawn on of it:
    /// by its commit's scope when that settles it, by the files the commit
    /// changed when not. A commit whose files cannot be read reaches it.
    pub(super) fn reaches(&mut self, db: &Db, supplier: &crate::db::Project, change: &crate::db::Breaking, drawn: &Drawn) -> Result<bool> {
        if let Some(settled) = drawn.by_scope(scope_of(&change.body).as_deref()) {
            return Ok(settled);
        }
        let homes = self
            .homes
            .entry(supplier.id)
            .or_insert_with(|| crate::deps::read(std::path::Path::new(&supplier.path)).homes);
        let paths = match self.paths.entry(change.id) {
            Entry::Occupied(read) => read.into_mut(),
            Entry::Vacant(unread) => unread.insert(paths_of(db, supplier, change)?),
        };
        Ok(paths.as_ref().is_none_or(|paths| drawn.by_paths(homes, paths)))
    }
}

/// The paths a breaking commit changed: from the record, and the first time
/// from git, which has to compare two whole trees to tell. `None` when git does
/// not say, and then it is asked again.
fn paths_of(db: &Db, supplier: &crate::db::Project, change: &crate::db::Breaking) -> Result<Option<Vec<String>>> {
    if let Some(known) = db.commit_paths(change.id)? {
        return Ok(Some(known));
    }
    let read = crate::git::open(&supplier.path)
        .ok()
        .and_then(|repo| crate::git::paths_of(&repo, &change.commit).ok());
    if let Some(paths) = &read {
        db.set_commit_paths(change.id, paths)?;
    }
    Ok(read)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tie(reads: &[&str], waits: bool) -> Use {
        Use {
            consumer: "reader".into(),
            supplier: "record".into(),
            package: None,
            requirement: None,
            directory: None,
            note: None,
            link: Some(1),
            reads: reads.iter().map(|r| r.to_string()).collect(),
            waits,
            until: None,
        }
    }

    fn package(directory: &str) -> Use {
        Use {
            package: Some("record-core".into()),
            requirement: Some("1".into()),
            directory: Some(directory.into()),
            link: None,
            ..tie(&[], false)
        }
    }

    fn set(items: &[&str]) -> std::collections::BTreeSet<String> {
        items.iter().map(|i| i.to_string()).collect()
    }

    fn changed(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|p| p.to_string()).collect()
    }

    fn drawn(uses: &[Use]) -> Option<Drawn> {
        Drawn::of(uses, "reader", "record")
    }

    /// The furca -> rigger case: a program that runs `version show` and
    /// `note` is not reached by a break of `queue`, and is by a break of
    /// either command it runs.
    #[test]
    fn a_tie_that_names_scopes_is_reached_only_through_them() {
        let reads = drawn(&[tie(&["version", "note"], false)]).unwrap();
        assert_eq!(reads.by_scope(Some("queue")), Some(false));
        assert_eq!(reads.by_scope(Some("version")), Some(true));
        assert_eq!(reads.by_scope(Some("Note")), Some(true), "a scope is read in any case");
        assert_eq!(reads.by_scope(Some("queue, note")), Some(true), "one of two scopes");
        assert_eq!(reads.by_scope(None), Some(true), "a commit with no scope may have touched anything");
    }

    /// A path is reached by a file changed under it, and a file that only
    /// begins with its name is not under it.
    #[test]
    fn a_tie_that_names_paths_is_reached_through_the_files_changed() {
        let reads = drawn(&[tie(&["src/line.rs", "docs/"], false)]).unwrap();
        assert_eq!(reads.by_scope(Some("queue")), None, "the files decide");
        assert_eq!(reads.by_scope(None), None, "the files decide");
        let none = set(&[]);
        assert!(reads.by_paths(&none, &changed(&["src/queue.rs", "src/line.rs"])));
        assert!(reads.by_paths(&none, &changed(&["docs/guide.md"])));
        assert!(!reads.by_paths(&none, &changed(&["src/line.rs.orig", "src/queue.rs", "docsite/a.md"])));
        let root = drawn(&[tie(&["./release.toml"], false)]).unwrap();
        assert!(root.by_paths(&none, &changed(&["release.toml"])));
        assert!(!root.by_paths(&none, &changed(&["crates/x/release.toml"])));
    }

    /// A tie that names nothing reads all of its supplier, as every tie did
    /// before it could say more.
    #[test]
    fn a_tie_that_names_nothing_is_reached_by_every_break() {
        let reads = drawn(&[tie(&[], false)]).unwrap();
        assert_eq!(reads.by_scope(Some("anything")), Some(true));
        assert_eq!(reads.by_scope(None), Some(true));
    }

    /// A reading still to come is reached by nothing; what else the project
    /// draws on of the same supplier still is.
    #[test]
    fn a_tie_that_waits_is_reached_by_nothing_but_a_package_still_is() {
        assert!(drawn(&[tie(&[], true)]).is_none());
        assert!(drawn(&[tie(&["summary"], true)]).is_none());
        let both = drawn(&[tie(&[], true), package("crates/core")]).unwrap();
        assert!(!both.whole, "the tie that waits says nothing: {both:?}");
        assert_eq!(both.by_scope(Some("summary")), None);
        assert!(both.by_paths(&set(&["crates/core"]), &changed(&["crates/core/src/lib.rs"])));
        assert!(!both.by_paths(&set(&["crates/core", "crates/cli"]), &changed(&["crates/cli/src/main.rs"])));
    }

    /// Every way a project draws on one supplier counts: a scope one tie
    /// names, a path another names, a package its manifest asks for.
    #[test]
    fn what_is_drawn_on_adds_up_across_ties_and_packages() {
        let uses = [tie(&["version"], false), tie(&["src/line.rs"], false), package("crates/core")];
        let all = drawn(&uses).unwrap();
        assert_eq!(all.by_scope(Some("version")), Some(true));
        assert_eq!(all.by_scope(Some("queue")), None);
        let homes = set(&["crates/core"]);
        assert!(all.by_paths(&homes, &changed(&["crates/core/src/lib.rs"])));
        assert!(all.by_paths(&homes, &changed(&["src/line.rs"])));
        assert!(!all.by_paths(&homes, &changed(&["src/queue.rs"])));
        // Another consumer, or another supplier, is another question.
        assert!(Drawn::of(&uses, "reader", "elsewhere").is_none());
        assert!(Drawn::of(&uses, "other", "record").is_none());
    }

    /// The scope is read from the event a breaking commit was recorded as.
    #[test]
    fn the_scope_of_a_break_is_read_from_its_event() {
        assert_eq!(scope_of("breaking: feat(history): read paths when asked").as_deref(), Some("history"));
        assert_eq!(scope_of("breaking: feat: profiles of their own").as_deref(), None);
        assert_eq!(scope_of("breaking: refactor(queue): one order\n\nmore").as_deref(), Some("queue"));
    }

    /// The line `link uses` prints says what a tie reads, and when it waits,
    /// what it waits for.
    #[test]
    fn a_use_says_what_it_reads_and_what_it_waits_for() {
        let mut reads = tie(&["note", "version"], false);
        reads.note = Some("runs two commands".into());
        assert_eq!(use_line(&reads), "reader uses record [1] - runs two commands · reads note, version");
        assert_eq!(use_line(&tie(&[], true)), "reader uses record [1] - a tie in the record · waits: not read yet");
        let mut until = tie(&[], true);
        until.until = Some("v0.9.0".into());
        assert_eq!(
            use_line(&until),
            "reader uses record [1] - a tie in the record · waits for reader v0.9.0, which brings the reading"
        );
        assert_eq!(use_line(&package(".")), "reader uses record - record-core 1");
    }
}
