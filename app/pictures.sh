#!/bin/sh
# Draws the pictures of the READMEs into docs/images, from example data. Needs a finished build and
# cwebp (brew install webp).
set -eu
cd "$(dirname "$0")"
app="${1:-build/Disk Manager.app}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export DISK_MANAGER_REPO="$PWD/.." DISK_MANAGER_STATE="$work/state" XDG_CONFIG_HOME="$work/config"
mkdir -p "$work/state/hosts" "$work/config/disk-manager" ../docs/images
echo '{"hosts": {"studio": {"ssh": "studio", "command": "x"}, "travel": {"ssh": "travel", "command": "x"}}, "ai": {"url": "https://x/messages", "model": "claude-sonnet-5-6"}}' > "$work/config/disk-manager/config.json"
now="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
summary() { echo "{\"host\": \"x\", \"chip\": \"$1\", \"at\": \"$now\", \"free\": $2, \"total\": $3, \"ready\": {\"count\": 11, \"bytes\": $4}, \"check\": {\"count\": 7, \"bytes\": 1}}"; }
summary "M4 Max" 239000000000 994000000000 26700000000 > "$work/state/summary.json"
summary "M4" 118000000000 494000000000 8400000000 > "$work/state/hosts/studio.summary.json"

keep() { cwebp -quiet -q 88 -alpha_q 100 "$1" -o "../docs/images/$2.webp"; }

for language in en ko; do
  export DISK_MANAGER_LANGUAGE="$language"
  out="$work/$language"
  mkdir "$out"
  "$app/Contents/Library/LoginItems/Disk Manager Menu.app/Contents/MacOS/DiskManagerMenu" --snapshot "$out"
  "$app/Contents/MacOS/DiskManager" --snapshot "$out"
  for name in hero-light hero-dark opinion-light opinion-dark confirm-discard-light confirm-discard-dark; do keep "$out/$name.png" "$name.$language"; done
done
keep "$work/en/themes.png" themes
sips -z 256 256 -s format png build/AppIcon.icns --out ../docs/images/icon.png >/dev/null
du -sh ../docs/images
