---
title: context
description: Print what an assistant needs to start a session on a project.
---

```
rigger context [PROJECT|CARD] [--json] [--explain] [--budget <TOKENS>]
```

Without a name it is the project of the directory you are in.

Prints the context packet: where the project stands, what is being built, what waits for you, what happened lately, and the one line the last session left behind. This is what an assistant reads instead of a project's notes, and it is the reason the record lives in a database.

```console
$ rigger context sample
# sample

C:\dev\sample
https://github.com/acme/sample.git
Last shipped: v0.2.0 on 2026-09-03
1 version planned, 2 tasks open
Gate: cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test

## Current stage: v0.3.0 · Search

What was read is found again by a word of it.

- full-text index [task 14]
- a query language [task 15]

## Waiting for the owner
- [2] Pick the release day.

## Wishes, not yet sorted
- [5] (charts asks) Read ODS too (+82 chars)

## Known about these tasks
- [7] 2026-08-20 · finding · The index is rebuilt whole when a sheet is renamed. (task 14)

## Recent
- [3] 2026-09-03 · decision · The record is the database — Prose cannot be filtered.

(Any [id] above reads whole with `rigger event <id>`.)

## The code
- src/read.rs - Reads a sheet, cell by cell.
- src/report.rs - The report: what it holds, and in what order.
(9 more modules; `nooma repo summary --under <path>` describes them)

## Next step
(left 2026-09-03)
Ship the importer next.
```

An answer of yours that opens something has a list of its own until it is [taken up](/rigger/reference/resolve/#what-an-answer-opens) (v0.75.0):

```
## Answered by the owner, to be taken up
- [9] 2026-09-04 · Beside the notes - Where does the second copy go? [8] - it opens: a copy off this disk
Once it is done, or the plan holds it: `rigger resolve 9`.
```

Its first lines also say what is out of order, and only then: a release that fell short of its shops, checks that are red, a [copy of the record](/rigger/reference/backup/#a-copy-that-was-not-taken) that was not taken.

## Of a ticket

Named by its key, or found by the [branch the folder is on](/rigger/reference/task/#named-where-a-project-is), a ticket has a [packet of its own](/rigger/reference/task/#the-packet-of-a-card): what is asked, where it is worked, what was decided and found, what waits, and the next step (v0.71.0).

## The budget

The packet has a token budget - 3000 by default, `--budget` to change it - and holds it. What a session cannot start without comes first and is never dropped: the state line, what waits for its release, the current stage and the [alpha](/rigger/reference/milestone/#milestone-alpha) beside it with their open tasks by [theme](/rigger/reference/theme/), what the project has written down, and the next step. Every open task carries the id [`task show`](/rigger/reference/task/) and `task status` take, and a theme the one [`theme close`](/rigger/reference/theme/) takes. What is written about the stage is told in full up to 600 characters; longer, and the packet names the command that reads it. The owner's queue and the recent events share what is left, and the packet says what it left out of either:

```
(16 more wishes left out by the budget; `--explain` names them)
(14 events left out by the budget - `--explain` names them - and 226 more are beyond the window)
```

Those lines are the point of the budget. A packet that quietly ended its list would look like a project where nothing else ever happened.

### One line per question and wish

A question or a wish is printed as the line it is known by - its bold heading when it opens with one, else its first sentence, cut at 120 characters - followed by how much more there is when that is more than a few words:

```
- [12] Tiers for the projects that have none (+455 chars)
```

A wish is written to be acted on cold, so it runs to paragraphs: what it is, where, how to fix it. Printed whole, forty of them came to twice the budget on a real record, and every session on that project started without a single recent event. A session needs to know what is queued, not to read the queue; the one it picks up it reads whole with [`event`](/rigger/reference/event/), by the id in brackets.

### The queue's share

The questions and the wishes may take what the events do not need, and never less than half of what is left after the fixed sections - so a long queue cannot crowd out what was decided lately, and a short history does not leave the budget idle. Within its share the queue is paid for in this order:

1. the questions waiting for you, oldest first;
2. the wishes a neighbour placed, oldest first - somebody is waiting on each;
3. the rest of the wishes, newest first - the newest is the tail of the work just done.

The first line that does not fit ends the queue, so what is left out is always the end of that order. Each list is still printed in the order it was recorded. Questions left out are counted with a pointer to [`inbox`](/rigger/reference/inbox/), which lists every one; wishes left out are named by `--explain`.

### The code's share

At most 500 tokens, and never over a quarter of what is left when the queue has been paid for: the code can be read where it is, and a decision cannot be read anywhere but here. `rigger config context.code` changes the number, for the record or for one project, and `0` leaves the code out.

## Work put down

A task [asleep](/rigger/reference/task/#putting-work-down) until a day is left out of the stage and counted in its place, and a stage whose every open task is frozen or asleep is passed over for the next planned version and named:

```
## Current stage: v0.4.0 · Export
- write the exporter [task 21]
(1 task asleep until 2026-10-14)
(set aside: v0.3.0 · Search (1 frozen))
```

Counted rather than dropped for the same reason the budget says what it left out: a stage that silently lost a task reads as a stage with less to do.

The two numbers are different facts and are counted apart. The first is what the budget refused. The second is what is older than the window the packet looks at - two hundred events - which no budget would have reached anyway and which [`find`](/rigger/reference/find/) is for. Adding them made a project with four hundred events of history look as though a session had been denied four hundred of them.

Long events are summarised rather than truncated at a fixed width: the packet keeps the heading and the first sentence of the reasoning, then says how many characters remain. A decision in a real hub runs to fifteen hundred characters, and three of them at full length would crowd out a dozen others. Every line carries its id, and [`event`](/rigger/reference/event/) reads the rest.

## `--explain`

Shows what each section costs, so an over-budget packet can be understood rather than guessed at:

```console
$ rigger context sample --explain
...
## Cost
state             32 tokens
current stage     18 tokens
questions          7 tokens
wishes            12 tokens
events            21 tokens
documents          9 tokens
code              44 tokens
next step          6 tokens
total            152 tokens of 3000

## Left out
2026-09-12  wish        24t  [9] Export the report as PDF — the queue's share of the budget is spent
2026-09-17  decision   244t  [41] The address of the action is in the shortcut, not the button… — over the budget
2026-09-16  pitfall    197t  [38] Backticks in an argument are run by the shell and spoil the record.… — over the budget
```

It also names what the budget refused, one line each with its id and the reason. A count tells a session that something is missing; only the names let it go and get the one it needs - with [`event`](/rigger/reference/event/) by its id, or [`find`](/rigger/reference/find/) and [`why`](/rigger/reference/why/) for the story around it. The list is not carried in an ordinary packet: an account of the budget would be spent out of the budget.

Token counts are estimated from characters, not measured with a tokeniser: the number decides how much history to include, and an estimate that errs high is the safe direction.

## What the project has written down

One line per [document](/rigger/reference/doc/) - its kind, its title, when it last changed, and the command that opens it:

```
## Written down
- vision · Vision of sample · 2026-09-12 — `rigger doc show sample vision`
- rituals · Rituals of sample · 2026-09-15 — `rigger doc show sample rituals`
```

The documents themselves are not in the packet: a vision runs to thousands of characters and would eat it whole. But a session that does not know a vision exists cannot ask for it, and the commonest way to contradict one is not to have heard of it.

The vision, the decisions and the rituals are always named. Of the notes, which a project gathers for years, the eight that changed last are, with a count of the older ones: ``(24 older notes: `rigger doc list sample`)``.

## Known about these tasks

What was decided, found or hit about the tasks of the current stage before it began, of whatever age: a decision that a task was weighed and left alone, or what a trap cost the last time, is of no use to a session that learns of it afterwards (v0.65.0). One line at most for a task, five at most in all, and never over a quarter of what the budget has left; when nothing in the record is near a task, nothing is said of it. Only the project's own record is asked. The same lines come when the [stage is planned](/rigger/reference/version/#version-add).

## The code

What the modules under work are, a line each (v0.55.0), so that a session does not open file after file to find out where a thing lives. rigger has no index of the code; [nooma](https://github.com/lacodda/nooma), the line's offline search, has one, and says of each module what its own opening comment says. Where nooma is not installed, or has not read the repository, the packet is simply without this section.

- **Which modules:** those the latest twenty recorded changes touched most, then the rest by path, as many as [the share](#the-codes-share) holds; they are listed by path. A module with no opening comment has nothing to say and is left out, and so are tests. The rest are counted.
- **How fresh:** the packet asks only for what the index already holds, so a session never waits for a repository to be read. The index is brought up to date when a [sitting](/rigger/reference/session/) ends. Where the repository has moved on since, the section says which commit it speaks of: `(as of 3f2a9c1, the last nooma read)`.
- **Which nooma:** the one on the `PATH`, or the one `RIGGER_NOOMA` names.

## `--json`

The same packet as data, for a tool that renders it or an editor that feeds it to a model. Every field of the text form is there, plus the counts of what was left out, and `dropped` when `--explain` filled it. A question or a wish is its `head` and the number of characters `more` the whole runs to, as in the text form; [`event`](/rigger/reference/event/) reads it whole.

<!-- json: context -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The project's name. |
| `state` | object | Where the project stands. |
| `state.path` | string | The project's directory. |
| `state.kind` | string | `repo`, `folder` (a directory of work with no repository - git is never asked, and the text form says so under the path) or `service`. |
| `state.remote` | string or null | The git remote's URL, when there is one. |
| `state.last_shipped` | string or null | The newest shipped version. |
| `state.last_shipped_on` | string or null | The day it shipped, `YYYY-MM-DD`. |
| `state.delivery_short` | string | How far the newest version got past its tag, when that falls short of installable: `tag-only`, `no-assets`, `released`, `publish-running` or `publish-failed`. Absent when delivery is complete. |
| `state.owed` | array | What the newest version's `release.toml` promises for after the publish and nobody has [said was done](/rigger/reference/note/#installed-deployed). Absent when it owes nothing. |
| `state.owed[]` | string | `install` or `deploy`. |
| `state.checks` | array | The branches whose [checks](/rigger/reference/sync/#the-checks-of-the-branches) call for work: red, or cut short. Absent when there are none. |
| `state.checks[]` | object | One of them. |
| `state.checks[].standing` | string | `unchecked`, `running`, `green`, `cut-short` - none failed, and one was cancelled before it said anything - or `red`. |
| `state.checks[].branch` | string | The branch, as GitHub names it. |
| `state.checks[].main` | boolean | Whether it is the main one, and not `next`, where a milestone is built. |
| `state.checks[].commit` | string | The hash of its newest commit. |
| `state.checks[].subject` | string | That commit's subject. |
| `state.checks[].done` | integer | How many of its checks have ended. |
| `state.checks[].total` | integer | How many there are. |
| `state.checks[].unpassed` | array | Those that ended and did not pass. |
| `state.checks[].unpassed[]` | object | One of them. |
| `state.checks[].unpassed[].workflow` | string or null | The workflow it is a job of; `null` for a status another service set. |
| `state.checks[].unpassed[].job` | string | Its name. |
| `state.checks[].unpassed[].how` | string | `failed`, `cancelled` or `timed-out`. |
| `state.checks[].unpassed[].url` | string or null | Where to read about it. |
| `state.checks[].red_since` | string or null | Since when the branch has been red, in RFC 3339 UTC. It stays until its checks have all passed. |
| `state.checks[].read_at` | string | When GitHub was asked, in RFC 3339 UTC. |
| `state.copies_missed` | array | The places the day's copy of the record [did not get to](/rigger/reference/backup/#a-copy-that-was-not-taken). Absent when there are none. |
| `state.copies_missed[]` | object | One of them. |
| `state.copies_missed[].place` | string | `beside` the record, or `elsewhere`: the second place. |
| `state.copies_missed[].since` | string or null | When the last copy there was taken, in RFC 3339 UTC; `null` when none is known. |
| `state.copies_missed[].why` | string or null | What stopped the last that was tried; `null` when it could not be written down. |
| `state.early` | object | The newest [early build](/rigger/reference/sync/#early-builds) of a version not out yet. Absent when there is none. |
| `state.early.version` | string | Its tag, as `v2.0.0-alpha.1`. |
| `state.early.shipped_at` | string | The day it went out, `YYYY-MM-DD`. |
| `state.versions_planned` | integer | How many versions are planned and unshipped. |
| `state.later` | object | What waits [outside the plan](/rigger/reference/later/). |
| `state.later.candidates` | integer | Milestones waiting for their turn. |
| `state.later.events` | integer | Events that have not happened. |
| `state.later.reserve` | integer | Tasks in reserve, still open. |
| `state.tail` | string | What a turn should start with when the plan needs something done to it: the [tail](/rigger/reference/tail/) in a few words. Absent otherwise. |
| `state.tasks_open` | integer | How many tasks are open. |
| `state.days_quiet` | integer or null | Days since anything was recorded about the project or committed to it. |
| `state.commits_since_tag` | integer or null | Commits since the newest tag, as the last `sync` read them. |
| `state.days_since_commit` | integer or null | Days since the last commit. |
| `state.since_last_session` | object or null | What happened since the last session ended; `null` when none has. |
| `state.since_last_session.ended_at` | string | When the last session ended, an RFC 3339 UTC moment. |
| `state.since_last_session.days_ago` | integer or null | Days since that moment. |
| `state.since_last_session.events` | integer | Events recorded since, not counting commits. |
| `state.since_last_session.commits` | integer | Changes read from commit messages since. |
| `state.gate` | string or null | The command that says the project is fit to commit: [from its `release.toml`](/rigger/reference/gate/#where-the-gate-comes-from) when that states one. |
| `state.retired` | object | When and why the project was [retired](/rigger/reference/project/#project-retire). Absent while it is in the work. |
| `state.retired.since` | string | When it was retired, an RFC 3339 UTC moment. |
| `state.retired.decision` | integer or null | The id of the decision that retired it, which `rigger event` reads. |
| `state.retired.head` | string or null | That decision's first line. |
| `current` | object or null | The current stage: the first planned version with open work that is not all put down; `null` when there is none. |
| `current.version` | string | The stage's version, like `v0.3.0`. |
| `current.title` | string or null | The stage's title. |
| `current.notes` | string or null | What is [written about it](/rigger/reference/version/#version-add) beyond its tasks, in full. |
| `current.milestone` | object or null | What it [promises](/rigger/reference/milestone/), for a major version; `null` for any other. |
| `current.milestone.promise` | string or null | What it will be, in one line. |
| `current.milestone.conditions` | array | What has to be true for it to go out. |
| `current.milestone.conditions[]` | object | One condition. |
| `current.milestone.conditions[].id` | integer | Its id, which `milestone met` takes. |
| `current.milestone.conditions[].text` | string | Its words. |
| `current.milestone.conditions[].met_at` | string or null | When it was said to be met, in RFC 3339 UTC; `null` while it is not. |
| `current.tasks` | array | The stage's open tasks that are not put down. |
| `current.tasks[]` | object | One task. |
| `current.tasks[].id` | integer | The task's id. |
| `current.tasks[].status` | string | One of `new`, `active`, `waiting-handoff`, `frozen`, `done`, `dropped`. |
| `current.tasks[].title` | string | The task's title. |
| `current.tasks[].woke` | string or null | The day it came back from sleep as `YYYY-MM-DD`, while that is today or yesterday; `null` otherwise. The packet marks it `back from sleep`. |
| `current.tasks[].theme` | object or null | The [theme](/rigger/reference/theme/) it is a task of, or `null`: then it is one of its own. |
| `current.tasks[].theme.id` | integer | The theme's id. |
| `current.tasks[].theme.title` | string | Its title. |
| `current.tasks[].theme.mockup` | object or null | The [mockup](/rigger/reference/theme/#theme-mockup) it begins with; null when it needs none. |
| `current.tasks[].theme.mockup.state` | string | `needed`, `waits` for the owner, or `approved`. |
| `current.tasks[].theme.mockup.url` | string or null | Where it is, once there is one. |
| `current.asleep` | array | Open tasks asleep until a day; counted in the text packet, listed here. |
| `current.asleep[]` | object | One sleeping task. |
| `current.asleep[].id` | integer | The task's id. |
| `current.asleep[].status` | string | The task's status, as in `current.tasks[].status`. |
| `current.asleep[].title` | string | The task's title. |
| `current.asleep[].snoozed_until` | string | The day it wakes, `YYYY-MM-DD`. |
| `current.asleep[].woke` | null | Always `null`: a task asleep has not come back yet. |
| `current.asleep[].theme` | object or null | The [theme](/rigger/reference/theme/) it is a task of, or `null`: then it is one of its own. |
| `current.asleep[].theme.id` | integer | The theme's id. |
| `current.asleep[].theme.title` | string | Its title. |
| `current.asleep[].theme.mockup` | object or null | The [mockup](/rigger/reference/theme/#theme-mockup) it begins with; null when it needs none. |
| `current.asleep[].theme.mockup.state` | string | `needed`, `waits` for the owner, or `approved`. |
| `current.asleep[].theme.mockup.url` | string or null | Where it is, once there is one. |
| `current.set_aside` | array | Earlier versions whose open work is all frozen or asleep. |
| `current.set_aside[]` | object | One version set aside. |
| `current.set_aside[].version` | string | The version. |
| `current.set_aside[].title` | string or null | The version's title. |
| `current.set_aside[].frozen` | integer | How many of its open tasks are frozen. |
| `current.set_aside[].asleep` | integer | How many of its open tasks are asleep. |
| `current.set_aside[].unseen` | integer | How many wait for the owner to look at a mockup. |
| `assembled` | array | Versions with nothing left but their release, the first to go out first. |
| `assembled[]` | object | One of them. |
| `assembled[].version` | string | The version. |
| `assembled[].title` | string or null | Its title. |
| `gap_limit` | integer | With this many of them [no other version begins](/rigger/reference/queue/#the-gap); 0 sets no limit. |
| `alpha` | object or null | The milestone [built beside the stable line](/rigger/reference/milestone/#milestone-alpha); `null` when there is none. |
| `alpha.version` | string | Its number. |
| `alpha.title` | string or null | Its title. |
| `alpha.notes` | string or null | What is [written about it](/rigger/reference/version/#version-add) beyond its tasks, in full. |
| `alpha.milestone` | object | What it [promises](/rigger/reference/milestone/). |
| `alpha.milestone.promise` | string or null | What it will be, in one line. |
| `alpha.milestone.conditions` | array | What has to be true for it to go out. |
| `alpha.milestone.conditions[]` | object | One condition. |
| `alpha.milestone.conditions[].id` | integer | Its id, which `milestone met` takes. |
| `alpha.milestone.conditions[].text` | string | Its words. |
| `alpha.milestone.conditions[].met_at` | string or null | When it was said to be met, in RFC 3339 UTC; `null` while it is not. |
| `alpha.tasks` | array | Its open tasks that are not asleep. |
| `alpha.tasks[]` | object | One task. |
| `alpha.tasks[].id` | integer | The task's id. |
| `alpha.tasks[].status` | string | Its status. |
| `alpha.tasks[].title` | string | Its title. |
| `alpha.tasks[].woke` | string or null | The day it came back from sleep, while that is today or yesterday; `null` otherwise. |
| `alpha.tasks[].theme` | object or null | The [theme](/rigger/reference/theme/) it is a task of, or `null`: then it is one of its own. |
| `alpha.tasks[].theme.id` | integer | The theme's id. |
| `alpha.tasks[].theme.title` | string | Its title. |
| `alpha.tasks[].theme.mockup` | object or null | The [mockup](/rigger/reference/theme/#theme-mockup) it begins with; null when it needs none. |
| `alpha.tasks[].theme.mockup.state` | string | `needed`, `waits` for the owner, or `approved`. |
| `alpha.tasks[].theme.mockup.url` | string or null | Where it is, once there is one. |
| `alpha.asleep` | array | Its open tasks asleep until a day. |
| `alpha.asleep[]` | object | One sleeping task. |
| `alpha.asleep[].id` | integer | The task's id. |
| `alpha.asleep[].status` | string | Its status. |
| `alpha.asleep[].title` | string | Its title. |
| `alpha.asleep[].snoozed_until` | string | The day it wakes, `YYYY-MM-DD`. |
| `alpha.asleep[].woke` | null | Always `null`: a task asleep has not come back yet. |
| `alpha.asleep[].theme` | object or null | The [theme](/rigger/reference/theme/) it is a task of, or `null`: then it is one of its own. |
| `alpha.asleep[].theme.id` | integer | The theme's id. |
| `alpha.asleep[].theme.title` | string | Its title. |
| `alpha.asleep[].theme.mockup` | object or null | The [mockup](/rigger/reference/theme/#theme-mockup) it begins with; null when it needs none. |
| `alpha.asleep[].theme.mockup.state` | string | `needed`, `waits` for the owner, or `approved`. |
| `alpha.asleep[].theme.mockup.url` | string or null | Where it is, once there is one. |
| `alpha.ready` | boolean | Its tasks are done and its conditions met: its release is left. |
| `blockers` | array | What stops this project's tag and is out of reach, oldest first; never left out by the budget. |
| `blockers[]` | object | One [blocker](/rigger/reference/go/#when-something-out-of-reach-stops-the-tag). |
| `blockers[].id` | integer | Its id; `rigger event` reads it whole and [`resolve`](/rigger/reference/resolve/) clears it. |
| `blockers[].head` | string | The line it is known by. |
| `blockers[].more` | integer | How many characters longer the whole is than `head`. |
| `blockers[].since` | string | The day it was recorded, as `YYYY-MM-DD`. |
| `blockers[].days` | integer | How many days it has stood. |
| `blockers[].waits_for` | string | `owner` or `service`. |
| `blockers[].look_again` | boolean | It waits for a service and nobody has looked for three days, so it no longer keeps the project out of the queue. |
| `answers` | array | What the owner has answered and nobody has [taken up](/rigger/reference/resolve/#what-an-answer-opens) yet, oldest first; never left out by the budget. |
| `answers[]` | object | One answer. |
| `answers[].id` | integer | The decision it was recorded as; [`resolve`](/rigger/reference/resolve/) takes it up. |
| `answers[].head` | string | The line it is known by. |
| `answers[].date` | string | The day it was given, `YYYY-MM-DD`. |
| `answers[].opens` | array | What the question said an answer lets through. |
| `answers[].opens[]` | string | One thing. |
| `questions` | array | Questions waiting for the owner. |
| `questions[]` | object | One question. |
| `questions[].id` | integer | The question's id; `rigger event` reads it whole. |
| `questions[].head` | string | The line it is known by: its bold heading, or its first sentence. |
| `questions[].more` | integer | How many characters longer the whole is than `head`. |
| `questions[].due` | string | The day an answer is needed by, `YYYY-MM-DD`. Absent when no day was set. |
| `questions_omitted` | integer | How many questions the budget left out - the newest. |
| `wishes` | array | Wishes not yet sorted into the plan, the ones the budget kept. |
| `wishes[]` | object | One wish. |
| `wishes[].waits` | boolean | Present and true when the neighbour's stage is waiting for it. |
| `wishes[].id` | integer | The wish's id; `rigger event` reads it whole. |
| `wishes[].head` | string | The line it is known by: its bold heading, or its first sentence. |
| `wishes[].more` | integer | How many characters longer the whole is than `head`. |
| `wishes[].asked_by` | string | The neighbour project that asked for it. Absent for the owner's own wishes. |
| `wishes_omitted` | integer | How many wishes the budget left out. |
| `known` | array | What is [known about the tasks](#known-about-these-tasks) of the current stage; empty when nothing is. |
| `known[]` | object | One of them. |
| `known[].task` | integer | The id of the task it is about. |
| `known[].id` | integer | Its id. |
| `known[].project` | string | The project it was recorded against. |
| `known[].kind` | string | `decision`, `finding` or `pitfall`. |
| `known[].day` | string | The day it was recorded, `YYYY-MM-DD`. |
| `known[].says` | string | What it says, in one line. |
| `events` | array | Recent events the budget kept, newest first. |
| `events[]` | object | One event. |
| `events[].id` | integer | The event's id; `rigger event` reads it whole. |
| `events[].kind` | string | The event's kind, such as `decision`, `finding`, `pitfall` or `change`. |
| `events[].date` | string | The day it was recorded, `YYYY-MM-DD`. |
| `events[].body` | string | The event's text. |
| `documents` | array | The handwritten texts the project has; named, not included. Of its notes, the eight that changed last. |
| `documents[]` | object | One document. |
| `documents[].kind` | string | The document's kind, such as `vision` or `rituals`. |
| `documents[].slug` | string | The name `rigger doc show` takes. |
| `documents[].title` | string | The document's title. |
| `documents[].updated_at` | string | When it was last written, an RFC 3339 UTC moment. |
| `documents_omitted` | integer | How many older notes are not among them. |
| `code` | object or null | What the [modules under work](#the-code) are; `null` where nooma is not installed or has not read the repository. |
| `code.commit` | string | The commit nooma read the repository at. |
| `code.behind` | boolean | The repository has moved on since that commit. |
| `code.modules` | array | The modules named, in the order of their paths. |
| `code.modules[]` | object | One module. |
| `code.modules[].path` | string | Its file, from the root of the repository. |
| `code.modules[].head` | string | The first sentence of the comment it opens with. |
| `code.omitted` | integer | How many more say what they are and did not fit. |
| `next_step` | object or null | The [line the last session left behind](#next-step); `null` when none did. |
| `next_step.text` | string | The line. |
| `next_step.day` | string | The day it was left, `YYYY-MM-DD`. |
| `next_step.shipped_since` | array | The versions that have gone out since, the earliest first. |
| `next_step.shipped_since[]` | string | One version. |
| `events_omitted` | integer | How many recent events the budget left out. |
| `events_beyond_window` | integer | How many events are older than the window the packet looks at. |
| `dropped` | array | Only with `--explain`: the questions, wishes and events the budget left out, in the order it refused them. |
| `dropped[]` | object | One line left out. |
| `dropped[].id` | integer | Its id; `rigger event` reads it whole. |
| `dropped[].kind` | string | Its kind: `question`, `wish`, `decision`, `finding`, `pitfall`, `change` and the rest. |
| `dropped[].date` | string | The day it was recorded, `YYYY-MM-DD`. |
| `dropped[].head` | string | Its first line, so it can be asked for by name. |
| `dropped[].tokens` | integer | What it would have cost, in estimated tokens. |
| `dropped[].why` | string | Why it was left out. |

Of a [ticket](#of-a-ticket) it is what [`task context`](/rigger/reference/task/#the-packet-of-a-card) prints, `card` and `packet`.

## Next step

The one line the last session left for this one, with the day it was left. When versions have gone out since, it says which (v0.66.0):

```
## Next step
(left 2026-09-03, before v0.3.0 to v0.5.0 went out: read it beside the plan above)
Release v0.3.0, then start on the importer.
```

A line is left by a session that is about to end, and most often names the version in hand. Once that version is out the line is history, and used to read as if it were not.

## Since the last sitting

When a [session](/rigger/reference/session/) has ended before, the state opens with a line saying where it stopped and what has happened since:

```
Last session ended yesterday: 3 events recorded, 7 changes committed
```

The question a returning assistant has is not "what has been going on" but "what changed while I was away" - and without this line the packet's recent events are undated history that every session re-reads from the top.

## Related

- [`event`](/rigger/reference/event/) - reading one line of the packet whole.
- [`find`](/rigger/reference/find/) - searching the events this packet samples from.
- [`why`](/rigger/reference/why/) - the whole story behind one version.

- [`note`](/rigger/reference/note/) - record what this session found, decided or is leaving for the next one.
- [`import`](/rigger/reference/import/) - fill the record from a hub before the first packet.
- [`gate`](/rigger/reference/gate/) - running the command the packet prints on the `Gate:` line.
