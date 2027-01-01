<p align="center"><img src="https://github.com/lacodda/rigger/raw/main/assets/banner.svg" alt="rigger - one seat for every project and task" width="720"></p>

> One seat for all your projects and tasks: a local record of what is done, what is next and when it ships - read by you and your coding assistant.

<p align="center">
  <a href="https://crates.io/crates/rigger"><img src="https://img.shields.io/crates/v/rigger?style=flat-square" alt="crates.io"></a>
  <a href="https://www.npmjs.com/package/@lacodda/rigger"><img src="https://img.shields.io/npm/v/@lacodda/rigger?style=flat-square" alt="npm"></a>
  <a href="https://github.com/lacodda/rigger/actions"><img src="https://img.shields.io/github/actions/workflow/status/lacodda/rigger/ci.yml?style=flat-square" alt="CI"></a>
  <a href="https://github.com/lacodda/rigger/blob/main/LICENSE"><img src="https://img.shields.io/github/license/lacodda/rigger?style=flat-square" alt="License"></a>
</p>

## Why

Run more than a handful of projects and the record of them scatters: a plan in one file, a changelog in another, a session log the assistant writes for itself, a list of what is next kept by hand. You stop reading it, because prose cannot be filtered or summed up across projects. The assistant reads it every session at full price. And what actually shipped lives in git, where nobody looks.

rigger keeps the record as data, in one local SQLite file, and derives the rest from it: the packet an assistant starts from, the questions waiting for you, the order projects come round in - with git, not the plan, deciding what shipped.

## A day with rigger

Plan a stage, and write down what was decided and what only you can answer:

```console
$ rigger version add sample v0.1.0 --title "First light" --task "read a sheet" --task "write the report"
Added v0.1.0 to sample, with 2 tasks

$ rigger ask sample "Which file formats come first?"
Asked the owner about sample [2]; it waits in the inbox until answered
```

A session starts from the packet - a few hundred tokens, whatever the size of the history behind it - rather than from the notes:

```console
$ rigger context sample
# sample

C:\dev\sample
https://github.com/acme/sample.git
Nothing shipped yet
2 versions planned, 3 tasks open

## Current stage: v0.1.0 · First light
- read a sheet [task 1]
- write the report [task 2]

## Waiting for the owner
- [2] Which file formats come first?

## Recent
- [1] 2026-10-07 · decision · Read sheets with one library, not two

(Any [id] above reads whole with `rigger event <id>`.)
```

Through the [MCP server](https://lacodda.github.io/rigger/reference/mcp/) the assistant writes back as it works - decisions, findings, the next step. A tag is the proof a version shipped, and the commits since are the changelog:

```console
$ rigger sync sample
sample:
  shipped    v0.1.0 on 2026-10-07
  read       2 changes from commit messages

$ rigger session end sample
Session on sample closed, open since 2026-10-07T13:14:59Z.

shipped v0.1.0
recorded 1 finding
closed 2 tasks
next: Start the charts from the report's table
copied the database to C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.v57-20261007-131500.bak.gz

Write it into a diary with: rigger session end sample --diary <file>
```

And the record answers what the notes never could - what waits on you across every project, where a thing was decided, what went into a release:

```console
$ rigger inbox
1 question in 1 project

sample       [  2] 2026-10-07  Which file formats come first?

Answer one with: rigger resolve <id> "<answer>"

$ rigger resolve 2 "CSV and XLSX; ODS later"
Answered [2]: Which file formats come first?
  the answer is recorded as a decision

$ rigger why sample v0.1.0
v0.1.0 · First light — shipped 2026-10-07
the work from the start of the record

2026-10-07  decision  [1] Read sheets with one library, not two
2026-10-07  answered  [2] Which file formats come first?
2026-10-07  finding   [3] A merged cell is read as its first cell
2026-10-07  change    [4] feat: read a sheet
2026-10-07  change    [5] feat: write the report
(Any [id] above reads whole with `rigger event <id>`.)
```

With a line of products, one command is the whole routine: it works out which project comes next, and starts your assistant on it. A turn left unfinished comes back before anything new begins:

```console
$ rigger go
Work on widget  v0.2.0 · Plugins
  not finished: 1 change since the last closed task
Starting claude in C:\dev\widget

...the session...

widget closed 1 task.
Next: gadget v1.0.0 - `rigger go`
```

The whole first week, command by command: [Your first week](https://lacodda.github.io/rigger/guides/first-week/).

## What you get

- **Projects, versions, tasks, sessions.** A version is a stage that ends in a tag; a task is work inside it - or, at work, a ticket across several repositories and branches. A project needs no repository: a folder of texts is worked on like any product, and git is never asked about it. A project taken out of the work is retired: it leaves every screen that looks ahead, and its history stays readable.
- **Facts from git.** A tag means the version shipped, on that date; the plan cannot claim more than git confirms, and `doctor` names where they part.
- **An MCP server as the assistant's only pen**, and a context packet held to a token budget. `rigger connect` sets up Claude Code, Codex and Gemini CLI, whichever you have, in one step.
- **`rigger go`** - which project to work on now, the one reason it comes first, and your assistant started on it for one theme; nothing new starts while the last one is not over, or a finished version has no tag.
- **Your inbox and a queue with weights** - `rigger queue` puts every project in the order it gets a turn, `rigger priority` sets how often one comes round - derived from the same record rather than kept by hand.
- **`--json` on every command**, each field held by a test to its reference page.
- **A record that comes back.** A copy a day, beside the record and in a second place you name. `doctor` reads every page and names the copy to go back to; `restore` puts it back with what the damaged file still tells of the time since.
- **Hubs as an export.** Markdown notes are written from the record and kept that way: the end of each sitting writes again what nobody touched, and `doctor --hubs` names what somebody did. A hand-kept hub [moves into the record](https://lacodda.github.io/rigger/guides/from-a-hub/) in one command, every note in it.

## Status

In daily use across a line of eighteen products and a library of texts, ahead of 1.0: one command takes the next project through its next theme, and every field of `--json` is held by a test. What landed in each release: [CHANGELOG](https://github.com/lacodda/rigger/blob/main/CHANGELOG.md).

## Install

```powershell
irm https://raw.githubusercontent.com/lacodda/rigger/main/tools/install.ps1 | iex
```

```bash
curl -fsSL https://raw.githubusercontent.com/lacodda/rigger/main/tools/install.sh | sh
```

```bash
npm i -g @lacodda/rigger
cargo install rigger
```

Windows and Linux on x86_64, macOS on arm64; the Linux build runs on any distribution. The two scripts also connect the coding assistant they find; after npm or cargo, `rigger connect` does it. Then, in a new terminal, the first project and the first version of it:

```bash
cd sample                  # a repository, or any folder you work in
rigger project add .
rigger version add . v0.1.0 --title "First light" --task "read a sheet"
rigger                     # what comes next, and why
```

`rigger update` brings in the newest release later on.

Every installer also leaves `rgr` beside `rigger` - the same program under a shorter name, as a link rather than a second copy. It is skipped when `rgr` already means something else on your machine, and `RIGGER_NO_ALIAS=1` turns it off. `cargo install` produces `rigger` only.

## Documentation

https://lacodda.github.io/rigger/ - getting started, guides, concepts, and a reference page per command. Architecture decisions live in https://github.com/lacodda/rigger/tree/main/docs/adr.

## License

MIT (c) [Kirill Lakhtachev](https://lacodda.com)
