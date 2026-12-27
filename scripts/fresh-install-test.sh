#!/usr/bin/env bash
# Fresh install in the game, no person needed: install the release zip into
# a clean test folder, start the game through the installed profile, and
# check that the map builds and the position shows with no manual steps.
#
#   MANUAL=1 scripts/fresh-install-test.sh [release.zip]   # default: newest in dist/
#       as players do it: the zip is only unpacked and its profile opened.
#       WINDOWS=1 goes the Windows way (run-test.sh WIN_ME3=1 WIN_MANUAL=1:
#       me3's Windows programs under Proton), else as below.
#   scripts/fresh-install-test.sh [installer test's zip]   # default: newest
#       -linux.zip in dist-installers/ (INSTALLERS=1 scripts/package.sh)
#
# install.sh runs with --dir <test folder>, so it writes only there; it reads
# the real Steam folder (read only) to find the game and the Proton choice.
# me3 is the portable one in $S/me3 (not installed on this PC), offered to
# install.sh through a small wrapper on PATH. The game is started by
# scripts/run-test.sh with the installed profile, the installed DLL and the
# test save (given on me3's command line, checked before any input). The
# installed DLL is the release's, without test code: the test flags put next
# to it must do nothing (run-test.sh RELEASE_DLL=1). Prints PASS/FAIL lines; exit 1 if any failed.
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
. "$ROOT/scripts/slot.sh"
F=$S/fresh-install
MANUAL=${MANUAL:-0}
if [[ $MANUAL == 1 ]]; then
  ZIP=${1:-$(ls -t "$S"/dist/wayfarers-codex-*[0-9].zip 2> /dev/null | head -1)}
else
  ZIP=${1:-$(ls -t "$S"/dist-installers/wayfarers-codex-*-linux.zip 2> /dev/null | head -1)}
fi
[[ -f $ZIP ]] || { echo "fresh-install-test: no release zip (run scripts/package.sh)"; exit 1; }
[[ -z $(blocking_games) ]] || { echo "fresh-install-test: an Elden Ring is running; not starting"; exit 1; }

rm -rf "$F"
mkdir -p "$F/bin"
unzip -q "$ZIP" -d "$F/zip"
DIR=$F/installed
printf '#!/bin/sh\nexec "%s/me3/bin/me3" "$@"\n' "$S" > "$F/bin/me3"
chmod 755 "$F/bin/me3"
failed=0
pass() {
  if [[ $1 == 1 ]]; then echo "PASS  $2"; else echo "FAIL  $2"; failed=1; fi
}

if [[ $MANUAL == 1 && ${WINDOWS:-0} == 1 ]]; then
  WIN_ME3=1 WIN_MANUAL=1 WIN_ZIP="$ZIP" "$ROOT/scripts/run-test.sh" > "$F/run.out" 2>&1
  rc=$?
  pass "$([[ $rc == 0 ]] && grep -q '^result: release checked' "$F/run.out" && echo 1)" "game run: $(grep '^result:' "$F/run.out" || tail -1 "$F/run.out")"
  for what in "me3's installer registered .me3 files" "the data folder was made beside the DLL" "nothing of the mod's in the game folder" \
    "Windows me3 loaded the profile's DLL" "live position: tracking" "map: ready"; do
    pass "$(grep -qF "PASS  $what" "$F/run.out" && echo 1)" "unpacked, no installer: $what"
  done
  pass "$(! grep -q 'FAIL' "$F/run.out" && echo 1)" "no FAIL line in the run"
  echo "outputs: $F (run.out)"
  exit $failed
fi

if [[ $MANUAL == 1 ]]; then
  # 1. Unpack, and nothing else.
  DIR=$F/zip/wayfarers-codex
  pass "$([[ -f $DIR/wayfarers_codex.dll && -f $DIR/wayfarers-codex.me3 && ! -e $DIR/wayfarers_codex ]] && echo 1)" \
    "unpacked: DLL and profile, no data folder yet"
  dll_sum=$(sha256sum < "$DIR/wayfarers_codex.dll")
else

# 1. Install.
PATH="$F/bin:$PATH" bash "$F/zip/wayfarers-codex/install.sh" --dir "$DIR" > "$F/install.out" 2>&1
rc=$?
pass "$([[ $rc == 0 ]] && grep -q '^Ready\.' "$F/install.out" && echo 1)" "install.sh: exit $rc, Ready"
for what in "Elden Ring:" "Game version" "me3 0.13.0" "Proton for Elden Ring"; do
  pass "$(grep -q "OK       $what" "$F/install.out" && echo 1)" "install.sh: OK $what"
done
pass "$([[ -f $DIR/wayfarers_codex.dll && -f $DIR/wayfarers-codex.me3 && -d $DIR/wayfarers_codex && ! -e $DIR/wayfarers_codex/map ]] && echo 1)" \
  "installed: DLL, profile, empty data folder (no map yet)"
dll_sum=$(sha256sum < "$DIR/wayfarers_codex.dll")
pass "$(grep -q 'install.sh --steam once' "$F/install.out" && [[ -x $DIR/steam-launch.sh && ! -e $DIR/me3-win ]] && echo 1)" \
  "without --steam: steam-launch.sh installed, no me3 programs, the hint printed"

# 1b. --steam with me3's release archive from disk (no download in tests):
# me3's Windows programs beside the mod, the Launch Options line, and
# steam-launch.sh swapping the game's program in a command like Steam's.
ME3_ARCHIVE=$S/dl/me3-linux-amd64.tar.gz
if [[ -f $ME3_ARCHIVE ]]; then
  CODEX_ME3_ARCHIVE=$ME3_ARCHIVE PATH="$F/bin:$PATH" bash "$DIR/install.sh" --steam --dir "$DIR" > "$F/install-steam.out" 2>&1
  rc=$?
  pass "$([[ $rc == 0 && -f $DIR/me3-win/me3.exe && -f $DIR/me3-win/me3-launcher.exe && -f $DIR/me3-win/me3_mod_host.dll ]] \
    && grep -q "OK       me3 0.13.0's Windows programs" "$F/install-steam.out" && echo 1)" "--steam: me3's Windows programs installed (exit $rc)"
  pass "$(grep -qF "\"$DIR/steam-launch.sh\" %command%" "$F/install-steam.out" && echo 1)" "--steam: the Launch Options line printed"
  swapped=$("$DIR/steam-launch.sh" printf '%s\n' /steam/reaper SteamLaunch AppId=1245620 -- proton waitforexitandrun "/g/ELDEN RING/Game/start_protected_game.exe")
  pass "$(printf '%s\n' "$swapped" | grep -qx "$DIR/me3-win/me3.exe" && printf '%s\n' "$swapped" | grep -qx 'Z:\\g\\ELDEN RING\\Game\\eldenring.exe' \
    && ! printf '%s\n' "$swapped" | grep -q start_protected_game && echo 1)" "steam-launch.sh: Steam's game program swapped for me3.exe with the profile"
  bad=$F/bad-me3.tar.gz; printf 'not an archive' | gzip > "$bad"
  CODEX_ME3_ARCHIVE=$bad PATH="$F/bin:$PATH" bash "$DIR/install.sh" --steam --dir "$DIR" > "$F/install-steam-bad.out" 2>&1
  pass "$([[ $? == 2 && -f $DIR/me3-win/me3.exe ]] && grep -q 'does not match the checksum' "$F/install-steam-bad.out" && echo 1)" \
    "--steam: an archive with the wrong checksum is refused, the installed programs stay"
else
  pass 0 "--steam: me3's release archive not found at $ME3_ARCHIVE"
fi
fi

# 2. Start the game through the profile.
PROFILE="$DIR/wayfarers-codex.me3" RUN="$DIR" STAGE_DLL=0 "$ROOT/scripts/run-test.sh" > "$F/run.out" 2>&1
pass "$(grep -q '^result: release checked' "$F/run.out" && echo 1)" "game run: $(grep '^result:' "$F/run.out")"
pass "$(grep -qF 'savefile: Some("CodexTest.sl2")' <(sed 's/\x1b\[[0-9;]*m//g' "$DIR/launch.out") \
  && grep -q 'first save the game opened was CodexTest.sl2 (me3 redirect)' "$DIR/save.out" && echo 1)" "game run: the test save, checked before any input"
pass "$(grep -q '^map overworld: ready' "$F/run.out" && grep -q '^map underground: ready' "$F/run.out" \
  && grep -Eq '^map dlc: (ready|absent)' "$F/run.out" \
  && grep -q 'building the overworld map from the game files' "$DIR/wayfarers_codex.log" && echo 1)" \
  "maps built on the first start: $(grep '^map ' "$F/run.out" | cut -d' ' -f2-3 | tr '\n' ' ')"
pass "$(grep -q 'PASS  /api/items: ready' "$F/run.out" && [[ -f $DIR/wayfarers_codex/items.json ]] && echo 1)" \
  "item list built: $(grep -o '/api/items: [^,]*, [0-9]* entries' "$F/run.out" | head -1)"
pass "$(grep -q 'PASS  Church of Elleh block' "$F/run.out" && echo 1)" "item list: the Church of Elleh block matches"
pass "$(grep -q '^position: tracking overworld' "$F/run.out" && echo 1)" "position shows: $(grep '^position:' "$F/run.out" | cut -c1-80)"
pass "$(grep -q '^  PASS  the game.s real version' "$F/run.out" && ! grep -q '^  FAIL' "$F/run.out" && echo 1)" "the release checks, the test flags beside the DLL ignored"
pass "$(grep -q 'PASS  no save file other than' "$F/run.out" && echo 1)" "only the test save written"
pass "$([[ $(sha256sum < "$DIR/wayfarers_codex.dll") == "$dll_sum" ]] && echo 1)" "the DLL that ran is the installed one from the zip"
pass "$(grep -qF "ModFile(\"$DIR/wayfarers_codex.dll\")" <(sed 's/\x1b\[[0-9;]*m//g' "$DIR/launch.out") && echo 1)" \
  "me3 loaded the installed DLL"

if [[ $MANUAL == 1 ]]; then
  pass "$([[ -d $DIR/wayfarers_codex/map ]] && echo 1)" "the mod made its data folder beside the DLL"
  pass "$([[ ! -e "${STEAM_ROOT:-$HOME/.local/share/Steam}/steamapps/common/ELDEN RING/Game/wayfarers_codex" ]] && echo 1)" \
    "nothing of the mod's in the game folder"
  echo "outputs: $F (run.out)"
  exit $failed
fi

# 3. Uninstall again: the mod goes, the data folder's own files stay.
bash "$DIR/install.sh" --uninstall --dir "$DIR" > "$F/uninstall.out" 2>&1
pass "$([[ ! -e $DIR/wayfarers_codex.dll && ! -e $DIR/wayfarers_codex/map \
  && ! -e $DIR/wayfarers_codex/map-underground && ! -e $DIR/wayfarers_codex/map-dlc \
  && ! -e $DIR/wayfarers_codex/paths && ! -e $DIR/wayfarers_codex/items.json && ! -e $DIR/wayfarers_codex/icons \
  && ! -e $DIR/wayfarers_codex/places.json && ! -e $DIR/wayfarers_codex/symbols \
  && ! -e $DIR/steam-launch.sh && ! -e $DIR/me3-win ]] && echo 1)" \
  "uninstall: DLL, maps, walking paths, item list, icons, places, map symbols and the Steam launch removed"
echo "outputs: $F (install.out, run.out, uninstall.out)"
exit $failed
