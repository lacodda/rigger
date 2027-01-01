# ADR 0019: One archive for every Linux

- Status: accepted
- Date: 2026-12-28

## Context

The archive for Linux was built on GitHub's newest Ubuntu against its C library, and asked every machine for one as new: glibc 2.39. On Ubuntu 22.04 and Debian 12 rigger did not start, and on Alpine there was nothing to start it with. The installer unpacked it, said "Installed", noted that the assistant was not connected, and left with 0. Nobody had tried it on a machine that was not GitHub's own: found by walking the README on clean ones (2026-12-28).

An older Ubuntu to build on moves the line and not the problem: the machines GitHub offers go out of service, and Alpine and NixOS stay outside.

## Decision

1. The archive for Linux is `x86_64-unknown-linux-musl`, linked statically: it asks for a kernel and nothing else.
2. The Linux job lints, tests and builds for that target, so what is tested is what goes out. A build linked to anything is not packed.
3. The installers start what they brought before it takes the place of what is there: a program that does not run on the machine changes nothing on it.
4. After every release, `first-minute.yml` walks the README on clean machines: the line it gives, then a first project and a first version.

## Consequences

- The name of the archive changed with v0.72.0. An older rigger for Linux asks the page for the old name: there the README's line is the way over.
- musl looks names up by itself: `/etc/passwd` and DNS, without the plugins glibc loads. rigger takes the home directory from `HOME` and reaches the network through `gh` and over HTTPS, so it asks for neither.
- The static build is slower by a few parts in a hundred, 15 at the worst: 97 ms for a search over thirty thousand events where it was 85, 520 for the packet where it was 455.
- `cargo install` builds against whatever C library the machine has, as before.
