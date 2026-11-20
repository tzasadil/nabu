//! `nabu ship`: one bookmark and one GitHub PR per jj revision, bottom-up. Each PR's base is the bookmark of
//! the revision below it, the bottom PR's base is the target. Two or more PRs -> `gh stack link` groups them
//! into one GitHub stack. A rerun after edits pushes the restacked revisions and reuses the open PRs.
//! Every check runs before the first push => a bad range pushes nothing.
//! jj and gh run in the current folder, not the nabu root: a nabu root may hold a nested jj workspace.

use crate::Outcome;
use crate::config::Config;
use crate::error::{Error, Result};
use crate::layers::Layers;
use crate::schema::{self, heading_key};
use crate::tablets::{EXTENSION, HANDOFF_EXTENSION, split_slice_stem};
use std::process::{Command, Output, Stdio};

/// Shared bases. A PR head on one of them would move trunk.
const PROTECTED: &[&str] = &[
    "main",
    "master",
    "develop",
    "staging",
    "qa",
    "prod",
    "experimental",
    "develop-experimental",
];
/// GitHub's pre-receive hook rejects very long ref names.
const SLUG_MAX: usize = 60;
/// Exit code of `gh stack link` when stacked PRs are off for the repo. gh-stack checks this before it creates anything.
const STACKS_OFF: i32 = 9;

#[derive(clap::Args)]
pub struct Args {
    /// Base of the bottom PR: a bookmark (`main`, `main@origin`) or a revision [default for one revision: its parent]
    #[arg(short, long)]
    target: Option<String>,
    /// One revision: one PR, no stack link [default when no -r, -s, or -e: @]
    #[arg(short, long, conflicts_with_all = ["start", "end"])]
    revision: Option<String>,
    /// Bottom revision of a stack [default: the first revision after the fork point of target and end]
    #[arg(short, long, requires = "target")]
    start: Option<String>,
    /// Top revision of a stack [default: the single head of start's descendants]
    #[arg(short, long, requires = "target")]
    end: Option<String>,
    /// Print the bookmarks and the PR chain. Fetches, but pushes and creates nothing
    #[arg(long)]
    dry_run: bool,
}

/// What to ship. A stack needs an explicit target: no base is safe to guess for a range.
enum Selection {
    One(String),
    Stack(Span),
}

enum Span {
    Bottom(String),
    Top(String),
    Both { bottom: String, top: String },
}

struct Request {
    /// The target as given: a revset. Revset checks use it, because a dry run creates no bookmark.
    base: String,
    selection: Selection,
    dry_run: bool,
}

impl From<Args> for Request {
    fn from(args: Args) -> Self {
        let span = match (args.start, args.end) {
            (Some(bottom), Some(top)) => Some(Span::Both { bottom, top }),
            (Some(bottom), None) => Some(Span::Bottom(bottom)),
            (None, Some(top)) => Some(Span::Top(top)),
            (None, None) => None,
        };
        let (base, selection) = match span {
            Some(span) => (
                args.target.expect("clap: -s and -e require -t"),
                Selection::Stack(span),
            ),
            None => {
                let rev = args.revision.unwrap_or_else(|| "@".to_string());
                // As `jjpr`: the parent is the natural base. Parentheses keep a revset argument whole.
                let base = args.target.unwrap_or_else(|| format!("({rev})-"));
                (base, Selection::One(rev))
            }
        };
        Self {
            base,
            selection,
            dry_run: args.dry_run,
        }
    }
}

struct Pr {
    rev: String,
    bookmark: String,
}

/// The base bookmark of the bottom PR.
enum Target {
    Existing(String),
    /// Named from the revision's description. Pushed only after every check passes, with the stack.
    New {
        name: String,
        rev: String,
    },
}

impl Target {
    fn name(&self) -> &str {
        match self {
            Self::Existing(name) | Self::New { name, .. } => name,
        }
    }
}

pub fn run(layers: &Layers, config: &Config, args: Args) -> Result<Outcome> {
    let request = Request::from(args);
    // Loaded before the first jj call: a broken schema must fail before anything is pushed.
    let body_heading = schema::resolve(layers, &config.schema, "nabu/config.toml")?
        .schema
        .ship
        .map(|ship| ship.body);
    jj(&["git", "fetch"])?;
    let target = resolve_target(&request.base)?;
    let range = match &request.selection {
        Selection::One(rev) => rev.clone(),
        Selection::Stack(span) => stack_range(&request.base, span)?,
    };
    let stack = plan(&range)?;
    if let Selection::One(rev) = &request.selection
        && stack.len() != 1
    {
        return Err(Error::new(
            format!("-r {rev} matches {} revisions, not 1", stack.len()),
            "pass one revision, or -s and -e for a stack",
        ));
    }
    if stack.iter().any(|pr| pr.bookmark == target.name()) {
        return Err(Error::new(
            format!(
                "the target and a revision resolve to bookmark '{}'",
                target.name()
            ),
            "give one of them another title, or pass another -t",
        ));
    }
    let top = &stack.last().expect("plan rejects an empty range").rev;
    check_pushable(&request.base, top)?;
    if let Target::Existing(name) = &target {
        check_target_on_origin(name)?;
    }
    if request.dry_run {
        if let Target::New { name, rev } = &target {
            eprintln!("target: would create and push bookmark '{name}' on {rev}");
        }
        open_prs(target.name(), &stack, None)?;
        return Ok(Outcome::ok("dry run: pushed and created nothing".into()));
    }
    if let Target::New { name, rev } = &target {
        push_bookmark(name, rev)?;
        eprintln!("target: created and pushed bookmark '{name}'");
    }
    let target = target.name();
    for pr in &stack {
        // The configured author, not whoever first created the revision. An immutable revision is
        // shared history (a teammate's base branch, or a slice pushed before when `immutable_heads()`
        // holds `remote_bookmarks()`) => it keeps its author, and jj would refuse the rewrite anyway.
        if !is_immutable(&pr.rev)? {
            jj(&[
                "metaedit",
                "--update-author",
                "--force-rewrite",
                "-r",
                &pr.rev,
            ])?;
        }
        push_bookmark(&pr.bookmark, &pr.rev)?;
    }
    let urls = open_prs(target, &stack, Some(body_heading.as_deref()))?;
    link_stack(target, &urls).map(Outcome::ok)
}

/// Fails only when the program cannot start. Callers judge the exit status.
/// Stdin stays inherited, as in a shell: a `jj` or `gh` prompt can still read it.
fn spawn(program: &str, args: &[&str]) -> Result<Output> {
    Command::new(program)
        .args(args)
        .stdin(Stdio::inherit())
        .output()
        .map_err(|err| {
            Error::new(
                format!("cannot run `{program}`: {err}"),
                format!("install {program} and put it on PATH"),
            )
        })
}

/// Stdout of a command that must succeed.
fn tool(program: &str, args: &[&str]) -> Result<String> {
    let out = spawn(program, args)?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    Err(Error::new(
        format!(
            "`{program} {}` failed: {}",
            args.join(" "),
            report_text(&out)
        ),
        "fix the cause above and rerun",
    ))
}

fn jj(args: &[&str]) -> Result<String> {
    tool("jj", &[&["--no-pager"], args].concat())
}

/// Stderr, else stdout: tools put their reason in either.
fn report_text(out: &Output) -> String {
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if stderr.is_empty() {
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    } else {
        stderr
    }
}

fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(String::from)
        .collect()
}

fn slug(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.chars() {
        let c = if c.is_ascii_alphanumeric() {
            c.to_ascii_lowercase()
        } else {
            '-'
        };
        if !(c == '-' && out.ends_with('-')) {
            out.push(c);
        }
    }
    // ASCII only by now => byte truncation keeps whole chars.
    out.truncate(SLUG_MAX);
    out.trim_matches('-').to_string()
}

fn title(rev: &str) -> Result<String> {
    let out = jj(&[
        "log",
        "-r",
        rev,
        "--no-graph",
        "-T",
        "description.first_line()",
    ])?;
    Ok(out.trim().to_string())
}

fn bookmarks_on(rev: &str) -> Result<Vec<String>> {
    let mut names = lines(&jj(&[
        "bookmark",
        "list",
        "-r",
        rev,
        "-T",
        r#"name ++ "\n""#,
    ])?);
    // Local and remote bookmarks print the same name => dedupe.
    names.sort();
    names.dedup();
    Ok(names)
}

/// A revset such as `(@)-` is no valid bookmark pattern => only a plain name is looked up.
fn bookmark_exists(name: &str) -> Result<bool> {
    let plain = name
        .chars()
        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '/' | '-'));
    if !plain || name.is_empty() {
        return Ok(false);
    }
    Ok(!lines(&jj(&["bookmark", "list", &format!("exact:{name}")])?).is_empty())
}

/// Reuse the one non-protected bookmark on rev => a reworded description keeps its branch and PR.
fn head_bookmark(rev: &str) -> Result<String> {
    let existing: Vec<String> = bookmarks_on(rev)?
        .into_iter()
        .filter(|name| !PROTECTED.contains(&name.as_str()))
        .collect();
    let name = match existing.as_slice() {
        [] => slug(&title(rev)?),
        [one] => one.clone(),
        _ => {
            return Err(Error::new(
                format!("{rev} has several bookmarks: {}", existing.join(", ")),
                "jj bookmark delete all but one of them",
            ));
        }
    };
    if name.is_empty() {
        return Err(Error::new(
            format!("{rev} has no description"),
            format!("jj describe -r {rev} -m \"<title>\""),
        ));
    }
    // A description such as "Main" slugs to a trunk name.
    if PROTECTED.contains(&name.as_str()) {
        return Err(Error::new(
            format!("{rev} resolves to protected bookmark '{name}'"),
            format!("jj describe -r {rev} with another title"),
        ));
    }
    Ok(name)
}

/// `bookmark@remote` -> `bookmark`. A revset such as `@-` or `(@)-` has no such split.
fn strip_remote(raw: &str) -> &str {
    let part_ok = |part: &str| {
        !part.is_empty()
            && !part
                .chars()
                .any(|c| matches!(c, '@' | '(' | ')') || c.is_whitespace())
    };
    match raw.split_once('@') {
        Some((name, remote)) if part_ok(name) && part_ok(remote) => name,
        _ => raw,
    }
}

/// The bookmark name `gh pr --base` needs. A revision without one gets a bookmark from its description.
/// Pushes nothing: a later check may still refuse the range.
fn resolve_target(raw: &str) -> Result<Target> {
    let target = strip_remote(raw);
    let found = lines(&jj(&[
        "log",
        "-r",
        raw,
        "--no-graph",
        "--limit",
        "1",
        "-T",
        r#"change_id ++ "\n""#,
    ])?);
    if found.is_empty() {
        return Err(Error::new(
            format!("cannot resolve target '{raw}'"),
            "pass a bookmark such as main",
        ));
    }
    if bookmark_exists(target)? {
        return Ok(Target::Existing(target.to_string()));
    }
    match bookmarks_on(raw)?.as_slice() {
        [one] => {
            eprintln!("target: resolved to bookmark '{one}'");
            return Ok(Target::Existing(one.clone()));
        }
        [] => {}
        found => {
            return Err(Error::new(
                format!("target {raw} has several bookmarks: {}", found.join(", ")),
                "pass one of them as -t",
            ));
        }
    }
    Ok(Target::New {
        name: head_bookmark(raw)?,
        rev: raw.to_string(),
    })
}

fn is_immutable(rev: &str) -> Result<bool> {
    let out = jj(&[
        "log",
        "-r",
        rev,
        "--no-graph",
        "-T",
        r#"if(immutable, "immutable")"#,
    ])?;
    Ok(out.trim() == "immutable")
}

fn push_bookmark(name: &str, rev: &str) -> Result<()> {
    jj(&["bookmark", "set", name, "-r", rev])?;
    jj(&["git", "push", "--bookmark", name])?;
    // Already tracked after a first push => the failure carries no news.
    let _ = spawn(
        "jj",
        &["--no-pager", "bookmark", "track", &format!("{name}@origin")],
    );
    Ok(())
}

fn stack_range(base: &str, span: &Span) -> Result<String> {
    let (bottom, top) = match span {
        Span::Both { bottom, top } => (bottom.clone(), top.clone()),
        Span::Bottom(bottom) => {
            let heads = lines(&jj(&[
                "log",
                "-r",
                &format!("heads({bottom}::)"),
                "--no-graph",
                "-T",
                r#"change_id ++ "\n""#,
            ])?);
            let [head] = heads.as_slice() else {
                return Err(Error::new(
                    format!("-s {bottom} has {} heads, not exactly 1", heads.len()),
                    "pass -e <top revision>",
                ));
            };
            (bottom.clone(), head.clone())
        }
        // fork_point(...)+ alone also matches fork-point children on other branches => restrict to ancestors of top.
        Span::Top(top) => (
            format!("roots(fork_point({base} | {top})+::{top})"),
            top.clone(),
        ),
    };
    Ok(format!("{bottom}::{top}"))
}

fn check_target_on_origin(target: &str) -> Result<()> {
    let pattern = format!("exact:{target}");
    if !jj(&["bookmark", "list", "--all-remotes", &pattern])?.contains("@origin:") {
        return Err(Error::new(
            format!("target bookmark '{target}' is not on origin"),
            format!("jj git push --bookmark {target}"),
        ));
    }
    if !lines(&jj(&["bookmark", "list", "--conflicted", &pattern])?).is_empty() {
        return Err(Error::new(
            format!("target bookmark '{target}' is conflicted"),
            format!("jj bookmark set {target} -r {target}@origin"),
        ));
    }
    Ok(())
}

/// `jj git push` refuses a revision without description anywhere below the head => check the whole span first.
fn check_pushable(base: &str, top: &str) -> Result<()> {
    let blank = lines(&jj(&[
        "log",
        "-r",
        &format!("({base}..{top}) & description(exact:'')"),
        "--no-graph",
        "-T",
        r#"change_id.shortest(8) ++ "\n""#,
    ])?);
    if let Some(first) = blank.first() {
        return Err(Error::new(
            format!(
                "revisions without description between {base} and the stack top: {}",
                blank.join(", ")
            ),
            format!("jj describe -r {first} -m \"<title>\""),
        ));
    }
    Ok(())
}

/// Bottom-up. Any bad revision aborts before the first push.
fn plan(range: &str) -> Result<Vec<Pr>> {
    let ids = lines(&jj(&[
        "log",
        "-r",
        range,
        "--reversed",
        "--no-graph",
        "-T",
        r#"change_id ++ "\n""#,
    ])?);
    if ids.is_empty() {
        return Err(Error::new(
            format!("no revisions in range {range}"),
            "check -r, -s, and -e",
        ));
    }
    let mut out: Vec<Pr> = Vec::new();
    for rev in ids {
        if title(&rev)?.is_empty() {
            return Err(Error::new(
                format!("revision {rev} has no description"),
                format!("jj describe -r {rev} -m \"<title>\""),
            ));
        }
        let bookmark = head_bookmark(&rev)?;
        if out.iter().any(|pr| pr.bookmark == bookmark) {
            return Err(Error::new(
                format!("two revisions resolve to bookmark '{bookmark}'"),
                "give one of them another title",
            ));
        }
        out.push(Pr { rev, bookmark });
    }
    Ok(out)
}

/// A plain tablet `nabu/tablets/<tablet>.md` or a slice `nabu/tablets/<tablet>/<N>-<slice>.md`.
/// Matched as a path suffix: jj prints paths from the jj workspace root, which may sit above the nabu root.
/// The stack file and a tablet's handoff never match.
fn is_artifact(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let is_md = |file: &str| file.ends_with(EXTENSION);
    match parts.as_slice() {
        [.., "nabu", "tablets", file] => is_md(file) && !file.ends_with(HANDOFF_EXTENSION),
        [.., "nabu", "tablets", _, file] => file
            .strip_suffix(EXTENSION)
            .is_some_and(|stem| split_slice_stem(stem).is_some()),
        _ => false,
    }
}

/// Body of the level-2 section `heading`, up to the next level-1 or level-2 heading.
fn section(text: &str, heading: &str) -> String {
    let key = heading_key(heading);
    let mut out = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.starts_with("# ") || line.starts_with("## ") {
            inside = line
                .strip_prefix("## ")
                .is_some_and(|name| heading_key(name) == key);
        } else if inside {
            out.push(line);
        }
    }
    out.join("\n").trim().to_string()
}

/// `body_heading`: the schema's `[ship] body`, `None` when the schema has none.
fn pr_body(rev: &str, body_heading: Option<&str>) -> Result<String> {
    // A slice revision writes its slice file, whose section explains the PR better than the title.
    // Added or modified: `nabu new` creates the empty slice file in the stack revision, so the slice revision only modifies it.
    let touched = jj(&[
        "log",
        "-r",
        rev,
        "--no-graph",
        "-T",
        r#"self.diff().files().filter(|f| f.status() != "removed").map(|f| f.path() ++ "\n").join("")"#,
    ])?;
    let artifacts: Vec<String> = lines(&touched)
        .into_iter()
        .filter(|path| is_artifact(path))
        .collect();
    match body_heading {
        Some(heading) => {
            for path in &artifacts {
                let text = jj(&["file", "show", "-r", rev, &format!("root-file:\"{path}\"")])?;
                let body = section(&text, heading);
                if !body.is_empty() {
                    return Ok(body);
                }
            }
        }
        None if !artifacts.is_empty() => {
            eprintln!(
                "note: the schema has no [ship] body => the PR body is the revision description"
            );
        }
        None => {}
    }
    Ok(jj(&["log", "-r", rev, "--no-graph", "-T", "description"])?
        .trim()
        .to_string())
}

/// Prints the chain bottom-up and returns the PR urls. `body_heading` is `None` on a dry run: it creates nothing.
fn open_prs(target: &str, stack: &[Pr], body_heading: Option<Option<&str>>) -> Result<Vec<String>> {
    let mut base = target;
    let mut urls = Vec::new();
    for pr in stack {
        println!("PR: {} -> {base}", pr.bookmark);
        if let Some(heading) = body_heading {
            // A rerun finds the PR already open: create fails, view still finds the url.
            // TODO: stacked PRs off -> an existing PR keeps its old base (link_stack fixes it where they are on).
            // Revisit when a restack changes the slice order in such a repo.
            let created = spawn(
                "gh",
                &[
                    "pr",
                    "create",
                    "--base",
                    base,
                    "--head",
                    &pr.bookmark,
                    "--title",
                    &title(&pr.rev)?,
                    "--body",
                    &pr_body(&pr.rev, heading)?,
                ],
            )?;
            let view = spawn(
                "gh",
                &["pr", "view", &pr.bookmark, "--json", "url", "--jq", ".url"],
            )?;
            if !view.status.success() {
                let created_err = String::from_utf8_lossy(&created.stderr).trim().to_string();
                let reason = if created_err.is_empty() {
                    report_text(&view)
                } else {
                    created_err
                };
                return Err(Error::new(
                    format!("no PR for '{}': {reason}", pr.bookmark),
                    "gh auth status",
                ));
            }
            let url = String::from_utf8_lossy(&view.stdout).trim().to_string();
            println!("  {url}");
            urls.push(url);
        }
        base = &pr.bookmark;
    }
    Ok(urls)
}

/// Groups the PRs into one GitHub stack: stack view for reviewers, one-step merge up to any PR.
/// Returns the closing `stack:` line.
///
/// Optional: the `gh stack` extension and the repo's stacked-PR feature may be missing. The PRs work without it.
/// `gh stack link` keeps no local state and takes PRs, not branches => jj stays the only tool that moves bookmarks.
/// It also resets a PR base that drifted from the chain, so a reordered rerun fixes the bases where stacks are on.
fn link_stack(target: &str, urls: &[String]) -> Result<String> {
    if urls.len() < 2 {
        return Ok("stack: one PR, nothing to link".into());
    }
    let installed = Command::new("gh")
        .args(["stack", "--version"])
        .output()
        .is_ok_and(|out| out.status.success());
    if !installed {
        return Ok(
            "stack: `gh stack` not installed => PRs stay unlinked (gh extension install github/gh-stack)"
                .into(),
        );
    }
    let mut args = vec!["stack", "link", "--base", target];
    args.extend(urls.iter().map(String::as_str));
    let done = spawn("gh", &args)?;
    if done.status.code() == Some(STACKS_OFF) {
        return Ok("stack: stacked PRs are off for this repo => PRs stay unlinked".into());
    }
    let report = report_text(&done);
    let last = report.lines().last().unwrap_or("no output").trim();
    if !done.status.success() {
        // TODO: link only adds PRs. A dropped slice leaves its PR in the stack, and link refuses the shorter list.
        // Upgrade: unstack and relink automatically. Revisit when slices get dropped after a first ship.
        return Err(Error::new(
            format!("`gh stack link` failed after the PRs opened: {last}"),
            "fix the cause and rerun (open PRs are reused). Dropped a slice -> gh stack unstack <stack number> first",
        ));
    }
    Ok(format!("stack: {last}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_is_a_short_kebab_ref_name() {
        assert_eq!(slug("demo 1: First slice!"), "demo-1-first-slice");
        assert_eq!(slug(&"a".repeat(70)).len(), SLUG_MAX);
        assert_eq!(slug("--x--"), "x");
    }

    #[test]
    fn only_bookmark_at_remote_loses_its_remote() {
        assert_eq!(strip_remote("main@origin"), "main");
        assert_eq!(strip_remote("@-"), "@-");
        assert_eq!(strip_remote("(@)-"), "(@)-");
        assert_eq!(strip_remote("(x@y)-"), "(x@y)-");
    }

    #[test]
    fn artifacts_are_tablet_and_slice_files_only() {
        assert!(is_artifact("nabu/tablets/demo.md"));
        assert!(is_artifact("ws/nabu/tablets/demo/2-second.md"));
        assert!(!is_artifact("nabu/tablets/demo/stack.md"));
        assert!(!is_artifact("nabu/tablets/demo.handoff.md"));
        assert!(!is_artifact("nabu/tablets/demo/handoff.md"));
        assert!(!is_artifact("nabu/archive/demo.md"));
        assert!(!is_artifact("docs/demo.md"));
    }

    #[test]
    fn section_ends_at_the_next_top_heading_and_matches_like_check() {
        let text = "# T\n\n## feature Description \n\nA\n### sub\nB\n## Next\nC\n";
        assert_eq!(section(text, "Feature description"), "A\n### sub\nB");
        assert_eq!(section(text, "Missing"), "");
    }
}
