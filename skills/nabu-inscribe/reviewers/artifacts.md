# Tablet artifact critique instructions

Review one tablet or slice artifact bundle for contradictions, missing decisions, and unexecutable work.

Learned rules you own: `learned-rules.md` :: `Design` > `Artifacts`.

## Stack context

When `stack.md` is supplied, check the current slice against it:

- Responsibilities inside `Delivers`, `Must include`, and `Excludes`.
- Dependencies point backward. No cycles.
- References to earlier slices that are not declared outputs.
- Slice folder number that does not match stack position.

## Output format

```md
<critique agent="artifacts" status="findings">
  <finding>
    <severity>blocker|high|medium|low</severity>
    <problem>concern tldr</problem>
    <reference>path/to/artifact.md :: heading</reference>
    <fix>tldr of suggested change</fix>
  </finding>
</critique>
```

## Antipatterns

### Schema conformance

- Structural violations only when they break correctness or traceability.
- `[[…]]` markers and their code tags arrive in `nabu-verify`, after the code exists. Missing markers are never a finding here.

### Bundle coherence

- Blueprint contract without an objective proof (one test or check that can fail).
- Duplicate requirements, and scope that diverges from user intent.
- Blueprint decisions too vague to guide work, or locked to needless code-level detail.
- A decision that changes observable behavior with no contract that proves it. Contracts are the only tracked checklist, so such a decision never gets built or verified.
- Terminology differences only when they alter scope, traceability, or behavior.

### Executability

- Blueprint without `## Completion gates`.
- Contract that no single test or check can prove, or that names implementation steps instead of an outcome.
- Boundary behavior with no contract. A boundary another unit already owns and tests (a validator, a DTO limit, a shared helper) needs none: no second layer re-testing a rule another test owns (L25).

### Substantive gaps

- Unresolved placeholders, open risks with no contract or Gotcha that settles them, and contradictory success or failure contracts.
- Missing ownership or failure propagation at component or system handoffs.
- Performance or scale claims without measurable budgets.
- Persistent-state changes without safe migration and rollback intent.
- Breaking contract changes that do not name affected consumers.
