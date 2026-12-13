#!/usr/bin/env bash
# Runs one test command in a free game slot, so several scripted games (and
# page tests, verify runs) can run at the same time.
#
#   scripts/game-slot.sh scripts/run-test.sh
#   scripts/game-slot.sh env TOUR=1 scripts/run-test.sh
#   CODEX_SLOTS=3 scripts/game-slot.sh scripts/verify.sh
#
# Waits for one of CODEX_SLOTS slots (default 2: each game takes 2.5-5 GB of
# memory), sets CODEX_SLOT for the command and keeps the slot until it ends.
# What a slot changes is in scripts/slot.sh and docs/test-slots.md.
#
# Locks: holds the old single lock ($S/game.lock) shared, so a run under
# `flock -o game.lock` (exclusive) waits for every slot and the slots wait
# for it; then the slot's lock. Both are held by flock processes that live
# as long as the command (scripts/lock-watch.sh judges a lock by the
# process that took it), and -o keeps the command and what it starts from
# inheriting them.
#
# Test save: slot runs copy the test save from a snapshot in $S/test-save,
# never from the player's save folder while other slots watch it. The
# snapshot is made once, while no slot runs (exclusive lock); delete
# $S/test-save to take a new one.
set -euo pipefail
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
N=${CODEX_SLOTS:-2}
TEST_SAVE=CodexTest.sl2
BUSY=211
[[ $# -gt 0 ]] || { echo "usage: scripts/game-slot.sh <command> [args...]" >&2; exit 2; }
[[ $N =~ ^[1-9]$ ]] || { echo "game-slot: CODEX_SLOTS must be 1 to 9" >&2; exit 2; }
[[ -z ${CODEX_SLOT:-} ]] || { echo "game-slot: already in slot $CODEX_SLOT" >&2; exit 2; }
mkdir -p "$S"

if [[ ! -f $S/test-save/$TEST_SAVE ]]; then
  SAVES="${STEAM_ROOT:-$HOME/.local/share/Steam}/steamapps/compatdata/1245620/pfx/drive_c/users/steamuser/AppData/Roaming/EldenRing"
  flock -x -o "$S/game.lock" bash -c '
    set -euo pipefail
    found=("$1"/*/"$2")
    [[ ${#found[@]} == 1 && -f ${found[0]} ]] || { echo "game-slot: expected the test save $2 in exactly one save folder under $1" >&2; exit 1; }
    mkdir -p "$3"
    cp "${found[0]}" "$3/$2.partial"
    mv "$3/$2.partial" "$3/$2"
    echo "game-slot: test save snapshot taken" >&2' _ "$SAVES" "$TEST_SAVE" "$S/test-save"
fi

while :; do
  for ((i = 0; i < N; i++)); do
    rc=0
    flock -s -o "$S/game.lock" \
      flock -n -E $BUSY -o "$S/game-slot-$i.lock" \
      env CODEX_SLOT=$i bash -c 'echo "game-slot: slot $CODEX_SLOT" >&2; exec "$@"' _ "$@" || rc=$?
    [[ $rc == "$BUSY" ]] && continue
    exit $rc
  done
  sleep 5
done
