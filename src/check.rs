//! `nabu check`: every decision, gotcha, and deferred item of a tablet file must live on in a code
//! comment, and every ticked contract must carry a proof. A link that points at a missing file,
//! symbol, or tag counts as no link => nothing is ticked on trust.
//!
//! Section names and comment tags come from the schema `[check]` table, never from this file.

use crate::Outcome;
use crate::config::Config;
use crate::error::{Error, Result};
use crate::layers::{Layers, read_file};
use crate::report::{self, scan_tasks};
use crate::schema::{Check, heading_key};
use crate::tablets::{Slice, Tablet, TabletKind, find_slice, list_slices, split_target};
use std::fs;
use std::path::{Path, PathBuf};

const NO_SITE: &str = "none:";
const SUPERSEDED: &str = "superseded:";
const NOT_CHECKED: &str = "Not checked:";
/// A tagged comment sits on or just above the code it explains.
const TAG_LINES_ABOVE: usize = 15;
const TAG_LINES_BELOW: usize = 3;
/// Source-language comment starts. Only these lines are searched for planning names.
const COMMENT_STARTS: [&str; 6] = ["//", "*", "/*", "#", "--", "{/*"];

pub fn run(
    root: &Path,
    layers: &Layers,
    config: &Config,
    target: &str,
    tick_gates: bool,
) -> Result<Outcome> {
    let (tablet_name, slice_key) = split_target(target, "check")?;
    let loaded = report::load(root, layers, config, tablet_name)?;
    let resolved = &loaded.resolved;
    // GOTCHA: a repo schema replaces the built-in `schema.toml` whole, with no per-table merge.
    // One written before `[check]` existed has no table, so the fix line must say to add it.
    let check = resolved.schema.check.as_ref().ok_or_else(|| {
        Error::new(
            format!("{}: no [check] table, so `nabu check` cannot tell which sections to read", resolved.path),
            format!(
                "add a [check] table to {path} with `proofs`, `gates`, and [check.markers] (copy it from the built-in schema). A repo schema replaces the built-in one whole, so one written before [check] existed needs it",
                path = resolved.path
            ),
        )
    })?;
    let ctx = Context {
        root,
        check,
        artifact_id: &resolved.schema.artifact.id,
        roles: roles(check),
    };
    let mut blocks = Vec::new();
    let mut failed = false;
    let mut refused = false;
    for file in files(&loaded.tablet, slice_key)? {
        let block = check_file(&ctx, &file, tick_gates)?;
        failed |= block.failed;
        refused |= block.refused;
        blocks.push(block.text);
    }
    let mut text = blocks.join("\n\n");
    if refused {
        text.push_str("\nfix: hand the open contracts to /nabu-build, then run again");
    }
    Ok(Outcome { text, failed })
}

struct Context<'a> {
    root: &'a Path,
    check: &'a Check,
    artifact_id: &'a str,
    roles: Vec<(String, Role<'a>)>,
}

/// What a section is for. A heading in two roles is a schema error, so each heading has one.
enum Role<'a> {
    Proofs,
    Gates,
    Markers(&'a [String]),
}

fn roles(check: &Check) -> Vec<(String, Role<'_>)> {
    let mut roles = vec![
        (heading_key(&check.proofs), Role::Proofs),
        (heading_key(&check.gates), Role::Gates),
    ];
    for (heading, tags) in &check.markers {
        roles.push((heading_key(heading), Role::Markers(tags)));
    }
    roles
}

struct File {
    /// Repo-relative, as `status` shows it.
    shown: String,
    path: PathBuf,
}

/// DECISION: a stacked tablet name means every slice, like `status`.
/// TODO: `stack.md` is not checked: it holds no marker section today. Revisit when the stack template gains one.
fn files(tablet: &Tablet, slice_key: Option<&str>) -> Result<Vec<File>> {
    if let (TabletKind::Plain { file }, None) = (&tablet.kind, slice_key) {
        return Ok(vec![File {
            shown: tablet.shown(),
            path: file.clone(),
        }]);
    }
    // A slice target on a plain tablet fails inside `list_slices` with the usual "not stacked" fix.
    let slices = list_slices(tablet)?;
    let wanted: Vec<&Slice> = match slice_key {
        None => slices.iter().collect(),
        Some(key) => vec![find_slice(tablet, &slices, key)?],
    };
    // Empty input must never pass the gate.
    if wanted.is_empty() {
        return Err(Error::new(
            format!("tablet \"{}\" has no slice files to check", tablet.name),
            format!("nabu new {}/<slice>", tablet.name),
        ));
    }
    Ok(wanted
        .into_iter()
        .map(|slice| File {
            shown: format!("{}/{}", tablet.shown(), slice.file_name()),
            path: tablet.path().join(slice.file_name()),
        })
        .collect())
}

struct Block {
    text: String,
    failed: bool,
    /// `--tick-gates` left the gates open.
    refused: bool,
}

fn check_file(ctx: &Context, file: &File, tick_gates: bool) -> Result<Block> {
    let Some(original) = read_file(&file.path, &file.shown)? else {
        return Err(Error::new(
            format!("{} does not exist", file.shown),
            "write the file, then run again",
        ));
    };
    let blanked = blank_comments(&original);
    let sections = sections(&blanked, &ctx.roles);
    let entries: Vec<Entry> = sections
        .iter()
        .flat_map(|section| match section.role {
            Role::Proofs => entries(section, Kind::Proof),
            Role::Markers(tags) => entries(section, Kind::Marker(tags)),
            Role::Gates => Vec::new(),
        })
        .collect();
    let findings: Vec<(usize, String)> = entries
        .iter()
        .flat_map(|entry| {
            check_entry(ctx, entry)
                .into_iter()
                .map(|message| (entry.line, message))
        })
        .collect();
    let mut lines: Vec<String> = findings
        .iter()
        .map(|(line, message)| format!("error: {}:{line}: {message}", file.shown))
        .collect();
    lines.push(format!(
        "{}: {} entries, {} errors",
        file.shown,
        entries.len(),
        findings.len()
    ));
    let mut failed = !findings.is_empty();
    let mut refused = false;
    if tick_gates && findings.is_empty() {
        match open_gates(ctx, &sections) {
            Ok(gate_lines) => {
                write_ticked(file, &original, &gate_lines)?;
                lines.push(format!("{}: gates ticked", file.shown));
            }
            Err(reasons) => {
                lines.extend(
                    reasons
                        .into_iter()
                        .map(|reason| format!("error: {}: {reason}", file.shown)),
                );
                failed = true;
                refused = true;
            }
        }
    }
    Ok(Block {
        text: lines.join("\n"),
        failed,
        refused,
    })
}

struct Section<'a> {
    role: &'a Role<'a>,
    /// 1-based line number and comment-blanked text of each line under the heading.
    lines: Vec<(usize, &'a str)>,
}

impl Section<'_> {
    fn text(&self) -> String {
        self.lines
            .iter()
            .map(|(_, line)| *line)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Level-2 headings split the file. A heading the schema does not name is not checked.
/// DECISION: headings match exactly (`heading_key`), not by prefix. Prefix matching let
/// `## Decisions (agent)` pass as `## Decisions`, and the built-in headings never needed it.
fn sections<'a>(blanked: &'a str, roles: &'a [(String, Role<'a>)]) -> Vec<Section<'a>> {
    let mut sections: Vec<Section> = Vec::new();
    let mut current: Option<usize> = None;
    for (index, line) in blanked.lines().enumerate() {
        if let Some(heading) = line.strip_prefix("## ") {
            let key = heading_key(heading);
            current = roles
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, role)| {
                    sections.push(Section {
                        role,
                        lines: Vec::new(),
                    });
                    sections.len() - 1
                });
        } else if let Some(at) = current {
            sections[at].lines.push((index + 1, line));
        }
    }
    sections
}

#[derive(Clone, Copy)]
enum Kind<'a> {
    /// A ticked contract that needs a proof.
    Proof,
    /// A decision, gotcha, or deferred item, with the tags its code comment may carry.
    Marker(&'a [String]),
}

struct Entry<'a> {
    line: usize,
    text: String,
    kind: Kind<'a>,
}

/// Top-level bullets with their continuation lines. A blank line ends the bullet.
/// In the proofs section every checkbox `scan_tasks` counts also starts an entry, at any indent:
/// a box `status` counts as ticked must not pass the gate without a proof.
/// An unticked contract is skipped: it has no proof yet.
fn entries<'a>(section: &Section, kind: Kind<'a>) -> Vec<Entry<'a>> {
    let proofs = matches!(kind, Kind::Proof);
    let mut entries: Vec<Entry> = Vec::new();
    let mut open = false;
    for &(number, line) in &section.lines {
        if is_bullet(line) || (proofs && is_task(line)) {
            open = !(proofs && is_unticked_task(line));
            if open {
                entries.push(Entry {
                    line: number,
                    text: line.to_string(),
                    kind,
                });
            }
        } else if line.trim().is_empty() {
            open = false;
        } else if open && let Some(entry) = entries.last_mut() {
            entry.text.push('\n');
            entry.text.push_str(line);
        }
    }
    entries
}

fn is_bullet(line: &str) -> bool {
    line.strip_prefix(['-', '*', '+'])
        .is_some_and(|rest| rest.starts_with(' '))
}

fn is_task(line: &str) -> bool {
    scan_tasks(line).0.total > 0
}

fn is_unticked_task(line: &str) -> bool {
    !scan_tasks(line).1.is_empty()
}

/// Template comments hold example text, not entries. Newlines stay so line numbers stay true.
fn blank_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        let comment = &rest[start..];
        let Some(end) = comment.find("-->") else {
            // An unclosed comment is text: the rest of the file stays visible.
            out.push_str(comment);
            return out;
        };
        out.extend(comment[..end].matches('\n').map(|_| '\n'));
        rest = &comment[end + "-->".len()..];
    }
    out.push_str(rest);
    out
}

fn links(text: &str) -> Vec<&str> {
    let mut links = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("[[") {
        let after = &rest[open + 2..];
        let Some(close) = after.find("]]") else { break };
        let link = &after[..close];
        if !link.is_empty() && !link.contains(']') {
            links.push(link.trim());
        }
        rest = &after[close + 2..];
    }
    links
}

fn check_entry(ctx: &Context, entry: &Entry) -> Vec<String> {
    match entry.kind {
        Kind::Marker(tags) => check_marker(ctx, entry, tags),
        Kind::Proof => check_proof(ctx, entry),
    }
}

fn check_marker(ctx: &Context, entry: &Entry, tags: &[String]) -> Vec<String> {
    let links = links(&entry.text);
    if links.is_empty() {
        return vec!["no `[[<path>::<symbol>]]` or `[[none: <why>]]` marker".into()];
    }
    let mut findings = Vec::new();
    for link in links {
        if let Some(why) = link.strip_prefix(NO_SITE) {
            if why.trim().is_empty() {
                findings.push("`[[none: <why>]]` needs a why".into());
            }
        } else if let Err(message) = check_link(ctx, link, Some(tags)) {
            findings.push(message);
        }
    }
    findings
}

fn check_proof(ctx: &Context, entry: &Entry) -> Vec<String> {
    if entry.text.contains(NOT_CHECKED) {
        return Vec::new();
    }
    if let Some(superseded) = links(&entry.text)
        .into_iter()
        .find(|link| link.starts_with(SUPERSEDED))
    {
        let why = superseded[SUPERSEDED.len()..].trim();
        return if why.is_empty() {
            vec!["`[[superseded: <slice>, <why>]]` needs the slice and a why".into()]
        } else {
            Vec::new()
        };
    }
    let Some((_, proof)) = entry.text.split_once("(proof:") else {
        return vec![format!(
            "ticked contract has no `(proof: …)` or `{NOT_CHECKED} <what>, <why>.`"
        )];
    };
    let links = links(proof);
    if links.is_empty() && !proof.contains('`') {
        return vec!["proof names no `[[<test path>::<test name>]]` or `` `<command>` ``".into()];
    }
    links
        .into_iter()
        .filter_map(|link| check_link(ctx, link, None).err())
        .collect()
}

/// `<path>::<symbol>` exists. For a marker, a comment near the symbol also carries one of the tags.
fn check_link(
    ctx: &Context,
    link: &str,
    tags: Option<&[String]>,
) -> std::result::Result<(), String> {
    let (path, symbol) = link
        .split_once("::")
        .map(|(path, symbol)| {
            (
                path.trim().trim_matches('`'),
                symbol.trim().trim_matches('`'),
            )
        })
        .filter(|(path, symbol)| !path.is_empty() && !symbol.is_empty())
        .ok_or_else(|| format!("link is not `[[<path>::<symbol>]]`: `[[{link}]]`"))?;
    // GOTCHA: a link that leaves the repo (`..`, absolute) is followed. The check only tests whether
    // the symbol is present and prints no file content, so this stays harmless for trusted tablets.
    // TODO: refuse such links before `nabu check` runs on tablets from untrusted sources.
    let target = ctx.root.join(path);
    if !target.is_file() {
        return Err(format!("link path does not exist: `{path}`"));
    }
    let bytes = fs::read(&target).map_err(|err| format!("cannot read `{path}`: {err}"))?;
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = text.lines().collect();
    let hits: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i].contains(symbol))
        .collect();
    if hits.is_empty() {
        return Err(format!("symbol `{symbol}` not found in `{path}`"));
    }
    // An empty tag list means a resolving link is enough.
    let Some(tags) = tags.filter(|tags| !tags.is_empty()) else {
        return Ok(());
    };
    let Some(&hit) = hits.iter().find(|&&hit| {
        window(&lines, hit)
            .iter()
            .any(|line| tags.iter().any(|tag| line.contains(tag.as_str())))
    }) else {
        let wanted: Vec<String> = tags.iter().map(|tag| format!("`{tag}`")).collect();
        return Err(format!(
            "no {} comment at `{symbol}` in `{path}`",
            wanted.join(" or ")
        ));
    };
    match planning_name(&lines, hit, ctx.artifact_id) {
        Some((number, name)) => Err(format!(
            "`{path}`:{number}: comment names `{name}`. Say what the code does or defers, not which slice or {} owns it",
            ctx.artifact_id
        )),
        None => Ok(()),
    }
}

fn window<'a, 'b>(lines: &'b [&'a str], hit: usize) -> &'b [&'a str] {
    let end = (hit + TAG_LINES_BELOW + 1).min(lines.len());
    &lines[hit.saturating_sub(TAG_LINES_ABOVE)..end]
}

/// First comment line near the tagged site that names a slice or the artifact, as (1-based line, match).
/// DECISION: tablets and slices are deleted after the build, so a permanent comment must not point at
/// them. The artifact name comes from the schema; `slice <N>` is a nabu concept, so it stays here.
fn planning_name(lines: &[&str], hit: usize, artifact_id: &str) -> Option<(usize, String)> {
    let start = hit.saturating_sub(TAG_LINES_ABOVE);
    window(lines, hit)
        .iter()
        .enumerate()
        .filter(|(_, line)| {
            COMMENT_STARTS
                .iter()
                .any(|start| line.trim_start().starts_with(start))
        })
        .find_map(|(offset, line)| {
            // ASCII lowercase keeps byte offsets, so the match maps back onto the original line.
            let lower = line.to_ascii_lowercase();
            let (from, to) = [
                slice_reference(&lower),
                find_word(&lower, &artifact_id.to_ascii_lowercase()),
            ]
            .into_iter()
            .flatten()
            .min_by_key(|range| range.0)?;
            Some((start + offset + 1, line[from..to].to_string()))
        })
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Byte range of the first whole-word `needle`.
/// TODO: a bare-word match flags ordinary comments when the artifact id is a common word (`design`, `plan`).
/// Upgrade: match only reference phrasing, or make the banned words a `[check]` key. Revisit when such a schema exists.
fn find_word(haystack: &str, needle: &str) -> Option<(usize, usize)> {
    if needle.is_empty() {
        return None;
    }
    haystack.match_indices(needle).find_map(|(from, found)| {
        let to = from + found.len();
        let before = haystack[..from].chars().next_back();
        let after = haystack[to..].chars().next();
        (!before.is_some_and(is_word_char) && !after.is_some_and(is_word_char))
            .then_some((from, to))
    })
}

/// `slice 2` or `slices 2`, as a whole phrase.
fn slice_reference(lower: &str) -> Option<(usize, usize)> {
    lower.match_indices("slice").find_map(|(from, _)| {
        if lower[..from].chars().next_back().is_some_and(is_word_char) {
            return None;
        }
        let rest = &lower[from + "slice".len()..];
        let rest = rest.strip_prefix('s').unwrap_or(rest);
        let digits = rest.strip_prefix(' ')?;
        let count = digits.chars().take_while(char::is_ascii_digit).count();
        if count == 0 || digits[count..].chars().next().is_some_and(is_word_char) {
            return None;
        }
        Some((from, lower.len() - digits.len() + count))
    })
}

/// Line numbers of the gate boxes to tick, or why the gates stay open.
/// Ticks only when the file holds at least one contract and all are ticked.
/// The progress rule is `scan_tasks`, the one `status` uses: the gates never open on a contract `status` still counts.
/// Zero contracts refuse: an empty plan has nothing to verify.
// DECISION: contracts are counted per section with `scan_tasks`, the rule `status` uses. A hand-rolled
// column-0 `- [ ]` match let `* [ ]` or an indented box slip past the gate while `status` still counted it.
fn open_gates(ctx: &Context, sections: &[Section]) -> std::result::Result<Vec<usize>, Vec<String>> {
    let of_role =
        |want: fn(&Role) -> bool| sections.iter().filter(move |section| want(section.role));
    let (mut total, mut pending) = (0, Vec::new());
    for section in of_role(|role| matches!(role, Role::Proofs)) {
        let (progress, open) = scan_tasks(&section.text());
        total += progress.total;
        pending.extend(open);
    }
    let mut reasons: Vec<String> = pending
        .iter()
        .map(|line| {
            let line = line.trim();
            let shown: String = line.chars().take(100).collect();
            format!("unticked contract, gates left open: {shown}")
        })
        .collect();
    if total == 0 {
        reasons.push(format!(
            "no contract under `## {}`, gates left open",
            ctx.check.proofs
        ));
    }
    let gate_lines: Vec<usize> = of_role(|role| matches!(role, Role::Gates))
        .flat_map(|section| section.lines.iter())
        .filter(|(_, line)| is_unticked_task(line))
        .map(|(number, _)| *number)
        .collect();
    if of_role(|role| matches!(role, Role::Gates)).next().is_none() {
        reasons.push(format!("no `## {}` section to tick", ctx.check.gates));
    }
    if reasons.is_empty() {
        Ok(gate_lines)
    } else {
        Err(reasons)
    }
}

fn write_ticked(file: &File, original: &str, gate_lines: &[usize]) -> Result<()> {
    let mut lines: Vec<String> = original.split('\n').map(str::to_string).collect();
    for &number in gate_lines {
        lines[number - 1] = lines[number - 1].replacen("[ ]", "[x]", 1);
    }
    let ticked = lines.join("\n");
    if ticked != original {
        fs::write(&file.path, ticked).map_err(|err| {
            Error::new(
                format!("cannot write {}: {err}", file.shown),
                format!("check the permissions of {}", file.shown),
            )
        })?;
    }
    Ok(())
}
