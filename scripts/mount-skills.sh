#!/usr/bin/env bash
# Bind-mount every skill folder into ~/.agents/skills through /etc/fstab, so edits in this repo
# are live without `nabu init`. Linux with systemd only. Adds only missing entries, so reruns are
# safe. A symlink at a mount target (a manual install) is replaced by the mount point.
set -euo pipefail

repo="$(realpath "$(dirname "$0")/..")"
dest="$HOME/.agents/skills"
# `nofail` plus this dependency keeps boot going when the repo's disk is missing or late.
base="$(findmnt -n -o TARGET -T "$repo")"

missing=()
stale=()
for dir in "$repo"/skills/*/; do
  target="$dest/$(basename "$dir")"
  if ! awk -v t="$target" '$2 == t { found = 1 } END { exit !found }' /etc/fstab; then
    missing+=("${dir%/} $target none bind,nofail,x-systemd.requires-mounts-for=$base 0 0")
  elif [ "$(stat -c %i "$dir")" != "$(stat -c %i "$target" 2>/dev/null)" ]; then
    # A jj checkout without this folder deletes it and creates it again on return. The mount
    # still holds the deleted folder and shows it empty, so it must be mounted again.
    stale+=("$target")
  fi
done

for target in "${stale[@]}"; do
  # Lazy: a file watcher often holds the old mount open, and a plain umount fails as busy.
  if mountpoint -q "$target"; then sudo umount -l "$target"; fi
  sudo mount "$target"
  echo "Remounted stale $target"
done

if [ ${#missing[@]} -eq 0 ]; then
  echo "All skill folders already in /etc/fstab."
  exit 0
fi

for line in "${missing[@]}"; do
  target="$(echo "$line" | awk '{ print $2 }')"
  if [ -L "$target" ]; then rm "$target"; fi
  mkdir -p "$target"
done

backup="/etc/fstab.bak-nabu-$(date +%Y%m%d%H%M%S)"
sudo cp /etc/fstab "$backup"
printf '%s\n' "# nabu skills -> $dest (bind mounts, added $(date +%F))" "${missing[@]}" \
  | sudo tee -a /etc/fstab >/dev/null
sudo systemctl daemon-reload
sudo mount -a
echo "Added ${#missing[@]} mount(s). Backup: $backup"
findmnt -l -o TARGET | grep -F "$dest/" || true
