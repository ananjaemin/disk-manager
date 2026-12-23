#!/bin/sh
# Builds the engine and both programs into one app: app/build/Disk Manager.app
# SIGN names a signing identity. Without it the app is signed for this Mac only.
set -eu
cd "$(dirname "$0")"
jobs="${JOBS:-$(sysctl -n hw.ncpu)}"
cargo build --release --quiet --jobs "$jobs" --manifest-path ../engine/Cargo.toml
swift build -c release --jobs "$jobs" --quiet
bin="$(swift build -c release --show-bin-path)"

app="build/Disk Manager.app"
menu="$app/Contents/Library/LoginItems/Disk Manager Menu.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Helpers" "$app/Contents/Resources" "$menu/Contents/MacOS"
cp Support/Window.plist "$app/Contents/Info.plist"
cp Support/Menu.plist "$menu/Contents/Info.plist"
cp "$bin/DiskManager" "$app/Contents/MacOS/"
cp "$bin/DiskManagerMenu" "$menu/Contents/MacOS/"
cp ../engine/target/release/disk-manager "$app/Contents/Helpers/"
cp Resources/ko.json ../design/themes.json "$app/Contents/Resources/"
strip -rSTx "$app/Contents/MacOS/DiskManager" "$menu/Contents/MacOS/DiskManagerMenu"
[ -f build/AppIcon.icns ] && [ build/AppIcon.icns -nt Support/icon.swift ] || swift Support/icon.swift build/AppIcon.icns
cp build/AppIcon.icns "$app/Contents/Resources/"

for part in "$app/Contents/Helpers/disk-manager" "$menu" "$app"; do
  codesign --force --options runtime --sign "${SIGN:--}" "$part" 2>/dev/null
done
codesign --verify --deep --strict "$app"
du -sh "$app"
