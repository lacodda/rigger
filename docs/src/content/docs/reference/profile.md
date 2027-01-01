---
title: profile
description: One binary, several ways of working - each with a record of its own.
---

```
rigger profile list [--json]
rigger profile show [<NAME>] [--json]
rigger profile use <NAME>
rigger profile add <NAME> [--kind line|tickets] [--root <DIR>]... [--hubs <DIR>] [--trays <DIR>] [--copies <DIR>] [--use]
rigger profile set [<NAME>] [--root <DIR>]... [--hubs <DIR>] [--trays <DIR>] [--copies <DIR>]
```

At home a project is a repository with a plan, and the unit of work is a version that ends in a tag. At work the unit is a ticket: one id, a branch in each of several repositories, an inbox the tickets arrive in. None of it belongs in the same record as the line. A profile is what tells the two apart - its own database, its own roots, its own way of naming work - and every command reads the current one without being told.

```console
$ rigger profile list
* line  line     C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.db
  work  tickets  C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\work\rigger.db
```

## The config

Profiles live in `config.toml` in the data directory - a file a person edits:

```toml
current = "line"

[profiles.line]
kind = "line"
roots = ["C:\\dev"]
hubs = "C:\\notes\\Projects"

[profiles.work]
kind = "tickets"
roots = ["C:\\work"]
trays = "C:\\work\\trays"
```

| Field | What it is for |
| --- | --- |
| `kind` | what the unit of work is: `line` (a version, a tag) or `tickets` (an id, a branch) |
| `roots` | directories whose children are repositories; what [`adopt`](/rigger/reference/adopt/) walks when told nothing |
| `hubs` | the directory whose children are hubs, one per project name; `adopt`'s `--hubs` when told nothing |
| `trays` | where the cards' [trays](/rigger/reference/tray/) are kept - the material that arrives for a task; `trays/` in the profile's directory when it is not said. Read under its first name, `inbox`, too, and written back as `trays` |
| `copies` | a second place for the copies of the record, on another disk or in a folder a cloud carries away; [`backup`](/rigger/reference/backup/#the-second-place) |

`trays` is read by [`tray`](/rigger/reference/tray/) since v0.25.0; `kind` says which way of working the profile is, and the rest of the surface grows around it. The profile is configuration, not a branch of the code.

A key the file holds that is none of these - a misspelt `root`, a field rigger no longer reads - stops every command with the key, its line and the file, rather than being passed over: a setting read as nothing would leave you sure of one that does not exist. `id_pattern` is such a field since v0.48.0: it was stored and read by nothing, while every command already reads a ticket id one way - two to eight letters, a dash and up to six digits, `ACME-7310` or `ops-512`. A config that still says it is told so; delete the line. [`doctor`](/rigger/reference/doctor/#settings-that-do-not-read) names every such line at once.

## Which profile

`current` in the config, unless `RIGGER_PROFILE` names another - for a shell, a script or a hook that must not depend on what was last switched to:

```console
$ RIGGER_PROFILE=work rigger doctor
profile:   work (C:\Users\you\AppData\Local\lacodda\rigger\data\config.toml)
...
```

`profile use` writes `current`; `profile add --use` adds and switches in one step. `profile set` changes what a profile says about itself - the fields given, and only those; roots given replace the roots it had:

```console
$ rigger profile set --root C:\dev --hubs C:\notes\Projects
Profile 'line' updated
line
  kind:      line
  database:  C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.db
  roots:     C:\dev
  hubs:      C:\notes\Projects
  config:    C:\Users\you\AppData\Local\lacodda\rigger\data\config.toml
```

## JSON

`profile list --json` prints an array with one element per profile.

<!-- json: profile list -->
| Field | Type | Meaning |
| --- | --- | --- |
| `[]` | object | One profile. |
| `[].name` | string | The profile's name. |
| `[].current` | boolean | Whether this is the profile in use. |
| `[].profile` | object | What the config says about the profile. |
| `[].profile.kind` | string | What the unit of work is: `line` or `tickets`. |

`show`, `use`, `add` and `set` print the profile they ended on. Fields the profile does not set are left out.

<!-- json: profile show, profile use, profile add, profile set -->
| Field | Type | Meaning |
| --- | --- | --- |
| `name` | string | The profile's name. |
| `profile` | object | What the config says about the profile. |
| `profile.kind` | string | What the unit of work is: `line` or `tickets`. |
| `profile.roots` | array | Directories whose children are repositories; left out when none are set. |
| `profile.roots[]` | string | One such directory. |
| `profile.hubs` | string | The directory whose children are hubs; left out when not set. |
| `profile.trays` | string | Where the cards' trays are kept; left out when not set. |
| `profile.copies` | string | The second place for the copies of the record; left out when not set. |

## Where the database is

Each profile keeps its database under `profiles/<name>/` in the data directory. [`backup`](/rigger/reference/backup/) copies the current profile's database beside it, and to the second place the profile names.

The one database rigger kept before profiles existed belongs to the default profile, `line`. The first profile-aware rigger to open it moves it into place and keeps the old file beside the config as `rigger.db.before-profiles`, so the move can be undone by hand if it ever has to be:

```
Moved the database into the 'line' profile: C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.db
The file it was is kept as C:\Users\you\AppData\Local\lacodda\rigger\data\rigger.db.before-profiles
```

`init` on a fresh install writes the config with the `line` profile and creates its database.

## Related

- [`adopt`](/rigger/reference/adopt/) - reads the profile's roots and hubs.
- [`doctor`](/rigger/reference/doctor/) - names the profile in use and where its config is.
- [`task`](/rigger/reference/task/) - the statuses the ticket profile lives on.
