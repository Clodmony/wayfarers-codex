#!/usr/bin/env bash
# Is the player's own Elden Ring running? For scripts outside the harness
# that wait for the player (never match processes by their prefix or
# compatdata path: a test game carries the player's too, see scripts/slot.sh).
#
#   scripts/owner-game.sh && echo "the player is playing"
#
# Exit 0 and one "<pid> <name>" line per process if it is, exit 1 if not.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
unset CODEX_SLOT CODEX_BESIDE_OWNER  # only the functions, no slot set-up
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
. "$ROOT/scripts/slot.sh"
found=1
for p in $(owner_games); do
  echo "$p $(cat "$CODEX_PROC/$p/comm" 2> /dev/null || true)"
  found=0
done
exit $found
