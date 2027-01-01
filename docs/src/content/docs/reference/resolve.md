---
title: resolve
description: Answer a question, sort a wish or clear a blocker, so it leaves the packet.
---

```
rigger resolve <ID> [ANSWER] [--option <N>] [--built | --still] [--json]
rigger resolve <ID> --approve [ANSWER]
rigger resolve <ID> --later <DAY>
rigger resolve <ID> --into <ID>
```

Closes a question waiting for you, or a wish that has found its place in the plan. Both are recorded easily and, until this, could not be closed at all - so a wish you had already built went on appearing in every packet, suggesting work that was done.

Ids come from [`rigger inbox`](/rigger/reference/inbox/), or from the [context packet](/rigger/reference/context/), which lists them in brackets:

```
## Waiting for the owner
- [1] Pick the release day.

## Wishes, not yet sorted
- [4] Show how many days the project has gone without a commit.
```

An id is the whole address: it is one count across the record, so it says which project it is of. Until v0.55.0 the project was named beside it, and that form is refused now.

A wish needs no answer - it is sorted, not settled:

```console
$ rigger resolve 4
Sorted [4]: Show how many days the project has gone without a commit.
```

A question is closed by its answer - `-` reads it from standard input (v0.54.0) - and the answer becomes a decision, which is what an answer to a question about a project is:

```console
$ rigger resolve 1 "CSV first, ODS later."
Answered [1]: Pick the release day.
  the answer is recorded as a decision
```

Without one it stays open: closed in silence, it would read as answered with nobody knowing what was said. A question nobody needs any more is answered with that; one to be asked again later is [put off](#not-now).

The decision is what was said, and it knows of what (v0.69.0): lists show the answer rather than the question again, with the question beside an answer too short to stand alone. [`event`](/rigger/reference/event/) prints the two together, from either end.

A question asked with [options](/rigger/reference/ask/) is answered by the number of one (v0.56.0). Words beside it are kept with it:

```console
$ rigger resolve 7 --option 2 "Ask again in spring."
Answered [7]: Sign the archives?
  the answer is recorded as a decision
```

### What an answer opens

A question can say [what an answer to it lets through](/rigger/reference/ask/). Answered, it leaves the lists of what waits for you, and something now waits for whoever works on the project. So such an answer stays in the [packet](/rigger/reference/context/) and in what the project has [to take up](/rigger/reference/queue/#moved-up) until somebody resolves it by its own id (v0.75.0) - once it is done, or a version of the plan holds it:

```console
$ rigger resolve 9 "A copy lies there from today."
Taken up [9]: Beside the notes - Where does the second copy go? [8]
  what was done is recorded as a change
```

The words are not needed. An answer to a question that opens nothing waits for nobody, and is not resolved.

### A mockup

A question about a [mockup](/rigger/reference/theme/#theme-mockup) is answered with `--approve` when it will do, and its themes may go into code. Any other answer is what is to be changed: the mockup is to be drawn again.

```console
$ rigger resolve 12 --approve
Approved [12]: The mockup of 'The inbox': https://example.com/m
  the answer is recorded as a decision
```

### Not now

`--later` puts a question out of the inbox until a day. It stays open, as old as it was, and the packet still names it, so that nobody asks the same again.

```console
$ rigger resolve 9 --later +7d
Put off [9] until 2026-09-29: The key of the registry
```

`--later today` has it back before its day.

### Put into another

A thing asked twice is answered once. `--into` closes a question as asked in another open one of the same project (v0.68.0):

```console
$ rigger resolve 21 --into 18
Asked in [18] now: [21] Does the installer replace a running copy?
  the answer to that one is its answer too
```

It is not an answer, and nothing is recorded as decided: that waits for the other one, which names what it asks for as well. Nothing is lost either - `rigger event 21` prints the question and where it went. What it said that the other does not is added to that one with [`correct`](/rigger/reference/correct/) first.

### Built

A wish a neighbour placed can be more than sorted. `--built` says it is done, not only given a place in the plan, and once that is released the neighbour [moves up](/rigger/reference/queue/#moved-up) to take it, as soon as it has waited its share:

```console
$ rigger resolve 6 --built
Built [6]: A date picker.
```

Words beside it say what was built, and are recorded as a change of the project that built it: `rigger resolve 6 --built "The reader is a crate of its own"`.

An order sorted into the plan earlier can still be built: that is the usual way, sorted when it finds a stage and built when that stage is done.

A [blocker](/rigger/reference/go/#when-something-out-of-reach-stops-the-tag) is cleared the same way, and the project is back in the queue:

```console
$ rigger resolve 9
Cleared [9]: The signing key has expired.
```

One that waits for a service comes back to be looked at after three days. When it still stands, `--still` says so (v0.55.0): nothing is closed, it stays as old as it was, and the project is out of the queue for three days more:

```console
$ rigger resolve 7 --still
Still blocked [7]: The runner is down
  the project stays out of the queue for 3 days, then comes back to look again
```

## Nothing is deleted

The record is a history: a question that was asked stays asked. Resolving changes its kind - to `answered`, `sorted`, `built` or `cleared` - so it leaves the packet's waiting lists while remaining in the record.

Only questions, wishes, blockers and [answers that open something](#what-an-answer-opens) can be resolved. Any other decision, a finding or a pitfall is refused: closing one would quietly rewrite what happened.

```console
$ rigger resolve 7
error: [7] is a decision, not a question, a wish or a blocker; only those are resolved
```

One that is settled already says so, and what became of it:

```console
$ rigger resolve 11
error: [11] is a wish sorted into the plan on 2026-09-08 already; there is nothing left to resolve
```

## From an assistant

The MCP server offers the same as a `resolve` tool. An assistant should use it for a wish it has just implemented, and for a question **only when you have actually answered it** - the tool records your decision, not a guess at it.

## JSON

<!-- json: resolve -->
| Field | Type | Meaning |
| --- | --- | --- |
| `resolved` | object | The question, wish or blocker that was closed. |
| `resolved.id` | integer | Its id. |
| `resolved.project` | string | The project it was recorded against. |
| `resolved.was` | string | What it was before: `question`, `wish`, `blocker`, `answer` for one taken up, or `sorted` for an order built after it was sorted. |
| `resolved.body` | string | Its text. |
| `resolved.answer` | string or null | What was said with it: the answer, recorded as a decision, or what was built or done, recorded as a change; null when nothing was. |
| `resolved.still` | boolean | Whether this was `--still`: a blocker looked at, and nothing closed. |
| `resolved.put_off_until` | string or null | With `--later`, the day the question comes back; nothing is closed. |
| `resolved.asked_in` | integer or null | With `--into`, the question it is asked in now. |

## Related

- [`inbox`](/rigger/reference/inbox/) - the whole queue, across every project.
- [`note`](/rigger/reference/note/) - `rigger wish`, which records the other end.
- [`context`](/rigger/reference/context/) - where the ids come from.
- [`mcp`](/rigger/reference/mcp/) - the same, as an assistant's tool.
