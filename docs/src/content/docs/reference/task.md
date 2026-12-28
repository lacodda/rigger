---
title: task
description: Task cards - the desk's unit of work - and the status of any task.
---

```
rigger task new <TITLE> [--id <KEY>] [--alias <TEXT>]... [--project <NAME>]... [--branch <BRANCH>] [--summary <TEXT>]
rigger task find <QUERY> [--json]
rigger task open <CARD>
rigger task active [--json]
rigger task close [<TASK>...] [--status <STATUS>] [--json]
rigger task show <CARD> [--json]
rigger task context <CARD> [--budget <TOKENS>]
rigger task link <CARD> <PROJECT> [--branch <BRANCH>] [--role <TEXT>]
rigger task list [--status open|all|<STATUS>] [--snoozed] [--json]
rigger task rename <CARD> <KEY>
rigger task alias <CARD> <TEXT>
rigger task summary <CARD> <TEXT>
rigger task note <CARD> <TEXT> [--kind <KIND>]
rigger task status <TASK>... <STATUS> [--json]
rigger task snooze <TASK> --until <DAY>
rigger task unsnooze <TASK>
rigger task freeze <TASK> [--why <TEXT>]
rigger task handoff [<CARD>] --to <WHO> [--json]
rigger task incoming [--all] [--json]
rigger task take <KEY> [--project <NAME>]... [--branch <BRANCH>]
```

At a desk the unit of work is not a version but a ticket: an id, a title, a branch in each of the repositories it touches, and everything learnt while working it. A **card** is that ticket in the record. It used to be a folder of seven markdown files kept by a script; now it is a row, its links, and the events written against it - and the packet an assistant starts from is composed rather than read aloud.

Cards live in the desk, a project the record keeps for itself, made the first time a card is. `<CARD>` anywhere below is a card's key, one of its aliases, or its id; case does not matter. A whole day of it is in [A day with tickets](/rigger/guides/tickets/).

### Named where a project is

Since v0.71.0 a card's key, alias or id stands wherever work is spoken of by a project's name: [`context`](/rigger/reference/context/), [`show`](/rigger/reference/show/), [`session`](/rigger/reference/session/#a-session-on-a-ticket), [`note`](/rigger/reference/note/), [`ask`](/rigger/reference/ask/), [`why`](/rigger/reference/why/), [`queue`](/rigger/reference/queue/#at-a-desk), [`go`](/rigger/reference/go/#at-a-desk), and the tools of the [MCP server](/rigger/reference/mcp/) beside them. A project of the same name comes first. What only a project has - a plan of versions, a release, a hub - says that it was given a card.

At a desk the name may be left out, and the folder says which ticket it is:

| Where you are | What is meant |
| --- | --- |
| in a repository whose branch names a card, or is linked to one | that card |
| in a repository on any other branch, or on one that names two | the repository |
| in a folder that is in no repository | the card in hand |

In a line of products the folder is the project, whatever branch it is on.

## Finding the card a line means

A task arrives as a line of text: `ACME-7310`, an id with a title after it, two customer numbers and a description, or just the description. Ids change when a task moves between trackers while the title stays, so the line is looked up by everything it holds - the ids, the numbers and the words - and the answer says how sure it is:

```console
$ rigger task find "ACME-7310 rtf files are not supported"
100  ACME-7310  new              rtf files are not supported  (id=ACME-7310)

take ACME-7310: it is the one.
```

| Verdict | When | What to do |
| --- | --- | --- |
| `take` | an id matched, or one card's title is close enough and no other is | take it; ask nothing |
| `ask` | one card is middling, or several are close | show them; the owner picks, or says it is new |
| `new` | nothing is close | make a card |

A duplicate card is worse than one more question, so the middle is wide on purpose. The scoring came from a script that ran a desk for a year: an id match is certain; a title is compared by the Dice coefficient over character bigrams (robust to typos and inflection) and by the share of the query's words found in it (a short query against a long title is not penalised); a customer case number found in the card lifts it. The weak trail is reported too - an id or a number mentioned only in what was written against another card, which is how a task that moved is caught:

```
mentioned 561207: ACME-9 - another card
```

`task find --json` prints the verdict, the hits and the weak trail:

<!-- json: task find -->
| Field | Type | Meaning |
| --- | --- | --- |
| `verdict` | string | What to do: `take`, `ask` or `new`. |
| `hits` | array | The candidate cards, best first. |
| `hits[]` | object | One candidate. |
| `hits[].key` | string | The candidate's key. |
| `hits[].score` | integer | How well it matches, up to 100. |
| `hits[].status` | string | The candidate's status. |
| `hits[].title` | string | The candidate's title. |
| `hits[].why` | string | Why it scored: what matched. |
| `mentions` | array | Cards whose notes mention an id or number of the query. |
| `mentions[]` | object | One weak trail. |
| `mentions[].key` | string | The key of the card the mention was written against. |
| `mentions[].needle` | string | The id or number that was mentioned. |
| `mentions[].title` | string | That card's title. |

## Making and keeping a card

```console
$ rigger task new "rtf files are not supported" --id ACME-7310 --project webapp --branch fix/rtf
Made card ACME-7310 and opened it: rtf files are not supported
  webapp (C:\work\webapp) on fix/rtf
```

Without `--id` the card gets a local key, `LOCAL-<day>-<n>`, and says so; when the tracker names the task, `task rename` gives the card the id and keeps the old key as an alias - things already refer to it. `task alias` adds another name a task goes by; `task summary` says what it is in one paragraph; `task link` names a repository it is worked in, with the branch and what the repository is to the task.

The card just made is the one **in hand**. `task open` puts another there; `task active` says which; a card left in hand longer than a working day is not in hand any more, so a desk that forgot to close it yesterday is not told today that it is. `task close` closes the card in hand - or the tasks named, cards and lines of a plan alike - as `done`, or as the `--status` given; a card closed is not in hand any more.

Under `--json` the commands that write a card (`task new`, `open`, `link`, `rename`, `alias`, `summary`, `take`) print the card as it now stands and its links:

<!-- json: task new, task open, task link, task rename, task alias, task summary, task take -->
| Field | Type | Meaning |
| --- | --- | --- |
| `card` | object | The card as it now stands. |
| `card.id` | integer | The card's numeric id. |
| `card.key` | string | The card's key: a tracker id such as `ACME-7310`, or a local `LOCAL-<day>-<n>`. |
| `card.title` | string | The card's title. |
| `card.status` | string | The card's status: `new`, `active`, `waiting-handoff`, `frozen`, `done` or `dropped`. |
| `card.aliases` | array | Other names the card goes by. |
| `card.aliases[]` | string | One alias. |
| `card.summary` | string or null | The one-paragraph summary, `null` when none is set. |
| `card.created_at` | string | When the card was made, in RFC 3339 UTC. |
| `card.updated_at` | string or null | When the card last changed, in RFC 3339 UTC. |
| `card.snoozed_until` | string or null | The day the card sleeps until as `YYYY-MM-DD`, `null` when it is awake. |
| `card.woke` | string or null | The day the card came back from sleep as `YYYY-MM-DD`, while that is today or yesterday; `null` otherwise. |
| `links` | array | The repositories the card is worked in. |
| `links[]` | object | One repository link. |
| `links[].project` | string | The recorded project's name. |
| `links[].path` | string | The repository's path. |
| `links[].branch` | string or null | The branch the card is worked on there, `null` when none is named. |
| `links[].role` | string or null | What the repository is to the task, `null` when not said. |

`task active --json` prints the card in hand as a bare card, or `null` when none is in hand:

<!-- json: task active -->
| Field | Type | Meaning |
| --- | --- | --- |
| `id` | integer | The card's numeric id. |
| `key` | string | The card's key: a tracker id such as `ACME-7310`, or a local `LOCAL-<day>-<n>`. |
| `title` | string | The card's title. |
| `status` | string | The card's status: `new`, `active`, `waiting-handoff`, `frozen`, `done` or `dropped`. |
| `aliases` | array | Other names the card goes by. |
| `aliases[]` | string | One alias. |
| `summary` | string or null | The one-paragraph summary, `null` when none is set. |
| `created_at` | string | When the card was made, in RFC 3339 UTC. |
| `updated_at` | string or null | When the card last changed, in RFC 3339 UTC. |
| `snoozed_until` | string or null | The day the card sleeps until as `YYYY-MM-DD`, `null` when it is awake. |
| `woke` | string or null | The day the card came back from sleep as `YYYY-MM-DD`, while that is today or yesterday; `null` otherwise. |

`task list --json` prints an array of the cards listed:

<!-- json: task list -->
| Field | Type | Meaning |
| --- | --- | --- |
| `[]` | object | One card. |
| `[].id` | integer | The card's numeric id. |
| `[].key` | string | The card's key: a tracker id such as `ACME-7310`, or a local `LOCAL-<day>-<n>`. |
| `[].title` | string | The card's title. |
| `[].status` | string | The card's status: `new`, `active`, `waiting-handoff`, `frozen`, `done` or `dropped`. |
| `[].aliases` | array | Other names the card goes by. |
| `[].aliases[]` | string | One alias. |
| `[].summary` | string or null | The one-paragraph summary, `null` when none is set. |
| `[].created_at` | string | When the card was made, in RFC 3339 UTC. |
| `[].updated_at` | string or null | When the card last changed, in RFC 3339 UTC. |
| `[].snoozed_until` | string or null | The day the card sleeps until as `YYYY-MM-DD`, `null` when it is awake. |
| `[].woke` | string or null | The day the card came back from sleep as `YYYY-MM-DD`, while that is today or yesterday; `null` otherwise. |

## Tickets from kasl's inbox

At a desk the tracker is already being asked: [kasl](https://kasl.lacodda.com/) polls it for the issues assigned to the person and keeps them in its inbox - new, changed, taken, asleep, gone. Since v0.25.0 rigger reads that inbox instead of asking the tracker a second time, with a second set of credentials and a second answer to the same question.

```console
$ rigger task incoming
kasl's inbox: 14 tickets - 3 without a card, 1 gone with the card still open

Without a card:
  ACME-4131  taken  In Progress    Export drops the footer
  ACME-4200         Open           Import skips empty rows
  ACME-4212         Open           The report header wraps
Take one with: rigger task take <KEY>

The ticket has gone - closed or reassigned - and the card is open:
  ACME-3999  active           gone 2026-09-24  Old import bug
Close one with: rigger task close <KEY>
```

The tickets **without a card** are the ones present in the tracker that no card is named by - by its key or by an alias - in kasl's order, with the ones already taken in kasl first: the person has said those are theirs. A ticket put to sleep in kasl is not waiting and is not listed; the first ten are named and the rest counted, unless `--all`. The cards **whose ticket has gone** are the open ones kasl has seen leave the tracker: the work may be over, or somebody else's now.

`rigger task take <KEY>` makes a card from a ticket by its key alone - the title is the tracker's, so nobody types it twice - puts it in hand, and takes `--project` and `--branch` as [`task new`](#making-and-keeping-a-card) does. A ticket that already has a card is put in hand instead of being made twice:

```console
$ rigger task take ACME-4131
Made card ACME-4131 from kasl's inbox and opened it: Export drops the footer
  ticket: In Progress · priority High · score 8 · taken 2026-09-21
          https://tracker.example.com/browse/ACME-4131
```

In a ticket profile, [`rigger inbox`](/rigger/reference/inbox/#tickets-taken-in-kasl-without-a-card) names the tickets taken in kasl that still have no card in one line, beside the questions waiting on you, so they are seen where everything waiting is looked at.

The ticket's facts are not copied into the card. They stay kasl's, and a card that is a ticket shows them on its [screen](#what-git-says-about-a-card) and in its [packet](#the-packet-of-a-card) as kasl says them at that moment - including that it has gone.

### The shape rigger reads from kasl

rigger runs `kasl inbox list --all --snoozed --json` - `--all` keeps the tickets that have gone from the tracker, `--snoozed` the sleeping ones - and gives it five seconds. The answer is one object:

```json
{ "issues": [{
  "key": "ACME-4131", "summary": "Export drops the footer",
  "status": "In Progress", "priority": "High", "score": 8.0,
  "url": "https://tracker.example.com/browse/ACME-4131",
  "first_seen": "2026-09-19T09:00:00", "taken_at": "2026-09-21T10:00:00",
  "pinned": false, "snoozed_until": null, "gone_at": null
}] }
```

| Field | What it holds |
| --- | --- |
| `issues` | the tickets, in the order kasl lists them |
| `key` | the ticket's id, as the tracker spells it |
| `summary` | its title - what `task take` names the card |
| `status` | the tracker's status, by name |
| `priority` | the tracker's priority, by name |
| `score` | the ranking field kasl sorts by, when the tracker has one |
| `url` | where the ticket is in the tracker |
| `first_seen` | when kasl first saw it |
| `taken_at` | when the person took it in kasl |
| `pinned` | whether it is pinned in kasl |
| `snoozed_until` | when a ticket put to sleep is due back |
| `gone_at` | when it stopped appearing in the tracker: closed, or given to somebody else |

Only `key` and `summary` are required; every other field may be missing or `null`, and a field rigger does not know is ignored, so kasl can say more without breaking the reader. Moments are kasl's local time, and rigger shows the day of them.

`task incoming` and `task take` say so when kasl cannot answer - none installed, or a kasl whose inbox has no `--json` yet - and fail. A card's screen and packet do not: a card is shown the same without its ticket. A scratch record reaches no kasl unless `RIGGER_KASL` names one. A machine without kasl makes cards with [`task new`](#making-and-keeping-a-card); a tracker plugin for it is on the way to 1.x.

`task incoming --json` is every ticket kasl gave, in its order, each with the fields above and a `card` - its `key`, `title` and `status`, or `null` when no card is named by the ticket - under `source`, which is `kasl`:

```json
{ "source": "kasl", "issues": [{ "key": "ACME-4131", "summary": "...", "card": null }] }
```

`task incoming --json` prints the inbox with each ticket's card:

<!-- json: task incoming -->
| Field | Type | Meaning |
| --- | --- | --- |
| `source` | string | Where the tickets were read from: always `kasl`. |
| `issues` | array | The tickets in kasl's inbox. |
| `issues[]` | object | One ticket, in the shape rigger reads from kasl, plus the card it is. |
| `issues[].key` | string | The ticket's tracker id. |
| `issues[].summary` | string | The ticket's title in the tracker. |
| `issues[].status` | string or null | The ticket's status in the tracker. |
| `issues[].priority` | string or null | The ticket's priority in the tracker. |
| `issues[].score` | number or null | The ranking value kasl sorts by, when the tracker has one. |
| `issues[].url` | string or null | The ticket's address in the tracker. |
| `issues[].first_seen` | string or null | When kasl first saw the ticket. |
| `issues[].taken_at` | string or null | When the person took the ticket in kasl. |
| `issues[].pinned` | boolean | Whether the ticket is pinned in kasl. |
| `issues[].snoozed_until` | string or null | When a sleeping ticket is due back. |
| `issues[].gone_at` | string or null | When the ticket stopped appearing in the tracker, `null` while it is there. |
| `issues[].card` | object or null | The card the ticket is; `null` when the desk has none. |
| `issues[].card.key` | string | The card's key. |
| `issues[].card.title` | string | The card's title. |
| `issues[].card.status` | string | The card's status. |

## What git says about a card

Since v0.24.0 a card is found in git without anybody saying where it is worked. [`sync`](/rigger/reference/sync/#cards-in-git) reads the branches of every recorded repository - local ones, and a remote's where there is no local one of that name - and the newest 500 commits across all of them, and looks for the names of the cards the record holds: a card's key, and those of its aliases that are ids (`OPS-512`, the `LOCAL-...` key it had before `task rename`), never an alias that is a phrase. A name counts only as a whole word in any case: `fix/acme-7310-rtf` and `feat(ACME-7310): ...` name `ACME-7310`; `ACME-73100` does not.

What is found is written as facts:

- the repository becomes one the card is **worked in**, and the first branch found becomes the link's branch - unless the link already names one, since a branch given with `task link` is the owner's to change;
- the branches are the repository's state and are read afresh every time, so a branch deleted after its merge leaves the card;
- a branch just cut has nothing of its own yet, and the card says so: the commit it was made from is somebody else's, and is no movement of the ticket (v0.71.0);
- the commits are history and stay: a card keeps what was done for it after its branch is gone.

An id that names no card makes none. It is somebody else's ticket, or one never handed to this desk.

A line of a plan has an id too, the one [`version show`](/rigger/reference/version/) lists, and no card. `task show` and `task context` given that id answer as [`why`](/rigger/reference/why/#a-task) does, with `--json` too: its version and theme, the lines beside it, and what was written about it.

```console
$ rigger task show ACME-7310
ACME-7310 · rtf files are not supported
  status:   active
  since:    2026-09-08T09:12:40Z
  worked in:
  webapp (C:\work\webapp) on fix/ACME-7310-rtf
  in git:
    webapp - 1 commit names it; last 2026-09-19 be331aa3 fix: keep the rtf body
      branch fix/ACME-7310-rtf, tip 2026-09-19
  idle:     4 days without movement
  tray:     C:\...\trays\ACME-7310 - the form filled, 2 files waiting
```

The last commit is the newest of the commits that name the card and the tips of its branches: most commits on a ticket's branch do not repeat its id, and the branch moving is the ticket moving. **Idle** is the whole days since then, across every repository the card is worked in. The [packet](#the-packet-of-a-card) carries the same lines under `## In git`.

### The shape of `task show --json`

This is a contract: a git client that makes a worktree per task reads the branch from here, and a test holds every field of it to this page.

```json
{
  "card": { "id": 1, "key": "ACME-7310", "title": "...", "status": "active", "aliases": [], "summary": null, "created_at": "...", "updated_at": "...", "snoozed_until": null },
  "links": [{ "project": "webapp", "path": "C:\\work\\webapp", "branch": "fix/ACME-7310-rtf", "role": null }],
  "activity": [{
    "project": "webapp",
    "branches": [{ "name": "fix/ACME-7310-rtf", "remote": null, "tip": "be331aa3...", "tip_at": "2026-09-19T14:02:11Z" }],
    "commits": 1,
    "last_commit": { "hash": "be331aa3...", "at": "2026-09-19T14:02:11Z", "subject": "fix: keep the rtf body" }
  }],
  "idle_days": 4,
  "events": 0,
  "ticket": { "key": "ACME-7310", "summary": "...", "status": "In Progress", "priority": "High", "score": null, "url": "...", "first_seen": "...", "taken_at": null, "pinned": false, "snoozed_until": null, "gone_at": null },
  "tray": {
    "path": "C:\\...\\trays\\ACME-7310",
    "form": { "path": "C:\\...\\trays\\ACME-7310\\incoming.md", "filled": true },
    "files": [{ "path": "shot.png", "bytes": 217088, "modified": "2026-09-25T17:22:29Z" }],
    "sorted": [{ "day": "2026-09-20", "files": 5 }]
  },
  "handoffs": [{ "to": "alerts-api", "day": "2026-09-26", "sent": true, "title": "...", "path": "C:\\...\\trays\\ACME-7310\\handoff\\alerts-api-2026-09-26.form.md" }]
}
```

<!-- json: task show -->
| Field | Type | Meaning |
| --- | --- | --- |
| `card` | object | The card. |
| `card.id` | integer | The card's numeric id. |
| `card.key` | string | The card's key: a tracker id such as `ACME-7310`, or a local `LOCAL-<day>-<n>`. |
| `card.title` | string | The card's title. |
| `card.status` | string | The card's status: `new`, `active`, `waiting-handoff`, `frozen`, `done` or `dropped`. |
| `card.aliases` | array | Other names the card goes by. |
| `card.aliases[]` | string | One alias. |
| `card.summary` | string or null | The one-paragraph summary, `null` when none is set. |
| `card.created_at` | string | When the card was made, in RFC 3339 UTC. |
| `card.updated_at` | string or null | When the card last changed, in RFC 3339 UTC. |
| `card.snoozed_until` | string or null | The day the card sleeps until as `YYYY-MM-DD`, `null` when it is awake. |
| `card.woke` | string or null | The day the card came back from sleep as `YYYY-MM-DD`, while that is today or yesterday; `null` otherwise. |
| `links` | array | The repositories the card is worked in. |
| `links[]` | object | One repository link. |
| `links[].project` | string | The recorded project's name. |
| `links[].path` | string | The repository's path. |
| `links[].branch` | string or null | The branch the card is worked on there, `null` when none is named. |
| `links[].role` | string or null | What the repository is to the task, `null` when not said. |
| `activity` | array | What git says, one entry per repository the card is worked in. |
| `activity[]` | object | One repository's activity. |
| `activity[].project` | string | The project's name. |
| `activity[].branches` | array | The branches that carry the card's name, local ones first. |
| `activity[].branches[]` | object | One branch. |
| `activity[].branches[].name` | string | The branch name as it is checked out. |
| `activity[].branches[].remote` | string or null | The remote it is on when there is no local branch of that name, `null` when local. |
| `activity[].branches[].tip` | string | The tip commit's hash. |
| `activity[].branches[].tip_at` | string | When the tip was committed, in RFC 3339 UTC. |
| `activity[].branches[].empty` | boolean | Nothing on it is its own yet: the tip is a commit of the branch it was made from. |
| `activity[].commits` | integer | How many of the commits read name the card. |
| `activity[].last_commit` | object or null | The newest movement: the newest naming commit, or the newest tip of a branch with something of its own; `null` when there is neither. |
| `activity[].last_commit.hash` | string | The commit's hash. |
| `activity[].last_commit.at` | string | When it was committed, in RFC 3339 UTC. |
| `activity[].last_commit.subject` | string | The commit's subject line. |
| `idle_days` | integer or null | Whole days since the newest movement anywhere; `null` when git has said nothing about the card. |
| `events` | integer | How many events are written against the card. |
| `ticket` | object or null | The ticket in kasl's inbox the card is; `null` when kasl is absent or does not know it. |
| `ticket.key` | string | The ticket's tracker id. |
| `ticket.summary` | string | The ticket's title in the tracker. |
| `ticket.status` | string or null | The ticket's status in the tracker. |
| `ticket.priority` | string or null | The ticket's priority in the tracker. |
| `ticket.score` | number or null | The ranking value kasl sorts by, when the tracker has one. |
| `ticket.url` | string or null | The ticket's address in the tracker. |
| `ticket.first_seen` | string or null | When kasl first saw the ticket. |
| `ticket.taken_at` | string or null | When the person took the ticket in kasl. |
| `ticket.pinned` | boolean | Whether the ticket is pinned in kasl. |
| `ticket.snoozed_until` | string or null | When a sleeping ticket is due back. |
| `ticket.gone_at` | string or null | When the ticket stopped appearing in the tracker, `null` while it is there. |
| `tray` | object or null | The card's tray; `null` when it has none. |
| `tray.path` | string | The tray's path. |
| `tray.form` | object | The tray's form. |
| `tray.form.path` | string | The form file's path. |
| `tray.form.filled` | boolean | Whether the form has been filled in. |
| `tray.files` | array | The files waiting in the tray. |
| `tray.files[]` | object | One waiting file. |
| `tray.files[].path` | string | The file's path inside the tray. |
| `tray.files[].bytes` | integer | The file's size in bytes. |
| `tray.files[].modified` | string | When the file last changed, in RFC 3339 UTC. |
| `tray.sorted` | array | The rounds of sorting done before. |
| `tray.sorted[]` | object | One round. |
| `tray.sorted[].day` | string | The day of the round as `YYYY-MM-DD`. |
| `tray.sorted[].files` | integer | How many files the round sorted. |
| `handoffs` | array | The card's handoffs, oldest first. |
| `handoffs[]` | object | One handoff. |
| `handoffs[].to` | string | Who the card went to. |
| `handoffs[].day` | string | The day the form was begun as `YYYY-MM-DD`. |
| `handoffs[].sent` | boolean | Whether the texts were made. |
| `handoffs[].title` | string or null | The title the texts went out under, `null` until they are made. |
| `handoffs[].path` | string | The form file's path. |

### What waits in the tray

A card with a [tray](/rigger/reference/tray/) says what waits in it: on its screen in one line - whether the form is filled, how many files wait, the last round sorted - and in its packet under `## Tray`.

## Writing against a task

Everything a session learns goes against the card as events: `rigger task note <CARD> <TEXT> --kind <KIND>`, or the `task` argument of the recording tools over [MCP](/rigger/reference/mcp/). The kinds a card reads by are `decision`, `finding`, `pitfall`, `plan` (a step of the plan of edits), `change`, and `next` for the line the next session starts from.

A line of a project's plan is written about the same way, by the id [`version show`](/rigger/reference/version/) lists. It takes a decision, a finding, a pitfall or a change, which stay the project's and show wherever the project's events do; [`why`](/rigger/reference/why/#a-task) then answers for the task:

```console
$ rigger task note 57 "A bare word is searched as a prefix: nobody types the star." --kind decision
Recorded a decision for sample about [57] Search by a bare word (wish 41) [214]
```

`--principle` names what a decision stands on, as it does in [`note`](/rigger/reference/note/).

`task note --json` prints the event and whether it was new:

<!-- json: task note -->
| Field | Type | Meaning |
| --- | --- | --- |
| `event` | object | The event written. |
| `event.id` | integer | The event's id. |
| `event.project` | string | The project the event is recorded in: the desk for a card. |
| `event.card` | string or null | The key of the card it was written against; null for a line of a plan. |
| `event.task` | integer or null | The id of the line of a plan it is about; null for a card. |
| `event.kind` | string | The kind: `decision`, `finding`, `pitfall`, `plan`, `change` or `next`. |
| `event.body` | string | The text written. |
| `event.created_at` | string | When it was written, in RFC 3339 UTC. |
| `event.principle` | string or null | The principle it cites, `null` when none. |
| `event.asked_by` | string or null | Who asked, for a question; `null` otherwise. |
| `event.due` | string or null | The day a question is due as `YYYY-MM-DD`; `null` otherwise. |
| `event.commit_hash` | string or null | The commit a change was read from; null for what a person wrote. |
| `event.waits_for` | string or null | Whom a [blocker](/rigger/reference/go/#when-something-out-of-reach-stops-the-tag) waits for, `owner` or `service`; null for anything else. |
| `event.ask` | null | Always null: a question is asked about a project, not a card. |
| `changed` | boolean | Whether this write put the event there; `false` when the record already held it. |
| `known` | array | What was [written about the same](/rigger/reference/note/#what-was-written-about-the-same-before) before, the nearest first, three at most; empty when it is news. |
| `known[]` | object | One of them. |
| `known[].id` | integer | Its id. |
| `known[].project` | string | The project it was recorded against. |
| `known[].kind` | string | `decision`, `finding` or `pitfall`. |
| `known[].day` | string | The day it was recorded, `YYYY-MM-DD`. |
| `known[].says` | string | What it says, in one line. |

## The packet of a card

```console
$ rigger task context ACME-7310
# ACME-7310 · rtf files are not supported

Status: active

## Ticket
In Progress · priority High · taken 2026-09-21
https://tracker.example.com/browse/ACME-7310

## Worked in
- webapp (C:\work\webapp) on `fix/rtf` - where it is fixed

## Tray
C:\...\trays\ACME-7310
- the form is filled; read it first: C:\...\trays\ACME-7310\incoming.md
- 2 files waiting: shot.png (212 KB), logs/app.log (48 KB)

## Next step
Write the loader test first.

## Decisions
- 2026-09-08 · Fix the parser, not the export.

## Plan
- 2026-09-08 · Add the rtf branch to the loader.
```

What it is, its ticket as kasl sees it, where it is worked, what git and its tray hold, the next step, and everything written against it by kind, newest first - within the same token budget as a project's [packet](/rigger/reference/context/), and saying what it left out when the budget bit. Over MCP the same is `task_context`, arriving with a line of instruction in front so the assistant treats it as the state of the work.

`task context --json` prints the card and its packet:

<!-- json: task context -->
| Field | Type | Meaning |
| --- | --- | --- |
| `card` | object | The card the packet is of. |
| `card.id` | integer | The card's numeric id. |
| `card.key` | string | The card's key: a tracker id such as `ACME-7310`, or a local `LOCAL-<day>-<n>`. |
| `card.title` | string | The card's title. |
| `card.status` | string | The card's status: `new`, `active`, `waiting-handoff`, `frozen`, `done` or `dropped`. |
| `card.aliases` | array | Other names the card goes by. |
| `card.aliases[]` | string | One alias. |
| `card.summary` | string or null | The one-paragraph summary, `null` when none is set. |
| `card.created_at` | string | When the card was made, in RFC 3339 UTC. |
| `card.updated_at` | string or null | When the card last changed, in RFC 3339 UTC. |
| `card.snoozed_until` | string or null | The day the card sleeps until as `YYYY-MM-DD`, `null` when it is awake. |
| `card.woke` | string or null | The day the card came back from sleep as `YYYY-MM-DD`, while that is today or yesterday; `null` otherwise. |
| `packet` | string | The packet as markdown text. |

## Statuses

A task's status is a word from a vocabulary rather than one of two:

| Status | What it says |
| --- | --- |
| `new` | untouched - what a plan's empty box means |
| `active` | being worked on: a card becomes it by itself, [below](#begun-by-itself) |
| `waiting-handoff` | handed to someone else; nothing to do until they answer |
| `frozen` | set aside on purpose |
| `done` | finished - what a ticked box means |
| `dropped` | struck: from the hub by [`import`](/rigger/reference/import/), or by hand with `task status <TASK> dropped` |

Everything before `done` is open work, and is counted as such by the [context packet](/rigger/reference/context/); the packet and the `plan` tool mark any word but `new` beside the task. A struck task is neither open nor done: it leaves the plan, the packet and the count of what is still open, and is kept in the record. Since v0.50.0 a task can be struck by hand - the copy a renumbered plan left in a second stage, which [`doctor`](/rigger/reference/doctor/) names - where before only a hub read again could strike one; `task status <TASK> new` brings it back. `task status` takes a card's key or the id a project's packet lists; over MCP it is `set_task_status`, and `close_task` is `done` in one word.

### Begun by itself

A card is `new` until something is done about it, and then `active` with no word said (v0.71.0): a branch or a commit that names it, a session opened on it, a decision, a finding, a pitfall or a change written against it, or `task open`. A frozen card that is opened or worked in a session is `active` again, and one that slept is awake. Nothing takes `waiting-handoff`, `done` or `dropped` away but a word of yours.

Several tasks take a status at once, all of them or - when one is refused - none:

```console
$ rigger task status 14 15 done
Task 14 is now done (was new): full-text index
Task 15 is now done (was active): a query language
```

A task given the status it has stays as it was, the moment it was closed included.

A hub's box does not overrule the word: reading a hub again leaves an active task active, and the export writes the box empty for anything short of `done`.

## Putting work down

Two ways, and they answer different questions. **Asleep** says *when* to come back to a task; **frozen** says it is set aside and *why*, with no day.

```console
$ rigger task snooze 1204 --until 2w
Task 1204 sleeps until 2026-10-14: do the thing
  out of the packet, the list and the hand until then; `rigger task unsnooze 1204` wakes it sooner

$ rigger task freeze ACME-7310 --why "waits for the alerts API"
Task ACME-7310 is frozen (was active): Archived alerts look live
  `rigger task status ACME-7310 active` takes it up again
```

`--until` takes a day as the rest of rigger does - `2026-10-05`, `tomorrow`, `monday` - or a span from today as kasl spells how long an issue sleeps: `3d`, `2w`, with or without the `+`. The day must be still to come. Sleep sits beside the status rather than replacing it, so a task keeps its status while it sleeps and wakes into it; nothing has to wake it on time - on its day it is simply back. `unsnooze` wakes it sooner.

A task asleep is out of sight, not out of mind:

- the project's [packet](/rigger/reference/context/) leaves it out of the stage and counts it in its place - `(1 task asleep until 2026-10-14)`; the `plan` tool still lists it, with its day, because that is where the id to wake it comes from;
- `task list` leaves sleeping cards out and says how many - `--snoozed` shows them with their day;
- a card asleep is not in hand, and putting the card in hand to sleep lets go of it, as freezing does.

And back, it says so. On the day its sleep ends and the day after, a task is marked `back from sleep` in the packet, the `plan` tool, [`show`](/rigger/reference/show/) and `version show`, and a card in `task list`, `task show` and its packet - so that what returns is not lost among what was there all along. The JSON carries the day as `woke`. After two days it reads like any other task. A task woken with `unsnooze` is not marked: whoever woke it knows.

```console
$ rigger context sample
...
- do the thing (back from sleep) [task 1204]
```

`freeze` is `task status <TASK> frozen` with its reason recorded against the task as a decision - `Set aside: waits for the alerts API` - because a frozen task that does not say why is a question for whoever finds it.

**A stage whose every open task is frozen or asleep is not the stage being built.** The packet, `plan`, [`version show`](/rigger/reference/version/) and the digest all move on to the next planned version, and the packet names the one passed over: `(set aside: v0.15.0 · Pairing (1 frozen))`. A stage with nothing open at all is different - it is finished and waits for its tag, and stays current. When every planned version is set aside, the first stays current, since there is nothing else to be on.

`task status`, `close`, `snooze`, `unsnooze` and `freeze` print the task as it now stands under `--json`; given several, `status` and `close` answer with a `tasks` array of such objects in place of `task`:

<!-- json: task status, task close, task snooze, task unsnooze, task freeze -->
| Field | Type | Meaning |
| --- | --- | --- |
| `task` | object | The task as it now stands. |
| `task.id` | integer | The task's id. |
| `task.card` | string or null | The card's key; `null` for a task of a plan. |
| `task.project` | string | The project the task belongs to. |
| `task.title` | string | The task's title. |
| `task.status` | string | The task's status: `new`, `active`, `waiting-handoff`, `frozen`, `done` or `dropped`. |
| `task.snoozed_until` | string or null | The day the task sleeps until as `YYYY-MM-DD`, `null` when it is awake. |

## Handing a card over

When the cause lies outside the code in hand - a server, a desktop client, a neighbour's API - the work is to tell the team that owns it, and the text has a shape: what is asked, how it is now, what is needed, why, where it was seen. `task handoff` keeps that shape as a form in the card's [tray](/rigger/reference/tray/) and makes the texts from it.

```console
$ rigger task handoff ACME-7310 --to alerts-api
Wrote the form for a handoff of ACME-7310 to alerts-api:
  C:\...\trays\ACME-7310\handoff\alerts-api-2026-09-26.form.md
Fill it in, then run `rigger task handoff ACME-7310 --to alerts-api` again to make the texts.
```

The form has a section each for the **Title**, a **TL;DR**, the **Ask**, how it is **Now**, what is **Needed**, **Why**, an **Example** and where it was **Checked on**. The record fills in what it knows - the card's title, `Related task: ACME-7310.`, and under *From the record (not sent)* the summary, findings, decisions and pitfalls written against the card, to write from. As in the tray's form, lines starting with `>` are the form and are left out; inside a fenced code block every line is kept. Nothing is added to the text but what is written in the form, so it goes out in the language the other team reads.

Run again once it is filled:

```console
$ rigger task handoff ACME-7310 --to alerts-api
### Archived alerts look live

Please return whether an alert is archived in the alert list.

The client does not get the flag and **guesses**.
...
Made the texts for alerts-api:
  C:\...\trays\ACME-7310\handoff\alerts-api-2026-09-26.md
  C:\...\trays\ACME-7310\handoff\alerts-api-2026-09-26.jira.txt
ACME-7310 is now waiting-handoff (was active); nothing was sent - that is yours to do.
```

- **Both texts come from one form.** `.md` for a chat or a mail, `.jira.txt` in Jira's markup - `h3.` for the title, `*bold*`, `_italic_`, `{{code}}`, `{code:lang}` blocks, `*`/`#` lists, `[text|url]` links. A correction is made in the form and the command run again; the two cannot drift apart.
- **What is refused.** A form with any of Title, Ask, Now, Needed or Why empty, naming them; and a text running past fifteen lines (a long line counted as the lines it wraps into, a hundred characters each) without a TL;DR - a reader decides from the first lines whether a task is theirs.
- **What it records.** The card becomes `waiting-handoff`, and a change is written against it: `Handed over to alerts-api: Archived alerts look live (handoff/alerts-api-2026-09-26.md)`. Nothing is sent anywhere and no ticket is made: the text is yours to send.
- **Where it stays.** `handoff/` is what went out, not material that came in: the tray's list of waiting files leaves it out and `tray done` does not sort it. The card's screen names each handoff on a `handoff:` line and its packet under `## Handed over`, with whether the texts were made or the form is still being written.

`--to` is one word naming a product or a team; it is made fit for a file name (`Alerts API` is `alerts-api`). A form begun on another day and not yet made into texts is the same handoff - the next run finishes it rather than starting a blank one.

`task handoff --json` prints the state and the files:

<!-- json: task handoff -->
| Field | Type | Meaning |
| --- | --- | --- |
| `state` | string | `form` when the form was just written, `sent` when the texts were made. |
| `status` | string | Only once `sent`: the card's status now, `waiting-handoff`. |
| `text` | string | Only once `sent`: the markdown text made from the form, as it was written to `files.markdown`. |
| `files` | object | The three files of the handoff. |
| `files.form` | string | The path of the form. |
| `files.markdown` | string | The path of the markdown text. |
| `files.jira` | string | The path of the Jira text. |

## Related

- [`mcp`](/rigger/reference/mcp/) - `task_find`, `task_context`, and the `task` argument of the recording tools.
- [`note`](/rigger/reference/note/) - the kinds, and the `plan` kind for cards.
- [`profile`](/rigger/reference/profile/) - the ticket profile a desk runs in.
- [`tray`](/rigger/reference/tray/) - the material that arrives for a card.
