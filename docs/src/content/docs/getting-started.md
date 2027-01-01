---
title: Getting Started
description: Install rigger and record the first project.
---

## Install

One line on Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/lacodda/rigger/main/tools/install.ps1 | iex
```

One line on macOS / Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/lacodda/rigger/main/tools/install.sh | sh
```

:::caution[On Windows, use the PowerShell line]
`install.sh` carries the macOS and Linux builds only. Running it from Git Bash,
MSYS2 or Cygwin stops with a pointer to `install.ps1` rather than installing
anything.
:::

Via npm:

```bash
npm i -g @lacodda/rigger
```

Via cargo:

```bash
cargo install rigger
```

Or download the archive for your platform from [Releases](https://github.com/lacodda/rigger/releases/latest) (Windows x86_64, Linux x86_64 of any distribution, macOS arm64), unpack and put `rigger` on your `PATH`.

### Staying up to date

[`rigger update`](/rigger/reference/update/) brings in the newest release, and `rigger update --check` only says whether there is one. Where npm or cargo installed rigger, it names their command instead.

### The short name

Every installer leaves `rgr` beside `rigger`: the same program, half the typing.

```console
> rgr --version
rigger X.Y.Z
```

It is a link, not a second copy - a hard link on Windows, a symlink elsewhere - so one set of bytes answers to both names and `rgr` can never report a version `rigger` has moved past.

If `rgr` already means something else on your machine, the installer says so and leaves it alone; `RIGGER_NO_ALIAS=1` skips it outright. `cargo install rigger` installs `rigger` only, since cargo builds what the manifest declares and the manifest deliberately declares one binary.

The name is `rgr` rather than `rr`, which would have matched the mark: `rr` is Mozilla's record-and-replay debugger, packaged in every Linux distribution.

### Installer options

Both scripts read these environment variables:

| Variable | Effect |
| --- | --- |
| `RIGGER_VERSION` | Install this tag (e.g. `v0.1.0`) instead of the newest release |
| `RIGGER_INSTALL_DIR` | Where the binary lands; defaults to `%LOCALAPPDATA%\Programs\rigger` on Windows and `~/.local/bin` elsewhere |
| `RIGGER_FROM` | A `rigger` that is on this machine already, by its full path: it is put in place, and nothing is downloaded |
| `RIGGER_NO_ALIAS` | Set to `1` to skip the `rgr` alias |
| `RIGGER_NO_REGISTER` | Set to `1` to leave your coding assistant alone |
| `RIGGER_NO_PATH` | Set to `1` to leave your `PATH` and your coding assistant alone |
| `RIGGER_RELEASES` | Another address that answers as the releases of this repository do: a mirror, or a test |

## First run

```console
$ rigger init
Created C:\Users\you\AppData\Local\lacodda\rigger\data\config.toml with the 'line' profile
Created C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.db (schema version 27)
Next: rigger project add <path>
```

The database lives in the platform's local data directory; `RIGGER_DATA_DIR` overrides it, and [`rigger doctor`](/rigger/reference/doctor/) prints the path in use.

## Record a project

Point rigger at a repository. The project is named after its directory; `--name` overrides.

```console
$ rigger project add C:\dev\sample
Recorded 'sample' at C:\dev\sample
  remote: https://github.com/acme/sample.git

$ rigger project list
sample  C:\dev\sample
```

A whole directory of repositories, with their hubs and tags, is one command: [`rigger adopt`](/rigger/reference/adopt/).

## Check the state

```console
$ rigger doctor
profile:   line (C:\Users\you\AppData\Local\lacodda\rigger\data\config.toml)
database:  C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.db
record:    sound
schema:    version 60
projects:  1
versions:  0
tasks:     0
sessions:  0
events:    0
mcp:       answers - protocol 2026-07-28, 22 tools, 1 prompt
backup:    none - one file, no copy of it; run `rigger backup`
elsewhere: nowhere - every copy is on the disk the record is on; `rigger profile set --copies <DIR>` names a second place

never synced (1): sample
  run `rigger sync` to read what git says about them
```

A project's facts come from git, and `doctor` says which projects it has not read yet. [`rigger sync`](/rigger/reference/sync/) reads them.

## Connect your assistant

The record is worth keeping only if it is written as the work happens. Connect Claude Code, Codex or Gemini CLI to the [MCP server](/rigger/reference/mcp/), and an assistant reads the packet and records what it decides through tools, instead of leaving it in a transcript:

```console
$ rigger connect
```

One step does it: the record when there is none yet, the server, the [skill](/rigger/reference/skill/) that tells the assistant when to use it, and the hooks that ask for a sitting to be closed and give a shortened conversation its place back. The PowerShell and shell installers have done it already; after npm or cargo run it once. Then begin a new session and ask for what you want in words - "add this project to rigger", "what is next". See [`connect`](/rigger/reference/connect/).

## Next steps

- Walk through [your first week](/rigger/guides/first-week/): a plan, a sitting, a release, and what the record answers.
- Notes you already keep by hand: [move a hub into the record](/rigger/guides/from-a-hub/).
- Read the [model](/rigger/concepts/model/): projects, versions, tasks, sessions and events.
- See how the [context packet](/rigger/concepts/context-packet/) replaces reading a hub.
- Understand [profiles](/rigger/concepts/profiles/): one binary at home and at work.
