# ADR 0012: An early build closes no version

- Status: accepted
- Date: 2026-12-27
- Extends: [0005](0005-facts-from-git.md) (a tag is proof that a version shipped)

## Context

A milestone goes out in steps: `v2.0.0-alpha.1`, `v2.0.0-alpha.2`, and at the end `v2.0.0`. The record matches versions by their numbers, because hubs spell one version several ways, and by its numbers `v2.0.0-alpha.1` is `v2.0.0`. The first early tag would have shipped the milestone: its open tasks would have left the plan, the commits since the last release would have been counted from it, and the queue would have called the project done.

## Decision

An early build is a fact of its own, not a kind of version. A name with a hyphen and a word after the numbers is one (`db::is_early`), and it is told apart where a tag or a release engine's word enters the record, before anything is matched by number.

- `early_builds` holds them: the project, the name, the day, the moment and who said so. No status among the versions stands for one, so no reader of versions has to leave it out.
- Which version it leads to is what its numbers say, and is not repeated in a column.
- `mark_shipped` and `mark_released` refuse an early name, so a caller that forgets to ask gets an error and not a closed milestone.
- A stage is never an early build: `version add` and `version move` refuse the name, and a heading of a hub about one is prose.

## Consequences

- An early release does not count as a project's release: it does not settle a blocker, nor how long the project has waited in the queue.
- How far an early build got past its tag is in the event the engine wrote, not in a column, and GitHub is not asked about it. Nothing waits for that answer.
- A repository tagged this way before the record knew better keeps what was recorded: a version closed by an early tag is named by `sync` as closed with no tag, which is what it is.
