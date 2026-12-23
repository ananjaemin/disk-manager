---
name: disk-manager
description: Free disk space on the user's Macs with disk-manager. Use when the user asks about disk space, what can be deleted, or what happened to a deleted folder.
---

# disk-manager

Run `disk-manager`, or `/Applications/Disk Manager.app/Contents/Helpers/disk-manager`. Other Macs are in `hosts` in `~/.config/disk-manager/config.json`;
add `--host <name>` to reach one. The first scan takes several minutes, so run it in the
background. Later ones take seconds.

## 1. Scan and investigate

`scan --json` returns each item with its size, activity, history, reasons and what would be lost.

Items marked `check` need your judgment. Read what `reasons` and `history` point to: the git diff,
the thread, the script that names it. Find out what it was for and whether that work is finished.
Do not repeat a reason as if it were a finding.

## 2. Show groups and ask

Write in the user's language. Group items that share one decision, such as "finished worktrees".
For each group give the space it frees, what happens after deleting it, and the items inside.
For an item that needs thought, also give:

- what it is and why it exists
- whether someone is working on it now
- the last activity and what it was
- what is lost, and how to get it back

Keep facts and guesses apart: say what you checked, and mark a guess as a guess. If you found no
history, say so and do not recommend deleting it. Give sizes as "at least X", using `size.min`;
`size.max` counts blocks shared with other folders.

Then ask which groups to delete. Use the question tool with one option per group if there is one.
Mention `blocked` items only when they are large.

## 3. Delete what was chosen

    clean <plan> <id>... --confirmed

`--confirmed` states that the user approved exactly these items after seeing them. Never pass it on
your own judgment, for items they did not see, or because an earlier scan was approved.

An item with unsaved work needs its own question. Show the actual changes, then run it alone with
`--discard`. A backup is made first; tell the user where it is.

Report the free space before and after, and every item that was skipped with its reason. Never
delete a skipped item another way.

## Where did it go?

`log <text>` finds deleted items with their purpose, date, backup and how to restore them.
