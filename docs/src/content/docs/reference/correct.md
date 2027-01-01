---
title: correct
description: Put a recorded event right, by its id - the new words stand in its place, and the old ones are kept beside it.
---

```
rigger correct <ID> <TEXT> [--json]
rigger correct <ID> [TEXT] [--kind <KIND>] [--option <ANSWER>]... [--advice <TEXT>] [--opens <TEXT>]... [--at <PLACE>] [--due <DAY>] [--json]
```

A decision written in the evening turns out to rest on a number nobody measured. `correct` gives the event the words that are true. Its id, its day, its kind and the task it is about stay, so whatever names it - another event, a commit, a note to yourself - now leads to what is so.

```console
$ rigger correct 41 "The reader is slow on merged cells: 3 s on a sheet of 40 000, measured on the slowest machine"
Corrected [41] of sample; what it said before is kept under it.
```

`<TEXT>` is the whole of it, not what to change; `-` reads it from standard input.

A second record saying the first was mistaken does worse: [`find`](/rigger/reference/find/) gives back both, [`why`](/rigger/reference/why/) tells the wrong reason beside the right one, and the [packet](/rigger/reference/context/) hands a session whichever is newer.

Nothing is lost. [`event`](/rigger/reference/event/) prints what stood there before, and until when:

```console
$ rigger event 41
[41] finding · sample · 2026-10-07

The reader is slow on merged cells: 3 s on a sheet of 40 000, measured on the slowest machine

Corrected on 2026-10-09. Until then it said:

The reader is slow
```

Any event is put right this way - a decision, a finding, a wish still open, a question the owner has not answered. One is not: a change read out of git, which goes on saying what its commit says. What you know of it is a [`note`](/rigger/reference/note/) of its own.

## A question

An open question says more than its text - what it asks, the answers to choose from, the advice, what an answer opens, the place, the day - and those change while it waits (v0.68.0):

```console
$ rigger correct 7 --opens "every release after v0.9.0" --due ""
Corrected [7] of sample; what it said before is kept under it.
```

The parts are the ones it was [asked with](/rigger/reference/ask/). A part not named stays; `--option` and `--opens` stand in place of all it had of them; an empty one takes the part off. With `TEXT` the words change too.

## A hub that says the old words

A hub that still says the old words does not bring them back: [`import`](/rigger/reference/import/) knows them for the event that was put right.

## JSON

Over MCP it is the `correct` tool, taking `id` and `text`; the parts of a question are put right by asking it again. Under `--json` it answers as [`note`](/rigger/reference/note/) does, with the `event` as it now stands and `changed`, which is `false` when it said that already:

<!-- json: correct -->
| Field | Type | Meaning |
| --- | --- | --- |
| `event` | object | The event as it now stands. |
| `changed` | boolean | False when it said that already. |
| `event.id` | integer | The id of the event, as `resolve` takes it. |
| `event.project` | string | The name of the project it was recorded against. |
| `event.card` | string or null | The key of the card it was written against; null for a project. |
| `event.task` | integer or null | The id of the line of a plan it is about; null when that is not said. |
| `event.kind` | string | The kind of the event, for example `finding`, `decision` or `blocker`; a wish is `wish`. |
| `event.body` | string | The text. |
| `event.created_at` | string | The moment it was recorded, in RFC 3339 UTC. |
| `event.principle` | string or null | The principle a decision stands on. |
| `event.asked_by` | string or null | The project that asked for a wish with `--from`. |
| `event.due` | string or null | The day a question is due, `YYYY-MM-DD`. |
| `event.commit_hash` | null | Always null here: what a commit says is not put right. |
| `event.waits_for` | string or null | Whom a blocker waits for, `owner` or `service`; null for anything else. |
| `event.ask` | object or null | What a question asks of the owner, as [`event`](/rigger/reference/event/) prints it; null for anything else. |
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
| `event.corrected` | array | What it said before, oldest first; absent from an event never put right. |
| `event.corrected[]` | object | One of those texts. |
| `event.corrected[].said` | string | The text, whole. |
| `event.corrected[].by` | string | Who put it right: `owner` or `assistant`. |
| `event.corrected[].at` | string | When, in RFC 3339 UTC: it said that until then. |
