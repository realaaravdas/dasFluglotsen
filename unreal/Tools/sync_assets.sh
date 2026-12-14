#!/usr/bin/env bash
# Copies the Rust game's raw assets into unreal/Content/Raw (gitignored) so Unreal can stage/import them.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
src="$here/../../assets"
dst="$here/../Content/Raw"
mkdir -p "$dst"
for d in real audio models textures globe; do
  rm -rf "$dst/$d"; cp -R "$src/$d" "$dst/$d"
done
echo "Synced assets -> $dst"
