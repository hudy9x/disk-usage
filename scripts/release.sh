#!/bin/sh
# Build the disk image attached to a GitHub release, into dist/release.
#
# Unlike bundle.sh, the result is meant for other people's Macs: paths of this
# machine are stripped from the binaries, and it is signed ad-hoc so that a
# personal "Apple Development" certificate (which holds an email) stays out.
# Set DISKUSAGE_SIGN_IDENTITY to a "Developer ID Application" one if you have it.
set -eu
cd "$(dirname "$0")/.."
OUT="$PWD/dist/release"
DMG="$OUT/Disk-Usage-macOS-$(uname -m).dmg"
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$OUT"
rm -f "$DMG" "$DMG.sha256"

# A target directory of its own, so daily builds are not thrown away.
RUSTFLAGS="--remap-path-prefix=$PWD=/src --remap-path-prefix=$HOME=/build" \
CARGO_TARGET_DIR="$PWD/target/dist" \
DISKUSAGE_DIST="$STAGE" \
DISKUSAGE_SIGN_IDENTITY="${DISKUSAGE_SIGN_IDENTITY:--}" \
  ./scripts/bundle.sh

if grep -rqF "$HOME" "$STAGE"; then
  echo "error: the bundle still mentions $HOME" >&2
  exit 1
fi
ln -s /Applications "$STAGE/Applications"
hdiutil create -quiet -volname "Disk Usage" -srcfolder "$STAGE" -format UDZO "$DMG"
(cd "$OUT" && shasum -a 256 "$(basename "$DMG")" > "$(basename "$DMG").sha256")
echo "Built $DMG"
