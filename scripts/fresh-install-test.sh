#!/usr/bin/env bash
# Fresh unpack in the game, no person needed: unpack the release zip as
# players do, start the game through the unpacked profile, and check that
# the map builds and the position shows with no manual steps.
#
#   scripts/fresh-install-test.sh [release.zip]   # default: newest in dist/
#   WINDOWS=1 scripts/fresh-install-test.sh       # the Windows way (run-test.sh
#       WIN_ME3=1: me3's Windows programs under Proton)
#
# me3 is the portable one in $S/me3 (not installed on this PC), put on PATH
# through a small wrapper. The game is started by scripts/run-test.sh with
# the unpacked profile, the unpacked DLL and the test save (given on me3's
# command line, checked before any input). The unpacked DLL is the
# release's, without test code: the test flags put next to it must do
# nothing (run-test.sh RELEASE_DLL=1). Prints PASS/FAIL lines; exit 1 if any failed.
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
. "$ROOT/scripts/slot.sh"
F=$S/fresh-install
ZIP=${1:-$(ls -t "$S"/dist/wayfarers-codex-*[0-9].zip 2> /dev/null | head -1)}
[[ -f $ZIP ]] || { echo "fresh-install-test: no release zip (run scripts/package.sh)"; exit 1; }
[[ -z $(blocking_games) ]] || { echo "fresh-install-test: an Elden Ring is running; not starting"; exit 1; }

rm -rf "$F"
mkdir -p "$F/bin"
unzip -q "$ZIP" -d "$F/zip"
printf '#!/bin/sh\nexec "%s/me3/bin/me3" "$@"\n' "$S" > "$F/bin/me3"
chmod 755 "$F/bin/me3"
failed=0
pass() {
  if [[ $1 == 1 ]]; then echo "PASS  $2"; else echo "FAIL  $2"; failed=1; fi
}

if [[ ${WINDOWS:-0} == 1 ]]; then
  WIN_ME3=1 WIN_ZIP="$ZIP" "$ROOT/scripts/run-test.sh" > "$F/run.out" 2>&1
  rc=$?
  pass "$([[ $rc == 0 ]] && grep -q '^result: release checked' "$F/run.out" && echo 1)" "game run: $(grep '^result:' "$F/run.out" || tail -1 "$F/run.out")"
  for what in "me3's installer registered .me3 files" "the data folder was made beside the DLL" "nothing of the mod's in the game folder" \
    "Windows me3 loaded the profile's DLL" "live position: tracking" "map: ready"; do
    pass "$(grep -qF "PASS  $what" "$F/run.out" && echo 1)" "unpacked: $what"
  done
  pass "$(! grep -q 'FAIL' "$F/run.out" && echo 1)" "no FAIL line in the run"
  echo "outputs: $F (run.out)"
  exit $failed
fi

# 1. Unpack, and nothing else.
DIR=$F/zip/wayfarers-codex
pass "$([[ -f $DIR/wayfarers_codex.dll && -f $DIR/wayfarers-codex.me3 && ! -e $DIR/wayfarers_codex ]] && echo 1)" \
  "unpacked: DLL and profile, no data folder yet"
dll_sum=$(sha256sum < "$DIR/wayfarers_codex.dll")

# 2. Start the game through the profile. (The mark lets run-test.sh use, and
# clean, the folder unpacked here: scripts/run-folder.sh.)
: > "$DIR/.codex-test-run"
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
pass "$([[ $(sha256sum < "$DIR/wayfarers_codex.dll") == "$dll_sum" ]] && echo 1)" "the DLL that ran is the unpacked one from the zip"
pass "$(grep -qF "ModFile(\"$DIR/wayfarers_codex.dll\")" <(sed 's/\x1b\[[0-9;]*m//g' "$DIR/launch.out") && echo 1)" \
  "me3 loaded the unpacked DLL"

pass "$([[ -d $DIR/wayfarers_codex/map ]] && echo 1)" "the mod made its data folder beside the DLL"
pass "$([[ ! -e "${STEAM_ROOT:-$HOME/.local/share/Steam}/steamapps/common/ELDEN RING/Game/wayfarers_codex" ]] && echo 1)" \
  "nothing of the mod's in the game folder"
echo "outputs: $F (run.out)"
exit $failed
