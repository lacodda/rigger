---
title: why
description: The decisions, findings and changes that led to a version, to a task, or to a project as it is.
---

```
rigger why <PROJECT> <VERSION> [--json]
rigger why <TASK> [--json]
rigger why <PROJECT|CARD> [--all] [--json]
rigger why [PROJECT] --principle <NAME> [--json]
rigger why --principles [--json]
```

Shows the work that went into one release: what was decided, what was learnt, what was tripped over, and what changed - everything recorded between the release before it and itself.

```console
$ rigger why sample v0.3.0
v0.3.0 — shipped 2026-09-04
the work after v0.2.0 (2026-09-04)

2026-09-04  decision  [3] The budget is a gate, not a suggestion.
2026-09-04  pitfall   [5] A wide window hides what the budget dropped.
2026-09-04  change    [6] feat: rank what a person wrote above a commit
(Any [id] above reads whole with `rigger event <id>`.)
```

No event carries a version of its own, and none needs to: a release is bounded by the release before it, so the record can answer this for versions that shipped long before the question was asked.

## How the window is drawn

From the previous release to this one, by the moment each was tagged rather than the day. A day would not be enough - this line ships several versions in an afternoon, and a day-wide window would hand every one of them the whole day's work.

The lower bound is exclusive and the upper inclusive. That asymmetry is the point: a tag points *at* a commit, so a release and its last commit share a moment. Inclusive at the top keeps that commit in the release it shipped; exclusive at the bottom keeps it out of the next one.

Two releases tagged in the same second have nothing between them, and `why` says so rather than showing an empty answer that looks like a missing record.

A version imported from a hub carries only the day it shipped, which still bounds the window - less precisely, but better than not at all. Run [`rigger sync`](/rigger/reference/sync/) and the tag supplies the moment.

## A version still being built

The current stage has no upper bound, so its window runs to now:

```console
$ rigger why sample v0.4.0
v0.4.0 · Search — being built
the work after v0.3.0 (2026-09-04)

2026-09-04  decision  [7] A bare word is searched as a prefix.
(Any [id] above reads whole with `rigger event <id>`.)
```

That is the work in progress, which is exactly what a session picking up the stage wants to see.

## Spelling the version

The number is matched by value, not by text, so `v1.9`, `1.9` and `v1.9.0` all find the stage recorded as `v1.9.0` - hubs spell a version several ways and nobody remembers which.

A version the record does not have is refused, with a pointer to what it does have.

## A task

A task is asked about by the id [`version show`](/rigger/reference/version/) lists, or by a card's key:

```console
$ rigger why 57
[57] done 2026-09-04 · Search by a bare word (wish 41)
sample · v0.4.0 · theme "Search"
  beside [58] done 2026-09-04 · Say why a result matched

What its words name
2026-08-30  wish      [41] A search that finds half a word.

Written about it
2026-09-04  decision  [71] A bare word is searched as a prefix.

Written while it was being done, after [52] was closed on 2026-09-03
2026-09-04  pitfall   [70] A wide window hides what the budget dropped.
2026-09-04  change    [72] feat(find): search by the start of a word
(Any [id] above reads whole with `rigger event <id>`.)
```

Three things are told apart, because they are not equally certain:

- **What its words name.** A line of a plan often says where it came from: `(wish 41)`, `[41]`. An event of the project by that id, already there when the line was written, is shown.
- **What was written about it**, or about another line of its theme. [`task note`](/rigger/reference/task/#writing-against-a-task) and the `task` argument of the recording tools over [MCP](/rigger/reference/mcp/) say so outright. While the only active lines of a project are those of one theme (`rigger task status <ID> active`), what is recorded for the project is about that theme without being told.
- **What was written while it was being done** and is said to be about nothing in particular: everything between the task closed before it and its own closing. A decision written down a day late stands under the task that was in hand that day, so this is where to look and not what is known.

## A project

Without a version, `why` prints the decisions of a project, by the version each led to and the theme it is about, the newest first:

```console
$ rigger why sample
v0.4.0 · Search — being built
2026-09-04  decision  [73] The index is rebuilt rather than migrated.
  Search
2026-09-04  decision  [71] A bare word is searched as a prefix.

v0.3.0 — shipped 2026-09-04
2026-09-04  decision  [3] The budget is a gate, not a suggestion.
(Any [id] above reads whole with `rigger event <id>`.)
```

The version is drawn by the same window as above. The theme is only ever one that was said: a decision about none stands directly under its version.

It stops at the end of the version where the thirtieth decision is, and says how many versions stand before that one. `--all` goes back to the first. Under `--json` every decision is there without it.

## JSON

Under `--json` a version prints its window: the project, the version, the version before it, then the events between them.

<!-- json: why -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The project's name. |
| `version` | object | The version asked about. |
| `version.name` | string | The version, as the record spells it. |
| `version.title` | string or null | The version's title. |
| `version.status` | string | The version's state, such as `planned` or `shipped`. |
| `version.shipped_at` | string or null | The day it shipped, `YYYY-MM-DD`; null while it is being built. |
| `version.shipped_ts` | string or null | The moment it was tagged, RFC 3339 UTC, where one is known. |
| `after` | object or null | The release before it, which bounds the window; null for the first of all. |
| `after.name` | string | That version. |
| `after.title` | string or null | Its title. |
| `after.status` | string | Its state. |
| `after.shipped_at` | string | The day it shipped, `YYYY-MM-DD`. |
| `after.shipped_ts` | string or null | The moment it was tagged, RFC 3339 UTC, where one is known. |
| `events` | array | The events recorded in the window. |
| `events[]` | object | One event. |
| `events[].id` | integer | Its id, which `rigger event` reads it whole by. |
| `events[].card` | string or null | The [card](/rigger/reference/task/) it is about, by its key, when it is about one; `null` otherwise. |
| `events[].project` | string | The project it belongs to. |
| `events[].kind` | string | `decision`, `finding`, `pitfall`, `change`, `question` or `wish`. |
| `events[].date` | string | The day it was recorded, `YYYY-MM-DD`. |
| `events[].body` | string | The event's text. |
| `events[].from_git` | boolean | Whether it was read from a commit message. |
| `events[].commit_hash` | string or null | The commit it came from; null for what a person wrote. |

A task prints itself, then the events in three lists.

<!-- json: why -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The name of the project whose plan it is in. |
| `task` | object | The task asked about. |
| `task.id` | integer | Its id. |
| `task.title` | string | Its text. |
| `task.status` | string | Its status, such as `new` or `done`. |
| `task.version` | string or null | The version it is in; null while it waits outside the plan. |
| `task.theme` | object or null | The theme it is a line of; null for a line that is a theme of its own. |
| `task.theme.id` | integer | The theme's id. |
| `task.theme.title` | string | Its title. |
| `task.created_at` | string | When it was written into the plan, RFC 3339 UTC. |
| `task.closed_at` | string or null | When it was closed, RFC 3339 UTC; null while it is open. |
| `beside` | array | The other lines of its theme, in their order. |
| `beside[]` | object | One line. |
| `beside[].id` | integer | Its id. |
| `beside[].title` | string | Its text. |
| `beside[].status` | string | Its status, such as `new` or `done`. |
| `beside[].version` | string or null | The version it is in; null while it waits outside the plan. |
| `beside[].theme` | object or null | The theme it is a line of; null for a line that is a theme of its own. |
| `beside[].theme.id` | integer | The theme's id. |
| `beside[].theme.title` | string | Its title. |
| `beside[].created_at` | string | When it was written into the plan, RFC 3339 UTC. |
| `beside[].closed_at` | string or null | When it was closed, RFC 3339 UTC; null while it is open. |
| `named` | array | The events its words name, oldest first. |
| `named[]` | object | One event. |
| `named[].id` | integer | Its id, which `rigger event` reads it whole by. |
| `named[].card` | string or null | The [card](/rigger/reference/task/) it is about, by its key, when it is about one; `null` otherwise. |
| `named[].project` | string | The project it belongs to. |
| `named[].kind` | string | `decision`, `finding`, `pitfall`, `change`, `question` or `wish`. |
| `named[].date` | string | The day it was recorded, `YYYY-MM-DD`. |
| `named[].body` | string | The event's text. |
| `named[].from_git` | boolean | Whether it was read from a commit message. |
| `named[].commit_hash` | string or null | The commit it came from; null for what a person wrote. |
| `about` | array | What was written about it or about a line beside it, oldest first. |
| `about[]` | object | One event. |
| `about[].id` | integer | Its id, which `rigger event` reads it whole by. |
| `about[].card` | string or null | The [card](/rigger/reference/task/) it is about, by its key, when it is about one; `null` otherwise. |
| `about[].project` | string | The project it belongs to. |
| `about[].kind` | string | `decision`, `finding`, `pitfall`, `change`, `question` or `wish`. |
| `about[].date` | string | The day it was recorded, `YYYY-MM-DD`. |
| `about[].body` | string | The event's text. |
| `about[].from_git` | boolean | Whether it was read from a commit message. |
| `about[].commit_hash` | string or null | The commit it came from; null for what a person wrote. |
| `meanwhile` | array | What was written of nothing in particular while it was being done, oldest first. |
| `meanwhile[]` | object | One event. |
| `meanwhile[].id` | integer | Its id, which `rigger event` reads it whole by. |
| `meanwhile[].card` | string or null | The [card](/rigger/reference/task/) it is about, by its key, when it is about one; `null` otherwise. |
| `meanwhile[].project` | string | The project it belongs to. |
| `meanwhile[].kind` | string | `decision`, `finding`, `pitfall`, `change`, `question` or `wish`. |
| `meanwhile[].date` | string | The day it was recorded, `YYYY-MM-DD`. |
| `meanwhile[].body` | string | The event's text. |
| `meanwhile[].from_git` | boolean | Whether it was read from a commit message. |
| `meanwhile[].commit_hash` | string or null | The commit it came from; null for what a person wrote. |
| `after` | object or null | The task closed before it, after which `meanwhile` begins; null when there is none, or when nothing of the theme is closed yet. |
| `after.id` | integer | Its id. |
| `after.title` | string | Its text. |
| `after.status` | string | Its status, such as `new` or `done`. |
| `after.version` | string or null | The version it is in; null while it waits outside the plan. |
| `after.theme` | object or null | The theme it is a line of; null for a line that is a theme of its own. |
| `after.theme.id` | integer | The theme's id. |
| `after.theme.title` | string | Its title. |
| `after.created_at` | string | When it was written into the plan, RFC 3339 UTC. |
| `after.closed_at` | string or null | When it was closed, RFC 3339 UTC; null while it is open. |

A project prints its decisions, the newest version first.

<!-- json: why -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The project's name. |
| `versions` | array | The versions that have a decision. |
| `versions[]` | object | One version. |
| `versions[].version` | object or null | Which one; null for what was decided while nothing was being built. |
| `versions[].version.name` | string | The version, as the record spells it. |
| `versions[].version.title` | string or null | Its title. |
| `versions[].version.status` | string | Its state, such as `planned` or `shipped`. |
| `versions[].version.shipped_at` | string or null | The day it shipped, `YYYY-MM-DD`. |
| `versions[].version.shipped_ts` | string or null | The moment it was tagged, RFC 3339 UTC. |
| `versions[].themes` | array | Its decisions by what they are about; those about the version itself first. |
| `versions[].themes[]` | object | One group. |
| `versions[].themes[].theme` | string or null | The theme's title, or the text of a task that is in none; null for the version itself. |
| `versions[].themes[].decisions` | array | The decisions, oldest first. |
| `versions[].themes[].decisions[]` | object | One event. |
| `versions[].themes[].decisions[].id` | integer | Its id, which `rigger event` reads it whole by. |
| `versions[].themes[].decisions[].card` | string or null | The [card](/rigger/reference/task/) it is about, by its key, when it is about one; `null` otherwise. |
| `versions[].themes[].decisions[].project` | string | The project it belongs to. |
| `versions[].themes[].decisions[].kind` | string | `decision`, `finding`, `pitfall`, `change`, `question` or `wish`. |
| `versions[].themes[].decisions[].date` | string | The day it was recorded, `YYYY-MM-DD`. |
| `versions[].themes[].decisions[].body` | string | The event's text. |
| `versions[].themes[].decisions[].from_git` | boolean | Whether it was read from a commit message. |
| `versions[].themes[].decisions[].commit_hash` | string or null | The commit it came from; null for what a person wrote. |

With `--principle` it prints an array of the decisions standing on that principle, oldest first. With `--principles` it prints an array of pairs, each a principle's name and the number of decisions on it.

<!-- json: why -->
| Field | Type | Meaning |
| --- | --- | --- |
| `[]` | object | A decision standing on the principle, with `--principle`; a principle, with `--principles`. |
| `[].principle` | string | With `--principles`: the principle's name, as decisions spell it. |
| `[].decisions` | integer | With `--principles`: how many decisions stand on it. |
| `[].project` | string | The project the decision belongs to. |
| `[].kind` | string | The event's kind; always `decision`. |
| `[].at` | string | When it was recorded, RFC 3339 UTC. |
| `[].body` | string | The decision's text. |
| `[].version` | string or null | The version it was recorded against; null when it was against none. |

## A principle, across the line

A version is one window on the record. A principle is another, cut the other way: every decision that stands on one thing this line believes, from every project, oldest first.

```console
$ rigger why --principle "no users, no compatibility"
no users, no compatibility
6 decisions across 5 projects

2026-08-30 · sample
  Broke the format outright rather than reading both.
  ...
```

Read one project at a time, six such decisions look like six opinions. Read as one thread they are something the line learnt, with what it cost each time - which is what makes a principle arguable rather than a slogan.

Naming a project alongside narrows it to that project's share.

`--principles` prints the vocabulary: every name used, with how often.

```console
$ rigger why --principles
no users, no compatibility  —  6 decisions
measure the screen  —  3 decisions
```

A name nothing stands on is far likelier a misspelling than a new principle - these are typed by hand, months apart - so the answer lists the ones the record knows rather than an empty result.

Decisions carry a principle when they are recorded: see [`note --principle`](/rigger/reference/note/).

## Related

- [`note`](/rigger/reference/note/) - naming the principle a decision stands on.
- [`task note`](/rigger/reference/task/#writing-against-a-task) - writing about one task.
- [`find`](/rigger/reference/find/) - searching by word rather than by version.
- [`sync`](/rigger/reference/sync/) - what supplies the tags this window is drawn from.
- [`context`](/rigger/reference/context/) - the current stage and its open tasks.
