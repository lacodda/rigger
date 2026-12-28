---
title: update
description: Bring this rigger up to the newest release, of the stable line or of the alpha.
---

```
rigger update [--check] [--channel <CHANNEL>] [--json]
```

Asks GitHub for the newest release and puts it in the place of the program you ran (v0.58.0):

```console
$ rigger update --check
rigger 0.59.0 is out; this is 0.58.0: https://github.com/lacodda/rigger/releases/tag/v0.59.0
`rigger update` brings it in

$ rigger update
Updated rigger from 0.58.0 to 0.59.0. A session begun before works with the old one until it is started again.
```

It never looks for a release by itself: nothing is asked and nothing is replaced until you say so.

The work is done by the [installer](/rigger/getting-started/#install) this rigger came with, run once more over the directory the program is in. A rigger that is running - the server behind an assistant's session, most often - is moved aside rather than closed, and goes on until the session ends. When the release does not come down, the program stays as it was. Each assistant that was [connected](/rigger/reference/connect/) is connected again, with the skill of the new release; one that was not is left alone, and [`doctor`](/rigger/reference/doctor/) names it.

## Channels

| Channel | What it gives |
| --- | --- |
| `stable` | The releases everybody gets. |
| `alpha` | The early builds of the next major version as well, whichever is newer by its number. |

`--channel` chooses one from now on, and goes on with the update. A rigger that is itself an early build follows the alpha until you say otherwise. Going back to `stable` brings in the newest stable release, though its number is the lower one.

```console
$ rigger update --channel alpha --check
rigger 2.0.0-alpha.1 is out; this is 1.4.0: https://github.com/lacodda/rigger/releases/tag/v2.0.0-alpha.1
`rigger update` brings it in
```

## A rigger somebody else installed

A program is replaced by the hand that put it there. Where npm or cargo did, `update` replaces nothing and names the command that does:

```console
$ rigger update
error: rigger 0.59.0 is out, and npm put this rigger here: `npm install -g @lacodda/rigger@0.59.0` brings it in
```

## `--json`

<!-- json: update -->
| Field | Type | Meaning |
| --- | --- | --- |
| `version` | string | The version of this rigger. |
| `channel` | string | The channel it follows: `stable` or `alpha`. |
| `newest` | string or null | The version to go over to; `null` when this is the one the channel gives. |
| `page` | string or null | The page of that release. |
| `installed_by` | string | `installer`, `npm`, `cargo`, or `nobody` when it runs from where it was built. |
| `command` | string or null | The command that brings the release in where `rigger update` does not. |
| `updated` | boolean | Whether this run replaced the program. |

## Related

- [Getting started](/rigger/getting-started/#install) - every way to install it.
- [`doctor`](/rigger/reference/doctor/) - the version of the record, which a newer rigger brings up at its first command.
