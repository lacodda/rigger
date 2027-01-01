---
title: today
description: The morning of the line - what goes out, what is red, what comes next, and where every project stands.
---

```
rigger today [--json]
```

Everything a day of work begins with, on one screen (v0.57.0). It asks GitHub how the main branches stand, reads git across the line, and prints:

```console
$ rigger today
2026-12-22

on its way  widget v0.4.0 is being checked before its tag, 5 of 8 checks done
red         sample: main is red since 2026-12-21: CI · linux
waits       gadget: v1.2.0, v1.3.0 for the release, 2 of 2

Went out in the last seven days
  2026-12-21  sample  v0.9.0 · Charts
  2026-12-18  gadget  v1.0.0, v1.0.1

Next
  1  sample  v0.10.0 - Read ODS too (2 of 6)
     not finished: main is red since 2026-12-21: CI · linux
  2  gadget  v1.2.0 - its release
     not finished: every task of v1.2.0 is closed and it has no tag

The line
  project  out     built now    alpha       waits for you
  sample   v0.9.0  v0.10.0 1/6  -           1              More formats
  gadget   v1.0.1  v1.4.0 0/7   v2.0.0 3/9  -              Colours
  widget   v0.3.0  -            -           -
```

| Part | What is in it |
| --- | --- |
| no copy | A place the day's copy of the record [did not get to](/rigger/reference/backup/#a-copy-that-was-not-taken), since when, and what stopped it. |
| on its way | A release between its commit and its shops: the newest commit is a release commit whose checks still run, or the tag is out and its publish has not finished. |
| red | A branch that is [red](/rigger/reference/sync/#the-checks-of-the-branches), since when, and what failed. |
| cut short | A branch with a check GitHub [cancelled](/rigger/reference/sync/#the-checks-of-the-branches) before it said anything, and the command that runs it again. |
| waits | Versions with nothing left but their release, against [the most that may wait](/rigger/reference/queue/#the-gap). |
| Went out | Releases of the last seven days. A version that went out [in another's release](/rigger/reference/version/#version-fold) is not one of its own. |
| Next | The first five turns of the [queue](/rigger/reference/queue/), each with the [theme](/rigger/reference/theme/) it goes on with and why it is there. |
| The line | Every project in the work, the ones with more [weight](/rigger/reference/priority/) first: what is out, the version being built with its themes done and planned, the [alpha](/rigger/reference/milestone/#milestone-alpha) beside it, and how many questions wait for you in the [inbox](/rigger/reference/inbox/). A milestone with every theme done shows how many of its conditions are met instead. |

The first five are printed only when there is something in them. Without GitHub the rest is the same, and the checks are as they stood when it was last asked.

## At a desk

Where the work goes by [tickets](/rigger/guides/tickets/), the morning is of cards (v0.71.0): the order [`queue`](/rigger/reference/queue/#at-a-desk) gives them, then what waits for your answer, and the cards closed in the last seven days. A copy of the record that was not taken is said there first too. GitHub is not asked.

```console
$ rigger today
2026-12-28

Next: ACME-4131  Export drops the footer
  in hand · priority High · score 8
  webapp on fix/ACME-4131-footer
  next step, left 2026-12-28: Check the rtf by hand.

No card yet: `rigger task take <KEY>`
  ACME-4090  Locale of the invoice  In Progress · taken 2026-12-20

Waits for your answer: `rigger inbox`
  [3] ACME-4131 · Is the invoice in scope?

Closed in the last seven days
  2026-12-28  ACME-3990  Totals round twice
```

## JSON

A project is one row with everything about it; what is on its way or red is picked out of the rows. At a desk there are no projects in it, and `desk` has the cards.

<!-- json: today -->
| Field | Type | Meaning |
| --- | --- | --- |
| `date` | string | The day, `YYYY-MM-DD`. |
| `copies_missed` | array | The places the day's copy of the record [did not get to](/rigger/reference/backup/#a-copy-that-was-not-taken). |
| `copies_missed[]` | object | One of them. |
| `copies_missed[].place` | string | `beside` the record, or `elsewhere`: the [second place](/rigger/reference/backup/#the-second-place). |
| `copies_missed[].since` | string or null | When the last copy there was taken, in RFC 3339 UTC; `null` when none is known. |
| `copies_missed[].why` | string or null | What stopped the last that was tried; `null` when it could not be written down. |
| `desk` | object or null | The cards, at a desk; `null` where the work goes by projects. |
| `desk.order` | array | The cards to work on, in their order; the first is next. |
| `desk.order[]` | object | One card. |
| `desk.order[].card` | string | Its key. |
| `desk.order[].title` | string | Its title. |
| `desk.order[].status` | string | Its [status](/rigger/reference/task/#statuses). |
| `desk.order[].reason` | string | Why it comes where it does: `in-hand`, `unfinished`, `woke`, `begun` or `new`. |
| `desk.order[].worked_in` | array | The repositories it is worked in. |
| `desk.order[].worked_in[]` | object | One of them. |
| `desk.order[].worked_in[].project` | string | Its name. |
| `desk.order[].worked_in[].path` | string | Where it is. |
| `desk.order[].worked_in[].branch` | string or null | The card's branch there, when one is known. |
| `desk.order[].worked_in[].role` | string or null | What is done there, when it was said. |
| `desk.order[].priority` | string or null | The tracker's priority, when kasl knows the ticket. |
| `desk.order[].score` | number or null | The score kasl gives it. |
| `desk.order[].pinned` | boolean | Whether it is pinned in kasl. |
| `desk.order[].quiet_days` | integer | Whole days since anything was written or committed on it. |
| `desk.order[].next_step` | object or null | The line left for its next session. |
| `desk.order[].next_step.text` | string | The line. |
| `desk.order[].next_step.day` | string | The day it was left, `YYYY-MM-DD`. |
| `desk.order[].next_step.shipped_since` | array | Always empty: a card makes no releases. |
| `desk.order[].sitting` | object or null | The session open on it. |
| `desk.order[].sitting.since` | string | When it began, an RFC 3339 UTC moment. |
| `desk.order[].sitting.live` | boolean or null | Whether an assistant is at it; `null` when nothing can tell. |
| `desk.left_out` | array | Open cards with no turn. |
| `desk.left_out[]` | object | One of them. |
| `desk.left_out[].card` | string | Its key. |
| `desk.left_out[].title` | string | Its title. |
| `desk.left_out[].why` | string | Why, in a few words. |
| `desk.gone` | array | Open cards whose ticket is gone from the tracker. |
| `desk.gone[]` | object | One of them. |
| `desk.gone[].card` | string | Its key. |
| `desk.gone[].title` | string | Its title. |
| `desk.gone[].gone_at` | string | The day it went, `YYYY-MM-DD`. |
| `desk.trays` | array | Cards with files waiting in their [tray](/rigger/reference/tray/). |
| `desk.trays[]` | object | One of them. |
| `desk.trays[].card` | string | Its key. |
| `desk.trays[].files` | integer | How many files wait. |
| `desk.trays[].form_filled` | boolean | Whether something is written in the tray's form. |
| `desk.without_card` | array or null | Tickets in kasl's inbox with no card, those taken there first; `null` when kasl was not asked or did not answer. |
| `desk.without_card[]` | object | One ticket. |
| `desk.without_card[].key` | string | Its key. |
| `desk.without_card[].summary` | string | Its title in the tracker. |
| `desk.without_card[].status` | string | Its status there. |
| `desk.without_card[].taken_at` | string or null | When it was taken in kasl; `null` when nobody took it. |
| `desk.kasl_said` | string or null | Why kasl did not answer. |
| `desk.waiting` | array | The questions that wait for your answer. |
| `desk.waiting[]` | object | One of them. |
| `desk.waiting[].id` | integer | Its id, for `rigger resolve`. |
| `desk.waiting[].whose` | string | The card it is about, or the project. |
| `desk.waiting[].says` | string | Its first words. |
| `desk.closed` | array | The cards closed in the last seven days, the newest first. |
| `desk.closed[]` | object | One of them. |
| `desk.closed[].card` | string | Its key. |
| `desk.closed[].title` | string | Its title. |
| `desk.closed[].day` | string | The day it was closed, `YYYY-MM-DD`. |
| `projects` | array | Every project in the work, the heavier ones first. |
| `projects[]` | object | One of them. |
| `projects[].project` | string | Its name. |
| `projects[].kind` | string | `repo` or `folder`. |
| `projects[].weight` | integer | Its [weight](/rigger/reference/priority/). |
| `projects[].shipped` | object or null | The newest version that went out. |
| `projects[].shipped.version` | string | The version. |
| `projects[].shipped.title` | string or null | Its title. |
| `projects[].shipped.date` | string | The day it went out, `YYYY-MM-DD`. |
| `projects[].lately` | array | What went out in the last seven days, the newest first. |
| `projects[].lately[]` | object | One version. |
| `projects[].lately[].version` | string | The version. |
| `projects[].lately[].title` | string or null | Its title. |
| `projects[].lately[].date` | string | The day it went out, `YYYY-MM-DD`. |
| `projects[].release` | object or null | The release on its way. |
| `projects[].release.version` | string | The version. |
| `projects[].release.step` | string | `checking` - its commit is being checked, the tag comes after - or `publishing`. |
| `projects[].release.done` | integer or null | How many of the checks and builds of its commit have ended; `null` when GitHub said only that it is being published. |
| `projects[].release.total` | integer or null | How many there are. |
| `projects[].checks` | array | How the [checks of its branches](/rigger/reference/sync/#the-checks-of-the-branches) stood when GitHub was last asked, the main one first. |
| `projects[].checks[]` | object | One of them. |
| `projects[].checks[].standing` | string | `unchecked`, `running`, `green`, `cut-short` - none failed, and one was cancelled before it said anything - or `red`. |
| `projects[].checks[].branch` | string | The branch, as GitHub names it. |
| `projects[].checks[].main` | boolean | Whether it is the main one, and not `next`, where a milestone is built. |
| `projects[].checks[].commit` | string | The hash of its newest commit. |
| `projects[].checks[].subject` | string | That commit's subject. |
| `projects[].checks[].done` | integer | How many of its checks have ended. |
| `projects[].checks[].total` | integer | How many there are. |
| `projects[].checks[].unpassed` | array | Those that ended and did not pass. |
| `projects[].checks[].unpassed[]` | object | One of them. |
| `projects[].checks[].unpassed[].workflow` | string or null | The workflow it is a job of; `null` for a status another service set. |
| `projects[].checks[].unpassed[].job` | string | Its name. |
| `projects[].checks[].unpassed[].how` | string | `failed`, `cancelled` or `timed-out`. |
| `projects[].checks[].unpassed[].url` | string or null | Where to read about it. |
| `projects[].checks[].red_since` | string or null | Since when the branch has been red, in RFC 3339 UTC. It stays until its checks have all passed. |
| `projects[].checks[].read_at` | string | When GitHub was asked, in RFC 3339 UTC. |
| `projects[].assembled` | array | Versions with nothing left but their release, the first to go out first. |
| `projects[].assembled[]` | string | A version. |
| `projects[].gap_limit` | integer | With this many of them it [begins no other](/rigger/reference/queue/#the-gap); 0 sets no limit. |
| `projects[].stable` | object or null | The version being built on the stable line. |
| `projects[].stable.version` | string | The version. |
| `projects[].stable.title` | string or null | Its title. |
| `projects[].stable.done` | integer | How many of its themes are done. |
| `projects[].stable.themes` | integer | How many it has. |
| `projects[].stable.conditions` | object or null | What a milestone has to have met; `null` for a version that promises nothing. |
| `projects[].stable.conditions.met` | integer | How many are met. |
| `projects[].stable.conditions.of` | integer | How many there are. |
| `projects[].alpha` | object or null | The milestone built [beside the stable line](/rigger/reference/milestone/#milestone-alpha). |
| `projects[].alpha.version` | string | The version. |
| `projects[].alpha.title` | string or null | Its title. |
| `projects[].alpha.done` | integer | How many of its themes are done. |
| `projects[].alpha.themes` | integer | How many it has. |
| `projects[].alpha.conditions` | object or null | What a milestone has to have met; `null` for a version that promises nothing. |
| `projects[].alpha.conditions.met` | integer | How many are met. |
| `projects[].alpha.conditions.of` | integer | How many there are. |
| `projects[].milestone` | object or null | The next milestone, where none is being built; `null` when there is none. |
| `projects[].milestone.version` | string or null | Its number; `null` for one that waits [outside the plan](/rigger/reference/later/). |
| `projects[].milestone.title` | string or null | Its title. |
| `projects[].waiting` | array | What waits for the owner's word, by id: [`event`](/rigger/reference/event/) reads one, [`resolve`](/rigger/reference/resolve/) answers it. |
| `projects[].waiting[]` | integer | One id. |
| `next` | array | The first five turns of the [queue](/rigger/reference/queue/). |
| `next[]` | object | One turn: a project of the queue's `order`, and the theme it goes on with. |
| `next[].theme` | object or null | That theme; `null` when the turn is a release or a refactoring, or nothing is planned. |
| `next[].theme.title` | string | Its title; for a task in no theme, the task's first line. |
| `next[].theme.place` | integer | Which one of the version's themes it is, from 1. |
| `next[].theme.of` | integer | How many the version has. |
| `next[].project` | string | The project. |
| `next[].kind` | string | `repo` or `folder`. |
| `next[].weight` | integer | Its [weight](/rigger/reference/priority/). |
| `next[].reason` | string | Why it comes where it does: `unfinished`, `moved` or `turn`. |
| `next[].version` | string | The version the turn is about: the first that is assembled, or else the current stage; `unplanned` for a project left unfinished with no stage. |
| `next[].title` | string or null | That version's title, or `null`. |
| `next[].assembled` | integer | How many of its versions have nothing left but their release. |
| `next[].gap_limit` | integer | With this many of them it [begins no other](/rigger/reference/queue/#the-gap); 0 sets no limit. |
| `next[].then` | object or null | The stage it goes on with while those go out; `null` when none waits. |
| `next[].then.version` | string | The version. |
| `next[].then.title` | string or null | Its title. |
| `next[].then.open` | integer | How many of its themes are still to be done. |
| `next[].alpha` | object or null | The milestone it builds [beside its stable line](/rigger/reference/milestone/#milestone-alpha); `null` when there is none, or when it is what the turn is about. |
| `next[].alpha.version` | string | The version. |
| `next[].alpha.title` | string or null | Its title. |
| `next[].alpha.open` | integer | How many of its themes are still to be done. |
| `next[].unfinished` | object or null | What it holds that has not gone out, for `unfinished`; otherwise `null`. |
| `next[].unfinished.changed` | integer | Tracked files changed and not committed. |
| `next[].unfinished.untracked` | integer | Files git does not know and does not ignore. |
| `next[].unfinished.unpushed` | integer | Commits on no remote; none is counted in a repository with no remote. |
| `next[].unfinished.operation` | string or null | An operation git left halfway: `merge`, `rebase`, `cherry-pick`, `revert`, `bisect` or `am`. |
| `next[].unfinished.untagged` | array | The subjects of the features and fixes since the last release and the last closed task, whichever came later; oldest first. |
| `next[].unfinished.untagged[]` | string | One change's subject line. |
| `next[].unfinished.assembled` | string or null | The version whose every task is closed and that has no tag; `null` when none is that far. |
| `next[].unfinished.undelivered` | string or null | How the last release fell short of getting out, in a few words. |
| `next[].unfinished.checks` | array | The branches whose [checks](/rigger/reference/sync/#the-checks-of-the-branches) call for work: red, or cut short. |
| `next[].unfinished.checks[]` | string | One of them, in a few words. |
| `next[].unfinished.sitting` | string or null | When the sitting left open began. |
| `next[].unfinished.sitting_live` | boolean or null | Whether anyone is at that sitting: `true` while the [`go`](/rigger/reference/go/#who-is-at-a-sitting) or the assistant's `rigger mcp` that holds it runs, `false` once it has gone, `null` when nothing held it or no sitting is open. |
| `next[].moved` | array | Everything that asks for it to come first, while it stands, whatever `reason` says: the owner's word first, then its neighbours', each oldest first. Empty when nothing does. What a neighbour did moves it only once it has [waited its share](/rigger/reference/queue/#its-share), so a project whose `reason` is `turn` can have something here: what that turn takes up. |
| `next[].moved[]` | object | One of them. |
| `next[].moved[].id` | integer | The event's id: [`resolve`](/rigger/reference/resolve/) closes the owner's word or a neighbour's order by it. |
| `next[].moved[].head` | string | The line it is known by: the reason given, or what the neighbour did. |
| `next[].moved[].since` | string | The day it was recorded, as `YYYY-MM-DD`; empty for a neighbour's order its stage waits on. |
| `next[].moved[].by` | object or null | The neighbour whose doing it is; `null` for the owner's word. |
| `next[].moved[].by.project` | string | Who it is. |
| `next[].moved[].by.did` | string | `waits`, `broke` or `built`. |
| `next[].moved[].by.what` | string | The order, or the subject of the change. |
| `next[].waited` | integer | [Turns](/rigger/reference/queue/#a-turn) the line has had since this project's last one. |
| `next[].last_turn` | string or null | The day of its last [turn](/rigger/reference/queue/#a-turn), as `YYYY-MM-DD`; `null` if it never had one. |
| `next[].waiting` | integer | Its questions waiting on the owner. |
| `next[].refactor` | boolean | Its next turn is a [refactoring](/rigger/reference/refactor/) instead of a stage. |
| `next[].blockers` | array | What stopped its tag and is due [another look](/rigger/reference/go/#when-something-out-of-reach-stops-the-tag), oldest first: its turn begins there. |
| `next[].blockers[]` | object | One blocker. |
| `next[].blockers[].id` | integer | Its id; `rigger event` reads it whole and [`resolve`](/rigger/reference/resolve/) clears it. |
| `next[].blockers[].head` | string | The line it is known by. |
| `next[].blockers[].more` | integer | How many characters longer the whole is than `head`. |
| `next[].blockers[].since` | string | The day it was recorded, as `YYYY-MM-DD`. |
| `next[].blockers[].days` | integer | How many days it has stood. |
| `next[].blockers[].waits_for` | string | `owner` or `service`. |
| `next[].blockers[].look_again` | boolean | It waits for a service and nobody has looked for three days, so it no longer keeps the project out of the queue. |
| `next[].asked` | integer | The orders its neighbours placed with it, still open. |

## Related

- [`queue`](/rigger/reference/queue/) - the whole order, and the rule behind it
- [`inbox`](/rigger/reference/inbox/) - what waits for you, in full
- [`digest`](/rigger/reference/digest/) - what moved lately, five lines per project
