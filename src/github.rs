//! Asking GitHub, through the `gh` the owner is signed in with.
//!
//! Anonymous questions are sixty an hour for a whole address, which a line of
//! projects spends in a morning. `gh` asks as the owner, and keeps their token
//! out of this program.

use std::ffi::OsString;
use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::Value;

/// The environment variable naming the `gh` to run.
///
/// For tests and for a machine where `gh` is not on the PATH. It is also the
/// only way a scratch record reaches GitHub at all - see `gh`.
pub const GH_ENV: &str = "RIGGER_GH";

/// Why GitHub could not be asked, when it could not.
#[derive(Debug)]
pub enum Unread {
    /// No `gh` for this record: scratch, or not installed.
    NoGh,
    /// `gh` ran and could not answer - offline, signed out, rate limited.
    Failed(String),
}

/// `owner/name` of a GitHub remote, or `None` for any other host.
///
/// Both spellings a clone leaves behind: `https://github.com/o/n.git` and
/// `git@github.com:o/n.git`.
pub fn repo_of(remote: &str) -> Option<String> {
    let rest = remote
        .strip_prefix("https://github.com/")
        .or_else(|| remote.strip_prefix("http://github.com/"))
        .or_else(|| remote.strip_prefix("git@github.com:"))
        .or_else(|| remote.strip_prefix("ssh://git@github.com/"))?;
    let rest = rest.trim_end_matches('/').trim_end_matches(".git");
    let mut parts = rest.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    (parts.next().is_none() && !owner.is_empty() && !name.is_empty()).then(|| format!("{owner}/{name}"))
}

/// The `gh` to run, or `None` when this record must not reach GitHub.
///
/// A scratch record's remotes are made up or borrowed, so it reaches GitHub
/// only through a `gh` it names itself (`paths::scratch`).
fn gh() -> Option<OsString> {
    match std::env::var_os(GH_ENV) {
        Some(named) => Some(named),
        None if crate::paths::scratch() => None,
        None => Some("gh".into()),
    }
}

/// What a run of `gh` came to.
struct Ran {
    ok: bool,
    said: String,
    complained: String,
}

fn start(args: &[&str], input: Option<&str>) -> Result<Ran, Unread> {
    let Some(program) = gh() else {
        return Err(Unread::NoGh);
    };
    let mut command = Command::new(&program);
    command.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    // Asked by a window, which has no console, it would open one of its own.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let failed = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::NotFound => Unread::NoGh,
        _ => Unread::Failed(e.to_string()),
    };
    let mut child = command.spawn().map_err(failed)?;
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        // One that ends without reading says why itself.
        let _ = stdin.write_all(text.as_bytes());
    }
    let out = child.wait_with_output().map_err(failed)?;
    Ok(Ran {
        ok: out.status.success(),
        said: String::from_utf8_lossy(&out.stdout).into_owned(),
        complained: String::from_utf8_lossy(&out.stderr).trim().to_string(),
    })
}

/// Runs `gh` and gives back what it printed, or what it complained of.
pub fn run(args: &[&str]) -> Result<Result<String, String>, Unread> {
    let ran = start(args, None)?;
    Ok(if ran.ok { Ok(ran.said) } else { Err(ran.complained) })
}

/// Reads JSON `gh` printed.
pub fn json(text: &str) -> Result<Value, Unread> {
    serde_json::from_str(text).map_err(|e| Unread::Failed(format!("gh said something that is not JSON: {e}")))
}

/// Asks one GraphQL question and gives back its `data`.
///
/// A question about many repositories is answered for the ones there are, with
/// a complaint about each it could not find; `gh` then fails with the answer
/// printed all the same, and the answer is what counts.
pub fn graphql(query: &str) -> Result<Value, Unread> {
    let body = serde_json::json!({ "query": query }).to_string();
    let ran = start(&["api", "graphql", "--input", "-"], Some(&body))?;
    let data = json(&ran.said).map(|mut answer| answer["data"].take());
    match (data, ran.ok) {
        (Ok(data), _) if data.is_object() => Ok(data),
        (Err(unread), true) => Err(unread),
        (Ok(_), true) => Err(Unread::Failed("GitHub answered nothing".to_string())),
        (_, false) => Err(Unread::Failed(ran.complained)),
    }
}

/// One question asking the same of many repositories, each `owner/name`: what
/// is said of the first comes back as `r0`, of the second as `r1`.
pub fn about_each(repos: &[impl AsRef<str>], fields: &str) -> String {
    let asked: String = repos
        .iter()
        .enumerate()
        .filter_map(|(n, repo)| {
            let (owner, name) = repo.as_ref().split_once('/')?;
            let quoted = |text: &str| Value::from(text).to_string();
            Some(format!("r{n}: repository(owner: {}, name: {}) {{ {fields} }}\n", quoted(owner), quoted(name)))
        })
        .collect();
    format!("query {{\n{asked}}}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remote_names_its_repository_in_either_spelling() {
        assert_eq!(repo_of("https://github.com/acme/widget.git").as_deref(), Some("acme/widget"));
        assert_eq!(repo_of("https://github.com/acme/widget").as_deref(), Some("acme/widget"));
        assert_eq!(repo_of("git@github.com:acme/widget.git").as_deref(), Some("acme/widget"));
        assert_eq!(repo_of("ssh://git@github.com/acme/widget").as_deref(), Some("acme/widget"));
        assert_eq!(repo_of("https://gitlab.com/acme/widget.git"), None);
        assert_eq!(repo_of("https://github.com/acme"), None);
    }
    #[test]
    fn a_name_cannot_step_out_of_the_question() {
        let asked = about_each(&["acme/widget", "acme/a\"b"], "url");
        assert!(asked.contains(r#"r0: repository(owner: "acme", name: "widget") { url }"#), "{asked}");
        assert!(asked.contains(r#"r1: repository(owner: "acme", name: "a\"b") { url }"#), "{asked}");
    }
}
