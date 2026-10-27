//! Guards the verify gate script `check_markers.py`.
//! A marker or proof link must point at a real file and symbol: otherwise the gate could be ticked on trust.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use tempfile::TempDir;

const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/skills/nabu-verify/scripts/check_markers.py"
);

/// A throwaway repo: `src/lib.rs` (`fn parse` under `DECISION:` and `TODO:` comments, untagged `fn parses_once` test),
/// `src/trap.rs` (`fn trap` under a `GOTCHA:` comment), and one tablet folder.
struct Bundle {
    _tmp: TempDir,
    folder: PathBuf,
}

impl Bundle {
    fn new(blueprint: Option<&str>) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().canonicalize().unwrap().join("repo");
        let folder = repo.join("nabu/tablets/demo");
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::write(
            repo.join("src/lib.rs"),
            "// DECISION: parse once.\n// TODO: stream later.\nfn parse() {}\n\n#[test]\nfn parses_once() {}\n",
        )
        .unwrap();
        fs::write(
            repo.join("src/trap.rs"),
            "// GOTCHA: order.\nfn trap() {}\n",
        )
        .unwrap();
        if let Some(blueprint) = blueprint {
            fs::write(folder.join("blueprint.md"), blueprint).unwrap();
        }
        Self { _tmp: tmp, folder }
    }

    /// Exit code and stdout.
    fn check(&self) -> (i32, String) {
        let out = Command::new("python3")
            .args(["-I", SCRIPT])
            .arg(&self.folder)
            .output()
            .unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8(out.stdout).unwrap(),
        )
    }
}

fn blueprint(decision: &str, out_of_scope: &str) -> String {
    blueprint_with(decision, CONTRACTS, out_of_scope)
}

fn blueprint_with(decision: &str, contracts: &str, out_of_scope: &str) -> String {
    format!(
        "# Blueprint demo\n\n## Agent Decisions\n<!-- example - not an entry -->\n{decision}\n\n## Contracts\n{contracts}\n\n## Out of scope\n{out_of_scope}\n\n## Gotchas\n- Trap. [[none: process only]]\n"
    )
}

/// One ticked contract per proof form, plus an open one the check skips.
const CONTRACTS: &str = "- [x] Parses once. (proof: [[src/lib.rs::fn parses_once]])\n- [x] Lint clean. (proof: `cargo clippy`)\n- [x] Looks right. Not checked: layout, no browser.\n- [ ] Streams.";

const BOUNDARY: &str = "- Server-side changes. [[none: boundary]]";

#[test]
fn every_entry_with_a_resolving_marker_exits_zero() {
    let decision = "- Parse once.\n  Reason on a second line. [[`src/lib.rs`::`fn parse`]]";
    let out_of_scope = format!("{BOUNDARY}\n- Later work. [[src/lib.rs::fn parse]]");
    let (code, out) = Bundle::new(Some(&blueprint(decision, &out_of_scope))).check();
    assert_eq!((code, out.as_str()), (0, "7 entries, 0 error(s)\n"));
}

#[test]
fn folder_without_blueprint_exits_two() {
    let (code, _) = Bundle::new(None).check();
    assert_eq!(code, 2);
}

#[test]
fn entry_without_marker_exits_one() {
    let (code, out) = Bundle::new(Some(&blueprint("- Parse once.", BOUNDARY))).check();
    assert_eq!(code, 1);
    assert!(
        out.contains("blueprint.md:5: no `[[<path>::<symbol>]]`"),
        "{out}"
    );
}

#[test]
fn marker_to_a_missing_file_or_symbol_exits_one() {
    let decision = "- A. [[src/gone.rs::x]]\n- B. [[src/lib.rs::fn render]]";
    let (code, out) = Bundle::new(Some(&blueprint(decision, BOUNDARY))).check();
    assert_eq!(code, 1);
    assert!(
        out.contains("link path does not exist: `src/gone.rs`"),
        "{out}"
    );
    assert!(
        out.contains("symbol `fn render` not found in `src/lib.rs`"),
        "{out}"
    );
}

#[test]
fn out_of_scope_item_without_marker_exits_one() {
    let decision = "- Parse once. [[none: product rule]]";
    let (code, out) = Bundle::new(Some(&blueprint(decision, "- Later work."))).check();
    assert_eq!(code, 1);
    assert!(
        out.contains("blueprint.md:14: no `[[<path>::<symbol>]]`"),
        "{out}"
    );
}

#[test]
fn marker_at_a_symbol_without_its_kind_of_tag_exits_one() {
    // `fn trap` sits under a `GOTCHA:` comment, so a decision may not point at it.
    let decision = "- Parse once. [[src/trap.rs::fn trap]]";
    let (code, out) = Bundle::new(Some(&blueprint(decision, BOUNDARY))).check();
    assert_eq!(code, 1);
    assert!(
        out.contains("no `DECISION:` comment at `fn trap` in `src/trap.rs`"),
        "{out}"
    );
}

#[test]
fn ticked_contract_without_a_resolving_proof_exits_one() {
    let contracts = "- [x] No proof.\n- [x] Prose proof. (proof: ran it)\n- [x] Gone test. (proof: [[src/lib.rs::fn streams]])";
    let (code, out) = Bundle::new(Some(&blueprint_with(
        "- Parse once. [[none: product rule]]",
        contracts,
        BOUNDARY,
    )))
    .check();
    assert_eq!(code, 1);
    assert!(
        out.contains("blueprint.md:8: ticked contract has no `(proof:"),
        "{out}"
    );
    assert!(out.contains("blueprint.md:9: proof names no"), "{out}");
    assert!(
        out.contains("blueprint.md:10: symbol `fn streams` not found in `src/lib.rs`"),
        "{out}"
    );
}
