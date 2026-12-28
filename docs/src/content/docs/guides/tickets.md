---
title: A day with tickets
description: Three tickets from the morning's inbox to the evening's report, in the repositories they touch - command by command.
---

In a line of products the work goes by versions. At a desk it goes by tickets: one repository is in three of them, one ticket is in two repositories, and nobody plans a version. rigger works from the ticket there (since v0.71.0): the ticket's key stands wherever a project's name does, and in a repository on the ticket's branch it need not be said at all.

Every transcript here is typed by a test, so it is what the program prints. The tickets come from [kasl](/rigger/reference/task/#tickets-from-kasls-inbox), which reads the tracker; without it a card is made by hand, and the rest is the same.

## Once: a profile for the desk

The desk is a [profile](/rigger/reference/profile/) of the kind `tickets`, with a record of its own. Its root is the folder the repositories lie in:

```console
$ rigger init
Created C:\Users\you\AppData\Local\lacodda\rigger\data\config.toml with the 'line' profile
Created C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.db (schema version 60)
Next: rigger project add <path>

$ rigger profile add desk --kind tickets --root C:\work --use
Added the 'desk' profile (tickets) with its database at C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\desk\rigger.db
Every command now uses it

$ rigger project add C:\work\webapp
Recorded 'webapp' at C:\work\webapp
  remote: https://git.example.com/acme/webapp.git

$ rigger project add C:\work\api
Recorded 'api' at C:\work\api
  remote: https://git.example.com/acme/api.git
```

`rigger connect` then gives the assistant a [skill](/rigger/reference/skill/) that answers to a ticket's key.

## The morning

`rigger` with no word says what comes next. Nothing is taken up yet, so it says what the tracker has:

```console
$ rigger
No card is open. `rigger task take <KEY>` makes one from kasl's inbox, `rigger task new "<title>"` by hand.

No card yet: `rigger task take <KEY>`
  ACME-4131  Export drops the footer        In Progress · taken 2026-10-06
  ACME-4200  Import skips empty rows        Open
  ACME-4212  The report header wraps on A4  Open
```

Taking a ticket makes its card. The one taken last is the card in hand:

```console
$ rigger task take ACME-4200
Made card ACME-4200 from kasl's inbox and opened it: Import skips empty rows
  ticket: Open · priority Medium · score 5

$ rigger task take ACME-4131
Made card ACME-4131 from kasl's inbox and opened it: Export drops the footer
  ticket: In Progress · priority High · score 8 · taken 2026-10-06
```

## Work on the first

Begin a branch with the key in its name, the way the tracker likes it, and the folder is the ticket. A [session](/rigger/reference/session/#a-session-on-a-ticket) holds what belongs together:

```console
$ cd C:\work\webapp
$ git switch --quiet -c fix/ACME-4131-footer
$ rigger session start
Session open on ACME-4131. Everything recorded now belongs to it.
How the work is done in webapp: `rigger rules webapp`; what is known of it: `rigger context webapp`

# ACME-4131 · Export drops the footer

Status: active

## Ticket
In Progress · priority High · score 8 · taken 2026-10-06

## Worked in
- webapp (C:\work\webapp) on `fix/ACME-4131-footer`

## In git
- webapp
  - branch fix/ACME-4131-footer, nothing of its own yet
```

[`rigger go`](/rigger/reference/go/#at-a-desk) does the same and starts your assistant in the right repository, with the ticket the first thing it reads. What is worth keeping is written down as it is found, and a question only you can settle is [asked](/rigger/reference/ask/):

```console
$ rigger note ACME-4131 "The footer is a template the invoice shares" --kind finding
Recorded a finding on ACME-4131 [1]

$ rigger note ACME-4131 "Draw it in the page, not in the export" --kind decision
Recorded a decision on ACME-4131 [2]

$ rigger ask ACME-4131 "Is the invoice in scope?"
Asked the owner about ACME-4131 [3]; it waits in the inbox until answered

$ git commit --quiet -am "fix(ACME-4131): draw the footer once"
```

## Something urgent

A ticket that cannot wait is taken up by its key, from any folder. One conversation works on one ticket at a time, so the first is put down, with everything written in it kept:

```console
$ cd C:\work\api
$ git switch --quiet -c fix/ACME-4200-rows
$ rigger session start
The session on ACME-4131 is closed: one ticket at a time.
Session open on ACME-4200. Everything recorded now belongs to it.
How the work is done in api: `rigger rules api`; what is known of it: `rigger context api`

# ACME-4200 · Import skips empty rows

Status: active

## Ticket
Open · priority Medium · score 5

## Worked in
- api (C:\work\api) on `fix/ACME-4200-rows`

## In git
- api
  - branch fix/ACME-4200-rows, nothing of its own yet

$ rigger note ACME-4200 "Try the sheet with merged cells" --kind next
Set the next step for ACME-4200 [6]

$ rigger session end
Session on ACME-4200 closed, open since 2026-10-07T13:14:59Z.

Nothing was recorded in it.
next: Try the sheet with merged cells
copied the database to C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\desk\rigger.v60-20261007-131500.bak.gz

This conversation has been 2 sessions: `rigger session report` says what it did in all of them.
```

## What comes next

The order has one reason to each card, and counts the branch begun a minute ago:

```console
$ rigger
Next: ACME-4200  Import skips empty rows
  in hand · priority Medium · score 5
  api on fix/ACME-4200-rows
  next step, left 2026-10-07: Try the sheet with merged cells

Then
  ACME-4131  Export drops the footer  begun · priority High · score 8

No card yet: `rigger task take <KEY>`
  ACME-4212  The report header wraps on A4  Open
```

To put a ticket first, take it in hand: `rigger task open <KEY>`. To set one aside, [`task freeze`](/rigger/reference/task/#putting-work-down) with a reason, or `task snooze` until a day.

## An answer

Your questions wait in one place, whatever ticket they are about, and an answer is a decision on that ticket:

```console
$ rigger inbox
1 question on 1 ticket

ACME-4131    [  3] 2026-10-07  Is the invoice in scope?

Answer one with: rigger resolve <id> "<answer>"

$ rigger resolve 3 "Yes, both"
Answered [3]: Is the invoice in scope?
  the answer is recorded as a decision
```

## The evening

What an assistant did, for the report you owe:

```console
$ rigger session report --all
What has been done since 2026-10-07, over 2 sessions.

ACME-4131 · Export drops the footer
  active · webapp on fix/ACME-4131-footer
  commits
    fix(ACME-4131): draw the footer once
  decided
    [2] Draw it in the page, not in the export
    [8] Yes, both - Is the invoice in scope?
  found
    [1] finding · The footer is a template the invoice shares

ACME-4200 · Import skips empty rows
  active · api on fix/ACME-4200-rows
  next step, left 2026-10-07: Try the sheet with merged cells

(Any [id] above reads whole with `rigger event <id>`.)
```

A ticket whose cause lies with another team is [handed over](/rigger/reference/task/#handing-a-card-over): `task handoff` makes the text from what was found. One that is done is closed, and whoever opens it in half a year has the whole of it:

```console
$ rigger task close ACME-4131
Task ACME-4131 is now done (was active): Export drops the footer

$ rigger context ACME-4131
# ACME-4131 · Export drops the footer

Status: done

## Ticket
In Progress · priority High · score 8 · taken 2026-10-06

## Worked in
- webapp (C:\work\webapp) on `fix/ACME-4131-footer`

...

## Decisions
- 2026-10-07 · Yes, both - Is the invoice in scope? [3]
- 2026-10-07 · Draw it in the page, not in the export

## Findings
- 2026-10-07 · The footer is a template the invoice shares
```

## Related

- [`task`](/rigger/reference/task/) - everything a card can do.
- [`queue`](/rigger/reference/queue/#at-a-desk) and [`today`](/rigger/reference/today/#at-a-desk) - the order, and the morning on one screen.
- [`tray`](/rigger/reference/tray/) - the screenshots and exports a ticket comes with.
- [Profiles](/rigger/concepts/profiles/) - a line at home and a desk at work, with one program.
