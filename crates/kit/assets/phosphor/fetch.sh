#!/usr/bin/env bash
# Fetches the Phosphor glyphs the kit bundles (regular and fill) and Phosphor's licence.
#
#   bash crates/kit/assets/phosphor/fetch.sh
#
# To add a glyph: find its name at https://phosphoricons.com (the file name under
# assets/regular in phosphor-icons/core), add it to glyphs.txt (sorted), run this,
# then name it in crates/kit/src/icons.rs. The kit's tests check that glyphs.txt,
# the files here and the code agree.
#
# Pinned to a commit of phosphor-icons/core (MIT): main on 2026-12-16, past the v2.0.8
# tag, which lacks some glyphs (memory). Bump REF to move.
set -euo pipefail

REF="2b75f3ad12b420c9504ef05df8d2564a28f8500e"
BASE="https://raw.githubusercontent.com/phosphor-icons/core/${REF}"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

mkdir -p "$HERE/regular" "$HERE/fill"
curl -fsSL "$BASE/LICENSE" -o "$HERE/LICENSE"
while IFS= read -r glyph; do
    glyph="${glyph%$'\r'}"
    [ -z "$glyph" ] && continue
    curl -fsSL "$BASE/assets/regular/${glyph}.svg" -o "$HERE/regular/${glyph}.svg"
    curl -fsSL "$BASE/assets/fill/${glyph}-fill.svg" -o "$HERE/fill/${glyph}-fill.svg"
done < "$HERE/glyphs.txt"
echo "fetched $(grep -c . "$HERE/glyphs.txt") glyphs at $REF"
