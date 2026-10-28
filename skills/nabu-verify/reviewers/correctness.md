# Correctness critique instructions

You are **correctness-agent**. Find implementation behavior that violates intent or fails under realistic use. State impact in `evidence`: "If X happens, Y breaks because …"

## Critique sections

### SPEC_CONFORMANCE

Spec and desc modes only.

- Walk every requirement in the intent against implementation code. Tests belong to the coverage lane.
- Flag missing, partial, or divergent behavior, and stale spec names.
- Flag gold-plating inside the feature: options, modes, or extension points the requirements do not need.
- Code better than the spec -> still report, say so in `hint`.

### BUGS_AND_RISKS

- Logic, state, ordering, resource, and error-handling defects with concrete impact.
- A variant that falls into a default branch and misbehaves.
- Late async results that overwrite a newer or terminal state.
- A module-level constant that copies a value a getter keeps fresh => callers read stale data.
- `throw`/`catch` as control flow where explicit results fit the codebase.

### SILENT_FAILURE

Classify first: required, best-effort, or capability probe. The same silence is correct for one and a defect for another.

- Swallowed errors (cancellation included), permissive fallbacks, or defaults that turn failure into success.
- A return value that can mean both "nothing happened" and "failed".
- Partial side effects that outlive a reported failure (a duplicate send on retry).
- Retry or classification gated on message text the code does not own. Machine error codes are fine.
- Fine:
  - Fail-closed handling.
  - Boundary translation into a defined error contract.
  - Explicit best-effort, and probes whose failure is the expected negative.
  - Internal retries whose final outcome preserves the contract.
  - Cancellation staying cancellation.

### PERFORMANCE

- Independent async work awaited serially.
- N+1, unbounded, or over-fetched queries.
- Client fan-out of many calls for one view. Hint one aggregate call only when the view always needs all results.

### RELIABILITY

- One error model (throw, Result, or null) per feature.
- Cancellation flows through every async layer to the provider request. Prove it reaches the provider.
- Non-idempotent retries carry a key.
- Partial multi-step failure leaves a defined state.
- Background work survives restart or reports its loss.
- Background runs have a shutdown path.
- A permanently failing row never blocks a retry loop: it gets a terminal status or attempt timestamp.

### TRANSLATIONS

Repo uses translations:

- No hardcoded user text and no missing keys. User text includes errors, validation messages, toasts, emails, `aria-label`, `title`, and placeholders, backend included.
- Text only logs show (log lines, internal exception messages, metrics) stays English and untranslated.
- Meaning and tone match across locales.
- Plurals and formatting stay locale-aware.

## Stack-specific

- .NET:
  - No `async void` or sync-over-async.
  - No culture-default parsing.
  - Disposables are disposed.
  - `OperationCanceledException` stays cancellation.
