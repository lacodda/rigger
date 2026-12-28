//! The line as the world sees it: a public registry, written from the record.
//!
//! Every generator on this line needs the same list - which products exist,
//! what each one's mark and colour are, what shape of thing it is, where to
//! read about it. Until now each one carried its own copy: a table in a
//! notes vault, a constant in `lyrn` that `lyrn new` reads, whatever a
//! README happened to say. On the day this was written lyrn's copy was five
//! products behind, and nothing could have said so - a hardcoded list does
//! not know it is stale.
//!
//! So the record holds it once and publishes it. What is published is only
//! what is already public: a name, a mark, a colour, a repository and its last
//! release, a documentation site. Never a path on a machine, never a hub, never
//! a stage, never a question waiting for the owner. That boundary is the whole
//! risk of this command, so it is a test rather than a habit.
//!
//! Which repositories are public the record cannot know: that is changed on
//! GitHub, by a click. So GitHub is asked each time the registry is written, and
//! a product it does not call public is not in it.

use anyhow::{Result, bail};
use serde::Serialize;
use serde_json::Value;

use crate::db::{Db, Kind, Project};
use crate::github::{self, Unread};

/// The shapes of thing this line builds.
///
/// A closed list rather than free text: a generator switches on it, and a
/// form spelt two ways is a branch that silently does not run.
pub const FORMS: [&str; 5] = ["cli", "desktop", "web", "library", "service"];

/// The whole registry, as it is published.
#[derive(Debug, Serialize)]
pub struct Registry {
    /// What wrote this, so a consumer can tell a hand-edited file from one
    /// that will be overwritten.
    pub generator: &'static str,
    pub version: &'static str,
    pub products: Vec<Product>,
}

/// One product, as the world may see it.
#[derive(Debug, Serialize)]
pub struct Product {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    /// The second colour, for a mark drawn as a pair.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent2: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    pub repository: String,
    /// The last release its page on GitHub shows, by its tag, and its day.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub released_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
}

/// Why a project is not in the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
    /// Its repository is closed.
    Private,
    /// GitHub knows of no such repository, or does not say so to this account.
    NotFound,
    /// It has no repository there, and nobody else is asked.
    NotOnGithub,
}

impl Why {
    pub fn describe(self) -> &'static str {
        match self {
            Why::Private => "its repository is private",
            Why::NotFound => "GitHub does not find its repository",
            Why::NotOnGithub => "it has no repository on GitHub",
        }
    }
}

/// A project that is not in the registry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LeftOut {
    pub project: String,
    pub why: Why,
}

/// What GitHub says to everybody of one repository.
#[derive(Debug, PartialEq, Eq)]
struct Page {
    url: String,
    release: Option<(String, String)>,
}

fn page(answer: &Value) -> Result<Page, Why> {
    match answer["isPrivate"].as_bool() {
        Some(false) => {}
        Some(true) => return Err(Why::Private),
        None => return Err(Why::NotFound),
    }
    let text = |value: &Value| value.as_str().map(str::to_string);
    let release = &answer["latestRelease"];
    // The day in UTC, and not by this machine's clock: the file is read by
    // everyone, and must not change with where it was written.
    let day = text(&release["publishedAt"]).map(|at| at.split('T').next().unwrap_or(&at).to_string());
    Ok(Page {
        url: text(&answer["url"]).ok_or(Why::NotFound)?,
        release: text(&release["tagName"]).zip(day),
    })
}

/// Builds the registry from the record and from what GitHub shows, and says
/// what is not in it.
///
/// A project with no repository of its own is not even named as left out: the
/// registry says what the line ships, and a folder of texts or a place the
/// record keeps for itself ships nothing.
pub fn build(db: &Db, about: impl Fn(&Project) -> Option<String>) -> Result<(Registry, Vec<LeftOut>)> {
    let projects: Vec<Project> = db.projects()?.into_iter().filter(|p| p.kind == Kind::Repo).collect();
    let on_github = |p: &Project| p.remote.as_deref().and_then(github::repo_of);
    let asked: Vec<String> = projects.iter().filter_map(on_github).collect();
    let answer = if asked.is_empty() {
        Value::Null
    } else {
        github::graphql(&question(&asked)).or_else(|unread| {
            let why = match unread {
                Unread::NoGh => "there is no `gh` to ask with".to_string(),
                Unread::Failed(why) => why,
            };
            bail!("GitHub did not say which repositories are public, so nothing is published: {why}")
        })?
    };
    let (mut products, mut left_out) = (Vec::new(), Vec::new());
    for p in projects {
        let page = on_github(&p)
            .and_then(|repo| asked.iter().position(|asked| *asked == repo))
            .ok_or(Why::NotOnGithub)
            .and_then(|n| page(&answer[format!("r{n}")]));
        match page {
            Ok(page) => {
                let (release, released_at) = page.release.unzip();
                products.push(Product {
                    about: about(&p),
                    name: p.name,
                    mark: p.mark_code,
                    accent: p.accent,
                    accent2: p.accent2,
                    form: p.form,
                    repository: page.url,
                    release,
                    released_at,
                    docs: p.docs_url,
                });
            }
            Err(why) => left_out.push(LeftOut { project: p.name, why }),
        }
    }
    products.sort_by(|a, b| a.name.cmp(&b.name));
    let registry = Registry {
        generator: "rigger",
        version: env!("CARGO_PKG_VERSION"),
        products,
    };
    Ok((registry, left_out))
}

fn question(repos: &[String]) -> String {
    github::about_each(repos, "isPrivate url latestRelease { tagName publishedAt }")
}

/// Whether anything private got into the registry.
///
/// Run before the file is written, every time, not as a review someone
/// remembers to do. The record holds paths on the owner's machine, the
/// hubs in a notes vault, and the names of work projects, and this command
/// writes into a public repository - so the one mistake it can make is the
/// one that cannot be taken back.
pub fn check_public(registry: &Registry) -> Result<()> {
    let json = serde_json::to_string(registry)?;
    // A drive letter or a UNC prefix is a path on someone's machine
    // whatever field it reached the file through.
    for mark in ["C:\\", "c:\\", "C:/", "\\\\", "/home/", "/Users/"] {
        if json.contains(mark) {
            bail!("the registry would publish `{mark}`, which is a path on a machine, not a fact about a product");
        }
    }
    for product in &registry.products {
        let repo = &product.repository;
        if !repo.starts_with("https://") {
            bail!("{}: `{repo}` is not a public repository address", product.name);
        }
        if let Some(docs) = &product.docs
            && !docs.starts_with("https://")
        {
            bail!("{}: `{docs}` is not a public documentation address", product.name);
        }
    }
    Ok(())
}

/// Whether a colour is written the way the line writes colours.
pub fn check_accent(accent: &str) -> Result<()> {
    let ok = accent.len() == 7 && accent.starts_with('#') && accent[1..].chars().all(|c| c.is_ascii_hexdigit());
    if !ok {
        bail!("`{accent}` is not a colour; the line writes them as #RRGGBB");
    }
    Ok(())
}

/// Whether a mark's code is one of the line's.
pub fn check_code(code: &str) -> Result<()> {
    if code.chars().count() != 2 || !code.chars().all(|c| c.is_ascii_lowercase()) {
        bail!("`{code}` is not a mark's code; they are two lowercase letters");
    }
    Ok(())
}

/// Whether a form is one the line builds.
pub fn check_form(form: &str) -> Result<()> {
    if !FORMS.contains(&form) {
        bail!("`{form}` is not a form this line builds; they are {}", FORMS.join(", "));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn product(name: &str) -> Product {
        Product {
            name: name.into(),
            about: Some("A sample product".into()),
            mark: Some("sa".into()),
            accent: Some("#3FA873".into()),
            accent2: None,
            form: Some("cli".into()),
            repository: "https://github.com/example/sample".into(),
            release: Some("v0.3.0".into()),
            released_at: Some("2026-10-02".into()),
            docs: Some("https://example.github.io/sample/".into()),
        }
    }

    fn registry(products: Vec<Product>) -> Registry {
        Registry {
            generator: "rigger",
            version: "0.0.0",
            products,
        }
    }

    #[test]
    fn only_what_github_calls_public_has_a_page() {
        use serde_json::json;
        let release = json!({ "tagName": "v0.3.0", "publishedAt": "2026-10-02T10:00:00Z" });
        let url = "https://github.com/acme/widget";
        let open = page(&json!({ "isPrivate": false, "url": url, "latestRelease": release })).unwrap();
        assert_eq!(open.release, Some(("v0.3.0".to_string(), "2026-10-02".to_string())));
        // The same day wherever this is run, at either end of it.
        for at in ["2026-10-02T00:30:00Z", "2026-10-02T23:30:00Z"] {
            let release = json!({ "tagName": "v0.3.0", "publishedAt": at });
            let page = page(&json!({ "isPrivate": false, "url": url, "latestRelease": release })).unwrap();
            assert_eq!(page.release.unwrap().1, "2026-10-02");
        }
        assert_eq!(page(&json!({ "isPrivate": false, "url": url, "latestRelease": null })).unwrap().release, None);
        assert_eq!(page(&json!({ "isPrivate": true, "url": url, "latestRelease": release })), Err(Why::Private));
        // One that is not there, and one that is closed to this account.
        assert_eq!(page(&Value::Null), Err(Why::NotFound));
    }

    #[test]
    fn a_public_registry_passes() {
        check_public(&registry(vec![product("sample")])).unwrap();
    }

    #[test]
    fn a_path_on_a_machine_is_refused_however_it_got_in() {
        // The check is on the rendered file rather than on the fields it
        // knows about, because the field that leaks will be the one added
        // after this test was written.
        let mut p = product("sample");
        p.about = Some("the one in C:\\Projects\\sample".into());
        let err = check_public(&registry(vec![p])).unwrap_err().to_string();
        assert!(err.contains("path on a machine"), "{err}");

        let mut p = product("sample");
        p.about = Some("kept under /home/someone/work".into());
        assert!(check_public(&registry(vec![p])).is_err());
    }

    #[test]
    fn a_repository_that_is_not_an_address_is_refused() {
        let mut p = product("sample");
        p.repository = "../sample".into();
        let err = check_public(&registry(vec![p])).unwrap_err().to_string();
        assert!(err.contains("public repository"), "{err}");
    }

    #[test]
    fn a_product_without_a_mark_is_still_published() {
        // A product recorded before its mark was drawn is part of the line;
        // leaving it out would make the registry disagree with the record
        // about what exists, which is the fault this command fixes.
        let mut p = product("sample");
        p.mark = None;
        p.accent = None;
        let json = serde_json::to_string(&registry(vec![p])).unwrap();
        assert!(json.contains("sample"), "{json}");
        // And the absent fields are absent, not null: a consumer reading
        // `accent` should get nothing rather than a colour named "null".
        assert!(!json.contains("accent"), "{json}");
    }

    #[test]
    fn the_shapes_of_a_mark_are_checked_rather_than_trusted() {
        check_code("rr").unwrap();
        assert!(check_code("RR").is_err(), "a code is lowercase");
        assert!(check_code("rrr").is_err(), "a code is two letters");

        check_accent("#8A62F0").unwrap();
        assert!(check_accent("8A62F0").is_err(), "a colour carries its hash");
        assert!(check_accent("#8A62F").is_err(), "six digits, not five");
        assert!(check_accent("#8A62FZ").is_err(), "hex digits only");

        check_form("cli").unwrap();
        let err = check_form("app").unwrap_err().to_string();
        assert!(err.contains("desktop"), "the error names what there is: {err}");
    }
}
