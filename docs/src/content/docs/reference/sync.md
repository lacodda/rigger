---
title: sync
description: Read tags and commits into facts - what shipped, and what has happened since.
---

```
rigger sync [<PROJECT>] [--json]
```

Reads a repository's tags and commits and writes what they prove into the record: a tag matching `v*` means that version shipped, on the date of the commit it points at, and the commits since the newest tag are the project's activity. Without a project name, every recorded project is read.

Git is read in-process through [furca-core](https://crates.io/crates/furca-core), the git library of furca; `git` is never spawned. The commits since the newest tag are what that tag cannot reach - `git log <tag>..HEAD` - so a branch begun before the release and merged after it counts as new work. A project recorded at a directory inside another repository is not read as that repository.

```console
$ rigger sync sample
sample:
  shipped    v0.1.0 on 2026-09-04
  read       2 changes from commit messages
```

Running it again says so plainly. This command is meant to run at the start of a session, and a command that prints a screen every time is a command nobody reads:

```console
$ rigger sync sample
sample:
  nothing changed
```

In a run over every project, a project with nothing to report prints nothing at all - seventeen "nothing changed" lines would hide the one that matters. When none has anything, one line says it for all of them (v0.69.0):

```console
$ rigger sync
Nothing changed in 2 projects
```

## A tag outranks the plan

Where the plan and git disagree, the record follows git for the fact git can prove. A version with a tag is shipped, whatever the plan called it, and the date comes from the tag rather than from prose ([ADR 0005](https://github.com/lacodda/rigger/blob/main/docs/adr/0005-facts-from-git.md)).

The other direction cannot be proven the same way. A version the plan closed with no tag in git may be a stage marked done too early - or a tag that was simply never fetched. So it is reported and left exactly as written:

```console
$ rigger sync claimed
claimed:
  shipped    v0.1.0 on 2026-09-04
  no tag     v0.2.0 is closed in the plan
```

[`rigger doctor`](/rigger/reference/doctor/) lists these across every project, without reading git itself:

```console
$ rigger doctor
profile:   line (C:\Users\you\AppData\Local\lacodda\rigger\data\config.toml)
database:  C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.db
schema:    version 27
projects:  1
versions:  3
tasks:     1
sessions:  0
events:    1
mcp:       answers - protocol 2026-07-28, 22 tools, 1 prompt
backup:    today, 1 copy kept

closed in the plan, no tag in git (1):
  claimed      v0.2.0
  a tag would settle it; rigger does not change what you wrote
```

A project that has never been synced is named there too: before the first run, `doctor` cannot tell a claim from a fact, and says so instead of reporting a mismatch it has not checked for.

## What counts as a release

The record names every version the same way, `v1.2.0`. Repositories name them in several, and `sync` reads them all (v0.69.0):

| Tag | Version |
| --- | --- |
| `v1.2.0`, `v1.9`, `v4` | the same |
| `1.2.0` | `v1.2.0` |
| `sample-1.2.0`, `sample@1.2.0`, `sample1.2.0`, `sample-1_2_0`, `@acme/sample@1.2.0` | `v1.2.0`, in the project `sample` |
| `release-1.2`, `REL_1_2` | `v1.2` |

The name before the numbers has to be the project's own: what it is called in the record, its directory, or its repository. In a repository of several packages `sample-core-0.7.0` is a release of another one, and says nothing about `sample`. The tag's own name is kept, because GitHub knows the release by it.

Everything else in a repository's tags is left alone: `latest` and `nightly` move, a date is not a version, and recording one as a version would put a phantom release in the record and on the calendar. A tag moved along with its releases, as `v4` is with `v4.2.0`, is not one of them either. Where a repository has tags and none of them names a release of the project, `sync` says so instead of nothing:

```console
$ rigger sync gadget
gadget:
  tags       2 tags here, and none names a release of gadget
  nothing changed
```

A release the plan never mentioned is reported as `(not in the plan)` - but only when it is above the oldest version the plan knows. Every hub starts somewhere, and a repository usually reaches further back than the notes about it; naming twenty releases from two years ago buries the patch that shipped yesterday without a stage.

### Early builds

A tag with a word after its numbers - `v2.0.0-alpha.1`, `v1.0.0-rc1`, and since v0.69.0 Python's `6.1rc1` and `3.2.0.dev0` - is an early build of the version it leads to, and closes nothing (v0.55.0): the version stays in the plan with its tasks, and the commits since the last release are still counted from the release ([ADR 0012](https://github.com/lacodda/rigger/blob/main/docs/adr/0012-an-early-build-closes-no-version.md)). It is recorded and said once:

```console
$ rigger sync sample
sample:
  early      v2.0.0-alpha.1 on 2026-12-27
```

[`version show`](/rigger/reference/version/) names the newest early build of a version, and [`context`](/rigger/reference/context/) and [`show`](/rigger/reference/show/) the newest one of a version not out yet. GitHub is not asked about early builds.

A rigger older than v0.55.0 took such a tag for the version itself, and one can be at work long after an update: a [server](/rigger/reference/mcp/) a session started keeps the program it was started from. A version it closed that way - no tag of its own, and the moment of an early build of it - goes back in the plan with its tasks and its promise (v0.75.0):

```console
$ rigger sync sample
sample:
  reopened   v2.0.0: an early build of it had closed it
```

Annotated and lightweight tags both work. The date is always the commit's, because a lightweight tag - what `git tag v0.5.0` makes - has no date of its own. The day is the one on the clock of whoever made that commit - git keeps the offset beside the moment - so a release made late in the evening is of that evening, on every machine that reads it.

## Cards in git

In a record that holds [task cards](/rigger/reference/task/), `sync` also reads each repository's branches and its newest 500 commits across all of them for the cards' keys. A card found there is tied to the repository, with the branch it is worked on; its commits and its days without movement show on [`task show`](/rigger/reference/task/#what-git-says-about-a-card). What is news is said:

```console
$ rigger sync webapp
webapp:
  card       ACME-7310: 1 new commit, 1 branch, linked now
```

A card whose branch is already known and that has no new commits says nothing: like activity, a branch is state, not news. A rebased commit takes the place of the one it was made from. A record with no cards - a line of products - skips the reading altogether. In `--json` each project's report carries `cards`, one entry per card git named, with its `key`, how many `branches` carry it, the `new_commits` this run added, and whether it was `linked_now`.

## Releases and publishing

A tag says the work was finished. It does not say anyone can install it: v0.4.0 of rigger itself was tagged, counted as shipped by every screen, and missing from crates.io, because its publish had gone red and nothing that read the record could tell. So since v0.23.0 a shipped version has a second fact beside its tag - its **delivery** - and `sync` reads it from GitHub.

For the newest shipped version of each project whose remote is on GitHub, `sync` asks [`gh`](https://cli.github.com/): is there a release for the tag, does it carry archives, and how did the tag's publish run end. A publish run is a workflow whose name says `publish`; the one that builds the archives does not decide whether anyone can install.

| Delivery | What GitHub said |
| --- | --- |
| `tag-only` | no release for the tag, though the repository makes releases |
| `no-assets` | a release with nothing to install from |
| `released` | a release with its archives; no publish run for the tag |
| `publish-running` | the publish run has not finished |
| `publish-failed` | the publish run went red |
| `published` | released, and the publish run went green |

The three that fall short are said on every run until they are fixed - a standing fault, not news - and the full ones once, when learnt:

```console
$ rigger sync
widget:
  delivery   v0.4.0: tag exists, no release
```

[`show`](/rigger/reference/show/) carries the state beside the last release, and the [context packet](/rigger/reference/context/) carries it when it falls short - `Last shipped: v0.4.0 on 2026-09-04 - tag exists, no release`.

The tag is still what the queue counts. Delivery sits beside it rather than replacing it: a project that tags and never makes GitHub releases is working that way on purpose, and un-shipping all its versions would rewrite its history. Such a repository - one with no releases at all - is not asked about its tags.

What the release engine reported with [`note --kind shipped`](/rigger/reference/note/#a-release-as-the-engine-made-it) is not overwritten by what `sync` sees: the engine is the thing that made the release, and a look at GitHub is how the record learns when there was no engine. A version already `published` is not asked about again.

Only the newest version is asked about, so a sync of the whole line costs a few calls per project, not one per tag in its history. Without `gh`, nothing is asked and nothing is said; if `gh` cannot answer - offline, signed out - the first failure ends the asking for the run and is said in one line at the end. `RIGGER_GH` names another `gh` to run. A record kept under `RIGGER_DATA_DIR` asks GitHub only through a `gh` named that way: its projects are made up, and a test should not reach the real network.

## The checks of the branches

A red main branch is found out late: the next release cannot be tagged, and whoever opens a session builds on top of it. So since v0.57.0 `sync` asks GitHub how the checks of every main branch stand - the newest commit of the branch GitHub calls the default one, and every check of it - and keeps the answer in the record. Since v0.58.0 it asks about `next` as well, the branch a [milestone](/rigger/reference/milestone/#milestone-alpha) is built in, for as long as it holds something the main branch does not. The whole line is one question, whatever the number of projects.

```console
$ rigger sync
widget:
  checks     main is red since 2026-12-22: Audit · crates, CI · linux (timed out)
  checks     next was not checked to the end, GitHub cancelled CI · macos-latest; `gh run rerun 71 --failed` runs it again
```

**Red** is said on every run until it is mended, and that it is green again once. It counts from the commit that broke it: another commit on top, red as well, is the same red. A check that ran out of time is a failed one; one run again, or run by the clock every night on the same commit, counts by its newest run.

**Cut short** (v0.58.0) is a branch where nothing failed and a check was cancelled before it said anything: GitHub had no machine for it, or somebody stopped it. The code may be all right and nobody knows, so it is not a pass; there is nothing to mend either, so it is not red, and the line names the command that runs it again.

What the record holds is said where work begins:

- the [context packet](/rigger/reference/context/) carries a branch that is red or cut short in its first lines, and [`show`](/rigger/reference/show/) says how the checks stood and when GitHub was asked;
- the [queue](/rigger/reference/queue/#the-rule) counts either as work not over, so the project comes before every new stage - unless something was pushed since, for then nobody knows yet.

[`session start`](/rigger/reference/session/#session-start) asks again when the answer is older than ten minutes, and [`go`](/rigger/reference/go/) when it is older than an hour. Neither says anything when GitHub cannot be reached.

## Changes from commit messages

The line writes [Conventional Commits](https://www.conventionalcommits.org/), so a commit already says what kind of change it is. `sync` reads that and records it, which means the changelog side of the record stays current without anyone opening a session.

Only what changed the product is recorded: `feat`, `fix`, and anything marked breaking with `!` or a `BREAKING CHANGE:` footer. `chore`, `docs`, `test`, `refactor`, `style` and `ci` are how the work was done rather than what shipped - they are in git, which is where a question about them belongs. A message that does not follow the convention at all is not an error; it is simply not a fact this can read.

Most repositories keep no convention, and there the first line of a message is the change (v0.69.0). `sync` learns which kind it is reading: where fewer than half of the last 300 commits name a type - and there are ten of them to tell by - every commit is recorded as its first line says it. Merges and the commits of robots are left out, and so is a line that only names a release, which its tag has said. A message that does name a type is still read by it, so a `docs:` among them records nothing. In a [profile of tickets](/rigger/reference/profile/) nothing of this happens: a commit without a type speaks of a card there.

An event is dated by its commit, not by the sync that read it, so a project synced for the first time arrives with its history spread across the months it actually happened in.

The commit's hash is what makes recording it twice impossible - not its text, since two commits may well say the same.

A rebase, an amended message or a filter over the whole history gives a commit another hash. `sync` finds such a change again by the moment its commit was authored, which a rewrite leaves alone (v0.57.0):

```console
$ rigger sync widget
widget:
  rewritten  101 changes found again under the commits' new hashes
```

The change stays the one it was - its id, the sitting it belongs to - and says what the commit says now, so a word taken out of the history is taken out of the record too. A change recorded twice by an older rigger becomes one again the same way. Two commits that are both in the history stay two changes, even when they were authored in the same second.

A change read while a [sitting](/rigger/reference/session/) is open on the project belongs to that sitting, if its commit was made after the sitting before it ended: a commit made between two sittings is the work the second goes on with. The first read of a repository is its history, and belongs to none. See [which commits are a sitting's](/rigger/reference/session/#which-commits-are-the-sittings).

Changes reach the [context packet](/rigger/reference/context/) like any other event, but they are capped at a share of its budget. A commit can always be read again in git; a decision or a pitfall exists nowhere else, and a chronicle that filled the packet would cost a session the reasoning behind the code it is about to change.

## Activity

The commits since the newest tag, and when the last one landed. It answers a question the record cannot: a project can be busy in commits and silent in events, and "nobody wrote a note" is not the same as "nobody worked".

`sync` prints it alongside news; the [context packet](/rigger/reference/context/) carries it into every session:

```
1 commit since the last release, the last one today
```

## JSON

Under `--json` it prints an array with one report per project read.

<!-- json: sync -->
| Field | Type | Meaning |
| --- | --- | --- |
| `[]` | object | One project's report. |
| `[].project` | string | The project's name. |
| `[].remote` | string | The address of its repository, when the record had another or none; absent otherwise. |
| `[].shipped` | array | Versions this run recorded as shipped, because a tag proves it. |
| `[].shipped[]` | object | One version a tag closed. |
| `[].shipped[].version` | string | The version, as the record names one: `v1.2.0`. |
| `[].shipped[].tag` | string | What the release is called in the repository: `v1.2.0`, `1.2.0`, `sample-1.2.0`. |
| `[].shipped[].date` | string | The day the tag's commit was made, `YYYY-MM-DD`. |
| `[].shipped[].newly` | boolean | Whether this run is what closed the version. |
| `[].early` | array | Early builds the tags name, as `v2.0.0-alpha.1`. |
| `[].early[]` | object | One early build. |
| `[].early[].version` | string | Its name, as the record names a version. |
| `[].early[].tag` | string | What it is called in the repository. |
| `[].early[].date` | string | The day the tag's commit was made, `YYYY-MM-DD`. |
| `[].early[].newly` | boolean | Whether this run is what recorded it. |
| `[].reopened` | array | Versions an early build had closed, put back in the plan; absent when there are none. |
| `[].reopened[]` | string | A version. |
| `[].other_tags` | integer | Tags that name no release of the project: a package beside it, a day, a pointer that moves. |
| `[].unplanned` | array | Tags whose version the plan never mentioned. |
| `[].unplanned[]` | string | A version. |
| `[].untagged` | array | Versions the plan closed with no tag to show for it. |
| `[].untagged[]` | string | A version. |
| `[].commits_since_tag` | integer | Commits the newest tag cannot reach. |
| `[].last_commit_at` | string or null | The day of the newest commit, as `YYYY-MM-DD`; null when there is none. |
| `[].changes_recorded` | integer | Changes read from commit messages that the record did not have yet. |
| `[].changes_found_again` | integer | Changes whose commits a rewritten history gave new hashes, recognised and not recorded anew. |
| `[].warnings` | array | Problems said rather than failed, such as a missing repository. |
| `[].warnings[]` | string | One warning. |
| `[].delivery` | object | What GitHub said about the newest shipped version; present only when it was asked. |
| `[].delivery.version` | string | The version asked about. |
| `[].delivery.state` | string | One of `tag-only`, `no-assets`, `released`, `publish-running`, `publish-failed`, `published`. |
| `[].delivery.newly` | boolean | Whether this run is what learnt the state. |
| `[].checks` | array | How the checks of its branches stand, the main one first; present only when GitHub was asked. |
| `[].checks[]` | object | One of them. |
| `[].checks[].standing` | string | `unchecked`, `running`, `green`, `cut-short` - none failed, and one was cancelled before it said anything - or `red`. |
| `[].checks[].branch` | string | The branch, as GitHub names it. |
| `[].checks[].main` | boolean | Whether it is the main one, and not `next`, where a milestone is built. |
| `[].checks[].commit` | string | The hash of its newest commit. |
| `[].checks[].subject` | string | That commit's subject. |
| `[].checks[].done` | integer | How many of its checks have ended. |
| `[].checks[].total` | integer | How many there are. |
| `[].checks[].unpassed` | array | Those that ended and did not pass. |
| `[].checks[].unpassed[]` | object | One of them. |
| `[].checks[].unpassed[].workflow` | string or null | The workflow it is a job of; `null` for a status another service set. |
| `[].checks[].unpassed[].job` | string | Its name. |
| `[].checks[].unpassed[].how` | string | `failed`, `cancelled` or `timed-out`. |
| `[].checks[].unpassed[].url` | string or null | Where to read about it. |
| `[].checks[].red_since` | string or null | Since when the branch has been red, in RFC 3339 UTC. It stays until its checks have all passed. |
| `[].checks[].read_at` | string | When GitHub was asked, in RFC 3339 UTC. |
| `[].checks[].newly` | boolean | Whether it stands otherwise than the record had it. |
| `[].cards` | array | Cards whose keys the repository's branches or commits carry; present only when some were found. |
| `[].cards[]` | object | One card git named. |
| `[].cards[].key` | string | The card's key. |
| `[].cards[].branches` | integer | How many branches carry the key. |
| `[].cards[].new_commits` | integer | Commits with the key that this run added. |
| `[].cards[].linked_now` | boolean | Whether this run tied the card to the repository. |

## Schema

Schema version 52 (v0.59.0) finds the tasks of a version without reading every task there is, which is what a list of versions waited for in a long record.

Schema version 51 (v0.58.0) keeps the checks of `next` beside those of the main branch, and tells a check that was cancelled from one that failed.

Schema version 48 (v0.57.0) adds how the checks of each project's main branch stand, and version 49 when each commit was authored.

Schema version 35 (v0.45.0) adds when a version was [installed and deployed](/rigger/reference/note/#installed-deployed), and takes what the release engine had said of them in the text of its events: its own two sentences, not what a person wrote about a release in other words.

Schema version 25 (v0.23.0) adds a version's delivery, the registries it reached and who said so - the release engine or GitHub - and the day a question is due.

Schema version 4 adds the full-text index that [`rigger find`](/rigger/reference/find/) searches, and the moment a version was tagged - the day alone cannot tell apart releases that shipped hours apart. The database is copied aside before migrating - the copy is named for the schema it holds - and an older rigger refuses a database it does not understand rather than damaging it.

## Running it on a schedule

`sync` is a plain binary, so a scheduler runs it directly - no wrapper script, which matters where PowerShell's execution policy refuses one.

On Windows, once a day at nine:

```console
> schtasks /create /tn "rigger sync" /tr "%LOCALAPPDATA%\Programs\rigger\rigger.exe sync" /sc daily /st 09:00
SUCCESS: The scheduled task "rigger sync" has successfully been created.
```

On Linux or macOS, the same as a crontab line:

```
0 9 * * * ~/.local/bin/rigger sync
```

Running it when nothing has changed costs a walk of recent history and prints nothing, so a daily schedule is not something you have to think about again.

## Projects with no repository

A [service project](/rigger/reference/project/) - a place the record keeps for itself - has no git to read, and `sync` does not ask; nor does it ask about a [folder](/rigger/reference/project/#project-add), work made of files with no repository. Syncing everything passes over both in silence; naming one says so once rather than reporting a missing repository as a problem.

## Related

- [`doctor`](/rigger/reference/doctor/) - the mismatches across every project.
- [`context`](/rigger/reference/context/) - where activity reaches a session.
- [`import`](/rigger/reference/import/) - the plan that git is checked against.
