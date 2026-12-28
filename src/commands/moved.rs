//! `rigger project moved`: the folders of a line, at another path.
//!
//! The record knows a project by where it lies. On a new computer, or after a
//! disk was rearranged, all of them lie elsewhere at once, and the record that
//! was put back from a copy speaks of folders that are not there.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Serialize;

use crate::commands::skill::refresh_skill;
use crate::commands::{plural, print_json};
use crate::db::{Db, Project};
use crate::profile::Config;

/// The parts of a path, and whether Windows wrote it. The path may be of
/// another system than the one this runs on, so `std::path` cannot say.
fn parts(path: &str) -> (bool, Vec<&str>) {
    let windows = path.contains('\\') || path.as_bytes().get(1) == Some(&b':');
    let parts = path.split(|c| c == '/' || (windows && c == '\\')).filter(|part| !part.is_empty()).collect();
    (windows, parts)
}

/// Where a path that lay at or under `from` is now, `from` being at `to`.
fn moved(path: &str, from: &str, to: &Path) -> Option<PathBuf> {
    let (windows, path) = parts(path);
    let (from_windows, from) = parts(from);
    let same = |a: &str, b: &str| if windows { a.to_lowercase() == b.to_lowercase() } else { a == b };
    if windows != from_windows || from.is_empty() || path.len() < from.len() || !from.iter().zip(&path).all(|(a, b)| same(a, b)) {
        return None;
    }
    Some(path[from.len()..].iter().fold(to.to_path_buf(), |at, part| at.join(part)))
}

/// A folder as it was named, and as it is once every link on the way to it is
/// followed: a project is recorded by the second, a setting by what was typed.
/// The folder itself may be gone, so the links are those of what is left of
/// its path.
fn spellings(folder: &str) -> Vec<String> {
    let mut spellings = vec![folder.to_string()];
    let path = Path::new(folder);
    let followed = path
        .ancestors()
        .filter(|_| path.is_absolute())
        .find_map(|there| Some(dunce::canonicalize(there).ok()?.join(path.strip_prefix(there).ok()?)));
    spellings.extend(followed.map(|path| path.to_string_lossy().into_owned()).filter(|path| path != folder));
    spellings
}

/// A project at its new place.
#[derive(Serialize)]
struct Moved {
    project: String,
    path: String,
    hub: Option<String>,
    /// Whether its folder is there already.
    present: bool,
    remote: Option<String>,
}

pub(crate) fn project_moved(from: &str, to: &Path, json: bool) -> Result<()> {
    let to = dunce::canonicalize(to).with_context(|| format!("{} is not a directory rigger can read", to.display()))?;
    if !to.is_dir() {
        bail!("{} is not a directory", to.display());
    }
    // A path of another system is whole as it is; one of this system may be
    // given from where the command stands.
    let from = match parts(from) {
        (true, _) => from.to_string(),
        _ if from.starts_with('/') => from.to_string(),
        _ => std::path::absolute(from)?.to_string_lossy().into_owned(),
    };
    let spellings = spellings(&from);
    let moved = |path: &str| spellings.iter().find_map(|from| moved(path, from, &to));
    let db = Db::current()?;
    let projects = db.all_projects()?;
    let text = |path: PathBuf| path.to_string_lossy().into_owned();
    let mut done = Vec::new();
    let mut places = Vec::new();
    for project in &projects {
        // A place the record keeps for itself has a marker for a path.
        let path = if project.kind.has_a_place() { moved(&project.path).map(text) } else { None };
        let hub = project.hub_path.as_deref().and_then(moved).map(text);
        if path.is_none() && hub.is_none() {
            continue;
        }
        let path = path.unwrap_or_else(|| project.path.clone());
        let hub = hub.or_else(|| project.hub_path.clone());
        done.push(Moved {
            project: project.name.clone(),
            present: !project.kind.has_a_place() || Path::new(&path).is_dir(),
            // A place the record keeps for itself has nothing but its hub.
            path: if project.kind.has_a_place() {
                path.clone()
            } else {
                hub.clone().unwrap_or_default()
            },
            hub: hub.clone(),
            remote: project.remote.clone(),
        });
        places.push((project.id, path, hub));
    }

    let mut config = Config::load()?;
    let settings = move_settings(&mut config, moved)?;
    if done.is_empty() && settings.is_empty() {
        bail!("nothing in the record lies under {from}; its projects lie in {}", parents(&projects));
    }
    db.set_places(&places)?;
    if !settings.is_empty() {
        config.save()?;
    }
    refresh_skill(&db, !json)?;
    if json {
        return print_json(&serde_json::json!({ "from": from, "to": to, "projects": done, "settings": settings }));
    }
    println!("{} went from {from} to {}", plural(done.len(), "project", "projects"), to.display());
    let width = done.iter().map(|one| one.project.len()).max().unwrap_or(0);
    for one in &done {
        match (one.present, &one.remote) {
            (true, _) => println!("  {:width$}  {}", one.project, one.path),
            (false, None) => println!("  {:width$}  {} (not there yet)", one.project, one.path),
            (false, Some(remote)) => println!("  {:width$}  not there yet: git clone {remote} \"{}\"", one.project, one.path),
        }
    }
    if !settings.is_empty() {
        println!("The profile's own settings went too: {}", settings.join(", "));
    }
    Ok(())
}

/// Moves the folders the profile names, and says which it moved.
fn move_settings(config: &mut Config, moved: impl Fn(&str) -> Option<PathBuf>) -> Result<Vec<&'static str>> {
    let (name, _) = config.current()?;
    let Some(profile) = config.profiles.get_mut(&name) else {
        return Ok(Vec::new());
    };
    let mut gone = Vec::new();
    let mut shift = |key: &'static str, dir: &mut PathBuf| {
        if let Some(new) = moved(&dir.to_string_lossy()) {
            *dir = new;
            if !gone.contains(&key) {
                gone.push(key);
            }
        }
    };
    profile.roots.iter_mut().for_each(|dir| shift("roots", dir));
    profile.hubs.iter_mut().for_each(|dir| shift("hubs", dir));
    profile.trays.iter_mut().for_each(|dir| shift("trays", dir));
    profile.copies.iter_mut().for_each(|dir| shift("copies", dir));
    Ok(gone)
}

/// The folders the projects lie in, for the one who named another.
fn parents(projects: &[Project]) -> String {
    let mut dirs: Vec<&str> = projects
        .iter()
        .filter(|project| project.kind.has_a_place())
        .filter_map(|project| project.path.rfind(['/', '\\']).map(|at| &project.path[..at]))
        .collect();
    dirs.sort_unstable();
    dirs.dedup();
    match dirs.is_empty() {
        true => "no folder at all".to_string(),
        false => dirs.join(", "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(path: &str, from: &str) -> Option<String> {
        moved(path, from, Path::new("new")).map(|path| path.to_string_lossy().replace('\\', "/"))
    }

    #[test]
    fn what_lay_under_a_folder_lies_the_same_way_under_the_other() {
        assert_eq!(at(r"C:\dev\sample", r"C:\dev").as_deref(), Some("new/sample"));
        assert_eq!(at(r"C:\dev\deep\sample", "c:/DEV/").as_deref(), Some("new/deep/sample"));
        assert_eq!(at("/home/me/code/sample", "/home/me/code").as_deref(), Some("new/sample"));
        assert_eq!(at(r"C:\dev\sample", r"C:\dev\sample").as_deref(), Some("new"));
    }

    #[test]
    fn a_folder_that_only_begins_alike_stays() {
        assert_eq!(at(r"C:\dev-old\sample", r"C:\dev"), None);
        assert_eq!(at("/home/me/Code/sample", "/home/me/code"), None, "case tells folders apart there");
        assert_eq!(at("/C:/dev/sample", r"C:\dev"), None);
        assert_eq!(at("/home/me/sample", "/"), None, "everything is under the root, and nothing is meant by it");
    }
}
