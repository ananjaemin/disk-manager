#!/bin/sh
# Builds the engine and both programs into one app: app/build/Disk Manager.app
# SIGN names a signing identity. Without one the app is signed ad hoc: it runs, but macOS does not know who made it.
# UNIVERSAL=1 builds for Apple silicon and Intel instead of only this Mac's processor.
set -eu
cd "$(dirname "$0")"
jobs="${JOBS:-$(sysctl -n hw.ncpu)}"
# Rust notes where its sources were. That would put this Mac's user name into the program.
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/home"
build_engine() { cargo build --release --quiet --jobs "$jobs" --manifest-path ../engine/Cargo.toml "$@"; }
mkdir -p build
if [ "${UNIVERSAL:-}" = 1 ]; then
  both="--arch arm64 --arch x86_64"
  build_engine --target aarch64-apple-darwin --target x86_64-apple-darwin
  engine=build/disk-manager
  lipo -create -output "$engine" ../engine/target/aarch64-apple-darwin/release/disk-manager ../engine/target/x86_64-apple-darwin/release/disk-manager
else
  both=""
  build_engine
  engine=../engine/target/release/disk-manager
fi
# shellcheck disable=SC2086
swift build -c release --jobs "$jobs" --quiet $both
# shellcheck disable=SC2086
bin="$(swift build -c release --show-bin-path $both)"

app="build/Disk Manager.app"
menu="$app/Contents/Library/LoginItems/Disk Manager Menu.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Helpers" "$app/Contents/Resources" "$menu/Contents/MacOS"
cp Support/Window.plist "$app/Contents/Info.plist"
cp Support/Menu.plist "$menu/Contents/Info.plist"
cp "$bin/DiskManager" "$app/Contents/MacOS/"
cp "$bin/DiskManagerMenu" "$menu/Contents/MacOS/"
cp "$engine" "$app/Contents/Helpers/disk-manager"
./licenses.sh > "$app/Contents/Resources/Licenses.txt"
cp Resources/ko.json ../design/themes.json "$app/Contents/Resources/"
strip -rSTx "$app/Contents/MacOS/DiskManager" "$menu/Contents/MacOS/DiskManagerMenu"
[ -f build/AppIcon.icns ] && [ build/AppIcon.icns -nt Support/icon.swift ] || swift Support/icon.swift build/AppIcon.icns
cp build/AppIcon.icns "$app/Contents/Resources/"

for part in "$app/Contents/Helpers/disk-manager" "$menu" "$app"; do
  codesign --force --options runtime --sign "${SIGN:--}" "$part" 2>/dev/null
done
codesign --verify --deep --strict "$app"
du -sh "$app"
