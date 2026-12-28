---
title: version
description: Plan a version, and read one whole.
---

A version is a stage of a project's plan. `version add` plans one, `import` reads them from a hub and `sync` from the tags; this command plans one, renumbers and strikes them, and reads one whole.

## `version add`

```
rigger version add <PROJECT> [VERSION] [--title <TEXT>] [--milestone] [--notes <TEXT>] [--task <TEXT>]... [--theme <TEXT>] [--json]
```

Plans a stage: its number, what it is about, and its tasks. No hub is needed - this is how a project with no notes of its own gets a plan.

```console
$ rigger version add sample v0.1.0 --title "First light" --task "read the sheet" --task "write the report"
Added v0.1.0 to sample, with 2 tasks
```

Without a number, the version is known by its title and takes the next free one: the next minor at the end of the plan, or the next major with `--milestone`. The same title again is the same version.

```console
$ rigger version add sample --title "Export" --task "to a sheet"
Added v0.2.0 to sample, with 1 task
```

Asked again, it adds what is new and nothing else. A stage is found by value - `v0.1` is `v0.1.0`, and so is `0.1.0` typed without the `v` (v0.69.0) - and a task by its text, so naming tasks it already has adds none, and a new one goes last in its list. A title given replaces the stage's title; one left out keeps it.

```console
$ rigger version add sample v0.1 --task "read the sheet" --task "draw the chart"
v0.1.0 was in the plan already; 1 task added
```

What the project has [decided, found or hit](/rigger/reference/context/#known-about-these-tasks) about a new task is named under it, unless it was written today (v0.65.0): a task that was weighed once and left alone is planned again with the reason in view.

```console
$ rigger version add sample v0.2.0 --task "keep the index when a sheet is renamed"
v0.2.0 was in the plan already; 1 task added
Known about them already; `rigger event <id>` reads one whole:
  [7] 2026-08-20 · finding · The index is rebuilt whole when a sheet is renamed. (task 16)
```

`--theme` puts the tasks it is given under one [theme](/rigger/reference/theme/), so a stage of several is planned with one command for each:

```console
$ rigger version add sample v0.2.0 --theme "Export" --task "to a sheet" --task "to a page"
Added v0.2.0 to sample, with 2 tasks
```

`--notes` keeps what there is to know about the version beyond its tasks: where it begins, what it waits for, what was decided about it; `-` reads it from standard input (v0.69.0). [`version show`](#version-show) prints it, and the [packet](/rigger/reference/context/) says that it is there. A text given again replaces the one before, and an empty one takes it away.

```console
$ rigger version add sample v0.2.0 --notes "Begins when the format is settled."
v0.2.0 was in the plan already; 0 tasks added
```

A stage that shipped takes no new tasks - a task for it is a task for the next one - and a number the plan struck is free to plan again. Text that is not a version (`next`, `0.3`) is refused: a version is written the way a tag would be. A new stage goes last in the plan, and an [export](/rigger/reference/export/) to a hub writes it there; read back, the hub changes nothing. Under `--json` it answers with the version as `version show` prints it.

## `version move`

```
rigger version move <PROJECT> <FROM> <TO> [--shift] [--json]
```

Gives a stage still to come another number, in the record. It is the same stage afterwards: its tasks, their history and the links anchored on it follow without anything being matched, and its heading says the new number.

```console
$ rigger version move sample v0.5.0 v0.7.0
v0.5.0 is now v0.7.0
```

A number another stage holds is refused. `--shift` opens a place instead: the stage standing there moves up one, and the one behind it if it is in the way, as far as the first free number and no further. That is how a stage is inserted into the middle of a plan.

```console
$ rigger version move sample v0.7.0 v0.3.0 --shift
v0.7.0 is now v0.3.0
v0.3.0 is now v0.4.0
v0.4.0 is now v0.5.0
```

A stage crossing a heading of the plan changes block with its number, and the prose between the blocks stays where it stands. A shift keeps how the plan spells its numbers: `v1.9` is followed by `v1.10`, `v1.10.1` by `v1.10.2`.

What it will not do:

- Move a stage that shipped: its number belongs to its tag.
- Put a stage at or behind the last release: a stage still to come goes after it.
- Shift a stage that opens a major, like `v1.0.0`, which has no next number; move it by name if that is what is meant.

A number the plan struck is free. The struck stage keeps its history under the spelling `v0.4.0+struck-12`, which reads as the same number and is never preferred over a stage standing there.

Under `--json` it answers with the plan as `version list` prints it, and what moved. Moving a stage to the number it has moves nothing.

<!-- json: version move -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The project. |
| `moved` | array | What changed number, the stage asked for first. |
| `moved[]` | object | One stage. |
| `moved[].from` | string | The number it had. |
| `moved[].to` | string | The number it has now. |
| `versions` | array | The plan as it now stands, as `version list` prints it. |
| `versions[]` | object | One version. |
| `versions[].version` | string | The version. |
| `versions[].title` | string or null | What the stage is about. |
| `versions[].status` | string | `planned`. |
| `versions[].shipped_at` | string or null | The day it shipped; `null` for a stage still to come. |
| `versions[].shipped_in` | string or null | The version whose [release it went out in](#version-fold), when it had none of its own. |
| `versions[].themes` | integer | Its [themes](/rigger/reference/theme/); a task in none is one. |
| `versions[].open_themes` | integer | How many of them have a task still open. |
| `versions[].tasks` | integer | Its tasks, the dropped ones aside. |
| `versions[].open` | integer | How many of them are open. |
| `versions[].current` | boolean | It is the stage the project is on. |
| `versions[].assembled` | boolean | It has nothing left but its release. |
| `versions[].alpha` | boolean | It is the milestone [built beside the stable line](/rigger/reference/milestone/#milestone-alpha). |
| `skipped` | array | Numbers skipped between one version and the next, as `v0.4`. |
| `skipped[]` | string | One of them. |

## `version renumber`

```
rigger version renumber <PROJECT> [--json]
```

What a version of a plan is called is its title, and its place is its order. The number is the next free one, and is only settled by the release. `version renumber` closes the gaps: every version still to come takes the number after the one before it, in the order they stand - a milestone the next major, a patch the next patch, anything else the next minor.

```console
$ rigger version renumber sample
v0.7.0 is now v0.5.0
v0.9.0 is now v0.6.0
v4.0.0 is now v1.0.0
```

`version drop` and `version fold` do it by themselves, so a gap comes only from a number given by hand. A version the last release has gone past is left where it is.

<!-- json: version renumber -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The project. |
| `moved` | array | What changed number. |
| `moved[]` | object | One stage. |
| `moved[].from` | string | The number it had. |
| `moved[].to` | string | The number it has now. |
| `versions` | array | The plan as it now stands, as `version list` prints it. |
| `versions[]` | object | One version. |
| `versions[].version` | string | The version. |
| `versions[].title` | string or null | What the stage is about. |
| `versions[].status` | string | `planned`. |
| `versions[].shipped_at` | string or null | The day it shipped; `null` for a stage still to come. |
| `versions[].shipped_in` | string or null | The version whose [release it went out in](#version-fold), when it had none of its own. |
| `versions[].themes` | integer | Its [themes](/rigger/reference/theme/); a task in none is one. |
| `versions[].open_themes` | integer | How many of them have a task still open. |
| `versions[].tasks` | integer | Its tasks, the dropped ones aside. |
| `versions[].open` | integer | How many of them are open. |
| `versions[].current` | boolean | It is the stage the project is on. |
| `versions[].assembled` | boolean | It has nothing left but its release. |
| `versions[].alpha` | boolean | It is the milestone [built beside the stable line](/rigger/reference/milestone/#milestone-alpha). |

## `version fold`

```
rigger version fold <PROJECT> <VERSION>... --into <VERSION> [--title <TEXT>] [--json]
```

Two versions can wait for one release and go out together, under one number. `version fold` says so.

**After the release**, a version that went out in a later one keeps its entry and names the release that carried it. [`doctor`](/rigger/reference/doctor/) no longer asks for its tag, and its day is the carrier's:

```console
$ rigger version fold sample v0.2.0 v0.3.0 --into v0.4.0
v0.2.0 · Second went out in v0.4.0
v0.3.0 · Third went out in v0.4.0
```

**Before it**, the version folded becomes part of the other: its tasks go last in the other's list, with their history and the links anchored on it, and the versions behind close ranks. `--title` says what the two are called together.

```console
$ rigger version fold sample v0.6.0 --into v0.5.0 --title "Search and export"
v0.6.0 · Export is part of v0.5.0 now, with 2 tasks
v0.7.0 is now v0.6.0
```

Refused: a version that had a release of its own - a tag git has, or a release the [engine](/rigger/reference/note/) said it made - one with tasks still open that is said to have gone out, and a [milestone](/rigger/reference/milestone/) with a promise to keep - the other is folded into it instead. A tag for a folded version, should `sync` find one, is what it went out in after all.

<!-- json: version fold -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The project. |
| `into` | string | The version that carries them, by the number it was asked for under. |
| `folded` | array | The versions folded into it. |
| `folded[]` | object | One of them. |
| `folded[].version` | string | The number it had. |
| `folded[].title` | string or null | What it was called. |
| `folded[].went_out` | boolean | It keeps an entry of its own, as a version that went out in the other's release; `false` when its tasks are the other's now. |
| `folded[].tasks` | integer | How many tasks the other took over. |
| `moved` | array | What changed number. |
| `moved[]` | object | One stage. |
| `moved[].from` | string | The number it had. |
| `moved[].to` | string | The number it has now. |
| `versions` | array | The plan as it now stands, as `version list` prints it. |
| `versions[]` | object | One version. |
| `versions[].version` | string | The version. |
| `versions[].title` | string or null | What the stage is about. |
| `versions[].status` | string | `planned`. |
| `versions[].shipped_at` | string or null | The day it shipped; `null` for a stage still to come. |
| `versions[].shipped_in` | string or null | The version whose [release it went out in](#version-fold), when it had none of its own. |
| `versions[].themes` | integer | Its [themes](/rigger/reference/theme/); a task in none is one. |
| `versions[].open_themes` | integer | How many of them have a task still open. |
| `versions[].tasks` | integer | Its tasks, the dropped ones aside. |
| `versions[].open` | integer | How many of them are open. |
| `versions[].current` | boolean | It is the stage the project is on. |
| `versions[].assembled` | boolean | It has nothing left but its release. |
| `versions[].alpha` | boolean | It is the milestone [built beside the stable line](/rigger/reference/milestone/#milestone-alpha). |

## `version take`

```
rigger version take <PROJECT> <VERSION> <ID>... [--at <PLACE>] [--json]
```

Brings [themes](/rigger/reference/theme/) into a version still to come: from another version, from what waits [outside the plan](/rigger/reference/later/), or from another place in the same version (v0.57.0). A theme is named by the id of any task in it, as `version show` prints them, and a task in no theme is one of its own:

```console
$ rigger version take sample v0.4.0 12
v0.4.0 7 of 7: a query language

$ rigger version take sample v0.4.0 12 --at 1
v0.4.0 1 of 7: a query language
```

The place is counted among the version's themes, from 1; without `--at` they go last. Several come together, in the order they are named.

What is done of a theme stays in the version it was done in and goes out from there, so a theme half done [is split](/rigger/reference/theme/#a-theme-split-by-a-release): its open tasks move. A version that has a theme of the same title takes them into it. A task that is done, and one struck from the plan, move nowhere.

<!-- json: version take -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The project. |
| `version` | string | The version they are in now. |
| `taken` | array | The tasks brought, in the order they stand. |
| `taken[]` | integer | One task's id. |
| `tasks` | array | Every task of the version, in the order they stand now. |
| `tasks[]` | integer | One task's id. |

## `version drop`

```
rigger version drop <PROJECT> <VERSION> [--json]
```

Strikes a version nobody will build, with its tasks, and closes ranks behind it. The record keeps both under the status `dropped`. A version with work done in it is refused: `version fold` gives the work to the version that will carry it.

```console
$ rigger version drop sample v0.5.0
Dropped v0.5.0 from the plan of sample, with 3 tasks
v0.6.0 is now v0.5.0
```

<!-- json: version drop -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The project. |
| `dropped` | string | The version struck, by the number it had. |
| `tasks` | integer | How many tasks were struck with it. |
| `moved` | array | What changed number. |
| `moved[]` | object | One stage. |
| `moved[].from` | string | The number it had. |
| `moved[].to` | string | The number it has now. |
| `versions` | array | The plan as it now stands, as `version list` prints it. |
| `versions[]` | object | One version. |
| `versions[].version` | string | The version. |
| `versions[].title` | string or null | What the stage is about. |
| `versions[].status` | string | `planned`. |
| `versions[].shipped_at` | string or null | The day it shipped; `null` for a stage still to come. |
| `versions[].shipped_in` | string or null | The version whose [release it went out in](#version-fold), when it had none of its own. |
| `versions[].themes` | integer | Its [themes](/rigger/reference/theme/); a task in none is one. |
| `versions[].open_themes` | integer | How many of them have a task still open. |
| `versions[].tasks` | integer | Its tasks, the dropped ones aside. |
| `versions[].open` | integer | How many of them are open. |
| `versions[].current` | boolean | It is the stage the project is on. |
| `versions[].assembled` | boolean | It has nothing left but its release. |
| `versions[].alpha` | boolean | It is the milestone [built beside the stable line](/rigger/reference/milestone/#milestone-alpha). |

## `version leftovers`

```
rigger version leftovers [PROJECT] [VERSION]... [--done | --drop | --to <VERSION>] [--json]
```

A task left open in a version that shipped is in no plan and in no queue, and is still counted as work. `version leftovers` lists them, for one project or for all; with a verdict it settles everything it would have listed:

```console
$ rigger version leftovers sample
sample
  v0.2.0 · Second
    [12] new     write the page
  v0.3.0 · Third
    [19] new     a query language
    [21] frozen  ranking

3 tasks are open in what went out: --done closes them, --drop strikes them, --to <VERSION> carries them over

$ rigger version leftovers sample v0.2.0 --done
1 task closed, each on the day its version went out
```

- `--done`: they were done in the release that left them open. Each is closed on that release's day, so an afternoon of sorting is nobody's [turn](/rigger/reference/queue/#a-turn).
- `--drop`: nobody will do them.
- `--to <VERSION>`: they are still to be done, last in the list of a version to come.

A verdict needs a project; one task alone is settled by [`task status`](/rigger/reference/task/#statuses).

<!-- json: version leftovers -->
| Field | Type | Meaning |
| --- | --- | --- |
| `projects` | array | The projects with something left open. |
| `projects[]` | object | One project. |
| `projects[].project` | string | Its name. |
| `projects[].versions` | array | The versions that shipped with tasks open, oldest first. |
| `projects[].versions[]` | object | One version. |
| `projects[].versions[].version` | string | The version. |
| `projects[].versions[].title` | string or null | Its title. |
| `projects[].versions[].shipped_at` | string or null | The day it shipped. |
| `projects[].versions[].tasks` | array | Its open tasks, as they stood before the verdict. |
| `projects[].versions[].tasks[]` | object | One task. |
| `projects[].versions[].tasks[].id` | integer | The task's id. |
| `projects[].versions[].tasks[].status` | string | Its status. |
| `projects[].versions[].tasks[].title` | string | Its title. |
| `projects[].versions[].tasks[].woke` | null | Always `null` here. |
| `projects[].versions[].tasks[].theme` | object or null | The [theme](/rigger/reference/theme/) it is a task of, or `null`. |
| `projects[].versions[].tasks[].theme.id` | integer | The theme's id. |
| `projects[].versions[].tasks[].theme.title` | string | Its title. |
| `projects[].versions[].tasks[].theme.mockup` | object or null | The [mockup](/rigger/reference/theme/#theme-mockup) it begins with; null when it needs none. |
| `projects[].versions[].tasks[].theme.mockup.state` | string | `needed`, `waits` for the owner, or `approved`. |
| `projects[].versions[].tasks[].theme.mockup.url` | string or null | Where it is, once there is one. |
| `tasks` | integer | How many tasks that is. |
| `settled` | string or null | What became of them: `done`, `dropped` or the version they went to; `null` when they were only listed. |

## `version show`

```
rigger version show <PROJECT> [<VERSION>...] [--json]
```

One version: its number and title, how far it got if it shipped, and its tasks with their ids. Without a version, the one that goes out next on the stable line: the first with nothing left but its release, or else the stage being built. A milestone built as the [alpha](/rigger/reference/milestone/#milestone-alpha) is never it.

```console
$ rigger version show sample
sample v0.3.0 · Search

tasks      2 open of 3
  [4] done    full-text index
  [5] new     a query language
  [6] active  ranking
```

Tasks that make up a [theme](/rigger/reference/theme/) stand under its title, with the id `theme close` takes.

Several versions are shown one after another. To an assistant, whose shell cuts a long answer, as many are given as [arrive whole](/rigger/reference/rules/#in-parts-for-an-assistant), with the command that shows the rest.

A shipped version says when, and how far past its tag it got - see [delivery](/rigger/reference/sync/#releases-and-publishing):

```console
$ rigger version show sample v0.2.0
sample v0.2.0 · Second

shipped    on 2026-09-11 - released and published
reached    crates.io, npm
installed  on 2026-09-11
deployed   not yet
tasks      0 open of 2
  [2] done    import
  [3] done    export
```

`installed` and `deployed` show what the [release engine said](/rigger/reference/note/#installed-deployed); `not yet` is what the newest version still owes by its project's `release.toml`, and a step the file does not promise is not shown.

A version still being built whose [early builds](/rigger/reference/sync/#early-builds) have gone out names the newest of them (v0.55.0):

```console
$ rigger version show sample v2.0.0
sample v2.0.0 · The window

early      v2.0.0-alpha.2 on 2026-12-27, 1 before it
tasks      1 open of 4
...
```

A major version says what it [promises](/rigger/reference/milestone/), and which of its conditions are met.

A version the record does not have is refused, like everywhere else a version is named; one written `v1.13` finds `v1.13.0`. Several versions named are printed one after another; under `--json` they come as a `versions` array of the objects one answers with.

### The JSON is a contract

A release engine reads this to learn which number goes out next and under what title - `furca release plan` is the first. So the shape is a contract: every field is named here, and the test suite fails when the JSON prints a field this page does not name.

```console
$ rigger version show sample --json
{
  "project": "sample",
  "version": "v0.3.0",
  "title": "Search",
  "notes": null,
  "status": "planned",
  "shipped_at": null,
  "delivery": null,
  "registries": [],
  "installed_at": null,
  "deployed_at": null,
  "early": [],
  "milestone": null,
  "alpha": false,
  "owed": [],
  "tasks": [
    { "id": 4, "title": "full-text index", "status": "done", "theme": { "id": 3, "title": "Search" } },
    { "id": 5, "title": "a query language", "status": "new", "theme": null }
  ],
  "open_tasks": 1,
  "themes": 2,
  "open_themes": 1
}
```

<!-- json: version show, version add -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The project, as the record names it. |
| `version` | string | The version's number as the record spells it. |
| `title` | string or null | The stage's title, or `null`. |
| `notes` | string or null | What was written about it, or `null`. |
| `status` | string | `planned` or `shipped`. |
| `shipped_at` | string or null | The day it shipped, as `YYYY-MM-DD`, or `null`. |
| `shipped_in` | string or null | The version whose [release it went out in](#version-fold), when it had none of its own. |
| `delivery` | string or null | How far past its tag it got: `tag-only`, `no-assets`, `released`, `publish-running`, `publish-failed` or `published`; `null` when nobody has said. |
| `registries` | array | The registries the release engine said it reached. |
| `registries[]` | string | One registry's name. |
| `installed_at` | string or null | When the release engine first said it was installed for the owner, in RFC 3339 UTC. |
| `deployed_at` | string or null | When the release engine first said it was deployed, in RFC 3339 UTC. |
| `early` | array | The [early builds](/rigger/reference/sync/#early-builds) that went out on the way to it, oldest first. |
| `early[]` | object | One of them. |
| `early[].version` | string | Its tag, as `v2.0.0-alpha.1`. |
| `early[].shipped_at` | string | The day it went out, as `YYYY-MM-DD`. |
| `milestone` | object or null | What it [promises](/rigger/reference/milestone/), for a major version; `null` for any other. |
| `milestone.promise` | string or null | What it will be, in one line. |
| `milestone.conditions` | array | What has to be true for it to go out. |
| `milestone.conditions[]` | object | One condition. |
| `milestone.conditions[].id` | integer | Its id, which `milestone met` takes. |
| `milestone.conditions[].text` | string | Its words. |
| `milestone.conditions[].met_at` | string or null | When it was said to be met, in RFC 3339 UTC; `null` while it is not. |
| `alpha` | boolean | It is [built beside the stable line](/rigger/reference/milestone/#milestone-alpha). |
| `owed` | array | What the newest shipped version's `release.toml` promises for after the publish and nobody has said was done; empty for any other version. |
| `owed[]` | string | `install` or `deploy`. |
| `tasks` | array | The version's tasks, in plan order. |
| `tasks[]` | object | One task. |
| `tasks[].id` | integer | The task's id. |
| `tasks[].title` | string | The task's title. |
| `tasks[].status` | string | The task's status, such as `new`, `active` or `done`. |
| `tasks[].snoozed_until` | string | The day the task sleeps until, as `YYYY-MM-DD`; present only while it is asleep. |
| `tasks[].woke` | string or null | The day the task came back from sleep as `YYYY-MM-DD`, while that is today or yesterday; `null` otherwise. |
| `tasks[].theme` | object or null | The [theme](/rigger/reference/theme/) it is a task of, or `null`: then it is one of its own. |
| `tasks[].theme.id` | integer | The theme's id. |
| `tasks[].theme.title` | string | Its title. |
| `tasks[].theme.mockup` | object or null | The [mockup](/rigger/reference/theme/#theme-mockup) it begins with; null when it needs none. |
| `tasks[].theme.mockup.state` | string | `needed`, `waits` for the owner, or `approved`. |
| `tasks[].theme.mockup.url` | string or null | Where it is, once there is one. |
| `open_tasks` | integer | How many of the tasks are still work to do. |
| `themes` | integer | How many [themes](/rigger/reference/theme/) the tasks make up; a task in none is one. |
| `open_themes` | integer | How many of them have a task still open. |

When every version has shipped and none is being built, `version show` prints only `project` and a `version` of `null`.

Fields may be added; none is renamed or removed without a major version.

## `version list`

```console
$ rigger version list sample
> v0.2.0  2 open of 3 themes    Plugins
  v0.3.0  1 open of 1 theme     Colours
  v0.5.0  4 open of 4 themes    Sync

Skipped in the numbering: v0.4
```

The whole plan of a project, in order, with the stage it is on marked `>` and the [alpha](/rigger/reference/milestone/#milestone-alpha) built beside it marked `a`. A version with nothing left but its release says so. It is counted in [themes](/rigger/reference/theme/), which is what a turn finishes; a task in no theme is one. A plan's number is the theme's, not the release's, so a gap here is not an error, but it is worth a look: it may be a version that was never written down. `--all` adds what has shipped.

<!-- json: version list -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The project. |
| `versions` | array | Its versions in order; with `--all`, the shipped ones too. |
| `versions[]` | object | One version. |
| `versions[].version` | string | The version. |
| `versions[].title` | string or null | What the stage is about. |
| `versions[].status` | string | `planned` or `shipped`. |
| `versions[].shipped_at` | string or null | The day it shipped. |
| `versions[].shipped_in` | string or null | The version whose [release it went out in](#version-fold), when it had none of its own. |
| `versions[].themes` | integer | Its [themes](/rigger/reference/theme/); a task in none is one. |
| `versions[].open_themes` | integer | How many of them have a task still open. |
| `versions[].tasks` | integer | Its tasks, the dropped ones aside. |
| `versions[].open` | integer | How many of them are open. |
| `versions[].current` | boolean | It is the stage the project is on. |
| `versions[].assembled` | boolean | It has nothing left but its release. |
| `versions[].alpha` | boolean | It is the milestone [built beside the stable line](/rigger/reference/milestone/#milestone-alpha). |
| `skipped` | array | Numbers skipped between one version and the next, as `v0.4`. |
| `skipped[]` | string | One of them. |
| `later` | array | What waits [outside the plan](/rigger/reference/later/), by kind and then in order. |
| `later[]` | object | One thing. |
| `later[].id` | integer | Its id, which the `later` commands take. |
| `later[].kind` | string | `candidate`, `event` or `reserve`. |
| `later[].title` | string | Its title. |
| `later[].open` | integer | Its open tasks. |

## Related

- [`milestone`](/rigger/reference/milestone/) - what a major version promises, and when it is ready.
- [`theme`](/rigger/reference/theme/) - which tasks of a stage make up one thing.
- [`queue`](/rigger/reference/queue/) - the stage that is current is the one the queue names.
- [`sync`](/rigger/reference/sync/) - what reads the tag a plan is measured against.
