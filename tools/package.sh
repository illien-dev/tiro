#!/bin/sh
# macOS (Apple Silicon): builds Tiro.app in target/package, a disk image to install it
# from by dragging it to Applications, and a zip of it.
# GitHub runs it on its macOS runners. Sign with a Developer ID and notarize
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
cp crates/tiro/assets/tiro.png crates/tiro/assets/tiro.icns "$app/Contents/Resources/"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>dev.tiro.app</string>
  <key>CFBundleName</key><string>Tiro</string>
  <key>CFBundleExecutable</key><string>Tiro</string>
  <key>CFBundleIconFile</key><string>tiro</string>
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
# The disk image: dmgbuild lays out its window (tools/dmg.py) with no Finder to drive. It is
# installed in target/, at fixed versions, and nowhere else on the machine.
dmg="target/package/Tiro-$version-macos.dmg"
python3 -m venv target/dmgbuild
target/dmgbuild/bin/pip install --quiet dmgbuild==1.6.7 ds_store==1.3.4 mac_alias==2.2.4
rm -f "$dmg"
target/dmgbuild/bin/dmgbuild -s tools/dmg.py -D app="$app" Tiro "$dmg"
# What opens is what was meant: the app and the way to Applications.
mount="target/package/mount"
hdiutil attach -nobrowse -readonly -mountpoint "$mount" "$dmg" >/dev/null
held=no
[ -x "$mount/Tiro.app/Contents/MacOS/Tiro" ] && [ "$(readlink "$mount/Applications")" = /Applications ] && [ -f "$mount/.DS_Store" ] && held=yes
hdiutil detach "$mount" >/dev/null
[ "$held" = yes ] || { echo "the disk image lacks the app, the link to Applications or its layout" >&2; exit 1; }
echo "app: $app"
echo "disk image: $dmg"
