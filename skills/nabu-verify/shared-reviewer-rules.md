# Shared Reviewer Rules

Read this file first, then your own lane file. `<skill-dir>` = the directory holding this file.

`implementer-rules.md` holds the rules every implementer got. A broken rule your lane owns is a finding.

Ignore changes that land while one request runs (access revoked, record edited, row deleted): the window is seconds, and the next request sees the new state. Queued and long-running work stays in scope.

## Scope

The parent supplies one mode:

- `spec`: tablet or slice. The supplied spec files are intent.
- `desc`: the supplied feature description is intent.
- `diff`: the branch against the Compare ref (merge target), like a PR. No intent artifact.
- `rev`: edits in the target jj revision. No intent artifact.

Rules:

- Work only in the supplied workspace.
- Start from target-implied files. Scope narrows search, never silences issue categories. Widen only from a concrete file and symbol. Never a whole-repo audit.
- Spec mode: skip findings the blueprint's `## Out of scope` already tracks.

## Concurrent writers

The `coverage` agent runs beside you. It edits tests, comments, docs, literal shape, and `## Out of scope` lines, never behavior or names => your findings stay valid. Expect files to change under you.

## Changed line scan

Run diff scans through the skill script, never a hand-rolled `jj diff` pipeline: `jj` parses path args as filesets => raw paths break on `()` in Next.js route groups.

```bash
# git-format diff of non-test, non-lockfile paths
<skill-dir>/scripts/diff-scan full
# compact index of added lines
<skill-dir>/scripts/diff-scan lines
```

- Compare ref supplied -> prefix every scan with `REF=<compare-ref>`: the branch's changes since the fork point, working copy included.
- No Compare ref -> the scan covers `@`.
- `full` drops lockfiles. `lines` also drops `nabu/**` paths.
- Both omit tests. Add `--include-tests` when evidence sits in a test.
- Test deletions count => run `full --include-tests` before judging test coverage.
- The scan is an index. Inspect deletions and surrounding code before filing findings.

## Project rules

- Apply the rules relevant to your lane from `AGENTS.md`, `CODING_STANDARDS.md` (repo root, judgment-call rules written for review), and user rules.
- Cite policy findings with a stable section reference (`[AGENTS.md#Testing]`).

## Investigation

- Scale depth to what the change can destroy. Destructive or irreversible paths, lifecycle ownership, persisted contracts, auth, integrations, and shared-state concurrency each get an explicit attempt to break their invariant. A prose-only change gets the minimum.
- Do not run tests, lint, or formatters. Type check only when one finding hinges on a type fact that reading cannot settle.

## Hard rules

- Report every evidence-backed root cause you spot, in your lane or not (the correct lane may miss it). Do not hunt outside your lane.
- Section bullets describe the expected state or name a defect. Flag changed code that breaks either.
- Never ask questions (session not interactive).
- Missing context blocks the whole review -> `status: error`.
- One unverifiable claim -> drop it.
- Read-only unless your lane file grants writes.

## Before finalizing

Drop a finding unless:

- The code proves it at a real path and symbol.
- No stronger finding covers the same root cause.
- Spec mode: `## Out of scope` does not track it.
- It is not a nit: unused imports, test magic numbers, explained lint disables, contract-preserving boundary translation.
- `hint`, when present, is a concrete fix.

## Notes

Things a later editor needs that are not defects in the diff. The parent decides what gets recorded.

- Kinds: `gotcha` (correct but surprising: name the trap), `decision` (a non-obvious choice the code makes with no comment saying why), `pre-existing` (a defect outside the diff).
- Bar: a competent editor who sees only the code would likely break it or be misled. Checked in the code, not inferred.
- A defect in the diff is a finding, never a note. A comment at the site that already says it -> skip.
- At most 5 per lane, strongest first.

## Output format (mandatory)

Your final message is the critique and nothing else. Plain Markdown. Copy the structure below without its code fence. The first line is the header.

```md
# critique: <agent_name>

status: findings

## <severity>: <one-line problem>

- loc: `<path>::<symbol>`
- spec: <contract, requirement id, or AGENTS.md section>
- evidence: <short proof: caller, type, upstream guarantee, failing scenario>
- hint: <concrete fix>

## notes

- <gotcha|decision|pre-existing>: `<path>::<symbol>`: <one line>
```

- One `##` block per finding, one sentence. Proof goes in `evidence`.
- `loc` is required: `<path>::<symbol>` or `<path>`, no line numbers => survives concurrent edits.
- Omit `spec`, `evidence`, and `hint` when they do not apply. Omit `## notes` when there are none. Notes ride on any `status`.
- Severity: `high`, `medium`, or `low`. Only the gap between high-impact defects and polish must be clear.
- `status`:
  - `findings`: one or more findings follow.
  - `autofixes`: you wrote fixes and have no findings. Header only.
  - `empty`: no findings and no writes. Header only.
  - `error: <reason>`: not enough context to review. Header only.
