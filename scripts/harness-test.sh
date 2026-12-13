#!/usr/bin/env bash
# The test harness's two decisions about the player's own game, on made-up
# process lists and save folders (no game, nothing of the player's read):
#   - whose Elden Ring is running (scripts/slot.sh);
#   - which changes in the real save folder fail a run (scripts/save-gate.py).
# Prints PASS/FAIL lines; exit 1 if any failed. Part of scripts/verify.sh.
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
mkdir -p "$S"
T=$(mktemp -d "$S/harness-test.XXXXXX")
trap 'rm -rf "$T"' EXIT
failed=0
eq() {  # <got> <want> <what>
  if [[ $1 == "$2" ]]; then echo "PASS  $3"; else echo "FAIL  $3: got '$1', want '$2'"; failed=1; fi
}

# --- whose game ------------------------------------------------------------
# The owner's prefix path, in every game's environment: it tells nothing.
COMPAT=STEAM_COMPAT_DATA_PATH=/steam/steamapps/compatdata/1245620
proc() {  # <pid> <comm> <command line> [VAR=value...]
  local d=$T/proc/$1
  mkdir -p "$d"
  echo "$2" > "$d/comm"
  printf '%s\0' $3 > "$d/cmdline"
  shift 3
  printf '%s\0' "$@" > "$d/environ"
}
REAPER='/steam/ubuntu12_32/reaper SteamLaunch AppId=1245620 -- proton waitforexitandrun eldenring.exe'
in_slot() {  # <CODEX_SLOT or -> <beside> <function>: slot.sh's function, in that slot
  local slot=()
  [[ $1 == - ]] || slot=("CODEX_SLOT=$1")
  env -u CODEX_SLOT -u CODEX_SLOT_DIR -u CODEX_SLOT_SHARED -u CODEX_TEST_GAME -u MAP_DIR \
    "${slot[@]}" CODEX_PROC="$T/proc" CODEX_BESIDE_OWNER="$2" \
    bash -c 'S=$1; . "$2/scripts/slot.sh"; "$3"' _ "$T/scratch" "$ROOT" "$3"
}
ask() { in_slot "$@" | sort -n | tr '\n' ' ' | sed 's/ $//'; }  # its pids, in one line
yes() { if in_slot "$1" 0 own_game; then echo yes; else echo no; fi; }

proc 10 eldenring.exe 'eldenring.exe' "$COMPAT" CODEX_TEST_GAME=1 CODEX_SLOT=0
proc 11 eldenring.exe 'eldenring.exe' "$COMPAT" CODEX_TEST_GAME=1 CODEX_SLOT=1
proc 12 eldenring.exe 'eldenring.exe' "$COMPAT" CODEX_TEST_GAME=1
proc 13 bash 'bash SteamLaunch AppId=1245620' "$COMPAT"
eq "$(ask - 0 owner_games)" "" "test games with the player's compatdata path are not the player's"
eq "$(ask 0 0 blocking_games)" "10 12" "a slot run waits for its slot's game and a run outside the slots"
eq "$(ask 0 1 blocking_games)" "10 12" "the same beside the player's game"
eq "$(ask - 0 blocking_games)" "10 11 12" "a run outside the slots waits for every game"
eq "$(yes 1)" yes "own_game: this slot's game"
eq "$(yes 2)" no "own_game: none in this slot"

proc 20 reaper "$REAPER" HOME=/home/x
eq "$(ask - 0 owner_games)" "20" "Steam's launch of Elden Ring is the player's, before the game is up"
eq "$(ask 0 0 blocking_games)" "10 12 20" "and it blocks a run"
eq "$(ask 0 1 blocking_games)" "10 12" "unless the run may go beside it"
proc 21 eldenring.exe 'eldenring.exe' "$COMPAT" "WINEPREFIX=/steam/steamapps/compatdata/1245620/pfx"
proc 22 eldenring.exe 'eldenring.exe' HOME=/home/x
eq "$(ask - 0 owner_games)" "20 21 22" "a game without the harness's mark is the player's (from Steam or me3)"
eq "$(ask 3 0 blocking_games)" "12 20 21 22" "it blocks a slot run"
eq "$(ask 3 1 blocking_games)" "12" "not one beside it"
rm -rf "$T/proc/21" "$T/proc/22"
proc 20 reaper '/steam/ubuntu12_32/reaper SteamLaunch AppId=12456200 -- other' HOME=/home/x
proc 23 reaper "$REAPER" CODEX_TEST_GAME=1
eq "$(ask - 0 owner_games)" "" "another game's reaper, and one a test started, are not"

# --- the real save folder --------------------------------------------------
gate() { python3 -I "$ROOT/scripts/save-gate.py" "$@"; }
printf '0.0 watching\n1.0 open ER0000.sl2\n2.0 modify ER0000.sl2\n2.1 close_write ER0000.sl2.bak\n2.2 modify steam_autocloud.vdf\n3.0 open CodexTest.sl2\n' > "$T/owner.watch"
eq "$(gate events "$T/owner.watch" 1 | tr '\n' ' ')" "" "beside the player's game, its saves and its reads do not stop a run"
eq "$(gate events "$T/owner.watch" 0 | tr '\n' ' ')" "ER0000.sl2 ER0000.sl2.bak CodexTest.sl2 " "without it, any use of a save file does"
for f in ER0000.codextest ER0000.codextest.bak ER0000.co2 ER0000.co2.bak CodexTest.sl2 CodexTest.sl2.bak ER0001.sl2; do
  printf '0.0 watching\n1.0 modify ER0000.sl2\n2.0 create %s\n' "$f" > "$T/w"
  eq "$(gate events "$T/w" 1 | tr '\n' ' ')" "$f " "beside it, a write of $f still stops the run"
done

verdict() { gate listing "$T/before" "$T/after" "$@" | tail -1 | cut -c1-4; }
base() { printf 'ER0000.sl2 100 1.0\nER0000.sl2.bak 100 1.0\nsteam_autocloud.vdf 10 1.0\nCodexTest.sl2 100 1.0\n' > "$T/before"; cp "$T/before" "$T/after"; }
base
eq "$(verdict 0)" PASS "nothing changed"
sed -i 's/^\(ER0000.sl2\|ER0000.sl2.bak\|steam_autocloud.vdf\) \([0-9]*\) 1.0$/\1 \2 2.0/' "$T/after"
eq "$(verdict 1)" PASS "beside the player's game: its three files changed"
eq "$(verdict 0)" FAIL "the same without it"
base; grep -v '^ER0000.sl2.bak ' "$T/before" > "$T/b"; cp "$T/b" "$T/before"
eq "$(verdict 1)" PASS "beside it: its backup appears"
for f in ER0000.codextest ER0000.co2 other.txt; do
  base; echo "$f 100 2.0" >> "$T/after"
  eq "$(verdict 1)" FAIL "beside it: $f appears"
done
base; sed -i 's/^CodexTest.sl2 100 1.0$/CodexTest.sl2 100 2.0/' "$T/after"
eq "$(verdict 1)" FAIL "beside it: the test save changed"
eq "$(verdict 0 CodexTest.sl2)" PASS "a run in the player's prefix writes the test save"
base; sed -i '/^CodexTest.sl2 /d' "$T/after"
eq "$(verdict 1)" FAIL "the test save removed"
base; sed -i '/^ER0000.sl2 /d' "$T/after"
eq "$(verdict 1)" FAIL "beside it: the player's save removed"
exit $failed
