#!/bin/sh
# macOS (Apple Silicon): builds Tiro.app and a zip of it in target/package.
# GitHub runs it on its macOS runners; the app it makes is not yet tested on a Mac. Sign with a Developer ID and notarize
# before distributing: an unsigned app is blocked by Gatekeeper.
set -eu
repo=$(cd "$(dirname "$0")/.." && pwd)
cd "$repo"
cargo build --release -p tiro -p tiro-engine
[ -f runtime/transcribe/libtranscribe.dylib ] || sh tools/fetch-runtimes.sh
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app="target/package/Tiro.app"
rm -rf "$app"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/tiro "$app/Contents/MacOS/Tiro"
cp target/release/tiro-engine "$app/Contents/MacOS/"
cp -R runtime "$app/Contents/MacOS/runtime"
cp crates/tiro/assets/tiro.png "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>dev.tiro.app</string>
  <key>CFBundleName</key><string>Tiro</string>
  <key>CFBundleExecutable</key><string>Tiro</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>1</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>LSUIElement</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Tiro escucha el micrófono solo mientras dictas, y todo se procesa en este Mac.</string>
</dict></plist>
PLIST
codesign --force --deep --sign - "$app"
(cd target/package && ditto -c -k --keepParent Tiro.app "Tiro-$version-macos.zip")
echo "app: $app"
