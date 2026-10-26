#!/usr/bin/env python3
"""Code-marker check for one nabu folder (a plain tablet or one slice), run by verify before it ticks the marker gate.

Why: a blueprint and its backlog are retired after implementation, so every decision,
gotcha, and backlog entry must live on in a code comment. Each entry names where:
`(code: <path>::<symbol>)`, or `(no code site: <why>)` for an entry with no place in code
(a process decision, a feature not built yet). A marker that points at a missing file or
symbol is the same as no marker, so the gate cannot be ticked on trust.

Usage: check_markers.py <folder>
Exit 1 when any error is printed, 2 when the folder has no blueprint.md.
"""

from __future__ import annotations

import re
import sys
from dataclasses import dataclass
from pathlib import Path

CODE_RE = re.compile(r"\(code: ([^)]+)\)")
NO_SITE_RE = re.compile(r"\(no code site: [^)]*\S[^)]*\)")
# Template comments hold example text, not entries.
COMMENT_RE = re.compile(r"<!--.*?-->", re.S)
BLUEPRINT_SECTIONS = ("decisions", "agent decisions", "user decisions", "gotchas")


@dataclass(frozen=True)
class Entry:
    file: str
    line: int
    text: str


@dataclass(frozen=True)
class Issue:
    file: str
    line: int
    message: str


def blank_comments(text: str) -> str:
    """Drop comments but keep their newlines, so line numbers stay true."""
    return COMMENT_RE.sub(lambda m: "\n" * m.group(0).count("\n"), text)


def blueprint_entries(text: str) -> list[Entry]:
    """Top-level bullets, with their continuation lines, under the decision and gotcha sections."""
    entries, heading, current = [], "", None
    for n, line in enumerate(blank_comments(text).splitlines(), 1):
        if line.startswith("## "):
            heading, current = line[3:].strip().lower(), None
            continue
        if not heading.startswith(BLUEPRINT_SECTIONS):
            continue
        if line.startswith(("- ", "* ", "+ ")):
            current = [n, line]
            entries.append(current)
        elif current and line.strip():
            current.append(line)
        elif not line.strip():
            current = None
    return [Entry("blueprint.md", e[0], "\n".join(e[1:])) for e in entries]


def backlog_entries(text: str) -> list[Entry]:
    """One entry per `###` section."""
    entries = []
    for n, line in enumerate(blank_comments(text).splitlines(), 1):
        if line.startswith("### "):
            entries.append([n, line])
        elif line.startswith("## "):
            entries.append(None)
        elif entries and entries[-1] is not None:
            entries[-1].append(line)
    return [Entry("backlog.md", e[0], "\n".join(e[1:])) for e in entries if e]


def check_entry(entry: Entry, root: Path) -> list[Issue]:
    refs = [ref.strip() for group in CODE_RE.findall(entry.text) for ref in group.split(",")]
    if not refs:
        if NO_SITE_RE.search(entry.text):
            return []
        return [Issue(entry.file, entry.line, "no `(code: <path>::<symbol>)` or `(no code site: <why>)` marker")]
    issues = []
    for ref in refs:
        path, sep, symbol = ref.partition("::")
        path, symbol = path.strip().strip("`"), symbol.strip().strip("`")
        if not sep or not path or not symbol:
            issues.append(Issue(entry.file, entry.line, f"marker is not `<path>::<symbol>`: `{ref}`"))
            continue
        target = root / path
        if not target.is_file():
            issues.append(Issue(entry.file, entry.line, f"marker path does not exist: `{path}`"))
        elif symbol not in target.read_text(errors="replace"):
            issues.append(Issue(entry.file, entry.line, f"symbol `{symbol}` not found in `{path}`"))
    return issues


def repo_root(folder: Path) -> Path:
    """Same rule as the CLI. A bare `nabu/` folder is not enough: a tablet can be named `nabu`."""
    for parent in folder.parents:
        if (parent / "nabu/tablets").is_dir() or (parent / "nabu/config.toml").is_file():
            return parent
    return next((p for p in folder.parents if (p / ".jj").is_dir()), folder)


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print(__doc__.strip().splitlines()[-2], file=sys.stderr)
        return 2
    folder = Path(argv[1]).resolve()
    blueprint = folder / "blueprint.md"
    # Empty input must never pass the gate.
    if not blueprint.is_file():
        print(f"error: {blueprint} does not exist\nfix: pass a plain tablet or one slice folder that holds blueprint.md", file=sys.stderr)
        return 2
    backlog = folder / "backlog.md"
    entries = blueprint_entries(blueprint.read_text())
    if backlog.is_file():
        entries += backlog_entries(backlog.read_text())
    root = repo_root(folder)
    issues = [issue for entry in entries for issue in check_entry(entry, root)]
    for issue in issues:
        print(f"error: {issue.file}:{issue.line}: {issue.message}")
    print(f"{len(entries)} entries, {len(issues)} error(s)")
    return 1 if issues else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
