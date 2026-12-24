#!/bin/bash
# Installs from the disk image, opens a file the way the Finder does, checks that it
# arrived, takes a picture, and quits.
set -euo pipefail
cd "$(dirname "$0")/../.."
out="$PWD/target/smoke"
mkdir -p "$out"
app="$HOME/Applications/Notepad Super Plus.app"
data="$HOME/Library/Application Support/app.notepadsuperplus"

mount="$(mktemp -d)"
hdiutil attach -quiet -nobrowse -mountpoint "$mount" dist/notepad-super-plus-*.dmg
mkdir -p "$HOME/Applications"
cp -R "$mount/Notepad Super Plus.app" "$app"
hdiutil detach -quiet "$mount"
codesign --verify --strict "$app"
lipo -archs "$app/Contents/MacOS/notepad-super-plus"
plutil -lint "$app/Contents/Info.plist"

mkdir -p "$data"
echo '{"viewMode":"split"}' > "$data/session.json"

arrived() {
    for _ in $(seq 100); do
        grep -qs "$1" "$data/session.json" && return 0
        sleep 0.3
    done
    echo "$1 did not arrive"
    cat "$data/session.json" || true
    screencapture -x "$out/macos-failed.png" || true
    return 1
}

# Once while it isn't running, once while it is: macOS treats these differently.
open -a "$app" packaging/demo.md
arrived demo.md
sleep 3
screencapture -x "$out/macos.png" || true
open -a "$app" README.md
arrived README.md

osascript -e 'tell application id "app.notepadsuperplus" to quit' || true
for _ in $(seq 50); do
    pgrep -x notepad-super-plus > /dev/null || { echo "The Mac package works."; exit 0; }
    sleep 0.2
done
echo "it did not quit"
exit 1
