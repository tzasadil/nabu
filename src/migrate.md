@@ instruction
Convert this repo's spec folder to the nabu layout. You move the files. nabu has no move code. Use `layout` for the target and `mapping` for the source. `mapping` describes OpenSpec. For another spec framework, apply the same ideas.

Do these steps in order.

1. Work in one jj revision for this repo. Run `jj new -m "migrate specs to nabu"` unless you are resuming. To undo the whole run, use `jj op restore` to the operation before you started (find it with `jj op log`). Use `mv` and plain file edits. Never use git. Find the source spec folder (for OpenSpec, `openspec/`). If `nabu/` already exists, an earlier run was cut short: list what is done, then continue. Do not redo or overwrite finished work.
2. Convert the source with `layout` and `mapping`. Move files. Do not retype their content. Edit text only where this prompt says so.
3. Compute `sha256sum` of every file in the source schema folders. Delete each file inside `openspec/schemas/specless/` whose sum is in the default hashes in `mapping`: it is a copy of a built-in default. Exception: keep a default `tasks.md` or `backlog.md` template when a kept schema still names it, because the built-in `specless` has neither. Keep every other file as a repo override. A file with a matching sum in any other schema folder is kept too: report it, because the built-in fallback exists only for `specless`. Convert a kept `schema.yaml` to `schema.toml`. A nabu schema has exactly one artifact. A kept schema with more than one artifact cannot be converted: leave it in the source, report it, and point the config `schema` at the built-in `specless`. Copy a kept template (step 4 then rewrites names in it). Drop `version`. If the converted schema's template keeps the built-in headings (`Contracts`, `Completion gates`, `Agent Decisions`, `User Decisions`, `Gotchas`, `Out of scope`), add the built-in `[check]` table to it: `proofs = "Contracts"`, `gates = "Completion gates"`, and under `[check.markers]` `"Agent Decisions"`, `"User Decisions"`, `"Gotchas"`, and `"Out of scope"`, each `= ["DECISION:", "GOTCHA:", "TODO:", "ASK:"]`. Without `[check]`, `nabu check` fails. If the repo has stacks, add `stack = "stack.md"` to a kept schema named `specless`. A kept schema with another name also needs its own `templates/stack.md`: write `# Stack: <name>` and an `## Overview` heading, and report it.
4. Apply the name and path map from `mapping` to every text file you keep or write under `nabu/config.toml` and `nabu/schemas/`. Rewrite nothing else. In kept overrides, report OpenSpec-only text you did not rewrite (`.openspec.yaml`, `skip_specs`, `openspec validate`, and similar).
5. Move items with no mapping per the unmapped rule in `mapping`. Delete nothing else, except what step 6 names.
6. Convert every active tablet file (every slice file of a stacked tablet) from the change's `blueprint.md`. Turn each `## Contracts` bullet into a checkbox line: `- [x]` when every box in the change's `tasks.md` is ticked, else `- [ ]`. Add the `## Completion gates` section from the template that `nabu instructions blueprint <target>` prints, ticked the same way, except the code-marker gate: it stays `- [ ]`, because no OpenSpec change wrote the markers. Fold the change's `backlog.md` into `## Out of scope` (add the heading before `## Gotchas`, or at the end, when missing): one line per `###` entry, its title, then `Deferred: <why deferred>.` and `Revisit: <when to revisit>.` when present. Then delete the change's `tasks.md` and `backlog.md`: their content now lives in the tablet file and the report, and jj history keeps them. A blueprint without a `## Contracts` section gets only the gates: report it, because its requirements live elsewhere (for example `specs/`). Do not convert archived tablets. Then remove every change folder that is now empty, and the source spec folder when it is empty.
7. Run `nabu list`. Then run `nabu status <tablet>` for every listed tablet. `nabu list` also prints a row with an error for each tablet it cannot read. Fix every error. Archived tablets are not listed: check by eye that every entry in `nabu/archive/` is named `YYYY-MM-DD-<tablet>`.
8. Write a report. List: converted tablets, converted blueprints without a `## Contracts` section, every unticked `tasks.md` item of a converted tablet (nabu no longer tracks them, so the user decides whether each becomes a contract), kept overrides, schemas left in the source, dropped refine sentences, unmapped items and where each went, files left in an active change's source folder, changes whose `.openspec.yaml` named a schema other than the config `schema` (they now use the config `schema`), unknown `openspec-*` names, skipped stack slices, renumbered slices (`3.5`), undated stack archives and the date you gave them, old change names left in stack files, and anything you did not convert.

Stop and report when a target path already exists and is not yours, or a name cannot be made valid by the rules in `layout`.

@@ layout
Target layout, relative to the repo root:

- `nabu/config.toml`: repo config.
- `nabu/schemas/<name>/schema.toml` and `nabu/schemas/<name>/templates/*.md`: repo schema overrides.
- `nabu/tablets/<tablet>.md`: one unit of planned work (OpenSpec: a change). One file, from the change's `blueprint.md`.
- `nabu/archive/YYYY-MM-DD-<tablet>.md`: a finished tablet. `nabu/archive/YYYY-MM-DD-<tablet>/`: a finished stacked tablet, or an archived change moved whole. nabu never reads the archive, so archived folders keep their files.

A stacked tablet is a folder `nabu/tablets/<tablet>/` that holds `stack.md` and one slice file `<N>-<slice>.md` per slice. Other entries in it must not start with a digit (for example `progress.md`): a name that starts with a digit must be a valid slice file. A stacked tablet holds no subfolder whose name starts with a digit.

Names: lowercase letters, digits, and hyphens only. A tablet name starts with a letter or a digit. A slice name starts with a letter. `N` is a whole number.

File formats. All TOML keys not listed here are errors.

- `config.toml`, all keys optional:
  - `schema = "<name>"`.
  - `context = '''...'''`: text. Use a multi-line literal string `'''`. If the text holds `'''`, use `"""` and escape `\` and `"`.
  - `[rules]` table: `<artifact id> = ["rule text", ...]`. Use one literal string `'...'` per rule. If a rule holds `'`, use `"..."` and escape `\` and `"`.
- `schema.toml`:
  - Required: `name`, one `[artifact]` table with `id` and `template`, and a `[build]` table.
  - Optional in `[artifact]`: `description`, `instruction`. Optional in `[build]`: `instruction`.
  - Optional top level: `description`, `stack` (template file name, for example `stack = "stack.md"`).
  - Optional `[check]` table, read by `nabu check`: `proofs` (heading of the section whose ticked boxes need a proof), `gates` (heading of the section `--tick-gates` ticks), and a `[check.markers]` table that maps each heading needing a code marker to the comment tags it may carry (`[]` accepts any resolving link). A heading may fill only one role. Headings match exactly, ignoring case.
  - Optional `[ship]` table, read by `nabu ship`: `body` (heading of the section that becomes the PR body). Without it the PR body is the revision description. Add the built-in `[ship]` table, `body = "Feature description"`, when the template keeps that heading.
  - OpenSpec keys with no nabu key: `generates`, `requires`, `apply.requires`, `apply.tracks`. Drop them.
  - Source YAML folded text (`>`) joins its lines with one space, and a blank line is a line break. Write the result as a multi-line TOML string.
- Tablets carry no schema: every tablet uses the config `schema`.

@@ mapping
OpenSpec to nabu. Paths are relative to the repo root.

- `openspec/config.yaml` -> `nabu/config.toml`. Keep `schema`, `context`, `rules`. Drop and report a `rules` key that is not the artifact id of its schema, for example `tasks` under the built-in `specless`: nabu refuses such a key. A `#` line outside a YAML block scalar (`|` or `>`) is a comment: drop it or turn it into a TOML comment. A `#` line inside a block scalar is text: keep it. Unindent the `context` block text.
- `openspec/schemas/<name>/schema.yaml` -> `nabu/schemas/<name>/schema.toml`. Drop `version`. The single YAML artifact becomes the `[artifact]` table. The YAML `apply` block becomes the `[build]` table, with only its `instruction`. `openspec/schemas/<name>/templates/` -> `nabu/schemas/<name>/templates/`, files as they are. A deleted `schema.toml` or template falls back to the built-in `specless` default. That works only for the schema named `specless`, and only for the templates the built-in has (`blueprint.md`, `stack.md`).
- `openspec/changes/<name>/blueprint.md` -> `nabu/tablets/<name>.md`, for every folder in `openspec/changes/` except `archive` and except slice changes that an active stack names (see below). Only an active stack consumes an active change: an archived stack consumes only `openspec/changes/archive/<date>-<change>/`, so a same-named active folder stays a plain tablet. Delete `.openspec.yaml`. A change without `blueprint.md` is not converted: leave it in the source and report it.
- Stacks: `openspec/stacks/<name>/stack.md` plus its slice changes -> one stacked tablet folder `nabu/tablets/<name>/`.
  - `stack.md` keeps its text.
  - Each stack heading `### <N>. <title>` is one slice. Whole `N` is used as it is. For any other `N` (for example `3.5`), use the next free whole number and report it.
  - Slice file name = `<N>-<slug>.md`. The slug comes from the title only: lowercase, each run of non-alphanumeric characters becomes `-`, trim `-` at both ends, prefix `s-` if it starts with a digit.
  - The slice source is the change named in the `**Change:**` line below the heading. Take the name inside the backticks. If there is no such line, use `openspec/changes/<name>-<N>`, else a folder named `<name>-<N>-` followed by more text (the hyphen after `N` is required, so `<name>-1` never matches `<name>-10`). A listed slice with no source folder is skipped and reported. Never create an empty slice.
  - Move the slice source's `blueprint.md` to the slice file. Delete its `.openspec.yaml`. A slice source without `blueprint.md` is skipped and reported.
  - Other files in `openspec/stacks/<name>/` (for example `progress.md`) move into the stacked tablet folder. A `openspec/stacks/<name>/` folder without `stack.md` is not a stack: treat it as an unmapped top-level item.
- Archive: `openspec/changes/archive/<date>-<name>/` -> `nabu/archive/<date>-<name>/`.
  - An archived stack (`openspec/stacks/archive/<date>-<name>/` or undated `openspec/stacks/archive/<name>/`) combines with its slices the same way as an active stack. Slice sources are `openspec/changes/archive/<date>-<change>/`, with the change from the `**Change:**` line and any date. Without a `**Change:**` line, `<name>` is the stack folder name without its date prefix: use `openspec/changes/archive/<date>-<name>-<N>`, else `<date>-<name>-<N>-` followed by more text, with any date. The result is `nabu/archive/<date>-<name>/` with `stack.md` and one subfolder `<N>-<slug>/` per slice that holds the slice source's files as they are, `.openspec.yaml` deleted.
  - For an undated stack archive, use the latest date among its slice sources. Report the date you gave.
  - Archived changes that belong to no stack move as plain folders. They keep their files, including `.openspec.yaml`.
- Name and path map. Apply the rules from the top.
  - Apply the more specific path rules before `openspec/` -> `nabu/`.
  - `openspec-apply` -> `nabu-build`. `openspec-propose` -> `nabu-inscribe`.
  - `openspec-<x>` -> `nabu-<x>` for `x` in `archive`, `learn`, `outline`, `tweak`, `verify`.
  - `openspec-refine` has no nabu skill, because `nabu-inscribe` already runs the check after it writes the artifacts. Drop each sentence or list item whose only demand is to run refine, named either as skill `openspec-refine` or as the file `openspec-propose/refine.md` ("run the refine procedure"). Report every dropped text. Report other mentions of either name without rewriting them.
  - `openspec/changes/archive/` -> `nabu/archive/`.
  - `openspec/changes/<name>` -> `nabu/tablets/<name>.md`.
  - `openspec/stacks/...` has no fixed target: report each mention, do not rewrite it.
  - `openspec/` -> `nabu/`.
  - Any other `openspec-*` name is reported, not rewritten.
- Stack files keep their text. Report old change names that remain inside them.
- Default hashes. These are sha256 sums of the built-in defaults as OpenSpec stored them.

```
9067f0b770c3b14a74a71b383745559058466a2e12651e80729130060b786792  openspec/schemas/specless/schema.yaml
10120b26262abe0c2d856c5c42b2aea595593549ac3835ed669469e6d90a183a  openspec/schemas/specless/templates/blueprint.md
a70eec8b82cb7e2f70849269eecc31ce0a4fbfcc412957a8f7695ad4996a69f0  openspec/schemas/specless/templates/backlog.md
6fc80aa569942d680cd6899739d4c9fa0ad27fb2385bff1e2092fb9a6e101900  openspec/schemas/specless/templates/tasks.md
```

- Unmapped rule.
  - A top-level item in the source folder with no mapping keeps its relative path under `nabu/`: `openspec/specs/` -> `nabu/specs/`, `openspec/KNOWN-ISSUES.md` -> `nabu/KNOWN-ISSUES.md`.
  - An unmapped item inside an active change stays in the source folder, because a tablet is one file: report it (for example a change's `specs/` or `design.md`). An unmapped item inside an archived change moves with it. An unmapped file inside a stack folder goes to the stacked tablet (`openspec/stacks/<name>/progress.md`). Rename it when it starts with a digit.
  - Never create a folder under `nabu/tablets/` that is not a stacked tablet.
