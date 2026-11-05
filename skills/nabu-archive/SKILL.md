---
name: nabu-archive
description: Use when archiving finished nabu tablets or completed stacks.
---

# Nabu Archive

Archives whole tablets. A stacked tablet moves with all its slices.

A non-zero `nabu` exit stops the tablet it ran for. Show the user its `error:` and `fix:` lines.

Run `nabu` and write files from the repo root: its paths are root-relative.

## Workflow

1. **Select**
   - Prefer explicit names or the session tablet.
   - No target -> `nabu list`. Prefer the only active tablet, then the only one marked `ready to archive`. Otherwise ask with multi-select.
   - Slice target (`<tablet>/<slice>`) -> name the tablet that would move and ask whether to archive it whole.
   - Announce the resolved set.
2. **Check state.** `nabu status <tablet>` for each. Not `ready to archive` -> show what is open and ask before going on.
3. **Settle deferred work.** Read `## Out of scope` of the tablet file, or of every slice file for a stack. Propose one disposition per deferred item (plain boundary lines need none):
   - **keep:** stays in the archived blueprint, and its tagged comment stays in code.
   - **drop:** discarded. Delete the line and the tagged comment its marker points to, unless another entry links it or it still holds a lasting point: then cut only the dropped part.
4. **Approve.** Every proposed disposition is `keep` -> no question, archive and list them in the report. Else ask once for the whole set: tablets to archive plus every item disposition. Archiving removes tablets from the active workflow.
5. **Archive each tablet.** Apply its `drop` deletions, then `nabu archive <tablet>`. A failed tablet is reported, and the rest continue. Never move files yourself.
6. **Report.** Archived tablets with their new paths, kept deferred items with no code site (they have no other home, so the user decides whether one becomes a new tablet or an issue), and failed tablets with causes.
