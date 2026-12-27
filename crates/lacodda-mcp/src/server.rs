//! The server: the protocol, spoken for a product that brings its tools.

use std::any::Any;
use std::fmt::Display;
use std::io::{self, BufRead, IsTerminal, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::rc::Rc;

use serde_json::{Map, Value, json};

use crate::stdout::Protocol;
use crate::tool::{Answer, Call, Client, Tool};

/// The revisions of MCP the server speaks, newest first.
///
/// The first is of the kind where every request says which revision it is
/// written in; the rest open with an `initialize` that settles it for the
/// connection. Clients of both kinds are answered, each in its own way.
pub const PROTOCOL_VERSIONS: [&str; 5] = ["2026-07-28", "2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// How many of [`PROTOCOL_VERSIONS`], from the first, are said per request.
const PER_REQUEST: usize = 1;

/// The revisions that have batches: 2025-03-26 asks a server to take them, the
/// one before it leaves JSON-RPC as it is, and 2025-06-18 took them out.
const WITH_BATCHES: [&str; 2] = ["2025-03-26", "2024-11-05"];

const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const INTERNAL_ERROR: i64 = -32603;
const UNSUPPORTED_VERSION: i64 = -32022;

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CLIENT_KEY: &str = "io.modelcontextprotocol/clientInfo";
const CAPABILITIES_KEY: &str = "io.modelcontextprotocol/clientCapabilities";
const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";

/// How long a client may keep what cannot change while the server runs, such
/// as the list of tools: five minutes, in milliseconds.
const FIXED_FOR: u64 = 300_000;

/// A failure of the request itself rather than of what it asked for: an
/// unknown prompt, a resource that is not there.
///
/// It goes to the client, and the model may never see it. A tool that fails
/// is not one of these - it answers with its reason.
#[derive(Debug, Clone, PartialEq)]
pub struct ProtocolError {
    code: i64,
    message: String,
    data: Option<Value>,
}

impl ProtocolError {
    fn new(code: i64, message: impl Into<String>) -> ProtocolError {
        ProtocolError {
            code,
            message: message.into(),
            data: None,
        }
    }

    /// What was asked for is not there, or was asked for in the wrong way.
    pub fn invalid_params(message: impl Into<String>) -> ProtocolError {
        ProtocolError::new(INVALID_PARAMS, message)
    }

    /// The request was right and could not be answered.
    pub fn internal(message: impl Into<String>) -> ProtocolError {
        ProtocolError::new(INTERNAL_ERROR, message)
    }

    /// The whole message. An error about a message whose id could not be read
    /// has no id: MCP leaves the member out where JSON-RPC writes `null`, and
    /// the reference client takes the first and rejects the second.
    fn message(self, id: Option<Value>) -> Value {
        let mut error = json!({ "code": self.code, "message": self.message });
        if let Some(data) = self.data {
            error["data"] = data;
        }
        let mut message = json!({ "jsonrpc": "2.0", "error": error });
        if let Some(id) = id {
            message["id"] = id;
        }
        message
    }
}

/// A future a product's runtime is asked to wait for: see
/// [`Server::block_on`].
pub type Waiting<'a> = Pin<Box<dyn Future<Output = ()> + 'a>>;

type Wait = Box<dyn for<'a> Fn(Waiting<'a>)>;
type Told = Box<dyn Fn(&str)>;
type Run<S> = Box<dyn Fn(&mut S, &Call<'_>, Option<&Wait>) -> Result<Answer, String>>;
type Serve<S> = Box<dyn Fn(&mut S, &Value) -> Result<Value, ProtocolError>>;

/// A tool, what runs it, and whether that has to be waited for.
struct Served<S> {
    tool: Tool,
    run: Run<S>,
    is_async: bool,
}

/// One kind of thing beside tools that a server may offer: a list, and one of
/// them read.
struct Offered<S> {
    list: Serve<S>,
    read: Serve<S>,
}

/// An MCP server: a name, a list of tools, and whatever `S` they work on - a
/// database, a set of open files, nothing at all.
pub struct Server<S> {
    name: String,
    version: String,
    instructions: Option<String>,
    hint: Option<String>,
    tools: Vec<Served<S>>,
    prompts: Option<Offered<S>>,
    resources: Option<Offered<S>>,
    wait: Option<Wait>,
    log: Option<Told>,
    called: Option<Told>,
}

impl<S> Server<S> {
    /// A server by the name and the version of the program that is one.
    pub fn new(name: impl Into<String>, version: impl Into<String>) -> Server<S> {
        Server {
            name: name.into(),
            version: version.into(),
            instructions: None,
            hint: None,
            tools: Vec::new(),
            prompts: None,
            resources: None,
            wait: None,
            log: None,
            called: None,
        }
    }

    /// What a model is told of the server as a whole: what it holds, which
    /// tool to start with, what is not its to do.
    pub fn instructions(mut self, instructions: impl Into<String>) -> Server<S> {
        self.instructions = Some(instructions.into());
        self
    }

    /// The line for a person who typed the command to see what it does: how
    /// to give the server to an assistant. It goes to the log, and only when
    /// a terminal is at the other end.
    pub fn hint(mut self, hint: impl Into<String>) -> Server<S> {
        self.hint = Some(hint.into());
        self
    }

    /// A tool, and what answers a call of it. Tools are listed in the order
    /// they are put on the server.
    ///
    /// An error, or a panic, answers that one call with its reason, and the
    /// next call is served.
    pub fn tool<A, E>(mut self, tool: Tool, run: impl Fn(&mut S, &Call<'_>) -> Result<A, E> + 'static) -> Server<S>
    where
        A: Into<Answer>,
        E: Display,
    {
        let run: Run<S> = Box::new(move |state, call, _| answered(run(state, call)));
        self.tools.push(Served { tool, run, is_async: false });
        self
    }

    /// A tool whose answer has to be awaited. The server serves one call at a
    /// time either way; [`block_on`](Server::block_on) says how it waits.
    pub fn tool_async<A, E>(mut self, tool: Tool, run: impl AsyncFn(&mut S, &Call<'_>) -> Result<A, E> + 'static) -> Server<S>
    where
        A: Into<Answer>,
        E: Display,
    {
        let run: Run<S> = Box::new(move |state, call, wait| {
            let wait = wait.ok_or("the tool is asynchronous, and the server was never told how to wait for one")?;
            let mut outcome = None;
            wait(Box::pin(async { outcome = Some(run(state, call).await) }));
            answered(outcome.ok_or("the runtime stopped before the tool was done")?)
        });
        self.tools.push(Served { tool, run, is_async: true });
        self
    }

    /// Several tools with one function that answers for them all, by the
    /// [`name`](Call::name) that was called.
    pub fn tools<A, E>(self, tools: impl IntoIterator<Item = Tool>, run: impl Fn(&mut S, &Call<'_>) -> Result<A, E> + 'static) -> Server<S>
    where
        A: Into<Answer>,
        E: Display,
    {
        let run = Rc::new(run);
        tools.into_iter().fold(self, |server, tool| {
            let run = Rc::clone(&run);
            server.tool(tool, move |state, call| run(state, call))
        })
    }

    /// [`tools`](Server::tools) whose one function has to be awaited.
    pub fn tools_async<A, E>(self, tools: impl IntoIterator<Item = Tool>, run: impl AsyncFn(&mut S, &Call<'_>) -> Result<A, E> + 'static) -> Server<S>
    where
        A: Into<Answer>,
        E: Display,
    {
        let run = Rc::new(run);
        tools.into_iter().fold(self, |server, tool| {
            let run = Rc::clone(&run);
            server.tool_async(tool, async move |state, call| (*run)(state, call).await)
        })
    }

    /// How to wait for an asynchronous tool: the product's own runtime, asked
    /// to run one future to its end on this thread.
    ///
    /// The crate has no executor of its own, because one that merely polls
    /// works in every test and hangs in a long session: inside a tokio
    /// runtime a task that never goes back to the scheduler runs out of its
    /// budget, and from then on nothing it waits for is ever ready.
    pub fn block_on(mut self, wait: impl for<'a> Fn(Waiting<'a>) + 'static) -> Server<S> {
        self.wait = Some(Box::new(wait));
        self
    }

    /// Prompts: `list` answers `prompts/list` and `get` answers `prompts/get`,
    /// each given the params of the request and answering with its result as
    /// the specification writes it. Without this the server has no prompts,
    /// and says so.
    pub fn prompts(
        mut self,
        list: impl Fn(&mut S, &Value) -> Result<Value, ProtocolError> + 'static,
        get: impl Fn(&mut S, &Value) -> Result<Value, ProtocolError> + 'static,
    ) -> Server<S> {
        self.prompts = Some(Offered {
            list: Box::new(list),
            read: Box::new(get),
        });
        self
    }

    /// Resources: `list` answers `resources/list` and `read` answers
    /// `resources/read`, in the way of [`prompts`](Server::prompts).
    pub fn resources(
        mut self,
        list: impl Fn(&mut S, &Value) -> Result<Value, ProtocolError> + 'static,
        read: impl Fn(&mut S, &Value) -> Result<Value, ProtocolError> + 'static,
    ) -> Server<S> {
        self.resources = Some(Offered {
            list: Box::new(list),
            read: Box::new(read),
        });
        self
    }

    /// Where the server writes what it has to say to a person: standard error,
    /// unless a program that keeps a log of its own gives it.
    pub fn log(mut self, log: impl Fn(&str) + 'static) -> Server<S> {
        self.log = Some(Box::new(log));
        self
    }

    /// Told the name of every tool a client calls, before anything about the
    /// call is checked: for a program that watches whether its client is at
    /// work. A call that is refused is a client at work too, and the tool
    /// never hears of it.
    pub fn on_call(mut self, called: impl Fn(&str) + 'static) -> Server<S> {
        self.called = Some(Box::new(called));
        self
    }

    /// What is wrong with the tools as they are declared, each in a sentence:
    /// two of one name, a description too short to act on, an argument
    /// required and not described, a schema that promises what nothing checks,
    /// an asynchronous tool with nothing to wait for it.
    ///
    /// A schema is all a model knows of a tool, and a wrong one shows up only
    /// as calls that go wrong. Assert in a test that this is empty.
    pub fn faults(&self) -> Vec<String> {
        let mut faults = Vec::new();
        for (at, served) in self.tools.iter().enumerate() {
            let name = served.tool.name();
            faults.extend(served.tool.faults());
            if self.tools[..at].iter().any(|before| before.tool.name() == name) {
                faults.push(format!("two tools are named `{name}`, and only the first is ever called"));
            }
            if served.is_async && self.wait.is_none() {
                faults.push(format!("`{name}` is asynchronous, and the server has no `block_on`"));
            }
        }
        faults
    }

    /// Serves on standard input and output until the client goes away, which
    /// is how a session ends and not an error.
    ///
    /// Until it returns, standard output belongs to the protocol: what the
    /// program prints meanwhile goes to standard error.
    pub fn serve(&self, state: &mut S) -> io::Result<()> {
        // Taken a line at a time and never held: a tool that asks a question
        // on standard input would otherwise wait for itself.
        let read = |line: &mut Vec<u8>| io::stdin().lock().read_until(b'\n', line);
        if io::stdin().is_terminal() {
            let speaks = "speaks MCP on standard input and output, for a coding assistant to start; Ctrl+C ends it";
            self.say(self.hint.as_deref().unwrap_or(speaks));
        }
        // To a person's terminal the standard library writes in a way every
        // letter survives; a client is never one.
        match io::stdout().is_terminal() {
            true => self.converse(read, io::stdout(), state),
            false => self.converse(read, Protocol::take()?, state),
        }
    }

    /// Serves on any pair of streams: a socket, or a test's own bytes.
    pub fn serve_on(&self, mut input: impl BufRead, output: impl Write, state: &mut S) -> io::Result<()> {
        self.converse(|line| input.read_until(b'\n', line), output, state)
    }

    fn converse(&self, mut read: impl FnMut(&mut Vec<u8>) -> io::Result<usize>, mut output: impl Write, state: &mut S) -> io::Result<()> {
        let mut session = self.session();
        let mut line = Vec::new();
        loop {
            line.clear();
            let answer = match read(&mut line) {
                Ok(0) => return Ok(()),
                Ok(_) => session.read(state, &line),
                Err(error) if has_gone(&error) => return Ok(()),
                Err(error) => return Err(error),
            };
            let Some(answer) = answer else {
                continue;
            };
            // One write for the line and its end, so that nothing can come
            // between them.
            match output.write_all(format!("{answer}\n").as_bytes()).and_then(|()| output.flush()) {
                Ok(()) => {}
                Err(error) if has_gone(&error) => return Ok(()),
                Err(error) => return Err(error),
            }
        }
    }

    /// One client's conversation, answered message by message: for a test, or
    /// for a product that asks its own server whether it answers.
    pub fn session(&self) -> Session<'_, S> {
        Session {
            server: self,
            version: None,
            client: None,
        }
    }

    fn say(&self, line: &str) {
        match &self.log {
            Some(log) => log(line),
            None => eprintln!("{} mcp: {line}", self.name),
        }
    }

    fn capabilities(&self) -> Value {
        let mut capabilities = json!({ "tools": {} });
        for (kind, offered) in [("prompts", &self.prompts), ("resources", &self.resources)] {
            if offered.is_some() {
                capabilities[kind] = json!({});
            }
        }
        capabilities
    }

    /// What answers a method of the prompts or the resources, where the server
    /// has them, and for how long a client may keep the answer.
    fn offered(&self, method: &str) -> Option<(&Serve<S>, Option<u64>)> {
        match method {
            "prompts/list" => Some((&self.prompts.as_ref()?.list, Some(0))),
            "prompts/get" => Some((&self.prompts.as_ref()?.read, None)),
            "resources/list" => Some((&self.resources.as_ref()?.list, Some(0))),
            "resources/read" => Some((&self.resources.as_ref()?.read, Some(0))),
            _ => None,
        }
    }

    fn info(&self) -> Value {
        json!({ "name": self.name, "version": self.version })
    }
}

/// Whether the other end has closed. Windows has two words for it that the
/// standard library does not always fold into one.
fn has_gone(error: &io::Error) -> bool {
    const ERROR_BROKEN_PIPE: i32 = 109;
    const ERROR_NO_DATA: i32 = 232;
    error.kind() == io::ErrorKind::BrokenPipe || (cfg!(windows) && matches!(error.raw_os_error(), Some(ERROR_BROKEN_PIPE | ERROR_NO_DATA)))
}

/// An answer, or the words of an error. An error that keeps what caused it
/// says the whole chain when asked for the long form.
fn answered<A: Into<Answer>, E: Display>(outcome: Result<A, E>) -> Result<Answer, String> {
    outcome.map(Into::into).map_err(|error| format!("{error:#}"))
}

/// What a panic said.
fn reason(panic: &(dyn Any + Send)) -> &str {
    let text = panic.downcast_ref::<String>().map(String::as_str);
    text.or_else(|| panic.downcast_ref::<&str>().copied()).unwrap_or("no reason given")
}

/// What one client has said of itself, and the answers it gets.
pub struct Session<'a, S> {
    server: &'a Server<S>,
    /// Settled by `initialize`; a client of the newest kind never settles it.
    version: Option<&'static str>,
    client: Option<Client>,
}

/// How a request is to be answered: what its revision wants of a result.
struct Manner {
    /// Every request speaks for itself, and every result says it is whole and
    /// who gave it.
    is_per_request: bool,
    client: Option<Client>,
}

impl<S> Session<'_, S> {
    /// Answers one line of the stream, or nothing where nothing is wanted.
    fn read(&mut self, state: &mut S, line: &[u8]) -> Option<Value> {
        let line = line.trim_ascii();
        if line.is_empty() {
            return None;
        }
        match serde_json::from_slice(line) {
            Ok(message) => self.answer(state, &message),
            Err(error) => {
                // The client is told, and so is whoever reads the log: a line
                // that is not a message is most often a person's or a shell's.
                self.server.say(&format!("a line that is not JSON: {error}"));
                Some(ProtocolError::new(PARSE_ERROR, format!("not JSON: {error}")).message(None))
            }
        }
    }

    /// Answers one message, or `None` where the protocol wants no answer.
    pub fn answer(&mut self, state: &mut S, message: &Value) -> Option<Value> {
        let Value::Array(batch) = message else {
            return self.answer_one(state, message);
        };
        let refused = |why: String| Some(ProtocolError::new(INVALID_REQUEST, why).message(None));
        match self.version {
            Some(version) if WITH_BATCHES.contains(&version) => {}
            Some(version) => return refused(format!("MCP {version} has no batches; send one message a line")),
            None => return refused("a batch before `initialize`; send one message a line".into()),
        }
        if batch.is_empty() {
            return refused("a batch of no messages".into());
        }
        let answers: Vec<Value> = batch.iter().filter_map(|message| self.answer_one(state, message)).collect();
        (!answers.is_empty()).then_some(Value::Array(answers))
    }

    fn answer_one(&mut self, state: &mut S, message: &Value) -> Option<Value> {
        let method = message.get("method").and_then(Value::as_str);
        let id = message.get("id");
        if method.is_some() && id.is_none() {
            // A notification. The specification forbids an answer, and a
            // client that counts messages would never recover from one.
            return None;
        }
        if message.get("method").is_none() && (message.get("result").is_some() || message.get("error").is_some()) {
            self.server.say("an answer to a request that was never made");
            return None;
        }
        let invalid = |why: &str, id| Some(ProtocolError::new(INVALID_REQUEST, why).message(id));
        let Some(id @ (Value::String(_) | Value::Number(_))) = id else {
            return invalid("a request is an object with a `method` and an `id`, a string or a number", None);
        };
        let id = Some(id.clone());
        let Some(method) = method else {
            return invalid("a request needs a `method`", id);
        };
        if message.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
            return invalid("a message says `\"jsonrpc\": \"2.0\"`", id);
        }
        let none = json!({});
        let params = message.get("params").unwrap_or(&none);
        Some(match self.dispatch(state, method, params) {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(error) => error.message(id),
        })
    }

    fn dispatch(&mut self, state: &mut S, method: &str, params: &Value) -> Result<Value, ProtocolError> {
        if !params.is_object() {
            return Err(ProtocolError::invalid_params("`params` is an object"));
        }
        let manner = self.manner(method, params)?;
        let server = self.server;
        // A result, and for how long a client may keep it where it may at all.
        let (mut result, kept) = match (method, manner.is_per_request) {
            ("initialize", false) => (self.initialize(params), None),
            ("ping", false) => (json!({}), None),
            ("server/discover", true) => (self.discover(), Some(FIXED_FOR)),
            ("tools/list", _) => {
                let tools: Vec<Value> = server.tools.iter().map(|served| served.tool.listed()).collect();
                (json!({ "tools": tools }), Some(FIXED_FOR))
            }
            ("tools/call", _) => (self.call(state, params, &manner)?, None),
            _ => {
                let Some((serve, kept)) = server.offered(method) else {
                    return Err(ProtocolError::new(METHOD_NOT_FOUND, format!("{} does not serve `{method}`", server.name)));
                };
                let result = catch_unwind(AssertUnwindSafe(|| serve(state, params))).unwrap_or_else(|panic| {
                    let why = reason(&*panic);
                    Err(ProtocolError::internal(format!("{} failed over `{method}`: {why}", server.name)))
                });
                (result?, kept)
            }
        };
        if manner.is_per_request
            && let Some(result) = result.as_object_mut()
        {
            result.insert("resultType".into(), json!("complete"));
            if let Some(kept) = kept {
                result.insert("ttlMs".into(), json!(kept));
                // It is one person's machine, whatever is on the list.
                result.insert("cacheScope".into(), json!("private"));
            }
            let meta = result.entry("_meta").or_insert_with(|| json!({}));
            if let Some(meta) = meta.as_object_mut() {
                meta.insert(SERVER_KEY.into(), server.info());
            }
        }
        Ok(result)
    }

    /// Reads which kind of client is asking. One that says its revision in the
    /// request is answered by that request alone; any other is answered by
    /// what `initialize` settled, or as if it had.
    fn manner(&self, method: &str, params: &Value) -> Result<Manner, ProtocolError> {
        let meta = |key: &str| params.get("_meta").and_then(|meta| meta.get(key));
        let Some(version) = meta(VERSION_KEY) else {
            // Only a client of the newest kind knows this method.
            if method == "server/discover" {
                return Err(ProtocolError::invalid_params(format!("`{method}` needs `{VERSION_KEY}` in its `_meta`")));
            }
            return Ok(Manner {
                is_per_request: false,
                client: self.client.clone(),
            });
        };
        let supported = &PROTOCOL_VERSIONS[..PER_REQUEST];
        if !version.as_str().is_some_and(|version| supported.contains(&version)) {
            return Err(ProtocolError {
                code: UNSUPPORTED_VERSION,
                message: "Unsupported protocol version".into(),
                data: Some(json!({ "supported": supported, "requested": version })),
            });
        }
        if !meta(CAPABILITIES_KEY).is_some_and(Value::is_object) {
            return Err(ProtocolError::invalid_params(format!("a request needs `{CAPABILITIES_KEY}` in its `_meta`")));
        }
        Ok(Manner {
            is_per_request: true,
            client: Client::read(meta(CLIENT_KEY)),
        })
    }

    /// The handshake. A client that names a revision the server speaks gets
    /// it; any other gets the newest there is a handshake in, and decides
    /// whether it can live with that.
    fn initialize(&mut self, params: &Value) -> Value {
        let known = &PROTOCOL_VERSIONS[PER_REQUEST..];
        let wanted = params.get("protocolVersion").and_then(Value::as_str);
        let version = known.iter().find(|known| Some(**known) == wanted).unwrap_or(&known[0]);
        self.version = Some(version);
        self.client = Client::read(params.get("clientInfo"));
        let mut result = json!({
            "protocolVersion": version,
            "capabilities": self.server.capabilities(),
            "serverInfo": self.server.info(),
        });
        self.instruct(&mut result);
        result
    }

    fn discover(&self) -> Value {
        let mut result = json!({
            "supportedVersions": PROTOCOL_VERSIONS[..PER_REQUEST],
            "capabilities": self.server.capabilities(),
        });
        self.instruct(&mut result);
        result
    }

    fn instruct(&self, result: &mut Value) {
        if let Some(instructions) = &self.server.instructions {
            result["instructions"] = json!(instructions);
        }
    }

    fn call(&self, state: &mut S, params: &Value, manner: &Manner) -> Result<Value, ProtocolError> {
        let name = params.get("name").and_then(Value::as_str);
        let name = name.ok_or_else(|| ProtocolError::invalid_params("a tool call needs a `name`"))?;
        if let Some(called) = &self.server.called {
            called(name);
        }
        let arguments = match params.get("arguments") {
            None | Some(Value::Null) => Map::new(),
            Some(Value::Object(arguments)) => arguments.clone(),
            Some(_) => return Err(ProtocolError::invalid_params("a tool call's `arguments` is an object")),
        };
        // What goes wrong from here on is the model's to read and put right,
        // so it is a result that says it failed. An error of the protocol is
        // reported to the client, and the model never learns why.
        Ok(match self.run(state, name, arguments, manner.client.as_ref()) {
            Ok(answer) => answer.result(manner.is_per_request),
            Err(why) => json!({ "content": [{ "type": "text", "text": why }], "isError": true }),
        })
    }

    fn run(&self, state: &mut S, name: &str, mut arguments: Map<String, Value>, client: Option<&Client>) -> Result<Answer, String> {
        let server = self.server;
        let Some(served) = server.tools.iter().find(|served| served.tool.name() == name) else {
            let known: Vec<&str> = server.tools.iter().map(|served| served.tool.name()).collect();
            return Err(format!("{} serves no tool named `{name}`; it serves {}", server.name, known.join(", ")));
        };
        served.tool.check(&mut arguments)?;
        let call = Call { name, arguments, client };
        // A defect in one tool costs that one call, not every call after it.
        catch_unwind(AssertUnwindSafe(|| (served.run)(state, &call, server.wait.as_ref()))).unwrap_or_else(|panic| {
            Err(format!(
                "{} failed over `{name}`, which is a defect in {} and not in the call: {}",
                server.name,
                server.name,
                reason(&*panic)
            ))
        })
    }
}
