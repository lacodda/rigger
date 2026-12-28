---
title: project
description: Add, list and show projects.
---

A project is something rigger keeps a record of: almost always a repository, sometimes a folder of work with no repository, and once in a while a place the record keeps for itself. Versions, tasks, events and documents attach to it whichever it is; what differs is whether git is asked.

| Kind | What it is | git |
| --- | --- | --- |
| `repo` | a checkout on disk | [`sync`](/rigger/reference/sync/) reads its tags and commits |
| `folder` | a directory of work with no repository - texts, notes, anything made of files | never asked; the line's [skill](/rigger/reference/skill/) offers it like any product |
| `service` | a place the record keeps for itself ([`project service`](#rigger-project-service-name)) | never asked; not offered to work on |

## `project add`

```
rigger project add <PATH> [--name <NAME>]
```

Records the repository at `PATH`. The name is the directory name, because that is what a project is called in conversation - a manifest often declares something else, such as the crate `sample-cli` for the product `sample`, or a `*-workspace` root. Pass `--name` when the directory is not it either. The `origin` remote is read from the repository's git config when there is one.

```console
$ rigger project add C:\dev\sample
Recorded 'sample' at C:\dev\sample
  remote: https://github.com/acme/sample.git
```

A directory with no `.git` is recorded as a **folder**: work made of files, with no repository. [`sync`](/rigger/reference/sync/) and [`doctor`](/rigger/reference/doctor/) do not ask git about it, and nothing nags about a sync it cannot have; the line's [skill](/rigger/reference/skill/) lists it and says what it is. The registry [`export --line`](/rigger/reference/export/) publishes leaves it out - a folder has no public repository to point at.

```console
$ rigger project add C:\notes\stories
Recorded 'stories' at C:\notes\stories
  no repository: a folder of work, and sync will not ask git about it
  nothing says what it is; give it a line with `rigger project set stories --about "<text>"`
```

The kind is read from the directory rather than asked for, so it cannot disagree with the disk when it is written. When git arrives in a folder later, record the same path again and it becomes a repository - the same project, with its history:

```console
$ rigger project add C:\notes\stories
'stories' has a repository now: recorded as one, and sync reads it from here on
```

Otherwise a path recorded before, or a name already taken, is refused with the existing project named in the message.

## `project list`

```
rigger project list [--json]
```

```console
$ rigger project list
sample  C:\dev\sample
```

A retired project is listed with the day it left: `attic  C:\dev\attic  (retired 2026-10-13)`. With `--json`, an array of the objects `project show --json` prints, the retired among them.

<!-- json: project list -->
| Field | Type | Meaning |
| --- | --- | --- |
| `[]` | object | One project per element, shaped as in `project show`. |
| `[].id` | integer | The project's id in the record. |
| `[].name` | string | The name the project is called by. |
| `[].path` | string | The repository's or the folder's directory, or the name itself for a service project. |
| `[].remote` | string or null | The `origin` remote from git config; null when there is none. |
| `[].created_at` | string | When the project was recorded, in RFC 3339 UTC. |
| `[].weight` | integer | How often it comes round in the [queue](/rigger/reference/queue/); 0 is out of it. `rigger priority` changes it. |
| `[].kind` | string | `repo` for a repository, `folder` for a directory of work with no repository, `service` for a place the record keeps for itself. |
| `[].hub_path` | string or null | The directory of the project's hub; null until a hub is imported or exported. |
| `[].gate` | string or null | The command that says the project is fit to commit: from its `release.toml` when that states one, else as set here; null when there is none. |
| `[].mark_code` | string or null | The two-lowercase-letter code of the mark, unique across the line; null when no mark is recorded. |
| `[].accent` | string or null | The colour the product owns, as `#RRGGBB`; null when not recorded. |
| `[].accent2` | string or null | The second colour, as `#RRGGBB`; null when not recorded. |
| `[].form` | string or null | What shape of thing the product is: `cli`, `desktop`, `web`, `library` or `service`; null when not recorded. |
| `[].docs_url` | string or null | Where the documentation lives; null when there is no site. |
| `[].on_session_end` | string or null | The command run when a sitting closes; null when none is set. |
| `[].retired_at` | string or null | When the project was retired, in RFC 3339 UTC; null while it is in the work. |
| `[].retired_by` | integer or null | The id of the decision that retired it, which `rigger event` reads; null while it is in the work. |
| `[].about` | string or null | The line the record holds about the project, written by `project set --about` where no manifest describes it; null otherwise. |


## `project show`

```
rigger project show <PROJECT> [--json]
```

```console
$ rigger project show sample
sample
  path:    C:\dev\sample
  remote:  https://github.com/acme/sample.git
  since:   2026-09-04

$ rigger project show sample --json
{
  "id": 1,
  "name": "sample",
  "path": "C:\\dev\\sample",
  "remote": "https://github.com/acme/sample.git",
  "created_at": "2026-09-04T07:41:10Z",
  "weight": 2
}
```

Timestamps are UTC in RFC 3339; a day printed for a person is the day it was by this machine's clock. A new project has weight 2.

The commands that record or change a project - `add`, `service`, `set`, `mark`, `retire` and `unretire` - print the same object under `--json`.

<!-- json: project add, project service, project show, project set, project mark, project retire, project unretire -->
| Field | Type | Meaning |
| --- | --- | --- |
| `id` | integer | The project's id in the record. |
| `name` | string | The name the project is called by. |
| `path` | string | The repository's or the folder's directory, or the name itself for a service project. |
| `remote` | string or null | The `origin` remote from git config; null when there is none. |
| `created_at` | string | When the project was recorded, in RFC 3339 UTC. |
| `weight` | integer | How often it comes round in the [queue](/rigger/reference/queue/); 0 is out of it. `rigger priority` changes it. |
| `kind` | string | `repo` for a repository, `folder` for a directory of work with no repository, `service` for a place the record keeps for itself. |
| `hub_path` | string or null | The directory of the project's hub; null until a hub is imported or exported. |
| `gate` | string or null | The command that says the project is fit to commit: from its `release.toml` when that states one, else as set here; null when there is none. |
| `mark_code` | string or null | The two-lowercase-letter code of the mark, unique across the line; null when no mark is recorded. |
| `accent` | string or null | The colour the product owns, as `#RRGGBB`; null when not recorded. |
| `accent2` | string or null | The second colour, as `#RRGGBB`; null when not recorded. |
| `form` | string or null | What shape of thing the product is: `cli`, `desktop`, `web`, `library` or `service`; null when not recorded. |
| `docs_url` | string or null | Where the documentation lives; null when there is no site. |
| `on_session_end` | string or null | The command run when a sitting closes; null when none is set. |
| `retired_at` | string or null | When the project was retired, in RFC 3339 UTC; null while it is in the work. |
| `retired_by` | integer or null | The id of the decision that retired it, which `rigger event` reads; null while it is in the work. |
| `about` | string or null | The line the record holds about the project, written by `project set --about` where no manifest describes it; null otherwise. |


## `project set`

```
rigger project set <NAME> [--gate <COMMAND>] [--no-gate]
                          [--on-session-end <COMMAND>] [--no-on-session-end]
                          [--about <TEXT>] [--no-about]
```

Sets what the record keeps about a project beyond what git can tell it.

### `--gate`

The command that says a project is fit to commit: what CI runs, spelt for a shell.

```console
$ rigger project set sample --gate "cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test"
sample: gate is `cargo fmt --all --check && cargo clippy --all-targets -- -D warnings && cargo test`
Run it with: rigger gate sample
```

It lived in seventeen skill files before, one copy each, and drifted from the workflow it was supposed to mirror. Stated once, it is printed by the [context packet](/rigger/reference/context/) and run by [`rigger gate`](/rigger/reference/gate/).

With neither flag, `set` says what the gate is rather than doing nothing quietly:

```console
$ rigger project set sample
sample: gate is `cargo test`
```

`--no-gate` takes it off. An empty `--gate` is refused: an empty gate is not a gate.

A repository whose `release.toml` states a gate has that one, and `--gate` is refused and quotes it: change it in the file, because a second line in the record would be a second truth. See [where the gate comes from](/rigger/reference/gate/#where-the-gate-comes-from).

### `--on-session-end`

The command to run when a sitting on this project closes.

```console
$ rigger project set gadget --on-session-end "pnpm publish:pages"
gadget: a closing session runs `pnpm publish:pages`
It runs after the sitting is written down, and its outcome is recorded.
```

Some projects end a session by doing something: publishing what was written, running a linter over it, pushing a stand. That belonged to a list in a skill file which the assistant had to remember at exactly the moment it was running out of context - which is when it is least likely to remember anything. Stated here, it happens.

It runs after the session is written down, because what it does belongs to the sitting that has just been recorded. The outcome is recorded as a change, with the command and how long it took.

A red result does not fail the close. The session is already over and already written down; refusing to end it would leave a sitting open for ever because a publish step could not reach the network. So it is said out loud and listed among what the ritual still asks for - visible, not fatal:

```console
$ rigger session end gadget
Session on gadget closed, open since 2026-09-19T08:12:04Z.
...
pnpm publish:pages: red (exit 1) in 4 seconds

before you stop:
  `pnpm publish:pages` came back red (exit 1) in 4 seconds
```

`--no-on-session-end` takes it off. It is a field of the project rather than a setting of the profile: what has to happen when a sitting on one project ends has nothing to do with the others.

### `--about`

One line about the project, for a project whose manifest says nothing.

```console
$ rigger project set stories --about "A library of short stories, one idea each"
stories: "A library of short stories, one idea each"
```

What a project is has always come from the manifest that publishes it: the `description` of a manifest at the root - a `Cargo.toml`'s `[package]`, then its `[workspace.package]`, then a `package.json` - and only when the root says nothing, the workspace member that ships (the crate or package named after the project, or `<project>-cli`). A root speaks for the repository and a member for its part: read the other way round, a desktop app was described as its command-line crate. A folder of texts has no manifest, and every session was told it was "a project recorded in rigger". The line is what the assistant's [skill](/rigger/reference/skill/) lists beside its name, and what [`show`](/rigger/reference/show/) prints under it.

It is refused where a manifest already describes the project, and the refusal quotes it: the manifest is what the registries publish, and a second line in the record would be a second truth that the first edit to either would make disagree. Should a manifest gain a description later, the manifest's is the one in force.

```console
$ rigger project set sample --about "Something else"
error: sample is described by its manifest: "A sample product"
Change the description there; a second line in the record would be a second truth.
```

The line is one line. With no flags, `set` says which line is in force and where it comes from. `--no-about` takes it off.

## `rigger project mark <name>`

```
rigger project mark <NAME> [--code <XX>] [--accent <#RRGGBB>] [--accent2 <#RRGGBB>]
                           [--form <FORM>] [--docs <URL>] [--clear]
```

How a product looks from outside: the two-letter code of its mark, the colour it owns, what shape of thing it is, and where its documentation lives.

```console
$ rigger project mark sample --code sa --accent "#3FA873" --form cli --docs https://example.github.io/sample/
sample: mark recorded.
  code     sa
  accent   #3FA873
  form     cli
  docs     https://example.github.io/sample/
```

This existed in three places and agreed in none: a table in a notes vault, a constant in the project generator, and whatever a README happened to say. A hardcoded list does not know it is stale. Recorded here, it is published by [`export --line`](/rigger/reference/export/) and read by everything that needs it.

The forms are `cli`, `desktop`, `web`, `library` and `service` - a closed list, because a generator switches on it and a form spelt two ways is a branch that silently does not run. A code is two lowercase letters and unique across the line, which the schema holds rather than the habit. A colour is `#RRGGBB`.

What is not named keeps what it had, so `--form cli` states the form and not the whole mark; `--clear` takes the mark off. With no flags, `mark` says what is recorded.

## `project retire`

```
rigger project retire <NAME> --why <TEXT>
rigger project unretire <NAME> [--why <TEXT>]
```

Takes a project out of the work for good, keeping everything it has done readable.

```console
$ rigger project retire attic --why "Folded into sample; nobody climbs up there any more."
attic is retired, as of 2026-10-13: Folded into sample; nobody climbs up there any more.
  left as they were: 1 question, 1 wish, 1 open task - kept in its history, gone from the inbox and the plan
  gone from the line's skill, the registry, the queue, the inbox and sync
  `rigger show attic` still reads it; nothing new is recorded against it
  `rigger project unretire attic` brings it back
  C:\Users\you\.claude\skills\line\SKILL.md now lists 1 project
```

Weight 0 is not this. A project at weight 0 is worked on when asked: the line's skill goes on offering it, the queue goes on listing it, the inbox goes on asking its questions. A retired project is one nobody will work on, and every list that looks ahead leaves it out:

| Leaves it out | Still reads it by name |
| --- | --- |
| the line's [skill](/rigger/reference/skill/) - an installed one is written again on the spot | [`show`](/rigger/reference/show/), which says so in place of the weight, and the [context packet](/rigger/reference/context/), which opens with the day it was retired and the decision that says why |
| the registry [`export --line`](/rigger/reference/export/) publishes | [`event`](/rigger/reference/event/), [`why`](/rigger/reference/why/), [`find`](/rigger/reference/find/) and [`export`](/rigger/reference/export/) |
| [`queue`](/rigger/reference/queue/) and [`priority`](/rigger/reference/priority/) | what it shipped happened, and stays in its history |
| the pairs [`link`](/rigger/reference/link/) warns have parted | `link list <name>` |
| [`inbox`](/rigger/reference/inbox/) - its questions wait for nobody now - and [`digest`](/rigger/reference/digest/) | `digest` with its name; its questions and wishes in its own packet |
| [`sync`](/rigger/reference/sync/), [`adopt`](/rigger/reference/adopt/) and `doctor --hubs` | `project list`, which marks it `(retired YYYY-MM-DD)`; [`doctor`](/rigger/reference/doctor/) counts it |
| the resources the [MCP server](/rigger/reference/mcp/) lists | every MCP tool that reads |

`--why` is required: a retirement is a decision, and it is recorded as one against the project before the door closes. What the project leaves open - questions, wishes, tasks - is counted and left as it was, part of its history rather than tidied away on its behalf.

Nothing new is recorded against it afterwards. `note`, `wish`, `session start`, `open`, `gate`, `version add` and `plan`, `link add`, `doc add`, `sync` and `import` refuse it by name; so do the MCP tools that write. Below them the database refuses on its own: new events, sittings, stages and tasks of a retired project are rejected by the schema, whatever writes them. What it already holds can still be edited - a wish sorted with [`resolve`](/rigger/reference/resolve/), a task closed - so that it can be tidied; an answer to one of its questions is a new decision, and is refused.

```console
$ rigger note attic --kind decision "Paint it after all"
error: attic is retired since 2026-10-13: its history reads, but nothing new is recorded against it; `rigger project unretire attic` brings it back
```

A sitting still open on the project is refused first - close it with `session end`. A place the record keeps for itself (`project service`) is not in the work and cannot be retired. Retiring a retired project changes nothing and says so.

`unretire` brings it back, with the weight it had. `--why` is optional there; the return is recorded as a decision either way.

```console
$ rigger project unretire attic --why "The ladder arrived"
attic is back in the work
  its weight is 2, as it was; `rigger priority` moves it
```

Under `--json`, both print the project as `project show` does.

## `project moved`

```
rigger project moved <FROM> <TO> [--json]
```

The record knows a project by where it lies. When a folder of projects lies elsewhere - on a [new computer](/rigger/guides/lost-computer/), or after a disk was rearranged - this says so for every project under it at once, for their hubs, and for the folders the [profile](/rigger/reference/profile/) names:

```console
$ rigger project moved C:\dev D:\code
2 projects went from C:\dev to D:\code
  gadget  not there yet: git clone https://github.com/acme/gadget.git "D:\code\gadget"
  sample  D:\code\sample
The profile's own settings went too: roots, hubs
```

`FROM` is the path as the record has it, one project's or the folder many lie in, and may be of another system than the one this runs on. `TO` has to be there. Nothing is moved on the disk: the folders are where you put them, and a project whose folder is not there yet is named with the command that clones it.

<!-- json: project moved -->
| Field | Type | Meaning |
| --- | --- | --- |
| `from` | string | The path the projects lay under. |
| `to` | string | The path they lie under now. |
| `projects` | array | The projects that went, by name. |
| `projects[]` | object | One project. |
| `projects[].project` | string | The project's name. |
| `projects[].path` | string | Where the record says it lies now. |
| `projects[].hub` | string or null | Where its hub lies now; null when it keeps none. |
| `projects[].present` | boolean | Whether its folder is there. |
| `projects[].remote` | string or null | Where its repository can be cloned from. |
| `settings` | array | The settings of the profile that went too. |
| `settings[]` | string | `roots`, `hubs`, `trays` or `copies`. |

## `rigger project service <name>`

Records a place the record keeps for itself: a project with no repository, and none coming.

```console
$ rigger project service line
Recorded 'line' as a place the record keeps for itself
  no repository: sync will not ask git about it
```

There is one thing this exists for: a note about every project at once belongs to none of them - filing it under one would make it findable from the wrong place and invisible from the rest.

Such a place is not a repository that happens to be missing, and saying so matters: recorded as an ordinary project it made [`sync`](/rigger/reference/sync/) warn on every run that there was no git to read, and [`doctor`](/rigger/reference/doctor/) list it for ever among the projects waiting to be synced - the record nagging about a project working exactly as intended. Now `sync` does not ask git about it, and `doctor` does not count it as unsynced.

Everything else works on it as usual: events, questions, wishes, [`digest`](/rigger/reference/digest/), [`find`](/rigger/reference/find/) and the [context packet](/rigger/reference/context/).

## Related

- [`init`](/rigger/reference/init/) - the database `project` writes to.
- [`doctor`](/rigger/reference/doctor/) - how many projects are recorded.
- [`queue`](/rigger/reference/queue/) - where a project's weight is read.
- [`priority`](/rigger/reference/priority/) - how a weight is changed.
- [`gate`](/rigger/reference/gate/) - running the command `project set --gate` records.
