//! Guards the exit codes of the refine gate script `check_bundle.py`.
//! Exit 2 on a path that is no file matters most: the gate must never pass on empty input.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use tempfile::TempDir;

const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/skills/nabu-inscribe/scripts/check_bundle.py"
);

/// A throwaway repo holding `src/lib.rs` and one plain tablet file.
struct Bundle {
    _tmp: TempDir,
    file: PathBuf,
}

impl Bundle {
    fn new(blueprint: Option<&str>) -> Self {
        Self::named("demo", blueprint)
    }

    fn named(tablet: &str, blueprint: Option<&str>) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().canonicalize().unwrap().join("repo");
        let tablets = repo.join("nabu/tablets");
        let file = tablets.join(format!("{tablet}.md"));
        fs::create_dir_all(&tablets).unwrap();
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::write(repo.join("src/lib.rs"), "").unwrap();
        if let Some(blueprint) = blueprint {
            fs::write(&file, blueprint).unwrap();
        }
        Self { _tmp: tmp, file }
    }

    /// Exit code and stdout.
    fn check(&self) -> (i32, String) {
        let out = Command::new("python3")
            .args(["-I", SCRIPT])
            .arg(&self.file)
            .output()
            .unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8(out.stdout).unwrap(),
        )
    }
}

const CONTRACTS: &str = "## Contracts\n- [ ] `src/lib.rs` exports the parser.\n\n";
const GATES: &str = "## Completion gates\n- [ ] Use skill `nabu-verify`.\n\n";
const GOTCHAS: &str = "## Gotchas\n- UNCERTAIN: a claim.\n";

fn blueprint(sections: &[&str]) -> String {
    format!("# Blueprint demo\n\n{}", sections.concat())
}

#[test]
fn clean_file_exits_zero() {
    let (code, out) = Bundle::new(Some(&blueprint(&[CONTRACTS, GATES, GOTCHAS]))).check();
    assert_eq!((code, out.as_str()), (0, "0 error(s), 0 warning(s)\n"));
}

#[test]
fn missing_file_or_stack_folder_exits_two() {
    let (code, _) = Bundle::new(None).check();
    assert_eq!(code, 2);
    let stack = Bundle::new(None);
    fs::create_dir(&stack.file).unwrap();
    assert_eq!(stack.check().0, 2);
}

#[test]
fn contract_path_in_a_missing_folder_exits_one() {
    let contracts = "## Contracts\n- [ ] `lib/missing.rs` exports the parser.\n\n";
    let (code, out) = Bundle::new(Some(&blueprint(&[contracts, GATES]))).check();
    assert_eq!(code, 1);
    assert!(
        out.contains("path does not resolve: `lib/missing.rs`"),
        "{out}"
    );
}

#[test]
fn new_file_in_an_existing_folder_only_warns() {
    let contracts = "## Contracts\n- [ ] `src/parser.rs` exports the parser.\n\n";
    let (code, out) = Bundle::new(Some(&blueprint(&[contracts, GATES]))).check();
    assert_eq!(code, 0);
    assert!(
        out.contains("path does not exist yet: `src/parser.rs`"),
        "{out}"
    );
}

#[test]
fn paths_outside_the_checklist_are_not_checked() {
    let out_of_scope = "## Out of scope\n- `lib/missing.rs` stays as it is.\n";
    let (code, out) = Bundle::new(Some(&blueprint(&[CONTRACTS, GATES, out_of_scope]))).check();
    assert_eq!((code, out.as_str()), (0, "0 error(s), 0 warning(s)\n"));
}

#[test]
fn uncertain_outside_gotchas_exits_one() {
    let decisions = "## Agent Decisions\n- UNCERTAIN: a claim.\n\n";
    let (code, out) = Bundle::new(Some(&blueprint(&[decisions, CONTRACTS, GATES]))).check();
    assert_eq!(code, 1);
    assert!(out.contains("`UNCERTAIN` outside Gotchas"), "{out}");
}

#[test]
fn stray_checkbox_in_any_list_form_exits_one() {
    // `* [X]` counts as a task in the CLI, so the check must see it too.
    let gotchas = "## Gotchas\n* [X] looks done\n";
    let (code, out) = Bundle::new(Some(&blueprint(&[CONTRACTS, GATES, gotchas]))).check();
    assert_eq!(code, 1);
    assert!(
        out.contains("checkbox outside Contracts and Completion gates"),
        "{out}"
    );
}

#[test]
fn template_placeholder_checkbox_exits_one() {
    let contracts = "## Contracts\n- [ ] <must-hold outcome>\n\n";
    let (code, out) = Bundle::new(Some(&blueprint(&[contracts, GATES]))).check();
    assert_eq!(code, 1);
    assert!(out.contains("template placeholder checkbox"), "{out}");
    assert!(out.contains("`## Contracts` has no checkbox"), "{out}");
}

#[test]
fn missing_completion_gates_exits_one() {
    let (code, out) = Bundle::new(Some(&blueprint(&[CONTRACTS]))).check();
    assert_eq!(code, 1);
    assert!(
        out.contains("missing `## Completion gates` section"),
        "{out}"
    );
}

#[test]
fn tablet_named_nabu_still_finds_the_repo_root() {
    let (code, out) = Bundle::named("nabu", Some(&blueprint(&[CONTRACTS, GATES, GOTCHAS]))).check();
    assert_eq!((code, out.as_str()), (0, "0 error(s), 0 warning(s)\n"));
}
