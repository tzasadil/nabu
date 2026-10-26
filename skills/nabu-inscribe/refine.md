# Refine

Critique one proposed tablet or slice, resolve verified findings, leave its artifact bundle coherent.

## Setup

- `{skillRoot}` is this file's directory.
- Resolve absolute reviewer paths under `{skillRoot}/reviewers/`.
- Run `nabu` and write artifacts from the repo root: its paths are root-relative. Prefix the root to pass reviewers absolute paths.
- Target only the current folder (a plain tablet or one slice): the directory of the `tracks:` file in `nabu instructions build <target>`. For a slice, also read and pass the absolute `stack.md` path as dependency context.
- Resolve a user-supplied artifact file or pointer to its parent folder.
- Pass the active jj workspace so reviewers inspect the same files.

## Sources of truth

- Resolve artifact paths from the `write:` and `read:` lines of `nabu instructions` (`nabu status` prints none).
- Conflict precedence: user requirement, then `blueprint.md` contracts.
- `## Out of scope` is non-normative. Deferred work cannot silently rewrite contracts.

## Reviewer contract

- Spawn each reviewer read-only, once per phase run.
  - Artifacts: `nabu-artifacts` agent. Fallback: explore agent.
  - Opponent: `nabu-opponent` agent. Fallback: explore agent.
- Spawn strictly in order: artifacts, resolve, opponent, resolve. Never in parallel: the opponent must critique the fixed bundle.
- Pass only the target paths, the user request text, and the absolute paths of `{skillRoot}/reviewers/shared.md` and the reviewer's instruction file.
- Fenced `md` containing parseable XML with `<critique agent="..." status="findings|empty|error">`.
- `empty` = clean.

## Phase 0: Bundle check

Reviewers spent findings on paths, stray checkboxes, and `UNCERTAIN` placement a script can see (L15, L16). Run it first, fix every error, rerun until clean:

```bash
# use to catch unresolved contract paths, stray or placeholder checkboxes, dead jj IDs, misplaced UNCERTAIN
python3 {skillRoot}/scripts/check_bundle.py <folder>
```

- Exit 2 = wrong folder or no `blueprint.md`. Build `blueprint.md` or pass the slice folder, then rerun.
- A missing path in an existing folder is a warning: a contract may name a file the build creates. Confirm it is new, else fix the typo. A missing folder is an error: a typo or a stale premise.

## Phase 1: Artifact critique

- Reviewer contract with `{skillRoot}/reviewers/artifacts.md`.
- Stack mode: judge current-slice responsibility, dependencies, cross-references, and slice numbering against `stack.md`.

## Phase 2: Resolve (edit artifacts)

1. Run both commands, then read every path in the `read:` line:

   ```bash
   # use to load artifact paths and build-instruction context
   nabu status <target>
   nabu instructions build <target>
   ```

2. Parse each `<finding>`. One internal disposition:
   - **REJECT:** evidence proves the finding wrong. Leave artifacts unchanged.
   - **FIX:** smallest coherent artifact edit. Unobserved speculative concern -> `## Out of scope` only.
   - **ASK:** product intent is missing. Default here when even slightly unsure. Ask one answerable question with the `asking-question` skill. Leave that finding unchanged.
3. Behavioral fixes: update blueprint contracts and decisions. A changed ticked contract goes back to `- [ ]`. Blueprint is not a requirements dump and not a step list.
4. Re-read the bundle for contract, flow, and terminology consistency.
5. The Phase 0 bundle check. Fix and rerun until clean, or report a tool/schema blocker.

## Phase 3: Opponent critique

- Run the reviewer contract with `{skillRoot}/reviewers/opponent.md`.
- Opponent findings use `<alternative>` instead of `<fix>`.
- Immediately repeat Phase 2 for opponent findings.

## User-facing output

- One short status line per review, or combine both.
- `ASK:` block only for unresolved user decisions.
- Keep internal dispositions out of the user-facing response.

## Handoff

- Both reviews resolved, no unresolved `ASK:` -> end this skill, then continue to `/nabu-build <target>`. Default in every cycle and every slice. Stack mode: build the current slice only, and name it.
- Unresolved `ASK:` -> stop and ask. After the answer, apply it, rerun the bundle check, then continue to `/nabu-build` without offering.
- Several tablets in one request -> inscribe, build, and verify each in order.
