#!/bin/sh
# Installs Notepad Super Plus for the current user, without root.
#   ./install.sh            install to ~/.local
#   ./install.sh --remove   remove it again (settings and notes stay)
set -eu
cd "$(dirname "$0")"
prefix="${PREFIX:-${HOME:?}/.local}"

# Only files that are part of this folder are ever touched.
find bin share -type f | while IFS= read -r file; do
    if [ "${1:-}" = "--remove" ]; then
        rm -f "${prefix:?}/${file:?}"
    else
        mkdir -p "$prefix/$(dirname "$file")"
        # Moved into place, because a program that is running can't be written to.
        cp "$file" "$prefix/$file.new"
        mv -f "$prefix/$file.new" "$prefix/$file"
    fi
done
# Each of these is only there on some systems, and the app works without them.
update-mime-database "$prefix/share/mime" 2>/dev/null || true
update-desktop-database "$prefix/share/applications" 2>/dev/null || true
gtk-update-icon-cache -q -t -f "$prefix/share/icons/hicolor" 2>/dev/null || true

if [ "${1:-}" = "--remove" ]; then
    echo "Notepad Super Plus was removed from $prefix."
else
    echo "Notepad Super Plus was installed to $prefix."
fi
