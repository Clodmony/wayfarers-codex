# Sourced by the test scripts right after they set S (the scratch folder).
#
# Outside a game slot nothing changes: one game at a time, port 47811, the
# player's Wine prefix with me3's redirect to the test save.
#
# Inside a slot (scripts/game-slot.sh sets CODEX_SLOT), several scripted games
# run at once and share nothing they write:
#   - S becomes $S/slot-<n>, the slot's own scratch folder, with links to
#     the shared inputs (the portable me3, downloads, Seamless Co-op); run
#     folders, Steam folders and Wine prefixes, zips, browser profiles and
#     logs are the slot's own;
#   - the DLL serves on port SLOT_PORT_BASE + n (test flag file), the page
#     test's preview on SLOT_PAGE_PORT_BASE + n;
#   - every game runs in a Steam folder and Wine prefix of the slot's own
#     with a fresh copy of the test save (run-test.sh), so the player's
#     save folder is only read;
#   - blocking_games lists the Elden Rings a run may not start beside: the
#     player's own (owner_games below), a run under the old single lock and
#     a game of the same slot;
#   - CODEX_BESIDE_OWNER=1 (in a slot only; the owner allows it per run): the
#     player's own game no longer blocks, so one scripted game may start
#     beside it. run-test.sh then
#     runs gently: always hidden, 30 frames a second, lowest priority.
# The scratch folder by its real path: it may be a link (the default
# ~/dev-scratch/wayfarers-codex to an older folder), and paths the game, me3
# or Wine report are compared with ours.
mkdir -p "$S"
S=$(cd "$S" && pwd -P)
SLOT_PORT_BASE=47830
SLOT_PAGE_PORT_BASE=47850
if [[ ${CODEX_BESIDE_OWNER:-0} == 1 && -z ${CODEX_SLOT:-} ]]; then
  echo "slot: CODEX_BESIDE_OWNER=1 works in a game slot only (scripts/game-slot.sh)" >&2
  exit 2
fi
if [[ -n ${CODEX_SLOT:-} ]]; then
  [[ $CODEX_SLOT =~ ^[0-9]$ ]] || { echo "slot: CODEX_SLOT must be one digit, not '$CODEX_SLOT'" >&2; exit 1; }
  # Once per slot run: scripts started by other scripts keep the folder.
  if [[ -z ${CODEX_SLOT_DIR:-} ]]; then
    export CODEX_SLOT_SHARED=$S CODEX_SLOT_DIR=$S/slot-$CODEX_SLOT
  fi
  S=$CODEX_SLOT_DIR
  mkdir -p "$S"
  for _slot_in in me3 dl SeamlessCoop; do
    [[ -e $S/$_slot_in || -L $S/$_slot_in || ! -e $CODEX_SLOT_SHARED/$_slot_in ]] || ln -s "$CODEX_SLOT_SHARED/$_slot_in" "$S/$_slot_in"
  done
  unset _slot_in
  # The page test needs a built map: the slot's own once a game run made
  # one, until then the shared one.
  if [[ -z ${MAP_DIR:-} && ! -f $S/run-test/wayfarers_codex/map/map.json ]]; then
    export MAP_DIR=$CODEX_SLOT_SHARED/run-test/wayfarers_codex/map
  fi
fi

# Whose game is it. Not told by the prefix or compatdata path: a test game
# carries the player's real STEAM_COMPAT_DATA_PATH too (Steam's client
# library sets it inside the game). Told by the harness's mark instead:
# run-test.sh exports CODEX_TEST_GAME and game-slot.sh CODEX_SLOT, and every
# program a test starts inherits them. A game without the mark, or Steam's
# own launch of Elden Ring (its reaper, before the game is even up), is the
# player's.
CODEX_PROC=${CODEX_PROC:-/proc}  # harness-test.sh points it at a made-up one

procs_named() {  # <comm>: the pids of the processes of that name
  grep -lxF -- "$1" "$CODEX_PROC"/[0-9]*/comm 2> /dev/null | sed 's|/comm$||; s|.*/||' || true
}
proc_var() {  # <pid> <name>: that variable of the process's environment
  { tr '\0' '\n' < "$CODEX_PROC/$1/environ"; } 2> /dev/null | sed -n "s/^$2=//p" | head -1 || true
}
test_marked() {  # <pid>: started by the harness (unreadable: no)
  [[ -n $(proc_var "$1" CODEX_TEST_GAME)$(proc_var "$1" CODEX_SLOT) ]]
}
owner_games() {  # the player's Elden Ring: its game processes and Steam's launch of it
  local p
  for p in $(procs_named eldenring.exe); do
    test_marked "$p" || echo "$p"
  done
  for p in $(procs_named reaper); do
    { tr '\0' ' ' < "$CODEX_PROC/$p/cmdline"; } 2> /dev/null | grep -qE 'SteamLaunch AppId=1245620( |$)' || continue
    test_marked "$p" || echo "$p"
  done
  return 0
}

blocking_games() {  # the games a run may not start beside
  local p slot owners
  owners=" $(owner_games | tr '\n' ' ') "
  # The player's own: unless this run may start beside it (one whose
  # environment cannot be read still blocks: it could be anything).
  for p in $owners; do
    [[ ${CODEX_BESIDE_OWNER:-0} == 1 && -r $CODEX_PROC/$p/environ ]] || echo "$p"
  done
  # Test games: any outside a slot; in a slot, one of this slot or of a run
  # outside the slots.
  for p in $(procs_named eldenring.exe); do
    [[ $owners == *" $p "* ]] && continue
    slot=$(proc_var "$p" CODEX_SLOT)
    [[ -z ${CODEX_SLOT:-} || -z $slot || $slot == "$CODEX_SLOT" ]] && echo "$p"
  done
  return 0
}

own_game() {  # true while a test game of this run's kind is running: any, outside a slot; in a slot, one of this slot
  local p
  for p in $(procs_named eldenring.exe); do
    test_marked "$p" || continue
    [[ -z ${CODEX_SLOT:-} || $(proc_var "$p" CODEX_SLOT) == "$CODEX_SLOT" ]] && return 0
  done
  return 1
}
