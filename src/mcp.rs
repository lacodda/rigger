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

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use lacodda_mcp::{PROTOCOL_VERSIONS, ProtocolError, Server, Tool};
use serde_json::{Map, Value, json};

use crate::commands::note::{about, write_about};
use crate::context;
use crate::db::{Db, NewText, Project, Writer};
use crate::hold;
use crate::prose;
use crate::why::REASONS;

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
                Ok(held) => self.held = Some((open.id, held)),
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
    at the end. Leave the next session one line with `set_next_step`. Anything only the owner can settle goes \
    to `ask_owner`; anything for the plan later goes to `wish`.",
        )
        .hint("a coding assistant starts this, not a person: `rigger connect` sets it up; Ctrl+C ends it")
        .prompts(|_, _| Ok(json!({ "prompts": prompts() })), |db, params| get_prompt(db, params))
        .on_call(|_| ASKED.store(jiff::Timestamp::now().as_second(), Ordering::Relaxed))
        .resources(|db, _| resources(db), |db, params| read_resource(db, params))
        .tools(tools(), |db, call| run_tool(db, call.name(), call.arguments()))
}

/// A tool that only reads the record.
fn reads(name: &str, description: &str, properties: Value, required: &[&str]) -> Tool {
    Tool::reads(name, description).takes(properties, required)
}

/// A tool that writes to the record and takes nothing out of it.
fn adds(name: &str, description: &str, properties: Value, required: &[&str]) -> Tool {
    Tool::adds(name, description).takes(properties, required)
}

/// A tool that puts something in place of what the record says.
fn changes(name: &str, description: &str, properties: Value, required: &[&str]) -> Tool {
    Tool::changes(name, description).takes(properties, required)
}

/// The argument every tool takes: which project it speaks about.
fn project_arg() -> Value {
    json!({ "type": "string", "description": "Project name, as `rigger project list` shows it" })
}

fn text_arg(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn task_arg() -> Value {
    json!({ "type": "string", "description": "What it is about, when that is one thing: the id `plan` lists for a line of the plan, or a card's key, alias or id" })
}

/// The tools, in the order a session uses them: read the record, then write
/// to it.
fn tools() -> Vec<Tool> {
    let record = |kind: &str, what: &str| {
        adds(
            &format!("record_{kind}"),
            what,
            json!({ "project": project_arg(), "task": task_arg(), "text": text_arg("What happened, in full sentences") }),
            &["text"],
        )
    };
    vec![
        reads(
            "context",
            "Where the project stands: what shipped, what is being built, what waits for the owner, what happened recently, and the line the last session left behind. Read this before doing anything else in a project. Its open tasks and themes come with the ids `close_task` and `close_theme` take. Questions, wishes and events come one line each with an [id]; `event` reads one whole.",
            json!({
                "project": project_arg(),
                "budget": { "type": "integer", "description": "Token budget for the packet; the default is 3000" },
            }),
            &["project"],
        ),
        adds(
            "queue",
            "What comes next across the whole line: every project in the order it gets a turn, with its stage and the reason it comes where it does. Reads git first. Use it when the owner asks to get on with the line without naming a project - then read the first project's `context` and take its stage to a release.",
            json!({}),
            &[],
        ),
        changes(
            "set_priority",
            "Change how often a project comes round when the owner says so: `up`, `down`, or a weight. 3 comes round three times as often as 1; 0 leaves the queue.",
            json!({
                "project": project_arg(),
                "change": { "type": "string", "description": "`up`, `down`, or a whole number" },
            }),
            &["project", "change"],
        ),
        adds(
            "raise_idea",
            "Raise a big idea for the owner: a new surface, a companion program, a change to the data model or to what the product is. It waits for the next questionnaire across the line, not in the inbox. Small ideas go straight into the plan instead; `rigger tail ritual` says which is which.",
            json!({
                "project": project_arg(),
                "text": text_arg("The idea, why, what it would cost, and where it came from"),
            }),
            &["project", "text"],
        ),
        adds(
            "refactor_done",
            "Say a project was refactored, or looked at and did not need it, as `rigger refactor ritual` asks. That starts the count to its next one, and takes this week's slot.",
            json!({
                "project": project_arg(),
                "text": text_arg("The theme: what was measured, before and after"),
            }),
            &["project", "text"],
        ),
        adds(
            "tail_done",
            "Say the plan has been gone through at the start of a turn, as `rigger tail ritual` asks, so this turn does not ask again.",
            json!({
                "project": project_arg(),
                "text": text_arg("What changed: versions added, wishes sorted, ideas raised"),
            }),
            &["project", "text"],
        ),
        adds(
            "move_first",
            "Put a project first in the queue until its next release, when the owner says it cannot wait for its turn.",
            json!({
                "project": project_arg(),
                "why": { "type": "string", "description": "Why it cannot wait; the owner's words" },
            }),
            &["project"],
        ),
        reads(
            "event",
            "Read one recorded event whole by the [id] the packet or the queue printed: a wish before building it, a question before acting near it, a decision the packet shortened to its first sentence, a neighbour's change the queue says to take up. The id alone names it; what is printed says whose it is.",
            json!({
                "id": { "type": "integer", "description": "Id of the event, as the packet or the queue lists it in brackets" },
            }),
            &["id"],
        ),
        reads(
            "plan",
            "The stage being built and the alpha beside it: their open tasks, themes and conditions, each with the id `close_task`, `close_theme` or `meet_condition` takes; and what waits for its release.",
            json!({ "project": project_arg() }),
            &["project"],
        ),
        adds(
            "record_decision",
            "Record a decision and the reason behind it. Reasons outlive the decision, so write why, not only what. Name the `principle` when the decision is one more instance of something this line already believes - `why_principle` then reads the whole thread.",
            json!({
                "project": project_arg(),
                "task": task_arg(),
                "text": text_arg("What happened, in full sentences"),
                "principle": { "type": "string", "description": "The principle this stands on, in the words the record already uses; `principles` lists them" },
            }),
            &["text"],
        ),
        record(
            "finding",
            "Record something learnt about the code or the domain that the next session would otherwise learn again.",
        ),
        record("pitfall", "Record a trap worth remembering: what looked right, what actually happened."),
        adds(
            "record_blocker",
            "Record what stops this project's tag and is out of your reach: a missing key or access, a pipeline red for reasons outside the project, someone else's broken service. Not for what is hard, long or unclear. The project leaves the queue with this as its reason, so the line goes on, until `resolve` clears it or a later release settles it. One that waits for a service comes back to the queue in a few days to be looked at again; one that waits for the owner stands in their inbox.",
            json!({
                "project": project_arg(),
                "text": text_arg("What stops the tag, and what is already checked"),
                "waits_for": { "type": "string", "enum": ["owner", "service"], "description": "`owner` when only the owner can put it right; `service` for a pipeline or a service outside" },
            }),
            &["project", "text", "waits_for"],
        ),
        record("change", "Record something that changed in the product."),
        reads(
            "task_find",
            "Find the card a line of text means - by ticket id, by title, by case number - and say whether to take it, ask, or make a new one. Give the task exactly as it was handed over.",
            json!({ "query": text_arg("The task as it was handed over: id, title, numbers, any of them") }),
            &["query"],
        ),
        reads(
            "task_context",
            "Where a task stands: what it is, where it is worked, and everything written against it - decisions, findings, pitfalls, the plan of edits, changes, the next step. A session on a card starts here. For a line of a plan: its version and theme, the lines beside it, and what was written about it and while it was being done.",
            json!({
                "task": { "type": "string", "description": "Card key, alias or id, or the id `plan` lists for a line of the plan" },
                "budget": { "type": "integer", "description": "Token budget for the packet; the default is 3000" },
            }),
            &["task"],
        ),
        adds(
            "record_plan",
            "A step of the plan of edits for a card: what will be changed, where, in what order. Give `task`.",
            json!({ "project": project_arg(), "task": task_arg(), "text": text_arg("The step, in full sentences") }),
            &["text"],
        ),
        adds(
            "record_state",
            "Put one line at the top of the hub's state block: where the project stands after this sitting, the way a README's «Состояние» tells it. Only when the state shifted - a release, a block closed, a plan reground.",
            json!({ "project": project_arg(), "text": text_arg("One sentence, bold headline first, for the README's state block") }),
            &["project", "text"],
        ),
        adds(
            "set_next_step",
            "Leave the next session one line to start from. The newest one wins; it is not a list. With `task`, the line belongs to the card.",
            json!({ "project": project_arg(), "task": task_arg(), "text": text_arg("The one line the next session starts from") }),
            &["text"],
        ),
        adds(
            "ask_owner",
            "Ask the owner something only they can settle. The question waits in the packet until they answer it - it does not reach them now, so do not block on it. Say what it asks of them with `kind`; offer the answers there are as `options`, which they pick from without opening the question; say in `advice` which you would take and in `opens` what an answer lets through. Asking the same text again adds to the question. Give `due` when the answer is needed by a day. A mockup is shown with `theme_mockup`.",
            json!({
                "project": project_arg(),
                "text": text_arg("The question, with enough context to answer it cold"),
                "kind": { "type": "string", "enum": ["decide", "look", "give", "check"], "description": "decide: choose or say what they think; look: look at something and say whether it will do; give: a key, an account, money, a file; check: try something by hand that no check can" },
                "options": { "type": "array", "items": { "type": "string" }, "description": "The answers to choose from, a few words each" },
                "advice": text_arg("Which answer you would take, and why, in one sentence"),
                "opens": { "type": "array", "items": { "type": "string" }, "description": "What an answer lets through: a version, a theme, a step of the work" },
                "due": { "type": "string", "description": "The day the answer is needed by: 2026-09-25, tomorrow, +3d, friday" },
            }),
            &["project", "text"],
        ),
        adds(
            "record_shipped",
            "Record a release as the release engine made it: the tag, whether a release with its archives went out, which registries it reached, and whether it was installed for the owner or deployed. The version closes on this word rather than on a guess from the tag, and `sync` does not overwrite what is recorded here.",
            json!({
                "project": project_arg(),
                "tag": { "type": "string", "description": "The tag the release went out under, as v0.23.0" },
                "release": { "type": "boolean", "description": "Whether a release with its archives was published" },
                "registries": { "type": "array", "items": { "type": "string" }, "description": "The registries it reached: crates.io, npm" },
                "installed": { "type": "boolean", "description": "Whether it was installed for the owner" },
                "deployed": { "type": "boolean", "description": "Whether it was deployed" },
                "text": text_arg("Anything worth keeping about how it went; optional"),
            }),
            &["project", "tag"],
        ),
        adds(
            "wish",
            "Record something to sort into the plan later. Give `from` when one project is asking another for something: the order then shows on the neighbour's packet and in the owner's inbox as theirs.",
            json!({
                "project": project_arg(),
                "text": text_arg("What you want, and why it would help"),
                "from": { "type": "string", "description": "The project asking, when a neighbour is placing the order" },
                "waits": { "type": "boolean", "description": "With `from`: that project's stage cannot go on without this, so this project moves up in the queue" },
            }),
            &["project", "text"],
        ),
        reads(
            "principles",
            "The principles the record stands on, with how often each has been invoked. Read this before naming one, so a decision joins a thread rather than starting a synonym of it.",
            json!({}),
            &[],
        ),
        reads(
            "why_principle",
            "Every decision across the line that stands on one principle, oldest first: how the line came to believe it, and what it has cost.",
            json!({ "principle": { "type": "string", "description": "The name, as `principles` spells it" } }),
            &["principle"],
        ),
        changes(
            "link",
            "Tie two projects together so the record can see the line as a graph. `pair` is two halves of one capability and neither ships alone; `consumer` is this project drawing on the other; `donor` is the other drawing on this one. Anchor a version on a side by writing it as `sample@v1.13.0`. Only pairs are checked for drift - `queue` says when one half shipped without the other. A consumer's tie can say what it reads of the other - its commit scopes, and paths written with a `/` - so that a breaking release moves it only when it reaches one of them, and can say its reading is still to come, so that none moves it yet; a reading a version of the consumer brings is anchored there instead and waits for it. Said of a tie already recorded, `reads` and `waits` replace what it said. A tie the record already holds bare or with other versions is named in the answer: both are kept, and the one not meant is for the owner to remove.",
            json!({
                "from": { "type": "string", "description": "Project on this side, or `project@version`" },
                "to": { "type": "string", "description": "Project on the other side, or `project@version`" },
                "kind": { "type": "string", "description": "pair, consumer or donor; pair when omitted" },
                "note": { "type": "string", "description": "A sentence saying what the two share" },
                "reads": { "type": "array", "items": { "type": "string" }, "description": "What the consumer reads of the other: commit scopes such as `version`, and paths of its repository such as `src/line.rs`; all of it when omitted" },
                "waits": { "type": "boolean", "description": "The consumer reads none of it yet, and no version of it is named for the reading" },
            }),
            &["from", "to"],
        ),
        reads(
            "links",
            "What a project is tied to, read from its side: its pairs, what it draws on, what draws on it, and the orders its neighbours have placed.",
            json!({ "project": project_arg() }),
            &["project"],
        ),
        changes(
            "resolve",
            "Answer a question waiting for the owner, or mark a wish sorted into the plan, so it leaves the packet. Ids come from the packet. Answer a question only when the owner has actually said something - this records their answer, not your guess at it.",
            json!({
                "id": { "type": "integer", "description": "Id of the question, wish or blocker, as the packet lists it; it says which project it is of" },
                "answer": text_arg("What the owner decided; recorded as a decision. A question is closed by nothing else. Omit for a wish, or with `built` say what was built."),
                "built": { "type": "boolean", "description": "A neighbour's order is built, not only sorted into the plan: the neighbour moves up once this is released and it has waited its share" },
                "option": { "type": "integer", "description": "The number of the option the owner picked; `answer` then holds what they said beside it" },
                "approve": { "type": "boolean", "description": "The owner said the mockup this question asks about will do: its themes may go into code" },
                "later": { "type": "string", "description": "The owner said not now: the day the question comes back to their inbox, as 2026-09-25, +7d, monday" },
                "still": { "type": "boolean", "description": "A blocker was looked at and still stands: nothing is closed, and the project stays out of the queue for a few more days" },
            }),
            &["id"],
        ),
        changes(
            "set_task_status",
            "Give a task of the current stage a status: new, active, waiting-handoff, frozen, done or dropped. Ids come from `context` or `plan`. `active` is the one being worked on; `waiting-handoff` is handed to someone else; `frozen` is set aside on purpose; `dropped` strikes it, such as a copy that stands in another stage too.",
            json!({
                "project": project_arg(),
                "task": { "type": "integer", "description": "Task id, as `plan` lists it" },
                "status": { "type": "string", "description": "One of new, active, waiting-handoff, frozen, done, dropped" },
            }),
            &["project", "task", "status"],
        ),
        changes(
            "snooze_task",
            "Put a task out of sight until a day: it leaves the packet and the stage until then, and a stage whose every open task is frozen or asleep stops being the current one. Omit `until` to wake it now. Ids come from `plan`, which lists sleeping tasks too.",
            json!({
                "project": project_arg(),
                "task": { "type": "integer", "description": "Task id, as `plan` lists it" },
                "until": { "type": "string", "description": "The day it comes back: 2026-10-05, monday, +3d, 3d, 2w. Omit to wake it" },
            }),
            &["project", "task"],
        ),
        changes(
            "close_task",
            "Mark a task of the current stage done. Ids come from `context` or `plan`.",
            json!({
                "project": project_arg(),
                "task": { "type": "integer", "description": "Task id, as `plan` lists it" },
            }),
            &["project", "task"],
        ),
        changes(
            "theme_mockup",
            "Say where the mockup of one or more themes is, so the owner is asked to look at it: the code of those themes waits for their yes. Without `url` it says they begin with a mockup still to be drawn. A theme that adds or visibly changes a screen begins with one. Ids come from `plan`.",
            json!({
                "themes": { "type": "array", "items": { "type": "integer" }, "description": "Theme ids, as `plan` lists them; one mockup can be of several" },
                "url": { "type": "string", "description": "Where the mockup is" },
                "text": text_arg("What to ask of the owner, in your own words; optional"),
            }),
            &["themes"],
        ),
        changes(
            "close_theme",
            "Mark every open task of a theme done, when the theme is: one coherent thing of the version, which is what a turn finishes. Its id comes from `context` or `plan`.",
            json!({ "theme": { "type": "integer", "description": "Theme id, as `plan` shows it after the title" } }),
            &["theme"],
        ),
        changes(
            "meet_condition",
            "Say that a condition of a milestone is met, once you have seen it so: a milestone goes out when all of them are. `not` takes it back.",
            json!({
                "condition": { "type": "integer", "description": "Condition id, as `plan` shows it" },
                "not": { "type": "boolean", "description": "It is not met after all" },
            }),
            &["condition"],
        ),
        reads(
            "doc_show",
            "Read a handwritten text of the project: its vision, its rituals, a research note - \
             or a piece of the prose in the files its hub is written from, such as the opening of \
             the plan (`План.md`) or a section of it (`План.md#<heading>`). \
             Without a `slug`, lists what there is and the day each was last changed.",
            json!({
                "project": project_arg(),
                "slug": { "type": "string", "description": "Which text; omit to list them. The start of a heading is enough" },
                "about": { "type": "string", "description": "Only the passages that say these words, each whole and under its heading: `release`, `backup restore`. A part of the text, so never what `doc_write` is given" },
            }),
            &["project"],
        ),
        changes(
            "doc_write",
            "Write a handwritten text into the record: a research note you were asked to make, \
             or a correction to the vision, or to the prose of a plan or a README. Replaces the \
             whole text at that address, so read it with `doc_show` first and send back the whole \
             of it; a piece of prose opens with its heading, and a heading added below starts a \
             piece of its own.",
            json!({
                "project": project_arg(),
                "slug": { "type": "string", "description": "Which text, as `doc_show` lists it; a new document is made if there is none" },
                "kind": { "type": "string", "description": "vision, decisions, research, rituals or other; only for a new one" },
                "title": { "type": "string", "description": "What it is called; only needed for a new one" },
                "body": { "type": "string", "description": "The whole text of the document, in markdown" },
            }),
            &["project", "slug", "body"],
        ),
    ]
}

fn run_tool(db: &Db, name: &str, args: &Map<String, Value>) -> Result<String> {
    // A card named instead of a project: the event goes against the card,
    // under the desk the cards live in.
    // A card is named by words and a line of a plan by a number, and either is
    // sent as either.
    let named_task = match args.get("task") {
        Some(Value::Number(id)) => Some(id.to_string()),
        Some(Value::String(text)) if !text.trim().is_empty() => Some(text.trim().to_string()),
        _ => None,
    };
    // What a record is about: a card, or a line of a plan.
    let on_task = |db: &Db| named_task.as_deref().map(|text| about(db, text)).transpose();
    let project = |db: &Db| -> Result<Project> {
        let Some(name) = args.get("project").and_then(Value::as_str) else {
            bail!("this tool needs a `project`");
        };
        db.project_named(name)
    };
    // The project, refused when it has been retired: for the tools that
    // add to its history. Reading tools take a retired project as they
    // take any other - its history stays readable by name.
    let working = |db: &Db| -> Result<Project> {
        let project = project(db)?;
        project.ensure_working()?;
        Ok(project)
    };
    let text = || -> Result<&str> {
        match args.get("text").and_then(Value::as_str) {
            Some(text) if !text.trim().is_empty() => crate::commands::doc::says_something(text.trim()).map(|()| text.trim()),
            Some(_) => bail!("`text` is empty; a record with nothing in it helps nobody"),
            None => bail!("this tool needs a `text`"),
        }
    };

    match name {
        "context" => {
            let project = project(db)?;
            let budget = args
                .get("budget")
                .and_then(Value::as_u64)
                .map(|b| b as usize)
                .unwrap_or(context::DEFAULT_BUDGET);
            Ok(context::render(&context::build(db, &project, budget)?))
        }
        "event" => {
            let Some(id) = args.get("id").and_then(Value::as_i64) else {
                bail!("this tool needs an `id`; the packet lists them in brackets");
            };
            Ok(context::render_whole(&context::read(db, id)?))
        }
        "plan" => {
            let project = project(db)?;
            Ok(render_plan(db, &project)?)
        }
        "queue" => Ok(crate::queue::render(&crate::queue::now(db)?)),
        "set_priority" => {
            let mut project = working(db)?;
            let Some(change) = args.get("change").and_then(Value::as_str).map(str::trim).filter(|c| !c.is_empty()) else {
                bail!("give `change`: `up`, `down`, or a weight");
            };
            project.weight = crate::queue::changed_weight(project.weight, change)?;
            db.set_weight(project.id, project.weight)?;
            Ok(format!("{} now has weight {}.", project.name, project.weight))
        }
        "raise_idea" => {
            let project = working(db)?;
            db.record_event(project.id, "idea", text()?, &crate::db::now(), "assistant")?;
            Ok(format!("Raised a big idea for {}: it waits for the next questionnaire.", project.name))
        }
        "refactor_done" => {
            let project = working(db)?;
            crate::refactor::done(db, &project, text()?)?;
            Ok(format!("{} starts counting again.", project.name))
        }
        "tail_done" => {
            let project = working(db)?;
            db.record_event(project.id, "tail", text()?, &crate::db::now(), "assistant")?;
            Ok(format!("{}: {}", project.name, crate::tail::of(db, &project)?.line()))
        }
        "move_first" => {
            let project = working(db)?;
            let why = args
                .get("why")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|w| !w.is_empty())
                .unwrap_or("the owner put it first");
            db.record_event(project.id, "moved", why, &crate::db::now(), "owner")?;
            Ok(format!("{} comes first until its next release: {why}", project.name))
        }
        "record_blocker" => {
            let project = working(db)?;
            let Some(whom) = args.get("waits_for").and_then(Value::as_str).and_then(crate::blocker::WaitsFor::parse) else {
                bail!("say whom it waits for: `waits_for` is `owner` when only the owner can put it right, `service` for a pipeline or a service outside");
            };
            db.record_blocker(project.id, text()?, whom, "assistant")?;
            Ok(format!(
                "Recorded a blocker for {}: {}.",
                project.name,
                crate::commands::note::what_follows(whom)
            ))
        }
        "record_shipped" => {
            let project = working(db)?;
            let Some(tag) = args.get("tag").and_then(Value::as_str) else {
                bail!("a release is recorded by its tag: give `tag` as v0.23.0");
            };
            let release = args.get("release").and_then(Value::as_bool).unwrap_or(false);
            let registries: Vec<String> = args
                .get("registries")
                .and_then(Value::as_array)
                .map(|all| all.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            let said = |key: &str| args.get(key).and_then(Value::as_bool).unwrap_or(false);
            let recorded = crate::delivery::record(
                db,
                &project,
                &crate::delivery::Word {
                    tag,
                    release,
                    registries: &registries,
                    installed: said("installed"),
                    deployed: said("deployed"),
                    text: args.get("text").and_then(Value::as_str),
                },
            )?;
            Ok(format!("{}.", recorded.sentence(&project.name)))
        }
        "task_find" => {
            let Some(query) = args.get("query").and_then(Value::as_str).map(str::trim).filter(|q| !q.is_empty()) else {
                bail!("this tool needs a `query`: the task as it was handed over");
            };
            let parsed = crate::card::parse(query);
            let cards = db.cards(None)?;
            let (hits, verdict) = crate::card::find(&parsed, &cards, 8);
            let mut out = match verdict {
                crate::card::Verdict::Take => format!("take {}: it is the one.\n", hits[0].key),
                crate::card::Verdict::Ask => "ask: show these and let the owner pick, or say it is new.\n".to_string(),
                crate::card::Verdict::New => "new: nothing is close; make a card with `rigger task new`.\n".to_string(),
            };
            for h in &hits {
                out.push_str(&format!("{:>3}  {}  {}  {}  ({})\n", h.score, h.key, h.status, h.title, h.why));
            }
            let shown: Vec<String> = hits.iter().map(|h| h.key.clone()).collect();
            for needle in parsed.ids.iter().chain(parsed.numbers.iter()) {
                for (key, title) in db.cards_mentioning(needle, &shown)? {
                    out.push_str(&format!("mentioned {needle}: {key} - {title}\n"));
                }
            }
            Ok(out)
        }
        "task_context" => {
            let Some(task) = named_task.as_deref() else {
                bail!("this tool needs a `task`: a card's key, alias or id, or the id of a line of a plan")
            };
            if let Some(line) = crate::commands::why::line_of_a_plan(db, task)? {
                let why = crate::why::of_task(db, &line.project, line.id)?;
                return Ok(format!(
                    "A line of a plan: what the record knows of it. Record against it with the `task` argument of `record_decision`, \
                     `record_finding`, `record_pitfall` and `record_change`, and close it with `close_task`.\n\n{}",
                    crate::commands::why::render_task(&why)
                ));
            }
            let Some(card) = db.card_by_ref(task)? else {
                bail!("no card named '{task}', and no line of a plan; `task_find` looks a card up, `plan` lists the lines by id")
            };
            let budget = args
                .get("budget")
                .and_then(Value::as_u64)
                .map(|b| b as usize)
                .unwrap_or(crate::context::DEFAULT_BUDGET);
            let first = "This is where the task stands, from rigger. Pick up from the next step; record against it with the `task` argument \
                 of `record_decision`, `record_finding`, `record_pitfall`, `record_plan` and `record_change`, and leave the next line \
                 with `set_next_step`.\n\n";
            Ok(first.to_string() + &crate::commands::card::render_card(db, &card, budget)?)
        }
        "resolve" => {
            let Some(id) = args.get("id").and_then(Value::as_i64) else {
                bail!("this tool needs an `id`; the packet lists them");
            };
            if args.get("still").and_then(Value::as_bool).unwrap_or(false) {
                let (stands, whom) = db.still_blocked(id)?;
                let head = crate::context::headline(&stands.body);
                return Ok(format!("Still blocked [{id}]: {head}\n{}.", crate::commands::note::what_follows(whom)));
            }
            if let Some(day) = args.get("later").and_then(Value::as_str).map(str::trim).filter(|d| !d.is_empty()) {
                let day = crate::db::parse_day(day, &crate::db::today())?;
                let question = db.put_off(id, &day)?;
                return Ok(crate::commands::note::said_of_a_day(id, &day, &question.body));
            }
            let words = args.get("answer").and_then(Value::as_str);
            let built = args.get("built").and_then(Value::as_bool).unwrap_or(false);
            let approve = args.get("approve").and_then(Value::as_bool).unwrap_or(false);
            let option = args
                .get("option")
                .and_then(Value::as_i64)
                .map(usize::try_from)
                .transpose()
                .context("options are numbered from 1")?;
            let (crate::db::Resolved { kind, body, .. }, answer) = crate::commands::note::settle(db, id, words, option, approve, built)?;
            let first_line = body.lines().next().unwrap_or(&body);
            Ok(match (kind.as_str(), answer) {
                ("question", _) if approve => format!("Approved [{id}]: {first_line}\nIts themes may go into code."),
                ("question", Some(_)) => format!("Answered [{id}]: {first_line}\nThe answer is recorded as a decision."),
                ("question", None) => format!("Closed question [{id}]: {first_line}"),
                ("blocker", _) => format!("Cleared [{id}]: {first_line}"),
                (_, Some(_)) if built => format!("Built [{id}]: {first_line}\nWhat was built is recorded as a change."),
                _ if built => format!("Built [{id}]: {first_line}"),
                _ => format!("Sorted [{id}]: {first_line}"),
            })
        }
        "set_task_status" => {
            let project = project(db)?;
            let Some(task) = args.get("task").and_then(Value::as_i64) else {
                bail!("this tool needs a `task` id; `plan` lists them");
            };
            let Some(status) = args.get("status").and_then(Value::as_str) else {
                bail!("this tool needs a `status`: one of {}", crate::db::TASK_STATUSES.join(", "));
            };
            let (title, was) = db.set_task_status(project.id, task, status)?;
            Ok(match was == status {
                true => format!("Task {task} was already {status}: {title}"),
                false => format!("Task {task} is now {status} (was {was}): {title}"),
            })
        }
        "doc_show" => {
            let project = project(db)?;
            let Some(slug) = args.get("slug").and_then(Value::as_str) else {
                let docs = db.documents(project.id, None)?;
                let pieces = prose::pieces(db, &project)?;
                if docs.is_empty() && pieces.is_empty() {
                    return Ok(format!("{} has no documents yet.", project.name));
                }
                let mut out = String::new();
                // The day beside each: a text that states a rule is read
                // differently when nobody has touched it for a year.
                let changed = |at: Option<&str>| match at {
                    Some(at) => format!("changed {}", crate::db::day_of(at)),
                    None => "day of the last change unknown".to_string(),
                };
                for d in &docs {
                    out.push_str(&format!("{} ({}) - {}; {}\n", d.slug, d.kind, d.title, changed(Some(&d.updated_at))));
                }
                for p in &pieces {
                    out.push_str(&format!(
                        "{} ({}, {} bytes); {}\n",
                        p.address,
                        prose::KIND,
                        p.text.len(),
                        changed(p.updated_at.as_deref())
                    ));
                }
                return Ok(out);
            };
            let words: Vec<String> = args.get("about").and_then(Value::as_str).into_iter().map(str::to_string).collect();
            let narrowed = |text: String| match crate::commands::doc::narrowed(text, &words) {
                said if said.is_empty() && !words.is_empty() => {
                    bail!(
                        "'{slug}' of {} says nothing of '{}'; without `about` it is read whole",
                        project.name,
                        words.concat()
                    )
                }
                said => Ok(said),
            };
            if prose::is_address(&project, slug) && db.document(project.id, slug)?.is_none() {
                let piece = prose::find(db, &project, slug)?;
                return match piece.is_written() {
                    true => narrowed(piece.text),
                    false => Ok(format!(
                        "{} has no prose in {} yet; `doc_write` there writes its opening",
                        project.name, piece.file
                    )),
                };
            }
            let Some(doc) = db.document(project.id, slug)? else {
                let known = db.documents(project.id, None)?;
                let known: Vec<&str> = known.iter().map(|d| d.slug.as_str()).collect();
                match crate::nearest::did_you_mean(slug, &known).as_str() {
                    "" => bail!("{} has no document at '{slug}'; it has {}", project.name, known.join(", ")),
                    meant => bail!("{} has no document at '{slug}'{meant}", project.name),
                }
            };
            narrowed(doc.body)
        }
        "doc_write" => {
            let project = project(db)?;
            let Some(slug) = args.get("slug").and_then(Value::as_str) else {
                bail!("this tool needs a `slug`; `doc_show` lists them");
            };
            let Some(body) = args.get("body").and_then(Value::as_str) else {
                bail!("this tool needs a `body`: the whole text of the document");
            };
            if body.trim().is_empty() {
                bail!("the body is empty; a document is removed with `rigger doc remove`, not by emptying it");
            }
            let existing = db.document(project.id, slug)?;
            // The prose of the hub's own files, which no document is made
            // for: an address that finds nothing there is a mistake.
            if existing.is_none() && prose::is_address(&project, slug) {
                let piece = prose::find(db, &project, slug)?;
                if !piece.is_written() {
                    project.ensure_working()?;
                }
                let written = prose::write(db, &project, &piece, body)?;
                if !written.changed {
                    return Ok(format!("{} already said that", piece.address));
                }
                let wrote: Vec<String> = written
                    .pieces
                    .iter()
                    .map(|p| format!("{} ({}, {} bytes)", p.address, prose::KIND, p.text.len()))
                    .collect();
                return Ok(format!("Wrote {}", wrote.join(", ")));
            }
            // A retired project's texts can be corrected, but it takes no
            // new ones.
            if existing.is_none() {
                project.ensure_working()?;
            }
            // A rewrite keeps what it was not told to change, so an
            // assistant correcting a vision cannot silently retitle it or
            // turn it into a research note.
            let kind = args
                .get("kind")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| existing.as_ref().map(|d| d.kind.clone()))
                .unwrap_or_else(|| "other".to_string());
            let title = args
                .get("title")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| existing.as_ref().map(|d| d.title.clone()))
                .unwrap_or_else(|| slug.to_string());
            crate::doc::check_kind(&kind)?;
            let written = db.write_document(
                project.id,
                &NewText {
                    kind: &kind,
                    slug,
                    title: &title,
                    body,
                    source: None,
                    by: Writer::Assistant,
                },
            )?;
            Ok(match existing {
                Some(_) => format!("Rewrote {} ({}), {} bytes", written.slug, written.kind, written.body.len()),
                None => format!("Wrote {} ({}), {} bytes", written.slug, written.kind, written.body.len()),
            })
        }
        "snooze_task" => {
            let project = project(db)?;
            let Some(task) = args.get("task").and_then(Value::as_i64) else {
                bail!("this tool needs a `task` id; `plan` lists them");
            };
            let today = crate::db::today();
            let day = match args.get("until").and_then(Value::as_str).map(str::trim).filter(|u| !u.is_empty()) {
                Some(text) => {
                    let day = crate::db::parse_day(text, &today)?;
                    if day <= today {
                        bail!("{day} is not after today; a task sleeps until a day still to come");
                    }
                    Some(day)
                }
                None => None,
            };
            let (title, _, was) = db.set_snooze(project.id, task, day.as_deref())?;
            Ok(match (day, was) {
                (Some(day), _) => format!("Task {task} sleeps until {day}: {title}"),
                (None, Some(was)) => format!("Task {task} is awake (it slept until {was}): {title}"),
                (None, None) => format!("Task {task} was not asleep: {title}"),
            })
        }
        "close_task" => {
            let project = project(db)?;
            let Some(task) = args.get("task").and_then(Value::as_i64) else {
                bail!("this tool needs a `task` id; `plan` lists them");
            };
            let (title, change) = db.close_task(project.id, task)?;
            Ok(match change {
                crate::db::Change::Unchanged => format!("Task {task} was already done: {title}"),
                _ => format!("Closed task {task}: {title}"),
            })
        }
        "theme_mockup" => {
            let themes: Vec<i64> = args
                .get("themes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_i64)
                .collect();
            let word = |key: &str| args.get(key).and_then(Value::as_str).map(str::trim).filter(|w| !w.is_empty());
            Ok(match word("url") {
                Some(url) => {
                    let (themes, question) = db.show_mockup(&themes, url, word("text"))?;
                    format!("{}.", crate::commands::theme::shown_line(&themes, question))
                }
                None => {
                    let themes = db.want_mockup(&themes)?;
                    themes.iter().map(crate::db::Theme::marked).collect::<Vec<_>>().join("\n")
                }
            })
        }
        "close_theme" => {
            let Some(theme) = args.get("theme").and_then(Value::as_i64) else {
                bail!("this tool needs a `theme` id; `plan` lists them");
            };
            let (theme, closed) = db.close_theme(theme)?;
            Ok(crate::commands::theme::closed_line(&theme, &closed))
        }
        "meet_condition" => {
            let Some(id) = args.get("condition").and_then(Value::as_i64) else {
                bail!("this tool needs a `condition` id; `plan` lists them");
            };
            let not = args.get("not").and_then(Value::as_bool).unwrap_or(false);
            let (condition, news) = db.meet_condition(id, !not)?;
            Ok(crate::commands::milestone::met_line(&condition, news))
        }
        "principles" => {
            let principles = db.principles()?;
            if principles.is_empty() {
                return Ok(
                    "No decision names a principle yet. Name one on the next decision that is an instance of something this line already believes.".to_string(),
                );
            }
            let mut out = String::new();
            for (principle, count) in &principles {
                out.push_str(&format!("{principle} ({count})\n"));
            }
            Ok(out)
        }
        "why_principle" => {
            let Some(principle) = args.get("principle").and_then(Value::as_str) else {
                bail!("this tool needs a `principle`; `principles` lists them");
            };
            let events = db.on_principle(principle)?;
            if events.is_empty() {
                let known = db.principles()?.into_iter().map(|(n, _)| n).collect::<Vec<_>>().join(", ");
                // Far likelier a synonym than a new principle: the names
                // are typed by hand, months apart, in two languages.
                bail!("nothing stands on '{principle}'; the record knows {known}");
            }
            let mut out = format!("{principle}\n\n");
            for event in &events {
                let day = crate::db::day_of(&event.at);
                out.push_str(&format!("{day} · {} · {}\n{}\n\n", event.project, event.kind, event.body));
            }
            Ok(out)
        }
        "link" => {
            let side = |key: &str| -> Result<(String, Option<String>)> {
                let Some(text) = args.get(key).and_then(Value::as_str) else {
                    bail!("this tool needs `{key}`: a project, or `project@version`");
                };
                let (project, version) = crate::commands::link::link_side(text);
                Ok((project.to_string(), version.map(str::to_string)))
            };
            let (from_name, from_version) = side("from")?;
            let (to_name, to_version) = side("to")?;
            let kind = match args.get("kind").and_then(Value::as_str) {
                Some(text) => {
                    crate::link::Kind::parse(text).ok_or_else(|| anyhow::anyhow!("a link is a pair, a consumer or a donor; '{text}' is none of them"))?
                }
                None => crate::link::Kind::Pair,
            };
            let from = db.project_named(&from_name)?;
            let to = db.project_named(&to_name)?;
            from.ensure_working()?;
            to.ensure_working()?;
            if from.id == to.id {
                bail!("a link joins two projects; {} is one", from.name);
            }
            let note = args.get("note").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty());
            let typed: Vec<String> = args
                .get("reads")
                .and_then(Value::as_array)
                .map(|all| all.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            let areas = crate::commands::link::link_areas(&typed)?;
            let waits = args.get("waits").and_then(Value::as_bool).unwrap_or(false);
            let said = !areas.is_empty() || waits;
            if said {
                crate::commands::link::check_reading(kind, (&from_name, from_version.as_deref()), (&to_name, to_version.as_deref()), waits)?;
            }
            let (id, change, anchored) = db.add_link(&crate::db::NewLink {
                kind,
                from_project: from.id,
                from_version: from_version.as_deref(),
                to_project: to.id,
                to_version: to_version.as_deref(),
                note,
            })?;
            let reading = if said { Some(db.set_link_reads(id, &areas, waits)?) } else { None };
            let arrow = if kind.symmetric() { "<->" } else { "->" };
            let side = |name: &str, version: Option<&String>| match version {
                Some(v) => format!("{name} {v}"),
                None => name.to_string(),
            };
            let both = format!(
                "{} {arrow} {} ({kind})",
                side(&from_name, anchored.from.as_ref()),
                side(&to_name, anchored.to.as_ref())
            );
            let links = db.links_of(from.id)?;
            let alike = links.iter().find(|l| l.id == id).map(|l| crate::link::alike(&links, l)).unwrap_or_default();
            let mut head = match change {
                crate::db::Change::Added => format!("[{id}] {both}"),
                _ => format!("[{id}] already recorded: {both}"),
            };
            if let Some(reading) = &reading {
                head.push_str(&format!("\n  {}", crate::commands::link::reading_line(reading)));
            }
            Ok(format!("{head}\n{}", crate::commands::link::render_alike(&alike)).trim_end().to_string())
        }
        "links" => {
            let project = project(db)?;
            let links = db.links_of(project.id)?;
            let asked = db.asked_wishes(project.id)?;
            let uses: Vec<crate::queue::Use> = crate::queue::uses(db)?
                .into_iter()
                .filter(|u| u.consumer == project.name || u.supplier == project.name)
                .collect();
            if links.is_empty() && asked.is_empty() && uses.is_empty() {
                return Ok(format!("{} is tied to nothing in the record.", project.name));
            }
            let mut out = String::new();
            for found in &links {
                out.push_str(&crate::commands::link::render_link(found));
                out.push('\n');
            }
            for item in &uses {
                out.push_str(&crate::queue::use_line(item));
                out.push('\n');
            }
            for wish in &asked {
                let first = wish.body.lines().next().unwrap_or("").trim();
                out.push_str(&format!("[{}] asks     {} — {}\n", wish.id, wish.asked_by, first));
            }
            Ok(out)
        }
        _ => {
            let kind = match name {
                "record_decision" => "decision",
                "record_finding" => "finding",
                "record_pitfall" => "pitfall",
                "record_change" => "change",
                "set_next_step" => "next",
                "ask_owner" => "question",
                "wish" => "wish",
                "record_state" => "state",
                "record_plan" => "plan",
                other => bail!("rigger serves no tool named `{other}`"),
            };
            let text = text()?;
            // A principle belongs to a decision and an asker to a wish;
            // both are read before the event is written so that a name
            // that does not resolve refuses the whole call rather than
            // leaving the event recorded and the tie silently missing.
            let principle = match kind {
                "decision" => args.get("principle").and_then(Value::as_str).map(str::trim).filter(|p| !p.is_empty()),
                _ => None,
            };
            let on_principle = principle.map(|principle| format!(", on the principle '{principle}'")).unwrap_or_default();
            if let Some(task) = on_task(db)? {
                // An id is one digit away from another project's, and the
                // project said beside it is what gives that away.
                if !task.is_card
                    && let Some(name) = args.get("project").and_then(Value::as_str)
                    && name != task.project.name
                {
                    bail!("{} is a line of {}'s plan, not of {name}'s", task.name, task.project.name);
                }
                let (_, said) = write_about(db, &task, kind, text)?;
                if let (Some(principle), Some(id)) = (principle, db.event_id_by_body(task.project.id, Some(task.id), kind, text)?) {
                    db.name_principle(id, principle)?;
                }
                return Ok(format!("{said}{on_principle}."));
            }
            if args.get("project").is_none() && (kind == "next" || kind == "plan" || REASONS.contains(&kind)) {
                bail!("this tool needs a `project`, or a `task` it is about");
            }
            let project = working(db)?;
            if kind == "state" {
                db.add_state_line(project.id, &crate::db::today(), text)?;
                return Ok(format!("Added a state line for {}; `rigger export` writes it into the README.", project.name));
            }
            let asker = match kind {
                "wish" => match args.get("from").and_then(Value::as_str).map(str::trim).filter(|f| !f.is_empty()) {
                    Some(name) => {
                        let asker = db.project_named(name)?;
                        asker.ensure_working()?;
                        Some(asker)
                    }
                    None => None,
                },
                _ => None,
            };
            if let Some(asker) = &asker
                && asker.id == project.id
            {
                bail!("{} cannot be the neighbour asking itself for something", asker.name);
            }
            if kind == "question" {
                return ask_owner(db, &project, text, args);
            }
            db.record_event(project.id, kind, text, &crate::db::now(), "assistant")?;
            if let Some(id) = db.event_id_by_body(project.id, None, kind, text)? {
                if let Some(principle) = principle {
                    db.name_principle(id, principle)?;
                }
                if let Some(asker) = &asker {
                    db.name_asker(id, asker.id)?;
                    if args.get("waits").and_then(Value::as_bool).unwrap_or(false) {
                        db.mark_waiting(id)?;
                    }
                }
            }
            Ok(match (kind, &asker) {
                ("next", _) => format!("The next session for {} starts from this line.", project.name),
                ("wish", Some(asker)) => format!("Recorded a wish for {} from {}.", project.name, asker.name),
                ("wish", None) => format!("Recorded a wish for {}.", project.name),
                _ => format!("Recorded a {kind} for {}{on_principle}.", project.name),
            })
        }
    }
}

/// Asks the owner a question, with the parts of it a tool was given.
fn ask_owner(db: &Db, project: &Project, text: &str, args: &serde_json::Map<String, Value>) -> Result<String> {
    let word = |key: &str| args.get(key).and_then(Value::as_str).map(str::trim).filter(|w| !w.is_empty());
    let lines = |key: &str| -> Vec<String> {
        let given = args.get(key).and_then(Value::as_array);
        given.into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
    };
    // Read before the question is written: a word that is no kind, or a day
    // that is not a day, refuses the whole call.
    let kind = match word("kind") {
        Some(word) => Some(crate::db::AskKind::parse(word).with_context(|| format!("'{word}' is no kind of question: decide, look, give or check"))?),
        None => None,
    };
    let due = word("due").map(|day| crate::db::parse_day(day, &crate::db::today())).transpose()?;
    let shape = crate::db::Asking {
        kind,
        options: &lines("options"),
        advice: word("advice"),
        opens: &lines("opens"),
        due: due.as_deref(),
    };
    let (id, _) = db.ask(project.id, text, &shape, "assistant")?;
    let due = due.map(|day| format!(", due {day}")).unwrap_or_default();
    Ok(format!("Asked the owner [{id}]; it waits in {}'s packet until they answer{due}.", project.name))
}

/// The stage and its tasks, with the ids `close_task` takes.
fn render_plan(db: &Db, project: &Project) -> Result<String> {
    let plan = db.plan_now(project.id)?;
    let assembled: Vec<crate::context::Assembled> = plan.assembled.into_iter().map(Into::into).collect();
    let mut out = String::new();
    match &plan.current {
        Some(stage) => out.push_str(&render_stage(&project.name, stage)),
        None => out.push_str(&format!("{}: no stage is planned.\n", project.name)),
    }
    if let Some(alpha) = &plan.alpha {
        out.push_str(&format!("\nBeside it, the alpha: {}", render_stage(&project.name, alpha)));
    }
    if !assembled.is_empty() {
        out.push_str(&format!("\n{}", crate::context::assembled_line(&assembled)));
    }
    Ok(out)
}

/// One stage with the ids of all that is open in it.
fn render_stage(project: &str, stage: &crate::db::CurrentStage) -> String {
    let mut out = format!("{project} · {}\n", crate::context::named(&stage.version, stage.title.as_deref()));
    if let Some(milestone) = &stage.milestone {
        for condition in milestone.conditions.iter().filter(|c| c.met_at.is_none()) {
            out.push_str(&format!("Not met yet: {} [condition {}]\n", condition.text, condition.id));
        }
    }
    if stage.tasks.is_empty() && stage.asleep.is_empty() {
        out.push_str("Every task of this stage is done.\n");
    }
    // The plan names the sleeping tasks with their ids, where the packet
    // only counts them: this is where the id to wake one comes from.
    let mut tasks: Vec<&crate::db::Task> = stage.tasks.iter().chain(&stage.asleep).collect();
    // A sleeping line stands with the theme it belongs to.
    let first_of = |task: &crate::db::Task| task.theme.as_ref().and_then(|own| tasks.iter().position(|t| t.theme.as_ref() == Some(own)));
    let places: Vec<usize> = tasks.iter().enumerate().map(|(at, t)| first_of(t).unwrap_or(at)).collect();
    let mut placed: Vec<(usize, &crate::db::Task)> = places.into_iter().zip(tasks.iter().copied()).collect();
    placed.sort_by_key(|(place, _)| *place);
    tasks = placed.into_iter().map(|(_, task)| task).collect();
    for (theme, tasks) in crate::db::by_theme(tasks) {
        if let Some(theme) = theme {
            let mark = theme.mockup_mark().map(|mark| format!(" ({mark})")).unwrap_or_default();
            out.push_str(&format!("- {} [theme {}]{mark}\n", theme.title, theme.id));
        }
        let indent = if theme.is_some() { "  " } else { "" };
        for task in tasks {
            let mut marks = Vec::new();
            if task.status != "new" {
                marks.push(task.status.clone());
            }
            if let Some(day) = &task.snoozed_until {
                marks.push(format!("asleep until {day}"));
            }
            if task.woke.is_some() {
                marks.push(crate::context::BACK.to_string());
            }
            let marks = match marks.is_empty() {
                true => String::new(),
                false => format!(" ({})", marks.join(", ")),
            };
            out.push_str(&format!("{indent}- [{}] {}{marks}\n", task.id, task.title));
        }
    }
    for line in crate::context::put_down_lines(&[], &stage.set_aside) {
        out.push_str(&format!("({line})\n"));
    }
    out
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stage_lists_every_tool_the_plan_promised() {
        let names: Vec<String> = tools().iter().map(|tool| tool.name().to_string()).collect();
        for promised in [
            "context",
            "queue",
            "set_priority",
            "move_first",
            "raise_idea",
            "tail_done",
            "refactor_done",
            "event",
            "plan",
            "record_decision",
            "record_finding",
            "record_pitfall",
            "record_blocker",
            "record_change",
            "record_state",
            "record_plan",
            "task_find",
            "task_context",
            "set_next_step",
            "ask_owner",
            "wish",
            "resolve",
            "close_task",
            "set_task_status",
            "snooze_task",
            "principles",
            "why_principle",
            "link",
            "links",
            "record_shipped",
        ] {
            assert!(names.contains(&promised.to_string()), "{promised} is missing from {names:?}");
        }
    }

    /// A tool whose schema is wrong is called wrong, and the model has no way
    /// to find out why: the schema is the only documentation it gets.
    #[test]
    fn every_tool_declares_the_shape_of_its_arguments() {
        assert_eq!(server().faults(), Vec::<String>::new());
    }

    #[test]
    fn close_task_takes_an_id_because_a_title_is_not_a_name() {
        let close = tools().into_iter().find(|tool| tool.name() == "close_task").unwrap();
        let mut args = json!({ "project": "sample", "task": "draw a chart" }).as_object().unwrap().clone();
        assert_eq!(close.check(&mut args).unwrap_err(), "`task` is a whole number; got \"draw a chart\"");
    }

    /// What decides whether the sitting is taken is that the client is at
    /// work, and one whose call was refused is.
    #[test]
    fn a_call_that_is_refused_is_still_the_client_asking() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::create(&dir.path().join("rigger.db")).unwrap();
        let call = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "context", "arguments": { "projct": "x" } } });
        let answer = server().session().answer(&mut &db, &call).unwrap();
        assert_eq!(answer["result"]["isError"], true, "{answer}");
        assert!(asked_since(ASKED.load(Ordering::Relaxed), "2026-11-22T10:00:00Z"));
    }

    #[test]
    fn an_empty_record_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::create(&dir.path().join("rigger.db")).unwrap();
        db.add_project("sample", "/tmp/sample", None, crate::db::Kind::Repo).unwrap();
        let mut args = Map::new();
        args.insert("project".into(), json!("sample"));
        args.insert("text".into(), json!("   "));
        let err = run_tool(&db, "record_finding", &args).unwrap_err().to_string();
        assert!(err.contains("empty"), "{err}");
    }

    #[test]
    fn a_resource_uri_names_a_project() {
        assert_eq!(parse_uri("rigger://sample/context"), Some("sample"));
        assert_eq!(parse_uri("rigger:///context"), None);
        assert_eq!(parse_uri("https://example.com/context"), None);
        assert_eq!(parse_uri("rigger://sample"), None);
    }

    /// A record with one project, for the attendant to sit at.
    fn sitting_record(dir: &Path) -> (Db, Project) {
        let db = Db::create(&dir.join("rigger.db")).unwrap();
        let project = db
            .add_project("sample", &dir.join("sample").to_string_lossy(), None, crate::db::Kind::Repo)
            .unwrap();
        (db, project)
    }

    /// A sitting opened while the server runs - by `session start` from the
    /// assistant - is held from the second look on, which is what the hook,
    /// the queue and `go` read as an assistant at work. Closed, it is let go
    /// of, and the next one is held in its turn.
    #[test]
    fn a_sitting_nobody_holds_is_held_until_it_closes() {
        let dir = tempfile::tempdir().unwrap();
        let (db, project) = sitting_record(dir.path());
        let mut attendant = Attendant::new(project.clone());
        attendant.look(&db, 0);
        assert_eq!(attendant.holding(), None, "nothing is open");

        let (sitting, _) = db.start_session(project.id, "2026-11-22T10:00:00Z").unwrap();
        attendant.look(&db, 0);
        assert_eq!(attendant.holding(), None, "a sitting seen free once may be a `go` about to lock it");
        assert_eq!(hold::presence(db.path(), sitting.id), hold::Presence::Unknown);
        attendant.look(&db, 0);
        assert_eq!(attendant.holding(), Some(sitting.id));
        assert_eq!(hold::presence(db.path(), sitting.id), hold::Presence::Live);

        db.end_session(sitting.id, "2026-11-22T11:00:00Z").unwrap();
        attendant.look(&db, 0);
        assert_eq!(attendant.holding(), None, "a closed sitting is let go of");
        assert_eq!(hold::presence(db.path(), sitting.id), hold::Presence::Unknown);

        // One opened after that is this conversation's only if it is still
        // being talked to: idle, it stood in the way of whoever opened it.
        let (next, _) = db.start_session(project.id, "2026-11-22T12:00:00Z").unwrap();
        let before = "2026-11-22T11:59:00Z".parse::<jiff::Timestamp>().unwrap().as_second();
        attendant.look(&db, before);
        attendant.look(&db, before);
        assert_eq!(attendant.holding(), None, "an idle conversation took the sitting opened after its own");
        attendant.look(&db, before + 120);
        attendant.look(&db, before + 120);
        assert_eq!(attendant.holding(), Some(next.id));
        // Leaving names the sitting still open, so the holder closes it.
        assert_eq!(attendant.leave(&db), Some(next.id));
        assert_eq!(hold::presence(db.path(), next.id), hold::Presence::Unknown, "left, it is nobody's");
    }

    /// A sitting someone else holds when it is first seen - a `go`, another
    /// assistant in the same tree - is theirs, and stays theirs after they
    /// let go: closing it is their business, and taking it then would keep
    /// it open past the end that holder came to make.
    #[test]
    fn a_sitting_held_by_another_is_never_taken() {
        let dir = tempfile::tempdir().unwrap();
        let (db, project) = sitting_record(dir.path());
        let (sitting, _) = db.start_session(project.id, "2026-11-22T10:00:00Z").unwrap();
        let theirs = hold::take(db.path(), sitting.id, hold::Holder::Go).unwrap();

        let mut attendant = Attendant::new(project);
        attendant.look(&db, 0);
        attendant.look(&db, 0);
        assert_eq!(attendant.holding(), None);
        drop(theirs);
        attendant.look(&db, 0);
        attendant.look(&db, 0);
        assert_eq!(attendant.holding(), None, "a sitting first seen held was taken once its holder let go");
        assert_eq!(attendant.leave(&db), None, "nothing held, nothing to close");
    }

    /// A sitting left by a holder that died - a `go` killed, a server whose
    /// client never said goodbye - is free, and this assistant is the one in
    /// the tree now: it is taken over, as `go` takes such a sitting over.
    #[test]
    fn a_sitting_whose_holder_died_is_taken_over() {
        let dir = tempfile::tempdir().unwrap();
        let (db, project) = sitting_record(dir.path());
        let (sitting, _) = db.start_session(project.id, "2026-11-22T10:00:00Z").unwrap();
        // What a killed holder leaves behind: its file, and no lock on it,
        // because the operating system let go of the lock with the process.
        let sittings = dir.path().join("sittings");
        std::fs::create_dir_all(&sittings).unwrap();
        std::fs::write(sittings.join(format!("{}.lock", sitting.id)), "").unwrap();
        assert_eq!(hold::presence(db.path(), sitting.id), hold::Presence::Gone);

        let mut attendant = Attendant::new(project);
        attendant.look(&db, 0);
        attendant.look(&db, 0);
        assert_eq!(attendant.holding(), Some(sitting.id));
        assert_eq!(hold::presence(db.path(), sitting.id), hold::Presence::Live);

        // Closed by someone else - the assistant's own `session end` - it is
        // not this one's to close again.
        db.end_session(sitting.id, "2026-11-22T11:00:00Z").unwrap();
        assert_eq!(attendant.leave(&db), None);
    }
}
