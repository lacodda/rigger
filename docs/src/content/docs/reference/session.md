---
title: session
description: Open and close a sitting, so that its events belong together and the next one knows where it started.
---

```
rigger session start [<project|card>] [--json]
rigger session draft [<project|card>] [--heading <TEXT>] [--json]
rigger session end [<project|card>] [--heading <TEXT>] [--diary <FILE>] [--entry <FILE>] [--remind] [--json]
rigger session report [<project|card>] [--since <DAY>] [--all] [--json]
rigger session recall [--json]
```

A session is one sitting, and everything recorded while it is open belongs to it.

Before this, an event knew its project and its day and nothing else, so "what did we do last time" could only be answered with a window of days — which is wrong in both directions. Two sittings in an evening became one blur; one spanning midnight became two. A session records the boundary instead of guessing at it.

## `session start`

```console
$ rigger session start sample
Session open on sample. Everything recorded now belongs to it.
How the work is done here: `rigger rules sample`

# sample
...
```

Under that comes the [context packet](/rigger/reference/context/), the same that `rigger context sample` prints (v0.63.0): whoever opens a sitting reads it next, every time, so one command gives both. The [rituals](/rigger/reference/rules/) stay a command of their own, for they can be as long as an answer may be.

Between the two stand the lessons more than one project has been taught, five at most, the most often met first (v0.65.0). A sitting that opens on one project is about to work with the same tools as the rest:

```
Met in more than one project, so look before stepping (`rigger find --again` has the rest):
  [214] gh run list -c accepts only the full hash; a short one gives an empty list · sample, widget
```

Nothing else has to change. [`note`](/rigger/reference/note/), `wish`, and the [MCP](/rigger/reference/mcp/) recording tools work exactly as before; the record applies the boundary itself.

For a project on GitHub it also asks how the [checks of its branches](/rigger/reference/sync/#the-checks-of-the-branches) stand, when the answer in the record is older than ten minutes, so that the packet under it says a red one.

The name may be left out, in which case it is the project the working directory sits in - or the nearest one above it.

Starting twice joins the sitting rather than splitting it:

```console
$ rigger session start sample
A session on sample is already open, since 2026-09-05T09:12:44Z.
...
```

An assistant that lost its place, or a hook that fired again, would otherwise orphan half its events under a session nobody ever ends.

### A session on a ticket

Where the work goes by [tickets](/rigger/guides/tickets/), a sitting is about a ticket, in as many repositories as the ticket touches (v0.71.0):

```console
$ rigger session start ACME-4131
Session open on ACME-4131. Everything recorded now belongs to it.
How the work is done in webapp: `rigger rules webapp`; what is known of it: `rigger context webapp`

# ACME-4131 · Export drops the footer
...
```

- In a repository on the ticket's branch the name may be left out, and [so it may](/rigger/reference/task/#named-where-a-project-is) above the repositories, where it is the card in hand.
- What is written against the card in it, and the commits that name the ticket, are the sitting's. So is what the same conversation writes about a repository.
- The card becomes the one in hand, and `active`; one that slept or was frozen is taken up.
- One ticket at a time: a conversation that opens a second one closes its sitting on the first, and says so. Another conversation keeps its own.
- The entry in the diary is headed by the ticket, so one diary tells of all of them.

### Work with no sitting open

An assistant ends its sitting, and is asked for one thing more. What it writes down then used to belong to no sitting, and no diary had it. Since v0.66.0 a decision, a finding, a pitfall, a change, a blocker or a release that an assistant records with no sitting open begins one, and the answer says so:

```console
$ rigger note sample "The reader drops the last row" --kind finding
Recorded a finding for sample [31]
  no session was open: one on sample began with this, and `rigger session end sample` closes it
```

A wish, a question or a line for the next session begins none, and nor does anything a person writes at a terminal of their own.

### What it wrote about a neighbour

A sitting on one project finds things about another: a defect in the library it uses, a wish to place. That is the work of the sitting that wrote it. An assistant names its conversation to every program it starts, so the record knows which sitting that is, whichever project the line is about, and whether or not somebody else has a sitting open there (v0.66.0).

The entry of the sitting lists them under **Соседям.**, a line each. To the neighbour they are news: its packet counts them among what was recorded [since its last session](/rigger/reference/context/#since-the-last-sitting).

### A sitting nobody closed

A window is closed, a machine goes to sleep, and a sitting stays open. Once nothing has been written in it for twelve hours it is over, and it ended when it was last written in: `session start` closes it as of that moment, leaves its entry in the diary and opens another, and so does the first thing an assistant writes down (v0.66.0). `session end` on such a sitting closes it as of the same moment.

Until then the next sitting joined it, and two days' work was one sitting with a night in the middle.

Under `--json` it prints the session and whether it was already open, without the packet - `context --json` gives that:

<!-- json: session start -->
| Field | Type | Meaning |
| --- | --- | --- |
| `session` | object | The open sitting. |
| `session.id` | integer | The session's id. |
| `session.project_id` | integer | The id of the project it belongs to. |
| `session.started_at` | string | When it opened, an RFC 3339 UTC moment. |
| `session.ended_at` | null | Always `null`: the sitting is open. |
| `card` | string or null | The card it is on, by its key; `null` for a sitting on a project. |
| `put_down` | string or null | The card whose sitting this conversation had open, and that was closed for this one. |
| `already_open` | boolean | `true` when a sitting was already open and this call joined it. |
| `forgotten_until` | string or null | When the sitting before was last written in, an RFC 3339 UTC moment, if it had been [left open](#a-sitting-nobody-closed) and was closed by this; `null` otherwise. |
| `kasl` | object or null | What kasl made of being told about the sitting; `null` when it was open already, and kasl had been told. |
| `kasl.state` | string | `taken` (kasl took it), `absent` (no kasl, or one that does not know `focus`) or `refused` (kasl said no; its first line follows in `kasl.said`). |
| `kasl.said` | string | Only when `refused`: the first line kasl said. |

### Told to kasl

kasl measures the working day; rigger knows what the day was spent on. When a sitting opens, rigger tells [kasl](https://github.com/lacodda/kasl) what it is about, and when it closes, that the interval is over - so the time and the work are one truth, and kasl's report names the stage:

```
kasl focus start "sample v0.3.0 · Search" --from rigger
kasl focus stop --from rigger
```

`--from rigger` lets kasl close only what rigger opened, so a focus started by hand is not ended by an assistant's session. Joining a sitting already open tells kasl nothing - it is not a second interval.

Without kasl, or with a kasl that does not know `focus` yet, this is silence: the session opens and closes exactly as it did, and nothing is printed. `--json` says what came of it under `kasl` - `taken`, `absent`, or `refused` with the first line kasl said. kasl is given five seconds to answer; a time tracker checking for its own update does not hold a session up. `RIGGER_KASL` names another kasl to run, and is the only way a record kept under `RIGGER_DATA_DIR` reaches one at all.

## `session end`

```console
$ rigger session end sample
Session on sample closed, open since 2026-09-05T09:12:44Z.

recorded 1 decision, 1 change
next: ship the retro next
brought the hub up to date: План.md, Дневник.md
```

The chronicle [`sync`](/rigger/reference/sync/) reads out of commit messages is not counted: it is what git already says, and counting it would make any session that happened to run `sync` look productive.

Under `--json` it prints the sitting's summary, then what came of closing it:

<!-- json: session end, session draft -->
| Field | Type | Meaning |
| --- | --- | --- |
| `session` | object | What the sitting turned out to hold. |
| `session.project` | string | The project's name. |
| `session.session` | integer | The session's id. |
| `session.started_at` | string | When it opened, an RFC 3339 UTC moment. |
| `session.ended_at` | string | When it closed (or, for a draft, the moment the draft was made), an RFC 3339 UTC moment. |
| `session.decisions` | array | Decisions recorded during the sitting. |
| `session.decisions[]` | string | One decision. |
| `session.findings` | array | Findings recorded during the sitting. |
| `session.findings[]` | string | One finding. |
| `session.pitfalls` | array | Pitfalls recorded during the sitting. |
| `session.pitfalls[]` | string | One pitfall. |
| `session.changes` | array | Changes recorded during the sitting. |
| `session.changes[]` | string | One change. |
| `session.questions` | array | Questions raised for the owner during the sitting. |
| `session.questions[]` | string | One question. |
| `session.next_step` | object or null | The line the next session starts from; `null` when none was ever set. |
| `session.next_step.text` | string | The line. |
| `session.next_step.day` | string | The day it was left, `YYYY-MM-DD`. |
| `session.next_step.shipped_since` | array | The versions that have gone out since, the earliest first. |
| `session.next_step.shipped_since[]` | string | One version. |
| `session.to_neighbours` | array | What the sitting [wrote about other projects](#what-it-wrote-about-a-neighbour). |
| `session.to_neighbours[]` | object | One thing. |
| `session.to_neighbours[].id` | integer | Its id, which `rigger event` reads it by. |
| `session.to_neighbours[].project` | string | The project it is about. |
| `session.to_neighbours[].kind` | string | What it is: `decision`, `finding`, `wish` and the rest. |
| `session.to_neighbours[].body` | string | The text. |
| `session.shipped` | array | Versions whose tags landed inside the sitting. |
| `session.shipped[]` | string | One version. |
| `session.state` | array | What the sitting said about where the work stands: the [state lines](/rigger/reference/note/) written while it was open, oldest first. |
| `session.state[]` | string | One state line. |
| `session.tasks_closed` | array | Tasks closed while the sitting was open. |
| `session.tasks_closed[]` | string | One task title. |
| `session.commits` | array | Commits made while the sitting was open. |
| `session.commits[]` | string | One commit's subject line. |

<!-- json: session end -->
| Field | Type | Meaning |
| --- | --- | --- |
| `missing` | array | What the ritual would have asked for and did not get, as sentences; empty when nothing is missing. |
| `missing[]` | string | One reminder. |
| `diary` | string or null | The diary file the entry was written to with `--diary`; `null` without it. |
| `hub` | object | What bringing the project's hub up to date did; both lists are empty for a project with no hub. |
| `hub.written` | array | Files of the hub written again because the record had moved on since it last wrote them. |
| `hub.written[]` | string | One file, relative to the hub. |
| `hub.edited` | array | Files left as they were because somebody has written in them since the record did. |
| `hub.edited[]` | string | One file, relative to the hub. |
| `backup` | string or null | The backup file taken at close; `null` when today's or a recent copy already exists, or the copy failed. |
| `elsewhere` | object or null | The [second place](/rigger/reference/backup/#the-second-place) a copy went to; `null` when the profile names none, or it has one of today. |
| `elsewhere.folder` | string | This record's folder in it. |
| `elsewhere.path` | string or null | The copy put there; `null` when it could not be. |
| `elsewhere.error` | string or null | Why it could not; `null` when it is there. |
| `on_session_end` | object or null | What the project's closing command came to; `null` when the project has none. |
| `on_session_end.command` | string | The command that ran. |
| `on_session_end.passed` | boolean | Whether it came back green. |
| `on_session_end.verdict` | string | How it ended, in a line. |
| `kasl` | object | What kasl made of being told about the sitting. |
| `kasl.state` | string | `taken` (kasl took it), `absent` (no kasl, or one that does not know `focus`) or `refused` (kasl said no; its first line follows in `kasl.said`). |
| `kasl.said` | string | Only when `refused`: the first line kasl said. |

## What the ritual asks for

The end-of-session ritual has always been a list in a skill file that the assistant had to remember at exactly the moment it was running out of context — which is when it is least likely to remember anything. `end` checks the two things that list names - a next step and a reason - and says so when they are missing:

```console
$ rigger session end sample
Session on sample closed, open since 2026-09-05T11:40:02Z.

recorded 1 change

The ritual asks for:
  changes but no decision, finding or pitfall - nothing says why
```

Work with nothing written down about why is work the record cannot explain later. A sitting that only reasoned is not asked to justify itself — the check looks for changes without reasoning, not for reasoning without changes.

A next step has to be this sitting's own: one left by an earlier sitting says nothing of the work just done, and is asked for again (v0.66.0).

This is not a gate: the session closes either way. rigger reports; what to do about it is yours.

## The entry it leaves

**Сделано.** is what the sitting did: the tasks it closed, the changes it recorded, and its commits, each said once - a change recorded by hand usually repeats the commit it describes. The project's repository is read first, so a commit made in the sitting is in the entry even if nobody ran [`sync`](/rigger/reference/sync/).

**Где стоит.** comes before it: the [state lines](/rigger/reference/note/) the sitting wrote, so that where a stage began is read beside the work that followed. A state line written while a sitting is open belongs to it, as an event does; one read in from a hub belongs to no sitting.

### Which commits are the sitting's

A commit is git's, not the record's, so it carries no sitting of its own. Since v0.47.0 a commit [`sync`](/rigger/reference/sync/) reads while a sitting is open belongs to that sitting - if it was made after the project's sitting before it ended, or, with none before it, after this one began. A commit made between two sittings is nearly always the work the second one goes on with, and a window of time gave it to neither. Older commits are history: so is everything the very first read of a repository finds, however recently it was made.

The window - from the second the sitting began to the second it ended, both included - still stands in for a commit read when no sitting was open. A commit given to one sitting is never counted in another. Tasks closed and versions shipped are held by the same window, its first second included: moments are kept to the second, and [`go`](/rigger/reference/go/) opens a sitting and starts the assistant at once.

### `session draft`

The entry is composed, and the assistant is the one who knows what the day meant. So before closing, it reads the draft:

```console
$ rigger session draft sample --heading "v0.3.0 «Search»"
## 2026-09-22 · v0.3.0 «Search»

**Сделано.**

- full-text index
- feat(search): rank by relevance

**Решения.**

- the index is external-content, so text is stored once

**Следующий шаг.** the query language
```

edits it - a list of what happened, rather than a blank page - and hands the edited text back:

```console
$ rigger session end sample --heading "v0.3.0 «Search»" --entry entry.md
```

`--entry` takes a file, or `-` for standard input. The edited entry replaces the composed one in the record and in the file alike. Its own `## ` heading is the heading - in the record and in the hub's diary, whatever `--heading` said; one without a heading line gets the heading a composed entry would have had, the day and `--heading`. It is read before the sitting closes, so an entry that cannot be read leaves the session open to try again rather than closed without its diary.

Until v0.31.0 the heading came from two places: the file got the one the entry's text carried, the record one made from `--heading`. After any sitting that gave one and not the other, the hub's diary read differently from the record it was generated from, and `doctor --hubs` called the file edited.

Under `--json` it prints the same `session` summary as `end`, then the entry:

<!-- json: session draft -->
| Field | Type | Meaning |
| --- | --- | --- |
| `done` | array | What the sitting did, once each: closed tasks, changes and commits. |
| `done[]` | string | One line of it. |
| `entry` | string | The diary entry the sitting would leave, in Markdown, starting with a `## ` heading. |

### In the record

The sitting's entry goes into the record whatever else happens to it, dated the day the session ended. A hub written from the record reads its diary from there - in the rule and spacing the diary already uses between its entries. Before this, `end` could only append to a file, and once that file was generated the entry went into a file the next export rewrote without it.

### The hub, kept up

Since v0.31.0 `end` then brings the project's hub up to date itself, wherever that loses nothing. The record notes what it last wrote into each file of the hub; a file still exactly that is written again from the record, and the entry is at the top of `Дневник.md` without anybody running [`export`](/rigger/reference/export/). A file somebody has written in since is left as it is, and named:

```console
$ rigger session end sample
...
brought the hub up to date: Дневник.md

The ritual asks for:
  the hub holds edits the record has not seen (Изменения.md): `rigger import sample --hub <dir>` takes them in, `rigger export` discards them
```

A file the hub does not have is not made - a hub that keeps no rituals file has not asked for one - and a file the record has no note of yet is left for [`doctor --hubs`](/rigger/reference/doctor/#hubs---hubs) to raise. A hub that cannot be written does not fail the close: the session is already ended, and the line says why the hub was left.

## `session report`

A conversation with an assistant that goes on for hours is many sittings, over several projects, and it ends with a report to whoever ordered the work. By then the assistant has been cut down to a summary of itself many times over, and writes from what is left: a version that went out is not named, and a question that waits for an answer is not said to wait. The record saw all of it, and says it (v0.67.0):

```console
$ rigger session report
What this conversation has done since 2027-01-04, over 3 sessions.

sample
  waits for the owner
    [212] to look at, asked now · Is the icon to stay?
  shipped v0.3.0 · Search, 2027-01-04
    - a sheet is searched by its words
    - what is found is shown in its place
  in the works: v0.4.0 · Export, 2 tasks left
    - a chart is written to a file
  decided
    [209] The index is external-content, so text is stored once
  found
    [211] pitfall · A merged cell has one address and four corners
  next: v0.5.0 · Import

(Any [id] above reads whole with `rigger event <id>`.)
```

What waits for an answer comes first in each project, asked in this conversation or before it. Then the versions the work went into - gone out, waiting for their release, in the works - each with what was done in it; then what was decided, found and wished for. It is what a report is written from, not the report: which of nine decisions somebody else has to know of is a thing the assistant judges.

At a desk the [tickets](#a-session-on-a-ticket) come first, each with its status, where it is worked, its commits, what was decided and found, what waits and the next step (v0.71.0).

A project or a card named tells of that one alone, and `--since` of the days from one on, for a conversation that has reported once already. `--all` tells of everybody's work and not of this conversation's, from today unless `--since` says from when; so does the command in a terminal of your own, where there is no conversation to ask about.

A version belongs to the conversation that opened the last sitting on its project before it went out: a tag lands minutes after its release was started, and the sitting may be closed by then.

`session end` names this command when the conversation has been more than one sitting.

<!-- json: session report -->
| Field | Type | Meaning |
| --- | --- | --- |
| `conversation` | boolean | `true` for one conversation's work, `false` for everybody's. |
| `since` | string | The day it is told from, `YYYY-MM-DD`. |
| `sessions` | integer | How many sittings it covers. |
| `projects` | array | The projects something was done on. |
| `projects[]` | object | One project. |
| `projects[].project` | string | Its name. |
| `projects[].versions` | array | The versions the work went into: those gone out, then those that are not, each in the order of the plan. |
| `projects[].versions[]` | object | One version. |
| `projects[].versions[].version` | string or null | Its number; `null` for tasks that are in no version. |
| `projects[].versions[].title` | string or null | Its title. |
| `projects[].versions[].state` | string | `shipped`, `assembled` (nothing is left of it but its release) or `building`. |
| `projects[].versions[].day` | string or null | The day it went out. |
| `projects[].versions[].done` | array | What was done in it: all of it for a version that went out, else the tasks closed in this stretch. |
| `projects[].versions[].done[]` | string | One task, by its first words. |
| `projects[].versions[].left` | integer | Tasks still open in it. |
| `projects[].decided` | array | Decisions. |
| `projects[].decided[]` | object | One, as `id`, `kind` and `says`. |
| `projects[].decided[].id` | integer | Its id, which [`event`](/rigger/reference/event/) reads it by. |
| `projects[].decided[].kind` | string | `decision`. |
| `projects[].decided[].says` | string | Its first words. |
| `projects[].found` | array | Findings and pitfalls. |
| `projects[].found[]` | object | One, in the same shape. |
| `projects[].found[].id` | integer | Its id. |
| `projects[].found[].kind` | string | `finding` or `pitfall`. |
| `projects[].found[].says` | string | Its first words. |
| `projects[].wished` | array | Wishes written down for its plan. |
| `projects[].wished[]` | object | One, in the same shape. |
| `projects[].wished[].id` | integer | Its id. |
| `projects[].wished[].kind` | string | `wish`. |
| `projects[].wished[].says` | string | Its first words. |
| `projects[].waiting` | array | Everything its owner is asked, whenever it was asked. |
| `projects[].waiting[]` | object | One question. |
| `projects[].waiting[].id` | integer | Its id. |
| `projects[].waiting[].kind` | string | What it asks for: `decide`, `look`, `give` or `check`. |
| `projects[].waiting[].says` | string | Its subject. |
| `projects[].waiting[].asked_now` | boolean | Whether it was asked in this stretch. |
| `projects[].blocked` | array | What blocks its release. |
| `projects[].blocked[]` | object | One, in the shape of a decision. |
| `projects[].blocked[].id` | integer | Its id. |
| `projects[].blocked[].kind` | string | `blocker`. |
| `projects[].blocked[].says` | string | Its first words. |
| `projects[].next` | object or null | The version its plan goes on with, when none of the above is it. |
| `projects[].next.version` | string | Its number. |
| `projects[].next.title` | string or null | Its title. |
| `cards` | array | The [tickets](#a-session-on-a-ticket) something was done on. |
| `cards[]` | object | One card. |
| `cards[].card` | string | Its key. |
| `cards[].title` | string | Its title. |
| `cards[].status` | string | Its [status](/rigger/reference/task/#statuses) now. |
| `cards[].worked_in` | array | Where it is worked. |
| `cards[].worked_in[]` | string | A repository, and the branch when one is known: `webapp on fix/ACME-4131-footer`. |
| `cards[].commits` | array | The commits of this stretch that name it, the oldest first. |
| `cards[].commits[]` | string | One commit's subject. |
| `cards[].decided` | array | Decisions, in the shape of a project's. |
| `cards[].decided[]` | object | One. |
| `cards[].decided[].id` | integer | Its id. |
| `cards[].decided[].kind` | string | `decision`. |
| `cards[].decided[].says` | string | Its first words. |
| `cards[].found` | array | Findings and pitfalls. |
| `cards[].found[]` | object | One. |
| `cards[].found[].id` | integer | Its id. |
| `cards[].found[].kind` | string | `finding` or `pitfall`. |
| `cards[].found[].says` | string | Its first words. |
| `cards[].waiting` | array | Everything the owner is asked about it. |
| `cards[].waiting[]` | object | One question. |
| `cards[].waiting[].id` | integer | Its id. |
| `cards[].waiting[].kind` | string | `decide`, `look`, `give` or `check`. |
| `cards[].waiting[].says` | string | Its subject. |
| `cards[].waiting[].asked_now` | boolean | Whether it was asked in this stretch. |
| `cards[].next_step` | object or null | The line left for its next session. |
| `cards[].next_step.text` | string | The line. |
| `cards[].next_step.day` | string | The day it was left. |
| `cards[].next_step.shipped_since` | array | Always empty: a card makes no releases. |

## `session recall`

When a conversation grows past what the assistant can hold, the beginning of it is cut off and a summary put in its place. The packet it began with goes, and the rules of the house with it. Told nothing, an assistant goes on from the summary, and seldom reads the packet again.

`session recall` says in a page what the conversation is in the middle of (v0.67.0). [`rigger connect`](/rigger/reference/connect/) has Claude Code and Codex run it by themselves at such a moment and hand over what it prints:

```console
$ rigger session recall
From rigger, the record of the projects: what this conversation is in the middle of, whatever its summary left out.

sample · a session is open since 2027-01-04
  in the works: v0.4.0 · Export, 1 task done, 2 open
    [31] a sheet is written to a file
    [32] the charts go with it
  gone out in this conversation: v0.3.0
  waits for the owner
    [212] to look at, asked now · Is the icon to stay?
  last written down
    [211] pitfall · A merged cell has one address and four corners
    [209] decision · The index is external-content, so text is stored once

Earlier in it: widget, v0.7.0 to v0.9.0 (3 releases)

All it did, for the report at its end: `rigger session report`. How the work is done: `rigger rules <project>`. An [id] reads whole with `rigger event <id>`.
```

It tells of the projects whose sittings the conversation has open, and of the one it was at last; the others are named. A hook has nine thousand characters to say it in: Claude Code cuts what is longer, wherever that falls.

The hook is told which conversation it is, so it works from a folder that is no project as well as from the project's own. A conversation the record does not know - and most are about something else - is told nothing.

<!-- json: session recall -->
| Field | Type | Meaning |
| --- | --- | --- |
| `projects` | array | The projects it is at. The whole document is `null` when the record knows nothing of the conversation. |
| `projects[]` | object | One project. |
| `projects[].project` | string | Its name. |
| `projects[].open_since` | string or null | When its open sitting began, an RFC 3339 UTC moment; `null` when it is closed. |
| `projects[].building` | object or null | The version being built. |
| `projects[].building.version` | string | Its number. |
| `projects[].building.title` | string or null | Its title. |
| `projects[].building.done` | integer | How many of its tasks are done. |
| `projects[].building.open` | array | Its open tasks. |
| `projects[].building.open[]` | object | One task. |
| `projects[].building.open[].id` | integer | Its id. |
| `projects[].building.open[].title` | string | Its first words. |
| `projects[].assembled` | array | Versions with nothing left but their release. |
| `projects[].assembled[]` | string | One, by number and title. |
| `projects[].shipped` | array | Versions this conversation has put out. |
| `projects[].shipped[]` | string | One version. |
| `projects[].waiting` | array | What its owner is asked, in the shape [`report`](#session-report) has. |
| `projects[].waiting[]` | object | One question. |
| `projects[].waiting[].id` | integer | Its id. |
| `projects[].waiting[].kind` | string | `decide`, `look`, `give` or `check`. |
| `projects[].waiting[].says` | string | Its subject. |
| `projects[].waiting[].asked_now` | boolean | Whether this conversation asked it. |
| `projects[].written` | array | The last things it wrote down, the newest first. |
| `projects[].written[]` | object | One. |
| `projects[].written[].id` | integer | Its id. |
| `projects[].written[].kind` | string | `decision`, `finding`, `pitfall`, `blocker`, `question` or `wish`. |
| `projects[].written[].says` | string | Its first words. |
| `projects[].next_step` | object or null | The line it left for the next session; `null` when it has left none. |
| `projects[].next_step.text` | string | The line. |
| `projects[].next_step.day` | string | The day it was left. |
| `projects[].next_step.shipped_since` | array | The versions that have gone out since. |
| `projects[].next_step.shipped_since[]` | string | One version. |
| `cards` | array | The tickets it is at, in the shape [`report`](#session-report) has. |
| `cards[]` | object | One card. |
| `cards[].open_since` | string or null | When its open sitting began, an RFC 3339 UTC moment; `null` when it is closed. |
| `cards[].card` | string | Its key. |
| `cards[].title` | string | Its title. |
| `cards[].status` | string | Its status now. |
| `cards[].worked_in` | array | Where it is worked. |
| `cards[].worked_in[]` | string | A repository, and the branch when one is known. |
| `cards[].commits` | array | The commits of this conversation that name it. |
| `cards[].commits[]` | string | One commit's subject. |
| `cards[].decided` | array | Decisions. |
| `cards[].decided[]` | object | One. |
| `cards[].decided[].id` | integer | Its id. |
| `cards[].decided[].kind` | string | `decision`. |
| `cards[].decided[].says` | string | Its first words. |
| `cards[].found` | array | Findings and pitfalls. |
| `cards[].found[]` | object | One. |
| `cards[].found[].id` | integer | Its id. |
| `cards[].found[].kind` | string | `finding` or `pitfall`. |
| `cards[].found[].says` | string | Its first words. |
| `cards[].waiting` | array | What the owner is asked about it. |
| `cards[].waiting[]` | object | One question. |
| `cards[].waiting[].id` | integer | Its id. |
| `cards[].waiting[].kind` | string | `decide`, `look`, `give` or `check`. |
| `cards[].waiting[].says` | string | Its subject. |
| `cards[].waiting[].asked_now` | boolean | Whether this conversation asked it. |
| `cards[].next_step` | object or null | The line left for its next session. |
| `cards[].next_step.text` | string | The line. |
| `cards[].next_step.day` | string | The day it was left. |
| `cards[].next_step.shipped_since` | array | Always empty: a card makes no releases. |
| `earlier` | array | What else it worked on. |
| `earlier[]` | object | One project. |
| `earlier[].project` | string | Its name. |
| `earlier[].shipped` | array | Versions of it this conversation has put out. |
| `earlier[].shipped[]` | string | One version. |

## `--diary`

For a diary the record does not write. A diary kept by hand gets the entry at the top, newest first, under whatever preamble the file already has, with the heading the record holds:

```markdown
# Дневник работы

Одна запись на сессию, новые сверху.

---

## 2026-09-05 · v0.13.0 «Сессии»

**Сделано.**

- разрез витрины по дням

**Грабли.**

- мутация поймала слабый тест

**Следующий шаг.** ship the retro next
```

`--heading` names the entry; without one it is titled by its day alone. A file that does not exist yet is created rather than being a reason to fail at the end of a session.

A generated diary is not appended to: an entry added by hand there is an edit, and before v0.31.0 every sitting that did it left the hub's diary differing from the record. The hub's own diary is brought up to date with the rest of the hub, as above; any other generated diary says at its top that edits there are overwritten, and is written whole from the record.

The entry is the session's **own sentences, arranged** — rigger has no opinion about the day, and inventing one would put words in your diary that nobody said. Empty sections are left out rather than printed as bare headings.

## `--remind`

For a hook. Says nothing unless something is missing, and treats "no session was open" as ordinary rather than as a failure:

```console
$ rigger session end sample --remind
Session on sample closed - 1 event:
  changes but no decision, finding or pitfall - nothing says why
```

A reminder that fires on every stop is a reminder nobody reads.

Not every stop is the end of a sitting, and `--remind` leaves three kinds open, saying nothing:

- **A turn handed back to wait.** An assistant that starts a long run in the background - a test suite, a mutation run, a release - hands the turn back and is woken when the run finishes. Claude Code tells its hook so on standard input: the `background_tasks` still in flight, and the `session_crons` it scheduled. A turn that ends with either is a pause. Until v0.47.0 the hook closed the sitting there, and everything written after the wait - the release included - belonged to no sitting, while the [queue](/rigger/reference/queue/) saw the project free.
- **A sitting [`go`](/rigger/reference/go/#who-is-at-a-sitting) holds.** The assistant `go` started is at work in it until it exits, and `go` closes the sitting then.
- **A sitting an assistant's [`rigger mcp`](/rigger/reference/mcp/#the-sitting-it-holds) holds.** An assistant started without `go` keeps its MCP server running for as long as it runs, and the server holds the sitting of the project it was started in - one opened before it started, or by `session start` while it runs. The server closes the sitting when the assistant exits. Until v0.51.0 nothing held such a sitting, the hook closed it at the end of the first turn, and everything a conversation wrote after that belonged to no sitting.

Standard input is read only when it is not a terminal, and for two seconds at most: a person who typed the command is not a hook.

## As hooks

An assistant runs a command of yours at the end of every turn. Pointing that at `session end --remind` is what makes the ritual stop depending on the assistant remembering it. In Claude Code the moment is called `Stop`:

```json
{
  "hooks": {
    "Stop": [
      { "hooks": [{ "type": "command", "command": "rigger session end --remind" }] }
    ],
    "SessionStart": [
      { "matcher": "compact|resume", "hooks": [{ "type": "command", "command": "rigger session recall" }] }
    ]
  }
}
```

in `~/.claude/settings.json`. `Stop` takes no `matcher` - it fires every time, and `--remind` tells a pause from an end (see [above](#--remind)). `SessionStart` is the moment a conversation begins, is taken up again, or goes on from a summary of itself; the last two are when it has something to be [reminded of](#session-recall).

[`rigger connect`](/rigger/reference/connect/) writes both entries, and the installers run it, so a fresh install has a record that closes its own sittings. The rest of the file stays as you wrote it, and nothing is added where an entry naming the command is already there.

Codex and Gemini CLI are configured in the same shape, in files of their own (v0.70.0): `Stop` and `SessionEnd` in `~/.codex/hooks.json`, `AfterAgent` in `~/.gemini/settings.json`. Codex stops its MCP servers without a word when it closes, so its `SessionEnd` closes the sitting that server held; and it runs no hook you have not [looked at](/rigger/reference/connect/#what-differs).

What the hook has to say it prints as `{"systemMessage": "..."}`, which each of the three shows to you. Run by hand, `--remind` prints the same in plain words.

The first names no project, because the hook has none to give: it is handed a working directory and nothing else. It runs **in** the project, and the record already knows every project by its path, so the directory is the name. Directories above are searched too, since a session ends wherever the last command left the shell rather than at the checkout's root.

The hook is a binary, not a script. Corporate Windows machines forbid PowerShell scripts through the execution policy, and a hook calling a `.ps1` stops working without a clear error.

:::caution[Exit codes matter more than usual here]
A `Stop` hook that exits **2** refuses the stop and holds the assistant's turn open. rigger therefore never exits 2 - a usage error is exit 1 like any other failure, so a mistyped hook, or a rigger too old to know the subcommand, is simply ignored rather than wedging every session.

This was found by installing the hook and running it: the rigger on the PATH was one release behind, and `rigger session end --remind` exited 2.
:::

## What the packet gains

The [context packet](/rigger/reference/context/) opens with a line saying where the last sitting stopped and what has happened since:

```
Last session ended earlier today: 2 events recorded, 1 change committed
```

The question an assistant returning to a project actually has is not "what has been going on" but "what changed while I was away", and without this line every session re-reads the same history unable to tell which part of it is new. When nothing has happened since, it says so — which tells the reader that the events below are all from before.

Commits are counted apart from recorded events, because most of what happens to a project is commits, and the two are missed in different ways.

## It insures the record

The record is one file, and a sitting that has just been written down is the work most worth insuring. So `session end` takes a [backup](/rigger/reference/backup/) when the newest copy predates today:

```console
$ rigger session end rigger
Session on rigger closed, open since 2026-09-15T08:02:11Z.
...
copied the database to ...\rigger.v55-20270104-120253.bak.gz
and to    D:\copies\line-7cfe8835\rigger.v55-20270104-120253.bak.gz
```

The second line is there when the profile names a [second place](/rigger/reference/backup/#the-second-place), and a place out of reach is said and holds nothing up.

A second sitting on the same day does not take another: today's copy is insurance enough. A sitting nobody ended has its copy taken when the next one [closes it](#a-sitting-nobody-closed). The copy is taken on every path a session can close by, including `--json` and the Stop hook - a step that only runs when someone remembers it is the step that stops happening.

A copy that cannot be written is reported on stderr but does not fail the close: the session has already ended, and an error there would invite a second `end` on a record that has none open. It goes on [being said](/rigger/reference/backup/#a-copy-that-was-not-taken) until there is one.

## The code, read again

A sitting that ends is when the code has just changed and nobody is waiting, so that is when [nooma](https://github.com/lacodda/nooma), where it is installed, brings its index of the repository up to date (v0.55.0). The next [packet](/rigger/reference/context/#the-code) then says what the modules are without reading anything. It runs after everything is printed: a moment as a rule, up to half a minute the first time in a large repository, and never more than two. Nothing is said of it, and without nooma nothing happens. `RIGGER_NOOMA` names another nooma to run, and is the only way a record kept under `RIGGER_DATA_DIR` reaches one at all.

## What a project does when a sitting ends

Some projects end a session by doing something: publishing what was written, running a linter over it, pushing a stand. [`project set --on-session-end`](/rigger/reference/project/) states it once, and `session end` runs it after the sitting is written down, records the outcome as a change, and says how it went:

```console
$ rigger session end gadget
Session on gadget closed, open since 2026-09-19T08:12:04Z.
...
pnpm publish:pages: green in 6 seconds
```

A red result does not fail the close - the session is already over and already recorded - but it is listed among what the ritual still asks for, so it is not something the next sitting discovers for itself.

## Related

- [`context`](/rigger/reference/context/) - the packet a session starts from.
- [`project`](/rigger/reference/project/) - `--on-session-end` sets what a closing sitting runs.
- [`note`](/rigger/reference/note/) - what a session fills with.
- [`digest`](/rigger/reference/digest/) - the same question over days rather than sittings.
- [`go`](/rigger/reference/go/) - starting an assistant on what comes next, with a sitting open from the first moment.
- [`backup`](/rigger/reference/backup/) - the copy its end takes.
