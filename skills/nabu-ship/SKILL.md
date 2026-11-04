---
name: nabu-ship
description: Use when opening or updating stacked GitHub PRs for a nabu stack, a plain tablet, or any range of jj revisions.
---

# Nabu Ship

Opens one GitHub PR per revision, each based on the revision below it. Two or more PRs -> links them into one GitHub stack (stack view for reviewers, one-step merge up to any PR). A rerun after edits pushes the restacked revisions and reuses the open PRs.

- `nabu ship --help` lists the flags.
- A non-zero exit stops this skill. Show the user its `error:` and `fix:` lines.

## Workflow

1. **Select the range.**
   - Stack: the slice revisions `nabu-outline` created, described `<tablet> <N>: <slice>`. Bottom = slice 1, top = the highest slice to ship. The stack revision below slice 1 rides along in PR 1 => reviewers see `stack.md` there. An `archive <tablet>` or `retire <tablet>` revision above the last slice is the top of the range.
   - Plain tablet or one revision: `-r <rev>` in place of `-s` and `-e`. One PR, no stack link.
   - Base: the bookmark the user names, else the trunk bookmark (`trunk()`). Ask when unclear.
2. **Preview.** Show the user the printed PR chain.

   ```bash
   # use to preview the bookmarks and the PR chain; pushes and creates nothing
   nabu ship -t <base bookmark> -s <bottom rev> -e <top rev> --dry-run
   # one revision
   nabu ship -t <base bookmark> -r <rev> --dry-run
   ```

3. **Approve.** Ask once. Pushes and PRs are public, and `jj op restore` cannot take them back.
4. **Ship.** Same command without `--dry-run`. Report the PR URLs and the `stack:` line. `gh stack` missing or stacked PRs off for the repo -> `nabu ship` skips the link and says so. The PRs still work.

## After edits

jj rebases every slice above an edited one => rerun the same command. It pushes every restacked slice again. Open PRs keep their title and body. Where stacked PRs are on, the link also resets a base that drifted from the chain.
