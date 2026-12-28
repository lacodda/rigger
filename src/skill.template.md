---
name: {{line}}
description: {{description}}
---

# {{line}}

One skill for every project of the line. The record knows where each one stands and how the work is done there; this skill only says how to ask it.

Name the project in the request, or work in its directory - every path below is recorded, and `rigger` finds the project from the working directory when no name is given.

Called with words after its name (`/{{line}} sample release`), the first names the project and the second a ritual in `rigger rules <project>`: run that ritual whole.

When the request names no project - "what is next", "get on with the line" - `rigger queue` (the `queue` tool over MCP) names one: the first project in the order, the stage it is on, and the reason it comes first. Take that project for one turn, starting below. A turn is one theme of the stage - a task of it, or the few that belong together - closed and pushed with its checks green; the turn that closes the stage's last task makes the release too. When the owner says to raise or lower a project, `set_priority` changes its weight; when one cannot wait for its turn, `move_first` puts it first.

## The projects

{{projects}}

## Start

1. `rigger session start <project>` - opens the sitting and prints the packet: the current stage, what waits on the owner, the gate, recent events, the next step. Later on `rigger context <project>` prints it again. Over MCP it is the `context` tool, and `start session` is the prompt that opens a sitting with it.
2. `rigger rules <project>` - how the work is done: the rituals of the line, and the ones only that project states about itself. Longer than one answer, they come in parts, and the first names the command for each of the others: read them all. One thing out of them: `rigger rules <project> <words>`.

## While working

- Record as it happens, never afterwards: `record_decision`, `record_finding`, `record_pitfall`, `record_change` over MCP, or `rigger note <project> --kind <kind> "<text>"`.
- What proves wrong is put right in its place, not by a second record: `correct` over MCP, or `rigger correct <id> "<text>"`.
- A question only the owner can settle goes to `ask_owner`; something wanted later, to `wish`.
- Something out of reach that stops the tag - a missing key, a pipeline red for reasons outside the project, someone else's broken service - goes to `record_blocker` with whom it waits for, `owner` or `service`, and the queue goes on without the project. Hard, long or unclear is not a blocker.
- A task of the stage is closed with `close_task`, not by editing the plan: a hub is written from the record by `rigger export`, and an edit there is overwritten.
- `rigger gate <project>` before a commit; it exits non-zero when the gate is red.
- A project the table calls a folder is files with no repository: there are no commits, tags or gate in it, and git is never asked about it.
- `rigger show <project>` - the project's screen: what it is, where it stands, what it has written down.
- `rigger find "<query>"` - where something was decided, across every project at once; with no word, the newest events, narrowed by `--project`, `--kind` and `--since`; `--whole` reads what it finds at once. `rigger event <id>` reads any [id] whole - from the packet, the queue or a search.

## End

Leave the next session a line with `set_next_step`, then `rigger session end <project>` - it says what the sitting held and what the ritual still asks for.

Report to whoever asked for the work from `rigger session report`, not from memory: what this conversation has done over all its sittings and projects, and what waits for an answer. `rigger session recall` says in a page what it is in the middle of, when the beginning of it is gone.
