---
title: note
description: Record a decision, a finding, a pitfall, a change or the next step.
---

```
rigger note <PROJECT|CARD> <TEXT> [--kind <KIND>] [--principle <NAME>]
rigger note <PROJECT> [<TEXT>] --kind shipped --tag <TAG> [--release] [--registry <NAME>]... [--installed] [--deployed]
rigger wish <PROJECT> <TEXT> [--from <PROJECT>]
```

Records an event against a project. This is how the record grows during a session, instead of by editing markdown afterwards. An assistant does the same through the [MCP server](/rigger/reference/mcp/); this is the door for the owner and for scripts.

```console
$ rigger note sample "The parser must take hubs as they are." --kind finding
Recorded a finding for sample [9]

$ rigger note sample "Ship the importer next." --kind next
Set the next step for sample; the next session starts from it
```

A text of several paragraphs comes through a pipe: `-` in its place reads standard input, here and in `wish`, `task note` and [`resolve`](/rigger/reference/resolve/) (v0.54.0). An empty text is refused.

```console
$ rigger note sample --kind decision - < why.md
Recorded a decision for sample [10]
```

## Kinds

| Kind | What it is for |
| --- | --- |
| `decision` | a decision and the reason behind it |
| `finding` | something learnt about the code or the domain |
| `pitfall` | a trap worth remembering |
| `change` | something that changed in the product |
| `next` | the one line the next session starts from |
| `state` | one line for the hub's state block: where things stand after this sitting |
| `plan` | a step of the plan of edits, for a [card](/rigger/reference/task/) |
| `blocker` | what stops the tag and is out of reach: the [queue goes on without the project](/rigger/reference/go/#when-something-out-of-reach-stops-the-tag) until it is cleared (v0.34.0); `--waits-for owner` or `service` says who ends it (v0.55.0) |
| `shipped` | a release, as the release engine made it (v0.23.0) |

A [card](/rigger/reference/task/#named-where-a-project-is) is named in place of a project by its key, an alias or its id (v0.71.0): `rigger note ACME-4131 "…" --kind decision` is `rigger task note ACME-4131 …` in other words. Its packet reads these back by kind. `state`, `blocker` and `shipped` are a project's, and are refused for a card.

What only the owner can settle is not a note: it is asked with [`rigger ask`](/rigger/reference/ask/).

`finding` is the default. Decisions, findings, pitfalls and changes appear under **Recent** in the [context packet](/rigger/reference/context/); the newest `next` becomes its **Next step** and is not repeated among the events.

`state` is not an event. It goes to the top of the README's «Состояние» block, which [`export`](/rigger/reference/export/) writes from the record - the one line the old ritual asked for whenever the state shifted, now with somewhere to go once the hub is generated:

```console
$ rigger note sample "**v0.2.0 shipped.** The second stage is closed." --kind state
Added a state line for sample; `rigger export` writes it into the README
```

Written while a [sitting](/rigger/reference/session/) is open, the line belongs to it, as an event does, and the sitting's diary entry says it under **Где стоит.**, beside the work that followed. A line read back from a hub keeps the sitting it was written in.

## What was written about the same before

A trap is written down so that nobody falls into it again, and somebody does, often in the project next door. Nobody searches for what they do not know is there. So a finding or a pitfall is held against every finding, pitfall and decision of the record, and what says the same is named at once (v0.65.0):

```console
$ rigger note sample "gh run list -c accepts only the full hash; a short one gives an empty list" --kind pitfall
Recorded a pitfall for sample [214]
  written about the same before; `rigger event <id>` reads one whole:
  [97] widget · 2026-10-07 · pitfall · `gh run list --commit` takes the full hash only: given a short one it answers with an…
```

It is written down all the same; what to do about a lesson learnt twice is for whoever learnt it - a check, a rule of the line, a word in the tool's own message. [`rigger find --again`](/rigger/reference/find/#lessons-met-again) lists every one of them.

A decision is held against decisions only: taken again, it is one that was kept to or one that changed, and either way the earlier one is worth reading. What was written the same day is not named - a sitting writes about one thing in parts. Nor is anything while the record holds fewer than forty such texts: which words are rare is not known yet, and everything resembles everything.

Two texts are alike by the words they share, a rare word counting for more than a common one. No model is asked and nothing leaves the machine; a lesson told in quite other words is not recognised, and nor is one told in another language.

## The principle a decision stands on

Most decisions of a line are not new: they are one more instance of something already believed. `--principle` names which, so the instances can be read together.

```console
$ rigger note sample "Dropped the old column outright." --kind decision \
      --principle "no users, no compatibility"
Recorded a decision for sample [11]
  on the principle "no users, no compatibility"
```

[`rigger why --principle`](/rigger/reference/why/) then reads every decision that stands on it, across every project, oldest first - the story of how the line came to believe it, rather than six opinions in six hubs.

The vocabulary is whatever has been used. There is no list to keep: a principle has no properties beyond its name, and a list kept beside the decisions would be a second truth. `rigger why --principles` prints the names with how often each has been invoked, which is what to read before naming one - so a decision joins a thread rather than starting a synonym of it.

Only a decision can carry one. A finding or a change is something that happened, not something believed, and asking for a principle on one is refused rather than quietly dropped.

## A release, as the engine made it

A tag says the work was finished; it does not say anyone can install it. The release engine - the thing that tags, publishes and uploads - says what it did, and the record believes it:

```console
$ rigger note sample --kind shipped --tag v0.2.0 --release --registry crates.io --registry npm
sample v0.2.0 shipped - released and published
  reached crates.io, npm
```

- `--tag` names the release, and must name a version.
- `--release` says a release with its archives went out.
- `--registry` names a registry it reached; repeat it for each.
- `--installed` says it was installed for the owner, `--deployed` that it was deployed. Neither takes a name: which stand a deploy went to is for the tool that deployed it.
- The text is optional here: without one, the event is composed from the flags - `v0.2.0 went out: the release with its archives, crates.io, npm; installed`.

The version closes on this word, without waiting for [`sync`](/rigger/reference/sync/) to read the tag. When `sync` does read it, the tag's day and moment replace the engine's - the tag is the proof - but what the engine said about delivery stays: `sync`'s own look at GitHub never overwrites it. The same release recorded from an assistant is [`record_shipped`](/rigger/reference/mcp/).

The tag of an [early build](/rigger/reference/sync/#early-builds) closes no version: `v2.0.0-alpha.1` is recorded as gone out, and v2.0.0 stays in the plan (v0.55.0).

```console
$ rigger note sample --kind shipped --tag v2.0.0-alpha.1 --release
sample v2.0.0-alpha.1 went out early - released, no publish run
```

What "delivery" means, and the states it has, is on the [`sync`](/rigger/reference/sync/#releases-and-publishing) page.

### Installed, deployed

GitHub can see a release and a publish; it cannot see that a version reached the owner's machine or a stand. Only the engine can say so, and it can say so later than the release: a note with `--installed` or `--deployed` and neither `--release` nor `--registry` is about that alone, and leaves the delivery as it was.

```console
$ rigger note sample --kind shipped --tag v0.2.0 --installed
sample v0.2.0 had shipped already; now released and published, installed
```

Each stays once said, at the first moment it was said. A project's [`release.toml`](/rigger/reference/gate/#where-the-gate-comes-from) decides whether the absence of the word means anything: where it has `[post.install]` or `[post.deploy]`, its newest version **owes** that step until the word comes, and the [packet](/rigger/reference/context/), [`show`](/rigger/reference/show/) and [`version show`](/rigger/reference/version/#version-show) say so. A library with neither owes nothing.

```console
$ rigger context sample
...
Last shipped: v0.2.0 on 2026-09-11 - not installed
```

A debt is said and does not hold up the line: the [queue](/rigger/reference/queue/) does not call the project unfinished for it.

A `change` can also arrive on its own: [`rigger sync`](/rigger/reference/sync/) reads them from commit messages.

## `rigger wish`

A wish is something to sort into the plan later, so it needs no kind. Placed by a neighbour with `--from`, it shows as that neighbour's order; with `--waits` as well, that neighbour's stage cannot go on without it, and the project asked [moves up](/rigger/reference/queue/#moved-up) until it is resolved:

```console
$ rigger wish sample "Show how many days the project has gone without a commit."
Recorded a wish for sample [12]
```

Wishes have their own section in the packet, and the same text recorded twice stays one wish - unlike a dated event, a wish is identified by what it says. Once a wish is in the plan, [`rigger resolve`](/rigger/reference/resolve/) takes it off the list.

### A wish a neighbour asked for

When one product needs something of another, `--from` records who is asking:

```console
$ rigger wish widget "A status colour that is not the accent." --from gadget
Recorded a wish for widget from gadget [13]
```

It is still a wish - the same row, sorted by the same `resolve`, competing for the same stages. What changes is that somebody is waiting for it, so the packet names them on the line and [`inbox`](/rigger/reference/inbox/) gathers them into a group of their own, where the owner looks for what is waiting.

A name the record does not have is refused: a wish recorded from a neighbour that does not exist is one nobody will ever answer.

## JSON

`note` and `wish` print the event they recorded.

<!-- json: note, wish -->
| Field | Type | Meaning |
| --- | --- | --- |
| `event` | object | The event as recorded. |
| `changed` | boolean | False when the same event was already in the record. |
| `known` | array | What was [written about the same](#what-was-written-about-the-same-before) before, the nearest first, three at most; empty when it is news, and for a wish. |
| `known[]` | object | One of them. |
| `known[].id` | integer | Its id. |
| `known[].project` | string | The project it was recorded against. |
| `known[].kind` | string | `decision`, `finding` or `pitfall`. |
| `known[].day` | string | The day it was recorded, `YYYY-MM-DD`. |
| `known[].says` | string | What it says, in one line. |
| `event.id` | integer | The id of the event, as `resolve` takes it. |
| `event.project` | string | The name of the project it was recorded against. |
| `event.card` | string or null | The key of the card it was written against; null for a project. |
| `event.task` | integer or null | The id of the line of a plan it is about; null when that is not said. |
| `event.kind` | string | The kind of the event, for example `finding`, `decision` or `blocker`; a wish is `wish`. |
| `event.body` | string | The text. |
| `event.created_at` | string | The moment it was recorded, in RFC 3339 UTC. |
| `event.principle` | string or null | The principle a decision stands on. |
| `event.asked_by` | string or null | The project that asked for a wish with `--from`. |
| `event.due` | null | Always null here: only a question has a day it is due. |
| `event.commit_hash` | string or null | The commit a change was read from; null for what a person wrote. |
| `event.waits_for` | string or null | Whom a blocker waits for, `owner` or `service`; null for anything else. |
| `event.ask` | null | Always null here: a question is asked with [`rigger ask`](/rigger/reference/ask/). |

With `--kind state` it prints the state line instead.

<!-- json: note -->
| Field | Type | Meaning |
| --- | --- | --- |
| `state` | object | The state line that was added. |
| `state.project` | string | The name of the project. |
| `state.day` | string | The day it was written, as `YYYY-MM-DD`. |
| `state.body` | string | The line. |

With `--kind shipped` it prints the release.

<!-- json: note -->
| Field | Type | Meaning |
| --- | --- | --- |
| `project` | string | The name of the project. |
| `shipped` | object | The release as recorded. |
| `shipped.version` | string | The version that went out. |
| `shipped.delivery` | string or null | `tag-only`, `no-assets`, `released`, `publish-running`, `publish-failed` or `published`; `null` when nobody has said, as on a version whose only word so far is `--installed`. |
| `shipped.registries` | array | The registries the release reached. |
| `shipped.registries[]` | string | One registry name. |
| `shipped.installed_at` | string or null | When it was first said to be installed, in RFC 3339 UTC. |
| `shipped.deployed_at` | string or null | When it was first said to be deployed, in RFC 3339 UTC. |
| `shipped.closed` | boolean | Whether the version was closed by this call. |
| `shipped.early` | boolean | Whether it is an [early build](/rigger/reference/sync/#early-builds), which closes no version. |

## Related

- [`context`](/rigger/reference/context/) - where these events are read back.
- [`mcp`](/rigger/reference/mcp/) - the same recording, as an assistant's tools.
- [`resolve`](/rigger/reference/resolve/) - closing a question or a wish.
- [`why`](/rigger/reference/why/) - reading a principle across the line.
- [`link`](/rigger/reference/link/) - tying two projects together.
