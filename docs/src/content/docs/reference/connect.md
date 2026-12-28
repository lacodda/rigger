---
title: connect
description: Connect your coding assistant to the record, in one step.
---

```
rigger connect [--json]
```

Gives [Claude Code](https://claude.com/claude-code) everything it needs to work from the record. The [installers](/rigger/getting-started/) run it; after `npm i -g` or `cargo install` it is yours to run once.

```console
$ rigger connect
record     C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.db, new
server     registered with the assistant, for every project
skill      C:\Users\you\.claude\skills\line\SKILL.md
hooks      C:\Users\you\.claude\settings.json

The assistant reads these when a session starts, so begin a new one.
Next: rigger project add <path>, or ask the assistant to do it.
```

| Part | What it is |
| --- | --- |
| record | The database, made as [`init`](/rigger/reference/init/) makes it when there is none. The server has nothing to serve without one. |
| server | The [MCP server](/rigger/reference/mcp/), by the path of the program that is run: how the assistant reads the packet and records what it decides. |
| skill | The [line's skill](/rigger/reference/skill/): when to turn to the record, and how. It is written before there is a project, so "add this project to rigger" works from the first session. |
| hooks | One that [closes a sitting](/rigger/reference/session/#as-hooks) when the assistant stops, and one that [tells a conversation what it is in the middle of](/rigger/reference/session/#session-recall) when its beginning has been cut off (v0.67.0). |

Run it as often as you like: what is there already stays, and the server follows the program that was run last, which is what an update needs.

## What it leaves alone

The settings file is yours. The hooks are added to it, and every other setting stays as you wrote it, in the order you wrote it. A file that does not read as JSON is not touched, and neither is a skill written by hand; the other parts go ahead without the one that could not:

```console
$ rigger connect
record     C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.db
server     registered with the assistant, for every project
skill      C:\Users\you\.claude\skills\line\SKILL.md, already there
hooks      left alone: C:\Users\you\.claude\settings.json: the file is not an object of JSON: expected value at line 3 column 5
```

Where `claude` is not found on the `PATH` only the record is made, and nothing is written into the home of a program that is not there. `CLAUDE_CONFIG_DIR` is respected, as Claude Code itself does.

## JSON

<!-- json: connect -->
| Field | Type | Meaning |
| --- | --- | --- |
| `database` | string | The database of the record. |
| `created` | boolean | Whether this run made it. |
| `assistant` | string | The command of the assistant. |
| `found` | boolean | Whether it answers; when it does not, the three parts below are null. |
| `server` | object or null | The MCP server. |
| `server.state` | string | `added`, `updated` when one was registered before, or `refused`. |
| `server.path` | string or null | The program registered; null when it was refused. |
| `server.why` | string or null | Why it was refused. |
| `skill` | object or null | The line's skill. |
| `skill.state` | string | `added`, `updated`, `unchanged`, or `refused` when a person wrote the one there. |
| `skill.path` | string or null | The file. |
| `skill.why` | string or null | Why it was refused. |
| `removed` | array | The [skills of single projects](/rigger/reference/skill/#why-one-and-why-thin) an older rigger wrote, taken away because the line's speaks for them. |
| `removed[]` | string | The folder one was in. |
| `hook` | object or null | The two hooks. |
| `hook.state` | string | `added`, `updated` when one went into a file that was there, `unchanged`, or `refused`. |
| `hook.path` | string or null | The settings file. |
| `hook.why` | string or null | Why it was refused. |

## Related

- [`mcp`](/rigger/reference/mcp/) - what the server offers.
- [`skill`](/rigger/reference/skill/) - the skill, and a template of your own for it.
- [`doctor`](/rigger/reference/doctor/) - whether the server answers.
