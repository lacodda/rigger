---
title: doctor
description: Whether the record is whole, where it is and what it holds.
---

```
rigger doctor [--hubs] [--json]
```

Reads the whole record to see that it is [sound](#a-damaged-record), then prints the [profile](/rigger/reference/profile/) in use, the database path, its schema version and how many records of each kind it holds. Before `init` it says so instead of failing, so `doctor` is always safe to run first.

```console
$ rigger doctor
profile:   line (C:\Users\you\AppData\Local\lacodda\rigger\data\config.toml)
database:  C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.db
record:    sound
schema:    version 27
projects:  1
versions:  0
tasks:     0
sessions:  0
events:    0
mcp:       answers - protocol 2026-07-28, 22 tools, 1 prompt
claude:    connected: the server, the skill, the hooks
codex:     not connected; `rigger connect codex` does it
backup:    today, 3 copies kept
elsewhere: today, 9 copies kept in D:\copies\line-7cfe8835
```

With `--json`:

```json
{
  "database": "C:\\Users\\you\\AppData\\Local\\lacodda\\rigger\\data\\rigger.db",
  "initialised": true,
  "record": { "state": "sound", "faults": [], "newest_whole_copy": null, "read_only": false },
  "settings": { "path": "C:\\Users\\you\\AppData\\Local\\lacodda\\rigger\\data\\config.toml", "misread": [] },
  "schema_version": 4,
  "counts": { "projects": 1, "retired": 0, "versions": 0, "tasks": 0, "sessions": 0, "events": 0 },
  "backup": { "newest_at": "2026-09-15T12:02:53Z", "age_days": 0, "copies": 3, "state": "fresh" }
}
```

Of a record that is not sound - and before `init`, when there is none - only `profile`, `database`, `initialised`, `settings` and `record` are printed.

Each [assistant](/rigger/reference/connect/) found on the `PATH` has a line (v0.70.0): connected, connected in part, or not at all, with the command that puts it right; and whether the server it starts is this rigger, another one, or a program that is no longer there. What it cannot see is whether Codex has been told to trust its hooks.

<!-- json: doctor -->
| Field | Type | Meaning |
| --- | --- | --- |
| `profile` | string | The name of the profile in use. |
| `database` | string | The database path. |
| `copy_of` | string or null | The record this one is a [copy](/rigger/reference/commands/#common-to-all-commands) of, when that one is still where it lived; null for any other. |
| `initialised` | boolean | Whether there is a record in the database. |
| `record` | object | What the record was found to be when all of it was read. |
| `record.state` | string | `sound`, `damaged`, `empty` (the file is there and nothing is in it) or `missing`. |
| `record.faults` | array | What is wrong with it: a hundred things at the most. |
| `record.faults[]` | string | One fault: a page, a link or a search index. |
| `record.newest_whole_copy` | string or null | The newest copy every page of which reads, for [`restore`](/rigger/reference/restore/); null when there is none, and for a sound record, where it is not looked for. |
| `record.read_only` | boolean | Whether it can be read and [nothing can be written into it](#a-record-that-cannot-be-written). |
| `settings` | object | The file the profiles are in. |
| `settings.path` | string | Its path, whether it is there or not. |
| `settings.misread` | array | The lines of it that [do not read](#settings-that-do-not-read). |
| `settings.misread[]` | object | One of them. |
| `settings.misread[].line` | integer or null | Its number, from 1; null when what is wrong is a line that is not there. |
| `settings.misread[].why` | string | What is wrong with it. |
| `schema_version` | integer | The schema version the database holds. |
| `counts` | object | How many records of each kind the database holds. |
| `counts.projects` | integer | Projects, the retired among them. |
| `counts.retired` | integer | Of those, how many are [retired](/rigger/reference/project/#project-retire). |
| `counts.versions` | integer | Versions. |
| `counts.tasks` | integer | Tasks. |
| `counts.sessions` | integer | Sessions. |
| `counts.events` | integer | Events. |
| `mcp` | object | What the built-in MCP server answered to a self-check. |
| `mcp.version` | string | The server's version. |
| `mcp.protocol` | string | The MCP protocol version it speaks. |
| `mcp.tools` | integer | How many tools it offers. |
| `mcp.prompts` | integer | How many prompts it offers. |
| `assistants` | array | The assistants on this machine, and what each has of the record. |
| `assistants[]` | object | One of them. |
| `assistants[].assistant` | string | `claude`, `codex` or `gemini`. |
| `assistants[].name` | string | What it calls itself. |
| `assistants[].server` | string or null | The program it starts as the record's server; null when it has none. |
| `assistants[].skill` | string or null | The file of the line's skill; null when there is none. |
| `assistants[].hooks` | string or null | The file its hooks are in; null when it has none of rigger's. |
| `backup` | object | How old the newest database copy is. |
| `backup.newest_at` | string or null | When the newest copy was taken, in RFC 3339 UTC; null when there is none. |
| `backup.age_days` | integer or null | Whole days since then; null when there is no copy. |
| `backup.copies` | integer | How many copies are kept. |
| `backup.state` | string | `fresh` (under a day), `stale` (a day or more), `old` (a week or more) or `none`. |
| `backup.elsewhere` | object or null | The [second place](/rigger/reference/backup/#the-second-place); null when the profile names none. |
| `backup.elsewhere.folder` | string | This record's folder in it. |
| `backup.elsewhere.reachable` | boolean | Whether that folder is there. |
| `backup.elsewhere.newest_at` | string or null | When the newest copy in it was taken, in RFC 3339 UTC; null when it has none. |
| `backup.elsewhere.age_days` | integer or null | Whole days since then. |
| `backup.elsewhere.copies` | integer | How many copies are in it. |
| `backup.missed` | array | The places the day's copy [did not get to](/rigger/reference/backup/#a-copy-that-was-not-taken). |
| `backup.missed[]` | object | One of them. |
| `backup.missed[].place` | string | `beside` the record, or `elsewhere`: the second place. |
| `backup.missed[].since` | string or null | When the last copy there was taken, in RFC 3339 UTC; `null` when none is known. |
| `backup.missed[].why` | string or null | What stopped the last that was tried; `null` when it could not be written down. |
| `absent` | array | The projects in the work whose folders are not where the record says. |
| `absent[]` | object | One such project. |
| `absent[].project` | string | The project's name. |
| `absent[].path` | string | Where the record says it lies. |
| `absent[].remote` | string or null | Where its repository can be cloned from. |
| `hubs` | array or null | Hub files the record cannot vouch for; null unless `--hubs` is given. |
| `hubs[]` | object | One such hub file. |
| `hubs[].project` | string | The project's name. |
| `hubs[].file` | string | The file, several joined by `, ` when kept by hand, or `-` when the hub is gone. |
| `hubs[].state` | string | `edited` (written in since the record wrote it, or a kept file whose bytes differ), `parted` (a text changed both there and in the record since the two agreed), `unaccounted` (differs, and the record has no note of writing it), `by-hand` (never handed over), `not-held` (lives only in the hub), `too-large` (larger than the record keeps), `unrecorded-hub` (a hub no project names) or `hub-missing`. |
| `hubs[].why` | string | The reason the file cannot be vouched for, and what to do about it. |
| `without_a_hub` | array or null | The working projects that keep no hub; null unless `--hubs` is given. |
| `without_a_hub[]` | string | One of them. |
| `hubs_behind` | array or null | Hub files the record wrote and has moved on from since - nothing in them is lost; null unless `--hubs` is given. |
| `hubs_behind[]` | object | One such file. |
| `hubs_behind[].project` | string | The project's name. |
| `hubs_behind[].file` | string | The file, relative to the hub. |
| `hubs_verdict` | object or null | Whether deleting the hubs would lose anything; null unless `--hubs` is given. |
| `hubs_verdict.root` | string or null | The directory the profile keeps its hubs in; null when it names none. |
| `hubs_verdict.loses_nothing` | boolean | True when the record holds every file of every hub - nothing above at stake, no wish left in a wishes file. |
| `closed_without_a_tag` | array | Versions the plan closed that no tag confirms. |
| `closed_without_a_tag[]` | object | One such version. |
| `closed_without_a_tag[].project` | string | The project's name. |
| `closed_without_a_tag[].version` | string | The version. |
| `closed_without_a_tag[].next_tag` | string or null | The first tag after it, the release it most likely [went out in](/rigger/reference/version/#version-fold); `null` when there is none, or the engine that released it said it had a release of its own. |
| `left_open` | array | Projects with tasks open in versions that shipped. |
| `left_open[]` | object | One such project. |
| `left_open[].project` | string | The project's name. |
| `left_open[].versions` | integer | How many of its versions. |
| `left_open[].tasks` | integer | How many tasks: [`version leftovers`](/rigger/reference/version/#version-leftovers) lists and settles them. |
| `one_step_apart` | array | Places where the plan and the tags look one step apart. |
| `one_step_apart[]` | object | One such place: two neighbouring versions of one project. |
| `one_step_apart[].project` | string | The project's name. |
| `one_step_apart[].closed` | string | The version the plan closed with no tag to show for it. |
| `one_step_apart[].tagged` | string | Its neighbour: a tag the plan never named a stage for. |
| `never_synced` | array | Projects `sync` has never read. |
| `never_synced[]` | string | A project's name. |
| `long_rules` | array | Projects whose rituals, the line's included, reach an assistant in more than one answer. |
| `long_rules[]` | object | One such project. |
| `long_rules[].project` | string | The project's name. |
| `long_rules[].bytes` | integer | How long what `rules` prints for it is. |
| `long_rules[].answers` | integer | How many answers it takes. |
| `doubled_tasks` | array | Texts that stand as a task in more than one open stage of a project. |
| `doubled_tasks[]` | object | One such text. |
| `doubled_tasks[].project` | string | The project's name. |
| `doubled_tasks[].title` | string | The text the tasks share. |
| `doubled_tasks[].tasks` | array | Every task with that text in an open stage, in version order. |
| `doubled_tasks[].tasks[]` | object | One of them. |
| `doubled_tasks[].tasks[].id` | integer | The id `task status` takes. |
| `doubled_tasks[].tasks[].version` | string | The stage it stands in. |
| `doubled_tasks[].tasks[].status` | string | Its status: `new`, `active`, `waiting-handoff`, `frozen` or `done`. |
| `wishes_left_in_the_hub` | array | Projects with wishes waiting in `Хотелки.md`. |
| `wishes_left_in_the_hub[]` | object | One such project. |
| `wishes_left_in_the_hub[].project` | string | The project's name. |
| `wishes_left_in_the_hub[].wishes` | integer | How many wishes wait. |

## A damaged record

A disk that fails, a sync that wrote half a file, a machine that lost power: the record can be damaged and open all the same, and the counts of what is left of it look like any others. So since v0.74.0 `doctor` reads all of it before it says anything else:

- every page of the file, and that each index of a table says what the table does;
- every link: a task names a project that is there, an event a session that is there;
- the search index against the texts it is of.

What it finds is named, with the copy to go back to, and it exits with `1`:

```console
$ rigger doctor
profile:   line
database:  C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.db
record:    damaged, 7 faults
  Tree 7 page 8446: btreeInitPage() returns error code 11
  Tree 7 page 1947: btreeInitPage() returns error code 11
  row 77 of tasks names one of projects that is not there
  ...
backup:    12 copies kept, the newest whole one taken on 2027-01-04 at 12:02 UTC, today
error: the record is damaged (Tree 7 page 8446: btreeInitPage() returns error code 11, the first of 7 faults); `rigger restore rigger.v60-20270104-120253.bak.gz` puts back its newest whole copy, taken on 2027-01-04 at 12:02 UTC, today, and takes from the damaged file what was written after it
```

The copy is read whole before it is named, so a copy damaged as well is passed over for the one before it. [`restore`](/rigger/reference/restore/#a-damaged-record) puts it back and loses as little as can be.

Any other command that comes across the damage ends with the same words, and so does an assistant's tool: nothing has to be known beforehand to find the way back. An empty file in the record's place, or none beside its copies, is told of the same way.

## A record that cannot be written

A file that is only to be read, a folder whose owner is another, a disk with no room: what the record holds reads all the same (v0.74.0). `queue` and `today` write down what git says on their way to the answer; there they say so, and answer without it:

```console
$ rigger queue
note: the record cannot be written, so what git says now is shown and not kept
...
```

What would be written - a note, a session begun - is refused, with the reason; a [copy](/rigger/reference/backup/) is still taken wherever there is room for one. `doctor` has it beside the record: `sound, and nothing can be written into it`. A record of an older rigger is read there as this one would have it, and stays as it is.

## Settings that do not read

A line of [`config.toml`](/rigger/reference/profile/#the-config) that does not read stops every command: it says which record is meant, and a command that went on without it might work on another. `doctor` alone goes past it (v0.74.0). It names each such line, shows everything the rest of the file leads to, and exits with `1`:

```console
$ rigger doctor
profile:   line (C:\Users\you\AppData\Local\lacodda\rigger\data\config.toml)
settings:  1 line that cannot be read:
  line 5: unknown field `root`, expected one of `kind`, `roots`, `hubs`, `inbox`, `trays`, `copies`
database:  C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.db
record:    sound
...
```

When what does not read is the name of the profile in use, it goes by the one that has a record, or by the only one there is.

## How old the insurance is

The record is one file. `backup:` says when the newest copy of it was taken, and how many are kept:

```console
$ rigger doctor
...
backup:    3 days ago, 5 copies kept - older than a day; run `rigger backup`
```

A copy from today passes without advice, older than a day is worth a line, and older than a week (`"state": "old"`) means the copy no longer resembles the record. Having none at all says so plainly:

```console
backup:    none - one file, no copy of it; run `rigger backup`
```

The age is read from the moment in the copy's name, not from the file's own timestamp, which says when it was last moved rather than when its contents were true. See [`backup`](/rigger/reference/backup/).

`elsewhere:` says the same of the [second place](/rigger/reference/backup/#the-second-place), and says it when there is none, because then every copy is lost with the disk the record is on:

```console
elsewhere: nowhere - every copy is on the disk the record is on; `rigger profile set --copies <DIR>` names a second place
```

## Projects that are not on this computer

A project whose folder is not where the record says is named with the command that brings it back:

```console
$ rigger doctor
...
not on this computer (1 project):
  gadget  git clone https://github.com/acme/gadget.git "C:\dev\gadget"
  lying elsewhere, they are named with `rigger project moved <FROM> <TO>`; one no longer worked on, with `rigger project retire`
```

## Rules longer than one answer

An assistant reads the rituals at the start of every sitting, and is shown them [a part at a time](/rigger/reference/rules/#in-parts-for-an-assistant) when they are longer than its shell shows. The projects where that happens are listed with what it costs:

```console
$ rigger doctor
...
rules longer than one answer (1):
  sample            62 KB, 3 answers
  an assistant is shown 28 KB at a time, and reads them at the start of every sitting
```

The line's own rituals stand in every project's, so when most of the list is there for them, they are what to shorten.

## Where the plan and git disagree

Once [`rigger sync`](/rigger/reference/sync/) has read a project, `doctor` lists the versions its plan closed that no tag confirms - across every project, without reading git again:

```console
$ rigger doctor
profile:   line (C:\Users\you\AppData\Local\lacodda\rigger\data\config.toml)
database:  C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.db
record:    sound
schema:    version 27
projects:  1
versions:  3
tasks:     1
sessions:  0
events:    1
mcp:       answers - protocol 2026-07-28, 22 tools, 1 prompt
backup:    today, 1 copy kept

closed in the plan, no tag in git (1):
  claimed      v0.2.0
  a tag would settle it; rigger does not change what you wrote
```

Reported, never corrected. A missing tag is not proof a release did not happen - it may simply never have been fetched - and silently reopening a version would erase what you wrote ([ADR 0005](https://github.com/lacodda/rigger/blob/main/docs/adr/0005-facts-from-git.md)).

A version that went out in a later one's release has no tag of its own, and never will. Where a tag follows such versions, `doctor` prints the command that says so (v0.56.0):

```console
$ rigger doctor
...
closed in the plan, no tag in git (2):
  sample       v0.3.0
  sample       v0.2.0
  a tag would settle it; rigger does not change what you wrote
  if they went out in v0.4.0: `rigger version fold sample v0.2.0 v0.3.0 --into v0.4.0`
```

See [`version fold`](/rigger/reference/version/#version-fold).

### What a release left open

A task still open in a version that shipped is in no plan and in no queue. `doctor` counts them by project, and [`version leftovers`](/rigger/reference/version/#version-leftovers) lists them and settles them in one go (v0.56.0):

```console
$ rigger doctor
...
open in versions that shipped (3):
  sample       3 tasks in 2 versions
  in no plan and in no queue; `rigger version leftovers <project>` lists them, and settles them in one go
```

Under `--json` they are `left_open`.

### One step apart

Either half alone is ordinary - a tag not fetched yet, a release older than the plan. Side by side they are the shape of a plan running a step ahead of its tags: a version closed without a tag, right beside a tag the plan never named a stage for. Since v0.27.0 `doctor` names each such pair:

```console
$ rigger doctor
...
the plan and the tags look one step apart (1):
  sample       v0.2.0 closed without a tag, beside v0.3.0 tagged without a stage
  the tags may name the stage before the one the plan gave them; renumber the plan, or tag the stage
```

Reported, like the list above it, and never corrected: which of the two is right is a question about the work, and the record cannot answer it. Tagging the closed stage, or renumbering the plan so its stages carry the numbers the tags gave them, settles it. Under `--json` the pairs are `one_step_apart`.

### One task in two stages

A plan renumbered by hand, then read in again, could leave the copy of a task in the stage it was moved out of: the same text, standing in two stages still to come. The plan then counts it twice - in what is still open, in [`tail`](/rigger/reference/tail/), in the queue - and the copy reads as work not yet done long after the meant one is. Since v0.50.0 `doctor` names every text that stands as a task in more than one open stage of a project, with the ids:

```console
$ rigger doctor
...
one task in two open stages (1):
  sample       Write the guide - v0.2.0 [12], v0.3.0 [17]
  a copy a renumbered plan left behind; `rigger task status <id> dropped` strikes the one not meant
```

Done tasks count, struck ones do not: striking is how a copy goes, and [`task status`](/rigger/reference/task/) can strike one. Nothing is merged on its own, since which of the two is meant is a question about the plan. Under `--json` they are `doubled_tasks`.

A project that has never been synced is named rather than judged: without a sync there is no way to tell a claim from a fact, and `doctor` says which projects it cannot speak for.

## Wishes left in the hub

`Хотелки.md` stopped being read at every session in v0.20.0: a wish now arrives through [`rigger wish`](/rigger/reference/note/) or the assistant's tool and lives in the record. Which means a wish written into the file after that is a wish nobody would ever read - so `doctor` says when one is waiting:

```console
wishes left in Хотелки.md (1):
  attic        1 wish
  the file is no longer read at every session: `rigger import <project> --hub <dir>` takes them in
```

Checked without being asked: it is one small file per project that has a hub. The template, its placeholder and a note saying the wishes were already sorted do not count.

## Hubs (`--hubs`)

A file of a hub that somebody has written in has stopped being a view of the record, and the next [`export`](/rigger/reference/export/) would overwrite the edit without saying so. `--hubs` names those files. It is off by default because it reads every hub from disk.

```console
$ rigger doctor --hubs

hubs the record cannot vouch for (1):
  sample       План.md        edited since the record wrote it; `rigger import` takes the edit in
  edited: `rigger import` takes the edit into the record; `rigger export` discards it
```

Both ways out are named, because either can be the right one: the edit was worth making, or it was not.

### Behind is not edited

A file can differ from the record for two opposite reasons: somebody wrote in it, or the record moved on since it wrote the file - a question asked, a box ticked, a sitting ended. The first is a decision to make; the second loses nothing, and writing the file again is all it needs. Since v0.31.0 the record notes what it last wrote into each file (or read in from it), so the two are told apart:

```console
$ rigger doctor --hubs

hubs: nothing written in by hand
behind the record (3 files in 2 hubs): alpha, beta
  nothing in them is lost: the next session end, or `rigger export`, writes them again
```

Reported in one list, the second kind buried the first: of the 66 files an earlier `doctor` named across one line's hubs, 64 were only behind, and the two that held an edit were lost among them. A file the record has no note of - written before it kept them - is named apart, as `unaccounted`, with `export --check` to see how it differs; after the next export it has one.

A project that keeps no hub is named too, rather than passed over:

```console
in the record alone, with no hub: gamma
```

A check that skips what it cannot find prints the same clean line as a check that looked and found nothing wrong. Where [no project keeps one](/rigger/reference/export/#--forget-no-hub-at-all), that is what it says, and there is nothing more to check.

A hub still kept by hand is named as such, with the files that are:

```console
  beta         План.md, Изменения.md  kept by hand; `rigger export --adopt` hands it over
```

It is the one thing "every project through rigger" has left to do, so the list says how far along a line is rather than staying quiet about the files it skipped.

### Can the hubs go

The last line of `--hubs` answers the question the check exists for: would deleting the directory of hubs lose anything. Since v0.33.0 it looks at every file there, not only the files the record writes - the hubs of retired projects, the [files that are not texts](/rigger/reference/doc/#the-files-that-are-not-texts), and the [line's own](/rigger/reference/import/#the-lines-own-place) files beside the hubs:

```console
$ rigger doctor --hubs

hubs: nothing written in by hand
only in the hubs, not in the record (7 files in 2 hubs):
  sample       Исследования/bench/queries.json
  line         brand/README.md, brand/svg/mark.svg, _Исследования/2026-09-01 — Сверка.md and 3 more
  `rigger import <project>` takes them in; `rigger doctor --hubs --json` names every one
C:\dev\hubs: deleting it would lose what is named above
```

Once each is taken in:

```console
$ rigger doctor --hubs

hubs: every file says what the record says
C:\dev\hubs: the record holds every file - deleting it loses nothing; `rigger export --all --docs` writes it back
```

Each file counts once, by what it is:

| A file | is held when |
| --- | --- |
| a generated file - plan, changelog, diary, README | it is what the record wrote, or the record has moved on past it (behind loses nothing) |
| a handwritten text | it is a document the record holds, saying the same |
| `Решения.md` | every entry in it is a decision the record holds, and its preamble is the `decisions` document |
| `Хотелки.md` | every wish in it is in the record |
| any other file | the record keeps it, with the same bytes |

What is not held is named: `not-held` lives only in the hub, `too-large` is more than the record keeps (64 MB), and `unrecorded-hub` is a directory with a plan or a changelog that no project names - somebody's hub, not the line's text. A project whose hub is already gone has nothing at stake and does not count. Under `--json` the answer is `hubs_verdict`.

## What it leaves out

A [service project](/rigger/reference/project/) never appears among the projects waiting to be synced, and neither does a [folder](/rigger/reference/project/#project-add) of work with no repository. There is no repository to read, so either would have sat in that list for ever being advised a command that could not help it.

## Related

- [`init`](/rigger/reference/init/) - create the database `doctor` reports on.
- [`restore`](/rigger/reference/restore/) - put a copy in place of a damaged record.
- [`sync`](/rigger/reference/sync/) - what fills the mismatch section.
