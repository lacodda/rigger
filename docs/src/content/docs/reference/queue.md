---
title: queue
description: What comes next - every project in the order it gets a turn, the reason for each place, and how to move one to the front.
---

```
rigger queue [PROJECT|CARD] [--json]
rigger queue --ahead [TURNS]
rigger queue first <PROJECT> [--why <TEXT>]
rigger queue back <PROJECT>
```

Every project in the work, in the order it gets a turn. The first is what to take up now, with its stage and the reason it is first; the rest wait behind it by the same rule; the projects the rule does not consider are listed apart. `rigger` with no command prints the same thing.

```console
$ rigger queue
Next: widget  v0.2.0 · Plugins
  not finished: 1 change since the last release
  1 question waits on the owner · 1 order from neighbours

Then
  sample  v0.2.0  no turn yet at weight 2
  gadget  v1.0.0  waited 3 turns at weight 1

Left out
  archive  weight 0 - worked on when asked

Pairs out of step
  widget v0.2.0 shipped without gadget v0.2.0
```

[`rigger go`](/rigger/reference/go/) takes the same answer and starts your assistant on it.

One project alone is shown with its place, and `--json` then holds that one in `order` or `left_out`:

```console
$ rigger queue gadget
gadget  v0.4.0 · Colours
  3 of 5 in the queue
  its turn: 7 turns since its last, at weight 3
```

## A turn

A turn is one theme: a task of the current version, or the few that belong together, closed and pushed (v0.55.0; until then a turn was a release). The project then goes to the back of the line, whether or not its version is out, and nothing has to be forced past it. The turn that closes the version's last task makes the release as well.

- What was committed for a closed task is covered by it, up to the end of the sitting it was closed in.
- A sitting is one turn, however many tasks it closed and whatever it released: a long one does not make everyone else's wait look long.
- A release is a turn on its own when no task was closed for it - a version planned without tasks, a tag made by hand.
- A folder makes no releases: every sitting in it is a turn.

## The rule

An order of reasons. The first reason that holds for a project is its reason, and a project with a stronger reason comes before every project with a weaker one:

| Reason | Holds when | Within it, first |
| --- | --- | --- |
| `unfinished` | a turn begun and not over: work not committed or not pushed, an operation git left halfway, a feature or a fix that no closed task and no release covers, a version with every task closed and no tag, a release that did not get out, a [branch that is red or cut short](/rigger/reference/sync/#the-checks-of-the-branches), a sitting left open | the one waiting longest |
| `moved` | something asked for it to come first, and it has not shipped since: the owner's word or a neighbour's stage waiting on it at once, what a neighbour did once it has [waited its share](#its-share) | the one moved longest ago |
| `turn` | nothing presses | the highest `(waited + 1) * weight` |

For a `turn`, `waited` is how many [turns](#a-turn) the line has had since this project's last one, and `weight` is what [`priority`](/rigger/reference/priority/) says.

The count is in turns, not days, so nothing here is tied to a date: a fortnight off changes nothing about whose turn it is. And the formula gives each project exactly its weight's share of the turns, spaced evenly - weight 3 comes round three times as often as weight 1. A release made by hand counts as a turn.

The order is worked out from the record each time and never stored. There is no list to fall out of step: change a weight and the order has changed, close a task and that was its turn.

**`unfinished` is what stops the line.** While a turn is not over, the next project does not start: [`go`](/rigger/reference/go/) comes back to this one, and only `--force` walks past it. It reads what is true of the repository and the record, not what any sitting knew: a feature no task was closed over is work begun, and a version with every task closed is a release somebody still has to make. A version in the middle of its tasks is neither, and holds nobody up. A commit that is neither a feature nor a fix - docs, a chore - waits for the next tag without holding anything up, and a stash is not counted. A release is asked after only when nothing speaks for it: one the release engine or GitHub reported is taken at its word, and a tag nothing has reported is looked for on the remote. A sitting left open says whether anyone is [at it](/rigger/reference/go/#who-is-at-a-sitting): `a sitting at work since …` while the assistant `go` started runs, `… by an assistant that has gone` once it does not.

### The gap

A version whose every task is closed is **assembled**: nothing is left of it but its release. The turn is that release, and the queue names what comes after it, because the next version can begin while the machines are at work on this one:

```console
$ rigger queue
Next: widget  v0.2.0 · Plugins
  not finished: every task of v0.2.0 is closed and it has no tag
  while it goes out: v0.3.0 · Themes
```

The gap is how many of a project's versions are assembled and not out. At two (`gap.limit` in [`config`](/rigger/reference/config/)) no other begins: a project that went on building would pile up versions nobody has seen. The queue and the [packet](/rigger/reference/context/) say so, and name the work there is meanwhile, most useful first:

1. the release itself: read its checks, fix what is red, run again what got no machine;
2. a walk through what waits, as the person who will use it;
3. its notes, docs and pictures;
4. mockups, wishes and questions for what follows;
5. another project from the queue;
6. a refactoring that is due.

A milestone built as the [alpha](/rigger/reference/milestone/#milestone-alpha) is not counted. The queue shows it beside the stable line's stage.

**A blocker is the way past something out of reach.** A project waiting on the outside world would otherwise stop every other. [`rigger note --kind blocker`](/rigger/reference/note/) takes it out of the queue with that as its reason, until [`resolve`](/rigger/reference/resolve/) clears it or a later release settles it.

It says whom it waits for (v0.55.0), because the two end differently. What waits for a **service** - a pipeline, somebody else's server - ends without telling anyone, so after three days the project comes back to its place in the queue, and its turn begins by looking again. What waits for the **owner** does not end by itself: the project stays out, and the blocker stands in the [inbox](/rigger/reference/inbox/#what-waits-for-you-and-holds-a-tag) with the tag it holds. Either way the queue says how long it has stood, in red from the third day for a person at a terminal:

```console
$ rigger queue
Next: widget  v0.21.0 · Search
  look again at what stopped it 27 days ago: The runner is down [7]; not finished: 1 change since the last release

Left out
  gadget  blocked for 44 days, waits for the owner: A month of daily use [9]
```

A release settles what was said while it was on its way, too. Whether a commit is in a release goes by the commit its tag points at; whether a blocker - or the owner asking for it first - was settled by a release goes by when the release got out: the [release engine's word](/rigger/reference/note/) that it went out, where that came after the commit. A blocker said while the CI of the release commit was red, and before the tag, is what that release got past. With no word from the engine, the commit's moment is all there is.

**Questions do not take a project out.** A question to the owner does not stop a stage, so it does not stop the queue either; the questions waiting, and the orders [neighbours](/rigger/reference/link/) placed, are counted on the line.

## Git is read first

Before choosing, `queue` reads every repository in the work as [`sync`](/rigger/reference/sync/) does - tags and changes, without asking GitHub - so the reason stands on today's commits, not on the last sitting's. A repository that does not read is named at the end, and its facts are as of the last time it did.

## Left out

| Why | Meaning |
| --- | --- |
| `blocked` | something out of reach stops its tag: the [blocker](/rigger/reference/go/#when-something-out-of-reach-stops-the-tag) is named beside it, with how long it has stood and whom it waits for |
| `out` | its weight is 0: worked on when asked |
| `put-down` | every open task of everything planned is frozen or asleep |

A project with nothing planned is in the queue: its turn is what plans it, as [`tail`](/rigger/reference/tail/) says. A project set aside on purpose stays out, and so does whatever it was left holding.

## Pairs out of step

After the projects, the queue prints what [`rigger link drift`](/rigger/reference/link/#drift) prints: the [pairs](/rigger/reference/link/) whose halves have parted company. A pair belongs to no single project, so no screen that reads one project at a time would ever show it.

## At a desk

Where the work goes by tickets - a [profile](/rigger/reference/profile/) of the kind `tickets` - one repository is in three of them at once, and what comes next is a card (v0.71.0). The same command, `rigger` with no word, and the `queue` tool show the cards:

```console
$ rigger queue
Next: ACME-4131  Export drops the footer
  in hand · priority High · score 8
  webapp on fix/ACME-4131-footer
  next step, left 2026-12-28: Check the rtf by hand.

Then
  ACME-4200  Import skips empty rows  not begun · priority Medium · score 5

Not in the order
  ACME-3100  Old import dialog  set aside: the vendor has to answer first
  ACME-3500  Slow first page    asleep until 2027-01-05

The ticket is closed or somebody else's, and the card is open: `rigger task close <KEY>`
  ACME-4001  Login page logo  gone 2026-12-26

No card yet: `rigger task take <KEY>`
  ACME-4090  Locale of the invoice          In Progress · taken 2026-12-20
  ACME-4212  The report header wraps on A4  Open
```

The first reason that holds for a card is its reason:

| Reason | Holds when |
| --- | --- |
| `in-hand` | it is the [card in hand](/rigger/reference/task/#making-and-keeping-a-card) |
| `unfinished` | a session on it was left open |
| `woke` | it slept, and its day has come |
| `begun` | there is work in it: it is `active` |
| `new` | nothing has been done about it |

Within one reason a ticket pinned in kasl comes first, then the higher score kasl gives it, then the one that has been quiet the longest. Git is read before the order is made, so a branch begun a minute ago counts. Kasl is asked for its inbox; without it the order is of the cards alone.

A frozen card, one that sleeps and one handed to somebody else are left out, each with its reason. A ticket that is gone from the tracker and one that has no card yet are not in the order: they are named, with the command that settles them.

`rigger queue <KEY>` says where one card stands. A project has no turn here, so `queue first`, `queue back`, `queue --ahead` and [`priority`](/rigger/reference/priority/) are refused: to put a ticket first, take it in hand with `rigger task open <KEY>`.

## `queue first`

```
rigger queue first <PROJECT> [--why <TEXT>]
```

Puts a project first until its next release.

```console
$ rigger queue first gadget --why "the owner asked"
gadget comes first until its next release: the owner asked
```

It is recorded as an event of the kind `moved`, with the reason as its first line, and it stays open until the project's next turn. [`rigger resolve`](/rigger/reference/resolve/) closes it earlier; its kind then becomes `returned`. A project that was out or put down comes back into the queue when it is moved up: asking for it is enough. Only an `unfinished` project still comes before it.

## `queue back`

```
rigger queue back <PROJECT>
```

Puts it back in its turn.

```console
$ rigger queue back gadget
gadget is back in its turn.
```

## Over MCP

The same answer is the [`queue` tool](/rigger/reference/mcp/#tools), so an assistant told to get on with the line, with no project named, asks the record which one and then reads that project's [`context`](/rigger/reference/context/). At a desk the tool prints the cards.

## The JSON is a contract

Every field is named here, and the test suite fails when the JSON prints one this page does not name. `queue first` and `queue back` print the queue as it now stands, in the same shape. Every item of `order` has one shape. At a desk `order` and the rest are empty, and `desk` has the cards.

<!-- json: queue, queue first, queue back -->
| Field | Type | Meaning |
| --- | --- | --- |
| `order` | array | Every project that gets a turn, in the order it gets it; the first is next. |
| `order[]` | object | One project. |
| `order[].project` | string | The project. |
| `order[].kind` | string | `repo` or `folder`. |
| `order[].weight` | integer | Its [weight](/rigger/reference/priority/). |
| `order[].reason` | string | Why it comes where it does: `unfinished`, `moved` or `turn`. |
| `order[].version` | string | The version the turn is about: the first that is assembled, or else the current stage; `unplanned` for a project left unfinished with no stage. |
| `order[].title` | string or null | That version's title, or `null`. |
| `order[].assembled` | integer | How many of its versions have nothing left but their release. |
| `order[].gap_limit` | integer | With this many of them it [begins no other](#the-gap); 0 sets no limit. |
| `order[].then` | object or null | The stage it goes on with while those go out; `null` when none waits. |
| `order[].then.version` | string | The version. |
| `order[].then.title` | string or null | Its title. |
| `order[].then.open` | integer | How many of its themes are still to be done. |
| `order[].alpha` | object or null | The milestone it builds [beside its stable line](/rigger/reference/milestone/#milestone-alpha); `null` when there is none, or when it is what the turn is about. |
| `order[].alpha.version` | string | The version. |
| `order[].alpha.title` | string or null | Its title. |
| `order[].alpha.open` | integer | How many of its themes are still to be done. |
| `order[].unfinished` | object or null | What it holds that has not gone out, for `unfinished`; otherwise `null`. |
| `order[].unfinished.changed` | integer | Tracked files changed and not committed. |
| `order[].unfinished.untracked` | integer | Files git does not know and does not ignore. |
| `order[].unfinished.unpushed` | integer | Commits on no remote; none is counted in a repository with no remote. |
| `order[].unfinished.operation` | string or null | An operation git left halfway: `merge`, `rebase`, `cherry-pick`, `revert`, `bisect` or `am`. |
| `order[].unfinished.untagged` | array | The subjects of the features and fixes since the last release and the last closed task, whichever came later; oldest first. |
| `order[].unfinished.untagged[]` | string | One change's subject line. |
| `order[].unfinished.assembled` | string or null | The version whose every task is closed and that has no tag; `null` when none is that far. |
| `order[].unfinished.undelivered` | string or null | How the last release fell short of getting out, in a few words. |
| `order[].unfinished.checks` | array | The branches whose [checks](/rigger/reference/sync/#the-checks-of-the-branches) call for work: red, or cut short. |
| `order[].unfinished.checks[]` | string | One of them, in a few words. |
| `order[].unfinished.sitting` | string or null | When the sitting left open began. |
| `order[].unfinished.sitting_live` | boolean or null | Whether anyone is at that sitting: `true` while the [`go`](/rigger/reference/go/#who-is-at-a-sitting) or the assistant's `rigger mcp` that holds it runs, `false` once it has gone, `null` when nothing held it or no sitting is open. |
| `order[].moved` | array | Everything that asks for it to come first, while it stands, whatever `reason` says: the owner's word first, then its neighbours', each oldest first. Empty when nothing does. What a neighbour did moves it only once it has [waited its share](#its-share), so a project whose `reason` is `turn` can have something here: what that turn takes up. |
| `order[].moved[]` | object | One of them. |
| `order[].moved[].id` | integer | The event's id: [`resolve`](/rigger/reference/resolve/) closes the owner's word or a neighbour's order by it. |
| `order[].moved[].head` | string | The line it is known by: the reason given, what the owner's answer opens, or what the neighbour did. |
| `order[].moved[].since` | string | The day it was recorded, as `YYYY-MM-DD`; empty for a neighbour's order its stage waits on. |
| `order[].moved[].by` | object or null | The neighbour whose doing it is, in parts: what `head` says in one line. `null` for the owner's word and the owner's answer. |
| `order[].moved[].by.project` | string | Who it is. |
| `order[].moved[].by.did` | string | `waits`: its stage waits on an order this project holds; `broke`: it released a change that breaks what this one uses; `built`: it built and released what this one ordered. |
| `order[].moved[].by.what` | string | The order, or the subject of the change. |
| `order[].waited` | integer | [Turns](#a-turn) the line has had since this project's last one. |
| `order[].last_turn` | string or null | The day of its last [turn](#a-turn), as `YYYY-MM-DD`; `null` if it never had one. |
| `order[].waiting` | integer | Its questions waiting on the owner. |
| `order[].refactor` | boolean | Its next turn is a [refactoring](/rigger/reference/refactor/) instead of a stage. |
| `order[].blockers` | array | What stopped its tag and is due [another look](/rigger/reference/go/#when-something-out-of-reach-stops-the-tag), oldest first: its turn begins there. |
| `order[].blockers[]` | object | One blocker. |
| `order[].blockers[].id` | integer | Its id; `rigger event` reads it whole and [`resolve`](/rigger/reference/resolve/) clears it. |
| `order[].blockers[].head` | string | The line it is known by. |
| `order[].blockers[].more` | integer | How many characters longer the whole is than `head`. |
| `order[].blockers[].since` | string | The day it was recorded, as `YYYY-MM-DD`. |
| `order[].blockers[].days` | integer | How many days it has stood. |
| `order[].blockers[].waits_for` | string | `owner` or `service`. |
| `order[].blockers[].look_again` | boolean | It waits for a service and nobody has looked for three days, so it no longer keeps the project out of the queue. |
| `order[].asked` | integer | The orders its neighbours placed with it, still open. |
| `left_out` | array | The projects the rule does not consider. |
| `left_out[]` | object | One of them. |
| `left_out[].project` | string | The project. |
| `left_out[].why` | string | `blocked`, `out` or `put-down`. |
| `left_out[].blocker` | object or null | What blocks it, for `blocked`; the oldest of those that keep it out. |
| `left_out[].blocker.id` | integer | Its id; `rigger event` reads it whole and [`resolve`](/rigger/reference/resolve/) clears it. |
| `left_out[].blocker.head` | string | The line it is known by. |
| `left_out[].blocker.more` | integer | How many characters longer the whole is than `head`. |
| `left_out[].blocker.since` | string | The day it was recorded, as `YYYY-MM-DD`. |
| `left_out[].blocker.days` | integer | How many days it has stood. |
| `left_out[].blocker.waits_for` | string | `owner` or `service`. |
| `left_out[].blocker.look_again` | boolean | It waits for a service and nobody has looked for three days, so it no longer keeps the project out of the queue. |
| `unread` | array | The projects whose git did not read. |
| `unread[]` | string | One project's name. |
| `parted` | array | The pairs out of step, in the shape `link drift` prints; one row per pair. |
| `parted[]` | object | One pair out of step. |
| `parted[].drift` | string | `shipped-alone` when one half has a tag and the other has not, `run-ahead` when one half is two or more versions past the other. |
| `parted[].ahead` | object | The end that shipped or went on ahead. |
| `parted[].ahead.project` | string | The name of the project at this end. |
| `parted[].ahead.version` | string | The version anchored on this end, as the record spells it; null when none is. |
| `parted[].ahead.shipped` | boolean | Whether that version has a tag; null when no version is anchored. |
| `parted[].behind` | object | The end left behind. |
| `parted[].behind.project` | string | The name of the project at this end. |
| `parted[].behind.version` | string | The version anchored on this end, as the record spells it; null when none is. |
| `parted[].behind.shipped` | boolean | Whether that version has a tag; null when no version is anchored. |
| `parted[].versions` | integer or null | The versions between the two ends for `run-ahead`; null for `shipped-alone`. |
| `parted[].note` | string or null | The note the link was recorded with. |
| `desk` | object or null | The cards, [at a desk](#at-a-desk); `null` where the work goes by projects. |

The fields of `desk`:

<!-- json: queue -->
| Field | Type | Meaning |
| --- | --- | --- |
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

Fields may be added; none is renamed or removed without a major version.

## `--ahead`

The same rule played forward, 40 turns unless you say: who comes when, and on which stage. This is the schedule, in places in a queue rather than in dates.

```console
$ rigger queue --ahead 6
1  widget  v0.3.0       Plugins  (unfinished)
2  gadget  v1.2.0       Search   (ships)
3  sample  refactoring           (refactor)
4  widget  v0.3.0       Plugins  (ships)
5  gadget  v1.3.0       Export   (grow)
6  widget  v0.4.0       Themes
```

Each turn is assumed to close one [theme](/rigger/reference/theme/) of the stage, the last of them to make its release - `ships` - and nothing else to change; a stage with no tasks written is one turn. So it is a forecast and says no more than that: a turn that closed three, a changed weight or a neighbour's breaking change redraws it, which is the point of working it out rather than keeping it. The notes say what a turn is besides a stage: `unfinished` and `moved` go first, once, and a project in its turn with something a neighbour did comes `moved` at the turn it has [waited its share](#its-share); `refactor` takes the turn instead of a stage; `grow` is where the [plan](/rigger/reference/tail/) would be short enough that the turn starts by growing it. A plan that has run out shows `unplanned`. The forecast is of the stable line: a milestone built as the [alpha](/rigger/reference/milestone/#milestone-alpha) is not played.

<!-- json: queue -->
| Field | Type | Meaning |
| --- | --- | --- |
| `ahead` | array | The turns ahead, in order. |
| `ahead[]` | object | One turn. |
| `ahead[].turn` | integer | Its number, from 1. |
| `ahead[].project` | string | Who takes it. |
| `ahead[].version` | string | The stage it would be on by then; `refactoring`, or `unplanned` when the plan has run out. |
| `ahead[].title` | string or null | That stage's title. |
| `ahead[].note` | string or null | `unfinished`, `moved`, `refactor`, `grow`, or `null`. |
| `ahead[].ships` | boolean | It closes the last of its stage, so it makes the release. |

## Moved up

A project can come before its turn, and it gets no more turns for being moved than its weight gives it. Four things move one, each settled without anyone having to remember it:

| What | Moves it | Settled by |
| --- | --- | --- |
| `rigger queue first` - the owner's word | at once | its next release, or `queue back` |
| A neighbour's order it holds, placed with [`wish --waits`](/rigger/reference/note/): that stage cannot go on without it | at once | resolving the order |
| An answer of the owner's that [opens something](/rigger/reference/resolve/#what-an-answer-opens) | once it has waited its share | taking the answer up |
| A release of something it [builds against](/rigger/reference/link/#what-a-project-builds-against) with a breaking change to a package it uses, since its own last release | once it has waited its share | its next release |
| An order of its own, [built](/rigger/reference/resolve/) and released, since its own last release | once it has waited its share | its next release |

An ordinary release of a library moves nobody: its users take it up in their own turn. Only the owner's word brings back a project at weight 0 or put down; the others leave it where it is.

### Its share

A project has waited its share once `(waited + 1) * weight` reaches the weight of the whole order - the sum of the weights of every project in it, leaving out what is left out. That is the point at which the formula's own turn comes round: at weight 2 in an order weighing 37, after 18 turns. Until then, what its neighbours did is named on its line - `waited 2 of 18 turns before moving up: widget broke what it uses: feat: rename a field [31]` - and the project stays in its turn; from then, it comes before every project in its turn, however long those have waited.

Without the share, a break would buy a turn. A stage breaks something whenever it has to, so two projects that draw on each other would move each other up after every release and hand the line back and forth while everything else waited. With it, they come round as their weights say and take up what broke in that turn. The owner's word and a stage that cannot go on are not shares of anything, so they do not wait for one.

A breaking release reaches through the packages it changed. A breaking commit moves a project only when it changed a file of a package that project uses - a file in the package's [directory](/rigger/reference/link/#what-a-project-builds-against), and in no package nested deeper inside it. So `feat(release)!` in one crate of a workspace moves the users of that crate and not the users of its neighbour, and what the commit changed beside every package - its docs, its CI - moves nobody. A [tie](/rigger/reference/link/) in the record names no package; it reaches through [what it says its project reads](/rigger/reference/link/#what-a-consumer-reads) - a commit scope, or a path of the supplier's repository - and through all of the supplier when it names nothing. A tie whose reading is [still to come](/rigger/reference/link/#a-reading-still-to-come) is reached by nothing. A commit with no scope reaches every scope a tie names, and a commit whose changes cannot be read reaches what it might have changed, since a break missed costs more than a turn spent finding nothing to do.

All of it is named. The screen gives the first thing, with the id [`rigger event`](/rigger/reference/event/) reads it whole by, and counts the rest - `moved up: the owner asked [27] (and 2 more)` - and `order[].moved` has every one, so a note with nothing to do in it cannot hide a release that broke the build. The id alone is enough: what a neighbour broke is the neighbour's event, and `rigger event` does not ask whose it is.

Being unfinished comes before being moved up, and does not hide it. [`rigger go`](/rigger/reference/go/) opens a sitting before it starts your assistant, so a project moved up reads as `unfinished` from the moment its turn begins; the screen then says both - `; moved up: …`, or `; to take up: …` for what has not waited its share - and `order[].moved` still names everything that asked for it. The assistant's first message says the same: a project moved up hears that it comes before its turn, and one in its turn with something a neighbour did hears that something is left for it to take up.

`queue back` takes back only the owner's word. What a neighbour did stays, and the answer says where that leaves the project: still moved up, or back in its turn and how far it has got towards its share.

## Related


- [`priority`](/rigger/reference/priority/) - the weight that sets how often a project comes round.
- [`go`](/rigger/reference/go/) - the same answer, with your assistant started on it.
- [`resolve`](/rigger/reference/resolve/) - closes a request to come first, or a blocker.
- [`link`](/rigger/reference/link/) - the pairs whose drift the queue ends with.
- [`context`](/rigger/reference/context/) - what to read once the project is chosen.
