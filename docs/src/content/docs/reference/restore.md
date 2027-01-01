---
title: restore
description: Put a copy of the record in place of the record.
---

```
rigger restore [COPY] [--check] [--json]
```

Puts what a copy holds in place of what the record holds. `COPY` is the name of one [the list](#which-copy) prints, the path of one, or a folder of copies, for the newest in it.

```console
$ rigger restore rigger.v55-20270103-190114.bak.gz
The record is as it was on 2027-01-03 at 19:01 UTC, yesterday.
               before      now
  projects         12       12
  versions        214      213
  tasks           901      894
  sessions        388      386
  events         4120     4097
What stood here until now is kept in ...\rigger.v55-20270104-120611.bak.gz
```

The first column is what the record held until then, the second what it holds now: the difference is what went.

- **The copy is proven first.** It is unpacked and every page of it read. A damaged one, a file that is no record, or a record written by a newer rigger is refused, and nothing is changed.
- **What stood there is kept.** It becomes a copy like any other, so restoring the wrong one is undone the same way. A damaged record is no copy, and its file is kept as `rigger.damaged-<moment>.db`.
- **Nothing has to be closed.** The pages are replaced through SQLite, so a session, a server or a window that has the record open goes on with what is in it now.

## Which copy

With no copy named, `restore` lists what there is, with the day each was taken and what it holds beside what the record does (v0.74.0). A copy that does not unpack to what was packed is called damaged:

```console
$ rigger restore
                                               taken        projects versions    tasks sessions   events
  the record                                                      12      214      901      388     4120
  rigger.v60-20270104-120253.bak.gz            today              12      214      900      387     4102
  rigger.v60-20270103-190114.bak.gz            yesterday          12      213      894      386     4097
  rigger.v60-20270102-181530.bak.gz            2 days ago         12      213      889      383     4061
in D:\copies\line-7cfe8835
  rigger.v60-20270104-120253.bak.gz            today              12      214      900      387     4102
`rigger restore <COPY>` puts one in place of the record, which is kept aside; with --check it only looks.
```

## A damaged record

When [`doctor`](/rigger/reference/doctor/#a-damaged-record), or any other command, says that the record is damaged, it names the copy to put back. The copy is as old as the last sitting, and what was written after it is still in the damaged file: a damaged page takes the rows on it and no others. So since v0.74.0 what can be read of the damaged record is put over the copy:

```console
$ rigger restore rigger.v60-20270104-120253.bak.gz
The record is back: the copy taken on 2027-01-04 at 12:02 UTC, today, and what was written after it.
               before      now
  projects         12       12
  versions        214      214
  tasks           901      901
  sessions        388      388
  events         4120     4118
Taken from the damaged record, written after the copy: 1 task, 1 session, 16 events; and 5 rows changed since.
2 rows written after the copy could not be read, and are gone.
What stood here until now is kept in ...\rigger.damaged-20270104-180611.db
```

- A table that is whole is taken as it is, with what was deleted from it since. Of a damaged one every row that reads is taken, and the rest stays as the copy has it - a row deleted from it after the copy may come back.
- The later of two is the one that counts, so nothing the copy says stands over what was written after it.
- What is on no page that reads, and in no copy, is counted. When even the end of a table is not there to read, that is said instead: nothing can tell how much it was.
- The links are settled as if a lost row had been deleted, and the search index is made anew.
- Only a file of the same record is read for this: putting the copy of another record over a damaged one takes nothing from it.

To have the copy exactly as it was taken, put it back once more: the record is sound by then, and nothing is added to a copy that replaces a sound one.

## Looking first

`--check` proves a copy and says what it holds, and changes nothing. It is also how to find out that the copies in the second place are good for something before the day they are needed:

```console
$ rigger restore D:\copies\line-7cfe8835 --check
D:\copies\line-7cfe8835\rigger.v55-20270104-120253.bak.gz is sound: on 2027-01-04 at 12:02 UTC, today.
               record     copy
  projects         12       12
...
Nothing was changed. `rigger restore` without --check puts it in place of the record.
```

## On another computer

Where there is no record yet, `restore` makes one. The settings of the profile come with the copy, and are taken when the profile here has none of its own. The record is the same record, so its next copies go into the folder it had.

The projects are recorded where they lay on the old computer. When they lie elsewhere now, [`project moved`](/rigger/reference/project/#project-moved) says so for all of them at once. [If this computer is gone](/rigger/guides/lost-computer/) is the whole way, step by step.

## JSON

<!-- json: restore -->
| Field | Type | Meaning |
| --- | --- | --- |
| `copy` | string | The copy that was read. Without `COPY` there is `record` and `copies` instead of this and all below. |
| `taken_at` | string or null | The moment in its name, in RFC 3339 UTC; null when the name holds none. |
| `restored` | boolean | Whether the record was replaced; false with `--check`. |
| `holds` | object | What the copy holds. |
| `holds.projects` | integer | Projects. |
| `holds.versions` | integer | Versions. |
| `holds.tasks` | integer | Tasks. |
| `holds.sessions` | integer | Sessions. |
| `holds.events` | integer | Events. |
| `was` | object or null | What the record held before; null when there was none, or it could not be read. |
| `was.projects` | integer | Projects. |
| `was.versions` | integer | Versions. |
| `was.tasks` | integer | Tasks. |
| `was.sessions` | integer | Sessions. |
| `was.events` | integer | Events. |
| `aside` | string or null | Where the record as it was is kept; null when there was none, or with `--check`. |
| `salvaged` | object or null | What was taken out of a damaged record over the copy; null when the record was sound, or nothing could be read of it. |
| `salvaged.written` | object | What the copy had not. |
| `salvaged.written.projects` | integer | Projects. |
| `salvaged.written.versions` | integer | Versions. |
| `salvaged.written.tasks` | integer | Tasks. |
| `salvaged.written.sessions` | integer | Sessions. |
| `salvaged.written.events` | integer | Events. |
| `salvaged.others` | integer | Rows of everything else the copy had not: documents, links, settings. |
| `salvaged.changed` | integer | Rows the copy had, changed or deleted since. |
| `salvaged.gone` | integer | Rows that could not be read, and that the copy has not either. |
| `salvaged.cut_short` | array | The tables whose end could not be read. |
| `salvaged.cut_short[]` | string | The name of one. |
| `settings` | object or null | The settings the profile took from the copy; null when it keeps its own. |
| `settings.kind` | string | What the unit of work is: `line` or `tickets`. |
| `settings.roots` | array | Directories whose children are repositories; left out when none are set. |
| `settings.roots[]` | string | One such directory. |
| `settings.hubs` | string | The directory whose children are hubs; left out when not set. |
| `settings.trays` | string | Where the cards' trays are kept; left out when not set. |
| `settings.copies` | string | The second place; left out when not set. |
| `absent` | array | The projects in the work whose folders are not where the record says. |
| `absent[]` | object | One such project. |
| `absent[].project` | string | The project's name. |
| `absent[].path` | string | Where the record says it lies. |
| `absent[].remote` | string or null | Where its repository can be cloned from. |
| `record` | object | Without `COPY`: the record as it is now. |
| `record.state` | string | `sound`, `damaged`, `empty` or `missing`. |
| `record.holds` | object or null | What it holds; null when that cannot be counted. |
| `record.holds.projects` | integer | Projects. |
| `record.holds.versions` | integer | Versions. |
| `record.holds.tasks` | integer | Tasks. |
| `record.holds.sessions` | integer | Sessions. |
| `record.holds.events` | integer | Events. |
| `copies` | array | Without `COPY`: every copy there is, those beside the record first, each place newest first. |
| `copies[]` | object | One copy. |
| `copies[].path` | string | Where it is. |
| `copies[].taken_at` | string or null | The moment in its name, in RFC 3339 UTC; null when the name holds none. |
| `copies[].holds` | object or null | What it holds; null for one that does not read. |
| `copies[].holds.projects` | integer | Projects. |
| `copies[].holds.versions` | integer | Versions. |
| `copies[].holds.tasks` | integer | Tasks. |
| `copies[].holds.sessions` | integer | Sessions. |
| `copies[].holds.events` | integer | Events. |
| `copies[].error` | string or null | Why it does not read. |

## Related

- [`backup`](/rigger/reference/backup/) - takes the copies, and says how long each stays.
- [`doctor`](/rigger/reference/doctor/) - whether the record is sound, how old the copies are, and which projects are not on this computer.
