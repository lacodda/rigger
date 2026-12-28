---
title: link
description: Tie two projects together, and see when a pair has parted company.
---

```
rigger link add <FROM> <TO> [--kind <KIND>] [--note <TEXT>] [--reads <AREA>,...] [--waits]
rigger link reads <ID> [AREA]... [--waits]
rigger link list [PROJECT] [--json]
rigger link drift [--json]
rigger link uses [PROJECT] [--json]
rigger link remove <ID>
```

A line of products is not a list of products. Some of them are two halves of one thing, some draw on others, and until now all of that lived in prose - written once in each of two hubs, and true in neither after a month.

A link makes it a fact of the record, so it can be checked instead of read.

```console
$ rigger link add sample@v1.13.0 sample-server@v0.23.0 --note "the machine report"
[1] sample v1.13.0 <-> sample-server v0.23.0 (pair)
```

## The three kinds

| Kind | What it says |
| --- | --- |
| `pair` | two halves of one capability; neither ships alone |
| `consumer` | this project draws on the other |
| `donor` | the other project draws on this one |

`pair` is the default, and it is the only kind that is checked for drift. That is the whole reason the kinds are told apart: a consumer that has released four times since the thing it draws on last released is a consumer working normally, and a warning about it every week is a warning that stops being read.

`consumer` and `donor` are the same tie from its two ends, so a project can state whichever side it knows about. The row is recorded once and read from both:

```console
$ rigger link add gadget widget --kind consumer
[2] gadget -> widget (consumer)

$ rigger link list widget
[2] donor     widget -> gadget
```

## Anchoring a version

A side is a project, or a project and a version written together:

```
sample              the product, whatever version it is on
sample@v1.13.0      that product at that version
```

The version is part of one argument rather than a positional of its own. With two optional versions between two projects, `rigger link sample v1.13.0 sample-server` has two readings, and a command line that guessed would anchor the wrong half - which is worse than not anchoring at all, because a link tied to the wrong version never reports the drift it was recorded to catch.

The number is matched by value rather than by text, the way [`why`](/rigger/reference/why/) already reads one: `v1.13`, `1.13` and `v1.13.0` all find the stage the record holds. The hubs of a line do not agree on how to spell a version - one product writes `v1.13` where its own other half writes `v0.23.0` - and a door that insisted on the text would make anchoring a pair a matter of remembering which of the two spells it which way. The confirmation prints the version as the record spells it, not as you typed it.

A version the project does not have is refused for the same reason.

A link with no version on either side is a tie between products rather than a promise about releases: it shows on both screens and is never checked for drift, because there is nothing to compare.

## Drift

```console
$ rigger link drift
sample v1.13.0 shipped without sample-server v0.23.0 — the machine report
alpha is 3 versions ahead of beta, which is still at v0.1.0
```

Two things are reported, and only for pairs:

**One half shipped alone.** One end has a tag and the other has not. The capability is out in the world with a piece missing, and nothing else in the record says so - this is the shape that went unnoticed twice on this line, both times found by a person reading two hubs side by side.

**One half ran ahead.** Neither end has shipped its half yet, but one has released two or more versions past where the pair was agreed while the other stood still. One version apart is the ordinary shape of the work - a pair is built one end at a time - so two is where the threshold sits.

You do not have to ask. [`rigger queue`](/rigger/reference/queue/) prints the same lines under **Pairs out of step**, because a pair belongs to no single project and every screen that reads one project at a time is the reason the drift went unseen.

## Listing and forgetting

`rigger link list <PROJECT>` reads from that project's side - the near end is always the project you asked about, however the row was written. Without a project it lists every link in the record, once each.

```console
$ rigger link list sample
[1] pair      sample v1.13.0 <-> sample-server v0.23.0  the machine report
```

`rigger link remove <ID>` forgets one, by the id the list prints.

Recording the same link twice changes nothing rather than adding a second row - and so does recording it from its other end: `rigger link add widget gadget --kind donor` after `rigger link add gadget widget --kind consumer`, or a pair in the other order, is the link already recorded. Since v0.50.0 the record keeps every tie one way round, as a consumer or as a pair in one order, and refuses any other shape; until then the same tie written from the far end was a second row. A note added to a link that was recorded bare is kept, since the tie is the same tie.

The version anchors are part of what makes a link one link, so that each step of a pair is kept: `sample@v1.12.0 sample-server@v0.22.0` and `sample@v1.13.0 sample-server@v0.23.0` are two links, the history of the pair. But the same tie recorded once bare and once with versions reads as one fact, and the list would print it twice. So when you record a link, `link add` names the links of the same kind between the same two projects that do not contradict it - on each side the same version, or a version on one and none on the other, and the same note, or a note on one only. Two links whose notes differ are two ties - a product drawn on for one thing, and since a version for another - and are not named:

```console
$ rigger link add sample@v1.13.0 sample-server@v0.23.0
[3] sample v1.13.0 <-> sample-server v0.23.0 (pair)
  sample and sample-server are tied this way already:
    [1] sample <-> sample-server, without versions
  Both are kept; `rigger link remove <ID>` forgets the one that is not meant.
```

Nothing is refused or merged: which of the two is meant is yours to say.

## What a consumer reads

A [manifest](#what-a-project-builds-against) names the package one project builds against, and a breaking release moves it only when it changed that package. A tie names no package - it is there for what no manifest can say, such as one program running another's commands - so until v0.52.0 any breaking release of the supplier moved its consumer, whatever the release changed. A change to one command moved every project that reads another.

So a consumer's tie can name what it reads, the way a package names its directory:

```console
$ rigger link add runner record --kind consumer --reads version,note
[4] runner -> record (consumer)
  reads note, version: a breaking release of record moves runner when it reaches one of them
```

Each area is one of two things, told apart by a `/`:

| Area | What it is | Reached by |
| --- | --- | --- |
| `version` | a commit scope, as the supplier writes it in `feat(version)!` | a breaking commit with that scope |
| `src/line.rs`, `crates/core/` | a path of the supplier's repository from its root, a file or a directory | a breaking commit that changed a file under it |
| `./release.toml` | a file at the root, written with `./` so it is not taken for a scope | a breaking commit that changed it |

A commit with no scope may have touched anything a scope names, so it reaches every tie that names scopes; a commit whose files cannot be read reaches every tie that names paths. A break missed costs more than a turn spent finding nothing to do. A tie that names no area reads all of its supplier, as every tie did before. Scopes are kept in lower case, and a commit's scope is read in any case; `feat(queue,next)!` is read as both.

Each tie is read on its own, and everything a project draws on of one supplier adds up: two ties that read different commands, and a package its manifest asks for, are reached by a break of any of them. A tie that names what it reads stands beside a manifest between the same two; a tie that names nothing does not, since the manifest says more.

`rigger link reads <ID>` says it of a tie already recorded, by the id the list prints, and replaces what was said before; naming no area says it reads all of it:

```console
$ rigger link reads 4 version note project
[4] runner -> record
  reads note, project, version: a breaking release of record moves runner when it reaches one of them
```

`--reads` on `link add` of a tie already recorded says the same of it, and so does the tie from its other end. A pair reads nothing of its other half - it is two halves of one capability - so neither takes an area on one.

## A reading still to come

A tie is sometimes written before its reading is: a product that will read another's summaries once a stage is built, a library that will take a neighbour's trait instead of its own search. Such a tie is moved by no breaking release of its supplier, because nothing of the supplier has reached it yet. There are two ways to say so, and which one depends on whether the reading has a version yet.

**It comes with a version of the consumer.** Anchor the tie there, at the consumer's end. It waits until that version has a tag, and from then on it reads - nobody has to come back and say so:

```console
$ rigger link add future@v0.3.0 record --kind consumer --reads summary
[5] future v0.3.0 -> record (consumer)
  waits for future v0.3.0, which brings the reading of summary: no breaking release of record moves it until that version is out
```

**No version names it yet.** Say `--waits`. It waits until it is said again without it:

```console
$ rigger link reads 6 summary history --waits
[6] planner -> record
  will read history, summary, and waits: no breaking release of record moves it until `rigger link reads 6 history summary` says it reads them
```

The two are not said at once: a tie anchored at a version of its consumer waits for that version, and `--waits` on it is refused, so a tie cannot go on waiting past the release that brought its reading. Once the reading is planned, anchor it: record the tie at the version, and remove the one that waited.

An order the consumer placed with its supplier and the supplier [built](/rigger/reference/resolve/) moves it all the same: a tie that waits says no break has reached it yet, not that nothing between the two counts.

`link list`, `link uses` and the project's screen say what each tie reads and whether it waits:

```console
$ rigger link list record
[4] donor     record -> runner  [reads note, project, version]
[6] donor     record -> planner  [waits; reads history, summary]

$ rigger link uses record
planner uses record [6] - a tie in the record · reads history, summary · waits: not read yet
runner uses record [4] - a tie in the record · reads note, project, version
```

## JSON

`link add` prints the link it recorded and the links alike it, and `link list` an array of them. `near` is the project that was asked about, whichever way the row was written.

<!-- json: link add -->
| Field | Type | Meaning |
| --- | --- | --- |
| `link` | object | The link, from the side of its first project. |
| `changed` | boolean | False when the same link was already recorded. |
| `link.id` | integer | The id `link remove` takes. |
| `link.kind` | string | `pair`, `consumer` or `donor`. |
| `link.note` | string or null | The note the link was recorded with. |
| `link.near` | object | The end of the project the link is read from. |
| `link.near.project` | string | The name of the project at this end. |
| `link.near.version` | string or null | The version anchored on this end, as the record spells it; null when none is. |
| `link.near.shipped` | boolean or null | Whether that version has a tag; null when no version is anchored. |
| `link.far` | object | The other end. |
| `link.far.project` | string | The name of the project at this end. |
| `link.far.version` | string or null | The version anchored on this end, as the record spells it; null when none is. |
| `link.far.shipped` | boolean or null | Whether that version has a tag; null when no version is anchored. |
| `link.reads` | array | What the consumer reads of the other end: [commit scopes and paths](#what-a-consumer-reads), sorted; empty when it reads all of it, and for a pair. |
| `link.reads[]` | string | One of them, as the record keeps it: a scope in lower case, a path as it was written. |
| `link.waits` | boolean | Whether the reading is [still to come](#a-reading-still-to-come): said to be, or the consumer's end is anchored at a version not out yet. |
| `alike` | array | The links of the same kind between the same two projects whose anchors and note do not contradict this one, read from the same side; empty when there are none. |
| `alike[]` | object | One such link. |
| `alike[].id` | integer | The id `link remove` takes. |
| `alike[].kind` | string | `pair`, `consumer` or `donor`. |
| `alike[].note` | string or null | The note the link was recorded with. |
| `alike[].near` | object | The end of the project the link is read from. |
| `alike[].near.project` | string | The name of the project at this end. |
| `alike[].near.version` | string or null | The version anchored on this end, as the record spells it; null when none is. |
| `alike[].near.shipped` | boolean or null | Whether that version has a tag; null when no version is anchored. |
| `alike[].far` | object | The other end. |
| `alike[].far.project` | string | The name of the project at this end. |
| `alike[].far.version` | string or null | The version anchored on this end, as the record spells it; null when none is. |
| `alike[].far.shipped` | boolean or null | Whether that version has a tag; null when no version is anchored. |
| `alike[].reads` | array | What the consumer reads of the other end: [commit scopes and paths](#what-a-consumer-reads), sorted; empty when it reads all of it, and for a pair. |
| `alike[].reads[]` | string | One of them, as the record keeps it: a scope in lower case, a path as it was written. |
| `alike[].waits` | boolean | Whether the reading is [still to come](#a-reading-still-to-come): said to be, or the consumer's end is anchored at a version not out yet. |

`link reads` prints the tie it changed, read from the consumer's end.

<!-- json: link reads -->
| Field | Type | Meaning |
| --- | --- | --- |
| `link` | object | The link, from the consumer's end. |
| `link.id` | integer | The id `link remove` takes. |
| `link.kind` | string | `consumer`: only a consumer reads. |
| `link.note` | string or null | The note the link was recorded with. |
| `link.near` | object | The consumer's end. |
| `link.near.project` | string | The name of the consumer. |
| `link.near.version` | string or null | The version anchored on this end, as the record spells it: the one that brings the reading; null when none is. |
| `link.near.shipped` | boolean or null | Whether that version has a tag; null when no version is anchored. |
| `link.far` | object | The supplier's end. |
| `link.far.project` | string | The name of the supplier. |
| `link.far.version` | string or null | The version anchored on this end, as the record spells it; null when none is. |
| `link.far.shipped` | boolean or null | Whether that version has a tag; null when no version is anchored. |
| `link.reads` | array | What the consumer reads of the other end: [commit scopes and paths](#what-a-consumer-reads), sorted; empty when it reads all of it, and for a pair. |
| `link.reads[]` | string | One of them, as the record keeps it: a scope in lower case, a path as it was written. |
| `link.waits` | boolean | Whether the reading is [still to come](#a-reading-still-to-come): said to be, or the consumer's end is anchored at a version not out yet. |

<!-- json: link list -->
| Field | Type | Meaning |
| --- | --- | --- |
| `[]` | object | One link. |
| `[].id` | integer | The id `link remove` takes. |
| `[].kind` | string | `pair`, `consumer` or `donor`. |
| `[].note` | string or null | The note the link was recorded with. |
| `[].near` | object | The end of the project the list is read from. |
| `[].near.project` | string | The name of the project at this end. |
| `[].near.version` | string or null | The version anchored on this end, as the record spells it; null when none is. |
| `[].near.shipped` | boolean or null | Whether that version has a tag; null when no version is anchored. |
| `[].far` | object | The other end. |
| `[].far.project` | string | The name of the project at this end. |
| `[].far.version` | string or null | The version anchored on this end, as the record spells it; null when none is. |
| `[].far.shipped` | boolean or null | Whether that version has a tag; null when no version is anchored. |
| `[].reads` | array | What the consumer reads of the other end: [commit scopes and paths](#what-a-consumer-reads), sorted; empty when it reads all of it, and for a pair. |
| `[].reads[]` | string | One of them, as the record keeps it: a scope in lower case, a path as it was written. |
| `[].waits` | boolean | Whether the reading is [still to come](#a-reading-still-to-come): said to be, or the consumer's end is anchored at a version not out yet. |

`link drift` prints an array with one row per pair out of step.

<!-- json: link drift -->
| Field | Type | Meaning |
| --- | --- | --- |
| `[]` | object | One pair out of step. |
| `[].drift` | string | `shipped-alone` when one half has a tag and the other has not, `run-ahead` when one half is two or more versions past the other. |
| `[].ahead` | object | The end that shipped or went on ahead. |
| `[].ahead.project` | string | The name of the project at this end. |
| `[].ahead.version` | string | The version anchored on this end, as the record spells it; null when none is. |
| `[].ahead.shipped` | boolean | Whether that version has a tag; null when no version is anchored. |
| `[].behind` | object | The end left behind. |
| `[].behind.project` | string | The name of the project at this end. |
| `[].behind.version` | string | The version anchored on this end, as the record spells it; null when none is. |
| `[].behind.shipped` | boolean | Whether that version has a tag; null when no version is anchored. |
| `[].versions` | integer or null | The versions between the two ends for `run-ahead`; null for `shipped-alone`. |
| `[].note` | string or null | The note the link was recorded with. |

`link remove` prints the id it forgot.

<!-- json: link remove -->
| Field | Type | Meaning |
| --- | --- | --- |
| `removed` | integer | The id of the link that was removed. |

## What a project builds against

A tie says why two projects belong together, and somebody has to write it. What one project builds against is already written down in its manifests, and the build keeps that true. `link uses` reads them - `Cargo.toml` and `package.json`, at the root, in a workspace's members, and in the usual second half of an app - and adds the ties that say what no manifest can, such as one project reading another's JSON:

```console
$ rigger link uses
gadget uses widget - widget-ui ^0.4.0
sample uses widget [3] - the JSON of its export · reads export
```

A project uses a neighbour when a manifest of its own asks for a package the neighbour's manifests publish. A package marked private or `publish = false` publishes nothing, a path or workspace dependency is the project's own, and a package two projects both publish is left out rather than guessed at.

Each package is kept with the directory its manifest is in. A file of the repository belongs to the package whose directory it lies deepest in, private or not, and to no package when it lies in none - so a breaking change [moves](/rigger/reference/queue/#moved-up) the users of the packages whose files it changed, and nobody else.

A tie says [what it reads](#what-a-consumer-reads) instead, and a tie whose reading is [still to come](#a-reading-still-to-come) is listed and moved by nothing.

This is the list the [queue](/rigger/reference/queue/) goes by when a release [moves a project up](/rigger/reference/queue/#moved-up).

<!-- json: link uses -->
| Field | Type | Meaning |
| --- | --- | --- |
| `uses` | array | Who draws on whom, by consumer. |
| `uses[]` | object | One of them. |
| `uses[].consumer` | string | The project that draws on the other. |
| `uses[].supplier` | string | The project drawn on. |
| `uses[].package` | string or null | The package, from a manifest; `null` for a tie in the record. |
| `uses[].requirement` | string or null | The version the manifest asks for, as it spells it. |
| `uses[].directory` | string or null | Where the package's manifest is in the supplier's repository, from its root with `/` between the parts, `.` for the root; `null` for a tie in the record. |
| `uses[].note` | string or null | What the record says about the tie. |
| `uses[].link` | integer or null | The tie's id, which `link reads` takes; `null` for a manifest. |
| `uses[].reads` | array | What a tie says the consumer reads of the supplier; empty when it reads all of it, and for a manifest, whose package says. |
| `uses[].reads[]` | string | One commit scope or path. |
| `uses[].waits` | boolean | Whether the reading is still to come, so that no break reaches it yet. |

## Related

- [`show`](/rigger/reference/show/) - the neighbours on a project's screen.
- [`queue`](/rigger/reference/queue/) - where the drift is raised without being asked for.
- [`note`](/rigger/reference/note/) - `--from`, for a wish one project asks another for.
- [`mcp`](/rigger/reference/mcp/) - `link` and `links`, as an assistant's tools.
