---
title: find
description: Search the record across every project at once.
---

```
rigger find [QUERY]... [--project <PROJECT>] [--kind <KIND>]... [--since <DAY>] [--limit <N>] [--whole] [--json]
rigger find --again [--project <PROJECT>] [--kind <KIND>]... [--since <DAY>] [--limit <N>] [--json]
```

Searches every event of every project - decisions, findings, pitfalls, and the changes read out of commit messages - every [document](/rigger/reference/doc/): the visions, the rituals, the research notes - and the [prose of the hubs' own files](#the-prose-of-the-hubs-own-files): the preamble of a plan, its map, the sections of a README. It exists because a record that has been accumulating for a year is past the point where anyone remembers where a thing was settled, and re-deciding something already argued through is the expensive kind of forgetting.

```console
$ rigger find budget
sample       2026-09-04  decision  [3] The budget is a gate, not a suggestion.
sample       2026-09-04  pitfall   [5] A wide window hides what the budget dropped.
(Any [id] above reads whole with `rigger event <id>`.)
```

Several words need no quotes: `rigger find telegram bot` looks for what says both.

Each line carries the id that [`event`](/rigger/reference/event/) reads it whole by, and shows the text around the match, not the start of the event. A decision in a real record runs to fifteen hundred characters and states its subject in a heading, so the first line often does not contain the word searched for - and a result you cannot see the reason for reads as a wrong result.

## JSON

Under `--json` it prints the events and the texts that matched. `documents` is empty when `--kind` is given, and when there is no word.

<!-- json: find -->
| Field | Type | Meaning |
| --- | --- | --- |
| `events` | array | Matching events, best match first; with no word, the newest first. |
| `events[]` | object | One event. |
| `events[].id` | integer | Its id, which `rigger event` reads it whole by. |
| `events[].card` | string or null | The [card](/rigger/reference/task/) it is about, by its key, when it is about one; `null` otherwise. |
| `events[].project` | string | The project it belongs to. |
| `events[].kind` | string | `decision`, `finding`, `pitfall`, `change`, `question` or `wish`. |
| `events[].date` | string | The day it was recorded, `YYYY-MM-DD`. |
| `events[].body` | string | The text around the match; with no word, or with `--whole`, the whole text. |
| `events[].from_git` | boolean | Whether it was read from a commit message. |
| `events[].commit_hash` | string or null | The commit it came from; null for what a person wrote. |
| `documents` | array | Matching texts: the documents, best match first, and after them the pieces of the hubs' own prose, best match first. |
| `documents[]` | object | One text. |
| `documents[].project` | string | The project it belongs to. |
| `documents[].kind` | string | The document's kind, such as `vision` or `rituals`; `prose` for a piece of the hub's own files. |
| `documents[].slug` | string | What addresses it in `rigger doc show` and `rigger doc edit`. |
| `documents[].title` | string | Its title; a piece of prose is called by its heading. |
| `documents[].updated_at` | string or null | When it last changed, RFC 3339 UTC; null for a piece of prose whose day the record [does not know](/rigger/reference/doc/#the-day-of-a-piece). |
| `documents[].snippet` | string | The text around the match; with `--whole`, the passages that say the words. |
| `undated` | integer | How many pieces of prose matched and were left out by `--since`, because the record does not know when they last changed; 0 without `--since`. |
| `read_as` | string | What the query was read as, when not as written: the phrase it was asked as when FTS5 could not parse it, or the words and the `--project` whose name was among them; absent otherwise. |
| `nearest` | object | How near the answers are when nothing says every word; absent when something does. |
| `nearest.said` | integer | How many of the words each answer says; 0 when nothing says half of them. |
| `nearest.of` | integer | How many words were asked for. |
| `nearest.unknown` | array | The words nothing says at all. |
| `nearest.unknown[]` | string | One of them, as it was typed. |
| `numbered` | object | What has the number that was looked for; absent when the query is no number, or nothing has it. |
| `numbered.event` | object or null | The event of that number. |
| `numbered.event.id` | integer | The number. |
| `numbered.event.project` | string | The project it was recorded against. |
| `numbered.event.kind` | string | Its kind; `answered`, `sorted` or `built` once it is settled. |
| `numbered.task` | object or null | The task of that number. |
| `numbered.task.id` | integer | The number. |
| `numbered.task.project` | string | The project whose plan it is in. |
| `numbered.task.status` | string | Its status, as [`task status`](/rigger/reference/task/) sets it. |
| `numbered.task.title` | string | What it is. |

## What a query means

A word is found in any of its forms, and as the beginning of a longer one: FTS5 has no stemmer for Russian, so rigger asks for the other endings itself, and `публичным` finds `публичный`. What was typed ranks above another form of it. A word with punctuation in it - the `.` of `v0.27.0`, the `-` of `ACME-7310` or `furca-core`, the `/` of a path - is searched as the exact phrase it is: these are the strings people copy out of the record to look for, and until v0.27.0 each was an FTS5 syntax error. A query with FTS5 syntax in it - `"an exact phrase"`, `one OR two`, `budget AND packet`, `prefix*` - is passed through as written.

Syntax FTS5 cannot parse is not an error either: the query is asked again as one exact phrase, and the answer says so on its first line - and as `read_as` under `--json`.

```console
$ rigger find v0.27.0
sample       2026-10-07  finding   [9] Released v0.27.0 with the contract
(Any [id] above reads whole with `rigger event <id>`.)
$ rigger find "contract AND"
(read as the phrase "contract AND": FTS5 could not parse the query as it was written)
Nothing matches "contract AND".
```

## What ranks first

What a person wrote outranks what a commit message said, at equal relevance. A commit can always be read again in git; a decision or a pitfall exists nowhere else, and the answer to "where did we decide this?" must not arrive under three commits that happen to share a word.

Both are searched, though - "when did we fix that?" is as real a question as "where did we decide that?".

## Narrowing

```console
$ rigger find budget --project sample --kind decision
2026-09-04  decision  [3] The budget is a gate, not a suggestion.
(Any [id] above reads whole with `rigger event <id>`.)
```

The project column disappears when the search is for one project. `--kind` takes any kind an event can have - `decision`, `finding`, `pitfall`, `change`, `question`, `wish` - and may be given more than once: `--kind finding --kind pitfall` is either.

`--since` keeps what was recorded on that day or after it. It takes a day, `2026-11-06`, or a span back from today - `30d`, `4w`, a bare `30` - or `today`. A span is what a ritual can write once and mean every month; a day is what you copy out of a release note. A document or a piece of prose is kept when it last changed on or after the day. Days, asked for and shown, are those of this machine's clock.

A piece of prose whose day the record [does not know](/rigger/reference/doc/#the-day-of-a-piece) cannot be placed, so it is left out - and counted, because an answer that kept quiet about it would read as "nothing there changed":

```console
$ rigger find season --since 30d
Nothing matches "season" since 2026-11-27.
A word is found in any of its forms and as the beginning of a longer one: try another word, or FTS5 syntax - "exact phrase", `one OR two`.
(`--since` left out 1 matching piece of prose: the record does not know the day it last changed. Without `--since` it shows.)
```

A project name that does not exist is refused rather than answered with nothing - an empty result would send you looking for the wrong thing. So is a day that is not one.

## Without a word

With no query, `find` lists the newest events first, narrowed the same way. The question it answers names no word - what has this project found this month?

```console
$ rigger find --project sample --kind finding --kind pitfall --since 2026-09-01
2026-10-07  finding   [9] Released v0.27.0 with the contract
2026-09-04  pitfall   [5] A wide window hides what the budget dropped.
(Any [id] above reads whole with `rigger event <id>`.)
```

Each line is the first line of the event, since there is no match to show the text around. Documents stay out: a document is a text kept up to date rather than something that happened on a day, and with no word nothing says why one would be an answer - [`doc list`](/rigger/reference/doc/) lists them. A query of blanks is no query.

Until v0.53.0 the query was required, and this question went to `sqlite3`, past the record.

```console
$ rigger find --project sample --kind blocker
Nothing is recorded in sample, among blocker events.
```

## The nearest there is

When nothing says every word, the answer is what says most of them, and it says what is missing:

```console
$ rigger find budget packet telescope
Nothing matches "budget packet telescope".
Nothing at all says telescope.
The nearest say 2 of the 3 words:
sample       2026-09-04  finding   [4] The packet kept its budget on every project.
(Any [id] above reads whole with `rigger event <id>`.)
```

What says less than half of the words is about something else, and is not offered.

A project's name among the words is read as the project, when nothing says it beside the others: every other command takes the project first. The first line says how the query was read:

```console
$ rigger find sample budget wide
(read as `rigger find budget wide --project sample`: nothing says the name beside the words)
2026-09-04  pitfall   [5] A wide window hides what the budget dropped.
(Any [id] above reads whole with `rigger event <id>`.)
```

A number is looked for as a word, and as what it numbers: an event and a task are counted apart, so there can be one of each.

```console
$ rigger find 57
Event 57 of sample is finding: `rigger event 57` reads it whole.
Task 57 of sample is new: Name the axis
```

## Lessons met again

`--again` lists the findings and pitfalls that were written down more than once, on different days, in whatever projects: the ones met most often first, and of those the one met last (v0.65.0).

```console
$ rigger find --again
3 times, in sample, widget
  [214] sample · 2026-12-14 · pitfall · gh run list -c accepts only the full hash; a short one gives an empty list
  before that [130] [97]
```

A lesson on this list was written down and did not help the next one who needed it. That makes it a candidate for something stronger than a note: a check, a rule of the line, a message of the tool that sets the trap. How two texts are found to say the same is told [where they are written](/rigger/reference/note/#what-was-written-about-the-same-before).

`--project` keeps the lessons that project met, `--kind` and `--since` go by the last time each was written down.

<!-- json: find -->
| Field | Type | Meaning |
| --- | --- | --- |
| `lessons` | array | The lessons met more than once, the most often met first. |
| `lessons[]` | object | One lesson. |
| `lessons[].times` | integer | How many times it was written down. |
| `lessons[].projects` | array | The projects it was met in, by name. |
| `lessons[].projects[]` | string | One of them. |
| `lessons[].last` | object | How it was put the last time. |
| `lessons[].last.id` | integer | Its id, which `rigger event` reads it whole by. |
| `lessons[].last.project` | string | The project it was recorded against. |
| `lessons[].last.kind` | string | `finding` or `pitfall`. |
| `lessons[].last.day` | string | The day it was recorded, `YYYY-MM-DD`. |
| `lessons[].last.says` | string | What it says, in one line. |
| `lessons[].before` | array | The times before that, the newest first. |
| `lessons[].before[]` | integer | The id of one. |
| `omitted` | integer | How many more there are than `--limit` let through. |

## Read whole

`--whole` prints each event as [`event`](/rigger/reference/event/) does, and of a document or a piece of prose the passages that say the words, as [`doc show`](/rigger/reference/doc/) cuts them - one question in place of a search and a reading after it.

```console
$ rigger find merged --whole --limit 1
[41] finding · sample · 2026-10-07

The reader is slow on merged cells: 3 s on a sheet of 40 000, measured on the slowest machine.

The cells are read one by one, and each asks how far it runs.
(1 shown; --limit for more)
```

To an assistant, whose shell cuts a long answer, as many are given as [arrive whole](/rigger/reference/rules/#in-parts-for-an-assistant), and the last line names the commands that read the rest. A long list of matches without `--whole` ends the same way.

## How a query is read

A word is looked for as it was typed and without its ending, each as the beginning of a word. Searching a real record for `бюджет` found two events where eight spoke of one, as `бюджета`, `бюджету`, `бюджетом`; and `миграция` as it stands finds none of `миграций`. A stem of three letters begins too many words, so a short noun is looked for in its forms one by one: `тема` finds `тем` and `темы`, and not `температура`. In English the endings are `-s`, `-es`, `-ies`, `-ed` and `-ing`. `ё` and `е` are one letter.

Anything using [FTS5 syntax](https://www.sqlite.org/fts5.html#full_text_query_syntax) is passed through untouched, so the full language stays available:

| Query | Means |
| --- | --- |
| `budget` | any form of it, and any word starting with "budget" |
| `two words` | both, each in any form |
| `"exact phrase"` | those words, in that order |
| `packet AND budget` | events with both |
| `packet NOT commit` | one without the other |

When nothing matches, that is a result rather than a failure:

```console
$ rigger find zzz
Nothing matches "zzz".
A word is found in any of its forms and as the beginning of a longer one: try another word, or FTS5 syntax - "exact phrase", `one OR two`.
```

## Documents

A search answers over three kinds of thing, and says which is which. Documents come under the events, each with the command that opens it:

```console
$ rigger find "the record is the truth"
sample       2026-09-04  decision  [1] The record is the database, and a hub is a view of it.

Documents
sample       2026-09-15  rituals   …the record is the truth for everything a hub shows…
             rigger doc show sample rituals
(Any [id] above reads whole with `rigger event <id>`.)
```

A decision and a vision are different kinds of answer, and one that has to be opened with a second command should say so rather than look like another line of the list above it. A title match outranks a body match of equal relevance: someone searching for `vision` means the document called that, not the sentence in the middle of a research note that uses the word.

`--kind` is a question about events, so it leaves documents and prose out - a vision matching the word would be an answer to a question nobody asked.

`--limit` is for each of the three lists by itself, and a list it cut says so where it ends.

## The prose of the hubs' own files

The plan, the changelog, the diary and the README of a hub are written out of the record, and the [prose in them](/rigger/reference/doc/#the-prose-of-the-hubs-own-files) is the record's too. Since v0.56.0 it is searched, and each hit comes with the address that `doc show` reads it at and `doc edit` changes it at:

```console
$ rigger find season
sample       2026-09-04  decision  [1] The season has thirteen weeks.

Prose in the hubs' own files
sample       2026-12-20  prose     # План разработки A milestone is agreed a season ahead.
             rigger doc show sample План.md
sample       unknown     prose     ## The map of the majors 1.0 takes a season
             rigger doc show sample "План.md#The map of the majors"
(Any [id] above reads whole with `rigger event <id>`.)
```

Until then a phrase from the preface of a plan was found with `grep` over the exported file, or not at all - and the preface is where a rule stands.

What is searched is each piece as `doc show` gives it at that moment, so two lists that stand in the prose and are the record's own are searched as they are now, not as an import last read them. The state lines of a README are found where they stand. The open questions are events, and are found among the events - an answered one does not come back as a line of the plan.

A piece is dated by its [last change](/rigger/reference/doc/#the-day-of-a-piece); `unknown` is one the record has no day for.

## Where the answers come from

FTS5 matches words. The question a person actually asks the record - "where did we settle this?" - is about meaning, and the decision that answers it may not contain the word that was typed.

The events and the documents have an index of their own, kept in step as they are written. The prose has none: a piece is composed out of the record when it is read, so it is composed and indexed in memory for each search, and nothing is kept that could go stale. The pieces are few enough for that not to be felt - some fifteen to a project.

The search is written against a provider rather than against SQLite, and the semantic index the line is building will drop in behind the same commands. FTS5 stays whatever else arrives: it is exact where meaning is fuzzy, and a search for an error message or a version number wants exactly that.

## Related

- [`event`](/rigger/reference/event/) - one of the lines, whole.
- [`why`](/rigger/reference/why/) - the events behind one version, rather than one word.
- [`context`](/rigger/reference/context/) - the recent events, without searching.
- [`note`](/rigger/reference/note/) - how the searchable events get there.
- [`doc`](/rigger/reference/doc/) - the documents and the prose a search reaches.
