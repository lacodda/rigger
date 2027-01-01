---
title: mcp
description: Serve the record to a coding assistant over the Model Context Protocol.
---

```
rigger mcp
```

Serves the record over [MCP](https://modelcontextprotocol.io) on stdin and stdout: the same packet [`context`](/rigger/reference/context/) prints, plus the tools that write back to it. An assistant with this server connected reads where a project stands and records what it decides as it decides it - instead of the session's findings living in a transcript nobody reads again.

This command is not meant to be typed. A client starts it, talks JSON-RPC to it, and stops it when the session ends. Typed in a terminal, it says so on stderr and waits.

It answers clients of both kinds there are: those that open with a handshake, in any revision of the protocol from 2024-11-05 to 2025-11-25, and those of 2026-07-28, which name the revision in every request.

## Connecting

```console
$ rigger connect
```

[`connect`](/rigger/reference/connect/) registers the server with Claude Code, Codex and Gemini CLI, whichever of them you have, for every project, along with the line's skill and the hook that closes a sitting; the installers run it for you. For another client, the command to start is `rigger mcp`.

[`doctor`](/rigger/reference/doctor/) says whether the server answers:

```console
$ rigger doctor
...
mcp:       answers - protocol 2026-07-28, 22 tools, 1 prompt
```

It asks the server rather than starting a process and speaking the protocol down a pipe. "Does the server answer" is a question about this code; a subprocess would test the shell, the PATH and the binary on disk instead - three things that can be wrong while the server is fine, and one, a stale binary earlier in the PATH, that would make a broken install look healthy.

The server needs the database, so run [`rigger init`](/rigger/reference/init/) first; without one it exits saying so rather than serving an empty record.

Stdout is the protocol's alone: while the server runs, anything else rigger or a program it starts would print there goes to stderr. If a client reports the server as broken, its stderr is where the reason is.

## The sitting it holds

A client keeps the server running for exactly as long as the assistant runs, and starts it in the directory the assistant works in. So the server is the one that can say an assistant is at a project: it holds the [sitting](/rigger/reference/session/) of the project its directory belongs to, the way [`go`](/rigger/reference/go/#who-is-at-a-sitting) holds the sitting of the assistant it starts - with the same lock on a file in the `sittings` directory beside the database. Everything that asks who is at a sitting reads it from there:

- the end-of-turn hook, [`session end --remind`](/rigger/reference/session/#--remind), leaves the sitting open, because a turn is not the sitting;
- the [queue](/rigger/reference/queue/) says "a sitting at work since …", and `go` starts no second assistant in that tree.

The server looks once a second. A sitting already open when it starts is held, and so is one an assistant opens with `session start` while it runs - from the second look that finds it free, because another assistant's server may be about to take it. Once a sitting it held has closed, it holds a new one only if its client has asked for something since that one opened (v0.55.0): a conversation that is done and only left open is not at work in what somebody starts after it. A sitting someone else held when it was first seen - a `go`, a second assistant in the same tree - is theirs to close, and is never taken. One whose holder died is taken over.

When the client goes away, the server lets go of the sitting and closes it, if it is still open, exactly as the end-of-turn hook would have: the diary, the backup, the hub and the project's own closing command, run as a process of its own so that nothing it prints reaches the protocol. A server stopped without its client closing the stream - killed - leaves the sitting held by nobody, which the record reads as an assistant that has gone. The next assistant in that tree takes it over, as `go` does, and closes it when it leaves; where no server runs, the next end-of-turn hook closes it.

A sitting on a [ticket](/rigger/reference/session/#a-session-on-a-ticket) is held by the server of a repository the ticket is worked in (v0.71.0).

Started in a directory no project is recorded at, the server holds a ticket's sitting, if one is open, and otherwise nothing.

## An update under a server

A conversation left open for days outlives an update, and its server would go on by the rules of the program it was started from. So each request is answered by the rigger installed when it comes (v0.75.0): once another program lies where this one was started from, the server hands it the call, the prompt or the resource, and passes its answer on ([ADR 0021](https://github.com/lacodda/rigger/blob/main/docs/adr/0021-a-server-answers-by-the-program-installed.md)). The sitting stays the server's, and so does the list of tools the client was given: a tool added by the update is there once the session's server is started again.

A program that does not start - an update half way to its place - is tried for a second and a half; then the call is refused with the reason, and nothing was written. Where the record was moved on by a rigger installed in another place, past what this one can work on, a call is refused as any command of it would be.

A server of a rigger older than v0.75.0 knows nothing of this: after the update that brings it, start the sessions that are open again.

## Tools

Where a tool below speaks of a ticket as well as of a project, `project` takes a card's key: `context`, `record_decision`, `record_finding`, `record_pitfall`, `record_change`, `record_plan`, `set_next_step` and `ask_owner` (v0.71.0).

| Tool | What it does |
| --- | --- |
| `context` | Where the project stands - the packet, as a session's first read |
| `queue` | Which project to work on now, when none was named - the answer [`rigger queue`](/rigger/reference/queue/) prints, read from git first |
| `event` | One recorded event whole, by the `[id]` alone, as the packet or the queue printed it: a wish before building it, a decision the packet cut to its first sentence, a neighbour's change to take up |
| `plan` | The stage being built and the alpha beside it, with the ids of their open tasks, themes and conditions; and what waits for its release |
| `record_decision` | A decision and the reason behind it |
| `record_finding` | Something learnt about the code or the domain |
| `record_pitfall` | A trap worth remembering; the answer names what was [written about the same before](/rigger/reference/note/#what-was-written-about-the-same-before) |
| `record_blocker` | What stops the tag and is out of reach: the project [leaves the queue](/rigger/reference/go/#when-something-out-of-reach-stops-the-tag) with this as its reason until `resolve` clears it or a later release settles it. `waits_for` is `owner` or `service`, and one that waits for a service is looked at again in three days |
| `record_change` | Something that changed in the product |
| `set_next_step` | The one line the next session starts from; the newest wins |
| `ask_owner` | A question only the owner can settle; it waits in the packet. `kind`, `options`, `advice` and `opens` are the parts it is [answered from](/rigger/reference/ask/), `at` the place it can be answered in, `due` the day the answer is needed by. It names the questions about the same thing that wait already |
| `record_shipped` | A release as the release engine made it: `tag`, `release`, `registries`, `installed`, `deployed` |
| `wish` | Something to sort into the plan later; `from` makes it a neighbour's order, and `waits` says that neighbour's stage cannot go on without it |
| `correct` | Puts an event [right](/rigger/reference/correct/) by its `id`: `text` stands in place of what it said, which is kept. The other parts of an open question are put right by asking it again |
| `resolve` | Answers a question, sorts a wish or clears a blocker by its `id` alone, so it leaves the packet; `built` says a neighbour's order is done, and the neighbour moves up once it is released and the neighbour has waited its share; `still` says a blocker was looked at and stands; `option`, `approve` and `later` are the owner's [pick, their yes to a mockup, and their not now](/rigger/reference/resolve/), and `into` closes a question as [asked in another](/rigger/reference/resolve/#put-into-another) |
| `close_task` | Marks work of the plan done: a `task`, several `tasks` at once, or every open line of a [`theme`](/rigger/reference/theme/) (v0.72.0) |
| `doc_show` | Reads a handwritten text - the vision, the rituals, a research note - or a piece of the [prose of the hub's own files](/rigger/reference/doc/#the-prose-of-the-hubs-own-files) (`План.md`, `README.md#<heading>`); lists them without a slug, each with the day it last changed; with `about`, only [the passages that say a thing](/rigger/reference/rules/#one-thing-out-of-many) |
| `doc_write` | Writes one into the record: a research note made on request, or a correction to the vision, to the plan's preamble, to a README section |
| `set_task_status` | Gives a task, or several at once, a [status](/rigger/reference/task/): new, active, waiting-handoff, frozen, done or dropped |
| `task_find` | Finds the [card](/rigger/reference/task/) a line of text means, and says whether to take it, ask, or make a new one |
| `task_context` | Where a card stands: what it is, where it is worked, everything written against it; for a line of a plan, what [`why`](/rigger/reference/why/#a-task) says of it |
| `record_plan` | A step of the plan of edits, against a card |

### What is a command and not a tool

A client hands the whole list to its model at the start of every conversation, so a tool costs something whether it is called or not. The list holds what a session does in the course of its work. Everything else rigger can do is one command away, and an assistant with a shell has it: the order of the line ([`priority`](/rigger/reference/priority/), [`queue first`](/rigger/reference/queue/#queue-first)), the rituals of a turn ([`tail done`](/rigger/reference/tail/), [`refactor done`](/rigger/reference/refactor/)), big [`ideas`](/rigger/reference/ideas/), the [ties](/rigger/reference/link/) between projects, putting a task [to sleep](/rigger/reference/task/#putting-work-down), the [mockup](/rigger/reference/theme/#theme-mockup) of a theme and the conditions of a [milestone](/rigger/reference/milestone/). Thirteen of them were tools until v0.72.0, and in two months of daily work no session had called one.

`doc_write` replaces the whole body of a document, so read it with `doc_show` first and send back the whole of it. What it is not told, it keeps: a rewrite without `kind` or `title` leaves both as they were, so a correction to the vision cannot silently retitle it or turn it into a research note. An empty body is refused - a document is removed with `rigger doc remove`, not by emptying it. An address in one of the hub's own files that finds nothing is refused with the addresses there are, and never made into a new document.

This is what lets an assistant write a research note or fix a vision into the record rather than into a file somebody has to remember to import. See [`doc`](/rigger/reference/doc/).

`record_decision` also takes a `principle`: the name of the thing this line already believes that the decision is one more instance of. `rigger why --principles` lists them, so that a decision joins a thread rather than starting a synonym of it, and `rigger why --principle <NAME>` reads the whole thread back, across every project. See [`note`](/rigger/reference/note/) and [`why`](/rigger/reference/why/).

`wish` takes a `from`, naming the project that is asking, when one product needs something of another. The order then shows on the neighbour's packet and in the owner's [inbox](/rigger/reference/inbox/) as theirs - it is still an ordinary wish, sorted by the same `resolve`.

`record_shipped` is what a release engine calls when it has made a release: the `tag`, whether a `release` with its archives went out, the `registries` it reached, and whether it was `installed` for the owner or `deployed`. The version closes on it, and `sync`'s own look at GitHub does not overwrite it. See [`note --kind shipped`](/rigger/reference/note/#a-release-as-the-engine-made-it).

The recording tools - `record_decision`, `record_finding`, `record_pitfall`, `record_change`, `record_plan` and `set_next_step` - take a `task` instead of a `project`. Named by its key, alias or id, a card gets the event, under the desk the cards live in. The first four also take a line of a plan by the id `plan` lists: the event stays the project's and says what it is about, which is what [`why`](/rigger/reference/why/#a-task) reads back. A `project` given beside such a line has to be its own - an id is one digit away from another project's.

A `project` is the name [`rigger project list`](/rigger/reference/project/) shows. The recording tools take a `text`; an empty one is refused, because a record with nothing in it helps nobody.

`close_task` takes the ids the packet names its open work by. `plan` is that work alone, read again in the middle of a session, with the tasks asleep that the packet only counts:

```
sample · v0.3.0 · Search
- [4] full-text index
- [5] a query language
```

An id belongs to its project: one from another project's plan is refused rather than closing someone else's line.

## What a call is held to

A call is checked against the schema the tool is listed with before the tool runs, and everything wrong with it is said at once. An argument by another name, a required one left out and a value of another kind are each refused by name:

```
`context` needs `project`: Project name, as `rigger project list` shows it; `context` takes `budget`, `project`; it does not know `projct`
```

```
`task` is a whole number; got "1"
```

An argument sent as `null` counts as not given.

The list of tools also says what each one does to the record, so a client can let the first kind run without asking:

- **reads only** - `context`, `event`, `plan`, `task_find`, `task_context`, `doc_show`;
- **replaces or closes something** - `set_task_status`, `close_task`, `doc_write`, `correct`, `resolve`;
- **adds** - every other one. `queue` is among them, because it reads git into the record before it answers.

## The packet as a prompt and a resource

The same packet is served two more ways, so a session can start without the assistant remembering to call a tool:

- **Prompt `start session`**, taking a `project`, or a card's key in its place. In Claude Code it appears under `/mcp`.
- **Resource `rigger://<project>/context`**, one per recorded project and one per open [card](/rigger/reference/task/), by its key, so a client can browse the record rather than having to know a name to ask for it.

The prompt wraps the packet in the instruction that tells an assistant what it is holding - the state of the work to pick up from, not a document to summarise.

## Errors

A tool that runs and fails answers with its reason and `isError`, so the model reads what went wrong and can act on it:

```
no project named 'ghost'; `rigger project list` lists them
```

So does a call of a tool there is not, with the names of those there are, and one that ran into a defect in rigger itself, which says so.

Only a malformed request is a JSON-RPC error - an unknown method, a call without a name, a line that is not JSON at all. Either way the server keeps going: one bad request does not end a session.

The protocol itself is spoken by a crate the products of the line share: [giving a program an `mcp` command](/rigger/guides/mcp-command/) is how another one takes it.

## Related

- [`context`](/rigger/reference/context/) - the same packet, on the command line.
- [`note`](/rigger/reference/note/) - the same recording, for the owner and for scripts.
- [`correct`](/rigger/reference/correct/) - what the `correct` tool does on the command line.
- [`resolve`](/rigger/reference/resolve/) - what the `resolve` tool does on the command line.
- [`event`](/rigger/reference/event/) - what the `event` tool does on the command line.
- [`go`](/rigger/reference/go/) - starting an assistant on what comes next.
