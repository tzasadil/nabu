---
name: nabu-retire
description: Use when finished nabu tablets or completed stacks should be deleted instead of archived. Version control history keeps the artifacts.
---

# Nabu Retire

Deletes whole finished tablets. A stacked tablet goes with all its slices. Nothing moves to `nabu/archive/`: version control history keeps every artifact. `nabu-archive` is the alternative that keeps a dated copy in the tree.

A blueprint is not long-term documentation. Before its file goes, its lasting decisions move into code comments and its deferred work gets a new home.

A non-zero `nabu` exit stops the tablet it ran for. Show the user its `error:` and `fix:` lines.

Run `nabu` and write files from the repo root: its paths are root-relative.

## Workflow

1. **Select**
   - Prefer explicit names or the session tablet.
   - No target -> `nabu list`. Prefer the only active tablet, then the only one marked `ready to archive`. Otherwise ask with multi-select.
   - Slice target (`<tablet>/<slice>`) -> name the tablet that would go and ask whether to retire it whole.
   - Announce the resolved set.
2. **Check state.** `nabu status <tablet>` for each. Not `ready to archive` -> show what is open and ask before going on.
3. **Check decisions in code.** Run `nabu check <tablet>` once: it checks every slice of a stack. Verify already wrote the markers.
   - Clean -> nothing to do.
   - An entry without a marker, or one whose marker no longer resolves -> link an existing tagged comment that covers it (any tag), else propose a short comment with its tag (`DECISION:`, `GOTCHA:`, `TODO:`, `ASK:`) at the code it governs, or `[[none: <why>]]`.
   - A contract whose proof no longer resolves -> report it: the test that guarded it is gone.
   - An entry that is no longer true -> report it, no comment.
4. **Settle deferred work.** Read `## Out of scope` of the tablet file, or of every slice file of a stack. Propose one disposition per deferred item (plain boundary lines need none):
   - **keep:** stays as the `TODO:` comment its marker points to. Write one only when step 3 found it missing, and only for a known shortcut in shipped code.
   - **drop:** discarded. Delete the `TODO:` comment its marker points to, unless another entry links it or it still holds a lasting point: then cut only the dropped part. The line goes with the tablet and survives only in history.
5. **Approve.** Ask once for the whole set: tablets to retire, proposed comments, and every item disposition. Retiring deletes the tablet files and stack folders.
6. **Retire each tablet.**
   - IFF `.jj/` exists: the whole run lands in one revision on top of the stack that holds only the retirements => it ships as the top PR and the slices stay untouched.
     - Top: the revision the caller names, else `heads(@::)`. More than one head -> ask which.
     - Top empty with no description (a leftover working copy) -> `jj edit <top>`, then `jj describe -m "retire <tablets>"`. Else `jj new <top> -m "retire <tablets>"`.
   - Apply its `drop` deletions, write its approved comments and `TODO:`s, then delete `nabu/tablets/<tablet>.md` with its `<tablet>.handoff.md`, or the stack folder `nabu/tablets/<tablet>/`.
   - A failed tablet is reported with its writes skipped, and the rest continue.
7. **Check.** `nabu list` no longer shows any retired tablet, and no `nabu/tablets/<tablet>.handoff.md` remains.
8. **Report.** Retired tablets, comments and `TODO:`s written, every deferred item with no code site (the tablet was its only home, so the user decides whether one becomes a new tablet or an issue), and failed tablets with causes and skipped writes. Name how to find a retired tablet again: `jj log -r 'files("nabu/tablets/<tablet>.md") | files("nabu/tablets/<tablet>")'`, or `git log -- nabu/tablets/<tablet>.md nabu/tablets/<tablet>` without jj.
