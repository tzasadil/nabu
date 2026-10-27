#!/usr/bin/env bash
# Lists `.env.example` entries no code reads any more. Checks every `.env.example` in the repo:
# monorepos keep one per app.
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=./lib.sh
source "$SCRIPT_DIR/lib.sh"

base_ref="$(resolve_base_ref "${1:-}")"

printf 'BASE %s\n\n' "$base_ref"

mapfile -t examples < <(fd -H -t f -g '.env.example' -E .jj -E .git .)
if [[ ${#examples[@]} -eq 0 ]]; then
  echo "No .env.example found, skipping stale env check."
  exit 0
fi

any=0
for example in "${examples[@]}"; do
  stale=()
  while IFS='=' read -r key _ || [[ -n "$key" ]]; do
    key="${key#"${key%%[![:space:]]*}"}"
    key="${key#export }"
    [[ "$key" =~ ^[A-Z][A-Z0-9_]*$ ]] || continue
    # Any whole-word mention outside env files counts: config loaders read names many ways
    # (`process.env.X`, `config.get('X')`, compose `${X}`), and a missed form would flag a live var.
    if ! rg -q -w --hidden -g '!.jj' -g '!.git' -g '!**/.env*' "$key" . 2>/dev/null; then
      stale+=("$key")
    fi
  done <"$example"
  if [[ ${#stale[@]} -gt 0 ]]; then
    any=1
    printf 'Stale entries in %s (no references found in code):\n' "${example#./}"
    printf '  - %s\n' "${stale[@]}"
  fi
done

[[ $any -eq 1 ]] || echo "All vars in every .env.example are referenced in the codebase."
