---
title: ask
description: Ask the owner something only they can settle, with the answers there are to choose from.
---

```
rigger ask <PROJECT|CARD> <TEXT> [--kind <KIND>] [--option <ANSWER>]... [--advice <TEXT>] [--opens <TEXT>]... [--at <PLACE>] [--due <DAY>] [--json]
```

A question is addressed to the owner. It waits in the [inbox](/rigger/reference/inbox/) and in the packet until [`rigger resolve`](/rigger/reference/resolve/) answers it, and the answer becomes a decision.

```console
$ rigger ask sample "Sign the archives?" --option "Pay for a key" --option "Live with the warning" \
    --advice "the warning, until people come" --opens "the installer of v0.9.0" --due friday
Asked the owner about sample [7]; it waits in the inbox until answered
  due 2026-09-25
```

Only the text is needed. The rest is what makes a question quick to answer: the owner sees it in the list and picks an answer there, without opening anything.

| Part | What it says |
| --- | --- |
| `--kind` | What is asked of the owner, below. |
| `--option` | An answer to choose from, in a few words; repeat for each. They are numbered in the order given. |
| `--advice` | Which one you would take, and why. |
| `--opens` | What an answer lets through: a version, a step of the work. Repeat for each. An answer to such a question waits to be [taken up](/rigger/reference/resolve/#what-an-answer-opens). |
| `--at` | Where the owner has to be to answer it, [below](#where-it-is-answered). |
| `--due` | The day the answer is needed by. |

A text of several paragraphs comes through a pipe: `-` in its place reads standard input.

A question about a [ticket](/rigger/reference/task/#named-where-a-project-is) is asked by its key (v0.71.0): it waits in the packet of that card, the inbox lists it under the key, and the answer is a decision on the card.

## Kinds

A choice is made in a minute and a week of use is not, so the inbox groups questions by what they ask:

| Kind | What it asks |
| --- | --- |
| `decide` | Choose, or say what they think. This is what a question is unless said otherwise. |
| `look` | Look at something and say whether it will do. A [mockup](/rigger/reference/theme/#theme-mockup) asks this by itself. |
| `give` | Give what only they have: a key, an account, money, a file. |
| `check` | Try something by hand that no check can try. |

## Where it is answered

Some questions cannot be answered from the list: the installer is to be tried on the machine at work, the colour looked at on a second display. `--at` names that place, a word or two (v0.68.0):

```console
$ rigger ask sample "Does the installer run on the locked-down machine?" --kind check --at "work machine"
Asked the owner about sample [14]; it waits in the inbox until answered
  at work machine, where sample waits already with [9]
```

The [inbox](/rigger/reference/inbox/#in-one-place) keeps the questions of one place together, whoever asks them, and gives them whole to whoever is there. A place is known by its name, whatever the case of its letters; the first question asked in a new one names the places there are, so that one place does not go by two names.

## The day it is due

`--due` takes a date, `today`, `tomorrow`, `+3d`, or a weekday meaning the coming one (today included). Once the day has gone by, the question is called **overdue** wherever it is shown: in its line of the inbox, and in the packet as `(overdue since 2026-09-25)`. For a person at a terminal the word is also red; in a pipe it is just the word. The day itself is not overdue: a question due today can still be answered on time.

## Asking again

The same text is the same question. Asked again it is not a second copy: the parts named this time are given to the one already waiting, and the others stay.

```console
$ rigger ask sample "Sign the archives?" --due monday
[7] waits in the inbox already, and says more now
  due 2026-09-28
```

A day that is not a day, or an option said twice, is refused before anything is written.

Asked in other words it is a second question, and two of them are answered no sooner than one. So a new question that is about the same thing as one its project has waiting is told so (v0.68.0):

```console
$ rigger ask sample "Does the installer replace a running copy? Try v0.42.0."
Asked the owner about sample [21]; it waits in the inbox until answered
  asked already, and waiting still:
  [18] sample · 2026-10-29 · question · Does the installer replace a copy that is running?
  one question is answered sooner than two: `rigger correct 18 -` puts it all into one, and `rigger resolve 21 --into 18` closes the other
```

What the questions share is told by their rarer words, so the first few dozen questions and decisions of a record pass without a word. What a question says beside its text is put right with [`correct`](/rigger/reference/correct/#a-question).

## From an assistant

Over MCP it is `ask_owner`, which takes the same parts. A question does not reach the owner at once, so an assistant asks and goes on with what does not depend on the answer.

## JSON

The event that was recorded, as [`note`](/rigger/reference/note/#json) prints one, and the questions about the same thing that wait already.

<!-- json: ask -->
| Field | Type | Meaning |
| --- | --- | --- |
| `changed` | boolean | False when the question was there already and this added nothing to it. |
| `known` | array | The open questions of the project about the same thing, the nearest first; empty when the question was there already. |
| `known[]` | object | One of them. |
| `known[].id` | integer | Its id. |
| `known[].project` | string | The project that asked it. |
| `known[].kind` | string | `question`. |
| `known[].day` | string | The day it was asked, `YYYY-MM-DD`. |
| `known[].says` | string | What it says, in one line. |
| `event` | object | The event, whole. |
| `event.id` | integer | Its id, as the packet prints it in brackets. |
| `event.project` | string | The name of its project. |
| `event.card` | string or null | The key of the card it was written against; null for a project. |
| `event.task` | integer or null | The id of the line of a plan it is about; null when that is not said. |
| `event.kind` | string | Its kind: `decision`, `finding`, `pitfall`, `change`, `question`, `wish`, `answered`, `sorted` and the rest. |
| `event.body` | string | The whole text. |
| `event.created_at` | string | The moment it was recorded, in RFC 3339 UTC. |
| `event.principle` | string or null | The principle a decision stands on. |
| `event.asked_by` | string or null | The project that asked for a wish. |
| `event.due` | string or null | The day a question is due, as `YYYY-MM-DD`. |
| `event.commit_hash` | string or null | The commit a change was read from, whole; null for what a person wrote. |
| `event.waits_for` | string or null | Whom a [blocker](/rigger/reference/go/#when-something-out-of-reach-stops-the-tag) waits for, `owner` or `service`; null for anything else. |
| `event.ask` | object or null | What a [question](/rigger/reference/ask/) asks of the owner, open or answered; null for anything else. |
| `event.ask.kind` | string | What it asks: `decide`, `look`, `give` or `check`. |
| `event.ask.options` | array | The answers to choose from; empty when it is answered in words. |
| `event.ask.options[]` | string | One answer. Its number is its place, counted from 1. |
| `event.ask.advice` | string or null | Which answer the assistant would take, and why. |
| `event.ask.opens` | array | What an answer lets through. |
| `event.ask.opens[]` | string | One thing. |
| `event.ask.place` | string or null | Where the owner has to be to answer it; null for one that can be answered anywhere. |
| `event.ask.also_asks` | array | The questions [put into](/rigger/reference/resolve/#put-into-another) this one. |
| `event.ask.also_asks[]` | integer | The id of one. |
| `event.ask.put_off_until` | string or null | The day it comes back, as `YYYY-MM-DD`, while the owner has put it off. |

## Related

- [`inbox`](/rigger/reference/inbox/) - every question, across every project.
- [`resolve`](/rigger/reference/resolve/) - answering one, or putting it off.
- [`theme mockup`](/rigger/reference/theme/#theme-mockup) - asking for a look at a mockup.
- [`note`](/rigger/reference/note/) - what is recorded rather than asked.
