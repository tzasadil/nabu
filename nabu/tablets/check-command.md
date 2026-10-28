# Blueprint check-command

## Feature description

Move the marker and proof check from `skills/nabu-verify/scripts/check_markers.py` into the CLI as `nabu check <target> [--tick-gates]`. The section names the check reads come from the schema, not from code. The Python script and its Rust test harness go away. Skills and the blueprint gate line call `nabu check`.

Why: the check reads a blueprint and reports what is missing => state, which the CLI owns. The built-in template already names the check in its gate line, so the CLI default depends on it anyway. In the script, the section names are hard-coded against the `AGENTS.md` "Configurable" rule, so a custom schema breaks the check without a clear error.

Behavior carries over from the script unchanged unless a decision below says otherwise: marker syntax (`[[<path>::<symbol>]]`, `[[none: <why>]]`, `[[superseded: <slice>, <why>]]`), proof forms (`(proof: [[…]])`, ``(proof: `<command>`)``, `Not checked:`), the 15-lines-above and 3-lines-below tag window, HTML comments ignored, continuation lines belonging to their bullet, and the rule that a tagged comment must not name a slice or the artifact.

## Agent Decisions

- **Headings match exactly, ignoring case and surrounding space.** The script matched by prefix, so `## Decisions` also matched `## Decisions (agent)`. Every archived blueprint uses the template headings, so prefix matching bought nothing. A heading the schema does not name is not checked, same as today. [[src/check.rs::fn sections]]
- **The planning-name rule uses the schema artifact id.** The script banned the word `blueprint` in tagged comments. That is the specless artifact id, so it comes from `[artifact] id`. `slice <N>` stays in code: slices are a CLI concept, not a schema one. [[src/check.rs::fn planning_name]]
- **Marker syntax, proof forms, and comment prefixes stay in code.** They are nabu's link syntax and source-language comment markers, not artifact names. [[none: nabu link syntax and source comment markers, no single code site]]
- **Exit codes follow the CLI.** Any finding => exit 1 via `Outcome { failed: true }`. A missing tablet or slice => the usual `error:`/`fix:` and exit 1. The script's exit 2 for a missing file goes away: no caller tells 1 and 2 apart, and every skill runs the check "until clean". [[none: exit codes follow the CLI Outcome convention]]
- **`[check]` is optional in a schema.** Without it, `nabu check` fails with an error that names the schema file and the fix "add a `[check]` table". Other commands do not need it. An empty tag list under `[check.markers]` means "a resolving link is enough, no tag needed", the script's own rule for untagged links. A heading used in two roles (`proofs`, `gates`, a marker section) is a schema error: one section would silently get only one role's check. [[src/schema.rs::pub check: Option<Check>]]
- **Checkboxes come from `report::scan_tasks`, run per section.** The script counted only `- [ ]` at column 0 as an open contract, so `* [ ]` or an indented box slipped past the gate while `status` still counted it. Running the existing scanner on the proofs section gives the same task rule as `status`, and `Progress::is_complete` gives the zero-contract refusal: the script ticked gates on an empty plan. The proof check uses the same rule: every box it counts starts an entry, at any indent, so an indented ticked box cannot skip its proof. [[src/check.rs::fn open_gates(]]
- **Findings are printed per file, then a summary line per file.** Format: `error: <file>:<line>: <message>`, then `<file>: <N> entries, <M> errors`. A stacked tablet prints one block per slice so it is clear which slice failed. Paths are repo-relative, as `status` shows them. [[none: output format is pinned by tests/check.rs]]
- **Port the tests, do not keep a Python harness.** `tests/check_markers.rs` becomes CLI tests for `nabu check`, built on the same throwaway repo, and runs without `python3`. [[none: test process decision]]

## User Decisions

- **Schema shape: one `[check]` table.** `proofs` names the section whose ticked boxes need a proof. `gates` names the section that `--tick-gates` ticks. `[check.markers]` maps each heading that needs a code marker to its allowed tags. Chosen over keeping `Contracts` and `Completion gates` built in: those would stay hard-coded, against the `AGENTS.md` "Configurable" rule. [[src/schema.rs::pub struct Check]]
- **A stacked tablet name checks every slice.** `nabu check <tablet>` on a stack checks each slice file, and `--tick-gates` ticks the gates only in slices that are clean and fully ticked. `<tablet>/<slice>` checks one slice. This matches how `status` treats a tablet name and removes the per-slice loop in `nabu-retire`. [[src/check.rs::fn files(]]

## Flow

- `nabu check <target>` -> resolve tablet and schema -> read `[check]` -> for each tracked file: collect entries per section -> resolve each link against repo files -> print findings and summary -> `--tick-gates` and clean and all contracts ticked -> tick the gate boxes in that file

## Contracts

- [x] `nabu check <tablet>` on a plain tablet whose every marker and proof resolves exits 0 and prints `<file>: <N> entries, 0 errors`, `<file>` repo-relative. (proof: [[tests/check.rs::fn every_entry_with_a_resolving_marker_exits_zero]])
- [x] Marker findings fail `nabu check` with exit 1, one `error: <file>:<line>: <message>` line each: entry without a marker, `[[none:]]` without a why, a link that is not `<path>::<symbol>`, a link to a missing file or symbol, and a symbol without one of its section's tags in the tag window. (proof: [[tests/check.rs::fn marker_findings_fail_with_one_line_each]])
- [x] A tagged comment at a cited symbol that names a slice (`slice 2`) or the schema artifact id fails `nabu check` with exit 1. (proof: [[tests/check.rs::fn tagged_comment_naming_a_slice_or_the_artifact_fails]] [[tests/check.rs::fn the_banned_artifact_word_is_the_schema_artifact_id]])
- [x] Proof findings fail `nabu check` with exit 1: a ticked contract without `(proof:`, a proof that names no link and no command, a proof link that does not resolve, and `[[superseded:]]` without a why. A ticked contract with `Not checked:` or a complete `[[superseded: <slice>, <why>]]` passes, and an unticked one is skipped. (proof: [[tests/check.rs::fn proof_findings_fail]])
- [x] Section headings come from the schema: a repo schema with renamed headings in its `[check]` table makes `nabu check` check the renamed sections and skip the built-in names. (proof: [[tests/check.rs::fn headings_come_from_the_schema]])
- [x] A schema without `[check]` makes `nabu check` fail with an error naming the schema file. Schema loading fails on a heading used twice across `proofs`, `gates`, and `[check.markers]`. An empty tag list accepts any resolving link. (proof: [[tests/check.rs::fn a_schema_without_check_fails_naming_the_file]] [[tests/check.rs::fn a_heading_used_in_two_roles_fails_schema_loading]] [[tests/check.rs::fn headings_come_from_the_schema]])
- [x] The built-in `specless` schema declares `[check]` for its template headings: `Contracts`, `Completion gates`, `Agent Decisions`, `User Decisions`, `Gotchas`, and `Out of scope`. (proof: [[defaults/schemas/specless/schema.toml::gates = "Completion gates"]] [[tests/check.rs::fn every_entry_with_a_resolving_marker_exits_zero]])
- [x] `nabu check <tablet>` on a stacked tablet checks every slice file and prints one block per slice. `<tablet>/<slice>` checks only that slice. (proof: [[tests/check.rs::fn a_stack_checks_every_slice_and_a_slice_target_checks_one]])
- [x] `--tick-gates` ticks every box in a file's gates section only when that file is clean and holds at least one contract, all ticked, in any checkbox form `status` counts (`-`, `*`, `+`, any indent). Otherwise it lists the unticked contracts (or reports no contract, or no gates section), leaves that file unchanged, and the run exits 1. On a stack, clean slices are ticked even when another slice fails. (proof: [[tests/check.rs::fn tick_gates_ticks_a_clean_file_with_every_contract_ticked]] [[tests/check.rs::fn tick_gates_leaves_the_file_when_a_contract_is_open_in_any_checkbox_form]] [[tests/check.rs::fn tick_gates_refuses_a_file_without_contracts_or_without_gates]] [[tests/check.rs::fn tick_gates_on_a_stack_ticks_the_clean_slices_even_when_another_fails]])
- [x] `skills/nabu-verify/scripts/check_markers.py` is deleted, and `rg check_markers` over `skills/`, `src/`, `tests/`, `defaults/`, `README.md`, and `HANDOFF.md` finds nothing. `nabu-verify` (`SKILL.md`, `reviewers/coverage.md`) and `nabu-retire` call `nabu check`. (proof: `rg check_markers skills/ src/ tests/ defaults/ README.md HANDOFF.md` (no match))
- [x] The built-in blueprint template's marker gate line cites `nabu check <target>`, and the `instructions` snapshots show the new line. (proof: [[tests/cli.rs::fn instructions_artifact_for_a_fixture_slice]])
- [x] `src/migrate.md` lists the optional `[check]` table under `schema.toml`, and tells the migrator to add the built-in `[check]` table to a converted schema whose template keeps the built-in headings. (proof: `rg -n '\[check\]' src/migrate.md`)

## Completion gates

- [x] Use skill `nabu-verify` and follow verbatim. Cannot be skipped or made up.
- [x] `## Out of scope` holds the follow-up work. Items already done are removed.
- [x] Every decision, gotcha, and Out of scope item carries `[[<path>::<symbol>]]` or `[[none: <why>]]`, and the `nabu-verify` marker check passes.

## Out of scope

- The other skill scripts stay in Python: `nabu-inscribe` bundle check, `nabu-ship` `stack_pr.py`, `nabu-verify` utility scans, `nabu-learn` mining. Move one only when it needs schema data, as this one did. [[none: the other scripts are unchanged, no code site]]
- Link paths that leave the repo (`..`, absolute) are still followed, as in the script. The check only tests whether a symbol is present and prints no file content. Revisit if `nabu check` ever runs on untrusted tablets. [[src/check.rs::ctx.root.join(path)]]
- The artifact id ban matches the bare word. A custom schema whose id is a common word (`design`, `plan`) flags ordinary comments. Revisit when such a schema exists: match only reference phrasing, or make the banned words a `[check]` key. [[src/check.rs::fn find_word]]
- `stack.md` is not checked. It holds no decisions with markers today. Revisit when the stack template gains a marker section. [[src/check.rs::fn files(]]

## Gotchas

- This tablet's own marker gate still says "the `nabu-verify` marker check", because the template wording was copied before this change. After build, run `nabu check check-command` for that gate. [[none: concerns this tablet only]]
- A repo override of `specless` replaces the whole built-in `schema.toml` (`Layers::schema_file`, no per-table merge). An override written before this change has no `[check]` => `nabu check` fails there until the repo adds the table. The error's fix line must say so. [[src/check.rs::resolved.schema.check]]
- The artifact id ban in tagged comments follows `[artifact] id`. Harmless for `blueprint`, noisy for a common-word id (see Out of scope). [[none: covered by the bare-word TODO on find_word]]
- `hk check --all` reads the git index => run it in a colocated workspace (`AGENTS.md`). [[none: AGENTS.md Tests already states it]]
