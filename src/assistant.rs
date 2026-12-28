//! The coding assistants rigger works with, and where each keeps its things.
//!
//! They agree on more than they differ in: each starts MCP servers, reads
//! skills written as `SKILL.md`, and runs commands of its own accord at the
//! moments of a conversation, configured in the same shape. What differs is
//! the names, the files, and how a server is registered; all of it is here.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

use crate::open;
use crate::settings::Hook;
use crate::skill::SKILLS_DIR_ENV;

/// What the end-of-turn hook is known by, whichever rigger wrote it.
const HOOKED: &str = "rigger session end";

/// A sitting is closed when the assistant stops: the form for a hook, which
/// says nothing unless a sitting was open and lacks something.
const fn closes(event: &'static str) -> Hook {
    Hook {
        event,
        of: None,
        command: "rigger session end --remind",
        known_by: HOOKED,
    }
}

/// A conversation cut down to a summary is told what it is in the middle of.
const RECALLS: Hook = Hook {
    event: "SessionStart",
    of: Some("compact|resume"),
    command: "rigger session recall",
    known_by: "rigger session recall",
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Assistant {
    /// Claude Code
    Claude,
    /// Codex, by `OpenAI`
    Codex,
    /// Gemini CLI
    Gemini,
}

impl Assistant {
    pub const ALL: [Assistant; 3] = [Assistant::Claude, Assistant::Codex, Assistant::Gemini];

    /// The commands of all of them, for a sentence.
    pub fn known() -> String {
        Assistant::ALL.map(|one| format!("`{}`", one.command())).join(", ")
    }

    pub fn name(self) -> &'static str {
        match self {
            Assistant::Claude => "Claude Code",
            Assistant::Codex => "Codex",
            Assistant::Gemini => "Gemini CLI",
        }
    }

    /// The command it is started with.
    pub fn command(self) -> &'static str {
        match self {
            Assistant::Claude => "claude",
            Assistant::Codex => "codex",
            Assistant::Gemini => "gemini",
        }
    }

    /// Which one a command starts. A wrapper of a person's own is taken for
    /// the one its name mentions, and for Claude Code when it mentions none.
    pub fn of(program: &str) -> Assistant {
        let file = program.rsplit(['/', '\\']).next().unwrap_or(program).to_lowercase();
        Assistant::ALL.into_iter().find(|one| file.contains(one.command())).unwrap_or(Assistant::Claude)
    }

    /// The program that is run for it: the one the person named, when that is
    /// this one.
    pub fn program(self) -> String {
        open::chosen()
            .map(|(program, _)| program)
            .filter(|program| Assistant::of(program) == self)
            .unwrap_or_else(|| self.command().to_string())
    }

    /// Whether it is on this machine.
    pub fn is_here(self) -> bool {
        open::find(&self.program()).is_some()
    }

    /// Where it keeps what is the person's own, unless it was told otherwise.
    pub fn dir(self) -> Result<PathBuf> {
        let told = |name: &str| std::env::var_os(name).filter(|dir| !dir.is_empty()).map(PathBuf::from);
        Ok(match self {
            Assistant::Claude => match told("CLAUDE_CONFIG_DIR") {
                Some(dir) => dir,
                None => home()?.join(".claude"),
            },
            Assistant::Codex => match told("CODEX_HOME") {
                Some(dir) => dir,
                None => home()?.join(".codex"),
            },
            // Its variable names the home its folder is in.
            Assistant::Gemini => match told("GEMINI_CLI_HOME") {
                Some(home) => home,
                None => home()?,
            }
            .join(".gemini"),
        })
    }

    /// Where it reads a person's skills: `RIGGER_SKILLS_DIR` for all of them,
    /// else its own folder.
    pub fn skills_dir(self) -> Result<PathBuf> {
        match std::env::var_os(SKILLS_DIR_ENV) {
            Some(dir) => Ok(PathBuf::from(dir)),
            None => Ok(self.dir()?.join("skills")),
        }
    }

    /// The file its hooks are in: the same shape in all of them.
    pub fn hooks_file(self) -> Result<PathBuf> {
        let file = match self {
            Assistant::Claude | Assistant::Gemini => "settings.json",
            Assistant::Codex => "hooks.json",
        };
        Ok(self.dir()?.join(file))
    }

    /// What it runs by itself.
    ///
    /// Gemini CLI tells nothing after it has cut a conversation down, and on
    /// going on with one it brings the whole of it back: there is nothing to
    /// recall, and nothing to recall it by.
    pub fn hooks(self) -> &'static [Hook] {
        const CLAUDE: [Hook; 2] = [closes("Stop"), RECALLS];
        // It stops its servers without a word, so that the one that holds the
        // sitting cannot close it.
        const CODEX: [Hook; 3] = [closes("Stop"), closes("SessionEnd"), RECALLS];
        const GEMINI: [Hook; 1] = [closes("AfterAgent")];
        match self {
            Assistant::Claude => &CLAUDE,
            Assistant::Codex => &CODEX,
            Assistant::Gemini => &GEMINI,
        }
    }

    /// What the person has to do before the hooks run. Codex passes over one
    /// nobody has looked at, and does not say so.
    pub fn hooks_wait_for(self) -> Option<&'static str> {
        (self == Assistant::Codex).then_some("open `/hooks` in Codex and trust them; until then it passes over them in silence")
    }

    /// The program it starts as the record's server, as its own settings say;
    /// nothing when they name none, or do not read.
    pub fn server(self) -> Option<PathBuf> {
        let command = match self {
            Assistant::Codex => {
                let text = std::fs::read_to_string(self.dir().ok()?.join("config.toml")).ok()?;
                let settings: toml::Table = text.parse().ok()?;
                settings.get("mcp_servers")?.get("rigger")?.get("command")?.as_str()?.to_string()
            }
            Assistant::Claude | Assistant::Gemini => {
                // Claude Code keeps the servers beside its folder, unless the
                // folder was moved.
                let file = match self {
                    Assistant::Gemini => self.dir().ok()?.join("settings.json"),
                    _ if std::env::var_os("CLAUDE_CONFIG_DIR").is_some_and(|dir| !dir.is_empty()) => self.dir().ok()?.join(".claude.json"),
                    _ => home().ok()?.join(".claude.json"),
                };
                let settings: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
                settings["mcpServers"]["rigger"]["command"].as_str()?.to_string()
            }
        };
        Some(PathBuf::from(command))
    }

    /// Whether it was connected to the record before.
    pub fn is_connected(self) -> bool {
        self.hooks_file()
            .is_ok_and(|path| std::fs::read_to_string(path).is_ok_and(|text| text.contains(HOOKED)))
    }

    /// How it stands with the record of a line; nothing for one that is not on
    /// this machine.
    pub fn standing(self, line: &str) -> Option<Standing> {
        if !self.is_here() {
            return None;
        }
        let skill = self.skills_dir().ok().map(|dir| dir.join(line).join("SKILL.md")).filter(|path| path.is_file());
        Some(Standing {
            assistant: self,
            name: self.name(),
            server: self.server(),
            skill,
            hooks: self.hooks_file().ok().filter(|_| self.is_connected()),
        })
    }
}

/// What an assistant of this machine has of the record.
#[derive(Debug, Serialize)]
pub struct Standing {
    pub assistant: Assistant,
    pub name: &'static str,
    /// The program it starts as the record's server.
    pub server: Option<PathBuf>,
    pub skill: Option<PathBuf>,
    pub hooks: Option<PathBuf>,
}

impl Standing {
    /// In a line: what is there, or the command that puts it there. `program`
    /// is the one that is asking.
    pub fn line(&self, program: &Path) -> String {
        let parts = [
            ("server", self.server.is_some()),
            ("skill", self.skill.is_some()),
            ("hooks", self.hooks.is_some()),
        ];
        let lacks: Vec<&str> = parts.iter().filter(|(_, there)| !there).map(|(name, _)| *name).collect();
        let connect = format!("`rigger connect {}`", self.assistant.command());
        let same = |a: &Path, b: &Path| a == b || dunce::canonicalize(a).is_ok_and(|a| dunce::canonicalize(b).is_ok_and(|b| a == b));
        match &self.server {
            _ if lacks.len() == parts.len() => format!("not connected; {connect} does it"),
            _ if !lacks.is_empty() => format!("connected in part, without the {}; {connect} puts it right", lacks.join(" and the ")),
            Some(server) if !server.is_file() => format!("starts {}, which is not there; {connect} puts it right", server.display()),
            Some(server) if !same(server, program) => format!("connected to {}, another rigger than this one", server.display()),
            _ => "connected: the server, the skill, the hooks".to_string(),
        }
    }
}

fn home() -> Result<PathBuf> {
    let dirs = directories::BaseDirs::new().context("cannot determine the home directory")?;
    Ok(dirs.home_dir().to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_says_which_assistant_it_starts() {
        for (program, one) in [
            ("claude", Assistant::Claude),
            ("codex", Assistant::Codex),
            (r"C:\tools\Gemini.cmd", Assistant::Gemini),
            ("/opt/claude/bin/codex-work", Assistant::Codex),
            ("my-wrapper", Assistant::Claude),
        ] {
            assert_eq!(Assistant::of(program), one, "{program}");
        }
    }

    #[test]
    fn a_matcher_is_only_where_the_assistant_reads_one() {
        for one in Assistant::ALL {
            let closing = &one.hooks()[0];
            assert!(closing.of.is_none() && closing.known_by == HOOKED, "{}", one.name());
        }
    }
}
