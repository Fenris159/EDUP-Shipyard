#!/bin/bash
# Starts an installed EDUP-Shipyard on a screen nobody sees, with a made-up game in HOME, and has the "game" change ships.
# packaging/smoke.sh OUT COMMAND... The picture of the window and what the program said go to OUT. Needs Xvfb, dbus-daemon, xdotool and
# ImageMagick. HOME has to be an empty folder made for this.
set -euo pipefail
out=$(mkdir -p "$1" && realpath "$1")
shift
steam=$HOME/.local/share/Steam
[ ! -e "$steam" ] || { echo "There is a Steam folder in $HOME: this has to run in an empty one." >&2; exit 1; }
user=$steam/steamapps/compatdata/359320/pfx/drive_c/users/steamuser
data=$user/AppData/Local/edup-next
journals="$user/Saved Games/Frontier Developments/Elite Dangerous"
game="$steam/steamapps/common/Elite Dangerous/Products/elite-dangerous-odyssey-64"
export SHIPYARD_CONFIG=$HOME/Games/shipyard-config
mkdir -p "$data/hud-presets" "$journals" "$game" "$SHIPYARD_CONFIG"
touch "$game/EliteDangerous64.exe"
theme() { printf '{"version": 2, "theme": true, "params": {"sf_cockpit_hud": {"overridden": true, "h": %s, "s": 1, "v": 1, "a": 1}}}' "$2" >"$data/hud-presets/$1.json"; }
theme Dawn 30
theme Dusk 240
entry() {
    printf '{"vehicle": {"Ship": {"id": %s, "model": "%s"}}, "ship": {"fid": "F1", "id": %s, "model": "%s", "name": "%s", "ident": "", "source": "Journal"}, "slots": {"primary": {"Theme": "%s"}, "combat": "Same", "analysis": "Same"}, "removed": false}' "$1" "$2" "$1" "$2" "$3" "$4"
}
printf '{"F1": [%s, %s]}' "$(entry 7 python_nx "First Light" Dawn)" "$(entry 9 cutter "Evening Star" Dusk)" >"$SHIPYARD_CONFIG/fleet.json"
journal="$journals/Journal.3312-01-01T100000.01.log"
line() { printf '{"timestamp":"3312-01-01T10:00:00Z",%s}\n' "$1" >>"$journal"; }
line '"event":"Fileheader","part":1,"language":"English/UK","Odyssey":true'
line '"event":"Commander","FID":"F1","Name":"Example"'
line '"event":"LoadGame","FID":"F1","Commander":"Example","Ship":"Python_NX","ShipID":7,"ShipName":"First Light","ShipIdent":""'

export DISPLAY=:87
Xvfb "$DISPLAY" -screen 0 1280x800x24 -nolisten tcp >"$out/screen.txt" 2>&1 &
screen=$!
BUS=
stop() {
    local p
    for p in $(jobs -p) $BUS; do kill "$p" 2>/dev/null || true; done
    wait 2>/dev/null || true
}
trap stop EXIT
eval "$(dbus-daemon --session --fork --print-address=1 --print-pid=1 | { read -r address; read -r pid; echo "export DBUS_SESSION_BUS_ADDRESS='$address' BUS=$pid"; })"
wait_for() {
    local what=$1 i
    shift
    for ((i = 0; i < 300; i++)); do
        if "$@" >/dev/null 2>&1; then return; fi
        kill -0 "$screen" 2>/dev/null || { echo "The screen ended:" >&2; cat "$out/screen.txt" >&2; exit 1; }
        sleep 0.1
    done
    echo "Not seen in 30 seconds: $what. The program said:" >&2
    cat "$out/program.txt" >&2
    exit 1
}
loaded() { grep -q "\"name\": *\"$1\"" "$data/hud-custom.json"; }

wait_for "the screen" xdotool getdisplaygeometry
"$@" >"$out/program.txt" 2>&1 &
wait_for "the window" xdotool search --onlyvisible --name '^EDUP-Shipyard$'
line '"event":"ShipyardSwap","ShipType":"cutter","ShipID":9,"StoreOldShip":"python_nx","StoreShipID":7'
wait_for "the second ship's theme" loaded Dusk
line '"event":"ShipyardSwap","ShipType":"python_nx","ShipID":7,"StoreOldShip":"cutter","StoreShipID":9'
wait_for "the first ship's theme" loaded Dawn
sleep 1
import -window root "$out/window.png"
# A second start only shows the first one's window.
timeout 20 "$@" >>"$out/program.txt" 2>&1
[ "$(xdotool search --onlyvisible --name '^EDUP-Shipyard$' | wc -l)" = 1 ] || { echo "Two windows after a second start." >&2; exit 1; }
echo "Started, and changed the theme with the ship."
