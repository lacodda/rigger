---
title: connect
description: Connect your coding assistants to the record, in one step.
---

```
rigger connect [ASSISTANT]... [--json]
```

Gives your coding assistants everything they need to work from the record. The [installers](/rigger/getting-started/) run it; after `npm i -g` or `cargo install` it is yours to run once.

It knows three (v0.70.0; until then only the first): [Claude Code](https://claude.com/claude-code), [Codex](https://developers.openai.com/codex/) and [Gemini CLI](https://geminicli.com/). Each one found on the `PATH` is connected, and `rigger connect codex` connects only that one.

```console
$ rigger connect
record     C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.db, new

Claude Code
  server   registered, for every project
  skill    C:\Users\you\.claude\skills\line\SKILL.md
  hooks    C:\Users\you\.claude\settings.json

Codex
  server   registered, for every project
  skill    C:\Users\you\.codex\skills\line\SKILL.md
  hooks    C:\Users\you\.codex\hooks.json
           open `/hooks` in Codex and trust them; until then it passes over them in silence

An assistant reads these when a session starts, so begin a new one.
Next: rigger project add <path>, or ask the assistant to do it.
```

| Part | What it is |
| --- | --- |
| record | The database, made as [`init`](/rigger/reference/init/) makes it when there is none. The server has nothing to serve without one. |
| server | The [MCP server](/rigger/reference/mcp/), by the path of the program that is run: how an assistant reads the packet and records what it decides. |
| skill | The [line's skill](/rigger/reference/skill/): when to turn to the record, and how. It is written before there is a project, so "add this project to rigger" works from the first session. |
| hooks | One that [closes a sitting](/rigger/reference/session/#as-hooks) when the assistant stops, and one that [tells a conversation what it is in the middle of](/rigger/reference/session/#session-recall) when its beginning has been cut off (v0.67.0). |

Run it as often as you like: what is there already stays, and the server follows the program that was run last, which is what an update needs. [`update`](/rigger/reference/update/) does it for the assistants that were connected, and leaves alone one you kept apart. [`doctor`](/rigger/reference/doctor/) says how each of them stands.

## What differs

| | Claude Code | Codex | Gemini CLI |
| --- | --- | --- | --- |
| Its folder | `~/.claude`, or `CLAUDE_CONFIG_DIR` | `~/.codex`, or `CODEX_HOME` | `~/.gemini`, or `.gemini` in `GEMINI_CLI_HOME` |
| Hooks are in | `settings.json` | `hooks.json` | `settings.json` |
| A sitting is closed at | `Stop` | `Stop` and `SessionEnd` | `AfterAgent` |
| What a conversation is in the middle of | said after a summary, and on going on with one | the same | not said: it has no hook after a summary |
| A command knows its conversation | yes | yes | no: a sitting is known by its project |

**Codex runs a hook only after you have looked at it.** Until you open `/hooks` in it and trust the three, it passes over them, and says nothing in a run without a screen. Everything else works before that, and a sitting nobody closed [ends by itself](/rigger/reference/session/#session-start) once it has been quiet for twelve hours.

**Codex starts a server with none of your environment.** Where `RIGGER_DATA_DIR`, `RIGGER_PROFILE` or `XDG_DATA_HOME` is set when you connect, the value is written into the registration, so that the server opens the record you connected.

A command of your own, named in [`RIGGER_ASSISTANT`](/rigger/reference/go/), stands in for the assistant its name mentions: `codex-at-work` for Codex. One that mentions none of them is taken for Claude Code.

## What it leaves alone

The settings file is yours. The hooks are added to it, and every other setting stays as you wrote it, in the order you wrote it. A file that does not read as JSON is not touched, and neither is a skill written by hand; the other parts go ahead without the one that could not:

```console
$ rigger connect claude
record     C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.db

Claude Code
  server   registered, for every project
  skill    C:\Users\you\.claude\skills\line\SKILL.md, already there
  hooks    left alone: C:\Users\you\.claude\settings.json: the file is not an object of JSON: expected value at line 3 column 5
```

Nothing is written into the folder of a program that is not on the `PATH`; where none of them is, only the record is made. One you name and do not have is an error.

## JSON

<!-- json: connect -->
| Field | Type | Meaning |
| --- | --- | --- |
| `database` | string | The database of the record. |
| `created` | boolean | Whether this run made it. |
| `assistants` | array | The assistants connected: those that are on the `PATH`, or of them the ones you named. |
| `assistants[]` | object | One of them. |
| `assistants[].assistant` | string | `claude`, `codex` or `gemini`. |
| `assistants[].name` | string | What it calls itself. |
| `assistants[].command` | string | The command that was asked. |
| `assistants[].server` | object | The MCP server. |
| `assistants[].server.state` | string | `added`, `updated` when one was registered before, or `refused`. |
| `assistants[].server.path` | string or null | The program registered; null when it was refused. |
| `assistants[].server.why` | string or null | Why it was refused. |
| `assistants[].skill` | object | The line's skill. |
| `assistants[].skill.state` | string | `added`, `updated`, `unchanged`, or `refused` when a person wrote the one there. |
| `assistants[].skill.path` | string or null | The file. |
| `assistants[].skill.why` | string or null | Why it was refused. |
| `assistants[].hooks` | object | The hooks. |
| `assistants[].hooks.state` | string | `added`, `updated` when one went into a file that was there, `unchanged`, or `refused`. |
| `assistants[].hooks.path` | string or null | The file they are in. |
| `assistants[].hooks.why` | string or null | Why it was refused. |
| `assistants[].hooks_wait_for` | string or null | What you have to do before the assistant runs them. |
| `removed` | array | The [skills of single projects](/rigger/reference/skill/#why-one-and-why-thin) an older rigger wrote, taken away because the line's speaks for them. |
| `removed[]` | string | The folder one was in. |

## Related

- [`mcp`](/rigger/reference/mcp/) - what the server offers.
- [`skill`](/rigger/reference/skill/) - the skill, and a template of your own for it.
- [`doctor`](/rigger/reference/doctor/) - whether the server answers, and how each assistant stands.
