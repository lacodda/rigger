---
title: If this computer is gone
description: What to do beforehand, and the way back afterwards.
---

A line of products is in two places: the code is in its repositories, and what is known about it - the plan, the decisions, the rules, the questions - is in the record. Git takes care of the first. This page is about the second.

## Beforehand: one command

Name a second place for the copies of the record: a folder a cloud already carries away, a network share, another disk.

```console
$ rigger profile set --copies D:\copies
```

That is all there is to do. The end of every day's first sitting puts a copy there, packed and read back, and old copies are [thinned out](/rigger/reference/backup/#how-long-a-copy-stays) by themselves. [`doctor`](/rigger/reference/doctor/) says how old the newest one is, and says so plainly when there is no second place at all.

Once in a while look whether a copy would really do:

```console
$ rigger restore D:\copies\line-7cfe8835 --check
```

## Afterwards

1. **Install rigger**, [as the first time](/rigger/getting-started/).
2. **Put the record back** from the folder of copies. The newest one is taken, and the profile takes the settings it had:

   ```console
   $ rigger restore E:\from-the-cloud\copies\line-7cfe8835
   The record is as it was on 2027-01-04 at 12:02 UTC, 2 days ago.
     projects         12
     versions        214
   ...
   The profile takes the settings it had then: `rigger profile show`.
   12 of its projects have no folder at the path it knows. If they lie elsewhere now: `rigger project moved <FROM> <TO>`; `rigger doctor` names them.
   ```

3. **Say where the projects lie now**, if it is not where they lay. One command for all of them, whichever system the old path was on:

   ```console
   $ rigger project moved C:\dev /home/you/code
   12 projects went from C:\dev to /home/you/code
     gadget  not there yet: git clone https://github.com/acme/gadget.git "/home/you/code/gadget"
     sample  /home/you/code/sample
   ...
   The profile's own settings went too: roots
   ```

   The commands it prints clone the repositories to where the record will look for them.

4. **Connect the assistant**: [`rigger connect`](/rigger/reference/connect/) writes the server, the skill and the hooks for this computer. The skill is made from [the line's own template](/rigger/reference/skill/#the-template), which came back with the record.
5. **Name the second place again** if it has another path here, and see that nothing is left:

   ```console
   $ rigger profile set --copies /home/you/cloud/copies
   $ rigger doctor
   ```

   The record goes on with the folder of copies it had.

## If only the file is damaged

The computer is there and the record is not what it was: a disk that is failing, a sync that wrote half of it. Whatever command comes upon that says which copy to go back to; [`rigger doctor`](/rigger/reference/doctor/#a-damaged-record) looks for it on purpose. Then one command puts the copy back, and with it [what was written since](/rigger/reference/restore/#a-damaged-record):

```console
$ rigger restore rigger.v60-20270104-120253.bak.gz
The record is back: the copy taken on 2027-01-04 at 12:02 UTC, today, and what was written after it.
...
Taken from the damaged record, written after the copy: 1 session, 8 events; and 3 rows changed since.
```

## What does not come back

- Work that was in no commit and no push: git's to keep, not rigger's.
- What was recorded after the last copy. At worst that is one day.
- The [trays](/rigger/reference/tray/) of a ticket desk: folders of files, which the record only points at.
