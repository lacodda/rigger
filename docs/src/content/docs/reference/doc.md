---
title: doc
description: The handwritten texts of a project, kept in the record - and the prose of the files written out of it.
---

```
rigger doc list [project] [--kind KIND] [--json]
rigger doc show <project> <slug> [words]... [--at EDIT] [--part N] [--json]
rigger doc history <project> <slug> [EDIT] [--json]
rigger doc add  <project> <title> [--kind KIND] [--slug SLUG] [--body TEXT|-]
rigger doc edit <project> <slug> [--title TITLE] [--body TEXT|-]
rigger doc remove <project> <slug|file>
rigger doc files <project> [--json]
rigger doc template <kind> [--write]
```

A project's plan, changes and diary are written *out of* the record. Its handwritten texts were the opposite: the vision, the prose of the decisions journal, the rituals only that project states about itself, and the research notes lived only as files in a hub. `doc` brings them in, so that the record holds everything and a hub becomes an export rather than a place where half the truth is kept.

## The kinds

| Kind | How many | What it is |
| --- | --- | --- |
| `vision` | one | The product compass: why this exists, and what it is not. |
| `decisions` | one | The prose preamble of the decisions journal. The entries themselves are events, not a document. |
| `rituals` | one | What only this project says about itself, over and above the line's rituals. |
| `research` | many | A note dated to the day it was asked: the question, what was found, what was decided. |
| `other` | many | A text that is none of these - rather than a reason to invent a kind. |
| `template` | many | A text others are made from, with the line's own: the [skill's](/rigger/reference/skill/#the-template), and the [skeletons](#skeletons-of-your-own) of documents. |

A second document of a singular kind is refused by name, because two visions means nobody reads either:

```console
$ rigger doc add rigger "Another" --kind vision
error: rigger already has a vision: 'vision-of-rigger'; edit it with `rigger doc edit rigger vision-of-rigger`
```

A list also holds texts of one more kind, `prose`: the words in [the hub's own files](#the-prose-of-the-hubs-own-files). None is added with `doc add`, because such a text is a place in a file and not a document.

## Listing and reading

```console
$ rigger doc list rigger
3 documents:
  vision-of-rigger                 vision     today        Vision of rigger
  2026-09-04-the-tool-for-projects research   today        2026-09-04 - The tool for projects
  rituals                          rituals    today        Rituals

6 pieces of prose in the hub's own files:
     1.4 KB  341 days ago План.md
  118 bytes  day unknown  План.md#Ждёт решения владельца
     2.0 KB  12 days ago  План.md#Мажорная карта
   81 bytes  day unknown  Изменения.md
     1.1 KB  yesterday    README.md
     4.2 KB  today        README.md#Состояние
(day unknown: not changed since the record began to keep the day, or since its hub was first read)
```

A document is addressed by its **slug**, which is made from the title and then stays put: renaming a document does not move it. `--kind` narrows the list, and `--json` gives the same rows without the bodies, since the vision of a mature project is longer than the screen.

`show` prints the body and nothing else, so it can be redirected into a file:

```console
$ rigger doc show rigger vision-of-rigger > vision.md
```

Words after the slug print only the passages that say them, each whole and under its heading, the way [`rules`](/rigger/reference/rules/#one-thing-out-of-many) does: `rigger doc show rigger vision-of-rigger offline`. That is a part of the text, so it is for reading and not for `doc edit --body -`.

With `--json` it prints the whole row instead - kind, title, body, and the days it was created and last written.

### A long one

A document longer than an assistant's shell shows of an answer is still printed whole, because it is saved and written back, and a part of it saved for the whole would lose the rest. What the assistant gets is a line on standard error ahead of the text, saying it will arrive cut, and the command that reads it [a part at a time](/rigger/reference/rules/#in-parts-for-an-assistant): `rigger doc show rigger vision-of-rigger --part 1`.

## Writing

`add` and `edit` open `$EDITOR` and take back whatever was saved:

```console
$ rigger doc add rigger "Vision of rigger" --kind vision
```

A new document does not start blank. It starts from the questions its kind exists to answer, because a blank file is the surest way to get a document nobody writes.

### Skeletons of your own

`doc template <kind>` shows the skeleton a kind starts from, and `--write` puts it into the record, among the line's own documents, for you to edit:

```console
$ rigger doc template vision
# {{title}}

## Why

## The idea

## What it is made of

## Boundaries

## What success looks like

(the built-in one; `rigger doc template vision --write` to make it yours)
$ rigger doc template vision --write
Wrote it into the record; `rigger doc edit line skeleton-vision` changes it.
`{{title}}` in it becomes the document's title.
```

`{{title}}` in it becomes the document's title. What rigger ships is in English, because everything it ships is - the headings you actually write under are yours, and this is how you say so without patching the binary. A kind you wrote none for keeps the skeleton that ships, and `rigger doc remove line skeleton-vision` goes back to it.

Each profile has its own, with its own record: a line of products and a ticket desk do not write the same kind of vision. Until v0.64.0 a skeleton was a file, `doc.vision.md`, in no copy of the record; the first command that needs one takes such a file in.

`doc template skill` is the same for [the template of the skill](/rigger/reference/skill/#the-template).

`--body` skips the editor, and `--body -` reads standard input, which is how a script or an assistant writes one:

```console
$ rigger doc add rigger "Notes" --body -
```

Leaving the editor without writing anything makes no document. On `edit`, emptying an existing one is refused: removing a document is `doc remove`, and it should be said rather than implied.

`--title` on its own renames a document without opening an editor. A rewrite keeps the day the document was started; only its `updated_at` moves.

## What it said before

An edit replaces the text, and the record keeps the one it replaced. `history` lists the edits of a document, newest first: when each was made, by whom, and which sections it touched.

```console
$ rigger doc history sample vision
Vision of sample, 3 edits:
    3  2026-12-24  person     Boundaries (+1 -1)
    2  2026-12-23  assistant  What it is made of, Boundaries (+6 -2)
    1  2026-12-20  hub        the text it begins with
```

With the number of an edit it prints the lines that edit added and removed, under the headings they stand below:

```console
$ rigger doc history sample vision 3
Edit 3 of Vision of sample, 2026-12-24 by person: Boundaries (+1 -1)

Boundaries
- Not a tracker.
+ Not a tracker of time.
```

`show --at` prints the document as an edit left it, whole. That is also how a text is brought back:

```console
$ rigger doc show sample vision --at 2 | rigger doc edit sample vision --body -
```

The return is an edit like any other, so nothing is lost by it either. The numbers count from the first text and never move.

Who made an edit is `person`, `assistant` or `hub`. A text written through [MCP](/rigger/reference/mcp/) is an assistant's, and so is one written by a command run from an assistant's terminal, which says in its environment that it is one (`AI_AGENT`, or the assistant's own variable). `hub` is a text an [`import`](/rigger/reference/import/) read out of a file, where either may have written it. What was written before v0.58.0 is `unknown`, and of the edits made until then only the last text is there: the record did not keep the others.

Writing the same words again is no edit. A document that is removed takes its history with it, and the pieces of prose in the hub's own files have none.

## The prose of the hub's own files

Four files of a hub - the plan, the changelog, the diary and the README - are [written out of the record](/rigger/reference/export/), and say at the top that edits to them are overwritten. Between their versions and sittings stands prose: a preamble, a map of the majors, the headings that group versions into blocks, the sections of a README. The record holds it, and since v0.54.0 `doc` reads and writes it.

A piece is addressed by the file and the heading it stands under, the way a note links to a heading:

```console
$ rigger doc show sample План.md
# План разработки

One theme per version; what is closed moves to the changelog.
$ rigger doc show sample "План.md#Мажорная карта"
## Мажорная карта

- **1.0** - the record is the one place the work is written down.
```

- `План.md` alone is the opening of the file: everything above its second heading.
- `План.md#<heading>` is the section of that name. The start of the heading is enough while only one begins that way, in any case; a wrong or an ambiguous one is answered with the addresses there are.
- A second section of the same name in one file is `План.md#<heading>~2`.

The text is the piece as the file has it, the heading included, and goes back the same way:

```console
$ rigger doc edit sample "План.md#Мажорная карта"
Wrote План.md#Мажорная карта (prose, 2048 bytes)
`rigger export sample` writes it into the hub
```

[`find`](/rigger/reference/find/#the-prose-of-the-hubs-own-files) searches the prose, and prints the address of each piece it found.

A heading written into the text starts a piece of its own. That is how a section is added - below the one it was written into - and how one is renamed. The versions keep the blocks they stood in. `doc remove` takes a piece out; the versions under it come to stand under the piece above. A project that never had a hub gets its first words by `doc edit <project> План.md`.

Two sections hold a list besides the prose, and the list is the record's own:

- **The open questions**, under `Ждёт решения владельца` in the plan. They are asked with [`rigger ask`](/rigger/reference/ask/) and answered with [`resolve`](/rigger/reference/resolve/), so the text has one line in their place, `<!-- the open questions stand here; … -->`. Keep it where the list goes; the words above and below it are yours.
- **The state lines**, under `Состояние` in the README. They are text with no id to address them by, so they are edited here, one line each: `- **2026-12-10** — what happened`. [`note --kind state`](/rigger/reference/note/) adds the newest.

An edit is kept only if the file it makes reads back as what was written. The record writes the file, reads it the way an [import](/rigger/reference/import/) would, and refuses a text the file could not hold - with nothing changed:

```console
$ rigger doc edit sample "План.md#Бэклог" --body "### Бэклог"
error: written like this, the text would read as part of v0.3.0: below an entry, a heading of no more `#` than the entry's own begins prose
```

So after an `export`, an import finds nothing to take in. A heading that opens with a version, or a dated one in the diary, is refused the same way: the first is made with [`version add`](/rigger/reference/version/), the second by [`session end`](/rigger/reference/session/).

### The day of a piece

Since v0.56.0 a piece knows when it last changed: `doc list` shows it beside the address, and [`find --since`](/rigger/reference/find/#narrowing) narrows by it. A preamble can state a cancelled rule for a year, and its age is the first thing that says so.

The day is the piece's own and not its file's. An edit dates the piece it was made in; a section added above it, or one taken out, does not. An edit made in the hub's file is dated by the `import` that takes it in. A question asked or answered is no change to the words around it, and a state line written is one to the section that shows it.

What the record does not know it says it does not know. A piece has no day until its next change when

- the record held it before v0.56.0: the day of the update is not the day anybody wrote it;
- an import read its file for the first time: the words were written on some day before that.

## The files that are not texts

A hub keeps more than prose: voice samples beside the note that compares them, the raw scrape a seed list was cut from, the scripts an import was run with, the queries a benchmark was measured on. [`import`](/rigger/reference/import/#the-files-that-are-not-texts) keeps each of them in the record, byte for byte, at the path it lay at - since v0.33.0, so that deleting a hub loses nothing. `doc files` lists them:

```console
$ rigger doc files sample
3 files, 412.6 KB:
  Исследования/2026-09-23 — Голоса/one.wav     140.0 KB  2026-11-02
  Исследования/2026-09-23 — Голоса/two.wav     272.4 KB  2026-11-02
  Исследования/bench/queries.json              212 bytes  2026-11-02
`rigger export sample --docs` writes them back into the hub
```

They are not documents: there is nothing in a sound file to read, show or search, so they have no slug, no kind and no body. [`export --docs`](/rigger/reference/export/#the-handwritten-texts) writes them back with the texts, and `doc remove` takes one out of the record by its path - while the hub still has the file, the next import takes it in again, so remove it there too. A document of the same name always wins: a path is tried only when no document answers.

A file larger than 64 MB is not kept - one stray video would make every backup copy of the record that much larger. The import names it, and [`doctor --hubs`](/rigger/reference/doctor/#can-the-hubs-go) counts it among what deleting the hub would lose.

### Which editor

In order: `RIGGER_EDITOR`, then `VISUAL` or `EDITOR`, then [scheda](https://github.com/lacodda/scheda) when it is installed, then the system default (`notepad` on Windows, `vi` elsewhere).

scheda is the line's own markdown notepad, and it takes `--wait FILE`: the process stays alive until the tab is closed and gives back its status, which is the contract an `$EDITOR` has to meet. Preferring it when it is there means a vision is edited in the editor written for exactly that, with nothing to configure. Someone who has set `EDITOR` has said what they want, and that still wins.

The text is edited through a file in a directory of that rigger process's own, under the temporary directory, and both are removed afterwards whether the edit succeeded or not: the file holds your prose, and leaving copies of it lying about is not something a record tool should do. Per process, because two rigger runs editing a document of the same name - two projects each with a `vision`, or two sittings at once - would otherwise share one scratch file, and whichever saved second would win.

## JSON

`doc list --json` prints an array with one row per text, without the bodies: the documents, then the prose of the hub's own files. `--kind` narrows it to one kind, `prose` among them.

<!-- json: doc list -->
| Field | Type | Meaning |
| --- | --- | --- |
| `[]` | object | One text. |
| `[].slug` | string | What addresses it. |
| `[].kind` | string | `vision`, `decisions`, `rituals`, `research`, `template` or `other` for a document, `prose` for a piece of the hub's own files. |
| `[].title` | string | The title; a piece of prose is called by its heading. |
| `[].bytes` | integer | The size of the body in bytes. |
| `[].updated_at` | string or null | The moment the text was last written, in RFC 3339 UTC; null for a piece of prose whose day the record [does not know](#the-day-of-a-piece). |
| `[].file` | string or null | The hub file it was read from and is written back to, relative to the hub; `null` for a text that never came from a hub. |

`doc show --json` prints the whole row. A piece of prose comes in the same shape, with null for what it does not have.

<!-- json: doc show -->
| Field | Type | Meaning |
| --- | --- | --- |
| `id` | integer or null | The document's id in the record; null for prose. |
| `project_id` | integer | The id of the project it belongs to. |
| `kind` | string | `vision`, `decisions`, `rituals`, `research`, `template`, `other` or `prose`. |
| `slug` | string | What addresses the text: for a document, made from the title once and then unchanged; for prose, its file and heading. |
| `title` | string | The title. |
| `body` | string | The whole text. |
| `created_at` | string or null | The moment the document was started, in RFC 3339 UTC; null for prose. |
| `updated_at` | string or null | The moment it was last written, in RFC 3339 UTC; null for a piece of prose whose day the record does not know. |
| `source_file` | string or null | The hub file the text was read from, when it came from one; null for a document written here. |
| `written_by` | string or null | Whose hand the text is by: `person`, `assistant` or `hub`; null for prose, and for a text written before the record kept it. |

With `--at` the title, the body, the moment and the hand are those of that edit.

`doc history` prints an array with one row per edit, the newest first. With the number of an edit it prints that one alone, with what it changed.

<!-- json: doc history -->
| Field | Type | Meaning |
| --- | --- | --- |
| `[]` | object | One edit, of the list. |
| `[].number` | integer | Which edit it is, counted from the first text. |
| `[].at` | string | The moment it was made, in RFC 3339 UTC. |
| `[].by` | string or null | `person`, `assistant` or `hub`; null for a text written before the record kept it. |
| `[].title` | string | The title the document had from then on. |
| `[].renamed` | boolean | Whether it had another before. |
| `[].sections` | array | The headings of the sections it touched, in the order of the text. |
| `[].sections[]` | string or null | One heading; null for what is above the first. |
| `[].added` | integer | How many lines it added, blank ones aside. |
| `[].removed` | integer | How many it removed. |
| `number` | integer | With a number given: the edit, whose fields down to `removed` are those above. |
| `at` | string | The moment it was made. |
| `by` | string or null | Whose hand it is by. |
| `title` | string | The title the document had from then on. |
| `renamed` | boolean | Whether it had another before. |
| `sections` | array | The headings of the sections it touched. |
| `sections[]` | string or null | One heading; null for what is above the first. |
| `added` | integer | How many lines it added. |
| `removed` | integer | How many it removed. |
| `changes` | array | What it changed, by section; empty for the first text. |
| `changes[]` | object | One section. |
| `changes[].heading` | string or null | Its heading; null for what is above the first. |
| `changes[].lines` | array | The lines only one of the two texts has. |
| `changes[].lines[]` | object | One line. |
| `changes[].lines[].how` | string | `added` or `removed`. |
| `changes[].lines[].text` | string | The line. |
| `body` | string | The whole text as it was from then on. |

`doc add` and `doc edit` print the document they wrote. For a piece of prose whose new text holds several headings it is the first of the pieces; `doc list` names the rest.

<!-- json: doc add, doc edit -->
| Field | Type | Meaning |
| --- | --- | --- |
| `document` | object | The document as written; its fields are those of `doc show`. |
| `changed` | boolean | Whether the record changed; false when the text was the same as before. |
| `document.id` | integer or null | The document's id in the record; null for prose. |
| `document.project_id` | integer | The id of the project it belongs to. |
| `document.kind` | string | `vision`, `decisions`, `rituals`, `research`, `template`, `other` or `prose`. |
| `document.slug` | string | What addresses the text: for a document, made from the title once and then unchanged; for prose, its file and heading. |
| `document.title` | string | The title. |
| `document.body` | string | The whole text. |
| `document.created_at` | string or null | The moment the document was started, in RFC 3339 UTC; null for prose. |
| `document.updated_at` | string or null | The moment it was last written, in RFC 3339 UTC; null for a piece of prose whose day the record does not know. |
| `document.source_file` | string or null | The hub file the text was read from, when it came from one; null for a document written here. |
| `document.written_by` | string or null | Whose hand the text is by: `person`, `assistant` or `hub`; null for prose, and for a text written before the record kept it. |

`doc remove` says what it removed: a document or a piece of prose by its kind and address, a kept file by its path.

<!-- json: doc remove -->
| Field | Type | Meaning |
| --- | --- | --- |
| `removed` | object | What was removed. |
| `removed.project` | string | The name of the project it belonged to. |
| `removed.kind` | string | The kind the text had; absent for a file. |
| `removed.slug` | string | The address the text had; absent for a file. |
| `removed.file` | string | The path the kept file had in the hub; absent for a document. |

`doc files --json` lists the files the record keeps for the project's hub, without their bytes.

<!-- json: doc files -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The project's name. |
| `files` | array | The kept files, sorted by path. |
| `files[]` | object | One file. |
| `files[].path` | string | Where it lies in the hub, with `/` between directories. |
| `files[].bytes` | integer | Its size. |
| `files[].updated_at` | string | When the record last took it in, in RFC 3339 UTC. |

`doc template --json` prints the skeleton, and which document it came from or became.

<!-- json: doc template -->
| Field | Type | Meaning |
| --- | --- | --- |
| `kind` | string | The kind the skeleton is for, or `skill`. |
| `template` | string | The template, with its placeholders still in it. |
| `from` | string or null | The address of the line's own; null for the built-in one or after `--write`. |
| `written` | string or null | The address `--write` gave it; null when nothing was written. |

## What belongs here, and what does not

The record holds **the work on a product**: its projects, versions, tasks, events and questions, and the handwritten texts about how the product is made - the vision, the rituals, the preamble of the decisions journal, the research notes. Once they are here the hub is an export, and there is nothing in it left to edit by hand.

What stays outside is **the material itself**. For this line that means a notes vault keeps the songs, lyrics, artwork and channel analytics, the stories and everything belonging to a content project - things read with the eye, linked to each other, and shaped by no schema - outside the directory the hubs lie in.

The test is short: a file that describes *how a product is run* belongs in the record; a file that *is the work* belongs where the work lives. And whatever lies in the directory of the hubs is the record's, whichever it is: since v0.33.0 the files there outside every project's hub - a register of the marks, the line's own research, a calendar - are the texts and files of the line's own place, so that the directory can be deleted and written back whole (see [`import`](/rigger/reference/import/#the-lines-own-place)).

## Related

- [`note`](/rigger/reference/note/) - the events a decisions journal is made of.
- [`export`](/rigger/reference/export/) - writing a hub back out of the record.
- [`import`](/rigger/reference/import/) - reading a hub into it.
- [`backup`](/rigger/reference/backup/) - the copy that matters more once the texts live here.
