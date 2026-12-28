# ADR 0017: A migration that only adds locks nobody out

- Status: accepted
- Date: 2026-12-28
- Amends: [0002](0002-sqlite-is-the-truth.md) (who may work on a record of a newer schema)

## Context

Several programs work on one record at once: the command line, a server for each session of an assistant, the window. An update replaces the program on the disk; what was started before it runs on, as the older one. The first command after the update migrates the record, and from that moment every program of the older schema was refused with "newer than this rigger understands". A session's tools answered every call with that from then on. The early window, which is released after the command line and not together with it, stood locked until the next build of it was out.

Most migrations do nothing that would call for this: 35 of the first 60 only added a table, an index or a column, which an older program neither reads nor writes.

## Decision

1. The record says which programs may work on it: `open_to` holds the oldest schema whose programs can. A program that finds the record newer than itself goes on with it when `open_to` is not above its own schema, and refuses it as before otherwise.
2. `LOCKING` in `src/migrations.rs` lists the migrations an older program cannot work past. Any other one, from schema 60 on, only adds: a table, an index, a column that has a default or may be empty. A test reads the SQL and says which is neither.
3. A program working on a newer record changes nothing of its schema, and does not repair it.
4. A copy taken by a newer rigger is put back by an older one under the same rule.

## Consequences

- What a newer program adds, an older one leaves empty in the rows it writes. The newer one has to read an empty value the way it reads a row from before the migration, which it does already for every such row.
- A trigger locks, even one that only fills what was added: it may call a function of the connection that an older program does not have, and then every write of the older one fails.
- Schema 60 itself locks: programs before it do not know to ask.
