---
title: Commands
description: The rigger command surface, one page per top-level command.
---

The command surface arrives one release at a time. Each release adds its commands here, one page per top-level command, with subcommands on the page of their command.

## Naming a project

Wherever a command takes a project, `.` is the one whose directory you are in, however deep: `rigger doc show . vision`, `rigger wish sample "..." --from .`. `rigger show` and `rigger context` take the project here when no name is given at all.

A [card](/rigger/reference/task/#named-where-a-project-is) is named the same way, by its key: `rigger context ACME-4131`, `rigger note ACME-4131 "..."`. Where the work goes by [tickets](/rigger/guides/tickets/), a repository on a ticket's branch is that ticket (v0.71.0).

A name with a slip in it is not guessed at. rigger says which one it may have been and does nothing:

```console
$ rigger show smaple
error: no project named 'smaple'; did you mean sample?
```

## A command without its second word

A command made of several - `project`, `profile`, `task`, `tray`, `version`, `later`, `link`, `doc` - lists what it has when no second word is given: `rigger later` is `rigger later list`. `rigger version` and `rigger doc` list what the project here has.

A project's name can stand in the place of that word: `rigger version sample` is `rigger version list sample`, `rigger project sample` is `rigger project show sample`, and with one more word it is the thing itself - `rigger version sample v0.4.0`, `rigger doc sample vision`. `rigger task 12` shows a card, or says [why](/rigger/reference/why/) of a line of a plan.

A command has one name. Until v0.72.0 three had two: `rigger search` is `rigger find`, `rigger links` is `rigger link`, and `rigger plan`, which was `rigger version`, is a [command of its own](/rigger/reference/plan/).

## Every command

| Command | Since | Purpose |
| --- | --- | --- |
| [`rigger init`](/rigger/reference/init/) | v0.1.0 | Create the database |
| [`rigger project`](/rigger/reference/project/) | v0.1.0 | Add, list and show projects |
| [`rigger doctor`](/rigger/reference/doctor/) | v0.1.0 | Show the database path, schema version and record counts |
| [`rigger import`](/rigger/reference/import/) | v0.2.0 | Read a notes hub into versions, tasks and events; a questionnaire's answers with `--answers` (v0.20.0) |
| [`rigger backup`](/rigger/reference/backup/) | v0.2.0 | Copy the record aside, prove the copy, and send it to a second place (v0.64.0) |
| [`rigger restore`](/rigger/reference/restore/) | v0.64.0 | Put a copy of the record in place of the record, here or on another computer |
| [`rigger project moved`](/rigger/reference/project/#project-moved) | v0.64.0 | Say that the folder projects lie in is at another path now |
| [`rigger context`](/rigger/reference/context/) | v0.3.0 | Print the context packet for a project |
| [`rigger note`](/rigger/reference/note/), `rigger wish` | v0.3.0 | Record an event or a wish |
| [`rigger ask`](/rigger/reference/ask/) | v0.56.0 | Ask the owner something only they can settle |
| [`rigger connect`](/rigger/reference/connect/) | v0.56.0 | Connect your coding assistant: the server, the skill, the hooks |
| [`rigger correct`](/rigger/reference/correct/) | v0.62.0 | Put a recorded event right: the new words in place of the old, which are kept |
| [`rigger resolve`](/rigger/reference/resolve/) | v0.7.0 | Answer a question or sort a wish |
| [`rigger event`](/rigger/reference/event/) | v0.28.0 | Read one recorded event whole, by the id the packet, the queue or a search printed |
| [`rigger mcp`](/rigger/reference/mcp/) | v0.5.0 | Serve the packet and the recording tools over MCP |
| [`rigger sync`](/rigger/reference/sync/) | v0.6.0 | Read tags and commits into facts; the branches and commits of task cards (v0.24.0) |
| [`rigger find`](/rigger/reference/find/) | v0.8.0 | Search every project's events and texts, or list the newest events; the lessons met more than once, `--again` (v0.65.0); the prose of the plan, the changelog, the diary and the README (v0.56.0) |
| [`rigger why`](/rigger/reference/why/) | v0.8.0 | What led to a version, to a task, or to a project as it is |
| [`rigger inbox`](/rigger/reference/inbox/) | v0.9.0 | Questions waiting for your answer |
| [`rigger today`](/rigger/reference/today/) | v0.57.0 | The morning of the line: what goes out, what is red, what comes next, where every project stands |
| [`rigger update`](/rigger/reference/update/) | v0.58.0 | Bring this rigger up to the newest release, stable or alpha |
| [`rigger digest`](/rigger/reference/digest/) | v0.9.0 | What moved lately, five lines per project |
| [`rigger version`](/rigger/reference/version/) | v0.10.0 | Plan a stage and read one whole |
| [`rigger plan`](/rigger/reference/plan/) | v0.72.0 | What is open in the stage being built and in the alpha beside it, each line with its id |
| [`rigger session`](/rigger/reference/session/) | v0.13.0 | Start and end a sitting; the end writes the journal |
| [`rigger export`](/rigger/reference/export/) | v0.14.0 | Write a hub back out of the record |
| [`rigger adopt`](/rigger/reference/adopt/) | v0.15.0 | Record every repository under a directory, with its hub and its tags |
| [`rigger skill`](/rigger/reference/skill/) | v0.15.0 | Write the assistant's one skill for every project, from a template and the record |
| [`rigger profile`](/rigger/reference/profile/) | v0.17.0 | Switch, list and add profiles, each with a record of its own |
| [`rigger task`](/rigger/reference/task/) | v0.17.0 | Task cards: find, make, open, link, write against, close; a status for any task (v0.18.0); tickets from kasl's inbox, `incoming` and `take` (v0.25.0); `snooze`, `unsnooze`, `freeze` and `handoff` (v0.26.0) |
| [`rigger doc`](/rigger/reference/doc/) | v0.19.0 | The handwritten texts of a project: vision, rituals, research; skeletons by kind; the prose of the plan, the changelog, the diary and the README (v0.54.0) |
| [`rigger rules`](/rigger/reference/rules/) | v0.20.0 | How the work is done: the rituals of the line, and of one project |
| [`rigger gate`](/rigger/reference/gate/) | v0.20.0 | Run the command that says a project is fit to commit, and record how it went |
| [`rigger show`](/rigger/reference/show/) | v0.21.0 | The project's screen: what it is, where it stands, what it has written down |
| [`rigger link`](/rigger/reference/link/) | v0.22.0 | Tie two projects together, and see when a pair has parted company |
| [`rigger version show`](/rigger/reference/version/#version-show) | v0.23.0 | One version whole: its number, how far it got; the JSON is a contract |
| [`rigger session draft`](/rigger/reference/session/#session-draft) | v0.23.0 | The diary entry the open sitting would leave, to edit before `end --entry` |
| [`rigger session report`](/rigger/reference/session/#session-report) | v0.67.0 | What one conversation has done, over all its sittings and projects |
| [`rigger session recall`](/rigger/reference/session/#session-recall) | v0.67.0 | What it is in the middle of, in a page, when the beginning of it is gone |
| [`rigger version add`](/rigger/reference/version/#version-add) | v0.27.0 | Plan a stage and its tasks without a hub |
| [`rigger tray`](/rigger/reference/tray/) | v0.25.0 | A card's tray: the material that arrives for a task - fetched, taken in, sorted into the card's archive |
| [`rigger tray video`](/rigger/reference/tray/#tray-video) | v0.58.0 | A screen recording as one picture in the tray, or a frame of it whole |
| [`rigger project retire`](/rigger/reference/project/#project-retire) | v0.29.0 | Take a project out of the work for good, keeping its history readable; `unretire` brings it back |
| [`rigger project add`](/rigger/reference/project/#project-add) on a folder | v0.30.0 | Record work that lives in a folder with no repository; git is never asked |
| [`rigger project set --about`](/rigger/reference/project/#--about) | v0.30.0 | One line about a project whose manifest says nothing |
| [`rigger doctor --hubs`](/rigger/reference/doctor/#behind-is-not-edited), behind or edited | v0.31.0 | Tell a hub file the record only moved past from one somebody wrote in; `session end` writes the first kind again, and `import` takes every `.md` of a hub in |
| [`rigger go`](/rigger/reference/go/) | v0.34.0 | Work on what comes next: the project, its stage, your assistant started on it; a turn left unfinished comes back |
| [`rigger link reads`](/rigger/reference/link/#what-a-consumer-reads), `link add --reads`, `--waits` | v0.52.0 | What a consumer's tie reads of the other - commit scopes and paths - so a breaking release moves it only when it reaches one of them; a reading still to come moves it not at all |
| [`rigger link uses`](/rigger/reference/link/#what-a-project-builds-against) | v0.36.0 | What the projects build against, from their manifests; a release that breaks its users moves them up the queue once they have waited their share |
| [`rigger version list`](/rigger/reference/version/#version-list) | v0.40.0 | The whole plan of a project, in order |
| [`rigger version move`](/rigger/reference/version/#version-move) | v0.44.0 | Give a stage another number in the record, shifting what stands in its way |
| [`rigger version renumber`](/rigger/reference/version/#version-renumber) | v0.56.0 | Close the gaps in the numbers of the plan |
| [`rigger version fold`](/rigger/reference/version/#version-fold) | v0.56.0 | Say that versions went out in another's release, or will |
| [`rigger version take`](/rigger/reference/version/#version-take) | v0.57.0 | Move a theme to another version, or to another place in it |
| [`rigger version drop`](/rigger/reference/version/#version-drop) | v0.56.0 | Strike a version nobody will build |
| [`rigger version leftovers`](/rigger/reference/version/#version-leftovers) | v0.56.0 | The tasks releases left open, settled in one go |
| [`rigger note --installed`, `--deployed`](/rigger/reference/note/#installed-deployed) | v0.45.0 | A release installed for the owner or deployed, said as a fact; what the newest version still owes shows on the screens |
| [`rigger gate`](/rigger/reference/gate/#where-the-gate-comes-from) from `release.toml` | v0.45.0 | A repository that states its gate has that one, on every screen, and the record's field is for a project with no file |
| [`rigger queue --ahead`](/rigger/reference/queue/#--ahead) | v0.39.0 | The queue played forward: who comes when, and on which stage |
| [`rigger refactor`](/rigger/reference/refactor/) | v0.38.0 | Whose turn it is to be refactored, one at a time across the line, and how |
| [`rigger tail`](/rigger/reference/tail/) | v0.37.0 | How much of each plan is left; a turn starts by growing or sorting it when due |
| [`rigger ideas`](/rigger/reference/ideas/) | v0.37.0 | Big ideas waiting for your answer, asked about together |
| [`rigger config`](/rigger/reference/config/) | v0.37.0 | The numbers you can set, for the record or for one project |
| [`rigger queue`](/rigger/reference/queue/) | v0.35.0 | What comes next, across the line: every project in the order it gets a turn and the reason for its place; `first` and `back` move one; bare `rigger` prints it, and so does the MCP tool |
| [`rigger priority`](/rigger/reference/priority/) | v0.35.0 | How often a project comes round: show or change its weight, `up`, `down` or a number; 0 leaves the queue |
| [`rigger theme`](/rigger/reference/theme/) | v0.56.0 | Which tasks of a plan make up one thing, done in one turn |
| [`rigger later`](/rigger/reference/later/) | v0.56.0 | What waits outside the plan: milestones, events, a reserve |
| [`rigger milestone`](/rigger/reference/milestone/) | v0.56.0 | What a major version promises and when it is ready; one of them built beside the stable line, as the alpha |
| [`rigger doc files`](/rigger/reference/doc/#the-files-that-are-not-texts), [`export --all`](/rigger/reference/export/#--all-every-hub-back-where-it-lay), [`doctor --hubs`](/rigger/reference/doctor/#can-the-hubs-go) verdict | v0.33.0 | The record keeps every file of a hub - the files that are not texts byte for byte, a retired project's texts, the line's own files beside the hubs; `doctor --hubs` says whether the hubs may go, and `export --all` writes them back |

## Common to all commands

- `--version` and `--help` on the bare binary; `--help` on every command.
- `RIGGER_DATA_DIR` overrides the data directory for every command; `RIGGER_PROFILE` names the [profile](/rigger/reference/profile/) to use over the one the config points at.
- A variable a slip of the pen away from one rigger reads stops the command before it does anything (v0.75.0): with RIGGER_DATA set for `RIGGER_DATA_DIR`, a rehearsal meant for a copy would go into the real record without a word. One that resembles no other is left alone.
- A record under `RIGGER_DATA_DIR` is a scratch one, and reaches nothing outside its own files - no GitHub, no kasl - unless the program is named: `RIGGER_GH` for [`sync`](/rigger/reference/sync/#releases-and-publishing), `RIGGER_KASL` for [sessions](/rigger/reference/session/#told-to-kasl) and [tickets](/rigger/reference/task/#tickets-from-kasls-inbox), `RIGGER_INTAKE_DIRS` for [`tray intake`](/rigger/reference/tray/#tray-intake).
- A record copied there to try something on knows it is a copy, as long as the original is still in its place (v0.75.0). It writes nothing into the original's hubs, puts no copies into its [second place](/rigger/reference/backup/#the-second-place) and does not run the commands that end a sitting; `rigger doctor` names the original. A hub of its own it gets with [`export --hub <DIR> --move`](/rigger/reference/export/#another-folder-a-copy-or-the-hub-moved).
- `rigger` alone prints the [queue](/rigger/reference/queue/); before `rigger init` it prints the help. At a terminal, `rigger --help` lists only the commands a person types - `go`, `queue`, `priority`, `inbox`, `ideas`, `config`, `init`, `project`, `doctor` and `help`; `rigger --help --all` lists every command, and a program reading the help gets the whole list too. All of them work either way.
- `--json` is taken by every command, and prints one JSON document on standard output - see [JSON output](#json-output).
- A value that is somebody's own words - a `<TEXT>`, `<NOTE>`, `<TITLE>`, `<BODY>`, `<SUMMARY>`, `<WHY>`, `<ANSWER>`, `<ROLE>` or `<QUERY>` - may begin with a dash: `rigger version add sample v0.3.0 --task "--with a block"` records the task as written. A flag the command knows is still a flag, except straight after an option that takes words, whose next word is its value. Since v0.50.0; before, such a value was read as a flag nobody knew, and the command refused it. A name, a number or a path still refuses a dash.

## Exit codes

| Code | When |
| --- | --- |
| `0` | Done. Also `--help` and `--version`, a list with nothing in it, and output cut short by its reader, as in `rigger doctor \| head -3`. |
| `1` | Not done, with the reason on standard error after `error:`. A command mistyped is one of these. |
| `1` | [`gate`](/rigger/reference/gate/#the-exit-code) alone: the gate is red. Its own output says why, and `--json` still prints its document, with `passed` as `false`. |
| `1` | [`doctor`](/rigger/reference/doctor/#a-damaged-record) alone: the record is damaged, empty, or gone from beside its copies; or a line of `config.toml` [does not read](/rigger/reference/doctor/#settings-that-do-not-read). `--json` still prints its document: `record.state` and `settings.misread` say which. |
| the assistant's | [`go`](/rigger/reference/go/#exit-status) alone: the code the assistant left with, once it has been started. |
| `101` | rigger itself broke. That is a bug, and [worth an issue](https://github.com/lacodda/rigger/issues). |

Never `2` of its own accord: an assistant's `Stop` hook reads 2 as a refusal to stop, and a mistyped hook must be ignored rather than hold a session open.

## JSON output

`--json` is one flag on the root of the command line, so every command takes it - before the command or after it, `rigger --json queue` and `rigger queue --json` alike. Under it a command prints exactly one JSON document on standard output and nothing else there: what a gate or an end-of-session command prints on its own standard output goes to standard error instead, so that the document stays whole. Errors keep their form - a message on standard error and exit code `1`.

What a command prints is the contract a program reading it relies on:

- **A command that shows prints what it shows.** Each page has a table under the marker of its command - every field, as a path (`card.key`, `links[].project`, `[].version` for the items of a list printed whole), its type, and what it means.
- **A command that writes prints what it wrote, as it now stands, in the shape of the command that reads it.** `task new` and every other write to a card answer with the card as `task show` lists it; `note` and `wish` with the event as [`event`](/rigger/reference/event/) reads it, and whether this write is what put it there; `version add` with the version as `version show` prints it; `version move` with the plan as `version list` prints it, and what moved; `project add` and the rest with the project as `project show` prints it.
- **One type per field.** A field is a string or a number or an object - plus `null` where it can be absent - and never one of two shapes depending on the case.
- **Held by a test.** Every command is run with `--json` against one synthetic record; a field printed without its row in the table, a row nothing prints, or a type the table does not allow fails the build. A field is not renamed or removed without the table - and the reader - finding out.

Within 1.x fields are added, never renamed or removed: see [What 1.0 promises](/rigger/concepts/promises/). `mcp` is the one command without a document of its own: it speaks JSON-RPC on standard input and output for its whole life.
