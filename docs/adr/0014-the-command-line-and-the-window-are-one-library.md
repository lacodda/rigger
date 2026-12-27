# ADR 0014: The command line and the window are one library

- Status: accepted
- Date: 2026-12-27
- Extends: [0004](0004-cli-and-mcp-first.md) (the command line and MCP before any window)

## Context

The second milestone is a window on the record: what waits for the owner, what ships this week, the plan and the documents of every project. Until now rigger was a program alone, and nothing outside it could work on the record except by running it.

Three ways to stand a window on it:

| Way | What it costs |
| --- | --- |
| The window runs `rigger <command> --json` | A process and an opened record for every screen, and two versions on one machine: the window's idea of a document and the installed program's |
| The record becomes a crate of its own, `rigger-core` | crates.io takes `rigger` only after it has everything `rigger` depends on, so every release publishes two crates in order - and the second is a public interface nobody asked for |
| The package is a library with a thin program in front | Nothing is published that was not before, except that the crate has a library in it |

## Decision

- **The package `rigger` is a library and a program.** `src/main.rs` calls `rigger::main()`, and everything else is the library's. The window is another package of this workspace, `desktop/`, and depends on the library by path. It is never published to a registry: it ships as an installer.
- **The library is not an interface for others.** Its modules stay private; what the window needs is given out in one place, by name. That keeps the compiler telling us which code nobody calls, which a crate of public modules would silence.
- **A screen reads the documents `--json` prints.** They are described field by field in the reference and held to it by a test, so a screen and a command cannot say two different things about one project. The window's types are generated from them.
- **Both ship under one number.** A window and a command line of one release open the same schema of the record.
- **The schema of the record moves on the stable line only.** The window is built on a branch of its own, `next`, while versions of the command line go on coming out of `main`. One record is open to both at once - the early build of the window, and the installed command line behind every session - and a record migrated by one of them is a record the other refuses. So a table the window needs is added on `main`, with a command that uses it, and reaches `next` by a merge.

## Consequences

- A command that computed and printed in one function has to be split before a screen can use it. That happens screen by screen, on the stable line where it is a refactoring like any other.
- Unit tests run with `cargo test --lib`; the program's own target has none.
- The window has the record open for as long as it runs, beside the command line and the MCP servers of several sessions. SQLite is asked to wait for a lock, as before; the window must not hold a transaction across a pause of the person in front of it.
