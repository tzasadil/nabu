//! Guards `nabu ship` against a throwaway jj repo, a local bare
//! remote, and a fake `gh` that logs its calls. Contracts: each PR is based on the slice below, the PRs are
//! linked bottom-up into one GitHub stack, and a range that `jj git push` would reject pushes nothing.
//! Skipped when `jj` or `git` is missing: the script drives both.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

const FAKE_GH: &str = "#!/bin/sh\necho \"$@\" >> \"$GH_LOG\"\n\
[ \"$1 $2\" = \"pr view\" ] && echo \"https://example.test/pr/$3\"\n\
[ \"$1 $2\" = \"stack link\" ] && exit \"${GH_STACK_EXIT:-0}\"\nexit 0\n";

struct Stack {
    tmp: TempDir,
}

impl Stack {
    /// `main` pushed to the bare remote, then `demo: stack` (empty slice files) -> `demo 1: first` (fills its slice file)
    /// -> `demo 2: second`.
    fn new() -> Option<Self> {
        for tool in ["jj", "git"] {
            if Command::new(tool).arg("--version").output().is_err() {
                return None;
            }
        }
        let stack = Self {
            tmp: tempfile::tempdir().unwrap(),
        };
        let root = stack.root();
        fs::write(
            root.join("jj.toml"),
            "[user]\nname = \"t\"\nemail = \"t@example.com\"\n",
        )
        .unwrap();
        fs::create_dir(root.join("bin")).unwrap();
        fs::write(root.join("bin/gh"), FAKE_GH).unwrap();
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(root.join("bin/gh"), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            Command::new("git")
                .args(["init", "-q", "--bare"])
                .arg(root.join("remote.git"))
                .status()
                .unwrap()
                .success()
        );
        stack.jj_in(&root, &["git", "init", "repo"]);
        fs::write(stack.repo().join("README.md"), "base\n").unwrap();
        stack.jj(&["describe", "-m", "base"]);
        stack.jj(&["bookmark", "create", "main", "-r", "@"]);
        let remote = root.join("remote.git");
        stack.jj(&["git", "remote", "add", "origin", remote.to_str().unwrap()]);
        stack.jj(&["git", "push", "--bookmark", "main"]);
        // The push made @ immutable => jj opened a fresh @ on top of main.
        stack.jj(&["describe", "-m", "demo: stack"]);
        stack.write("nabu/tablets/demo/stack.md", "# Stack\n");
        // As `nabu new` leaves them: empty, in the stack revision.
        stack.write("nabu/tablets/demo/1-first.md", "");
        stack.write("nabu/tablets/demo/2-second.md", "");
        stack.jj(&["new", "-m", "demo 1: first"]);
        stack.write(
            "nabu/tablets/demo/1-first.md",
            "# Blueprint\n\n## Feature description\n\nFirst slice adds X.\n\n## Agent Decisions\n\n- d\n",
        );
        stack.jj(&["new", "-m", "demo 2: second"]);
        stack.write("y.txt", "y\n");
        stack.jj(&["new"]);
        Some(stack)
    }

    fn root(&self) -> PathBuf {
        self.tmp.path().canonicalize().unwrap()
    }

    fn repo(&self) -> PathBuf {
        self.root().join("repo")
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.repo().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn command(&self, program: &str, dir: &Path) -> Command {
        let root = self.root();
        let path = format!(
            "{}:{}",
            root.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let mut cmd = Command::new(program);
        cmd.current_dir(dir)
            .env("JJ_CONFIG", root.join("jj.toml"))
            .env("GH_LOG", root.join("gh.log"))
            // The global layer would read the real `~/.config/nabu`.
            .env("XDG_CONFIG_HOME", root.join("xdg"))
            .env("PATH", path);
        cmd
    }

    fn jj_in(&self, dir: &Path, args: &[&str]) -> String {
        let out = self.command("jj", dir).args(args).output().unwrap();
        assert!(
            out.status.success(),
            "jj {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    fn jj(&self, args: &[&str]) -> String {
        self.jj_in(&self.repo(), args)
    }

    fn ship(&self, extra: &[&str]) -> Output {
        self.ship_with_stack_exit(extra, "0")
    }

    /// `stack_exit` = exit code of the fake `gh stack link`.
    fn ship_with_stack_exit(&self, extra: &[&str], stack_exit: &str) -> Output {
        let range = [
            "-t",
            "main",
            "-s",
            "description(glob:\"demo 1:*\")",
            "-e",
            "@-",
        ];
        self.script(&[&range, extra].concat(), stack_exit)
    }

    fn script(&self, args: &[&str], stack_exit: &str) -> Output {
        self.command(env!("CARGO_BIN_EXE_nabu"), &self.repo())
            .env("GH_STACK_EXIT", stack_exit)
            .arg("ship")
            .args(args)
            .output()
            .unwrap()
    }

    fn gh_log(&self) -> String {
        fs::read_to_string(self.root().join("gh.log")).unwrap_or_default()
    }

    fn remote_bookmarks(&self) -> String {
        self.jj(&["bookmark", "list", "--all-remotes", "glob:demo-*"])
    }
}

#[test]
fn each_pr_is_based_on_the_slice_below() {
    let Some(stack) = Stack::new() else { return };
    let out = stack.ship(&[]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let creates: Vec<String> = stack
        .gh_log()
        .lines()
        .filter(|l| l.starts_with("pr create"))
        .map(String::from)
        .collect();
    assert_eq!(
        creates,
        [
            "pr create --base main --head demo-1-first --title demo 1: first --body First slice adds X.",
            "pr create --base demo-1-first --head demo-2-second --title demo 2: second --body demo 2: second",
        ]
    );
    assert!(
        stack.gh_log().lines().any(|l| l
            == "stack link --base main https://example.test/pr/demo-1-first https://example.test/pr/demo-2-second"),
        "{}",
        stack.gh_log()
    );
    let remote = stack.remote_bookmarks();
    assert!(
        remote.contains("demo-1-first:") && remote.contains("demo-2-second:"),
        "{remote}"
    );
    assert_eq!(remote.matches("@origin:").count(), 2, "{remote}");
}

#[test]
fn dry_run_pushes_and_creates_nothing() {
    let Some(stack) = Stack::new() else { return };
    let out = stack.ship(&["--dry-run"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "PR: demo-1-first -> main\nPR: demo-2-second -> demo-1-first\ndry run: pushed and created nothing\n"
    );
    assert_eq!(stack.gh_log(), "");
    assert_eq!(stack.remote_bookmarks(), "");
}

#[test]
fn a_revision_without_description_below_the_stack_pushes_nothing() {
    let Some(stack) = Stack::new() else { return };
    stack.jj(&[
        "new",
        "--insert-after",
        "main",
        "--insert-before",
        "description(glob:\"demo: stack*\")",
        "--no-edit",
    ]);
    let out = stack.ship(&[]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.starts_with("error: revisions without description"),
        "{stderr}"
    );
    assert!(stderr.contains("\nfix: jj describe -r "), "{stderr}");
    assert_eq!(stack.gh_log(), "");
    assert_eq!(stack.remote_bookmarks(), "");
}

#[test]
fn stack_link_skips_only_when_stacked_prs_are_off() {
    let Some(stack) = Stack::new() else { return };
    let off = stack.ship_with_stack_exit(&[], "9");
    let stdout = String::from_utf8_lossy(&off.stdout);
    assert!(
        off.status.success(),
        "{}",
        String::from_utf8_lossy(&off.stderr)
    );
    assert!(
        stdout.ends_with("stack: stacked PRs are off for this repo => PRs stay unlinked\n"),
        "{stdout}"
    );

    let broken = stack.ship_with_stack_exit(&[], "4");
    let stderr = String::from_utf8_lossy(&broken.stderr);
    assert_eq!(broken.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.starts_with("error: `gh stack link` failed after the PRs opened"),
        "{stderr}"
    );
}

#[test]
fn one_revision_is_based_on_its_parent_and_opens_no_stack() {
    let Some(stack) = Stack::new() else { return };
    let out = stack.script(&["-r", "description(glob:\"demo 2:*\")"], "0");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // The parent had no bookmark => the script named it from its description and pushed it as the base.
    assert_eq!(
        stack.gh_log(),
        "pr create --base demo-1-first --head demo-2-second --title demo 2: second --body demo 2: second\n\
         pr view demo-2-second --json url --jq .url\n"
    );
    let remote = stack.remote_bookmarks();
    assert_eq!(remote.matches("@origin:").count(), 2, "{remote}");
}

#[test]
fn a_range_needs_a_target_and_excludes_one_revision() {
    let Some(stack) = Stack::new() else { return };
    for args in [&["-s", "@-"][..], &["-t", "main", "-r", "@-", "-e", "@-"]] {
        let out = stack.script(args, "0");
        assert_eq!(out.status.code(), Some(2), "{args:?}");
    }
    assert_eq!(stack.gh_log(), "");
    assert_eq!(stack.remote_bookmarks(), "");
}

#[test]
fn the_schema_names_the_section_that_becomes_the_pr_body() {
    let Some(stack) = Stack::new() else { return };
    let builtin = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/defaults/schemas/specless/schema.toml"
    ))
    .unwrap();
    let renamed = builtin.replace(
        "body = \"Feature description\"",
        "body = \"Agent Decisions\"",
    );
    assert_ne!(renamed, builtin, "the built-in schema has no [ship] body");
    stack.write("nabu/schemas/specless/schema.toml", &renamed);
    let out = stack.script(&["-r", "description(glob:\"demo 1:*\")", "-t", "main"], "0");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stack.gh_log().starts_with(
            "pr create --base main --head demo-1-first --title demo 1: first --body - d\n"
        ),
        "{}",
        stack.gh_log()
    );
}

#[test]
fn a_refused_revision_pushes_no_new_target_bookmark() {
    let Some(stack) = Stack::new() else { return };
    // Bare `nabu ship` = `-r @`. The fixture's `@` has no description, and its parent has no bookmark yet.
    let bare = stack.script(&[], "0");
    assert_eq!(bare.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&bare.stderr);
    assert!(stderr.contains("has no description"), "{stderr}");

    let several = stack.script(&["-t", "main", "-r", "description(glob:\"demo *\")"], "0");
    assert_eq!(several.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&several.stderr);
    assert!(stderr.starts_with("error: -r description"), "{stderr}");
    assert!(stderr.contains("matches 2 revisions"), "{stderr}");

    assert_eq!(stack.gh_log(), "");
    assert_eq!(stack.remote_bookmarks(), "");
}

/// A rerun after edits must push again when pushed slices count as immutable
/// (`remote_bookmarks()` in `immutable_heads()`, a common jj setup). The author rewrite skips them.
#[test]
fn a_rerun_pushes_when_pushed_slices_are_immutable() {
    let Some(stack) = Stack::new() else { return };
    let first = stack.ship(&[]);
    assert!(
        first.status.success(),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    let config = stack.root().join("jj.toml");
    let mut text = fs::read_to_string(&config).unwrap();
    text.push_str(
        "[revset-aliases]\n\"immutable_heads()\" = \"builtin_immutable_heads() | remote_bookmarks()\"\n",
    );
    fs::write(&config, text).unwrap();

    let rerun = stack.ship(&[]);
    assert!(
        rerun.status.success(),
        "{}",
        String::from_utf8_lossy(&rerun.stderr)
    );
}
