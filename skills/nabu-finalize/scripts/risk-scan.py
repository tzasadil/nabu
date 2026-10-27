#!/usr/bin/env python3
"""Flag added lines that review lanes do not own: debug output and hardcoded local or IP addresses.

Reads the compact added-line stream of `list_added_lines` from stdin:
  path
  line<TAB>content
"""

from __future__ import annotations

import re
import sys

LOCAL = re.compile(r"(localhost|127\.0\.0\.1|0\.0\.0\.0)")
RULES = [
    ("debug-leftover", re.compile(r"(console\.(log|debug)\(|print\(|fmt\.Println|var_dump\(|dbg!\(|logger\.(debug|trace)\()")),
    ("local-address", LOCAL),
    ("hardcoded-ip", re.compile(r"\b\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}\b")),
]


def main() -> int:
    found, current_file = False, ""
    for raw in sys.stdin:
        line = raw.rstrip("\n")
        # Path headers have no tab. Content rows are "lineno<TAB>content".
        if "\t" not in line:
            current_file = line
            continue
        lineno, content = line.split("\t", 1)
        # First matching rule wins => one line, one finding.
        category = next((name for name, rule in RULES if rule.search(content)), None)
        if current_file and category:
            print(f"[{category}] {current_file}:{lineno} {content.strip()}")
            found = True
    if not found:
        print("No debug output or hardcoded addresses on added lines.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
