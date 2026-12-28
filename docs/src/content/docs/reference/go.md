---
title: go
description: Work on what comes next - the project, its stage, and your assistant started on it.
---

```
rigger go [PROJECT] [--force]
```

One command for a whole [turn](/rigger/reference/queue/#a-turn): one theme of the current version, closed and pushed. It reads git, asks the [queue](/rigger/reference/queue/) what comes next, opens a [sitting](/rigger/reference/session/), and starts your coding assistant in that project with one line that says what the sitting is for. When the assistant stops, it says how the turn went and names what comes next.

```console
$ rigger go
Work on widget  v0.2.0 · Plugins
  its turn: last turn 2026-10-27, at weight 2
Starting claude in C:\dev\widget

...the session...

widget closed 1 task.
Next: gadget v1.0.0 - `rigger go`
```

The turn that closes the version's last task makes its release too, and is told so. A version left with every task closed and no tag comes back, and that turn is the release:

```console
$ rigger go
Work on widget  v0.2.0 · Plugins
  not finished: every task of v0.2.0 is closed and it has no tag
Starting claude in C:\dev\widget

...the session...

widget v0.2.0 went out.
Next: gadget v1.0.0 - `rigger go`
```

It stops there on purpose: the next project is another `go`, so you see each turn end before the next one begins.

A project that builds a [milestone beside its stable line](/rigger/reference/milestone/#milestone-alpha) has two lines a theme can go to. The assistant is told of both: the turn is the milestone's, unless something is broken on the stable line or three small things have gathered there.

## A turn left unfinished comes back

The line does not move on past a project whose turn is not over. `go` returns to it, says what it holds, and the assistant is told to finish that first:

```console
$ rigger go
Work on widget  v0.2.0 · Plugins
  not finished: 3 changed files not committed, 1 commit not pushed
Starting claude in C:\dev\widget
```

What counts is the [`unfinished`](/rigger/reference/queue/#the-rule) reason of the queue: work not committed or not pushed, an operation git left halfway, a feature or a fix that no closed task and no release covers, a version with every task closed and no tag, a release that did not get out, a [branch that is red or cut short](/rigger/reference/sync/#the-checks-of-the-branches), a sitting left open. A version in the middle of its tasks holds nothing up, and neither does a docs or chore commit after a tag.

## `--force`

Goes past every project left unfinished, to the next one with nothing left over, and says whom it went past. Nothing is changed in the projects it passes.

```console
$ rigger go --force
Going past widget.
Work on gadget  v1.0.0 · Public release
```

## Who is at a sitting

`go` opens the sitting before it starts the assistant, held from the first moment anyone can see it, and holds it while the assistant runs: it takes a lock on a file named after the sitting, in a `sittings` directory beside the database. The lock is the operating system's, and the operating system lets go of it when the process ends, however it ends - closed, crashed or killed. So the record can tell three sittings apart:

| The sitting | The queue says | `go` |
| --- | --- | --- |
| held by a `go` that is running | a sitting at work since … | starts nothing there, even named; `--force` goes past it |
| held by the [`rigger mcp`](/rigger/reference/mcp/#the-sitting-it-holds) of a conversation still open | a sitting at work since … | the same, and says to close that conversation if it is done |
| held by a `go` or a server that has gone | a sitting left open since … by an assistant that has gone | takes it over: the assistant is told how it was left, and the sitting closes when this one stops |
| opened by `session start`, held by nothing | a sitting open since … | starts nothing there unless named; named, it joins and leaves it open for whoever opened it |

Two assistants in one working tree is the worst of the mistakes, so the one sitting `go` never walks into is one an assistant is at:

```console
$ rigger go
error: widget is at work: an assistant has held its sitting since 2026-11-08T10:20:31Z, and a second one in that tree would write over it. Let it finish, or go past it with `rigger go --force`.
```

An assistant started without `go` holds its sitting too, through the MCP server it keeps running (since v0.51.0), so "held by nothing" is left to a sitting opened by hand or by an assistant without the server. A sitting nothing held cannot be told from one that was abandoned, and `go` says so:

```console
$ rigger go
error: widget has a sitting open since 2026-11-05T14:02:11Z. Finish it there, go back to it with `rigger go widget`, or go past it with `rigger go --force`.
```

A sitting `go` holds is closed by `go` when the assistant exits. The assistant's end-of-turn hook leaves it open: a turn is not the sitting (see [`session end --remind`](/rigger/reference/session/#--remind)). No process id is kept, so none can be reused, and nothing has to be cleaned up for the answer to stay true.

## Naming a project

`rigger go <PROJECT>` works on that project whatever the rule says of it, even one it leaves out: that is how work on a [blocked](#when-something-out-of-reach-stops-the-tag) project resumes. It joins a sitting already open, unless an assistant is [at work in it](#who-is-at-a-sitting). With no stage planned, the assistant is told to plan one.

## When something out of reach stops the tag

An assistant that cannot finish for a reason outside the project - a missing key, a pipeline red for reasons outside it, someone else's broken service - records a blocker instead of leaving the turn unfinished:

```console
$ rigger note widget "The signing key has expired; the release workflow needs a new one." --kind blocker --waits-for owner
Recorded a blocker for widget: it stands in the owner's inbox, and the project stays out of the queue until it is cleared
```

The project leaves the order with that as its reason, so the line goes on without `--force`, and the blocker heads the project's [packet](/rigger/reference/context/). [`rigger resolve`](/rigger/reference/resolve/) clears it, and a later release settles it.

`--waits-for` says who ends it, and a blocker is refused without it (v0.55.0):

- `owner` - only the owner can put it right. The project stays out until it is cleared, and the blocker stands in the [inbox](/rigger/reference/inbox/#what-waits-for-you-and-holds-a-tag).
- `service` - a pipeline, a registry, somebody else's server. It ends without telling anyone, so after three days the project is back in the order, and `go` starts the assistant with one thing to do first: look whether it still stands. If it has gone, `rigger resolve <id>`; if it has not, `rigger resolve <id> --still`, and the queue goes on without the project for another three days.

 Over MCP the tool is [`record_blocker`](/rigger/reference/mcp/#tools).

"Hard", "long" and "not sure how" are not blockers.

## At a desk

Where the work goes by [tickets](/rigger/guides/tickets/), `go` takes the card that comes first in the [order](/rigger/reference/queue/#at-a-desk), or the one you name (v0.71.0):

```console
$ rigger go
Work on ACME-4131  Export drops the footer
  in hand · priority High · score 8
Starting claude in C:\work\webapp
...
ACME-4131 is active, 1 commit.
  next step: Check the rtf by hand.
```

- **Where.** In the repository whose checkout is on the ticket's branch. When none is, in the one it was worked in last, and the assistant is told that the branch is another. A ticket worked nowhere yet is begun in the root of the [profile](/rigger/reference/profile/), above the repositories; a profile without a root says so.
- **The sitting** is on the ticket, held and closed the same way. `--force` goes past a ticket somebody is at, to the next in the order.
- **The ticket** becomes the card in hand, and `active`.
- **The first message** names the ticket and the commands that tell the rest. Nothing somebody else wrote - a title from the tracker - goes into it, for it passes through a command line.

## Which assistant

The first of `claude`, `codex` and `gemini` on your `PATH` (the last two since v0.70.0). `RIGGER_ASSISTANT` names one, or a command of your own, and any flags you set travel with it:

```bash
RIGGER_ASSISTANT="claude --model opus" rigger go
```

The value is split on spaces, so a path containing spaces belongs on the `PATH` or in a small wrapper script rather than in the variable. On Windows a command installed by npm is a `.cmd` shim; rigger finds it through `PATHEXT` and runs it the way a shell would.

The first message is one line and names the commands to read the rest with, rather than carrying the [packet](/rigger/reference/context/) itself. A batch file cannot be handed a line break in an argument, and Claude Code refuses to start with its input piped, so that is what reaches every assistant on every platform. The session stays yours to talk to.

## JSON

Under `--json` it starts nothing and opens no sitting, and prints what it would start. A program reading JSON is not a person about to work in a terminal.

<!-- json: go -->
| Field | Type | Meaning |
| --- | --- | --- |
| `card` | string or null | The [card](#at-a-desk) it would start on, at a desk; `null` otherwise. |
| `project` | string or null | The project it would start; `null` when it would start nothing. Of a card, the repository it would be started in. |
| `version` | string or null | The stage it is on; `null` when none is planned. |
| `title` | string or null | That stage's title, or the card's; `null` for neither. |
| `alpha` | string or null | The number of the milestone it builds [beside its stable line](/rigger/reference/milestone/#milestone-alpha); `null` when there is none. |
| `reason` | string or null | Why it comes now: `unfinished`, `moved` or `turn`, as for [`queue`](/rigger/reference/queue/), or the reason of a [card](/rigger/reference/queue/#at-a-desk); `null` for a project named outright that the rule leaves out. |
| `unfinished` | object or null | What it holds that has not gone out, in the shape of `queue` `order[].unfinished`; `null` when nothing. |
| `unfinished.changed` | integer | Tracked files changed and not committed. |
| `unfinished.untracked` | integer | Files git does not know and does not ignore. |
| `unfinished.unpushed` | integer | Commits on no remote. |
| `unfinished.operation` | string or null | An operation git left halfway: `merge`, `rebase`, `cherry-pick`, `revert`, `bisect` or `am`. |
| `unfinished.untagged` | array | The subjects of the features and fixes since the last release and the last closed task, whichever came later. |
| `unfinished.untagged[]` | string | One change's subject line. |
| `unfinished.assembled` | string or null | The version whose every task is closed and that has no tag; `null` when none is that far. |
| `unfinished.undelivered` | string or null | How the last release fell short of getting out, in a few words. |
| `unfinished.checks` | array | The branches whose [checks](/rigger/reference/sync/#the-checks-of-the-branches) call for work: red, or cut short. |
| `unfinished.checks[]` | string | One of them, in a few words. |
| `unfinished.sitting` | string or null | When the sitting left open began. |
| `unfinished.sitting_live` | boolean or null | Whether anyone is at that sitting: `true` while the `go` that holds it runs, `false` once it has gone, `null` when nothing held it or no sitting is open. |
| `dir` | string or null | The directory the assistant would be started in. |
| `program` | string | The assistant's command: the first word of `RIGGER_ASSISTANT`, or the first assistant found. |
| `message` | string or null | The first message the assistant would receive. |
| `passed_over` | array | The projects `--force` went past. |
| `passed_over[]` | string | One project's name. |
| `busy` | object or null | The project whose open sitting stops it, when one does. |
| `busy.project` | string | That project, or card. |
| `busy.since` | string | When the sitting began. |
| `busy.live` | boolean | `true` when something holds it now; `false` when nothing held it, so the record cannot say. |
| `busy.holder` | string or null | What holds it: `go`, or `conversation` for an assistant open in the project's directory; `null` when nothing does. |
| `nothing` | string or null | Why there is nothing to start, when there is nothing. |

## Exit status

The assistant's exit status becomes rigger's, after the report. A sitting someone may be at, an assistant that cannot be run and a name that is no project are failures, with the reason on stderr.

## Related

- [`queue`](/rigger/reference/queue/) - the same answer, without starting anything.
- [`priority`](/rigger/reference/priority/) - how often a project comes round.
- [`session`](/rigger/reference/session/) - the sitting it opens.
- [`context`](/rigger/reference/context/) - the packet the assistant reads first.
- [`note`](/rigger/reference/note/) - what a session records as it goes.
