---
title: Giving a program an mcp command
description: Serve what a command-line program knows to a coding assistant, with the crate the products of the line share.
---

A program that keeps something worth asking about - a record, a set of servers, a working day - can answer a coding assistant directly, over [MCP](https://modelcontextprotocol.io). The products of the line do it the same way: one more command, `mcp`, that a client starts and talks to. This guide gives a program that command. The protocol is spoken by [`lacodda-mcp`](https://github.com/lacodda/rigger/tree/main/crates/lacodda-mcp), a crate that lives in rigger's repository; what is left to the program is what it can tell.

The example is a made-up program, `sample`, that knows the servers an application can be pointed at.

## Take the crate

Until the crate is on crates.io, take it by the tag of a rigger release:

```toml
[dependencies]
lacodda-mcp = { git = "https://github.com/lacodda/rigger", tag = "v0.55.0" }
```

Two things follow from the git address. A crate that is itself published to crates.io cannot be published with it, so such a program waits for the first published version. And `cargo deny` refuses an unknown source: name the repository under `allow-git` in `deny.toml`.

Once it is on crates.io, the line is the ordinary one, and the crate moves by its own version rather than by rigger's:

```toml
[dependencies]
lacodda-mcp = "0.1"
```

It brings serde and serde_json, and no runtime.

## Start with the documents you already print

If a command has `--json`, its document is the tool's answer. Build it in one function that both of them call, so that the assistant and a script read the same thing and one change reaches both:

```rust
use lacodda_mcp::{Answer, Server, Tool};
use serde_json::json;

pub fn serve(record: &mut Record) -> std::io::Result<()> {
    server().serve(record)
}

fn server() -> Server<Record> {
    Server::new("sample", env!("CARGO_PKG_VERSION"))
        .instructions(
            "The servers this machine can point an application at. Read-only: nothing here switches one. \
             Start with `servers`; `server` reads one whole by its name.",
        )
        .hint("a coding assistant starts this: `claude mcp add --scope user sample -- sample mcp`; Ctrl+C ends it")
        .tool(
            Tool::reads("servers", "Every server by name, with its address and whether it answered last. The document `sample list --json` prints."),
            |record: &mut Record, _| Answer::document(record.list()?).map_err(Error::from),
        )
        .tool(
            Tool::reads("server", "One server whole: address, versions, when it was last used.").takes(
                json!({ "name": { "type": "string", "description": "Server name, as `servers` lists it" } }),
                &["name"],
            ),
            |record: &mut Record, call| {
                let name = call.text("name").unwrap_or_default();
                Answer::document(record.one(name)?).map_err(Error::from)
            },
        )
}
```

`Record` is whatever the program has: an open database, a configuration, nothing. A program with many tools can keep them in a list and give `Server::tools` one function that looks at `call.name()`.

The command itself takes no arguments and no flags. A client starts it in the directory it works in, so a program that knows projects by their directory knows which one is meant.

While the server runs, what the program prints on standard output goes to standard error, so a function shared with a command may print as it always did. Standard input is the client's: a program started from a tool gets `Stdio::null()` for it, or it may read the next request.

## Reading comes first

Give the command its reading tools and let it be used before it writes anything. A tool that only reads is made with `Tool::reads`, and the client is told so: it can run it without asking the person each time.

When something is to be written, say what kind of writing it is. `Tool::adds` takes nothing away - a note, an entry, a proposal the person accepts later. `Tool::changes` may replace or remove. Prefer the first where there is a choice: an assistant that is wrong has then left a line to delete, not a loss to discover.

## Write for a reader who has only the list

The model sees the names, the descriptions and the schemas, and nothing of the program's documentation.

- Say in the description what the answer holds and when to ask for it, and name the next tool where there is one.
- Describe every argument, with its form: "a day as 2026-10-05", "as `servers` lists it". The description of a required argument is also what a call without it is told.
- Put the values an argument can have in an `enum`, and a least number in `minimum`. What the schema says is checked before the tool runs; what only the description says is not.
- Let an error say what to do next. ``no server named 'stage'; it has staging, demo`` is acted on, `not found` is not.

An argument the tool does not know is refused by name. Do not work around it: a misspelt argument that is dropped in silence answers a question nobody asked.

## Mind what goes to the model

What a tool returns leaves the machine: the assistant sends it to whoever runs its model. The person agreed to that for their code, not for everything the program can reach.

- Never return a secret, a token or a password - not in a document, not in an error that quotes a request. Return its name, and whether it is set.
- Leave out what the question does not need: other people's names, addresses, the text of messages.
- Bound every list, and say what was left out. A document of a megabyte costs the person money and crowds out the conversation.
- Say in the README which tools there are and what they read, so that it can be weighed before the command is connected.

A `--json` document written for a script on the same machine is not automatically one to send. Where the two differ, the tool's is the shorter.

## A program with a runtime

A tool that has to be awaited is given with `Server::tool_async`, and the server is told how to wait. On tokio, with the multi-threaded runtime:

```rust
.block_on(|tool| tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(tool)))
```

Calls are answered one at a time either way.

## Hold it with a test

`Server::faults` names what is wrong with the tools as they are declared - two of one name, a required argument nobody described, a schema that promises what nothing checks:

```rust
#[test]
fn every_tool_is_declared_well() {
    assert_eq!(server().faults(), Vec::<String>::new());
}
```

`Server::session` answers messages without a process, which is enough to test a tool, and for a `doctor` command to ask whether the server answers. The crate has its own tests for the protocol: what is left to the program is what its tools say.

## Connect it

```console
$ claude mcp add --scope user sample -- sample mcp
```

In Git Bash, put `MSYS_NO_PATHCONV=1` in front. [`mcp`](/rigger/reference/mcp/) is what the finished thing looks like in rigger, and the [decision record](https://github.com/lacodda/rigger/blob/main/docs/adr/0013-one-mcp-server-for-the-line.md) says why the crate is shaped this way.
