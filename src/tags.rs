//! What a repository calls its releases.
//!
//! The record names every version the same way, `v1.2.3`. Repositories do not:
//! half of them tag `v1.2.3`, a quarter `1.2.3`, and the rest put the name of
//! what is released before the numbers - `jq-1.8.2`, `react-router@8.5.5`,
//! `go1.25.3`. So a tag is read for the version it stands for, and its own name
//! is kept beside it: git and GitHub know the release by that one.

use std::path::Path;

use crate::db::{Project, version_order};

/// Words that say no more than that a release is one.
const PLAIN: [&str; 4] = ["release", "version", "rel", "ver"];

/// The names a repository may put before the numbers of its own releases.
///
/// In a repository of several packages each has tags of its own, and only the
/// one the project is called after speaks for the project.
pub struct Own(Vec<String>);

impl Own {
    pub fn of(project: &Project) -> Own {
        let folder = Path::new(&project.path).file_name().map(|name| name.to_string_lossy().into_owned());
        let remote = project.remote.as_deref().and_then(|remote| {
            let name = remote.trim_end_matches('/').rsplit(['/', ':']).next()?;
            Some(name.strip_suffix(".git").unwrap_or(name).to_string())
        });
        Own::called(folder.into_iter().chain(remote).chain([project.name.clone()]))
    }

    pub fn called(names: impl IntoIterator<Item = String>) -> Own {
        let mut names: Vec<String> = names.into_iter().map(|name| name.to_lowercase()).filter(|name| !name.is_empty()).collect();
        names.extend(PLAIN.map(str::to_string));
        names.sort_unstable();
        names.dedup();
        Own(names)
    }

    /// The version a tag stands for, named as the record names one; nothing for
    /// a tag that names no release of this project.
    pub fn version(&self, tag: &str) -> Option<String> {
        if let Some(numbers) = numbers(tag) {
            return Some(format!("v{numbers}"));
        }
        // `@scope/name@1.2.3` is a package's name whole.
        let tag = match tag.strip_prefix('@') {
            Some(scoped) => scoped.split_once('/')?.1,
            None => tag,
        };
        self.0.iter().find_map(|name| {
            let after = tag
                .get(..name.len())
                .filter(|start| start.eq_ignore_ascii_case(name))
                .map(|_| &tag[name.len()..])?;
            let after = after.strip_prefix(['-', '_', '@', '/']).unwrap_or(after);
            // Where a name stands before them, the numbers may be told apart by
            // underscores: `curl-8_4_0`.
            let dotted = match after.contains('.') {
                true => after.to_string(),
                false => after.replacen('_', ".", 2),
            };
            let numbers = numbers(&dotted).filter(|numbers| numbers.contains('.'))?;
            Some(format!("v{numbers}"))
        })
    }
}

/// The version a person named, as the record names it: `1.2.0` is `v1.2.0`.
pub fn named(typed: &str) -> Option<String> {
    numbers(typed.trim()).map(|numbers| format!("v{numbers}"))
}

/// What stands after the `v` of a version, or the whole of one without it.
///
/// Deliberately narrow. A repository carries tags that are not releases -
/// `latest`, `nightly`, a name someone tagged a branch point with, a day - and
/// treating one of those as a version would put a phantom release in the
/// record. So a number alone is one only after a `v`.
fn numbers(text: &str) -> Option<&str> {
    let bare = text.strip_prefix(['v', 'V']);
    let rest = bare.unwrap_or(text);
    let digits = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
    let second = rest[digits..]
        .strip_prefix('.')
        .is_some_and(|more| more.starts_with(|c: char| c.is_ascii_digit()));
    (digits > 0 && (bare.is_some() || second)).then_some(rest)
}

/// Of the tags that stand for one version, the one that is its release:
/// `v4.2.0` and not the `v4.2` that is moved along with it, and of two as full
/// as each other the later.
pub fn told_once<T>(tags: Vec<T>, version: impl Fn(&T) -> &str, moment: impl Fn(&T) -> &str) -> Vec<T> {
    let mut out: Vec<T> = Vec::with_capacity(tags.len());
    let full = |tag: &T| version(tag).split(['-', '+']).next().map_or(0, |numbers| numbers.matches('.').count());
    let mut at = std::collections::HashMap::new();
    for tag in tags {
        match at.entry(version_order(version(&tag))) {
            std::collections::hash_map::Entry::Vacant(free) => {
                free.insert(out.len());
                out.push(tag);
            }
            std::collections::hash_map::Entry::Occupied(taken) => {
                let had = &mut out[*taken.get()];
                if (full(&tag), moment(&tag)) > (full(had), moment(had)) {
                    *had = tag;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own(name: &str) -> Own {
        Own::called([name.to_string()])
    }

    #[test]
    fn a_release_is_known_by_any_of_the_ways_it_is_tagged() {
        let sample = own("sample");
        for (tag, version) in [
            ("v0.5.0", "v0.5.0"),
            ("v1.9", "v1.9"),
            ("v4", "v4"),
            ("1.60.0", "v1.60.0"),
            ("2026.12.1", "v2026.12.1"),
            ("3.8a", "v3.8a"),
            ("sample-1.8.2", "v1.8.2"),
            ("Sample@8.5.5", "v8.5.5"),
            ("sample/v2.0.0", "v2.0.0"),
            ("sample1.25.3", "v1.25.3"),
            ("sample-8_4_0", "v8.4.0"),
            ("@acme/sample@1.2.3", "v1.2.3"),
            ("release-1.0", "v1.0"),
            ("REL_17_2", "v17.2"),
            ("6.1rc1", "v6.1rc1"),
        ] {
            assert_eq!(sample.version(tag).as_deref(), Some(version), "{tag}");
        }
    }

    #[test]
    fn a_tag_of_anything_else_is_no_release() {
        let sample = own("sample");
        // A phantom release would stand on the calendar beside the real ones.
        for tag in [
            "latest",
            "nightly",
            "v-final",
            "20261228",
            "2026-12-28",
            "1234",
            "release",
            "release-7",
            "sample",
            "sample-core-0.7.0",
            "sample-core@1.0.0",
            "@acme/sample-core@1.0.0",
            "create-sample@5.3.3",
            "debian/0.8.1-1",
            "vscode-sample/v1.1.0",
        ] {
            assert_eq!(sample.version(tag), None, "{tag}");
        }
    }

    #[test]
    fn a_name_in_any_script_is_compared_and_not_cut() {
        assert_eq!(own("проба").version("пробник-1.0"), None);
        assert_eq!(own("sample").version("пробы-1.0"), None);
    }

    #[test]
    fn a_tag_moved_along_with_its_releases_is_not_one_of_them() {
        let tags = vec![("v4", "3"), ("v4.0.0", "1"), ("v4.2.0", "2"), ("v3.8", "1"), ("v3.8a", "2")];
        let told = told_once(tags, |tag| tag.0, |tag| tag.1);
        assert_eq!(told, [("v4.0.0", "1"), ("v4.2.0", "2"), ("v3.8a", "2")]);
    }

    #[test]
    fn a_typed_version_needs_no_v() {
        assert_eq!(named("1.2.0").as_deref(), Some("v1.2.0"));
        assert_eq!(named(" v0.3.0 ").as_deref(), Some("v0.3.0"));
        assert_eq!(named("v2").as_deref(), Some("v2"));
        assert_eq!(named("2"), None);
        assert_eq!(named("alpha"), None);
    }
}
