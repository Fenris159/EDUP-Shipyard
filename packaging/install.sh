#!/bin/sh
# Installs EDUP-Shipyard for this user: the program, its icon and an entry among the applications. "--remove" takes them away again and
# leaves the settings. Run it from the unpacked archive.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
id=io.github.fenris159.EDUP-Shipyard
bin=$HOME/.local/bin
data=${XDG_DATA_HOME:-$HOME/.local/share}
config=${XDG_CONFIG_HOME:-$HOME/.config}
refresh() {
    command -v update-desktop-database >/dev/null && update-desktop-database -q "$data/applications" || true
    command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -qtf "$data/icons/hicolor" 2>/dev/null || true
}
if [ "${1:-}" = --remove ]; then
    rm -f "$bin/edup-shipyard" "$data/applications/$id.desktop" "$data/applications/edup-shipyard-frontier.desktop" \
        "$data/metainfo/$id.metainfo.xml" "$data/icons/hicolor"/*/apps/"$id".* "$config/autostart/$id.desktop"
    rm -rf "$data/doc/edup-shipyard"
    refresh
    echo "EDUP-Shipyard is removed. Its settings are still in $config/edup-shipyard."
    exit
fi
[ -f "$here/usr/bin/edup-shipyard" ] || { echo "Run this from the unpacked archive: usr/bin/edup-shipyard is not beside it." >&2; exit 1; }
mkdir -p "$bin" "$data/applications"
# Beside it first: a running program cannot be written over.
cp "$here/usr/bin/edup-shipyard" "$bin/.edup-shipyard.new"
chmod 755 "$bin/.edup-shipyard.new"
mv "$bin/.edup-shipyard.new" "$bin/edup-shipyard"
(cd "$here/usr/share" && tar -cf - doc icons metainfo) | tar -xf - -C "$data"
sed -e "s|^TryExec=.*|TryExec=$bin/edup-shipyard|" -e "s|^Exec=.*|Exec=\"$bin/edup-shipyard\" %u|" \
    "$here/usr/share/applications/$id.desktop" >"$data/applications/$id.desktop"
refresh
echo "EDUP-Shipyard is installed. You find it among your applications."
