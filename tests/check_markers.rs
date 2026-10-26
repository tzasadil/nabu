//! Guards the verify gate script `check_markers.py`.
//! A marker must point at a real file and symbol: otherwise the gate could be ticked on trust.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use tempfile::TempDir;

const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/skills/nabu-verify/scripts/check_markers.py"
);

/// A throwaway repo holding `src/lib.rs` (with `fn parse`) and one tablet folder.
struct Bundle {
    _tmp: TempDir,
    folder: PathBuf,
}

impl Bundle {
    fn new(blueprint: Option<&str>, backlog: Option<&str>) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().canonicalize().unwrap().join("repo");
        let folder = repo.join("nabu/tablets/demo");
        fs::create_dir_all(&folder).unwrap();
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::write(repo.join("src/lib.rs"), "// why\nfn parse() {}\n").unwrap();
        if let Some(blueprint) = blueprint {
            fs::write(folder.join("blueprint.md"), blueprint).unwrap();
        }
        if let Some(backlog) = backlog {
            fs::write(folder.join("backlog.md"), backlog).unwrap();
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

fn blueprint(decision: &str) -> String {
    format!(
        "# Blueprint demo\n\n## Agent Decisions\n<!-- example - not an entry -->\n{decision}\n\n## Contracts\n- [x] Unchecked here\n\n## Gotchas\n- Trap. (no code site: process only)\n"
    )
}

#[test]
fn every_entry_with_a_resolving_marker_exits_zero() {
    let backlog =
        "<!--- template comment -->\n\n### Later\n\n- **What:** x (code: src/lib.rs::fn parse)\n";
    let decision = "- Parse once.\n  Reason on a second line. (code: `src/lib.rs`::`fn parse`)";
    let (code, out) = Bundle::new(Some(&blueprint(decision)), Some(backlog)).check();
    assert_eq!((code, out.as_str()), (0, "3 entries, 0 error(s)\n"));
}

#[test]
fn folder_without_blueprint_exits_two() {
    let (code, _) = Bundle::new(None, None).check();
    assert_eq!(code, 2);
}

#[test]
fn entry_without_marker_exits_one() {
    let (code, out) = Bundle::new(Some(&blueprint("- Parse once.")), None).check();
    assert_eq!(code, 1);
    assert!(out.contains("blueprint.md:5: no `(code:"), "{out}");
}

#[test]
fn marker_to_a_missing_file_or_symbol_exits_one() {
    let decision = "- A. (code: src/gone.rs::x)\n- B. (code: src/lib.rs::fn render)";
    let (code, out) = Bundle::new(Some(&blueprint(decision)), None).check();
    assert_eq!(code, 1);
    assert!(
        out.contains("marker path does not exist: `src/gone.rs`"),
        "{out}"
    );
    assert!(
        out.contains("symbol `fn render` not found in `src/lib.rs`"),
        "{out}"
    );
}

#[test]
fn backlog_entry_without_marker_exits_one() {
    let backlog = "### Later\n\n- **What:** x\n";
    let decision = "- Parse once. (no code site: product rule)";
    let (code, out) = Bundle::new(Some(&blueprint(decision)), Some(backlog)).check();
    assert_eq!(code, 1);
    assert!(out.contains("backlog.md:1: no `(code:"), "{out}");
}
