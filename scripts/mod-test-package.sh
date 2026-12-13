#!/usr/bin/env bash
# Builds the test mod package of stage 22 in the scratch folder: loose
# files in the game's folder layout, made from the player's own game files
# (see scripts/mod-test-package.py for what it changes). Never in the
# repository or a release.
#
#   scripts/mod-test-package.sh          # -> $S/mod-test/package
#   MODS=$S/mod-test/package scripts/run-test.sh   # the game with it
#
# Needs: wine (its own prefix under the scratch folder, menus off), the
# Windows build of codex-extract (built here), python3 3.9+.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
REAL_STEAM=${STEAM_ROOT:-$HOME/.local/share/Steam}
GAME="$REAL_STEAM/steamapps/common/ELDEN RING/Game"
[[ -f $GAME/eldenring.exe ]] || { echo "mod-test-package: no game in $GAME (STEAM_ROOT)" >&2; exit 2; }
OUT=$S/mod-test
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$S/target}
. "$ROOT/scripts/desktop-guard.sh"

cargo build -q --release --target x86_64-pc-windows-gnu -p codex-items --bin codex-extract
rm -rf "$OUT"
mkdir -p "$OUT/vanilla" "$OUT/package" "$S/wine/mod-test"
desktop_guard_start || exit 1
# The game folder is only read.
WINEPREFIX=$S/wine/mod-test/pfx WINEDEBUG=-all WINEDLLOVERRIDES="$WINE_NO_MENUS;mscoree,mshtml=" \
  wine "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/codex-extract.exe" "$GAME" "$OUT/vanilla" \
  /map/mapstudio/m60_42_36_00.msb.dcx /msg/engus/item_dlc02.msgbnd.dcx \
  /menu/low/01_common.sblytbnd.dcx /menu/low/01_common.tpf.dcx > "$OUT/extract.out" 2>&1 \
  || { cat "$OUT/extract.out"; exit 1; }
WINEPREFIX=$S/wine/mod-test/pfx wineserver -w 2> /dev/null || true
desktop_guard_check "codex-extract"
desktop_guard_end
# The icon ids the listed items use (a slot's built icon set, if any): the
# new picture goes to the place of one none of them uses.
USED=$OUT/used-icons.json
echo "[]" > "$USED"
for m in "$S"/slot-*/run-test/wayfarers_codex/icons/items.json "$S"/run-test/wayfarers_codex/icons/items.json; do
  [[ -f $m ]] && python3 -I -c 'import json,sys; json.dump(json.load(open(sys.argv[1]))["ids"], open(sys.argv[2], "w"))' "$m" "$USED" && break
done
python3 -I "$ROOT/scripts/mod-test-package.py" "$OUT/vanilla" "$OUT/package" "$USED"
rm -rf "$OUT/vanilla"
echo "package: $OUT/package"
