#!/bin/sh
# Rebuild crates/app/assets/AppIcon.icns from the SVGs. Only needed after
# editing them; the result is checked in. Needs rsvg-convert (brew install librsvg).
set -eu
cd "$(dirname "$0")/../crates/app/assets"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
SET="$TMP/AppIcon.iconset"
mkdir "$SET"
for size in 16 32 128 256 512; do
  # The full drawing turns to mush at 16px, so that size has a simpler one.
  src=icon.svg
  [ "$size" = 16 ] && src=icon-16.svg
  rsvg-convert -w "$size" -h "$size" "$src" -o "$SET/icon_${size}x${size}.png"
  rsvg-convert -w $((size * 2)) -h $((size * 2)) icon.svg -o "$SET/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$SET" -o AppIcon.icns
