# ADR 0018: What is leaned on is written down

- Status: accepted
- Date: 2026-12-28

## Context

1.0 promises that what somebody built on rigger goes on working through 1.x. The promise was kept by attention: a table held every field of `--json` to what is printed, but a field could be renamed together with its row, a flag could go with nothing said, and the tools of the server had no list at all. Nobody could say, of a given change, whether it breaks anything.

## Decision

1. The surface is a file, `tests/surface.txt`, one promise a line: every command, argument and value it takes, every field of `--json` with its types, every tool of the server with its arguments, every setting and variable of the environment that the pages tell of. A test reads the same things out of the program and the pages, and compares.
2. A line that is gone breaks whoever leaned on it. So does an argument that a command already there cannot be called without. Anything else that is new is an addition.
3. Inside a major version a break is refused, and `RIGGER_BLESS` does not write it down. The first version of a new major writes the promise anew.
4. Before 1.0 the file says "0": a break is written down, and stands in the diff of the commit that makes it.
5. One thing has one name. A second name is a line of the promise too, so it has to earn its place: `search` and `links` went, typed eight times in two months, and `plan` became the command that answers what the tool of the same name does.
6. The server offers what a session uses, and its list has a budget. The rest are commands.

## Consequences

- The words of a screen, an error or the packet are not in the file, and may change in any version. A program reads `--json`.
- A field that can now be `null` is a break: a reader that did not expect it falls over.
- The meaning of a field is not checked by this, only its name and type. That is what its row in the page is for.
