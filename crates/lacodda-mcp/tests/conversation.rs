//! What the server says to each message, without a process around it.

use std::cell::RefCell;
use std::rc::Rc;

use lacodda_mcp::{Answer, PROTOCOL_VERSIONS, ProtocolError, Server, Session, Tool};
use serde_json::{Value, json};

/// A shelf of made-up books: what the tools of these tests work on.
#[derive(Default)]
struct Shelf {
    books: Vec<String>,
}

fn shelf() -> Shelf {
    Shelf {
        books: vec!["Flatland".into(), "Erewhon".into()],
    }
}

fn server() -> Server<Shelf> {
    let limit = json!({ "limit": { "type": "integer", "minimum": 1, "description": "At most this many" } });
    let title = json!({ "title": { "type": "string", "description": "The title on the cover" } });
    Server::new("sample", "1.2.3")
        .instructions("A shelf of books.")
        .tool(
            Tool::reads("books", "The books on the shelf, in the order they were put there.")
                .title("Books")
                .takes(limit, &[]),
            |shelf: &mut Shelf, call| {
                let most = call.count("limit").unwrap_or(usize::MAX);
                let books: Vec<&String> = shelf.books.iter().take(most).collect();
                Answer::document(json!({ "books": books }))
            },
        )
        .tool(
            Tool::reads("titles", "The titles alone, as a list rather than an object."),
            |shelf: &mut Shelf, _| Answer::document(&shelf.books),
        )
        .tool(
            Tool::adds("add_book", "Puts one more book at the end of the shelf.").takes(title.clone(), &["title"]),
            |shelf: &mut Shelf, call| {
                let title = call.text("title").ok_or("a book without a title cannot be found again")?;
                shelf.books.push(title.to_string());
                let by = call.client().map_or("someone", |client| client.name.as_str());
                Ok::<_, &str>(format!("{by} added {title}."))
            },
        )
        .tool(
            Tool::changes("remove_book", "Takes a book off the shelf, by its title.")
                .takes(title, &["title"])
                .reaches_out(),
            |shelf: &mut Shelf, call| {
                let title = call.text("title").unwrap_or_default();
                let at = shelf.books.iter().position(|book| book == title);
                let at = at.unwrap_or_else(|| panic!("no book named {title}"));
                Ok::<_, String>(shelf.books.remove(at))
            },
        )
}

fn ask(session: &mut Session<'_, Shelf>, shelf: &mut Shelf, method: &str, params: Value) -> Value {
    let request = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params });
    let answer = session.answer(shelf, &request).expect("a request is answered");
    assert_eq!(answer["jsonrpc"], "2.0", "{answer}");
    assert_eq!(answer["id"], 7, "{answer}");
    answer
}

fn call(session: &mut Session<'_, Shelf>, shelf: &mut Shelf, name: &str, arguments: Value) -> Value {
    let answer = ask(session, shelf, "tools/call", json!({ "name": name, "arguments": arguments }));
    assert!(answer["error"].is_null(), "a tool answers the model, not the client: {answer}");
    answer["result"].clone()
}

/// What a failed call told the model.
fn failure(result: &Value) -> &str {
    assert_eq!(result["isError"], true, "{result}");
    result["content"][0]["text"].as_str().unwrap()
}

/// What a client of the newest revision says of itself in every request.
fn modern(mut params: Value) -> Value {
    params["_meta"] = json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": { "name": "modern client", "version": "2" },
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    params
}

#[test]
fn the_handshake_settles_on_the_revision_the_client_asked_for() {
    let server = server();
    for version in &PROTOCOL_VERSIONS[1..] {
        let answer = ask(&mut server.session(), &mut shelf(), "initialize", json!({ "protocolVersion": version }));
        assert_eq!(answer["result"]["protocolVersion"], *version);
    }
    // One it does not speak, one said per request rather than here, none at
    // all: the newest there is a handshake in, for the client to judge.
    for asked in [
        json!({ "protocolVersion": "2099-01-01" }),
        json!({ "protocolVersion": "2026-07-28" }),
        json!({}),
    ] {
        let answer = ask(&mut server.session(), &mut shelf(), "initialize", asked);
        assert_eq!(answer["result"]["protocolVersion"], "2025-11-25");
    }
}

#[test]
fn initialize_says_who_answers_and_what_there_is() {
    let answer = ask(&mut server().session(), &mut shelf(), "initialize", json!({}));
    let result = &answer["result"];
    assert_eq!(result["serverInfo"], json!({ "name": "sample", "version": "1.2.3" }));
    assert_eq!(result["instructions"], "A shelf of books.");
    // Nothing is offered that was not given: a client asks for what is here.
    assert_eq!(result["capabilities"], json!({ "tools": {} }));
}

#[test]
fn the_list_says_what_a_tool_takes_and_what_it_does() {
    let answer = ask(&mut server().session(), &mut shelf(), "tools/list", json!({}));
    let tools = answer["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|tool| tool["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["books", "titles", "add_book", "remove_book"]);
    assert_eq!(
        tools[0],
        json!({
            "name": "books",
            "title": "Books",
            "description": "The books on the shelf, in the order they were put there.",
            "inputSchema": {
                "type": "object",
                "properties": { "limit": { "type": "integer", "minimum": 1, "description": "At most this many" } },
                "required": [],
                "additionalProperties": false,
            },
            "annotations": {
                "title": "Books",
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false,
            },
        })
    );
    let hints = |at: usize| ["readOnlyHint", "destructiveHint", "openWorldHint"].map(|hint| tools[at]["annotations"][hint].as_bool().unwrap());
    assert_eq!(hints(2), [false, false, false], "a tool that adds takes nothing away");
    assert_eq!(hints(3), [false, true, true]);
}

#[test]
fn a_document_is_both_text_and_structure() {
    let result = call(&mut server().session(), &mut shelf(), "books", json!({ "limit": 1 }));
    assert_eq!(result["structuredContent"], json!({ "books": ["Flatland"] }));
    let text: Value = serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text, result["structuredContent"]);
    assert!(result["isError"].is_null());
}

/// Before 2026-07-28 structured content had to be an object, and a client of
/// that time refuses the whole answer over a list.
#[test]
fn a_list_is_structure_only_to_a_client_that_takes_one() {
    let server = server();
    let mut session = server.session();
    let old = call(&mut session, &mut shelf(), "titles", json!({}));
    assert_eq!(old["content"][0]["text"], r#"["Flatland","Erewhon"]"#);
    assert!(old["structuredContent"].is_null(), "{old}");
    let new = ask(&mut session, &mut shelf(), "tools/call", modern(json!({ "name": "titles" })));
    assert_eq!(new["result"]["structuredContent"], json!(["Flatland", "Erewhon"]));
}

#[test]
fn arguments_are_refused_before_the_tool_runs() {
    let server = server();
    let (mut session, mut shelf) = (server.session(), shelf());
    let said = call(&mut session, &mut shelf, "add_book", json!({ "titel": "Erewhon Revisited" }));
    assert_eq!(
        failure(&said),
        "`add_book` needs `title`: The title on the cover; `add_book` takes `title`; it does not know `titel`"
    );
    let said = call(&mut session, &mut shelf, "add_book", json!({ "title": 1984 }));
    assert_eq!(failure(&said), "`title` is a string; got 1984");
    let said = call(&mut session, &mut shelf, "books", json!({ "limit": 0 }));
    assert_eq!(failure(&said), "`limit` is a whole number, 1 or more; got 0");
    assert_eq!(shelf.books.len(), 2, "a call that was refused has done something");
}

#[test]
fn a_tool_that_fails_answers_the_model_and_the_session_goes_on() {
    let server = server();
    let (mut session, mut shelf) = (server.session(), shelf());
    let said = call(&mut session, &mut shelf, "add_book", json!({ "title": "  " }));
    assert_eq!(failure(&said), "a book without a title cannot be found again");
    let said = call(&mut session, &mut shelf, "remove_book", json!({ "title": "Utopia" }));
    assert_eq!(
        failure(&said),
        "sample failed over `remove_book`, which is a defect in sample and not in the call: no book named Utopia"
    );
    let said = call(&mut session, &mut shelf, "nothing", json!({}));
    assert_eq!(
        failure(&said),
        "sample serves no tool named `nothing`; it serves books, titles, add_book, remove_book"
    );
    let said = call(&mut session, &mut shelf, "remove_book", json!({ "title": "Erewhon" }));
    assert_eq!(said["content"][0]["text"], "Erewhon");
}

/// The shape a product with many tools already has: a list of them, and one
/// function that looks at the name.
#[test]
fn one_function_may_answer_for_several_tools() {
    let tools = || ["first", "second"].map(|name| Tool::reads(name, "One of two that are answered in one place."));
    let ask = |server: Server<u8>, name: &str| {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name } });
        let mut asked = 0;
        let answer = server.session().answer(&mut asked, &request).unwrap();
        (asked, answer["result"]["content"][0]["text"].as_str().unwrap().to_string())
    };
    let plain = Server::new("sample", "1").tools(tools(), |asked: &mut u8, call| {
        *asked += 1;
        Ok::<_, String>(call.name().to_string())
    });
    assert_eq!(ask(plain, "second"), (1, "second".to_string()));
    let waited = Server::new("sample", "1")
        .tools_async(tools(), async |asked: &mut u8, call| {
            *asked += 1;
            Ok::<_, String>(call.name().to_string())
        })
        .block_on(|tool| tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(tool));
    assert_eq!(ask(waited, "first"), (1, "first".to_string()));
}

#[test]
fn a_program_hears_of_every_call_even_one_that_is_refused() {
    let called = Rc::new(RefCell::new(Vec::new()));
    let heard = Rc::clone(&called);
    let server = server().on_call(move |name| heard.borrow_mut().push(name.to_string()));
    let mut session = server.session();
    call(&mut session, &mut shelf(), "books", json!({}));
    failure(&call(&mut session, &mut shelf(), "books", json!({ "limt": 1 })));
    failure(&call(&mut session, &mut shelf(), "nothing", json!({})));
    ask(&mut session, &mut shelf(), "tools/list", json!({}));
    assert_eq!(called.take(), ["books", "books", "nothing"]);
}

/// An error that keeps its cause tells the model both.
#[test]
fn the_whole_chain_of_an_error_is_said() {
    struct Failed;
    impl std::fmt::Display for Failed {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(if f.alternate() { "cannot read: no such file" } else { "cannot read" })
        }
    }
    let server = Server::new("sample", "1").tool(Tool::reads("one", "A tool that never has an answer."), |(), _| Err::<Answer, _>(Failed));
    let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "one" } });
    let answer = server.session().answer(&mut (), &request).unwrap();
    assert_eq!(answer["result"]["content"][0]["text"], "cannot read: no such file");
}

#[test]
fn a_tool_is_told_who_calls() {
    let server = server();
    let (mut session, mut shelf) = (server.session(), shelf());
    let said = |result: &Value| result["content"][0]["text"].as_str().unwrap().to_string();
    let nobody = call(&mut session, &mut shelf, "add_book", json!({ "title": "Utopia" }));
    assert_eq!(said(&nobody), "someone added Utopia.");
    ask(
        &mut session,
        &mut shelf,
        "initialize",
        json!({ "clientInfo": { "name": " old client ", "version": "1" } }),
    );
    let old = call(&mut session, &mut shelf, "add_book", json!({ "title": "Utopia" }));
    assert_eq!(said(&old), "old client added Utopia.");
    // A request that says who it is from is from them, whoever came before.
    let new = ask(
        &mut session,
        &mut shelf,
        "tools/call",
        modern(json!({ "name": "add_book", "arguments": { "title": "Utopia" } })),
    );
    assert_eq!(said(&new["result"]), "modern client added Utopia.");
}

#[test]
fn a_malformed_call_is_the_clients_to_hear_about() {
    let server = server();
    let mut session = server.session();
    for (params, said) in [
        (json!({}), "a tool call needs a `name`"),
        (json!({ "name": "books", "arguments": [1] }), "a tool call's `arguments` is an object"),
        (json!([1]), "`params` is an object"),
    ] {
        let answer = ask(&mut session, &mut shelf(), "tools/call", params);
        assert_eq!(answer["error"], json!({ "code": -32602, "message": said }));
    }
    // Left out, or sent as nothing, the arguments are none.
    let answer = ask(&mut session, &mut shelf(), "tools/call", json!({ "name": "books", "arguments": null }));
    assert!(answer["result"]["isError"].is_null(), "{answer}");
}

#[test]
fn an_unknown_method_is_an_error_and_ping_is_not() {
    let server = server();
    let mut session = server.session();
    assert_eq!(ask(&mut session, &mut shelf(), "ping", json!({}))["result"], json!({}));
    for method in ["prompts/list", "resources/read", "resources/subscribe", "sample/nothing"] {
        let answer = ask(&mut session, &mut shelf(), method, json!({}));
        assert_eq!(
            answer["error"],
            json!({ "code": -32601, "message": format!("sample does not serve `{method}`") })
        );
    }
}

#[test]
fn a_notification_is_not_answered() {
    let server = server();
    let mut session = server.session();
    for method in ["notifications/initialized", "notifications/cancelled", "tools/list"] {
        let told = json!({ "jsonrpc": "2.0", "method": method });
        assert!(session.answer(&mut shelf(), &told).is_none(), "{method}");
    }
    // Nor is an answer, to a server that has asked for nothing.
    assert!(session.answer(&mut shelf(), &json!({ "jsonrpc": "2.0", "id": 1, "result": {} })).is_none());
}

#[test]
fn a_message_that_is_no_request_is_refused_as_one() {
    let server = server();
    let mut session = server.session();
    let mut refused = |message: Value| {
        let answer = session.answer(&mut shelf(), &message).unwrap();
        assert_eq!(answer["error"]["code"], -32600, "{answer}");
        answer.as_object().unwrap().get("id").cloned()
    };
    // Without an id to answer to, the answer has none.
    assert_eq!(refused(json!(42)), None);
    assert_eq!(refused(json!({})), None);
    assert_eq!(refused(json!({ "jsonrpc": "2.0", "id": null, "method": "ping" })), None);
    assert_eq!(refused(json!({ "jsonrpc": "2.0", "id": 3, "method": 1 })), Some(json!(3)));
    assert_eq!(refused(json!({ "id": "a", "method": "ping" })), Some(json!("a")));
}

#[test]
fn a_batch_is_answered_where_the_revision_has_them() {
    let server = server();
    let ping = |id: i64| json!({ "jsonrpc": "2.0", "id": id, "method": "ping" });
    let told = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });

    let mut session = server.session();
    ask(&mut session, &mut shelf(), "initialize", json!({ "protocolVersion": "2025-03-26" }));
    let answers = session.answer(&mut shelf(), &json!([ping(1), told, ping(2), 5])).unwrap();
    let answers = answers.as_array().unwrap();
    assert_eq!(answers.len(), 3, "{answers:?}");
    assert_eq!((&answers[0]["id"], &answers[1]["id"]), (&json!(1), &json!(2)));
    assert_eq!(answers[2]["error"]["code"], -32600);
    assert!(session.answer(&mut shelf(), &json!([told])).is_none(), "nothing in it wants an answer");
    assert_eq!(session.answer(&mut shelf(), &json!([])).unwrap()["error"]["code"], -32600);

    // The next revision took batches out.
    let mut session = server.session();
    ask(&mut session, &mut shelf(), "initialize", json!({ "protocolVersion": "2025-06-18" }));
    let answer = session.answer(&mut shelf(), &json!([ping(1)])).unwrap();
    assert_eq!(answer["error"]["message"], "MCP 2025-06-18 has no batches; send one message a line");
    assert!(answer.get("id").is_none());
}

#[test]
fn a_client_that_says_its_revision_in_each_request_needs_no_handshake() {
    let server = server();
    let mut session = server.session();
    let answer = ask(&mut session, &mut shelf(), "server/discover", modern(json!({})));
    assert_eq!(
        answer["result"],
        json!({
            "resultType": "complete",
            "supportedVersions": ["2026-07-28"],
            "capabilities": { "tools": {} },
            "instructions": "A shelf of books.",
            "ttlMs": 300000,
            "cacheScope": "private",
            "_meta": { "io.modelcontextprotocol/serverInfo": { "name": "sample", "version": "1.2.3" } },
        })
    );
    let listed = ask(&mut session, &mut shelf(), "tools/list", modern(json!({})));
    assert_eq!(listed["result"]["ttlMs"], 300000, "{listed}");
    let called = ask(&mut session, &mut shelf(), "tools/call", modern(json!({ "name": "books" })));
    assert_eq!(called["result"]["resultType"], "complete");
    assert!(called["result"]["ttlMs"].is_null(), "what a tool said once is not to be kept: {called}");
    // The handshake and `ping` are not of that revision.
    for method in ["initialize", "ping"] {
        assert_eq!(ask(&mut session, &mut shelf(), method, modern(json!({})))["error"]["code"], -32601);
    }
}

#[test]
fn a_revision_the_server_does_not_speak_is_answered_with_the_one_it_does() {
    let server = server();
    let mut session = server.session();
    let mut params = modern(json!({}));
    params["_meta"]["io.modelcontextprotocol/protocolVersion"] = json!("2031-01-01");
    let answer = ask(&mut session, &mut shelf(), "tools/list", params);
    assert_eq!(answer["error"]["code"], -32022);
    assert_eq!(answer["error"]["data"], json!({ "supported": ["2026-07-28"], "requested": "2031-01-01" }));

    // What a request of that revision has to say is asked for by name.
    let mut params = modern(json!({}));
    params["_meta"].as_object_mut().unwrap().remove("io.modelcontextprotocol/clientCapabilities");
    let answer = ask(&mut session, &mut shelf(), "tools/list", params);
    assert_eq!(answer["error"]["code"], -32602);
    assert!(answer["error"]["message"].as_str().unwrap().contains("clientCapabilities"), "{answer}");
    let answer = ask(&mut session, &mut shelf(), "server/discover", json!({}));
    assert_eq!(answer["error"]["code"], -32602);
}

#[test]
fn prompts_and_resources_are_served_where_they_are_given() {
    let server = server()
        .prompts(
            |shelf, _| Ok(json!({ "prompts": [{ "name": "read" }], "_meta": { "sample/books": shelf.books.len() } })),
            |_, params| match params["name"].as_str() {
                Some("read") => Ok(json!({ "messages": [] })),
                Some("broken") => panic!("a page is missing"),
                _ => Err(ProtocolError::invalid_params("no such prompt")),
            },
        )
        .resources(
            |_, _| Ok(json!({ "resources": [] })),
            |_, _| Err(ProtocolError::internal("the shelf is locked")),
        );
    let mut session = server.session();
    let mut ask = |method: &str, params: Value| ask(&mut session, &mut shelf(), method, params);

    let init = ask("initialize", json!({}));
    assert_eq!(init["result"]["capabilities"], json!({ "tools": {}, "prompts": {}, "resources": {} }));
    assert_eq!(ask("prompts/list", json!({}))["result"]["prompts"][0]["name"], "read");
    assert_eq!(ask("prompts/get", json!({ "name": "read" }))["result"], json!({ "messages": [] }));
    assert_eq!(
        ask("prompts/get", json!({ "name": "x" }))["error"],
        json!({ "code": -32602, "message": "no such prompt" })
    );
    assert_eq!(
        ask("prompts/get", json!({ "name": "broken" }))["error"],
        json!({ "code": -32603, "message": "sample failed over `prompts/get`: a page is missing" })
    );
    assert_eq!(ask("resources/list", json!({}))["result"], json!({ "resources": [] }));
    assert_eq!(ask("resources/read", json!({}))["error"]["message"], "the shelf is locked");

    // What the product says of its own list stays beside what is added.
    let listed = ask("prompts/list", modern(json!({})));
    assert_eq!(listed["result"]["_meta"]["sample/books"], 2);
    assert_eq!(listed["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "sample");
    assert_eq!((&listed["result"]["ttlMs"], &listed["result"]["cacheScope"]), (&json!(0), &json!("private")));
}

/// Serves lines from memory, and returns what was written and logged.
fn served(server: Server<Shelf>, input: &[u8]) -> (Vec<Value>, Vec<String>) {
    let logged = Rc::new(RefCell::new(Vec::new()));
    let log = Rc::clone(&logged);
    let server = server.log(move |line| log.borrow_mut().push(line.to_string()));
    let mut output = Vec::new();
    server.serve_on(input, &mut output, &mut shelf()).unwrap();
    let answers = String::from_utf8(output)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    (answers, logged.take())
}

/// A line that is no message is told so and logged, and the next is served -
/// even one that is not text, which a reader of strings would end over.
#[test]
fn a_line_that_is_not_json_costs_that_line() {
    let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let input = [b"this is not JSON\n\n   \n\xff\xfe\n".as_slice(), ping.as_bytes()].concat();
    let (answers, logged) = served(server(), &input);
    assert_eq!(answers.len(), 3, "{answers:?}");
    for answer in &answers[..2] {
        assert_eq!(answer["error"]["code"], -32700, "{answer}");
        assert!(answer.get("id").is_none(), "{answer}");
    }
    assert_eq!(answers[2]["id"], 1, "the last line needs no end of its own");
    assert_eq!(logged.len(), 2, "{logged:?}");
}

#[test]
fn a_client_that_has_gone_ends_the_session_and_nothing_else() {
    struct Failing(std::io::ErrorKind);
    impl std::io::Write for Failing {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(self.0.into())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let ping = br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#.as_slice();
    let serve = |kind| server().serve_on(ping, Failing(kind), &mut shelf());
    assert!(serve(std::io::ErrorKind::BrokenPipe).is_ok());
    assert!(serve(std::io::ErrorKind::StorageFull).is_err(), "any other failure is one");
}

#[test]
fn a_declaration_that_is_wrong_is_named() {
    assert_eq!(server().faults(), Vec::<String>::new());
    let answer = |_: &mut (), _: &lacodda_mcp::Call<'_>| Ok::<_, String>("");
    let faults = Server::new("sample", "1")
        .tool(Tool::reads("one", "The first tool there is, and a good one."), answer)
        .tool(Tool::reads("one", "The second by the same name, never called."), answer)
        .tool(Tool::reads("two words", "Too short."), answer)
        .tool(
            Tool::reads("three", "Its schema says more than anything checks.").takes(
                json!({ "day": { "type": "string", "pattern": "^2" }, "ids": { "type": "array", "items": { "type": "int" } } }),
                &["month"],
            ),
            answer,
        )
        .tool_async(Tool::reads("four", "Asynchronous, with nothing to wait for it."), async |_, _| {
            Ok::<_, String>("")
        })
        .faults();
    assert_eq!(
        faults,
        [
            "two tools are named `one`, and only the first is ever called",
            "`two words` is not a name for a tool: letters, digits, `_`, `-` and `.`, up to 128 of them",
            "`two words` is described in too few words for a model to know when to call it",
            "`three` requires `month` without describing it",
            "`three`, `day` says `pattern` in its schema, which nothing checks",
            "`three`, `ids` is of the type `int`, which JSON does not have",
            "`four` is asynchronous, and the server has no `block_on`",
        ]
    );
}

/// The way the README tells a program on tokio to wait. A session is long:
/// waiting by polling alone, without the runtime's leave, passes a test of
/// one call and hangs after about a hundred.
#[tokio::test(flavor = "multi_thread")]
async fn asynchronous_tools_are_served_for_a_whole_session() {
    let slow = json!({ "slow": { "type": "boolean" } });
    let server: Server<Shelf> = Server::new("sample", "1")
        .tool_async(
            Tool::reads("count", "How many books there are, after a while.").takes(slow, &[]),
            async |shelf: &mut Shelf, call| {
                if call.flag("slow") {
                    tokio::time::sleep(std::time::Duration::from_millis(1)).await;
                }
                tokio::spawn(async {}).await.map_err(|e| e.to_string())?;
                match shelf.books.len() {
                    0 => panic!("an empty shelf"),
                    1 => Err("only one".to_string()),
                    many => Ok(many.to_string()),
                }
            },
        )
        .block_on(|tool| tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(tool)));
    assert_eq!(server.faults(), Vec::<String>::new());
    let (mut session, mut shelf) = (server.session(), shelf());
    for at in 0..500 {
        let result = call(&mut session, &mut shelf, "count", json!({ "slow": at % 100 == 0 }));
        assert_eq!(result["content"][0]["text"], "2", "{result}");
    }
    shelf.books.pop();
    assert_eq!(failure(&call(&mut session, &mut shelf, "count", json!({}))), "only one");
    shelf.books.pop();
    assert!(failure(&call(&mut session, &mut shelf, "count", json!({}))).ends_with("an empty shelf"));
}

#[test]
fn an_asynchronous_tool_without_a_runtime_says_what_is_missing() {
    let server = Server::new("sample", "1").tool_async(Tool::reads("count", "How many there are, after a while."), async |_, _| Ok::<_, String>("1"));
    let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "count" } });
    let answer = server.session().answer(&mut (), &request).unwrap();
    assert!(failure(&answer["result"]).contains("never told how to wait"), "{answer}");
}
