---
title: plan
description: What is open in the stage being built and in the alpha beside it, each line with its id.
---

```
rigger plan [PROJECT] [--json]
```

What there is to do now: the open lines of the stage being built, of the alpha built beside it when there is one, and which versions wait for nothing but their release. Without a name it is the project the working directory is in.

```console
$ rigger plan sample
sample · v0.3.0 · Search
- The bodies are searched [theme 4]
  - [7] full-text index
  - [8] a query language (asleep until 2026-10-05)
- [9] say how long a search took

Beside it, the alpha: sample · v1.0.0 · Stable
Not met yet: Two weeks without a crash [condition 3]
Every task of this stage is done.
```

The numbers are what the other commands take: [`task status 7 done`](/rigger/reference/task/), [`theme done 4`](/rigger/reference/theme/), [`milestone met 3`](/rigger/reference/milestone/). A theme that begins with a mockup says where that stands, and a line put to sleep says until when.

This is the packet's own view of the work, without the rest of the [packet](/rigger/reference/context/), and the answer of the [`plan` tool](/rigger/reference/mcp/#tools) word for word: an assistant reads it again in the middle of a sitting. Every version to come, in order, is [`version list`](/rigger/reference/version/#version-list); one of them whole, with its notes and what is done, is [`version show`](/rigger/reference/version/#version-show).

Until v0.72.0 `rigger plan` was a second name of `rigger version`, and listed the versions.

## JSON

<!-- json: plan -->

| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The project's name. |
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

## Related

- [`context`](/rigger/reference/context/) - the whole packet, as a session's first read.
- [`version`](/rigger/reference/version/) - the plan by its versions, and changing it.
- [`why`](/rigger/reference/why/#a-task) - what led to one line of it.
