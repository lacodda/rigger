# ADR 0021: A server answers by the program installed

- Status: accepted
- Date: 2027-01-01
- Extends: [0013](0013-one-mcp-server-for-the-line.md), [0017](0017-a-migration-that-only-adds-locks-nobody-out.md)

## Context

A server lives as long as the conversation that started it. Left open, that is days; an update puts a new program on the disk meanwhile, and the running one does not change. ADR 0017 lets it go on working on a record the new one has only added to, which is right for the shape of the data and says nothing of its meaning.

Five such servers, started before v0.55.0, were still at work a week after it. They read the tag `v2.0.0-alpha.4` as v2.0.0, as rigger did before that version, and closed the milestone at every reading of the repository - in two projects, beside a program that knew better. Nobody was told: the record looked like a release had happened.

## Decision

1. A server remembers the file it was started from: its place, its length and when it was written. Before each request it looks whether another file lies there.
2. Once one does, the request is that program's to answer. It is started as `rigger mcp`, given the opening, the one request and the end of the input, and what it answers is passed on. A process a request: nothing to keep alive, nothing to restart at the next update, and a cost of some tens of milliseconds.
3. A program that does not start is tried for a second and a half, since it may be on its way to its place. After that the call is refused, in words the model can act on. The old program does not answer instead: that is the very thing this is against.
4. Where the file was only taken away, or is as it was, the server answers itself, and refuses a record that a rigger in another place has moved past it, as every command does when it opens one.
5. The sitting stays with the server. It is held by a lock of this process, and the process is there for as long as the assistant is. Closing it is the new program's, as it was before.

## Consequences

- A client keeps the list of tools it was given. A new tool, or a new argument, is seen once the server is started again; a tool taken away since is refused by the new program in its own words.
- A server older than this decision cannot be told of it. What such a one closes by an early build, `sync` opens again.
- The same holds of every server in the line: an old one goes on as it was. This one is written so that it can move into `lacodda-mcp` as it stands.
