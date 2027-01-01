---
title: What 1.0 promises
description: What stays as it is through every 1.x, what may change in any version, and how the promise is kept.
---

A script, a hook, an assistant's habit: once something is built on rigger, an update should not break it. From 1.0 on this page is the promise. Until then it says what 1.0 will promise, and a change that breaks something is named in the [changelog](https://github.com/lacodda/rigger/blob/main/CHANGELOG.md) of its version.

## What stays

Through every version 1.x:

| What | The promise |
| --- | --- |
| [Commands](/rigger/reference/commands/) | Every command, argument, option and value it takes is there under the name it has. A call that worked goes on working: nothing new is asked of it. |
| [`--json`](/rigger/reference/commands/#json-output) | Every field in the tables of the pages is there, under its name and with its type. A field that is never `null` does not become one that can be. |
| [Tools of the server](/rigger/reference/mcp/#tools) | Every tool and argument is there under the name it has, and no call needs an argument it did not need. |
| [Exit codes](/rigger/reference/commands/#exit-codes) | They mean what the table says. |
| [Settings](/rigger/reference/config/) and variables | Every setting of `rigger config`, and every `RIGGER_` variable these pages tell of. |
| The record | It is yours, in one file on your disk. A record that any earlier rigger wrote, from 0.1 on, opens in 1.x with everything in it, and a [copy](/rigger/reference/backup/) is taken before it is changed. |
| Where it goes | Nowhere on its own. rigger has no server and counts nobody. What it asks, it asks GitHub about your repositories, through your own `gh`, and about its own newest release. |

New commands, options, fields and tools come in any version. So a reader of `--json` passes over a field it does not know.

When something has to go, the version that decides it says so in the changelog, and it goes with 2.0.

## What may change

In any version, without being called a break:

- **The words.** What a screen, an error, a hint or the [packet](/rigger/concepts/context-packet/) says, and in what order. A program reads `--json`.
- **What is chosen.** Which project the [queue](/rigger/reference/queue/) names first, how [`task find`](/rigger/reference/task/) weighs its matches, what the packet leaves out to fit its budget.
- **The texts that ship**: the skill, the rituals and the skeletons of documents. The ones you wrote in their place stay yours.
- **The tables inside the record.** Open the file with SQL and the next version may have moved what you read; what a command prints is the way in.
- **The crate as a library.** Its Rust interface is there for rigger's own window. [`lacodda-mcp`](https://crates.io/crates/lacodda-mcp), the server's protocol, is a crate with versions of its own.
- **Early builds**, `-alpha` and `-beta`: they are there to be changed.

## An older rigger on a newer record

Several programs may work on one record - the command line, a server in each session of an assistant - and an update replaces them one after another. So a version that only adds to the record leaves the older ones working on it. One that cannot says so in the changelog: from then on an older rigger stops with "newer than this rigger understands", and changes nothing.

## How it is kept

Commands, fields, tools, settings and variables are written down in one file of the repository, [`tests/surface.txt`](https://github.com/lacodda/rigger/blob/main/tests/surface.txt), a promise a line. A test reads the same out of the program on every commit: inside 1.x, a line that is gone fails the build, and so does an argument that a call has to have from now on.

The exit codes are run against their table. And a record is walked through every schema there has been, taking in at each what a rigger of that day could write; a copy of it from each of them is opened by the program as it is, and everything written has to be there.
