---
name: nabu-finalize
description: Use when a verified nabu tablet, stack, or jj revision range needs a final scan and green checks before its PRs open.
---

# Nabu Finalize

Gets a verified range ready for PRs: autofixes, scans the diff for what review misses, leaves every check green, then archives a finished tablet and deletes the handoffs it completes. The human is the gate, you are the radar.

- `{skillRoot}` is this file's directory.
- Run everything from the repo root. Quote file and line from the diff.

## Workflow

1. **Select the range.**
   - Stack: bottom = slice 1, top = the highest slice to ship. Plain tablet or one revision: the same revision as bottom and top.
   - Base: the bookmark the user names, else `trunk()`. Ask when unclear.
2. **Open a scratch revision.** jj: `jj new <top>`, no description. Every fix below lands there.
3. **Autofix.**
   - Fix commands: `just --list`, then `package.json` scripts (`format`, `lint:fix`) or tool config (`prettier`, `eslint`, `biome`, `ruff`). Ignore `scripts/check.sh`: it only checks. None found -> ask.
   - Run `bash {skillRoot}/scripts/scan.sh <base>` and keep its `CHANGED FILES` block.
   - Run the formatter and linter in write mode, scoped to those files when the tool allows. A fix outside them -> revert that file.
   - A lint error `--fix` cannot resolve -> fix it by hand when obvious and safe, else report it as a blocker.
4. **Scan.** Rerun `scan.sh <base>`, then work its blocks:
   - Risky added lines -> remove debug output. A hardcoded address outside dev config or tests -> warning.
   - `.orig` leftovers -> delete them. Blocker until gone.
   - Env vars -> each one production needs without a code default goes under `Env vars to add to GitHub`: the pipeline cannot set GitHub secrets and variables. Stale `.env.example` entries -> remove them.
   - Migration files in the diff -> follow [migrations.md](migrations.md).
   - Compose files, `Dockerfile*`, `.env*`, or deploy workflows changed -> mirror the change across dev and prod. A service, volume, port, or env reference in one compose file but not the other is a finding.
   - New infrastructure (queue, cache, object store, external API, database) -> its production provisioning exists in deploy config. Missing -> blocker.
5. **Green gate.** Format, lint, typecheck, and tests pass on the top tree before the report. Every earlier step can edit code => the gate runs after the last edit.
   - Commands: `scripts/check.sh` or `just --list`, then `package.json` scripts. No typecheck -> the build.
   - Format, lint, typecheck: in full every time. Tests: the full suite once, then the runner's related mode (`vitest related`, `jest --findRelatedTests`, `pytest <files>`) on files edited since the last green run. Full suite again only after an edit to shared config, a lockfile, a migration, or a widely imported module.
   - Fix every failure, including ones the diff did not cause. A red tree is never ready.
   - Done: all four green, no edit after the last green run.
   - A question to the user while a check is red names the red check.
   - No green after real attempts (flaky test, broken environment, product decision) -> list the failing command and output under Blockers and skip to the report.
6. **Route the fixes.** Each fix belongs in the revision that wrote the code it fixes => that slice's PR shows it.

   ```bash
   # moves each fix hunk into the range revision that last changed those lines
   jj absorb --into '<bottom>::<top>'
   ```

   - `absorb` leaves new files, hunks spanning two slices, and lines no range revision wrote. Squash each leftover file into the highest range revision that touched it, else into `<top>`: `jj squash -u --from @ --into <rev> <paths>`.
   - `jj log -r '(<bottom>::<top>) & conflicts()'` must be empty. A conflict -> `jj undo`, then squash that file into `<top>`.
   - Routing keeps the top tree => the gate stays green.
7. **Archive and clear handoffs.**
   - No blockers, the range reaches the tablet's last slice, and `nabu status <tablet>` says `ready to archive` -> jj: `jj new <top> -m "archive <tablet>"`. Run `/nabu-archive <tablet>` there, then continue here. The `archive <tablet>` revision is the new top => the move ships as the top PR and the slices stay untouched. `/nabu-retire` only when the user asks to delete instead of keep. Archive or retire changed code comments -> rerun format and lint.
   - Each `HANDOFF-*.md` in `nabu/` or at the repo root whose open work the range fully implements -> delete it. Lands in the `archive <tablet>` revision, else `jj squash -u --from @ --into <top> <path>`. Partly implemented -> keep it, list the open items under Warnings.
8. **Report.**

   ```
   # use as the readiness report
   ## Finalize: <bottom>..<top>

   ### Archived
   - <tablet> in <rev>, or "skipped: <why>"
   - HANDOFF-<topic>.md deleted in <rev>

   ### Autofixed
   - <file> -> <rev>, or "none"

   ### Checks
   - format / lint / typecheck: green, or the failing command
   - tests: green (full, or related to <files>), or the failing command

   ### Blockers
   ### Warnings
   ### Env vars to add to GitHub
   - VAR_NAME: used in <file>:<line>, <purpose>
   ```

## Handoff

No blockers -> show the report with the range and base, then ask before `/nabu-ship`. Ship pushes and opens PRs => never start it unasked.
