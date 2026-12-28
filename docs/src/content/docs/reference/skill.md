---
title: skill
description: Write the assistant's one skill for every project, from a template and the record.
---

```
rigger skill [--install] [--dir <DIR>] [--replace] [--template <FILE>] [--print-template]
```

Writes the skill file an assistant reads before it reads anything else about your projects: when to turn to the record, and how. There is one for all of them.

```console
$ rigger skill --install
Wrote C:\Users\me\.claude\skills\line\SKILL.md from the built-in template: 18 projects.
```

[`rigger connect`](/rigger/reference/connect/) writes it too, and so do the installers through it: an update keeps the skill in step with the release. Without `--install` the skill is printed and nothing is written.

It is named after the [profile](/rigger/reference/profile/), because a line of products and a ticket desk are different ways of working and should not answer to one skill. The project is named in the request, or taken from the working directory - every recorded path is one rigger knows. A request that names none - "what is next", "get on with the line" - is sent to [`rigger queue`](/rigger/reference/queue/), which names the project and the reason. Called with words after its name - `/line sample release` - the first names the project and the second one of its [rituals](/rigger/reference/rules/), to run whole.

The body carries the table of projects, and `project add` rewrites it when the skill is already installed. A project added after it was written would otherwise leave it describing a line one short, and an assistant asked to work on that project would read a skill that has never heard of it.

At a [desk](/rigger/guides/tickets/) the skill is another one (v0.71.0): it answers to a ticket's key, says which letters the keys here begin with, and speaks of cards, branches and handing work over, where the other speaks of versions and releases.

## Why one, and why thin

The skills a line keeps by hand grow. Each one carries a product summary, the ritual for starting a session, the ritual for shipping, a table of where things are, and the commands to run - sixteen kilobytes, seventeen times over, nearly identical, and every change to the ritual is seventeen edits. More often it is one edit and sixteen skills quietly out of date.

Most of what they hold is held better elsewhere. The state of the work is the [context packet](/rigger/reference/context/). How the work is done - for every project, and the part only one project says about itself - is [`rules`](/rigger/reference/rules/). What is left for a skill to say is how to ask, and that does not differ from project to project: a name is an argument, not a file.

rigger wrote a skill for each project until v1.0.0. Installing the one takes those away and says so: beside it they are a second answer to the same request, and seventeen more descriptions for every session to load. Only a file with rigger's mark in it goes; a skill a person wrote stays, and so does anything else in its folder.

```console
$ rigger skill --install
C:\Users\me\.claude\skills\line\SKILL.md is already what the template says.
Took away 2 skills of single projects, which it speaks for: gadget, sample.
```

## The template

rigger ships one in English, and `--print-template` prints it. A line that works its own way writes its own: put the shipped one into the record, and edit it there.

```console
$ rigger doc template skill --write
Wrote it into the record; `rigger doc edit line skill` changes it.
$ rigger doc edit line skill
```

It is a [document](/rigger/reference/doc/) of the line's like any other: it has a history, it goes with every [copy](/rigger/reference/backup/) of the record, and an installed skill is written again when it changes. `rigger doc remove line skill` goes back to the one that ships. `--template <FILE>` names a file instead, for one run.

Until v0.64.0 the template was a file, `skill.line.md`, beside the record and in no copy of it. The first command that needs it takes that file in and renames it to `skill.line.md.taken-in`.

The placeholders:

| Placeholder | Filled with |
| --- | --- |
| `{{line}}` | the profile's name, which is the skill's |
| `{{description}}` | the description rigger writes: what the skill covers, the words it answers to, and the projects while they fit |
| `{{names}}` | the projects by name, for a description of your own - in your language, with the words you use |
| `{{projects}}` | the table of projects: what each one is, where it is, and whether it is a [folder](/rigger/reference/project/#project-add) with no repository |

A placeholder rigger does not know is an error, because a skill with a hole in it would be read by every session before anyone noticed.

### The description is measured

Every assistant loads all of its skills' descriptions at once, to decide which one a request belongs to. Anthropic's limit is 1024 characters, and a description over it is not truncated - the skill is rejected whole. The failure is silent: the skill does not announce itself, it simply never matches anything.

So a skill whose description is too long, or carries `<` or `>`, which break the catalogue's parse, is refused rather than written, whoever wrote the description. In the one rigger writes the names of the projects stand while they fit - a router matching "continue gadget" has to see that word somewhere - and the whole list is in the body, which is not loaded until the skill is already chosen.

## `--install`

Writes the skill to `<skills directory>/<profile>/SKILL.md`: the directory `--dir` names, else `RIGGER_SKILLS_DIR`, else the `skills` folder of each assistant you have - `~/.claude`, `~/.codex`, `~/.gemini` (v0.70.0). It is one text in each of them, and every one is kept in step with the record. `--dir` implies it. A skill file carries a mark on the line after its front matter, and a file without the mark was written by hand: it is left alone and named, unless `--replace` is given.

Under `--json` it prints what was done and the skill's text:

<!-- json: skill -->
| Field | Type | Meaning |
| --- | --- | --- |
| `action` | string | `installed`, `printed` (nothing installed; the text only), or `template` (`--print-template`). |
| `text` | string | The skill's text, or the template's with `--print-template`. |
| `places` | array | Where it was installed; empty when it was only printed. |
| `places[]` | object | One place. |
| `places[].path` | string | The file written or checked. |
| `places[].action` | string | `wrote`, `rewrote`, or `unchanged` when it already said this. |
| `places[].removed` | array | The skills of single projects that were taken away there. |
| `places[].removed[]` | string | The folder one was in. |

## Related

- [`connect`](/rigger/reference/connect/) - writes the skill along with the server and the hook.
- [`context`](/rigger/reference/context/) - what the skill points the assistant at.
- [`rules`](/rigger/reference/rules/) - how the work is done.
- [`session`](/rigger/reference/session/) - what it ends with.
