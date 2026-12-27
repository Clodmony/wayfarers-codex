#!/usr/bin/env bash
# The Windows installer's layout in the game, no person needed: install.exe
# from the Windows release zip installs into a Wine prefix of its own (in
# the scratch folder) whose Windows user name has a space and non-ASCII
# letters, so the mod lands in ...\Zoë Ångström\AppData\Local\WayfarersCodex;
# then the game is started through that folder's profile by the Linux me3
# (scripts/run-test.sh, PROFILE mode, test save given on me3's command
# line), as the DLL and data folder were placed. Checks that the map
# builds there, the self-test passes and the position shows.
#
#   scripts/windows-layout-test.sh [release.zip]   # default: newest Windows zip
#   WUSER="Test Player" scripts/windows-layout-test.sh   # another user name
#
# Prints PASS/FAIL lines; exit 1 if any failed.
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
. "$ROOT/scripts/slot.sh"
F=$S/windows-layout
ZIP=${1:-$(ls -t "$S"/dist-installers/wayfarers-codex-*-windows.zip 2> /dev/null | head -1)}
[[ -f $ZIP ]] || { echo "windows-layout-test: no Windows release zip (run INSTALLERS=1 scripts/package.sh)"; exit 1; }
[[ -z $(blocking_games) ]] || { echo "windows-layout-test: an Elden Ring is running; not starting"; exit 1; }
WUSER=${WUSER:-"Zoë Ångström"}
. "$ROOT/scripts/desktop-guard.sh"
export WINEPREFIX=$F/pfx WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml=;$WINE_NO_MENUS"
desktop_guard_start || exit 1
guard() { desktop_guard_check "$1" || { echo "FAIL  stopped by the desktop guard"; exit 3; }; }
[[ -d $WINEPREFIX ]] && wineserver -k 2> /dev/null
rm -rf "$F"
mkdir -p "$F"
python3 -I -c 'import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])' "$ZIP" "$F/zip"
failed=0
pass() {
  if [[ $1 == 1 ]]; then echo "PASS  $2"; else echo "FAIL  $2"; failed=1; fi
}

# 1. install.exe in the prefix (no Steam there: it says so and installs
#    the mod anyway).
USER=$WUSER wine "$F/zip/wayfarers-codex/install.exe" --no-pause > "$F/install.out" 2>&1
echo "install.exe exit $? (2 = something missing, here Steam and me3)" >> "$F/install.out"
DIR="$WINEPREFIX/drive_c/users/$WUSER/AppData/Local/WayfarersCodex"
wineserver -k 2> /dev/null
guard "install.exe"
pass "$([[ -f $DIR/wayfarers_codex.dll && -f $DIR/wayfarers-codex.me3 && -d $DIR/wayfarers_codex ]] && echo 1)" \
  "install.exe placed the mod in C:\\users\\$WUSER\\AppData\\Local\\WayfarersCodex"
dll_sum=$(sha256sum < "$DIR/wayfarers_codex.dll")

# 2. The game through that folder's profile, Linux me3.
PROFILE="$DIR/wayfarers-codex.me3" RUN="$DIR" STAGE_DLL=0 "$ROOT/scripts/run-test.sh" > "$F/run.out" 2>&1
guard "the game run"
pass "$(grep -q '^result: release checked' "$F/run.out" && echo 1)" "game run: $(grep '^result:' "$F/run.out")"
pass "$(grep -q 'first save the game opened was CodexTest.sl2 (me3 redirect)' "$DIR/save.out" && echo 1)" "game run: the test save, checked before any input"
pass "$(grep -q '^map overworld: ready' "$F/run.out" && grep -q 'building the overworld map from the game files' "$DIR/wayfarers_codex.log" \
  && [[ -f $DIR/wayfarers_codex/map/map.json && -f $DIR/wayfarers_codex/map-underground/map.json ]] && echo 1)" \
  "maps built into the data folder in the Windows user's folder"
pass "$(grep -q 'PASS  /api/items: ready' "$F/run.out" && [[ -f $DIR/wayfarers_codex/items.json ]] && echo 1)" \
  "item list built: $(grep -o '/api/items: [^,]*, [0-9]* entries' "$F/run.out" | head -1)"
pass "$(grep -q 'PASS  Church of Elleh block' "$F/run.out" && echo 1)" "item list: the Church of Elleh block matches"
pass "$(grep -q '^position: tracking overworld' "$F/run.out" && echo 1)" "position shows: $(grep '^position:' "$F/run.out" | cut -c1-60)"
pass "$(grep -q '^  PASS  the game.s real version' "$F/run.out" && ! grep -q '^  FAIL' "$F/run.out" && echo 1)" "the release checks, the test flags beside the DLL ignored"
pass "$(grep -q "running on Wine/Proton from .*\\\\users\\\\$WUSER\\\\AppData\\\\Local\\\\WayfarersCodex" "$DIR/wayfarers_codex.log" && echo 1)" \
  "the DLL read its folder name right ($WUSER)"
pass "$(grep -q 'PASS  no save file other than' "$F/run.out" && echo 1)" "only the test save written"
pass "$([[ $(sha256sum < "$DIR/wayfarers_codex.dll") == "$dll_sum" ]] && cmp -s "$DIR/wayfarers_codex.dll" "$F/zip/wayfarers-codex/wayfarers_codex.dll" && echo 1)" \
  "the DLL that ran is the one from the Windows zip"

# 3. Uninstall with install.exe: the mod and the map go, the data stays.
USER=$WUSER wine "$F/zip/wayfarers-codex/install.exe" --no-pause --uninstall > "$F/uninstall.out" 2>&1
wineserver -k 2> /dev/null
guard "install.exe --uninstall"
desktop_guard_end
pass 1 "desktop guard: no menu entry, icon or file type outside the prefix"
pass "$([[ ! -e $DIR/wayfarers_codex.dll && ! -e $DIR/wayfarers_codex/map \
  && ! -e $DIR/wayfarers_codex/map-underground && ! -e $DIR/wayfarers_codex/map-dlc \
  && ! -e $DIR/wayfarers_codex/paths && ! -e $DIR/wayfarers_codex/items.json && ! -e $DIR/wayfarers_codex/icons \
  && ! -e $DIR/wayfarers_codex/places.json && ! -e $DIR/wayfarers_codex/symbols ]] && echo 1)" \
  "uninstall: DLL, maps, walking paths, item list, icons, places and map symbols removed"
echo "outputs: $F (install.out, run.out, uninstall.out)"
exit $failed
