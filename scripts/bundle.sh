#!/bin/sh
# Build "Disk Usage.app" (GUI + the CLI used for scheduled scans) into ./dist.
set -eu
cd "$(dirname "$0")/.."
cargo build --release -p diskusage-app -p diskusage-cli
BIN="${CARGO_TARGET_DIR:-target}/release"
APP="${DISKUSAGE_DIST:-dist}/Disk Usage.app"
VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN/disk-usage-app" "$APP/Contents/MacOS/disk-usage-app"
cp "$BIN/diskusage" "$APP/Contents/MacOS/diskusage"
cp crates/app/assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Disk Usage</string>
  <key>CFBundleDisplayName</key><string>Disk Usage</string>
  <key>CFBundleIdentifier</key><string>local.diskusage.app</string>
  <key>CFBundleExecutable</key><string>disk-usage-app</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
# Sign with a stable identity so macOS keeps the Full Disk Access grant across
# rebuilds. An ad-hoc signature ("-") changes with every build, which makes
# macOS forget the grant. Override with DISKUSAGE_SIGN_IDENTITY="<name or hash>".
IDENTITY="${DISKUSAGE_SIGN_IDENTITY:-}"
if [ -z "$IDENTITY" ]; then
  IDENTITY=$(security find-identity -v -p codesigning \
    | awk '/"Apple Development:/ { print $2; exit }')
fi
if [ -z "$IDENTITY" ]; then
  echo "warning: no Apple Development identity found; using ad-hoc signing." >&2
  echo "         Full Disk Access will have to be granted again after each build." >&2
  IDENTITY="-"
fi
# The CLI run by launchd gets its own identifier so its grant is stable too.
codesign --force --timestamp=none --sign "$IDENTITY" \
  --identifier local.diskusage.cli "$APP/Contents/MacOS/diskusage"
codesign --force --timestamp=none --sign "$IDENTITY" "$APP"
codesign --verify --strict "$APP"
echo "Built $APP (signed with $IDENTITY)"
