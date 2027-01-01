//! The program that took the place of this one while the server was at work.
//!
//! A server lives as long as the conversation that started it, for days when
//! it is left open, and an update puts a new program on the disk under it. The
//! old one went on writing into a record a newer one had changed, by rules the
//! newer one no longer held to: five servers of a version that took an early
//! build for a release closed a milestone again after every reading of its
//! repository, days after the update that had put that right.
//!
//! So each request is answered by the program that is installed when it comes:
//! once it is another than this one, the request is handed to it, a process a
//! request (docs/adr/0021-a-server-answers-by-the-program-installed.md).
//! Nothing here is rigger's own but the command's name.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use lacodda_mcp::{PROTOCOL_VERSIONS, ProtocolError};
use serde_json::{Map, Value, json};

use crate::db;

/// How many times a program that does not start is tried, and how long after:
/// it may be half way to its place.
const TRIES: u32 = 5;
const BETWEEN_TRIES: Duration = Duration::from_millis(300);

/// JSON-RPC's word for a request that asks for what is not there.
const INVALID_PARAMS: i64 = -32602;

/// The program file this process was started from, as it was then.
pub(super) struct Program {
    path: PathBuf,
    was: Stamp,
}

/// What tells one file from another that took its name.
#[derive(PartialEq, Eq, Clone, Copy)]
struct Stamp {
    length: u64,
    written: Option<SystemTime>,
}

impl Stamp {
    fn of(path: &Path) -> Option<Stamp> {
        let file = std::fs::metadata(path).ok()?;
        Some(Stamp {
            length: file.len(),
            written: file.modified().ok(),
        })
    }
}

/// Why the new program gave nothing to pass on.
pub(super) enum Silence {
    /// Its own refusal of the request, by JSON-RPC's number and in its words.
    Refused(Option<i64>, String),
    /// It could not be asked, or went without a word.
    Mute(String),
}

impl Program {
    /// This one. Its place is asked for now: on Linux a program whose file was
    /// replaced no longer knows where it was.
    pub(super) fn running() -> Option<Program> {
        let path = std::env::current_exe().ok()?;
        let was = Stamp::of(&path)?;
        Some(Program { path, was })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    /// Whether another program lies in its place. One that was only taken away
    /// has no successor, and this one goes on.
    pub(super) fn is_replaced(&self) -> bool {
        Stamp::of(&self.path).is_some_and(|is| is != self.was)
    }

    /// Calls a tool of the new program, and gives back what it said, whole
    /// answer or refusal.
    pub(super) fn call(&self, name: &str, arguments: &Map<String, Value>) -> Result<String, String> {
        let result = match self.ask("tools/call", &json!({ "name": name, "arguments": arguments })) {
            Ok(result) => result,
            Err(Silence::Mute(why)) => return Err(why),
            Err(Silence::Refused(_, why)) => return Err(format!("the rigger installed since this server started refused the call: {why}")),
        };
        let parts = result["content"].as_array().into_iter().flatten();
        let text = parts.filter_map(|part| part["text"].as_str()).collect::<Vec<_>>().join("\n");
        match result["isError"] == json!(true) {
            true => Err(text),
            false => Ok(text),
        }
    }

    /// Hands a request to the new program and gives back its result.
    pub(super) fn ask(&self, method: &str, params: &Value) -> Result<Value, Silence> {
        let opening = json!({
            "protocolVersion": PROTOCOL_VERSIONS[1],
            "capabilities": {},
            "clientInfo": { "name": "rigger", "version": env!("CARGO_PKG_VERSION") },
        });
        let said = [
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": opening }),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            json!({ "jsonrpc": "2.0", "id": 2, "method": method, "params": params }),
        ];
        let said: String = said.iter().map(|message| format!("{message}\n")).collect();

        let mut child = self.start().map_err(|error| {
            Silence::Mute(format!(
                "rigger was updated while this conversation was going on, and the new program at {} does not start ({error}). \
                 Nothing was done: ask again in a moment, or start the session's server again",
                self.path.display()
            ))
        })?;
        if let Some(mut stdin) = child.stdin.take() {
            // One that ends without reading says so by its answer.
            let _ = stdin.write_all(said.as_bytes());
        }
        let out = child.wait_with_output().map(|out| out.stdout).unwrap_or_default();
        let answer = String::from_utf8_lossy(&out)
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find(|message| message["id"] == json!(2));
        let Some(mut answer) = answer else {
            return Err(Silence::Mute(format!(
                "rigger was updated while this conversation was going on, and the new program at {} went without an answer. \
                 Look whether it was done before asking again; the session's server started again is the new one",
                self.path.display()
            )));
        };
        match answer.get("error") {
            None => Ok(answer["result"].take()),
            Some(error) => Err(Silence::Refused(
                error["code"].as_i64(),
                error["message"].as_str().unwrap_or("no reason given").to_string(),
            )),
        }
    }

    fn start(&self) -> std::io::Result<std::process::Child> {
        let mut command = Command::new(&self.path);
        command.arg("mcp").stdin(Stdio::piped()).stdout(Stdio::piped());
        if let Some(conversation) = db::conversation() {
            command.env(db::HANDED_CONVERSATION, conversation);
        }
        // Asked by a server that has no console, it would open one of its own.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut tried = 1;
        loop {
            match command.spawn() {
                Err(_) if tried < TRIES => {
                    tried += 1;
                    std::thread::sleep(BETWEEN_TRIES);
                }
                started => return started,
            }
        }
    }
}

impl From<Silence> for ProtocolError {
    fn from(silence: Silence) -> ProtocolError {
        match silence {
            Silence::Refused(Some(INVALID_PARAMS), why) => ProtocolError::invalid_params(why),
            Silence::Refused(_, why) | Silence::Mute(why) => ProtocolError::internal(why),
        }
    }
}
