---
title: later
description: What a project will do one day - milestones waiting for their turn, events, a reserve of small things.
---

A version of the plan says what goes out next, and after it. Some things have no place in that order yet, and a number made up for them would promise one. They wait outside the plan, under their titles.

```
rigger later list [PROJECT] [--kind <KIND>] [--json]
rigger later add <PROJECT> <TITLE> --kind <KIND> [--notes <TEXT>] [--task <TEXT>]... [--json]
rigger later put <PROJECT> <VERSION> --kind <KIND> [--title <TEXT>] [--json]
rigger later plan <ID> [--into <VERSION>] [--json]
rigger later move <ID> <PLACE> [--json]
rigger later done <ID> [--json]
rigger later drop <ID> [--json]
```

There are three kinds:

| Kind | What it is |
| --- | --- |
| `candidate` | A [milestone](/rigger/reference/milestone/) that waits for its turn: large, and not begun. Candidates stand in an order. |
| `event` | Something that happens when its day or its reason comes, whatever version is out by then: a public announcement, a certificate bought. |
| `reserve` | Small things for the versions to come to draw on. |

## `later list`

```console
$ rigger later list sample
sample
  candidate The window [1]
            > A day in one window
            [7] not yet           It opens
            [31] a title bar
  event     Going public [2]
            [32] the announcement
  reserve   Small things [3]
            [33] a shortcut
            [34] a sound
```

[`version list`](/rigger/reference/version/#version-list) shows the same in a line each under the plan, and the [packet](/rigger/reference/context/) and [`show`](/rigger/reference/show/) count it. Tasks that wait are not counted among the open ones, are in no [queue](/rigger/reference/queue/), and do not make a plan look longer than it is.

## `later add`

Keeps something for later. The same title again is the same thing: new tasks are added to it, another `--kind` changes what it waits as, and `--notes` replaces what is written about it; `-` reads it from standard input (v0.69.0).

```console
$ rigger later add sample "Small things" --kind reserve --task "a shortcut"
'Small things' waits as reserve of sample [3], with 1 task
```

## `later put`

Takes a version out of the plan, to wait. Its tasks keep their history and themes, a milestone keeps its promise and conditions, and the versions behind it [close ranks](/rigger/reference/version/#version-renumber).

```console
$ rigger later put sample v2.0.0 --kind candidate
v2.0.0 of sample waits as a candidate [1]: The window, 1 task open
v3.0.0 is now v2.0.0
```

A version with work done in it is begun, and stays in the plan.

## `later plan`

Gives it a place in the plan. A candidate becomes the next major version, and anything else the next minor one. `--into` names a version instead: a new number, or a version of the plan, which then takes the tasks after its own.

```console
$ rigger later plan 3 --into v0.4.0
'Small things' went into v0.4.0, with 2 tasks
```

## `later move`

Puts it at another place among its kind, counted from 1. For candidates the order is what comes first when the milestone being built is out.

```console
$ rigger later move 1 2
1. The phone [4]
2. The window [1]
```

## `later done`, `later drop`

`later done` says that an event happened, and closes the tasks still open in it. `later drop` strikes something nobody will do, with its tasks.

## In a hub

An [export](/rigger/reference/export/) writes what waits after the last version of the plan, under a heading that opens with its kind:

```markdown
## Candidate · The window

> A day in one window

1. [ ] It opens

- [ ] a title bar

## Event · Going public

- [ ] the announcement
```

[`import`](/rigger/reference/import/) reads the same out of the plan. It adds and never takes away, and something the plan has given a number since is not called back.

## JSON

<!-- json: later list -->
| Field | Type | Meaning |
| --- | --- | --- |
| `projects` | array | The projects with something waiting. |
| `projects[]` | object | One project. |
| `projects[].project` | string | Its name. |
| `projects[].later` | array | What waits, by kind and then in order. |
| `projects[].later[]` | object | One thing. |
| `projects[].later[].id` | integer | Its id. |
| `projects[].later[].kind` | string | `candidate`, `event` or `reserve`. |
| `projects[].later[].title` | string | Its title. |
| `projects[].later[].notes` | string or null | What was written about it. |
| `projects[].later[].promise` | string or null | What it will be, in one line. |
| `projects[].later[].conditions` | array | What has to be true for it to go out. |
| `projects[].later[].conditions[]` | object | One condition. |
| `projects[].later[].conditions[].id` | integer | Its id. |
| `projects[].later[].conditions[].text` | string | Its words. |
| `projects[].later[].conditions[].met_at` | string or null | When it was said to be met, in RFC 3339 UTC; `null` while it is not. |
| `projects[].later[].done_at` | string or null | When an event happened; `null` while it waits. |
| `projects[].later[].tasks` | array | Its tasks, the dropped ones aside. |
| `projects[].later[].tasks[]` | object | One task. |
| `projects[].later[].tasks[].id` | integer | The task's id. |
| `projects[].later[].tasks[].status` | string | Its status. |
| `projects[].later[].tasks[].title` | string | Its title. |
| `projects[].later[].tasks[].woke` | string or null | The day it came back from sleep, while that is today or yesterday; `null` otherwise. |
| `projects[].later[].tasks[].theme` | object or null | The [theme](/rigger/reference/theme/) it is a task of, or `null`. |
| `projects[].later[].tasks[].theme.id` | integer | The theme's id. |
| `projects[].later[].tasks[].theme.title` | string | Its title. |
| `projects[].later[].tasks[].theme.mockup` | object or null | The [mockup](/rigger/reference/theme/#theme-mockup) it begins with; null when it needs none. |
| `projects[].later[].tasks[].theme.mockup.state` | string | `needed`, `waits` for the owner, or `approved`. |
| `projects[].later[].tasks[].theme.mockup.url` | string or null | Where it is, once there is one. |

`later add` and `later put` answer with the one thing they were about:

<!-- json: later add, later put -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The project. |
| `later` | object | The thing as it stands now. |
| `later.id` | integer | Its id. |
| `later.kind` | string | `candidate`, `event` or `reserve`. |
| `later.title` | string | Its title. |
| `later.notes` | string or null | What was written about it. |
| `later.promise` | string or null | What it will be, in one line. |
| `later.conditions` | array | What has to be true for it to go out. |
| `later.conditions[]` | object | One condition. |
| `later.conditions[].id` | integer | Its id. |
| `later.conditions[].text` | string | Its words. |
| `later.conditions[].met_at` | string or null | When it was said to be met, in RFC 3339 UTC; `null` while it is not. |
| `later.done_at` | string or null | When an event happened; `null` while it waits. |
| `later.tasks` | array | Its tasks, the dropped ones aside. |
| `later.tasks[]` | object | One task. |
| `later.tasks[].id` | integer | The task's id. |
| `later.tasks[].status` | string | Its status. |
| `later.tasks[].title` | string | Its title. |
| `later.tasks[].woke` | string or null | The day it came back from sleep, while that is today or yesterday; `null` otherwise. |
| `later.tasks[].theme` | object or null | The [theme](/rigger/reference/theme/) it is a task of, or `null`. |
| `later.tasks[].theme.id` | integer | The theme's id. |
| `later.tasks[].theme.title` | string | Its title. |
| `later.tasks[].theme.mockup` | object or null | The [mockup](/rigger/reference/theme/#theme-mockup) it begins with; null when it needs none. |
| `later.tasks[].theme.mockup.state` | string | `needed`, `waits` for the owner, or `approved`. |
| `later.tasks[].theme.mockup.url` | string or null | Where it is, once there is one. |

<!-- json: later plan -->
| Field | Type | Meaning |
| --- | --- | --- |
| `id` | integer | The id it waited under. |
| `title` | string | Its title. |
| `version` | string | The version it is, or went into. |
| `added` | boolean | The version is new to the plan. |

<!-- json: later move -->
| Field | Type | Meaning |
| --- | --- | --- |
| `kind` | string | `candidate`, `event` or `reserve`. |
| `order` | array | Everything of that kind, in its order now. |
| `order[]` | object | One thing. |
| `order[].id` | integer | Its id. |
| `order[].title` | string | Its title. |

<!-- json: later done, later drop -->
| Field | Type | Meaning |
| --- | --- | --- |
| `id` | integer | The id it had. |
| `title` | string | Its title. |
| `tasks` | integer | How many tasks were closed, or struck. |

## Related

- [`version`](/rigger/reference/version/) - the plan these things wait outside of.
- [`milestone`](/rigger/reference/milestone/) - what a candidate becomes.
- [`tail`](/rigger/reference/tail/) - when a plan runs short, and where to look first.
