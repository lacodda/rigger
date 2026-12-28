//! The assistant's door: the record served over MCP.
//!
//! `rigger context` hands an assistant the packet once, at the start. This
//! serves the same packet and, more to the point, the writing side: an
//! assistant that decides something records it here, in the same breath,
//! instead of a session's findings living only in its own transcript until
//! someone edits markdown afterwards.
//!
//! The protocol is `lacodda-mcp`'s, the crate the products of the line share
//! (docs/adr/0013-one-mcp-server-for-the-line.md): it holds a call to the
//! schema of its tool, answers a failure in the conversation, and keeps
//! stdout for itself. What is here is rigger's own: the tools, the packet as
//! a prompt and as a resource, and the sitting the server holds.

mod call;
mod line;
mod plan;
mod record;
mod texts;
mod tools;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Result, bail};
use lacodda_mcp::{PROTOCOL_VERSIONS, ProtocolError, Server};
use serde_json::{Value, json};

use call::run_tool;
use tools::tools;

use crate::context;
use crate::db::{self, Db, Project};
use crate::hold;
/// Serves the record on stdin/stdout until the client closes the stream.
///
/// The database is opened once: a session is a long conversation, and
/// re-opening the file for every tool call would only add failure modes.
///
/// While it serves, the server is at the sitting of the project its
/// directory belongs to (see `Attendant`); when the client goes away, it
/// closes the sitting it held.
pub fn serve() -> Result<()> {
    let db = Db::current()?;
    let watch = Watch::start(&db);
    let served = server().serve(&mut &db);
    if let Some(watch) = watch {
        watch.leave(&db);
    }
    Ok(served?)
}

/// How often the server looks at its project's sitting.
///
/// The end-of-turn hook is what it races: a sitting opened by `session start`
/// must be held before the turn that opened it ends, or the hook closes it.
/// A turn goes on for seconds after a command - the assistant still has its
/// answer to write - so two looks a second apart are in time, and each look
/// is one indexed read and one try of a lock.
const LOOK_EVERY: Duration = Duration::from_secs(1);

/// The sitting an assistant's server holds for it.
///
/// `go` holds the sitting of the assistant it starts, and the record can tell
/// that assistant at work from one that has gone. An assistant the owner
/// started directly had no holder: its sitting was "cannot tell", the queue
/// could not see anyone at it, and the end-of-turn hook closed it at the end
/// of every turn - so in a conversation of several turns, everything after
/// the first was written outside any sitting.
///
/// The MCP server is the natural holder. The assistant keeps it running for
/// exactly as long as the assistant itself runs, and it runs in the
/// assistant's directory, so it knows the project. It takes the same lock
/// `go` takes, which is why everything that asks who is at a sitting - the
/// hook, the queue, `go` - sees this one at work with no change of its own.
///
/// Three rules keep it from taking what is not its own:
///
/// - A sitting already held when first seen belongs to whoever holds it - a
///   `go`, or another assistant in the same tree - and is never taken, even
///   after its holder lets go: that holder closes it.
/// - A sitting is taken only once it has been seen free twice: another
///   assistant's server may be about to take it.
/// - A sitting that closes is let go of at once. The next one is held only if
///   this server's own client has asked something since it opened: a
///   conversation that ended its sitting and stands idle is not at work in the
///   sitting somebody opened after it, and held that one until its window was
///   closed.
struct Attendant {
    project: Project,
    held: Option<(i64, hold::Hold)>,
    seen: Option<i64>,
    foreign: Option<i64>,
    /// A sitting this one held has closed.
    ended_one: bool,
}

/// When the client last asked the server for anything of the record, in Unix
/// seconds. One server has one client, so the process is the right place for it.
static ASKED: AtomicI64 = AtomicI64::new(0);

impl Attendant {
    fn new(project: Project) -> Attendant {
        Attendant {
            project,
            held: None,
            seen: None,
            foreign: None,
            ended_one: false,
        }
    }

    /// The sitting held now, if any.
    fn holding(&self) -> Option<i64> {
        self.held.as_ref().map(|(id, _)| *id)
    }

    /// Looks at the project's sitting once: lets go of one that has closed,
    /// and takes one nobody holds. `asked` is when the client last asked for
    /// anything, in Unix seconds.
    fn look(&mut self, db: &Db, asked: i64) {
        // A record that cannot be read now is read on the next look: holding
        // on to what is held is the safe answer meanwhile.
        let Ok(open) = db.open_session(self.project.id) else {
            return;
        };
        if self.holding().is_some_and(|id| open.as_ref().map(|s| s.id) != Some(id)) {
            self.held = None;
            self.ended_one = true;
            db::hold_conversation(None);
        }
        let Some(open) = open else {
            self.seen = None;
            return;
        };
        if self.held.is_some() || self.foreign == Some(open.id) {
            return;
        }
        match hold::presence(db.path(), open.id) {
            hold::Presence::Live => self.foreign = Some(open.id),
            _ if self.ended_one && !asked_since(asked, &open.started_at) => {}
            _ if self.seen == Some(open.id) => match hold::take(db.path(), open.id, hold::Holder::Conversation) {
                Ok(held) => {
                    self.held = Some((open.id, held));
                    // Codex starts a server without a word about whose it is.
                    db::hold_conversation(open.conversation);
                }
                // Taken by someone else between the look and the lock.
                Err(_) => self.foreign = Some(open.id),
            },
            _ => self.seen = Some(open.id),
        }
    }

    /// Lets go of the sitting, and names it when it is still open: the
    /// holder is the one to close it.
    fn leave(&mut self, db: &Db) -> Option<i64> {
        let (id, held) = self.held.take()?;
        drop(held);
        let open = db.open_session(self.project.id).ok().flatten();
        open.filter(|s| s.id == id).map(|s| s.id)
    }
}

/// Whether the client asked for anything since a moment of the record.
fn asked_since(asked: i64, moment: &str) -> bool {
    moment.parse::<jiff::Timestamp>().is_ok_and(|at| asked >= at.as_second())
}

/// The attendant at work beside the server, looking every `LOOK_EVERY`.
struct Watch {
    attendant: Arc<Mutex<Attendant>>,
    stop: mpsc::Sender<()>,
    looker: std::thread::JoinHandle<()>,
}

impl Watch {
    /// Starts looking at the sitting of the project the server's directory
    /// belongs to. A server started anywhere else holds nothing.
    fn start(db: &Db) -> Option<Watch> {
        let project = crate::commands::project_here(db, None).ok()?;
        if project.ensure_working().is_err() {
            return None;
        }
        let attendant = Arc::new(Mutex::new(Attendant::new(project)));
        let (stop, stopped) = mpsc::channel();
        let path = db.path().to_path_buf();
        let shared = Arc::clone(&attendant);
        let looker = std::thread::spawn(move || look_until_stopped(&path, &shared, &stopped));
        Some(Watch { attendant, stop, looker })
    }

    /// Stops looking, lets go of the sitting, and closes it if it was ours
    /// and is still open.
    ///
    /// The close is the one the end-of-turn hook makes, run as its own
    /// process: it may print, run the project's own closing command and write
    /// a hub, and none of that may reach this server's stdout, which belongs
    /// to the protocol.
    fn leave(self, db: &Db) {
        let _ = self.stop.send(());
        let _ = self.looker.join();
        let Ok(mut attendant) = self.attendant.lock() else {
            return;
        };
        if attendant.leave(db).is_some() {
            close(&attendant.project.name);
        }
    }
}

fn look_until_stopped(path: &Path, attendant: &Mutex<Attendant>, stopped: &mpsc::Receiver<()>) {
    // A connection of its own: the server's is busy answering requests.
    let Ok(db) = Db::open(path) else {
        return;
    };
    loop {
        if let Ok(mut attendant) = attendant.lock() {
            attendant.look(&db, ASKED.load(Ordering::Relaxed));
        }
        match stopped.recv_timeout(LOOK_EVERY) {
            Err(RecvTimeoutError::Timeout) => continue,
            _ => return,
        }
    }
}

/// Closes a project's sitting the way the end-of-turn hook does.
fn close(project: &str) {
    let exe: PathBuf = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            eprintln!("rigger mcp: the sitting on {project} is left open: cannot find this program ({e})");
            return;
        }
    };
    let closed = std::process::Command::new(exe)
        .args(["session", "end", project, "--remind"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    if let Err(e) = closed {
        eprintln!("rigger mcp: the sitting on {project} is left open: {e}");
    }
}

/// What the server says about itself when asked whether it is there.
///
/// `doctor` asks this rather than starting a process and speaking the
/// protocol down a pipe. The question "does the server answer" is about
/// this code, and a subprocess would test the shell, the PATH and the
/// binary on disk instead - three things that can be wrong while the
/// server is perfectly fine, and one - a stale binary earlier in PATH -
/// that would make a broken install look healthy.
pub fn self_check(db: &Db) -> Result<Check> {
    let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    let server = server();
    let Some(response) = server.session().answer(&mut &*db, &request) else {
        bail!("the server returned nothing to a request that requires an answer");
    };
    if let Some(error) = response.get("error") {
        bail!("the server answered with an error: {error}");
    }
    let tools = response
        .get("result")
        .and_then(|r| r.get("tools"))
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or_default();
    Ok(Check {
        protocol: PROTOCOL_VERSIONS[0],
        version: env!("CARGO_PKG_VERSION"),
        tools,
        prompts: prompts().len(),
    })
}

/// What `doctor` prints about the server.
#[derive(Debug, serde::Serialize)]
pub struct Check {
    pub protocol: &'static str,
    pub version: &'static str,
    pub tools: usize,
    pub prompts: usize,
}

/// The record as a server: what it says of itself, its tools, and the packet
/// as a prompt and as a resource.
fn server<'a>() -> Server<&'a Db> {
    Server::<&Db>::new("rigger", env!("CARGO_PKG_VERSION"))
        .instructions(
            "The record of this project: what is done, what is next, what waits for the owner. \
    When the owner names no project, `queue` says which one comes next and why. \
    Start a session with the `context` tool, or the `start session` prompt; it names each question, wish and \
    event in one line, and `event` reads one whole by its id. Record what you decide, find or \
    break with `record_decision`, `record_finding`, `record_pitfall` and `record_change` as it happens, not \
    at the end; what proves wrong is put right in its place with `correct`. Leave the next session one line with `set_next_step`. Anything only the owner can settle goes \
    to `ask_owner`; anything for the plan later goes to `wish`.",
        )
        .hint("a coding assistant starts this, not a person: `rigger connect` sets it up; Ctrl+C ends it")
        .prompts(|_, _| Ok(json!({ "prompts": prompts() })), |db, params| get_prompt(db, params))
        .on_call(|_| ASKED.store(jiff::Timestamp::now().as_second(), Ordering::Relaxed))
        .resources(|db, _| resources(db), |db, params| read_resource(db, params))
        .tools(tools(), |db, call| run_tool(db, call.name(), call.arguments()))
}

/// The packet as a prompt, so that a session starts with `/rigger` rather
/// than with the assistant remembering to call a tool.
fn prompts() -> Vec<Value> {
    vec![json!({
        "name": "start session",
        "description": "Where the project stands, as the first message of a session",
        "arguments": [{
            "name": "project",
            "description": "Project name, as `rigger project list` shows it",
            "required": true,
        }],
    })]
}

fn get_prompt(db: &Db, params: &Value) -> Result<Value, ProtocolError> {
    let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
    if name != "start session" {
        return Err(ProtocolError::invalid_params(format!("rigger serves no prompt named `{name}`")));
    }
    let project = params
        .get("arguments")
        .and_then(|a| a.get("project"))
        .and_then(Value::as_str)
        .ok_or_else(|| ProtocolError::invalid_params("the prompt needs a `project` argument"))?;
    let packet = packet_for(db, project).map_err(|err| ProtocolError::invalid_params(format!("{err:#}")))?;

    Ok(json!({
        "description": format!("Where {project} stands, from rigger"),
        "messages": [{
            "role": "user",
            "content": { "type": "text", "text": crate::open::first_message_over_mcp(&packet) },
        }],
    }))
}

/// Every project as a resource, so a client can browse the record rather
/// than having to know a project's name to ask for it.
fn resources(db: &Db) -> Result<Value, ProtocolError> {
    let projects = db.projects().map_err(|err| ProtocolError::internal(format!("{err:#}")))?;
    let resources: Vec<Value> = projects
        .iter()
        .map(|p| {
            json!({
                "uri": format!("rigger://{}/context", p.name),
                "name": format!("{} context", p.name),
                "description": format!("Where {} stands: shipped, current stage, open questions, recent events", p.name),
                "mimeType": "text/markdown",
            })
        })
        .collect();
    Ok(json!({ "resources": resources }))
}

fn read_resource(db: &Db, params: &Value) -> Result<Value, ProtocolError> {
    let uri = params.get("uri").and_then(Value::as_str).unwrap_or_default();
    let project =
        parse_uri(uri).ok_or_else(|| ProtocolError::invalid_params(format!("`{uri}` is not a rigger resource; they are `rigger://<project>/context`")))?;
    let packet = packet_for(db, project).map_err(|err| ProtocolError::invalid_params(format!("{err:#}")))?;
    Ok(json!({
        "contents": [{ "uri": uri, "mimeType": "text/markdown", "text": packet }],
    }))
}

/// The project named by a `rigger://<project>/context` URI.
fn parse_uri(uri: &str) -> Option<&str> {
    let rest = uri.strip_prefix("rigger://")?;
    let project = rest.strip_suffix("/context")?;
    (!project.is_empty()).then_some(project)
}

fn packet_for(db: &Db, name: &str) -> Result<String> {
    let project = db.project_named(name)?;
    Ok(context::render(&context::build(db, &project, context::DEFAULT_BUDGET)?))
}
