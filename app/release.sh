#!/bin/sh
# Makes the file people download: app/build/Disk-Manager-<version>.dmg, for Apple silicon and Intel.
set -eu
cd "$(dirname "$0")"
plist() { plutil -extract "$2" raw "Support/$1.plist"; }
version="$(plist Window CFBundleShortVersionString)"
if [ "$version $(plist Window CFBundleVersion)" != "$(plist Menu CFBundleShortVersionString) $(plist Menu CFBundleVersion)" ] || ! grep -q "^version = \"$version\"$" ../engine/Cargo.toml; then
  echo "Support/Window.plist, Support/Menu.plist and engine/Cargo.toml must have the same version." >&2
  exit 1
fi
UNIVERSAL=1 ./build.sh

work="$(mktemp -d)"
cleanup() {
  [ ! -d "$work/mounted/Disk Manager.app" ] || hdiutil detach -quiet "$work/mounted" || true
  rm -rf "$work"
}
trap cleanup EXIT
mkdir "$work/image" "$work/mounted"
# Moved, not copied: a second app with the same id can confuse the login item.
mv "build/Disk Manager.app" "$work/image/"
ln -s /Applications "$work/image/Applications"
dmg="build/Disk-Manager-$version.dmg"
rm -f "$dmg"
hdiutil create -quiet -volname "Disk Manager" -srcfolder "$work/image" -fs HFS+ -format UDZO -imagekey zlib-level=9 "$dmg"

# Look at the result the way a person gets it.
hdiutil verify -quiet "$dmg"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$work/mounted" "$dmg"
app="$work/mounted/Disk Manager.app"
codesign --verify --deep --strict "$app"
for program in Contents/MacOS/DiskManager Contents/Helpers/disk-manager "Contents/Library/LoginItems/Disk Manager Menu.app/Contents/MacOS/DiskManagerMenu"; do
  lipo "$app/$program" -verify_arch arm64 x86_64
done
[ "$(readlink "$work/mounted/Applications")" = /Applications ]
if grep -rqaF "$HOME" "$app"; then
  echo "The app names this Mac's home folder: $(grep -rlaF "$HOME" "$app")" >&2
  exit 1
fi
hdiutil detach -quiet "$work/mounted"

(cd build && shasum -a 256 "Disk-Manager-$version.dmg" | tee "Disk-Manager-$version.dmg.sha256")
