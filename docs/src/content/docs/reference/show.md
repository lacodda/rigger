---
title: show
description: The project's screen - what it is, where it stands, what it has written down.
---

```
rigger show [PROJECT|CARD] [--json]
```

Everything a person wants when they open a project, on one screen. Without a name it is the project of the directory you are in:

```console
$ rigger show sample
sample
A sample product

path       C:\dev\sample
remote     https://github.com/example/sample.git
hub        C:\notes\Projects\sample
weight     2
gate       cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test

Last shipped v0.2.0 on 2026-09-10, 2 commits since
Checks: main is green, asked on 2026-09-12
3 versions planned, 4 tasks open
1 waiting on you, 2 wishes unsorted

Current stage: v0.3.0 · The screen
    the screen itself
  > the documents on it
  x the commands table

Paired with:
  sample-server v0.3.0 (here: v0.3.0) — the machine report
Draws on:
  widgets
Neighbours are asking for:
  [88] A status colour that is not the accent — downstream

Written down:
  vision    Vision of sample                   2026-09-12  rigger doc show sample vision
  rituals   Rituals of sample                  2026-09-15  rigger doc show sample rituals
  files     3 files kept, 412.6 KB                         rigger doc files sample

Next step
  Finish the screen, then the registry.
  (left 2026-09-15)
```

## `--json`

The screen as data: the same facts, without the text form's sentences. Of a [card](/rigger/reference/task/#named-where-a-project-is) it is the card's own screen, and prints what [`task show`](/rigger/reference/task/#the-shape-of-task-show---json) does.

<!-- json: show -->
| Field | Type | Meaning |
| --- | --- | --- |
| `name` | string | The project's name. |
| `about` | string or null | The one-line description: the manifest's (`Cargo.toml` or `package.json`), else the line `project set --about` recorded. |
| `path` | string | The project's directory. |
| `kind` | string | `repo`, `folder` (a directory of work with no repository) or `service`; the text form says which beside the path. |
| `remote` | string or null | The git remote's URL. |
| `weight` | integer | How often the project comes round in the [queue](/rigger/reference/queue/); 0 is out of it. |
| `retired_at` | string or null | When the project was [retired](/rigger/reference/project/#project-retire), in RFC 3339 UTC; null while it is in the work. The screen then says so in place of the weight. |
| `gate` | string or null | The command that says the project is fit to commit: [from its `release.toml`](/rigger/reference/gate/#where-the-gate-comes-from) when that states one. |
| `on_session_end` | string or null | The command the project runs when a session ends. |
| `hub_path` | string or null | The project's hub directory in the notes vault. |
| `last_shipped` | array or null | The newest shipped version, as a pair: the version, then the day it shipped (`YYYY-MM-DD`). |
| `last_shipped[]` | string | One element of that pair. |
| `delivery` | string or null | How far the newest version got past its tag: `tag-only`, `no-assets`, `released`, `publish-running`, `publish-failed` or `published`. |
| `owed` | array | What the newest version's `release.toml` promises for after the publish and nobody has [said was done](/rigger/reference/note/#installed-deployed). |
| `owed[]` | string | `install` or `deploy`. |
| `checks` | array | How the [checks of its branches](/rigger/reference/sync/#the-checks-of-the-branches) stood when GitHub was last asked, the main one first; empty when it never was. |
| `checks[]` | object | One of them. |
| `checks[].standing` | string | `unchecked`, `running`, `green`, `cut-short` - none failed, and one was cancelled before it said anything - or `red`. |
| `checks[].branch` | string | The branch, as GitHub names it. |
| `checks[].main` | boolean | Whether it is the main one, and not `next`, where a milestone is built. |
| `checks[].commit` | string | The hash of its newest commit. |
| `checks[].subject` | string | That commit's subject. |
| `checks[].done` | integer | How many of its checks have ended. |
| `checks[].total` | integer | How many there are. |
| `checks[].unpassed` | array | Those that ended and did not pass. |
| `checks[].unpassed[]` | object | One of them. |
| `checks[].unpassed[].workflow` | string or null | The workflow it is a job of; `null` for a status another service set. |
| `checks[].unpassed[].job` | string | Its name. |
| `checks[].unpassed[].how` | string | `failed`, `cancelled` or `timed-out`. |
| `checks[].unpassed[].url` | string or null | Where to read about it. |
| `checks[].red_since` | string or null | Since when the branch has been red, in RFC 3339 UTC. It stays until its checks have all passed. |
| `checks[].read_at` | string | When GitHub was asked, in RFC 3339 UTC. |
| `early` | object or null | The newest [early build](/rigger/reference/sync/#early-builds) of a version not out yet; `null` when there is none. |
| `early.version` | string | Its tag, as `v2.0.0-alpha.1`. |
| `early.shipped_at` | string | The day it went out, `YYYY-MM-DD`. |
| `versions_planned` | integer | How many versions are planned and unshipped. |
| `later` | object | What waits [outside the plan](/rigger/reference/later/). |
| `later.candidates` | integer | Milestones waiting for their turn. |
| `later.events` | integer | Events that have not happened. |
| `later.reserve` | integer | Tasks in reserve, still open. |
| `tasks_open` | integer | How many tasks are open. |
| `commits_since_tag` | integer or null | Commits since the newest tag, as the last `sync` read them. |
| `stage` | object or null | The current stage; `null` when there is none. |
| `stage.version` | string | The stage's version, like `v0.3.0`. |
| `stage.title` | string or null | The stage's title. |
| `stage.milestone` | object or null | What it [promises](/rigger/reference/milestone/), for a major version; `null` for any other. |
| `stage.milestone.promise` | string or null | What it will be, in one line. |
| `stage.milestone.conditions` | array | What has to be true for it to go out. |
| `stage.milestone.conditions[]` | object | One condition. |
| `stage.milestone.conditions[].id` | integer | Its id, which `milestone met` takes. |
| `stage.milestone.conditions[].text` | string | Its words. |
| `stage.milestone.conditions[].met_at` | string or null | When it was said to be met, in RFC 3339 UTC; `null` while it is not. |
| `stage.tasks` | array | The stage's open tasks that are not put down. |
| `stage.tasks[]` | object | One task. |
| `stage.tasks[].id` | integer | The task's id. |
| `stage.tasks[].status` | string | One of `new`, `active`, `waiting-handoff`, `frozen`, `done`, `dropped`. |
| `stage.tasks[].title` | string | The task's title. |
| `stage.tasks[].woke` | string or null | The day it came back from sleep as `YYYY-MM-DD`, while that is today or yesterday; `null` otherwise. The packet marks it `back from sleep`. |
| `stage.tasks[].theme` | object or null | The [theme](/rigger/reference/theme/) it is a task of, or `null`: then it is one of its own. |
| `stage.tasks[].theme.id` | integer | The theme's id. |
| `stage.tasks[].theme.title` | string | Its title. |
| `stage.tasks[].theme.mockup` | object or null | The [mockup](/rigger/reference/theme/#theme-mockup) it begins with; null when it needs none. |
| `stage.tasks[].theme.mockup.state` | string | `needed`, `waits` for the owner, or `approved`. |
| `stage.tasks[].theme.mockup.url` | string or null | Where it is, once there is one. |
| `stage.asleep` | array | Open tasks asleep until a day. |
| `stage.asleep[]` | object | One sleeping task. |
| `stage.asleep[].id` | integer | The task's id. |
| `stage.asleep[].status` | string | The task's status. |
| `stage.asleep[].title` | string | The task's title. |
| `stage.asleep[].snoozed_until` | string | The day it wakes, `YYYY-MM-DD`. |
| `stage.asleep[].woke` | null | Always `null`: a task asleep has not come back yet. |
| `stage.asleep[].theme` | object or null | The [theme](/rigger/reference/theme/) it is a task of, or `null`: then it is one of its own. |
| `stage.asleep[].theme.id` | integer | The theme's id. |
| `stage.asleep[].theme.title` | string | Its title. |
| `stage.asleep[].theme.mockup` | object or null | The [mockup](/rigger/reference/theme/#theme-mockup) it begins with; null when it needs none. |
| `stage.asleep[].theme.mockup.state` | string | `needed`, `waits` for the owner, or `approved`. |
| `stage.asleep[].theme.mockup.url` | string or null | Where it is, once there is one. |
| `stage.set_aside` | array | Earlier versions whose open work is all frozen or asleep. |
| `stage.set_aside[]` | object | One version set aside. |
| `stage.set_aside[].version` | string | The version. |
| `stage.set_aside[].title` | string or null | The version's title. |
| `stage.set_aside[].frozen` | integer | How many of its open tasks are frozen. |
| `stage.set_aside[].asleep` | integer | How many of its open tasks are asleep. |
| `stage.set_aside[].unseen` | integer | How many wait for the owner to look at a mockup. |
| `assembled` | array | Versions with nothing left but their release, the first to go out first. |
| `assembled[]` | object | One of them. |
| `assembled[].version` | string | The version. |
| `assembled[].title` | string or null | Its title. |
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
| `documents` | array | The handwritten texts the project has. |
| `documents[]` | object | One document. |
| `documents[].kind` | string | The document's kind, such as `vision` or `rituals`. |
| `documents[].slug` | string | The name `rigger doc show` takes. |
| `documents[].title` | string | The document's title. |
| `documents[].updated_at` | string | When it was last written, an RFC 3339 UTC moment. |
| `files` | object | The [files its hub keeps that are not texts](/rigger/reference/doc/#the-files-that-are-not-texts), as the record holds them. |
| `files.count` | integer | How many. |
| `files.bytes` | integer | Their size together. |
| `questions` | integer | How many questions wait for the owner. |
| `wishes` | integer | How many wishes are unsorted. |
| `links` | array | What the project is tied to, read from its own side. |
| `links[]` | object | One link. |
| `links[].id` | integer | The link's id. |
| `links[].kind` | string | `pair` (two halves of one capability), `consumer` (this project draws on the other) or `donor` (the other draws on this one). |
| `links[].near` | object | One end of the link: always the project being shown |
| `links[].near.project` | string | The project's name. |
| `links[].near.version` | string or null | The version anchored on this side, when one is. |
| `links[].near.shipped` | boolean or null | Whether that version has a tag; `null` when no version is anchored. |
| `links[].far` | object | One end of the link: the other project |
| `links[].far.project` | string | The project's name. |
| `links[].far.version` | string or null | The version anchored on this side, when one is. |
| `links[].far.shipped` | boolean or null | Whether that version has a tag; `null` when no version is anchored. |
| `links[].note` | string or null | The note recorded with the link. |
| `links[].reads` | array | What the consumer reads of the other end: [commit scopes and paths](/rigger/reference/link/#what-a-consumer-reads); empty when it reads all of it, and for a pair. |
| `links[].reads[]` | string | One of them. |
| `links[].waits` | boolean | Whether the reading is [still to come](/rigger/reference/link/#a-reading-still-to-come). |
| `asked` | array | Open wishes a neighbour asked this project for. |
| `asked[]` | object | One wish. |
| `asked[].id` | integer | The wish's id. |
| `asked[].body` | string | The wish. |
| `asked[].asked_by` | string | The neighbour project waiting for it. |
| `next_step` | object or null | The line the last session left behind; `null` when none did. |
| `next_step.text` | string | The line. |
| `next_step.day` | string | The day it was left, `YYYY-MM-DD`. |
| `next_step.shipped_since` | array | The versions that have gone out since, the earliest first. |
| `next_step.shipped_since[]` | string | One version. |

## Not the context packet

[`context`](/rigger/reference/context/) is written for an assistant and spends its budget on recent events, because catching up on what happened is what a session has to do first. A person opening a project wants the opposite: what the thing is, what state it is in, what has been written down about it, and the line that says what is next.

So `show` has no budget and no event log. It replaces the hub's README as the surface a person reads - everything on that page is generated from the record anyway, and reading it meant opening a notes application to look at a file about the project you already had open.

## The columns

Only what the record knows is printed; a retired project has no weight line. The task marks are `x` done, `-` dropped, `>` active, `~` frozen or waiting, and a space for a task not started.

Each document carries the command that opens it, so that knowing a vision exists and reading it are one step apart rather than two.

## The neighbours

Who a project stands beside, what it draws on, and what draws on it - printed from its [links](/rigger/reference/link/) rather than from prose. This is the half of a README that used to be written by hand in two hubs and went stale in both.

The three kinds get three headings because they are three different facts: drawing on a product is not the same as standing beside it, and folding them into one list of neighbours would say it was.

Under them, the wishes a neighbour has asked this project for, each with the id that sorts it and the name of who is waiting. Those are the same wishes the [packet](/rigger/reference/context/) carries and the [inbox](/rigger/reference/inbox/) gathers; here they are on the screen of the project being asked.

A project tied to nothing prints no heading at all, rather than an empty one that reads as something gone missing.

## Related

- [`context`](/rigger/reference/context/) - the same record, written for an assistant.
- [`doc`](/rigger/reference/doc/) - the handwritten texts the screen lists.
- [`project`](/rigger/reference/project/) - what sets the gate and the mark.
