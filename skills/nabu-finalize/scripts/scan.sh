#!/usr/bin/env bash
# PR-readiness scan of the range: changed files, debug output and hardcoded addresses, env vars the
# diff reads, stale `.env.example` entries, and leftover `.orig` rename backups. Prints findings, edits nothing.
# Usage: scan.sh [<base-ref>]   (jj default: trunk())
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
base_arg="${1:-}"

# shellcheck source=./lib.sh
source "$SCRIPT_DIR/lib.sh"

"$SCRIPT_DIR/diff-overview.sh" "$base_arg"
printf '\n=== RISKY ADDED LINES ===\n'
list_added_lines "$(resolve_base_ref "$base_arg")" | python3 "$SCRIPT_DIR/risk-scan.py"
printf '\n'
"$SCRIPT_DIR/env-vars.sh" "$base_arg"
printf '\n'
"$SCRIPT_DIR/env-example-stale.sh" "$base_arg"
printf '\n=== .orig LEFTOVERS ===\n'
# `repren` and similar leave `.orig` backups. Ignored files never reach a revision, so they are skipped.
fd -H -t f -e orig -E .jj -E .git . || true
