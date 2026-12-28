---
title: inbox
description: Every question waiting for your answer, across all projects.
---

```
rigger inbox [PROJECT] [--at <PLACE>] [--md <FILE>] [--json]
```

The queue of questions waiting on you, gathered from every project at once. Until this, they were never in one place - they sat in each project's notes, and a question could wait weeks because nobody was looking at that file.

```console
$ rigger inbox
6 questions in 3 projects

alpha        [  1] 2026-09-04  Place in the queue
             [  2] 2026-09-04  Sign the binaries?
beta         [  3] 2026-09-04  Place in the queue
             [  4] 2026-09-04  Sign the binaries?
gamma        [  5] 2026-09-04  Place in the queue
             [  6] 2026-09-04  Sign the binaries?

Asked by several projects - one answer settles each group:
  Place in the queue — alpha, beta, gamma
  Sign the binaries? — alpha, beta, gamma

Answer one with: rigger resolve <id> "<answer>"
```

Oldest first: what has waited longest is what is most overdue. Questions of one project in a row share its name.

## By what is asked

A choice takes a minute and a week of use does not, so questions of different [kinds](/rigger/reference/ask/#kinds) stand apart, and each shows what it was asked with: the answers to choose from, the advice, what an answer opens, where the mockup is (v0.56.0).

```console
$ rigger inbox
3 questions in 2 projects

To decide
sample       [  7] 2026-09-22  Sign the archives?  due 2026-09-25
                   1. Pay for a key  2. Live with the warning
                   advice: the warning, until people come
                   opens: the installer of v0.9.0

To look at
widget       [ 12] 2026-09-23  The mockup of 'The inbox'
                   https://example.com/m

To give
sample       [  9] 2026-09-22  The key of the registry

Answer one with: rigger resolve <id> "<answer>", or --option <n>
```

A question the owner [put off](/rigger/reference/resolve/#not-now) is not in the list until its day; the last line counts those.

## In one place

A question asked [with a place](/rigger/reference/ask/#where-it-is-answered) waits for the owner to be there, and stands apart from what can be answered from the list (v0.68.0):

```console
At work machine
sample       [ 14] 2026-09-22  Does the installer run on the locked-down machine?
widget       [ 16] 2026-09-23  Which rules does the inbox need there?
```

`--at` gives the questions of one place, every one of them whole, and nothing beside them: what to do now, for whoever sat down there.

A place where a check is needed is often one the record is not at. `--md` writes the questions whole into a markdown file, to read on a phone or to send along:

```console
$ rigger inbox --at "work machine" --md work.md
Added 2 questions to work.md
```

They stand in the file between two marks, as [`digest --md`](/rigger/reference/digest/) puts its own, so writing them again replaces them and leaves the rest of the note alone. Without `--at` it writes every question that waits.

## What waits for you and holds a tag

Above the questions stand the [blockers](/rigger/reference/go/#when-something-out-of-reach-stops-the-tag) that wait for the owner (v0.55.0). By the line's rules a question holds nothing up; one of these does, so each says how long it has stood and which version's tag it holds:

```console
$ rigger inbox
2 blockers wait for you, and the tags with them

widget       [  7] 2026-11-07  A month of daily use  47 days, holds v1.0.0
gadget       [  9] 2026-11-10  Read one on the road  44 days, holds v1.0.0

Clear one once it is done: rigger resolve <id>
```

The number of days is red from the third, for a person at a terminal. A blocker that waits for a service is not here: that is for the [queue](/rigger/reference/queue/) to look at again.

## A question past its day

A question asked with a day ([`ask --due`](/rigger/reference/ask/#the-day-it-is-due)) carries it at the end of its line, and once the day has gone the line says so - in red, for a person at a terminal:

```console
$ rigger inbox
2 questions in 1 project, 1 overdue

sample       [  7] 2026-09-18  Which registry goes first?  overdue since 2026-09-21
             [  8] 2026-09-22  Which icon?  due 2026-10-22
```

`--json` carries `due` and `overdue` on every question, read against today when the inbox is read, so every screen that shows a question agrees on whether it is late.

## One answer, several projects

The block at the bottom is the reason this command groups rather than lists. Questions are copied between projects: a real record had three of them waiting on the same decision about a place in the queue, and without the grouping it read as three separate jobs.

Grouping is by wording, not by meaning. rigger notices that two questions are spelt alike - case and punctuation aside - and does not guess at what they have in common. That is enough for the case it exists for: the same question written into several hubs.

A question only one project asks is not a group, and neither are two questions inside one project - the block is about an answer that settles several projects at once.

## Questions come from two places

A hub's "waiting for the owner" section becomes questions when it is [imported](/rigger/reference/import/), and [`rigger ask`](/rigger/reference/ask/) adds one - for an assistant, the `ask_owner` tool over [MCP](/rigger/reference/mcp/). Both land in the same queue.

## What the neighbours are asking for

Below the questions, the orders one product has placed with another - a [wish recorded with `--from`](/rigger/reference/note/). They are not questions, and nothing is being asked of you to decide: they are work one product is waiting on another to do. So across every project they are counted (listed one by one until v0.68.0), and the inbox of a project names them:

```console
$ rigger inbox
3 orders between projects, for whoever works on them: widget 2, sample 1. `rigger inbox <project>` names them

$ rigger inbox widget
Neighbours are asking for:
             [88] 2026-09-18  A status colour that is not the accent — gadget
```

One is taken off the list by [`rigger resolve`](/rigger/reference/resolve/), like any wish.

## About a ticket

A question [asked about a card](/rigger/reference/ask/) is listed under the ticket's key, and the line on top counts tickets beside projects (v0.71.0):

```console
2 questions in 1 project and on 1 ticket
```

## Tickets taken in kasl without a card

In a [ticket profile](/rigger/reference/profile/), the last line names the tickets you took in kasl and never made a card for - read from kasl's inbox, as [`task incoming`](/rigger/reference/task/#tickets-from-kasls-inbox) reads it:

```console
2 tickets taken in kasl have no card: ACME-2, ACME-5 - rigger task incoming
```

Taken only: a ticket nobody took is not anybody's work yet, and `task incoming` lists those. The one taken longest ago comes first, and past five the rest are counted. A ticket asleep or gone from the tracker is left out, as is one whose card knows it by its key or an alias.

The questions do not need kasl, so the inbox never fails for want of it. With no kasl here it says nothing about tickets; a kasl that cannot list its inbox is one line in place of this one - `kasl did not list its inbox (...): the tickets taken there are not counted`. A line profile does not ask kasl, and neither does `rigger inbox <project>`: a ticket is the desk's, not one project's.
## JSON

Under `--json` it prints the groups of the screen.

<!-- json: inbox -->
| Field | Type | Meaning |
| --- | --- | --- |
| `blocked` | array | The blockers that wait for the owner, longest standing first. |
| `blocked[]` | object | One blocker. |
| `blocked[].project` | string | The project whose tag it holds. |
| `blocked[].id` | integer | Its id, for `rigger resolve`. |
| `blocked[].date` | string | The day it was recorded, `YYYY-MM-DD`. |
| `blocked[].days` | integer | How many days it has stood. |
| `blocked[].body` | string | Its text. |
| `blocked[].subject` | string | It in one line: its bold heading, or its first sentence. |
| `blocked[].detail` | string | The rest of its text; empty when one line says it all. |
| `blocked[].holds` | string or null | The version whose tag it holds: the stage the project is on; null when none is planned. |
| `waiting` | array | The open questions, by kind and then oldest first; after them, by the place, those that are answered in one. |
| `waiting[]` | object | One question. |
| `waiting[].card` | string or null | The [card](/rigger/reference/task/) it is about, by its key, when it is about one; `null` otherwise. |
| `waiting[].project` | string | The project asked. |
| `waiting[].id` | integer | The question's id, for `rigger resolve`. |
| `waiting[].date` | string | The day it was asked, `YYYY-MM-DD`. |
| `waiting[].body` | string | The question's text. |
| `waiting[].subject` | string | It in one line: its bold heading, or its first sentence. |
| `waiting[].detail` | string | The rest of its text; empty when one line says it all. |
| `waiting[].due` | string or null | The day an answer is needed by, `YYYY-MM-DD`; null when it has none. |
| `waiting[].overdue` | boolean | Whether that day has gone by, read against today. |
| `waiting[].kind` | string | What it asks: `decide`, `look`, `give` or `check`. |
| `waiting[].options` | array | The answers to choose from; empty when it is answered in words. |
| `waiting[].options[]` | string | One answer. Its number is its place, counted from 1. |
| `waiting[].advice` | string or null | Which answer the assistant would take, and why. |
| `waiting[].opens` | array | What an answer lets through. |
| `waiting[].opens[]` | string | One thing. |
| `waiting[].place` | string or null | Where the owner has to be to answer it; null for one that can be answered anywhere. |
| `waiting[].also_asks` | array | The questions [put into](/rigger/reference/resolve/#put-into-another) this one. |
| `waiting[].also_asks[]` | integer | The id of one. |
| `waiting[].put_off_until` | string or null | The day it comes back, as `YYYY-MM-DD`, while the owner has put it off. |
| `waiting[].url` | string or null | Where the mockup is that it asks about; null when it asks about none. |
| `put_off` | array | The questions the owner put off, not counted among the waiting. |
| `put_off[]` | object | One question, as one of `waiting`. |
| `put_off[].card` | string or null | The [card](/rigger/reference/task/) it is about, by its key, when it is about one; `null` otherwise. |
| `put_off[].project` | string | The project asked. |
| `put_off[].id` | integer | The question's id, for `rigger resolve`. |
| `put_off[].date` | string | The day it was asked, `YYYY-MM-DD`. |
| `put_off[].body` | string | The question's text. |
| `put_off[].subject` | string | It in one line: its bold heading, or its first sentence. |
| `put_off[].detail` | string | The rest of its text; empty when one line says it all. |
| `put_off[].due` | string or null | The day an answer is needed by, `YYYY-MM-DD`; null when it has none. |
| `put_off[].overdue` | boolean | Whether that day has gone by, read against today. |
| `put_off[].kind` | string | What it asks: `decide`, `look`, `give` or `check`. |
| `put_off[].options` | array | The answers to choose from; empty when it is answered in words. |
| `put_off[].options[]` | string | One answer. Its number is its place, counted from 1. |
| `put_off[].advice` | string or null | Which answer the assistant would take, and why. |
| `put_off[].opens` | array | What an answer lets through. |
| `put_off[].opens[]` | string | One thing. |
| `put_off[].place` | string or null | Where the owner has to be to answer it; null for one that can be answered anywhere. |
| `put_off[].also_asks` | array | The questions [put into](/rigger/reference/resolve/#put-into-another) this one. |
| `put_off[].also_asks[]` | integer | The id of one. |
| `put_off[].put_off_until` | string or null | The day it comes back, as `YYYY-MM-DD`, while the owner has put it off. |
| `put_off[].url` | string or null | Where the mockup is that it asks about; null when it asks about none. |
| `shared` | array | Questions spelt alike in several projects. |
| `shared[]` | object | One group of alike questions. |
| `shared[].subject` | string | The heading the questions share. |
| `shared[].projects` | array | The projects that ask it. |
| `shared[].projects[]` | string | A project name. |
| `asked_by_neighbours` | array | Orders one product has placed with another. |
| `asked_by_neighbours[]` | object | One order. |
| `asked_by_neighbours[].id` | integer | The wish's id, for `rigger resolve`. |
| `asked_by_neighbours[].body` | string | What is asked for. |
| `asked_by_neighbours[].subject` | string | It in one line: its bold heading, or its first sentence. |
| `asked_by_neighbours[].detail` | string | The rest of its text; empty when one line says it all. |
| `asked_by_neighbours[].asked_by` | string | The project that asked. |
| `asked_by_neighbours[].project` | string | The project being asked. |
| `asked_by_neighbours[].date` | string | The day it was recorded, `YYYY-MM-DD`. |
| `taken_without_card` | array or null | The tickets taken in kasl that have no card, taken longest ago first; `null` when kasl's inbox was not read - a line profile, one project asked about, no kasl here, or a kasl that could not answer. |
| `taken_without_card[]` | object | One ticket. |
| `taken_without_card[].key` | string | The ticket's id in the tracker. |
| `taken_without_card[].summary` | string | The tracker's title for it. |
| `taken_without_card[].status` | string or null | The tracker's status, by name; `null` until kasl knows it. |
| `taken_without_card[].taken_at` | string | When it was taken in kasl, in kasl's local `YYYY-MM-DDTHH:MM:SS`. |
| `kasl_said` | string or null | Why kasl could not list its inbox, when it ran and did not; `null` otherwise. |
| `note` | object | The file written; only with `--md`. |
| `note.path` | string | Its path. |
| `note.changed` | boolean | False when it held these questions already. |
## Answering

[`rigger resolve`](/rigger/reference/resolve/) takes a question off the queue, and the answer becomes a decision in the record:

```console
$ rigger resolve 1 "Weight 3, reviewed each cycle."
Answered [1]: **Place in the queue:** no weight assigned yet.
  the answer is recorded as a decision
```

Nothing is deleted - the question stays in the record as what was asked, and only leaves the queue.

## Related

- [`resolve`](/rigger/reference/resolve/) - answering one.
- [`digest`](/rigger/reference/digest/) - the other direction: what moved.
- [`context`](/rigger/reference/context/) - the same questions, in a project's packet.
- [`link`](/rigger/reference/link/) - the ties the neighbours' orders sit beside.
