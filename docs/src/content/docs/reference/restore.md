---
title: restore
description: Put a copy of the record in place of the record.
---

```
rigger restore <COPY> [--check] [--json]
```

Puts what a copy holds in place of what the record holds. `COPY` is the name of one [`backup --list`](/rigger/reference/backup/) prints, the path of one, or a folder of copies, for the newest in it.

```console
$ rigger restore rigger.v55-20270103-190114.bak.gz
The record is as it was on 2027-01-03 at 19:01 UTC, yesterday.
               record     copy
  projects         12       12
  versions        214      213
  tasks           901      894
  sessions        388      386
  events         4120     4097
What stood here until now is kept in ...\rigger.v55-20270104-120611.bak.gz
```

The first column is what the record held until then, the second what it holds now: the difference is what went.

- **The copy is proven first.** It is unpacked and every page of it read. A damaged one, a file that is no record, or a record written by a newer rigger is refused, and nothing is changed.
- **What stood there is kept.** It becomes a copy like any other, so restoring the wrong one is undone the same way. A record too damaged to be copied is moved aside as `rigger.damaged-<moment>.db`.
- **Nothing has to be closed.** The pages are replaced through SQLite, so a session, a server or a window that has the record open goes on with what is in it now.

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
| `copy` | string | The copy that was read. |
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

## Related

- [`backup`](/rigger/reference/backup/) - takes the copies, and says how long each stays.
- [`doctor`](/rigger/reference/doctor/) - how old the copies are, and which projects are not on this computer.
