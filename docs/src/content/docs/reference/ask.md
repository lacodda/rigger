---
title: ask
description: Ask the owner something only they can settle, with the answers there are to choose from.
---

```
rigger ask <PROJECT> <TEXT> [--kind <KIND>] [--option <ANSWER>]... [--advice <TEXT>] [--opens <TEXT>]... [--due <DAY>] [--json]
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
| `--opens` | What an answer lets through: a version, a step of the work. Repeat for each. |
| `--due` | The day the answer is needed by. |

A text of several paragraphs comes through a pipe: `-` in its place reads standard input.

## Kinds

A choice is made in a minute and a week of use is not, so the inbox groups questions by what they ask:

| Kind | What it asks |
| --- | --- |
| `decide` | Choose, or say what they think. This is what a question is unless said otherwise. |
| `look` | Look at something and say whether it will do. A [mockup](/rigger/reference/theme/#theme-mockup) asks this by itself. |
| `give` | Give what only they have: a key, an account, money, a file. |
| `check` | Try something by hand that no check can try. |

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

## From an assistant

Over MCP it is `ask_owner`, which takes the same parts. A question does not reach the owner at once, so an assistant asks and goes on with what does not depend on the answer.

## JSON

The event that was recorded, as [`note`](/rigger/reference/note/#json) prints one.

<!-- json: ask -->
| Field | Type | Meaning |
| --- | --- | --- |
| `changed` | boolean | False when the question was there already and this added nothing to it. |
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
| `event.ask.put_off_until` | string or null | The day it comes back, as `YYYY-MM-DD`, while the owner has put it off. |

## Related

- [`inbox`](/rigger/reference/inbox/) - every question, across every project.
- [`resolve`](/rigger/reference/resolve/) - answering one, or putting it off.
- [`theme mockup`](/rigger/reference/theme/#theme-mockup) - asking for a look at a mockup.
- [`note`](/rigger/reference/note/) - what is recorded rather than asked.
