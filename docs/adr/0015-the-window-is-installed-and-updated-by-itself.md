# ADR 0015: The window is installed and updated by itself

- Status: accepted
- Date: 2026-12-27
- Extends: [0014](0014-the-command-line-and-the-window-are-one-library.md) (the command line and the window are one library)

## Context

The window is built beside the stable line for months, as early builds of 2.0.0, and is worth living in long before it is done. The command line goes on coming out every few days meanwhile, and stands behind every session of a coding assistant. Both work on one record.

## Decision

- **The window is an application of its own on the machine**: its installer, its folder, its identifier. An early build never replaces the installed command line, and a release of the command line never touches the window. What the two share is the record.
- **It updates itself, on a press, from one of two channels.** *Stable* gives the releases everybody gets; *Alpha* gives the early builds of the next major version as well, whichever is newer by number. A window that is itself an early build follows the alpha until its person says otherwise. An update is signed with a key of its own, and one whose signature does not hold is not installed.
- **A release that carries no window is not offered.** Every 1.x is the command line alone: a release is a window's when it has the file a window is updated from.
- **An early build goes out from `next` by CI**, from the commit that carries its number, once everything is green there. The tag is set last and by the same run. There is none for macOS before 2.0.0.
- **The window does not bring a record up unasked.** A command does, and says so to whoever typed it. From the window it would silently shut the record to the command line behind every session. So a record of an older rigger is shown as one, with what bringing it up does, and one of a newer rigger is left alone.
- **The window brings the command line with it.** Its installer carries `rigger` beside the window, and the window puts it in place as it starts, by running the installer script the command line has inside: one way of putting it on a machine, whoever does it. It does so where there is none, or an older one an installer put there. One of npm's or cargo's is left to them, and an early build never takes the place of a release.
- **What the page is sent is typed from Rust.** Every type that crosses is generated into `desktop/src/lib/api/generated/`, and a test holds the folder to the types.

## Consequences

- The key cannot be replaced: an installed window trusts the one it was built with. An early build may go out before there is a key; such a window installs nothing by itself and says where the next one is to be taken from.
- Going over to the alpha and back costs nothing, unlike in most programs: the record's schema moves on the stable line only, so both read it.
- Before 2.0.0 the window and the command line are two installations of two numbers, unless there was no command line before the window. From 2.0.0 one installer brings both, and either can still be updated alone.
