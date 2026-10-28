#!/usr/bin/env python3
"""Code-marker and proof check for one nabu artifact file (a plain tablet or one slice), run by verify before it ticks the marker gate.

Why: a blueprint is retired after implementation, so every decision, gotcha, and Out of
scope item must live on in a code comment. Each entry names where with a wiki link:
`[[<path>::<symbol>]]`, or `[[none: <why>]]` for an entry with no place in code
(a process decision, a feature not built yet, a plain boundary: `[[none: boundary]]`). The comment carries the tag of
its kind (`DECISION:`, `GOTCHA:`, `TODO:`, `ASK:`) next to the cited symbol => `rg 'DECISION:'`
lists a repo's lasting decisions after the blueprints are gone. A ticked contract carries
`(proof: [[<test path>::<test name>]])`, `` (proof: `<command>`) ``, or `Not checked: <what>, <why>.`
A ticked contract a later slice changed carries `[[superseded: <slice>, <why>]]` instead: it held when its slice shipped.
A link that points at a missing file, symbol, or tag is the same as no link => no gate is ticked on trust.
A tagged comment that names a slice or blueprint is an error: those are retired, the comment is not.

Usage: check_markers.py <file> [--tick-gates]
--tick-gates: on a clean run with every contract ticked, tick every `## Completion gates` box.
Exit 1 when any error is printed, 2 when the path is no file.
"""

from __future__ import annotations

import re
import sys
from dataclasses import dataclass
from pathlib import Path

LINK_RE = re.compile(r"\[\[([^\]]+)\]\]")
NO_SITE = "none:"
SUPERSEDED = "superseded:"
# Planning names a permanent comment must not carry: the blueprint they point at is retired.
PLANNING_RE = re.compile(r"\b(slices? \d+(-\d+)?|blueprint)\b", re.I)
# Template comments hold example text, not entries.
COMMENT_RE = re.compile(r"<!--.*?-->", re.S)
# Section heading prefix -> tags its code comment may carry.
SECTION_TAGS = {
    "decisions": ("DECISION:",),
    "agent decisions": ("DECISION:",),
    "user decisions": ("DECISION:",),
    "gotchas": ("GOTCHA:",),
    "out of scope": ("TODO:", "ASK:"),
    # A proof cites a test, which needs no tag.
    "contracts": (),
}
BLUEPRINT_SECTIONS = tuple(SECTION_TAGS)
# A tagged comment sits on or just above the code it explains.
TAG_LINES_ABOVE, TAG_LINES_BELOW = 15, 3


@dataclass(frozen=True)
class Entry:
    file: str
    line: int
    text: str
    tags: tuple[str, ...]


@dataclass(frozen=True)
class Issue:
    file: str
    line: int
    message: str


def blank_comments(text: str) -> str:
    """Drop comments but keep their newlines, so line numbers stay true."""
    return COMMENT_RE.sub(lambda m: "\n" * m.group(0).count("\n"), text)


def blueprint_entries(text: str, name: str) -> list[Entry]:
    """Top-level bullets, with their continuation lines, under the decision, gotcha, and Out of scope sections, plus ticked contracts."""
    entries, heading, current = [], "", None
    for n, line in enumerate(blank_comments(text).splitlines(), 1):
        if line.startswith("## "):
            heading, current = line[3:].strip().lower(), None
            continue
        if not heading.startswith(BLUEPRINT_SECTIONS):
            continue
        if heading.startswith("contracts") and line.startswith(("- [ ]", "* [ ]", "+ [ ]")):
            current = None
        elif line.startswith(("- ", "* ", "+ ")):
            current = [n, SECTION_TAGS[next(k for k in SECTION_TAGS if heading.startswith(k))], line]
            entries.append(current)
        elif current and line.strip():
            current.append(line)
        elif not line.strip():
            current = None
    return [Entry(name, e[0], "\n".join(e[2:]), e[1]) for e in entries]


def check_entry(entry: Entry, root: Path) -> list[Issue]:
    return check_marker(entry, root) if entry.tags else check_proof(entry, root)


def check_marker(entry: Entry, root: Path) -> list[Issue]:
    links = LINK_RE.findall(entry.text)
    if not links:
        return [Issue(entry.file, entry.line, "no `[[<path>::<symbol>]]` or `[[none: <why>]]` marker")]
    issues = []
    for link in links:
        link = link.strip()
        if link.startswith(NO_SITE):
            if not link[len(NO_SITE):].strip():
                issues.append(Issue(entry.file, entry.line, "`[[none: <why>]]` needs a why"))
            continue
        issues += check_link(entry, root, link)
    return issues


def check_proof(entry: Entry, root: Path) -> list[Issue]:
    if "Not checked:" in entry.text:
        return []
    superseded = [link for link in LINK_RE.findall(entry.text) if link.strip().startswith(SUPERSEDED)]
    if superseded:
        why = superseded[0].strip()[len(SUPERSEDED):].strip()
        return [] if why else [Issue(entry.file, entry.line, "`[[superseded: <slice>, <why>]]` needs the slice and a why")]
    _, sep, proof = entry.text.partition("(proof:")
    if not sep:
        return [Issue(entry.file, entry.line, "ticked contract has no `(proof: …)` or `Not checked: <what>, <why>.`")]
    links = LINK_RE.findall(proof)
    if not links and "`" not in proof:
        return [Issue(entry.file, entry.line, "proof names no `[[<test path>::<test name>]]` or `` `<command>` ``")]
    return [issue for link in links for issue in check_link(entry, root, link.strip())]


def check_link(entry: Entry, root: Path, link: str) -> list[Issue]:
    """`<path>::<symbol>` exists, and for a marker the comment next to it carries the entry's tag."""
    path, sep, symbol = link.partition("::")
    path, symbol = path.strip().strip("`"), symbol.strip().strip("`")
    if not sep or not path or not symbol:
        return [Issue(entry.file, entry.line, f"link is not `[[<path>::<symbol>]]`: `[[{link}]]`")]
    target = root / path
    if not target.is_file():
        return [Issue(entry.file, entry.line, f"link path does not exist: `{path}`")]
    lines = target.read_text(errors="replace").splitlines()
    hits = [i for i, line in enumerate(lines) if symbol in line]
    if not hits:
        return [Issue(entry.file, entry.line, f"symbol `{symbol}` not found in `{path}`")]
    if not entry.tags:
        return []
    tagged_hits = [i for i in hits if tagged(lines, i, entry.tags)]
    if not tagged_hits:
        wanted = " or ".join(f"`{t}`" for t in entry.tags)
        return [Issue(entry.file, entry.line, f"no {wanted} comment at `{symbol}` in `{path}`")]
    named = planning_name(lines, tagged_hits[0])
    if named:
        return [Issue(entry.file, entry.line, f"`{path}`:{named[0]}: comment names `{named[1]}`. Say what the code does or defers, not which slice or blueprint owns it")]
    return []


def tagged(lines: list[str], hit: int, tags: tuple[str, ...]) -> bool:
    window = lines[max(0, hit - TAG_LINES_ABOVE): hit + TAG_LINES_BELOW + 1]
    return any(tag in line for line in window for tag in tags)


def planning_name(lines: list[str], hit: int) -> tuple[int, str] | None:
    """First comment line near the tagged site that names a slice or blueprint, as (1-based line, match)."""
    start = max(0, hit - TAG_LINES_ABOVE)
    for i, line in enumerate(lines[start: hit + TAG_LINES_BELOW + 1], start + 1):
        if not line.lstrip().startswith(("//", "*", "/*", "#", "--", "{/*")):
            continue
        match = PLANNING_RE.search(line)
        if match:
            return i, match.group(0)
    return None


def tick_gates(blueprint: Path) -> list[str]:
    """Ticks every `## Completion gates` box. Returns the unticked contracts instead when any is left."""
    lines = blueprint.read_text().split("\n")
    heading, open_contracts, gates = "", [], []
    for i, line in enumerate(lines):
        if line.startswith("## "):
            heading = line[3:].strip().lower()
        elif line.startswith("- [ ]") and heading.startswith("contracts"):
            open_contracts.append(line)
        elif line.startswith("- [ ]") and heading.startswith("completion gates"):
            gates.append(i)
    if open_contracts:
        return open_contracts
    for i in gates:
        lines[i] = "- [x]" + lines[i][len("- [ ]"):]
    blueprint.write_text("\n".join(lines))
    return []


def repo_root(path: Path) -> Path:
    """Same rule as the CLI. A bare `nabu/` folder is not enough: a tablet can be named `nabu`."""
    for parent in path.parents:
        if (parent / "nabu/tablets").is_dir() or (parent / "nabu/config.toml").is_file():
            return parent
    return next((p for p in path.parents if (p / ".jj").is_dir()), path.parent)


def main(argv: list[str]) -> int:
    args = [a for a in argv[1:] if a != "--tick-gates"]
    if len(args) != 1:
        print(next(line for line in __doc__.splitlines() if line.startswith("Usage:")), file=sys.stderr)
        return 2
    blueprint = Path(args[0]).resolve()
    # Empty input must never pass the gate.
    if not blueprint.is_file():
        print(f"error: {blueprint} is no file\nfix: pass the tablet file nabu/tablets/<tablet>.md or one slice file nabu/tablets/<tablet>/<N>-<slice>.md", file=sys.stderr)
        return 2
    entries = blueprint_entries(blueprint.read_text(), blueprint.name)
    root = repo_root(blueprint)
    issues = [issue for entry in entries for issue in check_entry(entry, root)]
    for issue in issues:
        print(f"error: {issue.file}:{issue.line}: {issue.message}")
    print(f"{len(entries)} entries, {len(issues)} error(s)")
    if issues:
        return 1
    if "--tick-gates" in argv:
        open_contracts = tick_gates(blueprint)
        for line in open_contracts:
            print(f"error: unticked contract, gates left open: {line[:100]}")
        if open_contracts:
            print("fix: hand the contract to /nabu-build, then run again")
            return 1
        print("completion gates ticked")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
