# ADR 0013: One MCP server for the line, spoken by hand

- Status: accepted
- Date: 2026-12-27
- Extends: [0004](0004-cli-and-mcp-first.md) (an MCP server before any window)

## Context

Four products of the line serve MCP over stdio - rigger, kasl, turnout and kilna - and each spoke the protocol in a file of its own. The four files grew from one another by copying, and each then learnt something the others did not:

| Product | What it had that the others lacked |
| --- | --- |
| rigger | resources beside the prompts; a server that `doctor` asks in-process whether it answers; a note of when the client last called, for the sitting it holds |
| kasl | asynchronous tools; a panic that costs one call; an unknown argument refused by name; documents as `structuredContent`; lines read as bytes, so one that is not UTF-8 does not end the session; a client that has gone as a clean exit; a word to the person who typed the command |
| turnout | negotiation of the protocol's version; `readOnlyHint` and the hints beside it; standard output kept for data |
| kilna | arguments checked against the tool's own schema; the client's name, for what a tool writes; `null` as a value where the schema has a use for it; a log of its own in place of standard error; state that opens as it is needed |

So a misspelt argument was refused in one product and dropped in silence in another, a `println!` could break three of the four, and a revision of the protocol had to be read, understood and written four times.

Meanwhile the protocol moved. The revision of 2026-07-28 has no handshake: every request says which revision it is in and what the client can do. The revisions before it are what the clients at hand still speak.

## Decision

`lacodda-mcp`, a crate in this repository at `crates/lacodda-mcp`, is the server. A product gives it a name, instructions, and tools with what answers them; it keeps everything in the table above. rigger is its first user.

- **The protocol is written by hand**, on serde and serde_json. The server's half over stdio is some ten methods. An SDK brings a runtime, macros and its own idea of a tool into products that are synchronous, and a major version of it is work in every product at once.
- **A schema is checked, not only shown.** The arguments of a call are held to the schema the tool was listed with, all at once and by name, before the tool runs. An object that spells out its properties takes no others, at any depth, and the listing says so. The checker knows the part of JSON Schema the four products write in; a keyword outside it is reported by `Server::faults`, which a product asserts to be empty.
- **A tool says what it does when it is made**: `Tool::reads`, `adds` or `changes`. There is no way to leave it unsaid, because a client reads silence as danger.
- **A failure is the call's, not the session's.** An error or a panic answers with `isError` and its reason. So does an unknown tool, though the specification makes that an error of the protocol: the model is the one who can put the name right, and a protocol error does not reach it.
- **Standard output is taken, not trusted.** While the server runs, the process's standard output is standard error, and only the protocol holds the real one. What a tool, a library or a program a tool started prints cannot reach the client; a C library that prints through its own runtime on Windows is the one exception. This is the crate's only unsafe code.
- **Both kinds of client are served**, told apart by the request itself: the handshake revisions from 2024-11-05, and 2026-07-28. An array goes out as structured content only to the second, because a client of the first refuses the whole answer over it.
- **An error about a message whose id cannot be read leaves the id out.** JSON-RPC writes `null` there; MCP's schema has no null id, and the reference client drops such a message.
- **Tools may be asynchronous, and the crate has no runtime.** The product says how to wait for one. An executor of the crate's own would have been a trap: polling inside a tokio runtime passes every short test and hangs once the task's budget is spent, about a hundred calls in.
- **It has a version of its own.** A product must not move because rigger was released, nor rigger because the crate was. `publish.yml` puts out whichever of the two crates.io does not have yet, the crate first.

## Consequences

- A revision of MCP is read once. What one product learns about a client, the others get by a version.
- rigger refuses calls it used to answer: an argument it does not know, a value of another kind. That is the point, and a client that acts on the list of tools never meets it.
- What rigger answers is written down in `tests/mcp/transcript.json`, recorded before the move. An answer that changes is a changed line there.
- The first version of the crate is published by hand, before the first rigger that depends on it: crates.io attaches a trusted publisher only to a crate that exists.
- A server that wants to speak first - to say its tools changed, to report progress, to ask the client something - needs more than this crate does. None of the four does today.
