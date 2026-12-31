#!/bin/sh
# Install for the current user only. `./install.sh --remove` takes it out again.
# Quarantined files stay in ~/.local/share/agentsweep in both cases.
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
bin="$HOME/.local/bin"
share="${XDG_DATA_HOME:-$HOME/.local/share}"
desktop="$share/applications/agentsweep-desktop.desktop"
icon="$share/icons/hicolor/256x256/apps/agentsweep.png"
if [ "${1:-}" = --remove ]; then
    rm -f "$bin/agentsweep" "$bin/agentsweep-desktop" "$desktop" "$icon"
    echo "Removed."
    exit
fi
install -Dm755 "$here/agentsweep" "$bin/agentsweep"
install -Dm755 "$here/agentsweep-desktop" "$bin/agentsweep-desktop"
install -Dm644 "$here/agentsweep.png" "$icon"
mkdir -p "$(dirname "$desktop")"
sed "s|^Exec=.*|Exec=\"$bin/agentsweep-desktop\"|" "$here/agentsweep-desktop.desktop" > "$desktop"
echo "Installed in $bin. Run: agentsweep"
case ":$PATH:" in *":$bin:"*) ;; *) echo "Add $bin to your PATH." ;; esac
