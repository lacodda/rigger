# ADR 0020: A damaged record is put back with its own words

- Status: accepted
- Date: 2026-12-30

## Context

The record is one file, and a copy of it is taken once a day. A file whose pages were spoilt - a disk, a sync that wrote half of it - gave whatever SQLite says to whatever command came upon the page, and everything else went on as if nothing had happened. Going back was `rigger restore <COPY>` by a name one had to know, and what had been written since that copy was gone without a word. With forty random pages of a grown record overwritten, all but one row in a hundred could still be read by its number.

## Decision

1. `doctor` reads the whole of the record before anything else: every page, every link between rows, every word of the search index against the texts. On a fault it leaves with 1 and names the newest copy that is whole. Nothing else is said, for all of it would be read out of the damaged file.
2. A command that comes upon damage says so in the record's terms and names the copy, never in SQLite's.
3. `restore` over a damaged record begins with the copy and puts over it what the damaged file still tells:
   - a table every page of which is whole goes over as it is, with what was deleted from it;
   - of any other each row is asked for by its number, and one that reads takes the place of the copy's;
   - a row that does not read stays as the copy has it, and one that names a row that is not there loses the link, or goes when it is nothing without it.
4. What was taken, changed and lost is counted and said. The damaged file is laid aside first, byte for byte.
5. A copy of another record is never mixed with the damaged one: they are the same by name, or by a project that began in both at the same moment.
6. `init` does not begin a record beside copies of one. An empty record in the place of a lost one looks like everything is gone, and the next day's copy would say the same.

## Consequences

- The later word wins and nobody is asked, row by row: whoever has lost a file has no way to judge.
- Damage inside a text that left its page whole is not seen by SQLite and comes over with the row. Values of the wrong type and hashes that do not fit are refused.
- The whole reading costs half a second for forty megabytes, so it is `doctor`'s and not every command's.
- A file held open by a server is written in place, since Windows does not let it be replaced.
