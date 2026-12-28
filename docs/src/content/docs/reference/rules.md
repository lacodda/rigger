---
title: rules
description: The rituals of the line, and of one project.
---

```
rigger rules [<project> [words]...] [--part N] [--json]
```

Prints the rituals: how work is done here. The line's first, then the ones only that project states about itself.

Both are documents in the record, written with [`rigger doc`](/rigger/reference/doc/). The split is the point. What every project does the same way — a stage ends in a tag, English is what ships, the gate is green before a commit — is written **once**, against the profile. What only one project can say — the crates it has to read a changelog for, the stand it deploys to, the live run it is not finished without — is written against that project.

## Why one place

Before this, the rituals were pasted into every project's skill file. Seventeen projects, seventeen copies, and a change to the line's rituals was seventeen edits — or, more often, one edit and sixteen skills quietly out of date. A skill is now a few lines that say *ask the record*, and `rules` is the asking.

## Reading

```console
$ rigger rules rigger
# The defaults of the line

A stage is a version is a tag. There is no "work on it a bit".
...

# Rituals of rigger

The truth is in the database; hubs are an export.
...
```

Without a project, only the line's:

```console
$ rigger rules
```

A rule of the line is not a rule of whichever project was asked about, so the two are never merged into one text: they are printed one after the other, each as it was written.

## One thing out of many

The rituals of a line run long, and a session asks them one thing at a time. Words after the project print only the passages that say all of them:

```console
$ rigger rules sample release
# The defaults of the line

## The gate

- Nothing is released on a red check.

# Rituals of sample

## Releasing

Read the changelog of the parser first.

- Bump the version.
- Tag it.
```

A passage is whole: a paragraph, a list item with what stands under it, a block of code, a row of a table under the table's head. It comes under its heading, and under the title of the text it is from. A section whose heading says the words is printed to its end. A word is found by any part of it, in any case and in any of [its forms](/rigger/reference/find/#how-a-query-is-read), so `release` finds `Releasing`, and `releases` finds `release`.

Rituals that say nothing of it are refused, with exit code 1, rather than answered with silence. [`doc show`](/rigger/reference/doc/) takes words the same way, for any document: `rigger doc show sample vision offline`.

## A text of its own, before its own task

What matters every time stands in the rituals; what matters before one task - an update of the parser, a rehearsal, a release with peculiarities - is better a [document](/rigger/reference/doc/) of its own, which the rituals name by the command that opens it:

```markdown
| Before | Read |
| --- | --- |
| an update of the parser | `rigger doc show sample parser` |
| the release | `rigger doc show sample release` |
```

Words ask those texts too, so nothing is harder to find for having moved: `rigger rules sample changelog` prints the passages of the rituals and of every text they send to, each of the latter with the command it is from.

## In parts, for an assistant

An assistant's shell shows it only so much of an answer - thirty thousand bytes of Claude Code's - and of a longer one the beginning and the name of a file with the rest. Measured over 45 days of one line, 46 answers of rigger were cut that way, 27 of them the rituals, and 11 times nobody opened the file: the work went on by rules half read.

So an assistant is given long rituals a part at a time (v0.63.0). Each part is cut between sections and says over itself what the others hold and how each is read:

```console
$ rigger rules sample
Part 1 of 3: the whole is 62 KB, and an assistant is shown 28 KB of an answer.
`rigger rules sample --part 2`: Releases · Commits · The site · The record
`rigger rules sample --part 3`: Rituals of sample · Releasing · The live run
...
```

`--part N` asks for one directly, from anywhere. Without it nobody else is given a part: a terminal scrolls, and down a pipe goes the whole text, for a program behind it would take a part of the rules for the rules. The same holds of every answer that can run long: [`doc show`](/rigger/reference/doc/#a-long-one), [`event`](/rigger/reference/event/), [`version show`](/rigger/reference/version/#version-show), [`find`](/rigger/reference/find/#read-whole) and the lists. None is longer than is shown without saying first how to read the rest.

Rules that take more than one answer are said to whoever makes them so - [`doc add` and `doc edit`](/rigger/reference/doc/) - and [`doctor`](/rigger/reference/doctor/#rules-longer-than-one-answer) lists the projects that have them. They are read at the start of every sitting, and a rule nobody reaches is not a rule.

## Writing

The line's rituals hang off a project named after the profile, which the record makes the first time something is filed against it:

```console
$ rigger doc add line "Rituals of the line" --kind rituals
$ rigger doc edit line rituals
```

A project's own:

```console
$ rigger doc add rigger "Rituals of rigger" --kind rituals
```

`rituals` is a kind a project has at most one of, so a second is refused by name rather than quietly made. `rules` looks the document up **by kind**, not by address — an address comes from the title, and a Russian title or an imported file gives an address nobody would guess.

## As JSON

```console
$ rigger rules rigger --json
{
  "line": "# The defaults of the line\n...",
  "project": "rigger",
  "project_rules": "# Rituals of rigger\n..."
}
```

<!-- json: rules -->
| Field | Type | Meaning |
| --- | --- | --- |
| `line` | string or null | The rituals of the line; null when it has written none. |
| `project` | string or null | The name of the project asked about; null when none was. |
| `project_rules` | string or null | The rituals of that project; null when it has written none. |
| `sent_to` | array | With words, the texts those rituals send to that say them; otherwise empty. |
| `sent_to[]` | object | One such text. |
| `sent_to[].project` | string | The project it is written against. |
| `sent_to[].slug` | string | The address `doc show` takes. |
| `sent_to[].body` | string | The passages that say the words. |

`project_rules` is null when that project has written none of its own, and `line` is null when the line has not.

## See also

- [`rigger doc`](/rigger/reference/doc/) — writing and editing the documents `rules` prints
- [`rigger context`](/rigger/reference/context/) — the state of the work, which the rituals do not repeat
- [`rigger skill`](/rigger/reference/skill/) — the skill file, which now points at `rules` instead of carrying a copy
