# lacodda-mcp

An [MCP](https://modelcontextprotocol.io) server over standard input and output, for a command-line program that wants a coding assistant to read what it knows. The program gives its name and a list of tools; the crate speaks the protocol.

```rust,no_run
use lacodda_mcp::{Answer, Server, Tool};
use serde_json::json;

struct Library {
    titles: Vec<String>,
}

fn main() -> std::io::Result<()> {
    let server = Server::new("library", env!("CARGO_PKG_VERSION"))
        .instructions("The books on this machine, read-only. Start with `books`.")
        .tool(
            Tool::reads("books", "The books, as `library list --json` prints them, newest first.")
                .takes(json!({ "limit": { "type": "integer", "minimum": 1, "description": "At most this many" } }), &[]),
            |library: &mut Library, call| {
                let most = call.count("limit").unwrap_or(usize::MAX);
                let titles: Vec<&String> = library.titles.iter().take(most).collect();
                Answer::document(json!({ "books": titles }))
            },
        );

    server.serve(&mut Library { titles: vec!["Flatland".into()] })
}
```

That is a whole server. What the tools work on - here `Library` - is whatever type the program has, handed to each of them in turn. A program with many tools can give `Server::tools` the list of them and one function that looks at `call.name()`.

## What it holds for you

- **Arguments are held to the schema they were listed with.** An argument by another name, a missing one, a value of the wrong kind is refused by name, before the tool runs: `` `books` takes `limit`; it does not know `limt` ``. A misspelt argument dropped in silence answers a question nobody asked. Objects inside are held to their own `properties` the same way.
- **A tool that fails costs one call.** An error or a panic answers the model with its reason and `isError`, and the next call is served.
- **Every tool says what it does.** It is made with `Tool::reads`, `Tool::adds` or `Tool::changes`, and the client is told - so it can let the reading ones run without asking.
- **A document goes out twice**, as text and as `structuredContent`, so a client that reads either reads the same thing.
- **Standard output is the protocol's.** While the server runs, a stray `println!` - yours, a library's, a program's you start - goes to standard error instead of breaking the client. (On Windows, a C library that prints through its own runtime is the exception.)
- **The end of a session is not an error.** The client closes the stream or goes away, and `serve` returns `Ok`.

`Server::faults` lists what is wrong with the tools as declared - two of one name, a required argument nobody described, a schema that says what nothing checks. Assert in a test that it is empty.

## Asynchronous tools

A program on a runtime gives a tool an `async` closure, and tells the server how to wait for one:

```rust
use lacodda_mcp::{Server, Tool};
use tokio::runtime::Handle;

let server: Server<()> = Server::new("library", "1.0.0")
    .tool_async(
        Tool::reads("loans", "The books lent out, asked of the library's own server.").reaches_out(),
        async |_, _| {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            Ok::<_, std::io::Error>("None.")
        },
    )
    .block_on(|tool| tokio::task::block_in_place(|| Handle::current().block_on(tool)));
```

`block_in_place` is what makes this right inside `#[tokio::main]`, and it wants the multi-threaded runtime. Calls are served one at a time either way. The crate depends on no runtime, and a program without one never meets this.

## Prompts and resources

`Server::prompts` and `Server::resources` take a function for the list and one for reading an entry; each is given the params of the request and answers with the result as the specification writes it. A server that is given neither has neither, and says so to the client.

## What it speaks

The stdio transport of MCP: JSON-RPC 2.0, one message a line. It answers clients of the handshake revisions from 2024-11-05 to 2025-11-25, and those of 2026-07-28, which say their revision in every request. The protocol is written out here rather than taken from an SDK: this half of it is a handful of methods, and the dependencies are serde and serde_json.

Standard input stays the protocol's as well: start a program from a tool with `Stdio::null()` for its input, or it may read the client's next request.

It offers nothing a client would have to be sent on its own: no change notifications, no progress, no requests to the client.

## Taking it

```toml
[dependencies]
lacodda-mcp = "0.1"
```

Why it is shaped this way: [the decision record](https://github.com/lacodda/rigger/blob/main/docs/adr/0013-one-mcp-server-for-the-line.md). It lives in [rigger](https://github.com/lacodda/rigger)'s repository and has a version of its own.
