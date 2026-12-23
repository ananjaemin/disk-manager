#!/bin/sh
# Builds the app, puts it in /Applications and starts its menu bar item, now and at every login.
# Run it again to update. With --no-login it is not started at login, unless it already was.
set -eu
cd "$(dirname "$0")"
./build.sh

to="/Applications/Disk Manager.app"
if pgrep -f "Contents/Helpers/disk-manager clean" >/dev/null; then
  echo "Disk Manager is deleting something. Try again when it is done." >&2
  exit 1
fi
# By bundle id: a login item does not run under the name of its file.
running() { [ "$(osascript -e "application id \"$1\" is running" 2>/dev/null)" = true ]; }
login() { "$to/Contents/MacOS/DiskManager" --open-at-login "$1"; }
quit() {
  running "$1" || return 0
  osascript -e "tell application id \"$1\" to quit" >/dev/null 2>&1 || true
  for _ in 1 2 3 4 5 6 7 8 9 10; do running "$1" || return 0; sleep 0.5; done
}

at_login=on
if [ -d "$to" ]; then
  [ "${1:-}" = "--no-login" ] && case "$(login status)" in *": on") ;; *) at_login=off ;; esac
  # macOS ties the login item to the exact program, so it is registered anew after an update.
  login off >/dev/null
elif [ "${1:-}" = "--no-login" ]; then
  at_login=off
fi
quit dev.disk-manager
quit dev.disk-manager.menu

# Moved, not copied: with two copies macOS could start the wrong one at login.
rm -rf "$to.new"
mv "build/Disk Manager.app" "$to.new"
rm -rf "$to"
mv "$to.new" "$to"

[ "$at_login" = off ] || login on
sleep 1
running dev.disk-manager.menu || open -g "$to/Contents/Library/LoginItems/Disk Manager Menu.app"
echo "Installed: $to"
