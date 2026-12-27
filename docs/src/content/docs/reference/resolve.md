---
title: resolve
description: Answer a question, sort a wish or clear a blocker, so it leaves the packet.
---

```
rigger resolve <ID> [ANSWER] [--built | --still]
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

A question takes one - `-` reads it from standard input (v0.54.0) - and the answer becomes a decision - which is what an answer to a question about a project is:

```console
$ rigger resolve 1 "CSV first, ODS later."
Answered [1]: Pick the release day.
  the answer is recorded as a decision
```

The decision keeps the question above it, so the reasoning reads as a whole later.

A wish a neighbour placed can be more than sorted. `--built` says it is done, not only given a place in the plan, and once that is released the neighbour [moves up](/rigger/reference/queue/#moved-up) to take it, as soon as it has waited its share:

```console
$ rigger resolve 6 --built
Built [6]: A date picker.
```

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

Only questions, wishes and blockers can be resolved. A decision, finding or pitfall is refused: closing one would quietly rewrite what happened.

```console
$ rigger resolve 7
error: [7] is a decision, not a question, a wish or a blocker; only those are resolved
```

One that is settled already says so, and what became of it:

```console
$ rigger resolve 11
error: [11] is a wish sorted into the plan already; there is nothing left to resolve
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
| `resolved.was` | string | What it was before: `question`, `wish`, `blocker`, or `sorted` for an order built after it was sorted. |
| `resolved.body` | string | Its text. |
| `resolved.answer` | string or null | The answer recorded as a decision; null for a wish. |
| `resolved.still` | boolean | Whether this was `--still`: a blocker looked at, and nothing closed. |

## Related

- [`inbox`](/rigger/reference/inbox/) - the whole queue, across every project.
- [`note`](/rigger/reference/note/) - `rigger wish`, which records the other end.
- [`context`](/rigger/reference/context/) - where the ids come from.
- [`mcp`](/rigger/reference/mcp/) - the same, as an assistant's tool.
