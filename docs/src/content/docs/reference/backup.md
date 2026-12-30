---
title: backup
description: Copy the record aside, prove the copy, and send it to a second place.
---

```
rigger backup [--keep N] [--list] [--json]
```

Copies the database beside itself, stamped with the schema it holds and the moment it was taken, puts the same copy into the second place the profile names, and thins out what is there.

```console
$ rigger backup
Copied to C:\Users\you\AppData\Local\lacodda\rigger\data\profiles\line\rigger.v55-20270104-120253.bak.gz
and to    D:\copies\line-7cfe8835\rigger.v55-20270104-120253.bak.gz
Deleted 2 older copies: the 3 newest stay, one of each day for a week and one of each week for two months.
```

The copy goes through SQLite's own backup interface rather than a file copy, so it is consistent even if something else has the database open. It is read back before it is called a copy: every page of it by SQLite, and the packed file by what gzip says of its contents. One that does not read back is not kept, and one cut short by a power failure has a name no copy has.

A copy is an ordinary SQLite database packed with gzip - `gunzip` and any SQLite open it, with no rigger at hand. Until v0.64.0 it was not packed, and those copies are read as before.

With `--json`, taking a copy prints where it went and what was deleted; `--list` prints the copies.

<!-- json: backup -->
| Field | Type | Meaning |
| --- | --- | --- |
| `backup` | string | The path of the copy just taken. |
| `removed` | array | The older copies that were deleted, in both places. |
| `removed[]` | string | The path of one deleted copy. |
| `elsewhere` | object or null | The second place; null when the profile names none. |
| `elsewhere.folder` | string | This record's folder in it. |
| `elsewhere.path` | string or null | The copy put there; null when it could not be. |
| `elsewhere.error` | string or null | Why it could not; null when it is there. |
| `backups` | array | With `--list`: the copies beside the record, newest first. |
| `backups[]` | object | One copy. |
| `backups[].path` | string | The copy's path. |
| `backups[].taken_at` | string or null | The moment in the copy's name, in RFC 3339 UTC; null when the name holds none. |
| `elsewhere.reachable` | boolean | With `--list`: whether that folder is there. |
| `elsewhere.backups` | array | With `--list`: the copies in it, newest first. |
| `elsewhere.backups[]` | object | One copy. |
| `elsewhere.backups[].path` | string | The copy's path. |
| `elsewhere.backups[].taken_at` | string or null | The moment in the copy's name, in RFC 3339 UTC; null when the name holds none. |

## The second place

A copy beside the record is against a mistake: a migration that went wrong, a week of notes written into the wrong project. Against the loss of the disk it is nothing, because it is on that disk. So name a second place - a folder on another disk, or one a cloud carries away:

```console
$ rigger profile set --copies D:\copies
```

The folder has to be there already, so that a mistyped name does not quietly become one. From then on every copy goes to both. Each record keeps to a folder of its own in it, named by the profile and by the record - `line-7cfe8835` - so two computers can share a place and never thin out each other's copies.

A place out of reach, a disk not plugged in, is said and is no failure: the copy beside the record has been taken by then. The next [`session end`](/rigger/reference/session/) carries today's copy there once it is back.

rigger sends nothing anywhere itself. What takes the folder off the computer is what already does: a synchronised folder, a network share, a disk you unplug.

## How long a copy stays

The newest 3 stay whatever their day - `--keep N` sets how many - and of the older ones the last of each day for a week and the last of each week for two months. A mistake is noticed the next day or the next month, not within the hour, and by count alone a day of ten sittings pushed out every copy of the days before it.

The copy just taken is never deleted, so `--keep 0` still leaves one.

`--list` shows what is there, newest first, without taking a copy:

```console
$ rigger backup --list
2 copies beside the record, newest first:
  rigger.v55-20270104-120253.bak.gz            today
  rigger.v55-20270103-190114.bak.gz            yesterday

1 copy in D:\copies\line-7cfe8835:
  rigger.v55-20270104-120253.bak.gz            today
```

The age comes from the moment in the name, not from the file's own timestamp: a copy that has been moved carries a timestamp saying when it was moved, while the name still says when the record inside it was true. A file whose name holds no readable moment is listed as `unknown` rather than given a guessed age.

## A copy that was not taken

A disk with no room, a folder out of reach, a record that is [damaged](/rigger/reference/doctor/#a-damaged-record): whatever stops a copy is said by the command that tried, and nothing of what was begun is left lying. From then on it is said to whoever comes, until a copy gets there (v0.74.0): [`today`](/rigger/reference/today/), the packet a session [begins with](/rigger/reference/context/) and [`doctor`](/rigger/reference/doctor/) name the place, the day of the last copy and what stopped the next one.

```console
$ rigger today
2027-01-07

no copy     in the second place since 2027-01-04: cannot reach D:\copies\line-7cfe8835: ...
```

A record on a disk with no room for the copy has none for the reason either. Then the days are what tells: a sitting that ended a day and more after the last copy should have had one.

## Automatically, at the end of a session

The record is one file, and a sitting that has just been written down is the work most worth insuring. So [`session end`](/rigger/reference/session/) takes a copy when the newest one predates today, and sends one to the second place when that has none of today:

```console
$ rigger session end sample
Session on sample closed, open since 2027-01-04T08:02:11Z.
...
copied the database to ...\rigger.v55-20270104-120253.bak.gz
and to    D:\copies\line-7cfe8835\rigger.v55-20270104-120253.bak.gz
```

A second sitting on the same day does not take another: today's copy is insurance enough. A copy that cannot be written is reported, but does not fail the close - the session has already ended, and an error there would invite a second `end` on a record that has none open.

## Before a migration, automatically

A migration rewrites the record. So when a newer rigger opens a database written by an older one, it takes a copy first and says where it went:

```console
$ rigger doctor
Migrating schema 54 -> 55; the previous database is saved as ...\rigger.v54-20270104-084102.bak.gz
```

A fresh database has nothing to lose and is not copied.

An older rigger may still be running then: a session begun before the update, or the window. When the migration only added to the record, the older one goes on working on it. When it changed what was there, the older one refuses the record and asks to be updated.

## What a copy holds

All that rigger keeps: projects, versions, tasks, sessions, events, every document with its history and every file of a hub, the line's own [templates](/rigger/reference/skill/#the-template), and the settings of the profile. What lies outside of the record is not in it: the repositories, which git has, and the [trays](/rigger/reference/tray/), which are folders of files.

## Related

- [`restore`](/rigger/reference/restore/) - puts a copy in place of the record.
- [If this computer is gone](/rigger/guides/lost-computer/) - the whole way back.
- [`doctor`](/rigger/reference/doctor/) - where the database is, and how old its newest copies are.
- [`session`](/rigger/reference/session/) - the sitting whose end takes a copy.
