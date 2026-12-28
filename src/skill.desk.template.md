---
name: {{line}}
description: {{description}}
---

# {{line}}

One skill for every ticket of this desk. The record knows each one - what is asked, where it is worked, what was found and decided, what comes next; this skill only says how to ask it.

A ticket is a card here, and a card answers to its key, to a former key and to an alias, wherever a project would answer to its name: `rigger context ACME-123`. In a repository on a branch named after a ticket nothing has to be named at all: the folder is that ticket.

Called with words after its name (`/{{line}} ACME-123`), the first names the ticket.

When the request names no ticket - "what is next", "what came in", "get on with it" - ask the desk:

- `rigger today` - the morning: the card in hand, the order of the others with a reason to each, what waits for somebody, tickets with no card, trays with something to sort.
- `rigger queue` (the `queue` tool over MCP) - the order alone. The first card is the one to take.
- `rigger task incoming` - the tickets in the tracker's inbox, and which have no card.

Is there a card for it at all? `rigger task find "<words>"` (`task_find` over MCP) looks before another is made.

## The repositories

{{projects}}

## Start

1. A ticket with no card: `rigger task take <KEY>` makes one from kasl's inbox, and `rigger task new "<title>" --id <KEY>` by hand; with no `--id` it gets a key of its own until a tracker names it. A branch or a commit that carries the key ties the card to its repository; `rigger task link <KEY> <repository> --branch <name>` ties it by hand.
2. `rigger session start <KEY>` - takes the card in hand, opens the sitting and prints the packet: the ticket, the repositories and branches, the tray, what is known, the next step. Later on `rigger context <KEY>` prints it again. Over MCP it is the `context` tool with the key as its project. One ticket at a time: a sitting on another is closed by it.
3. What was brought for the ticket is in its tray: `rigger tray show <KEY>` lists it, `rigger tray fetch <KEY>` brings what its form names, `rigger tray video <FILE> <KEY>` cuts a recording into frames. The form is read first.
4. `rigger rules <repository>` - how the work is done there, when anything is written; `rigger context <repository>` - what is known of the repository as a whole.

## While working

- Record as it happens, on the ticket: `record_decision`, `record_finding`, `record_pitfall`, `record_change` over MCP with the key as `task`, or `rigger note <KEY> --kind <kind> "<text>"`. What is true of the repository whatever the ticket goes to the repository: `rigger note <repository> ...`.
- What proves wrong is put right in its place, not by a second record: `correct` over MCP, or `rigger correct <id> "<text>"`.
- The steps of a longer ticket are its plan: `record_plan`, or `rigger note <KEY> --kind plan "<text>"`.
- A question only the owner can settle: `ask_owner`, or `rigger ask <KEY> "<question>"`.
- Work that waits is said to wait: `rigger task freeze <KEY> --why "<why>"`, `rigger task snooze <KEY> --until <day>`. Either leaves the order until it is taken up again.
- `rigger gate <repository>` before a commit, when it has one.
- `rigger find "<query>"` - where something was found or decided, on every ticket at once; `rigger event <id>` reads any [id] whole.

## End

- Handed to another team: `rigger task handoff <KEY> --to <who>` writes the text from a form, for a tracker and for people; it sends nothing.
- Done: `rigger task close <KEY>`.
- Otherwise leave the next step: `set_next_step` with the key, or `rigger note <KEY> --kind next "<text>"`.

Then `rigger session end` - it says what the sitting held, commits included, and what is still missing.

Report to whoever asked for the work from `rigger session report`, not from memory: what this conversation has done on every ticket, and what waits for an answer. `rigger session recall` says in a page what it is in the middle of, when the beginning of it is gone.
