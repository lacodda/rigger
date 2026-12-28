---
title: event
description: Read recorded events whole, by the ids the packet, the queue or a search printed.
---

```
rigger event <ID>... [--json]
```

Prints one event of the record whole - a wish, a question, a decision, a finding, a change read from a commit - by the id in brackets that the [context packet](/rigger/reference/context/), the [queue](/rigger/reference/queue/) or [`find`](/rigger/reference/find/) printed in front of it.

The packet names; this reads. A wish is written to be acted on cold, so it runs to paragraphs, and forty of them at full length cost a packet twice its budget before a single event. So the packet carries each question, wish and event as one line - a heading or a first sentence, with how much more there is - and the line's id is how a session gets the rest when it needs it:

```
## Wishes, not yet sorted
- [4] (charts asks) Read ODS too (+82 chars)
```

```console
$ rigger event 4
[4] wish · sample · 2026-10-07
asked by charts

**Read ODS too**

Some of the sheets arrive from LibreOffice, and the reader drops them today.
```

The first line says what it is, whose, and when it was recorded. Under it, what else the record knows about it, when it knows something: the commit a change was read from, the card it was written against, the neighbour who asked for a wish, the day a question is due, the principle a decision stands on. Then the text, as it was written.

One that was [put right](/rigger/reference/correct/) says so under its text, with what it said until then.

A finding, a pitfall or a decision that was [written about on other days too](/rigger/reference/note/#what-was-written-about-the-same-before) names them last, the nearest first, five at most (v0.65.0):

```
Written down on other days too:
[214] sample · 2026-12-14 · pitfall · gh run list -c accepts only the full hash; a short one gives an empty list
```

A question or a wish that was [resolved](/rigger/reference/resolve/) is still there to read; its kind says what happened to it - `answered` or `sorted`.

Several ids are read one after another, in the order they are given: `rigger event 4 12 19`. One of them that the record does not have refuses the whole command, naming it.

To an assistant, whose shell cuts a long answer, as many are given as [arrive whole](/rigger/reference/rules/#in-parts-for-an-assistant), and the last line names the rest in a command that reads them: ``4 of 9 not shown, for the answer to arrive whole: `rigger event 31 40 41 52` ``.

## The id alone

Ids are counted across the whole record, so one number names one event, and the record knows whose it is. Nothing else is asked for. The queue is where this matters most: a project [moved up](/rigger/reference/queue/#moved-up) because a neighbour broke what it uses stands there with the neighbour's change, and that change is the neighbour's event, not the project's:

```console
$ rigger queue
Next: app  v0.4.0 · Reader
  moved up: library broke what it uses: feat(core): read a sheet by name [12]
$ rigger event 12
[12] change · library · 2026-10-09
from the commit 3f9a2c1

breaking: feat(core): read a sheet by name
```

The first line names the project, so a number copied from the wrong packet still reads as what it is. A change read out of git says its commit - the first seven characters, which git takes back - so the diff is one command away in that project's repository.

Until v0.53.0 the command took the project too, and refused an id that was another project's: every id copied from the queue was a guess at whose it was.

## From an assistant

The MCP server offers the same as an `event` tool, taking `id`. An assistant reads a wish whole before building it, a question whole before working near it, and a neighbour's change whole before taking it up.

## JSON

The event in the form a write prints it - [`note`](/rigger/reference/note/) and [`wish`](/rigger/reference/note/) answer with the same object - so the two are a pair. Asked for several ids, it answers with an `events` array of such objects in place of `event`.

<!-- json: event -->
| Field | Type | Meaning |
| --- | --- | --- |
| `event` | object | The event, whole. |
| `event.id` | integer | Its id, as the packet prints it in brackets. |
| `event.project` | string | The name of its project. |
| `event.card` | string or null | The key of the card it was written against; null for a project. |
| `event.task` | integer or null | The id of the line of a plan it is about; null when that is not said. |
| `event.kind` | string | Its kind: `decision`, `finding`, `pitfall`, `change`, `question`, `wish`, `answered`, `sorted` and the rest. |
| `event.body` | string | The whole text. |
| `event.created_at` | string | The moment it was recorded, in RFC 3339 UTC. |
| `event.principle` | string or null | The principle a decision stands on. |
| `event.asked_by` | string or null | The project that asked for a wish. |
| `event.due` | string or null | The day a question is due, as `YYYY-MM-DD`. |
| `event.commit_hash` | string or null | The commit a change was read from, whole; null for what a person wrote. |
| `event.waits_for` | string or null | Whom a [blocker](/rigger/reference/go/#when-something-out-of-reach-stops-the-tag) waits for, `owner` or `service`; null for anything else. |
| `event.asked_in` | integer | The question it was [put into](/rigger/reference/resolve/#put-into-another), and is asked in now; absent from any other event. |
| `event.answer` | object | The decision that answers it; absent while nothing does. |
| `event.answer.id` | integer | Its id. |
| `event.answer.kind` | string | `decision`. |
| `event.answer.body` | string | Its text, whole. |
| `event.answers` | object | What this decision is the answer to; absent from any other event. |
| `event.answers.id` | integer | Its id. |
| `event.answers.kind` | string | `answered` for a question, `sorted` for a wish, `cleared` for a blocker. |
| `event.answers.body` | string | Its text, whole. |
| `event.corrected` | array | What it said before, oldest first; absent from an event never put right. |
| `event.corrected[]` | object | One of those texts. |
| `event.corrected[].said` | string | The text, whole. |
| `event.corrected[].by` | string | Who put it right: `owner` or `assistant`. |
| `event.corrected[].at` | string | When, in RFC 3339 UTC: it said that until then. |
| `event.same` | array | What says the same and was written down on another day, the nearest first; absent when nothing does. |
| `event.same[]` | object | One of them. |
| `event.same[].id` | integer | Its id. |
| `event.same[].project` | string | The project it was recorded against. |
| `event.same[].kind` | string | `decision`, `finding` or `pitfall`. |
| `event.same[].day` | string | The day it was recorded, `YYYY-MM-DD`. |
| `event.same[].says` | string | What it says, in one line. |
| `event.ask` | object or null | What a [question](/rigger/reference/ask/) asks of the owner, open or answered; null for anything else. |
| `event.ask.kind` | string | What it asks: `decide`, `look`, `give` or `check`. |
| `event.ask.options` | array | The answers to choose from; empty when it is answered in words. |
| `event.ask.options[]` | string | One answer. Its number is its place, counted from 1. |
| `event.ask.advice` | string or null | Which answer the assistant would take, and why. |
| `event.ask.opens` | array | What an answer lets through. |
| `event.ask.opens[]` | string | One thing. |
| `event.ask.place` | string or null | Where the owner has to be to answer it; null for one that can be answered anywhere. |
| `event.ask.also_asks` | array | The questions [put into](/rigger/reference/resolve/#put-into-another) this one. |
| `event.ask.also_asks[]` | integer | The id of one. |
| `event.ask.put_off_until` | string or null | The day it comes back, as `YYYY-MM-DD`, while the owner has put it off. |

## Related

- [`context`](/rigger/reference/context/) - where the ids come from.
- [`find`](/rigger/reference/find/) - when there is no id yet: a word, or the newest events of a project.
- [`resolve`](/rigger/reference/resolve/) - closing a question or a wish once it is read.
- [`mcp`](/rigger/reference/mcp/) - the same, as an assistant's tool.
