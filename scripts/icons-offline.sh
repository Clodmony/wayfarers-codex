#!/usr/bin/env bash
# Builds the item icons and the place symbols from the game's files on disk
# and a mod's package folders, without a game run (Wine, its own prefix in
# the scratch folder, menus off). The game and mod folders are only read.
#
#   scripts/icons-offline.sh <data folder> [mod folder]...
#
# The data folder (a scratch copy, never the real one) must hold an
# `items.json` (and a `places.json` for the symbols); `icons/` and
# `symbols/` are written into it. Prints where the pictures came from (see
# crates/codex-items/src/bin/codex-icons-build.rs) and ends with a line
# `icons: ...` per run. Needs: wine and the Windows target.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
REAL_STEAM=${STEAM_ROOT:-$HOME/.local/share/Steam}
GAME="$REAL_STEAM/steamapps/common/ELDEN RING/Game"
[[ $# -ge 1 ]] || { echo "usage: scripts/icons-offline.sh <data folder> [mod folder]..." >&2; exit 2; }
DATA=$1
shift
[[ -f $GAME/eldenring.exe ]] || { echo "icons-offline: no game in $GAME (STEAM_ROOT)" >&2; exit 2; }
[[ -f $DATA/items.json ]] || { echo "icons-offline: no items.json in $DATA" >&2; exit 2; }
case $(realpath "$DATA") in
  "$(realpath -m "${XDG_DATA_HOME:-$HOME/.local/share}/wayfarers-codex")"*) echo "icons-offline: not into the real data folder" >&2; exit 2 ;;
esac
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$S/target}
export PATH="$HOME/.cargo/bin:$PATH"
. "$ROOT/scripts/desktop-guard.sh"

cargo build -q --release --target x86_64-pc-windows-gnu -p codex-items --bin codex-icons-build
mkdir -p "$S/wine/icons-offline"
desktop_guard_start || exit 1
rc=0
WINEPREFIX=$S/wine/icons-offline/pfx WINEDEBUG=-all WINEDLLOVERRIDES="$WINE_NO_MENUS;mscoree,mshtml=" \
  wine "$CARGO_TARGET_DIR/x86_64-pc-windows-gnu/release/codex-icons-build.exe" "$GAME" "$DATA" "$@" || rc=$?
WINEPREFIX=$S/wine/icons-offline/pfx wineserver -w 2> /dev/null || true
desktop_guard_check "codex-icons-build" || exit 3
desktop_guard_end
exit $rc
