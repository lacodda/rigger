---
title: find
description: Search the record across every project at once.
---

```
rigger find [QUERY]... [--project <PROJECT>] [--kind <KIND>]... [--since <DAY>] [--limit <N>] [--json]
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
| `events[].project` | string | The project it belongs to. |
| `events[].kind` | string | `decision`, `finding`, `pitfall`, `change`, `question` or `wish`. |
| `events[].date` | string | The day it was recorded, `YYYY-MM-DD`. |
| `events[].body` | string | The text around the match; with no word, the whole text. |
| `events[].from_git` | boolean | Whether it was read from a commit message. |
| `events[].commit_hash` | string or null | The commit it came from; null for what a person wrote. |
| `documents` | array | Matching texts: the documents, best match first, and after them the pieces of the hubs' own prose, best match first. |
| `documents[]` | object | One text. |
| `documents[].project` | string | The project it belongs to. |
| `documents[].kind` | string | The document's kind, such as `vision` or `rituals`; `prose` for a piece of the hub's own files. |
| `documents[].slug` | string | What addresses it in `rigger doc show` and `rigger doc edit`. |
| `documents[].title` | string | Its title; a piece of prose is called by its heading. |
| `documents[].updated_at` | string or null | When it last changed, RFC 3339 UTC; null for a piece of prose whose day the record [does not know](/rigger/reference/doc/#the-day-of-a-piece). |
| `documents[].snippet` | string | The text around the match. |
| `undated` | integer | How many pieces of prose matched and were left out by `--since`, because the record does not know when they last changed; 0 without `--since`. |
| `read_as` | string | The phrase the query was asked as, when FTS5 could not parse it as written; absent when it could. |

## What a query means

A bare word is searched as a prefix - Russian inflects and FTS5 has no stemmer for it, so `миграция` finds `миграции` and `миграцию` too. A word with punctuation in it - the `.` of `v0.27.0`, the `-` of `ACME-7310` or `furca-core`, the `/` of a path - is searched as the exact phrase it is: these are the strings people copy out of the record to look for, and until v0.27.0 each was an FTS5 syntax error. A query with FTS5 syntax in it - `"an exact phrase"`, `one OR two`, `budget AND packet`, `prefix*` - is passed through as written.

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
A bare word is searched as a prefix: try a shorter one, or FTS5 syntax - "exact phrase", `one OR two`.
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

## How a query is read

A bare word is searched as a prefix. Russian inflects and SQLite has no stemmer for it: searching a real record for `бюджет` found two events where `бюджет*` found eight, because the word appears as `бюджета`, `бюджету`, `бюджетом`. English loses nothing by the same rule.

Anything using [FTS5 syntax](https://www.sqlite.org/fts5.html#full_text_query_syntax) is passed through untouched, so the full language stays available:

| Query | Means |
| --- | --- |
| `budget` | any word starting with "budget" |
| `two words` | both, each as a prefix |
| `"exact phrase"` | those words, in that order |
| `packet AND budget` | events with both |
| `packet NOT commit` | one without the other |

When nothing matches, that is a result rather than a failure:

```console
$ rigger find zzz
Nothing matches "zzz".
A bare word is searched as a prefix: try a shorter one, or FTS5 syntax - "exact phrase", `one OR two`.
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
