//! Guards `nabu check`. A marker or proof link must point at a real file and symbol,
//! and gates tick only on a clean, fully proven file: otherwise a gate could be ticked on trust.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use tempfile::TempDir;

/// A throwaway repo: `src/lib.rs` (`fn parse` under `DECISION:` and `TODO:` comments, untagged `fn parses_once` test),
/// `src/trap.rs` (`fn trap` under a `GOTCHA:` comment), `src/plain.rs` (untagged `fn plain`), and `src/plan.rs` (decisions whose comments name a slice or the artifact).
struct Repo {
    _tmp: TempDir,
    dir: PathBuf,
    home: PathBuf,
}

struct Output {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Repo {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let repo = Self {
            dir: base.join("repo"),
            home: base.join("home"),
            _tmp: tmp,
        };
        repo.write(
            "src/lib.rs",
            "// DECISION: parse once.\n// TODO: stream later.\nfn parse() {}\n\n#[test]\nfn parses_once() {}\n",
        );
        repo.write("src/trap.rs", "// GOTCHA: order.\nfn trap() {}\n");
        repo.write("src/plain.rs", "// Plain note.\nfn plain() {}\n");
        // The two sites sit more than the tag window apart, so each hit sees only its own comment.
        repo.write(
            "src/plan.rs",
            &format!(
                "// DECISION: kept as the blueprint says.\nfn by_artifact() {{}}\n{}// DECISION: moved here in slice 2.\nfn by_slice() {{}}\n",
                "\n".repeat(20)
            ),
        );
        fs::create_dir_all(&repo.home).unwrap();
        repo
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.dir.join(rel)).unwrap()
    }

    fn tablet(&self, text: &str) -> &Self {
        self.write("nabu/tablets/demo.md", text);
        self
    }

    fn nabu(&self, args: &[&str]) -> Output {
        let out = Command::new(env!("CARGO_BIN_EXE_nabu"))
            .args(args)
            .current_dir(&self.dir)
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join("xdg"))
            .output()
            .unwrap();
        Output {
            code: out.status.code().unwrap(),
            stdout: String::from_utf8(out.stdout).unwrap(),
            stderr: String::from_utf8(out.stderr).unwrap(),
        }
    }

    fn check(&self) -> Output {
        self.nabu(&["check", "demo"])
    }
}

fn blueprint(decision: &str, out_of_scope: &str) -> String {
    blueprint_with(decision, CONTRACTS, out_of_scope)
}

fn blueprint_with(decision: &str, contracts: &str, out_of_scope: &str) -> String {
    format!(
        "# Blueprint demo\n\n## Agent Decisions\n<!-- example - not an entry -->\n{decision}\n\n## Contracts\n{contracts}\n\n## Completion gates\n- [ ] Verified.\n\n## Out of scope\n{out_of_scope}\n\n## Gotchas\n- Trap. [[none: process only]]\n"
    )
}

/// One ticked contract per proof form, plus an open one the check skips.
const CONTRACTS: &str = "- [x] Parses once. (proof: [[src/lib.rs::fn parses_once]])\n- [x] Lint clean. (proof: `cargo clippy`)\n- [x] Looks right. Not checked: layout, no browser.\n- [ ] Streams.";

const BOUNDARY: &str = "- Server-side changes. [[none: boundary]]";

const DECIDED: &str = "- Parse once. [[none: product rule]]";

const GATES: &str = "## Completion gates\n- [ ] Verified.";
const GATES_TICKED: &str = "## Completion gates\n- [x] Verified.";

fn assert_failed_with(out: &Output, lines: &[&str]) {
    assert_eq!(out.code, 1, "{}", out.stdout);
    for line in lines {
        assert!(out.stdout.contains(line), "{line}\n{}", out.stdout);
    }
}

#[test]
fn every_entry_with_a_resolving_marker_exits_zero() {
    let decision = "- Parse once.\n  Reason on a second line. [[`src/lib.rs`::`fn parse`]]";
    let out_of_scope = format!("{BOUNDARY}\n- Later work. [[src/lib.rs::fn parse]]");
    let out = Repo::new()
        .tablet(&blueprint(decision, &out_of_scope))
        .check();
    assert_eq!(
        (out.code, out.stdout.as_str()),
        (0, "nabu/tablets/demo.md: 7 entries, 0 errors\n")
    );
}

#[test]
fn entries_of_different_sections_may_share_one_tagged_comment() {
    // A decision whose site holds only a `GOTCHA:`, and an out-of-scope item on the same comment.
    let decision = "- Order matters. [[src/trap.rs::fn trap]]";
    let out_of_scope = format!("{BOUNDARY}\n- Later work. [[src/trap.rs::fn trap]]");
    let out = Repo::new()
        .tablet(&blueprint(decision, &out_of_scope))
        .check();
    assert_eq!(
        (out.code, out.stdout.as_str()),
        (0, "nabu/tablets/demo.md: 7 entries, 0 errors\n")
    );
}

#[test]
fn a_missing_tablet_is_the_usual_error() {
    let repo = Repo::new();
    repo.write("nabu/tablets/other.md", "# Other\n");
    let out = repo.nabu(&["check", "demo"]);
    assert_eq!(out.code, 1);
    assert!(
        out.stderr.contains("unknown tablet \"demo\""),
        "{}",
        out.stderr
    );
    assert!(out.stderr.contains("fix:"), "{}", out.stderr);
}

#[test]
fn marker_findings_fail_with_one_line_each() {
    let decision = "- No marker.\n- Empty why. [[none: ]]\n- Bad form. [[src/lib.rs]]\n- Missing file. [[src/gone.rs::x]]\n- Missing symbol. [[src/lib.rs::fn render]]\n- No tag. [[src/plain.rs::fn plain]]";
    let out = Repo::new().tablet(&blueprint(decision, BOUNDARY)).check();
    assert_failed_with(
        &out,
        &[
            "error: nabu/tablets/demo.md:5: no `[[<path>::<symbol>]]`",
            "error: nabu/tablets/demo.md:6: `[[none: <why>]]` needs a why",
            "error: nabu/tablets/demo.md:7: link is not `[[<path>::<symbol>]]`: `[[src/lib.rs]]`",
            "error: nabu/tablets/demo.md:8: link path does not exist: `src/gone.rs`",
            "error: nabu/tablets/demo.md:9: symbol `fn render` not found in `src/lib.rs`",
            "error: nabu/tablets/demo.md:10: no `DECISION:` or `GOTCHA:` or `REVISIT:` or `TODO:` or `ASK:` comment at `fn plain` in `src/plain.rs`",
            "nabu/tablets/demo.md: 11 entries, 6 errors",
        ],
    );
}

#[test]
fn out_of_scope_item_without_marker_fails() {
    let out = Repo::new()
        .tablet(&blueprint(DECIDED, "- Later work."))
        .check();
    assert_failed_with(&out, &["demo.md:17: no `[[<path>::<symbol>]]`"]);
}

/// The comment outlives the tablet, so it must not point at it.
#[test]
fn tagged_comment_naming_a_slice_or_the_artifact_fails() {
    let decision = "- A. [[src/plan.rs::fn by_artifact]]\n- B. [[src/plan.rs::fn by_slice]]";
    let out = Repo::new().tablet(&blueprint(decision, BOUNDARY)).check();
    assert_failed_with(
        &out,
        &[
            "`src/plan.rs`:1: comment names `blueprint`",
            "`src/plan.rs`:23: comment names `slice 2`",
        ],
    );
}

#[test]
fn proof_findings_fail() {
    let contracts = "- [x] No proof.\n- [x] Prose proof. (proof: ran it)\n- [x] Gone test. (proof: [[src/lib.rs::fn streams]])\n- [x] Cut. [[superseded: ]]\n- [x] Replaced. [[superseded: 3-next, moved]]\n- [ ] Open.\n  - [x] Nested, no proof.";
    let out = Repo::new()
        .tablet(&blueprint_with(DECIDED, contracts, BOUNDARY))
        .check();
    assert_failed_with(
        &out,
        &[
            "demo.md:8: ticked contract has no `(proof:",
            "demo.md:9: proof names no",
            "demo.md:10: symbol `fn streams` not found in `src/lib.rs`",
            "demo.md:11: `[[superseded: <slice>, <why>]]` needs the slice and a why",
            // An indented box counts in `status`, so it needs a proof too.
            "demo.md:14: ticked contract has no `(proof:",
            "nabu/tablets/demo.md: 9 entries, 5 errors",
        ],
    );
}

const RENAMED_SCHEMA: &str = r#"name = "specless"
[artifact]
id = "plan"
template = "blueprint.md"
[build]
[check]
proofs = "Musts"
gates = "Done when"
[check.markers]
"Choices" = ["DECISION:"]
"Notes" = []
"#;

#[test]
fn headings_come_from_the_schema() {
    let repo = Repo::new();
    repo.write("nabu/schemas/specless/schema.toml", RENAMED_SCHEMA);
    repo.tablet(
        "# Plan\n\n## Choices\n- No marker.\n\n## Musts\n- [x] No proof.\n\n## Notes\n- Resolves. [[src/trap.rs::fn trap]]\n- Gone. [[src/lib.rs::fn render]]\n\n## Contracts\n- [x] Built-in name, skipped.\n\n## Agent Decisions\n- Skipped too.\n",
    );
    let out = repo.check();
    assert_failed_with(
        &out,
        &[
            "demo.md:4: no `[[<path>::<symbol>]]`",
            "demo.md:7: ticked contract has no `(proof:",
            "demo.md:11: symbol `fn render` not found",
            "nabu/tablets/demo.md: 4 entries, 3 errors",
        ],
    );
}

/// The banned artifact word is the schema `[artifact] id`, not a built-in word.
#[test]
fn the_banned_artifact_word_is_the_schema_artifact_id() {
    let repo = Repo::new();
    repo.write("nabu/schemas/specless/schema.toml", RENAMED_SCHEMA);
    repo.write(
        "src/plan.rs",
        &"// DECISION: kept as the blueprint says.\nfn by_blueprint() {}\n@// DECISION: kept as the plan says.\nfn by_plan() {}\n"
            .replace("@", &"\n".repeat(20)),
    );
    repo.tablet("# Plan\n\n## Choices\n- A. [[src/plan.rs::fn by_blueprint]]\n- B. [[src/plan.rs::fn by_plan]]\n");
    let out = repo.check();
    assert_failed_with(&out, &["`src/plan.rs`:23: comment names `plan`"]);
    assert!(!out.stdout.contains("names `blueprint`"), "{}", out.stdout);
}

#[test]
fn a_schema_without_check_fails_naming_the_file() {
    let repo = Repo::new();
    let schema = RENAMED_SCHEMA.split("[check]").next().unwrap();
    repo.write("nabu/schemas/specless/schema.toml", schema);
    let out = repo.tablet(&blueprint(DECIDED, BOUNDARY)).check();
    assert_eq!(out.code, 1);
    assert!(
        out.stderr
            .contains("nabu/schemas/specless/schema.toml: no [check] table"),
        "{}",
        out.stderr
    );
    assert!(
        out.stderr.contains("fix: add a [check] table"),
        "{}",
        out.stderr
    );
}

#[test]
fn a_heading_used_in_two_roles_fails_schema_loading() {
    let repo = Repo::new();
    repo.write(
        "nabu/schemas/specless/schema.toml",
        &RENAMED_SCHEMA.replace("\"Notes\"", "\" musts \""),
    );
    let out = repo.tablet(&blueprint(DECIDED, BOUNDARY)).check();
    assert_eq!(out.code, 1);
    assert!(
        out.stderr
            .contains("nabu/schemas/specless/schema.toml: heading \"musts\" is used twice"),
        "{}",
        out.stderr
    );
}

fn stack(repo: &Repo, slices: &[(&str, &str)]) {
    repo.write(
        "nabu/tablets/st/stack.md",
        "# Stack: st\n\n## Overview\nx\n",
    );
    for (file, text) in slices {
        repo.write(&format!("nabu/tablets/st/{file}"), text);
    }
}

#[test]
fn a_stack_checks_every_slice_and_a_slice_target_checks_one() {
    let repo = Repo::new();
    stack(
        &repo,
        &[
            ("1-a.md", &blueprint(DECIDED, BOUNDARY)),
            ("2-b.md", &blueprint("- Undecided.", BOUNDARY)),
        ],
    );
    let all = repo.nabu(&["check", "st"]);
    assert_failed_with(
        &all,
        &[
            "nabu/tablets/st/1-a.md: 6 entries, 0 errors",
            "error: nabu/tablets/st/2-b.md:5: no `[[<path>::<symbol>]]`",
            "nabu/tablets/st/2-b.md: 6 entries, 1 errors",
        ],
    );
    let one = repo.nabu(&["check", "st/a"]);
    assert_eq!(
        (one.code, one.stdout.as_str()),
        (0, "nabu/tablets/st/1-a.md: 6 entries, 0 errors\n")
    );
}

#[test]
fn a_slice_target_on_a_plain_tablet_is_refused() {
    let repo = Repo::new();
    repo.tablet(&blueprint(DECIDED, BOUNDARY));
    let out = repo.nabu(&["check", "demo/a"]);
    assert_eq!(out.code, 1);
    assert!(out.stderr.contains("is not stacked"), "{}", out.stderr);
}

#[test]
fn tick_gates_ticks_a_clean_file_with_every_contract_ticked() {
    let repo = Repo::new();
    let contracts = CONTRACTS.replace(
        "- [ ] Streams.",
        "* [x] Streams. Not checked: perf, no rig.",
    );
    let text = blueprint_with(DECIDED, &contracts, BOUNDARY);
    repo.tablet(&text);
    let out = repo.nabu(&["check", "demo", "--tick-gates"]);
    assert_eq!(out.code, 0, "{}", out.stdout);
    assert!(
        out.stdout.contains("demo.md: gates ticked"),
        "{}",
        out.stdout
    );
    assert_eq!(
        repo.read("nabu/tablets/demo.md"),
        text.replace(GATES, GATES_TICKED)
    );
}

#[test]
fn tick_gates_leaves_the_file_when_a_contract_is_open_in_any_checkbox_form() {
    for open in [
        "- [ ] Streams.",
        "* [ ] Streams.",
        "+ [ ] Streams.",
        "  - [ ] Streams.",
    ] {
        let repo = Repo::new();
        let contracts = CONTRACTS.replace("- [ ] Streams.", open);
        let text = blueprint_with(DECIDED, &contracts, BOUNDARY);
        repo.tablet(&text);
        let out = repo.nabu(&["check", "demo", "--tick-gates"]);
        assert_failed_with(
            &out,
            &["error: nabu/tablets/demo.md: unticked contract, gates left open: "],
        );
        assert!(out.stdout.contains("fix:"), "{}", out.stdout);
        assert_eq!(repo.read("nabu/tablets/demo.md"), text, "{open}");
    }
}

#[test]
fn tick_gates_refuses_a_file_without_contracts_or_without_gates() {
    let repo = Repo::new();
    let no_contract = blueprint_with(DECIDED, "", BOUNDARY);
    repo.tablet(&no_contract);
    let out = repo.nabu(&["check", "demo", "--tick-gates"]);
    assert_failed_with(&out, &["no contract under `## Contracts`"]);
    assert_eq!(repo.read("nabu/tablets/demo.md"), no_contract);

    let done = CONTRACTS.replace(
        "- [ ] Streams.",
        "- [x] Streams. Not checked: perf, no rig.",
    );
    let no_gates = blueprint_with(DECIDED, &done, BOUNDARY).replace(GATES, "");
    repo.tablet(&no_gates);
    let out = repo.nabu(&["check", "demo", "--tick-gates"]);
    assert_failed_with(&out, &["no `## Completion gates` section to tick"]);
}

#[test]
fn tick_gates_skips_a_file_with_findings() {
    let repo = Repo::new();
    let contracts = CONTRACTS.replace("- [ ] Streams.", "- [x] Streams.");
    let text = blueprint_with(DECIDED, &contracts, BOUNDARY);
    repo.tablet(&text);
    let out = repo.nabu(&["check", "demo", "--tick-gates"]);
    assert_failed_with(&out, &["ticked contract has no `(proof:"]);
    assert_eq!(repo.read("nabu/tablets/demo.md"), text);
}

#[test]
fn tick_gates_on_a_stack_ticks_the_clean_slices_even_when_another_fails() {
    let repo = Repo::new();
    let done = CONTRACTS.replace(
        "- [ ] Streams.",
        "- [x] Streams. Not checked: perf, no rig.",
    );
    let good = blueprint_with(DECIDED, &done, BOUNDARY);
    let bad = blueprint(DECIDED, BOUNDARY);
    stack(&repo, &[("1-a.md", &good), ("2-b.md", &bad)]);
    let out = repo.nabu(&["check", "st", "--tick-gates"]);
    assert_failed_with(&out, &["nabu/tablets/st/1-a.md: gates ticked"]);
    assert_eq!(
        repo.read("nabu/tablets/st/1-a.md"),
        good.replace(GATES, GATES_TICKED)
    );
    assert_eq!(repo.read("nabu/tablets/st/2-b.md"), bad);
}
