# ADR 0016: A release goes out in one pass

- Status: accepted
- Date: 2026-12-28
- Amends: [0008](0008-trusted-publishing.md) (what starts the publish)

## Context

A release was three runs one after another. CI checked the commit with the number on Linux, Windows and macOS; a program at a desk waited for it and pushed the tag; the tag started a workflow that built everything a second time on the same three systems, and another that waited for it before the registries. Machines with macOS are few, and a release asked for one twice. On v0.61.0 the first took four minutes to come, and for the second GitHub gave up after fifteen: "The job was not acquired by Runner". The release then stood until a person saw it, started the build again, started the publish again, and told the program at the desk to go on.

## Decision

1. CI on a release commit is the release. Each system packs the archive of what it has just tested, and when every job is green the last one lays out the page, tags the commit and puts the release out. The tag is set nowhere else, so it only names a commit that run found green.
2. A release is due when `Cargo.toml` carries a number no tag on origin has, a commit `chore(release): vX.Y.Z` says it, and no feature was committed since (`tools/release-due.mjs`). An early build of the next major goes out the same way from `next`, marked as a pre-release, without macOS and to no registry. A fix pushed over a red release commit goes out under the same number, with macOS checked again; the next version's work does not.
3. The page stays a draft until every file on it reads back with the SHA-256 of the file that was built. `SHA256SUMS` lists them for whoever downloads by hand.
4. The registries stay in `publish.yml`, started by name for the tag. crates.io and npm trust that file and no other, and changing it is the owner's to do in two web forms.
5. A run in which every failed job had no machine is started again by `rerun.yml`, five times at most. A run with a failure of its own is left alone.
   Since v0.70.0 the macOS job of a push asks for an Intel machine, builds the arm64 archive there and takes an arm64 machine when it is started again: that release waited 36 minutes for an arm64 one and got none, while an Intel one came in four seconds. The archive is then not run by the machine that built it; the daily run is on arm64 and tests the same commit.
6. Every commit on a branch is checked to the end. A push used to stop the run before it, which was cheaper, and left commits nobody had checked: a branch whose last run was stopped reads as unfinished, and a fix over a red release would have been stopped by the next push.

## Consequences

- A release needs one machine with macOS, not two, and no program waiting at a desk: `furca release run` waits for the run and finds the tag standing.
- The tag it then makes in the local clone is a second object of the same name; `git fetch --tags --force` takes the one that went out.
- A tag pushed by hand puts nothing out: `publish.yml` starts, finds no release page and stops. What is missing from a registry is sent by `gh workflow run publish.yml --ref vX.Y.Z -f tag=vX.Y.Z`.
