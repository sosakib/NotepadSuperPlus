#!/bin/bash
# Installs the Debian package, opens a file with it on a virtual screen, checks that it
# arrived, takes a picture, and removes the package again.
set -euo pipefail
cd "$(dirname "$0")/../.."
out="$PWD/target/smoke"
mkdir -p "$out"
sudo=""
[ "$(id -u)" = 0 ] || sudo="sudo"

$sudo apt-get install -y -q ./dist/notepad-super-plus_*.deb
notepad-super-plus --version

NSP_DATA_DIR="$(mktemp -d)"
export NSP_DATA_DIR
echo '{"viewMode":"split"}' > "$NSP_DATA_DIR/session.json"
export OUT="$out"
xvfb-run -a -s "-screen 0 1280x800x24" bash -euo pipefail -c '
    notepad-super-plus packaging/demo.md & app=$!
    for _ in $(seq 100); do
        grep -qs demo.md "$NSP_DATA_DIR/session.json" && break
        kill -0 $app
        sleep 0.2
    done
    grep demo.md "$NSP_DATA_DIR/session.json"
    sleep 2
    import -window root "$OUT/linux.png"
    kill $app
    wait $app || true

    # Real glass, drawn with OpenGL whatever the machine is.
    echo "theme = \"liquid-glass\"" > "$NSP_DATA_DIR/config.toml"
    NSP_GLASS=on NSP_LOG=info notepad-super-plus packaging/demo.md 2> "$OUT/linux-glass-log.txt" & app=$!
    sleep 4
    import -window root "$OUT/linux-glass.png"
    kill -0 $app
    kill $app
    wait $app || true
'

for package in dist/*.AppImage; do
    [ -e "$package" ] && APPIMAGE_EXTRACT_AND_RUN=1 "$package" --version
done

$sudo apt-get remove -y -q notepad-super-plus
if [ -e /usr/bin/notepad-super-plus ]; then
    echo "it is still there"
    exit 1
fi
echo "The Linux package works."
