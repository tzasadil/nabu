---
name: nabu-retire
description: Use when finished nabu tablets or completed stacks should be deleted instead of archived. Version control history keeps the artifacts.
---

# Nabu Retire

Deletes whole finished tablets. A stacked tablet goes with all its slices. Nothing moves to `nabu/archive/`: version control history keeps every artifact. `nabu-archive` is the alternative that keeps a dated copy in the tree.

A blueprint is not long-term documentation. Before its folder goes, its lasting decisions move into code comments and its backlog gets a new home.

A non-zero `nabu` exit stops the tablet it ran for. Show the user its `error:` and `fix:` lines.

Run `nabu` and write files from the repo root: its paths are root-relative.

## Workflow

1. **Select**
   - Prefer explicit names or the session tablet.
   - No target -> `nabu list`. Prefer the only active tablet, then the only one marked `ready to archive`. Otherwise ask with multi-select.
   - Slice target (`<tablet>/<slice>`) -> name the tablet that would go and ask whether to retire it whole.
   - Announce the resolved set.
2. **Check state.** `nabu status <tablet>` for each. Not `ready to archive` -> show what is open and ask before going on.
3. **Check decisions in code.** Run `python3 <nabu-verify skill dir>/scripts/check_markers.py <folder>` for the tablet, or for every slice of a stack. Verify already wrote the markers.
   - Clean -> nothing to do.
   - An entry without a marker, or one whose marker no longer resolves -> propose a short why-comment at the code it governs, or `(no code site: <why>)`.
   - An entry that is no longer true -> report it, no comment.
4. **Settle the backlog.** Read the tablet's `backlog.md`, or every slice's `backlog.md` for a stack. Propose one disposition per item:
   - **move:** into a new tablet. Name it now, create it in step 6.
   - **todo:** stays as the `TODO:` comment its marker points to. Write one only when step 3 found it missing, and only for a known shortcut in shipped code.
   - **drop:** discarded. It survives only in history.
   - No `keep`: nothing stays in the tree.
5. **Approve.** Ask once for the whole set: tablets to retire, proposed comments, and every item disposition. Retiring deletes the folders.
6. **Retire each tablet.**
   - IFF `.jj/` exists: the whole run lands in one revision. `@` empty -> `jj describe -m "retire <tablets>"`, else `jj new -m "retire <tablets>"`.
   - Write its approved comments and `TODO:`s, then delete `nabu/tablets/<tablet>/`.
   - Only for a deleted tablet, run its `move` writes (`nabu new`, then the item text).
   - A failed tablet is reported with its writes skipped, and the rest continue.
7. **Check.** `nabu list` no longer shows any retired tablet.
8. **Report.** Retired tablets, comments and `TODO:`s written, moved items with their new tablets, failed tablets with causes and skipped writes. Name how to find a retired tablet again: `jj log -r 'files("nabu/tablets/<tablet>")'`, or `git log -- nabu/tablets/<tablet>` without jj.
