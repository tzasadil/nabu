#!/usr/bin/env python3
"""Mechanical bundle check for one nabu folder (a plain tablet or one slice), run before the plan reviewers.

Why: the artifacts reviewer kept spending findings on defects a script can see
(L15: paths that do not resolve, L16: `UNCERTAIN` premises outside Gotchas, stray
checkboxes that count as progress). Catching them first leaves the reviewer for
judgment calls.

Usage: check_bundle.py <folder>
Exit 1 when any error is printed, 2 when the folder has no blueprint.md (a stacked tablet root or a typo). Warnings never fail the run.
"""

from __future__ import annotations

import re
import shutil
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

BACKTICK_RE = re.compile(r"`([^`\n]+)`")
# Same grammar as `scan_tasks` in src/report.rs: `-`, `*` or `+`, one space, a box, any indent, fences included.
# A narrower pattern would let a box pass this check that still counts as progress.
BOX_RE = re.compile(r"^\s*[-*+] \[[ xX]\]")
PLACEHOLDER_RE = re.compile(r"^\s*[-*+] \[[ xX]\]\s*<[^>]*>\s*$")
# Only these sections may hold checkboxes: every box in the blueprint is a tracked task.
BOX_SECTIONS = ("contracts", "completion gates")
# jj change IDs use the k-z alphabet. 8+ chars keeps short words out.
CHANGE_ID_RE = re.compile(r"^[k-z]{8,32}$")
FILE_EXT_RE = re.compile(r"\.(ts|tsx|js|jsx|mjs|cjs|json|md|ya?ml|sql|sh|py|prisma|css|scss|html|toml|csv|xlsx|cs|csproj|go|rs|vue|svelte|example|lock)$")
# A line that says it creates a path may name one that does not exist yet.
CREATE_RE = re.compile(r"\b(new|add|adds|create|creates|write|writes|generate|move|moves|rename|renames)\b", re.I)
COMMAND_RE = re.compile(r"^(bash|sh|pnpm|npm|npx|yarn|just|make|uv|python3?|node|go|cargo|dotnet|nabu|rg|fd|jj|docker|vitest|pytest)(\s|$)")
IMPORT_EXTS = (".ts", ".tsx", ".js", ".mjs")
SKIP_DIRS = {".git", ".jj", "node_modules", "dist", "build", "target", ".next", ".turbo", "coverage", "__pycache__", ".venv"}


@dataclass(frozen=True)
class Issue:
    level: str  # "error" | "warning"
    file: str
    line: int
    message: str


def looks_like_path(token: str) -> bool:
    if " " in token or any(c in token for c in "$<>{}*?|=()[]"):
        return False
    if token.startswith(("http://", "https://", "@", "-", "origin/", "upstream/")) or "::" in token or "…" in token or "..." in token:
        return False
    # A leading slash is a route (`/responses`) unless its first segment exists on disk.
    if token.startswith("/") and not Path("/" + token.strip("/").split("/", 1)[0]).exists():
        return False
    return "/" in token or bool(FILE_EXT_RE.search(token))


def resolves(token: str, bases: list[Path], suffixes: set[str]) -> bool:
    clean = token.rstrip("/").split(":", 1)[0].removeprefix("./")
    # Import specifiers omit the extension (`apps/x/src/x.module`).
    candidates = [clean, *(clean + ext for ext in IMPORT_EXTS)]
    if any((base / c).exists() for base in bases for c in candidates):
        return True
    # Partial paths ("knowledge-source/domain/") resolve when some repo path ends with them.
    return any(c in suffixes for c in candidates)


def sections(text: str) -> list[tuple[str, int, str]]:
    """(heading, heading line number, body) per `## ` section. Preamble has heading '' and line 0."""
    out, heading, start, body = [], "", 0, []
    for n, line in enumerate(text.splitlines(), 1):
        if line.startswith("## "):
            out.append((heading, start, "\n".join(body)))
            heading, start, body = line[3:].strip(), n, []
        else:
            body.append(line)
    out.append((heading, start, "\n".join(body)))
    return out


def section_lines(blueprint: str, wanted: tuple[str, ...]):
    """(line number, line) of every body line in the named sections."""
    for heading, start, body in sections(blueprint):
        if heading.lower().startswith(wanted):
            for offset, line in enumerate(body.splitlines(), 1):
                yield start + offset, line


def check_paths(blueprint: str, bases: list[Path], suffixes: set[str]) -> list[Issue]:
    """Only the checklist sections: paths in Out of scope, Gotchas, or Flow may name things that never exist."""
    issues = []
    for n, line in section_lines(blueprint, BOX_SECTIONS):
        for token in BACKTICK_RE.findall(line):
            if not looks_like_path(token) or COMMAND_RE.match(token) or token.startswith("/tmp/"):
                continue
            # Extensionless and rooted nowhere => a route (`admin/directory/owners`), not a path.
            head = token.strip("/").split("/", 1)[0]
            if not FILE_EXT_RE.search(token) and not any((base / head).exists() for base in bases):
                continue
            if resolves(token, bases, suffixes):
                continue
            parent = token.rstrip("/").rsplit("/", 1)[0] if "/" in token.rstrip("/") else ""
            parent_exists = not parent or resolves(parent, bases, suffixes)
            if CREATE_RE.search(line) and parent_exists:
                continue
            # Contracts state outcomes, so "`src/foo.rs` exports X" may name a file the build creates.
            # Its folder must exist: a missing folder is a typo or a stale premise.
            if parent_exists:
                issues.append(Issue("warning", "blueprint.md", n, f"path does not exist yet: `{token}` (new file?)"))
                continue
            issues.append(Issue("error", "blueprint.md", n, f"path does not resolve: `{token}`"))
    return issues


def check_change_ids(blueprint: str, resolve_id) -> list[Issue]:
    issues = []
    for n, line in enumerate(blueprint.splitlines(), 1):
        for token in BACKTICK_RE.findall(line):
            if CHANGE_ID_RE.match(token) and not resolve_id(token):
                issues.append(Issue("error", "blueprint.md", n, f"jj change ID does not resolve: `{token}`"))
    return issues


def check_uncertain(blueprint: str) -> list[Issue]:
    issues = []
    for heading, start, body in sections(blueprint):
        if heading.lower().startswith("gotchas"):
            continue
        for offset, line in enumerate(body.splitlines(), 1):
            if "UNCERTAIN" in line:
                issues.append(Issue("error", "blueprint.md", start + offset, f"`UNCERTAIN` outside Gotchas (section: {heading or 'preamble'})"))
    return issues


def check_boxes(blueprint: str) -> list[Issue]:
    issues = []
    counts = {name: 0 for name in BOX_SECTIONS}
    present = set()
    for heading, start, body in sections(blueprint):
        owner = next((name for name in BOX_SECTIONS if heading.lower().startswith(name)), None)
        if owner:
            present.add(owner)
        for offset, line in enumerate(body.splitlines(), 1):
            if not BOX_RE.match(line):
                continue
            n = start + offset
            if not owner:
                issues.append(Issue("error", "blueprint.md", n, f"checkbox outside Contracts and Completion gates counts as a task (section: {heading or 'preamble'})"))
            elif PLACEHOLDER_RE.match(line):
                issues.append(Issue("error", "blueprint.md", n, "template placeholder checkbox counts as a pending task"))
            else:
                counts[owner] += 1
    for name in BOX_SECTIONS:
        title = name.capitalize()
        if name not in present:
            issues.append(Issue("error", "blueprint.md", 0, f"missing `## {title}` section"))
        elif not counts[name]:
            issues.append(Issue("error", "blueprint.md", 0, f"`## {title}` has no checkbox"))
    return issues


# --- effectful shell ---------------------------------------------------------


def repo_root(folder: Path) -> Path:
    """Same rule as the CLI. A bare `nabu/` folder is not enough: a tablet can be named `nabu`."""
    for parent in folder.parents:
        if (parent / "nabu/tablets").is_dir() or (parent / "nabu/config.toml").is_file():
            return parent
    return next((p for p in folder.parents if (p / ".jj").is_dir()), folder)


def repo_suffixes(root: Path) -> set[str]:
    """Every repo-relative path and all of its trailing sub-paths."""
    if shutil.which("fd"):
        out = subprocess.run(["fd", "--hidden", "--exclude", ".git", "--exclude", ".jj", ".", str(root)], capture_output=True, text=True).stdout
        paths = [Path(p).relative_to(root).as_posix() for p in out.splitlines()]
    else:
        paths = []
        for p in root.rglob("*"):
            rel = p.relative_to(root)
            if not SKIP_DIRS & set(rel.parts):
                paths.append(rel.as_posix())
    suffixes = set()
    for p in paths:
        parts = p.rstrip("/").split("/")
        for i in range(len(parts)):
            suffixes.add("/".join(parts[i:]))
    return suffixes


def jj_resolver(root: Path):
    if not shutil.which("jj") or not (root / ".jj").exists():
        return lambda _id: True
    def resolve(change_id: str) -> bool:
        # --ignore-working-copy: read-only, no snapshot of other sessions' edits.
        result = subprocess.run(["jj", "-R", str(root), "--ignore-working-copy", "log", "--no-graph", "-r", change_id, "-T", "''"], capture_output=True)
        return result.returncode == 0
    return resolve


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print(__doc__.strip().splitlines()[-2], file=sys.stderr)
        return 2
    folder = Path(argv[1]).resolve()
    blueprint_path = folder / "blueprint.md"
    # Empty input must never pass the gate.
    if not blueprint_path.is_file():
        print(f"error: {blueprint_path} does not exist\nfix: pass a plain tablet or one slice folder that holds blueprint.md", file=sys.stderr)
        return 2
    blueprint = blueprint_path.read_text()
    root = repo_root(folder)
    issues = [
        *check_boxes(blueprint),
        *check_paths(blueprint, [root, root.parent], repo_suffixes(root)),
        *check_change_ids(blueprint, jj_resolver(root)),
        *check_uncertain(blueprint),
    ]
    for issue in issues:
        print(f"{issue.level}: {issue.file}:{issue.line}: {issue.message}")
    errors = sum(i.level == "error" for i in issues)
    print(f"{errors} error(s), {len(issues) - errors} warning(s)")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
