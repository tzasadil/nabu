# AGENTS.md

`nabu`: Rust CLI for spec-driven work. Replaces the OpenSpec CLI for one user. Goals: `README.md`. Current state and open questions: `HANDOFF.md`.

## Design invariants

- jj native. Git optional => no git calls. No commits as a side effect.
- Term: tablet = one unit of planned work (upstream: change). "Change" means a jj revision only.
- Layout: plain tablet = one file `nabu/tablets/<name>.md`. Archive `nabu/archive/YYYY-MM-DD-<name>.md`, or the dated folder for a stack.
- Handoff a tablet fully covers: `nabu/tablets/<name>.handoff.md`, or `handoff.md` in the stack folder. Never a tablet. Archives with its tablet.
- Stacks first class. Stacked tablet = folder `nabu/tablets/<name>/` with `stack.md` and one file `<N>-<slice>.md` per slice. Every command handles plain and stacked tablets.
- One artifact per schema: a tablet or slice file is the artifact. Tablets carry no metadata: every tablet uses the config `schema`.
- Configurable. Artifacts, templates, rules come from schema + `config.toml`. No artifact names hard-coded in command logic.
- Config and schema files are TOML (`config.toml`, `schema.toml`). Prose is inline.
- Config layers: built-in (embedded from `defaults/`) -> global `~/.config/nabu/` -> repo `nabu/`. Nearer layer overrides.
- Templates have one source. Skills fetch them with `nabu instructions` => no template text copied into skills.
- Deferred work: the blueprint's `## Out of scope`, non-normative, one line per item. Never counted in progress.
- Lean artifacts. Templates ask for intent, contracts, decisions. No WHEN/THEN catalogues, no implementation detail the code will show.
- CLI reports state and serves instructions. One exception: `nabu ship` pushes bookmarks and opens PRs. Process (TDD, review gates) belongs to skills, opt-in.

## Tests

- Snapshot tests built from real `openspec/` folder shapes. Fixture text is invented: no private project content in the public repo.
- Checks: `hk check --all` (steps in `hk.pkl`), then `cargo test`. CI runs both. hk reads the git index => run it in a colocated workspace.

## Install

- Changed CLI code -> run `just install` before reporting done.
- Skill or agent edits only -> no install. `just mount-skills` serves the skills from the checkout.
