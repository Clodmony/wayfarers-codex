#!/usr/bin/env bash
# Scripted in-game test, no person needed.
#
# Builds the DLL, runs Elden Ring offline through me3 in a hidden headless
# gamescope display (nothing on the desktop, no input to the desktop; with
# SHOW_GAMES=1, or while ~/dev-scratch/wayfarers-codex/show-games exists, the
# game shows in a window you can watch; the test drives it from the DLL, so
# leave the window alone), with
# the test save CodexTest.sl2 (me3's `savefile`; the player's own
# ER0000.sl2 is not used). The DLL's test flags make it press "Continue" by
# itself (autoload) and run the coordinate self-test, or the map alignment
# tour. The DLL builds the maps into $RUN/wayfarers_codex/map (and
# map-underground, map-dlc beside it) on its first
# start and keeps it for later runs. Prints a summary and stops everything
# this script started, and only that.
#
# Needs: the portable me3 in $CODEX_SCRATCH/me3 (stage 0), Steam running, the
# game's Proton set in Steam, no other Elden Ring running.
#
#   scripts/run-test.sh            # full run, summary on stdout
#   KEEP=1 scripts/run-test.sh     # leave the game running at the end
#   WARP="<grace row> [entity offset]"  # where to warp first (default
#                                  # Church of Elleh); WARP= stays put
#   TOUR=1 scripts/run-test.sh     # map alignment tour over TOUR_GRACES
#                                  # instead of the self-test, with a page
#                                  # screenshot at each grace; also follows
#                                  # a seeded route through the tour's graces
#                                  # (with one decoy waypoint the tour never
#                                  # visits) and reports its live progress
#   TOUR=1 TOUR_MAPS=underground   # the tour's graces on that map instead
#                                  # (overworld, underground, dlc, or cross:
#                                  # a few graces of each map in turn, so the
#                                  # seeded route crosses maps)
#   WALK=1 scripts/run-test.sh     # walk test instead of the self-test: for
#                                  # each case in WALK_CASES warps to a grace,
#                                  # finds the walking path to a point and puts
#                                  # the character on it every 25 m, checking
#                                  # it stands there (walk.out; a page
#                                  # screenshot per case and per failed point);
#                                  # on cases inside a small dungeon
#                                  # (WALK_PLAN_CASES, default stormfoot-*)
#                                  # the page's dungeon plan is watched
#                                  # (plan.out: the plan shown, the dot on
#                                  # it moving, the floor following)
#   ITEMS=1 scripts/run-test.sh    # after the self-test (at the Church of
#                                  # Elleh), the DLL picks up an item there
#                                  # (the first of PICKUP not picked up in
#                                  # the test save yet; changes only the
#                                  # test save) while the run records the
#                                  # page's event stream: the item list, the
#                                  # Elleh block and the live pickup are
#                                  # checked (items.out)
#   FRESH_ITEMS=1                  # delete the built item list first
#   TEXT_DIFF=1                    # with ITEMS=1: the DLL compares every
#                                  # name and text it read from the game's
#                                  # memory with the same from the game's
#                                  # text files (none may differ without a
#                                  # mod that changes texts)
#   MODS=<folder> scripts/run-test.sh  # a mod package (loose files in the
#                                  # game's folder layout) loaded through
#                                  # me3 ([[packages]] in the test profile),
#                                  # as scripts/mod-test-package.sh builds
#                                  # one in the scratch folder: after the
#                                  # self-test the item list, texts and
#                                  # icons are checked against the folder's
#                                  # expect.json (the moved and the added
#                                  # item, the changed and the new name, the
#                                  # new icon), and the moved item is picked
#                                  # up where the mod put it (mods.out; own
#                                  # run folder run-mods). MODS_NAME=<name>
#                                  # for another run folder (run-mods-<name>)
#                                  # FOLLOW_MODS=0: with "Follow mods" off
#                                  # (config.toml): the list must be the
#                                  # game's own, from its archives and text
#                                  # files, though the game runs the mod;
#                                  # and MODS_CHECKS=0 for a package without
#                                  # expectations (a real mod: the list is
#                                  # only reported)
#   PLACES=1 scripts/run-test.sh   # after the self-test, the DLL walks to
#                                  # the first Site of Grace of GRACES the
#                                  # test save has not lit and touches it
#                                  # (with the item pickup's machinery;
#                                  # changes only the test save) while the
#                                  # run records the page's event stream:
#                                  # the places, their symbols, the lit
#                                  # graces and defeated bosses of the save
#                                  # and the grace lit live are checked,
#                                  # also on the page itself (places.out).
#                                  # In a slot (its own copy of the test
#                                  # save) the DLL then sets the reward
#                                  # flags of the first boss of DEFEAT the
#                                  # save has not beaten: the page must show
#                                  # it defeated with its rewards picked up
#   FRESH_PLACES=1                 # delete the built places and symbols first
#   EXPLORED=1 scripts/run-test.sh # after the self-test (which walks at the
#                                  # Church of Elleh), the explored map: the
#                                  # test save's character is told apart,
#                                  # the cells around its way are explored,
#                                  # live on /api/explored and written to
#                                  # wayfarers_codex/explored/; the cells of
#                                  # the last EXPLORED=1 run (kept in the
#                                  # scratch folder's explored-last/, from
#                                  # any slot) are all served again after
#                                  # this restart (explored.out; the first
#                                  # run says to run again)
#   LOGBOOK=1 scripts/run-test.sh  # after the self-test, the logbook: the
#                                  # character's readings (level, attributes,
#                                  # runes, NG cycle, play time, equipment)
#                                  # in the DLL log and on /api/logbook, the
#                                  # self-test's walk on the trail, the
#                                  # files in logbook/<key>/; in a slot the
#                                  # character then dies once (its own copy
#                                  # of the test save): a death event, the
#                                  # respawn told as no travel (logbook.out)
#   DEATH=1 scripts/run-test.sh    # in a slot only (its own copy of the test
#                                  # save; stage 51): a route of two
#                                  # waypoints is followed; after the
#                                  # self-test the character walks 12 m and
#                                  # dies with runes on it. After the respawn the route's
#                                  # next waypoint must be the game's
#                                  # bloodstain, where the death was, and the
#                                  # in-game guide's target. Then waypoints
#                                  # are moved under the live player: the
#                                  # owner's next one ticks off (the death's
#                                  # stays), the death's goes once reached,
#                                  # and the route walked to its end is no
#                                  # longer followed (death.out)
#   DEATH=1 DEATH_IN="<grace flag> <x> <y> <h> [dungeon] [warp=<grace row>]" scripts/run-test.sh
#                                  # (stage 50c) the death somewhere the
#                                  # run chooses: after the self-test the
#                                  # grace is lit in the run's copy of the
#                                  # save and travelled to (the respawn),
#                                  # then the character is put on the
#                                  # overworld map point (pixels, height;
#                                  # inside a dungeon its real place) and
#                                  # dies there; no warp back. Checks: the
#                                  # bloodstain on the point's floor, the
#                                  # respawn at the grace, the walking path
#                                  # from there to the bloodstain (found,
#                                  # ending on its floor), the in-game
#                                  # guide's target; with a small dungeon's
#                                  # id, the page's plan of it; warp=<row>:
#                                  # into the dungeon by the debug warp
#                                  # after the travel, so the respawn is
#                                  # outside (death.out)
#   ITEM_DETAILS=1 scripts/run-test.sh  # after the self-test, any item's
#                                  # details and icon (stage 36): a starting
#                                  # weapon, an armour piece, a talisman and
#                                  # upgraded weapons asked of
#                                  # /api/details/item (names, icons, the
#                                  # numbers of their level and affinity),
#                                  # an icon cut by /api/icon and then
#                                  # kept, the equipment's icons on
#                                  # /api/logbook (item-details.out)
#   TRAVEL=1 scripts/run-test.sh   # after the self-test, travel to a grace
#                                  # from the page (stage 55;
#                                  # scripts/travel-test.py): /api/travel's
#                                  # refusals (an unlit grace, an unknown
#                                  # one, another origin), the setting, then
#                                  # travels to lit graces of the test save
#                                  # (the overworld, another map if one is
#                                  # lit there, the overworld again): the
#                                  # game's loading screen and the
#                                  # character's position at the grace;
#                                  # from a rest at a grace; to a grace of
#                                  # the underground and of the DLC, lit in
#                                  # the run's copy of the test save
#                                  # (travel.out; moves only the test save's
#                                  # character)
#   GATHER=1 scripts/run-test.sh   # in a slot only (its own copy of the test
#                                  # save; stage 45): after the self-test at
#                                  # the Church of Elleh the DLL picks up the
#                                  # first gathered pickup of GATHER_PICKUPS
#                                  # not picked yet (a Trina's Lily, an
#                                  # Arteria Leaf) through the game and checks
#                                  # that its reader of the game's geometry
#                                  # state reports it picked: (a) at once,
#                                  # from the live instance; (b) after a warp
#                                  # to GATHER_FAR (the tile unloaded), from
#                                  # the game's table of unloaded tiles; (c)
#                                  # after a warp back to GATHER_BACK, from
#                                  # the instance again. The next pickup of
#                                  # the list must stay unpicked each time,
#                                  # and the page's picked set must have the
#                                  # key (gather.out)
#   KILLS=1 scripts/run-test.sh    # in a slot only (its own copy of the test
#                                  # save): the logbook's kill count. Warps to
#                                  # Gatefront (WARP= overrides), starts the
#                                  # run's logbook anew; after the self-test
#                                  # enemies die case by case: by the
#                                  # player's projectile beside the player
#                                  # and past 85 m, by their spirit summon's
#                                  # (must count, attributed), with no
#                                  # killer beside the player (counts by the
#                                  # radius rule), by another character's
#                                  # projectile, a partner's handle, a summon
#                                  # marked as a partner's, no killer further
#                                  # off (must not count); the counts after
#                                  # the cases and later (once per death),
#                                  # the overview (totals.kills, kills_near,
#                                  # kills[], regions[].kills), totals.json
#                                  # and the watch's frame cost
#                                  # (kills.out)
#   DEPTH=1 scripts/run-test.sh    # after the self-test, waypoints with
#                                  # their height and paths between the maps
#                                  # (scripts/depth-check.py): the paths from
#                                  # the character to catacombs, caves and
#                                  # tunnels at the foot of walls end at the
#                                  # door; a route to a Siofra River grace
#                                  # leads to the well's lift and on below,
#                                  # and the in-game guide to the lift
#                                  # (depth.out; page screenshots
#                                  # page-depth-*.png); and the small
#                                  # dungeons: how many are reached whole
#                                  # from their mark (graces, bosses,
#                                  # items; depth.out.inside.json), a
#                                  # route to a boss inside one
#   ITEM_LANG=deude                # item names in that game language
#                                  # instead of Steam's
#   FRESH_MAP=1 scripts/run-test.sh  # delete the built maps first
#   LAN=1 scripts/run-test.sh      # LAN access on (seeded config.toml); after
#                                  # the self-test, checks from Linux through
#                                  # this PC's LAN address: refused unpaired,
#                                  # pairing, live position, removal, LAN off
#                                  # (summary in lan.out; real addresses are
#                                  # never printed)
#   UNSUPPORTED=1 scripts/run-test.sh  # pretend the game is an unknown
#                                  # version (test flag) and give the map
#                                  # build a broken archive: the game must
#                                  # keep running, the page must say so, the
#                                  # DLL must stay passive (own run folder
#                                  # run-unsupported; checks in unsupported.out)
#   ERSC=1 scripts/run-test.sh     # load Seamless Co-op (ersc.dll) before our
#                                  # DLL, from a copy of ERSC_SRC in the run
#                                  # folder run-ersc; the game runs in a Steam
#                                  # folder and Wine prefix of its own
#                                  # ($CODEX_SCRATCH/ersc-steam, made on the first
#                                  # run) with a copy of the test save, since
#                                  # me3's savefile does not follow Seamless
#                                  # Co-op's renamed save; the self-test as
#                                  # usual, plus load order and save checks
#                                  # (ersc.out)
#   NOTICE=1                       # the guide's banner (stage 72): one
#                                  # test line through all the banner's
#                                  # checks once play resumes, game
#                                  # screenshots when it is queued
#                                  # (notice_N.png, notice.out)
#   GUIDE=1 scripts/run-test.sh    # the in-game guide (own run folder
#                                  # run-guide): after the warp, a route
#                                  # with a waypoint ahead of the camera,
#                                  # then the guide in phases (depth modes,
#                                  # behind, near, colour, off, a menu open),
#                                  # a screenshot of the game in each
#                                  # (guide_<phase>.png), raycast probes;
#                                  # GUIDE_SPIKES="sfx 123
#                                  # asset AEG099_831" adds spike lines to
#                                  # the flag file, one phase and screenshot
#                                  # each; GUIDE_CHECKS=0 leaves out the
#                                  # guide phases (checks in guide.out);
#                                  # GUIDE_GRACE=0 leaves out the grace
#                                  # light phases (the style "grace", "both",
#                                  # a menu, "drawn", a failure). A spike
#                                  # line "walk <label> <style> <x> <y>
#                                  # [step] [max]" walks the guide's way to
#                                  # that map pixel with a screenshot at
#                                  # every stop (guide_walk_<label>_NN.png;
#                                  # a label "nopath..." expects no walking
#                                  # path and no shapes),
#                                  # "time <hour> [hold]" sets the game's
#                                  # clock (and keeps it there), "look
#                                  # <label> ..." shows the grace light with
#                                  # a look of the test's own where the walk
#                                  # ended (five screenshots each,
#                                  # guide_look<n>_<label>_sN.png, for
#                                  # scripts/ray-contrast.py),
#                                  # "lift <label> <gate> <flag> <x> <y> <h>
#                                  # <x> <y> <h>" checks the route over a
#                                  # lift with its activation flag off, then on
#                                  # (a label "free..." with flag 0: a way
#                                  # nothing closes must not stop the route;
#                                  # a label "wall..." with a hidden wall and
#                                  # its flag: the route ends at it, then
#                                  # leads through),
#                                  # "routeoff" stops following the route
#                                  # (crates/codex-dll/src/guide_test.rs)
#   WALK=1 GUIDE=1 scripts/run-test.sh  # both in one game (stage 71): the
#                                  # walk cases, then the phases of
#                                  # GUIDE_SPIKES from where they end, then
#                                  # the item of PICKUP, if one is given.
#                                  # scripts/walk-guide.py records the
#                                  # route's notes, the order of a quick
#                                  # route and the stops the pickup ticks
#                                  # off (walk-guide.out,
#                                  # guide-trace.jsonl); the page is taken
#                                  # at each `lift` phase.
#                                  # A line "script <name>.py" in GUIDE_SPIKES
#                                  # runs scripts/<name>.py in its place (same
#                                  # arguments; gamescope's PID in GS_PID), with
#                                  # the travel test's commands (warp, light,
#                                  # face, hold); it takes the pictures itself,
#                                  # and the run ends when it does. "health"
#                                  # keeps the character's health full
#   ERSC=1 GUIDE=1 scripts/run-test.sh  # the guide run with Seamless Co-op
#                                  # loaded (run folder run-ersc-guide)
#   QUESTS=1 scripts/run-test.sh   # the quest tracker (stage 25; the frame
#                                  # run's folder and steps): quest flags are
#                                  # set in the test save copy (Ranni served
#                                  # and in her tower, Blaidd in the
#                                  # Mistwood, Sellen in her cellar, then the
#                                  # Fingerslayer Blade); the quests list,
#                                  # the flags on the page and the page's
#                                  # Quests tab must follow
#   FRAME=1 scripts/run-test.sh    # moves of the physics origin (own run
#                                  # folder run-frame): after the warp, the
#                                  # steps of FRAME_STEPS (see
#                                  # crates/codex-dll/src/frame_test.rs):
#                                  # the tracker is given a wrong frame, as
#                                  # in a missed move of the origin, and must
#                                  # find the position again in under a
#                                  # second with no load; then the character
#                                  # is put into the Chapel of Anticipation
#                                  # and dies there, the game's cutscene
#                                  # moves it to the Stranded Graveyard, and
#                                  # the position must be on the map there;
#                                  # the page is checked at the end
#                                  # (frame.out; every change of what the
#                                  # game holds in
#                                  # wayfarers_codex_frame_samples.jsonl)
#   With TOUR=1, a screenshot of the game too at each grace
#   (tour_game_NN.png) and the guide's view of the next waypoint
#   (guide_NN.json: distance, fast travel suggestion).
#   PROFILE=<file.me3> RUN=<dir> STAGE_DLL=0 scripts/run-test.sh
#                                  # start an installed profile instead (its
#                                  # DLL already in RUN, the profile's folder);
#                                  # the test save is given on me3's command
#                                  # line
#   READONLY=1 scripts/run-test.sh # the data folder cannot be written (own
#                                  # run folder run-readonly, data folder
#                                  # mode 555): the game must keep running,
#                                  # the page must say so (readonly.out)
#   RELEASE_DLL=1 STAGE_DLL=0 RUN=<dir> scripts/run-test.sh  # the release's
#                                  # own DLL as it lies in <dir> (always so
#                                  # with STAGE_DLL=0 and WIN_ME3=1): it has
#                                  # no test code, so scripts/test-keys.c
#                                  # gets the game into the world. Map, item
#                                  # list, paths and the live position must
#                                  # come up, and the test flag files beside
#                                  # it must do nothing (release.out). On
#                                  # port 47811, in a slot too
#   PORT_BUSY=1 scripts/run-test.sh  # another program (a Linux listener)
#                                  # holds 127.0.0.1:47811 when the game
#                                  # starts and lets go 15 s after the DLL
#                                  # said so: the DLL must say why, the game
#                                  # keep running, the page come up then
#                                  # (port.out)
#   WIN_ME3=1 scripts/run-test.sh  # the Windows player's way, in a Steam
#                                  # folder and Proton prefix of its own
#                                  # ($CODEX_SCRATCH/win-steam): me3's official
#                                  # Windows installer (me3_installer.exe /S),
#                                  # then install.exe from the Windows release
#                                  # zip, then the game started by the Windows
#                                  # me3.exe with the profile install.exe put
#                                  # into me3's profile folder; a copy of the
#                                  # test save is the prefix's ER0000.sl2
#                                  # (checks in win.out); WIN_DIR='C:\...'
#                                  # installs there (install.exe --dir)
#                                  # instead of the default folder (ASCII:
#                                  # Proton here cannot make non-ASCII file
#                                  # names; install-test-windows.sh checks
#                                  # those under plain Wine)
#   WIN_ME3=1 WIN_MANUAL=1 scripts/run-test.sh  # the same without
#                                  # install.exe: the Windows zip is unpacked
#                                  # into C:\Games and the profile there is
#                                  # opened by me3 with the command me3's
#                                  # installer registered for a double-click
#   scripts/game-slot.sh scripts/run-test.sh  # in a game slot: several runs
#                                  # at once, each with its own scratch
#                                  # folder, port and Wine prefix (with a
#                                  # fresh copy of the test save; the
#                                  # player's save folder is only read),
#                                  # see scripts/slot.sh
#
# Every mode checks, before the game gets to its title screen, that me3
# uses the test save; if it does not, the run stops the game at once. Then
# the autoload may press only one key at a time until the first save file
# the game opens is the test save (scripts/watch-saves.py watches the save
# folders, read only); any other save stops the game before "Continue".
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
. "$ROOT/scripts/slot.sh"
. "$ROOT/scripts/browser-sweep.sh"
. "$ROOT/scripts/page-browser.sh"
# The mark of a test game: inherited by everything this run starts, so the
# player's own game is told apart from it (scripts/slot.sh).
export CODEX_TEST_GAME=1
UNSUPPORTED=${UNSUPPORTED:-0}
ERSC=${ERSC:-0}
READONLY=${READONLY:-0}
PORT_BUSY=${PORT_BUSY:-0}
WIN_ME3=${WIN_ME3:-0}
WIN_MANUAL=${WIN_MANUAL:-0}
GUIDE=${GUIDE:-0}
FRAME=${FRAME:-0}
# The quest tracker's run: the frame run with steps of its own.
QUESTS=${QUESTS:-0}
QUEST_FLAGS_ON="3747 1034509413 1034509416 3605 3465 1044369202 60817 12027080"
if [[ $QUESTS == 1 ]]; then
  FRAME=1
  FRAME_STEPS=${FRAME_STEPS:-"wait 240
flag 3746 0
flag 3747 1
flag 1034509413 1
flag 1034509416 1
flag 3605 1
flag 3465 1
flag 1044369202 1
flag 60817 1
wait 2400
flag 12027080 1
wait 300"}
fi
MODS=${MODS:-}
PROFILE=${PROFILE:-}
STAGE_DLL=${STAGE_DLL:-1}
# A DLL from a release zip has no test code (see RELEASE_DLL=1 above).
RELEASE_DLL=${RELEASE_DLL:-0}
[[ $STAGE_DLL == 0 || $WIN_ME3 == 1 ]] && RELEASE_DLL=1
# Runs in a Steam folder and Wine prefix of their own (see below).
OWN_PREFIX=0
[[ $ERSC == 1 || $WIN_ME3 == 1 || -n ${CODEX_SLOT:-} ]] && OWN_PREFIX=1
if [[ $UNSUPPORTED == 1 ]]; then
  RUN=${RUN:-$S/run-unsupported}
elif [[ $ERSC == 1 && $GUIDE == 1 ]]; then
  RUN=${RUN:-$S/run-ersc-guide}
elif [[ $ERSC == 1 ]]; then
  RUN=${RUN:-$S/run-ersc}
elif [[ $READONLY == 1 ]]; then
  RUN=${RUN:-$S/run-readonly}
elif [[ $PORT_BUSY == 1 ]]; then
  RUN=${RUN:-$S/run-port}
elif [[ $GUIDE == 1 ]]; then
  RUN=${RUN:-$S/run-guide}
elif [[ $FRAME == 1 ]]; then
  RUN=${RUN:-$S/run-frame}
elif [[ -n $MODS ]]; then
  [[ ${FOLLOW_MODS:-1} == 0 ]] && MODS_NAME=${MODS_NAME:-off}
  RUN=${RUN:-$S/run-mods${MODS_NAME:+-$MODS_NAME}}
elif [[ $WIN_ME3 == 1 ]]; then
  # Set below, once install.exe has installed the mod in the test prefix.
  RUN=""
  STAGE_DLL=0
else
  RUN=${RUN:-$S/run-test}
fi
# A copy of Seamless Co-op's SeamlessCoop folder (ersc.dll and its
# settings; read only: copied into the run folder, never changed, never
# shipped): the scratch's SeamlessCoop (a folder or a link), or ERSC_SRC.
ERSC_SRC=${ERSC_SRC:-$S/SeamlessCoop}
# Seamless Co-op's save file extension in the test copy: one no player
# save has (the co-op run also has its own Wine prefix, see below).
ERSC_EXT=codextest
TEST_SAVE=CodexTest.sl2
# How long the unsupported run keeps watching the game after the DLL
# reported the unknown version.
STAY_S=${STAY_S:-60}
ME3=$S/me3
PORT=47811
[[ -n ${CODEX_SLOT:-} ]] && PORT=$((SLOT_PORT_BASE + CODEX_SLOT))
if [[ $RELEASE_DLL == 1 ]]; then
  # A release serves on its own port, whatever a flag file says.
  PORT=47811
  for m in TOUR WALK GUIDE FRAME UNSUPPORTED TOUCH TRAVEL GATHER KILLS DEATH LOGBOOK EXPLORED DEPTH LAN ITEM_DETAILS PORT_BUSY READONLY QUESTS; do
    [[ ${!m:-0} == 0 ]] || { echo "run-test: $m=1 needs the test build, not a release DLL" >&2; exit 2; }
  done
  [[ -z $(ss -Hltn "sport = :$PORT") ]] || { echo "run-test: port $PORT is in use; the release check needs it" >&2; exit 1; }
fi
WIN=x86_64-pc-windows-gnu
TIMEOUT_S=${TIMEOUT_S:-480}
KILLS=${KILLS:-0}
if [[ $KILLS == 1 ]]; then
  [[ -n ${CODEX_SLOT:-} ]] || { echo "run-test: KILLS=1 runs in a game slot only (scripts/game-slot.sh): enemies die in the run's own copy of the test save" >&2; exit 2; }
  # Gatefront: Godrick's soldiers around the grace.
  WARP=${WARP-61423700}
fi
WARP=${WARP-61423600}
TOUR=${TOUR:-0}
WALK=${WALK:-0}
LAN=${LAN:-0}
EXPLORED=${EXPLORED:-0}
LOGBOOK=${LOGBOOK:-0}
DEATH=${DEATH:-0}
if [[ $DEATH == 1 && -z ${CODEX_SLOT:-} ]]; then
  echo "run-test: DEATH=1 runs in a game slot only (scripts/game-slot.sh): the character dies in the run's own copy of the test save" >&2
  exit 2
fi
DEATH_IN=${DEATH_IN:-}
if [[ -n $DEATH_IN && $DEATH != 1 ]]; then
  echo "run-test: DEATH_IN needs DEATH=1" >&2
  exit 2
fi
ITEM_DETAILS=${ITEM_DETAILS:-0}
TRAVEL=${TRAVEL:-0}
DEPTH=${DEPTH:-0}
ITEMS=${ITEMS:-0}
PLACES=${PLACES:-0}
GATHER=${GATHER:-0}
# Gathered pickups for GATHER=1, in the order tried: <asset> <x> <y> <z>
# (the MSB position in the block). Near the Church of Elleh: the Arteria
# Leaf west of the church, the lone Trina's Lily up the cliff, and the
# three lilies by the lake south-east (the next one not picked is the
# untouched neighbour). Then the grace to warp to (Weeping Peninsula,
# far enough for the tile to unload) and the one back (the church).
GATHER_PICKUPS=${GATHER_PICKUPS:-"m60_42_36_00/AEG099_691_9000 5.39 95.35 -113.64
m60_42_36_00/AEG099_651_9000 -128.14 107.29 121.47
m60_42_36_00/AEG099_651_9003 114.14 64.82 112.02
m60_42_36_00/AEG099_651_9001 107.36 64.71 116.79
m60_42_36_00/AEG099_651_9002 107.14 64.82 112.75"}
GATHER_FAR=${GATHER_FAR:-61433100}
GATHER_BACK=${GATHER_BACK:-61423600}
if [[ $GATHER == 1 ]]; then
  [[ -n ${CODEX_SLOT:-} ]] || { echo "run-test: GATHER=1 picks up a pickup for good: run it in a slot (its own copy of the test save)" >&2; exit 2; }
  TIMEOUT_S=$((TIMEOUT_S + 420))
fi
# Sites of Grace near the Church of Elleh for PLACES=1, in the order tried,
# as lines of the pickup check (<block> <flag> <x> <y> <z>, from the game's
# BonfireWarpParam): The First Step, Gatefront, Agheel Lake North, Seaside
# Ruins. Each run lights one of them for good in the test save (in a slot:
# in the run's own copy of it).
GRACES=${GRACES:-"m60_42_36 76101 -12.83 90.7 -54.5
m60_42_37 76111 13.61 110.65 110.21
m60_43_37 76108 -80.05 88.81 56.1
m60_43_35 76113 -16.72 67.75 50.08"}
# Items at the Church of Elleh for ITEMS=1, in the order tried:
# <block> <flag> <x> <y> <z> (MSB position in the block). The Smithing Stone
# on the anvil, the Golden Rune [2] on the church's corpse, the Golden
# Rune [1] on the corpse in the woods, the Smithing Stone [1] in the pit
# south-east and the Silver-Pickled Fowl Foot behind the waterfall. Each
# run picks up one of them for good (in the test save).
PICKUP_ASKED=${PICKUP:-}
PICKUP=${PICKUP:-"m60_42_36 1042367060 -62.0 92.91 87.42
m60_42_36 1042367030 -20.04 91.44 71.33
m60_42_36 1042367040 68.48 96.82 82.57
m60_42_36 1042367050 99.28 64.53 -85.7
m60_42_36 1042367010 35.14 79.68 -126.38"}
# Church of Elleh, Stormveil (m10), two in east Limgrave, Weeping
# Peninsula, Liurnia, Raya Lucaria (m14), north Liurnia, Volcano Manor
# (m16), Leyndell (m11), Mountaintops of the Giants. Warps to Caelid and the
# Altus Plateau fall back to the test save's last grace, so none are listed.
# Bosses for PLACES=1 in a slot, in the order tried: the event flags of a
# boss's rewards, one boss a line (ids from the item list: Godrick the
# Grafted's Great Rune and remembrance, the Tree Sentinel's halberd, the
# Leonine Misbegotten's sword). The flags are set in the slot's own copy of
# the test save only: outside a slot nothing is set.
DEFEAT=${DEFEAT:-"171 510010
530100
510800"}
if [[ $PLACES == 1 ]]; then
  [[ $ITEMS != 1 ]] || { echo "run-test: PLACES=1 and ITEMS=1 share the pickup check: one at a time" >&2; exit 2; }
  PICKUP=$GRACES
fi
# A mod package: the moved item is picked up where the mod put it.
if [[ -n $MODS ]]; then
  [[ -d $MODS ]] || { echo "run-test: MODS=$MODS is no folder" >&2; exit 2; }
  [[ $ITEMS != 1 && $PLACES != 1 ]] || { echo "run-test: MODS has its own checks: without ITEMS=1 or PLACES=1" >&2; exit 2; }
  MODS=$(cd "$MODS" && pwd)
  [[ -f $MODS/pickup.txt ]] && PICKUP=$(cat "$MODS/pickup.txt")
fi
# The pickup check runs for both.
TOUCH=$([[ $ITEMS == 1 || $PLACES == 1 || -f ${MODS:-/nonexistent}/pickup.txt ]] && echo 1 || echo 0)
# The frame test's steps. A wrong frame without a conversion (the state
# seen in a player's game: the Chapel's frame kept in Limgrave) and one a
# few kilometres off; then into the Chapel of Anticipation (its
# player-start point; event flag 101 off, so the chapel's event plays the
# cutscene at the character's death), the death, the Stranded Graveyard,
# and the wrong frame once more there.
FRAME_STEPS=${FRAME_STEPS:-"wait 120
stuck m10_01_00_00
wait 60
stuck m60_40_40_00
wait 60
flag 101 0
warp m10_01_00_00 10012020
wait 300
die m18_00_00_00
wait 300
stuck m10_01_00_00
wait 60"}
TOUR_OVERWORLD="61423600 100001 61443700 61433800 61433100 62374400 140000 63385002 160000 110000 65515700"
# Underground: Siofra River (m12_02), Nokron (m12_07), Ainsel River and
# the Lake of Rot (m12_01), Astel's arena (m12_04), Deeproot Depths
# (m12_03, through the sewers and Leyndell), Mohgwyn Palace (m12_05).
TOUR_UNDERGROUND="120200 120700 120100 120108 120400 120300 120500"
# Shadow of the Erdtree: open-world graces from the middle, west, north,
# east and south of the m61 grid, and the legacy dungeons m20, m21, m22,
# m25 and m28. The game has no DLC underground map. The game refuses the
# test warp to some DLC graces (68473600, 68553900, 69514800, 61474300: it
# loads and puts the character back at the save's last grace).
TOUR_DLC="61454100 69444600 69504800 68534100 68483900 200000 210001 220000 250000 280000"
# Across the maps: overworld, the DLC and one of its legacy dungeons, back
# to the overworld, down to the underground (last: warps out of the
# underground often do not land).
TOUR_CROSS="61423600 61454100 200000 100001 120200"
TOUR_MAPS=${TOUR_MAPS:-overworld}
case $TOUR_MAPS in
  overworld) TOUR_DEFAULT=$TOUR_OVERWORLD ;;
  underground) TOUR_DEFAULT=$TOUR_UNDERGROUND ;;
  dlc) TOUR_DEFAULT=$TOUR_DLC ;;
  cross) TOUR_DEFAULT=$TOUR_CROSS ;;
  *) echo "run-test: TOUR_MAPS must be overworld, underground, dlc or cross" >&2; exit 1 ;;
esac
TOUR_GRACES=${TOUR_GRACES:-$TOUR_DEFAULT}
# Walk test cases: label, grace, map, target pixel and, for a path that is
# to end on the floor at that height, the height. The Elleh paths of
# research D's proof (north up the road, east into the Mistwood), the
# Stormveil approach and inside past the fog gate at Margit's arena, open
# Limgrave, the Weeping Peninsula (a short walk and the long one from east
# Limgrave), Liurnia, the DLC's Gravesite Plain, the way to Belurat and
# the north-west, ways stage 23b joined in the Realm of Shadow (from
# Moorth Ruins to the Fort of Reprimand's back door, the Storehouse's
# floors, the Ellac River's mouth, the hole at Moorth Ruins down to Bonny
# Village, the slope to Charo's Hidden Grave, the Tree-Worship Passage;
# the test save's warp does not land at every grace, so some start at a
# grace farther off), and two of stage 21's joins: down into Highroad Cave's
# pit to its door, and from Liurnia up the stairs behind Godrick's arena.
# Stage 23a's joins: up the broken bridge round Stormveil, the east of
# the Mountaintops to the Freezing Lake, from Volcano Manor down the
# ladder off Mt. Gelmir's road, through the manor's prison town up to the
# Temple of Eiglay, across the Consecrated Snowfield, over the Haligtree
# town's roofs down to the promenade, and down the Crumbling Beast Grave.
# (A case must start at a grace that lies inside its own block: the
# graces by the frozen lake's corner and at the Foot of the Forge do not,
# and their warps are not taken for landed.)
# Stage 23c: from a grace on the land through the door to the boss of a
# catacomb, a tunnel and a cave (the waypoint's height is the boss's
# floor), and from the grace inside Stormfoot Catacombs out to the church.
WALK_CASES=${WALK_CASES:-"elleh-north 61423600 overworld 3732 6950
elleh-mistwood 61423600 overworld 4028 7316
stormveil-approach 61423600 overworld 3303 6829
stormveil-inside 61423600 overworld 3175 6745
limgrave-east 61443700 overworld 4079 6827
weeping 61433100 overworld 4394 8408
weeping-long 61433800 overworld 4072 8579
liurnia 62374400 overworld 2250 5650
dlc-gravesite 61454100 dlc 4700 6150
dlc-belurat 61454100 dlc 4283 5283
dlc-northwest 69444600 dlc 4505 4802
dlc-fort-back 69494400 dlc 5586 5613 396
dlc-storehouse-floors 210101 dlc 5466 4361 729
dlc-coast 68474101 dlc 5149 6569 50
dlc-bonny-hole 69494400 dlc 5623 5250 321
dlc-charo 68483900 dlc 5171 6566 94.5
dlc-tree-worship 210008 dlc 5720 4112 190
highroad-cave 61433900 overworld 4046 6423 101.7
godrick-stairs 62394000 overworld 3028 6379 347
bridge-up 62384000 overworld 3472.8 6767.0 204.6
freezing-lake 65515700 overworld 6354.5 1842.2 1625.8
gelmir-ladder 160002 overworld 2495.6 2711.1 820.4
manor-eiglay 160002 overworld 2242.8 3042.1 985.8
snowfield 65495400 overworld 5278.6 1955.7 1285.9
haligtree-town 150007 overworld 5789.8 1071.5 1058.5
farum-grave 130003 overworld 5218.3 2783.0 1265.5
stormfoot-boss 61423600 overworld 3558 6967 94.7
limgrave-tunnels-boss 61433700 overworld 3740 7041 -30.4
tombsward-catacombs-boss 61423300 overworld 3970 7998 46.7
groveside-cave-boss 61423700 overworld 3591 6959 88.2
stormfoot-out 300200 overworld 3671 7217 91"}
if [[ $WALK == 1 ]]; then
  TIMEOUT_S=${WALK_TIMEOUT_S:-4000}
fi
# WALK=1 GUIDE=1 with a script of its own in place of walk-guide.py.
OWN_SCRIPT=""
if [[ $WALK == 1 && $GUIDE == 1 ]]; then
  OWN_SCRIPT=$(awk '$1 == "script" {print $2; exit}' <<< "${GUIDE_SPIKES:-}")
  [[ -z $OWN_SCRIPT || ( $OWN_SCRIPT =~ ^[a-z0-9-]+\.py$ && -f $ROOT/scripts/$OWN_SCRIPT ) ]] \
    || { echo "run-test: no script scripts/$OWN_SCRIPT" >&2; exit 2; }
fi
if [[ $TOUR == 1 ]]; then
  n=$(wc -w <<< "$TOUR_GRACES")
  TIMEOUT_S=${TOUR_TIMEOUT_S:-$((n * 120 > 1200 ? n * 120 : 1200))}
fi
# Map and pixel of each tour grace (the overworld's checked by eye on the
# map, the others from the game's BonfireWarpParam and
# WorldMapLegacyConvParam), for the seeded route.
declare -A GRACE_PX=(
  [61423600]="overworld 3671 7217" [100001]="overworld 3303 6829" [61443700]="overworld 4346 6932"
  [61433800]="overworld 4079 6827" [61433100]="overworld 4072 8579" [62374400]="overworld 2402 5346"
  [140000]="overworld 1841 4818" [63385002]="overworld 2744 3629" [160000]="overworld 2282 2950"
  [110000]="overworld 4534 3737" [65515700]="overworld 6137 1959"
  [120200]="underground 5026 6285" [120700]="underground 4588 7028" [120100]="underground 2262 4419"
  [120108]="underground 1965 5062" [120400]="underground 1600 6094" [120300]="underground 4452 3118"
  [120500]="underground 5549 6791"
  [61454100]="dlc 4472 5960" [68473600]="dlc 5014 7431" [68553900]="dlc 6918 6516"
  [69514800]="dlc 6230 4220" [69444600]="dlc 4176 4792" [200000]="dlc 4283 5283"
  [210001]="dlc 5374 4501" [220000]="dlc 5389 7369" [250000]="dlc 5911 4793"
  [280000]="dlc 5457 6254"
  [61474300]="dlc 5027 5554" [69504800]="dlc 5640 4305" [68534100]="dlc 6419 6053"
  [68483900]="dlc 5149 6569"
)
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$S/target}

die() { echo "run-test: $*" >&2; exit 1; }

[[ -z $(blocking_games) ]] || die "an Elden Ring is already running; not starting a second one"
[[ -x $ME3/bin/me3 ]] || die "portable me3 not found in $ME3"
command -v gamescope > /dev/null || die "gamescope is not installed"

REAL_STEAM=${STEAM_ROOT:-$HOME/.local/share/Steam}
# No winemenubuilder in any prefix of a run, Proton's included (Proton
# adds its own overrides to these); the desktop guard checks after each
# step that runs Windows programs in a prefix of the run's own.
. "$ROOT/scripts/desktop-guard.sh"
export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:+$WINEDLLOVERRIDES;}$WINE_NO_MENUS"
# Test games are silent (CODEX_SOUND=1 keeps their sound): they play into a
# virtual output that goes nowhere ("Test games (muted)", added once and
# left for later runs; the default output stays the player's). The game
# quits without any sound server, so it needs one to play into. Only this
# run's environment changes; the player's own game is not started here.
if [[ ${CODEX_SOUND:-0} != 1 ]] && command -v pactl > /dev/null; then
  if ! pactl list short sinks 2> /dev/null | grep -q $'\tcodex_test_mute\t'; then
    pactl load-module module-null-sink sink_name=codex_test_mute \
      sink_properties=device.description="Test-games-(muted)" > /dev/null 2>&1 || true
  fi
  pactl list short sinks 2> /dev/null | grep -q $'\tcodex_test_mute\t' && export PULSE_SINK=codex_test_mute
fi
desktop_guard_start || die "no headless display for Wine"
guard() { desktop_guard_check "$1" || die "stopped by the desktop guard (see above)"; }
# A Steam folder of the run's own: links to the real Steam's files, the
# game, Proton and the runtime (all read only) but its own
# steamapps/compatdata, so Proton makes a separate prefix there and every
# save stays in it. Sets OWN_STEAM, TEST_PFX, proton_dir, slr_dir.
own_steam() {  # <folder> <log file>
  OWN_STEAM=$1
  mkdir -p "$OWN_STEAM/steamapps/common" "$OWN_STEAM/steamapps/compatdata" "$OWN_STEAM/config"
  local e n f
  for e in "$REAL_STEAM"/*; do
    n=$(basename "$e")
    case $n in steamapps | config | userdata | logs) continue ;; esac
    [[ -e $OWN_STEAM/$n || -L $OWN_STEAM/$n ]] || ln -s "$e" "$OWN_STEAM/$n"
  done
  for f in "$REAL_STEAM"/steamapps/appmanifest_*.acf; do
    n=$(sed -n 's/^[[:space:]]*"installdir"[[:space:]]*"\(.*\)"[[:space:]]*$/\1/p' "$f" | head -1)
    case $n in "ELDEN RING" | Proton* | SteamLinuxRuntime*) ;; *) continue ;; esac
    cp -f "$f" "$OWN_STEAM/steamapps/"
    [[ -L $OWN_STEAM/steamapps/common/$n ]] || ln -s "$REAL_STEAM/steamapps/common/$n" "$OWN_STEAM/steamapps/common/$n"
  done
  [[ -L "$OWN_STEAM/steamapps/common/ELDEN RING" ]] || die "Elden Ring not found in $REAL_STEAM/steamapps"
  printf '"libraryfolders"\n{\n\t"0"\n\t{\n\t\t"path"\t\t"%s"\n\t}\n}\n' "$OWN_STEAM" > "$OWN_STEAM/steamapps/libraryfolders.vdf"
  printf '"InstallConfigStore"\n{\n\t"Software"\n\t{\n\t\t"Valve"\n\t\t{\n\t\t\t"Steam"\n\t\t\t{\n\t\t\t\t"CompatToolMapping"\n\t\t\t\t{\n\t\t\t\t\t"1245620"\n\t\t\t\t\t{\n\t\t\t\t\t\t"name"\t\t"proton_experimental"\n\t\t\t\t\t\t"config"\t\t""\n\t\t\t\t\t\t"priority"\t\t"250"\n\t\t\t\t\t}\n\t\t\t\t}\n\t\t\t}\n\t\t}\n\t}\n}\n' \
    > "$OWN_STEAM/config/config.vdf"
  TEST_PFX=$OWN_STEAM/steamapps/compatdata/1245620/pfx
  proton_dir="$OWN_STEAM/steamapps/common/Proton - Experimental"
  slr_dir="$OWN_STEAM/steamapps/common/SteamLinuxRuntime_4"
  [[ -x $proton_dir/proton && -x $slr_dir/_v2-entry-point ]] \
    || die "this run needs Proton - Experimental and SteamLinuxRuntime_4 installed in Steam"
  # First run: Proton makes the prefix (wineboot only, no game). Steam
  # itself makes the compatdata folder before calling Proton.
  if [[ ! -d $TEST_PFX/drive_c/users/steamuser/AppData/Roaming ]]; then
    mkdir -p "$OWN_STEAM/steamapps/compatdata/1245620"
    # getcompatpath: Proton sets the prefix up, then only translates a path.
    PROTON_VERB=getcompatpath PT=300 proton_run / > "$2" 2>&1 || true
    PT=300 proton_prefix wineboot -u >> "$2" 2>&1 || true
    guard "Proton making the prefix"
    [[ -d $TEST_PFX/drive_c/users/steamuser/AppData/Roaming ]] || die "Proton did not make the test prefix (see $2)"
  fi
  # Proton's steam.exe writes Steam's library list into the prefix, and the
  # setup runs without it: Windows programs (install.exe) find Steam and the
  # game through this one until a game start writes Proton's.
  local apps="$TEST_PFX/drive_c/Program Files (x86)/Steam/steamapps" lib
  if [[ ! -f $apps/libraryfolders.vdf ]]; then
    lib=$(winpath "$OWN_STEAM")
    mkdir -p "$apps"
    printf '"libraryfolders"\n{\n\t"0"\n\t{\n\t\t"path"\t\t"%s"\n\t}\n}\n' "${lib//\\/\\\\}" > "$apps/libraryfolders.vdf"
  fi
}
# Runs a Windows program in the own prefix through Proton, in Steam's
# runtime, as Steam would start the game; stopped after PT seconds if PT
# is set. Only the game is started this way: Proton's steam.exe, in between,
# connects to the running Steam client, which then counts Elden Ring as
# running (the player cannot start theirs until it ends) and syncs the
# player's cloud save afterwards. Everything else goes through proton_prefix.
proton_run() {
  env STEAM_COMPAT_APP_ID=1245620 SteamAppId=1245620 SteamGameId=1245620 \
    STEAM_COMPAT_CLIENT_INSTALL_PATH="$OWN_STEAM" \
    STEAM_COMPAT_DATA_PATH="$OWN_STEAM/steamapps/compatdata/1245620" \
    STEAM_COMPAT_INSTALL_PATH="$OWN_STEAM/steamapps/common/ELDEN RING" \
    STEAM_COMPAT_LIBRARY_PATHS="$OWN_STEAM" STEAM_COMPAT_MOUNTS="/home:" \
    STEAM_COMPAT_TOOL_PATH="$proton_dir:$slr_dir" \
    timeout "${PT:-0}" "$slr_dir/_v2-entry-point" --verb=waitforexitandrun -- \
    "$proton_dir/proton" "${PROTON_VERB:-waitforexitandrun}" "$@"
}
# Prefix work (wineboot, the registry, installers): Wine alone, no steam.exe.
proton_prefix() { PROTON_VERB=runinprefix proton_run "$@"; }
winpath() { printf 'Z:%s' "${1//\//\\}"; }
# No game controllers in the own prefix: a pad on the machine (its sticks,
# or its motion sensors, which Wine offers the game as a pad of their own)
# turns the camera in the test game and can walk the test character. Wine's
# controller driver is told to offer none (its registry key, in the test
# prefix only; the player's prefix is never changed).
no_controllers() {  # <log file>
  grep -q '"DisableHidraw"=dword:00000001' "$TEST_PFX/system.reg" 2> /dev/null && return 0
  local v
  for v in "DisableHidraw 1" "DisableInput 1" "Enable SDL 0"; do
    PT=120 proton_prefix reg add 'HKLM\System\CurrentControlSet\Services\winebus' /v "${v% *}" /t REG_DWORD /d "${v##* }" /f >> "$1" 2>&1 || true
  done
  guard "Wine's controller setting"
  # Wine's server writes the registry out a few seconds after its last program.
  for _ in $(seq 1 60); do
    grep -q '"DisableHidraw"=dword:00000001' "$TEST_PFX/system.reg" 2> /dev/null && return 0
    sleep 0.5
  done
  echo "warning: could not switch game controllers off in the test prefix (see $1)" >&2
}

# Graphics of the own prefix's game: low (most runs only read positions,
# items and places), full for the guide's runs and screenshots
# (TEST_GRAPHICS=full|low overrides). Only ever in an own prefix.
test_graphics() {
  local want=${TEST_GRAPHICS:-$([[ ${GUIDE:-} == 1 ]] && echo full || echo low)}
  local cfg=$TEST_PFX/drive_c/users/steamuser/AppData/Roaming/EldenRing/GraphicsConfig.xml
  case $TEST_PFX in "$OWN_STEAM"/*) ;; *) return 0 ;; esac
  mkdir -p "$(dirname "$cfg")"
  python3 -I - "$cfg" "$want" << 'PY'
import os, re, sys
path, want = sys.argv[1], sys.argv[2]
keys = ["QualitySetting", "TextureQuality", "Antialiasing", "SSAO", "DepthOfField", "MotionBlur",
        "ShadowQuality", "LightingQuality", "EffectsQuality", "ReflectionQuality", "WaterSurfaceQuality",
        "ShadeQuality", "VolumetricEffectQuality", "GIDataQuality", "GrassQuality"]
low = {k: "LOW" for k in keys} | {"DepthOfField": "OFF", "MotionBlur": "OFF", "SSAO": "OFF", "Antialiasing": "OFF"}
if os.path.exists(path):
    text = open(path, "rb").read().decode("utf-16-le").lstrip("\ufeff")
else:
    text = '<?xml version="1.0" encoding="UTF-16"?>\r\n<config></config>\r\n'
def setv(text, k, v):
    if f"<{k}>" in text:
        return re.sub(f"<{k}>[^<]*</{k}>", f"<{k}>{v}</{k}>", text)
    return text.replace("</config>", f"<{k}>{v}</{k}>\r\n</config>")
if want == "low":
    text = setv(text, "Auto-detectBestRenderingSettings", "OFF")
    for k, v in low.items():
        text = setv(text, k, v)
else:
    text = setv(text, "Auto-detectBestRenderingSettings", "ON")
open(path, "wb").write(text.encode("utf-16-le"))
PY
  echo "test graphics: $want" >> "$RUN/prefix-setup.out"
}

# The Windows player's way: me3's own installer, then ours, in the own
# prefix. Outputs in $WIN_OUT; the run folder is where install.exe put the
# mod.
if [[ $WIN_ME3 == 1 ]]; then
  WIN_OUT=$S/win-flow
  ME3_SETUP=$S/dl/me3-windows-0.13.0/me3_installer.exe
  WIN_ZIP=${WIN_ZIP:-$(ls -t "$S"/dist/wayfarers-codex-*[0-9].zip 2> /dev/null | head -1)}
  [[ -f $ME3_SETUP ]] || die "me3_installer.exe not found at $ME3_SETUP (scripts/install-test-windows.sh downloads it)"
  [[ -f $WIN_ZIP ]] || die "no Windows release zip (run scripts/package.sh)"
  rm -rf "$WIN_OUT"
  mkdir -p "$WIN_OUT"
  own_steam "$S/win-steam" "$WIN_OUT/prefix-setup.out"
  LOCALAPP=$TEST_PFX/drive_c/users/steamuser/AppData/Local
  if [[ ! -f $LOCALAPP/Programs/garyttierney/me3/bin/me3.exe ]]; then
    PT=300 proton_prefix "$(winpath "$ME3_SETUP")" /S > "$WIN_OUT/me3-setup.out" 2>&1 || true
    guard "me3_installer.exe"
  fi
  [[ -f $LOCALAPP/Programs/garyttierney/me3/bin/me3.exe ]] || die "me3's installer did not install me3 (see $WIN_OUT/me3-setup.out)"
  if [[ $WIN_MANUAL == 1 ]]; then
    # No installer: the zip unpacked into a folder of the player's own, a
    # fresh one every run (in the test prefix only).
    [[ $TEST_PFX == "$OWN_STEAM"/* ]] || die "the test prefix is not the run's own"
    rm -rf "${TEST_PFX:?}/drive_c/Games"
    python3 -I -c 'import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])' "$WIN_ZIP" "$TEST_PFX/drive_c/Games"
    RUN=$TEST_PFX/drive_c/Games/wayfarers-codex
    WIN_DIR='C:\Games\wayfarers-codex'
    [[ -f $RUN/wayfarers_codex.dll && ! -e $RUN/wayfarers_codex ]] || die "the zip did not unpack into a wayfarers-codex folder"
    # me3's profile folder must hold nothing of ours from an earlier run.
    rm -f "$LOCALAPP"/garyttierney/me3/config/profiles/wayfarers-codex*.me3
  else
    python3 -I -c 'import sys, zipfile; zipfile.ZipFile(sys.argv[1]).extractall(sys.argv[2])' "$WIN_ZIP" "$WIN_OUT/zip"
    WIN_DIR=${WIN_DIR:-}
    WIN_ARGS=(--no-pause)
    if [[ -n $WIN_DIR ]]; then
      # C:\a\b -> <prefix>/drive_c/a/b
      [[ $WIN_DIR == [Cc]:\\* ]] || die "WIN_DIR must be on C:"
      RUN=$TEST_PFX/drive_c/$(printf '%s' "${WIN_DIR:3}" | tr '\\' /)
      WIN_ARGS+=(--dir "$WIN_DIR")
    else
      RUN=$LOCALAPP/WayfarersCodex
      WIN_DIR='C:\users\steamuser\AppData\Local\WayfarersCodex'
    fi
    # Proton gives a Windows program's console output no pipe: install.exe
    # runs from a batch file that sends it to install.out. The folder goes in
    # CODEX_DIR (Wine reads the environment as UTF-8; a batch file's codepage
    # would be a guess).
    printf '@"%s" %s > "%s" 2>&1\r\n@echo exit %%ERRORLEVEL%% >> "%s"\r\n' \
      "$(winpath "$WIN_OUT/zip/wayfarers-codex/install.exe")" \
      "$([[ ${#WIN_ARGS[@]} -gt 1 ]] && echo '--no-pause --dir "%CODEX_DIR%"' || echo --no-pause)" \
      "$(winpath "$WIN_OUT/install.out")" "$(winpath "$WIN_OUT/install.out")" > "$WIN_OUT/install.bat"
    CODEX_DIR=${WIN_ARGS[2]:-} PT=300 proton_prefix cmd.exe /c "$(winpath "$WIN_OUT/install.bat")" > "$WIN_OUT/install-proton.out" 2>&1 || true
    guard "install.exe"
    [[ -f $RUN/wayfarers_codex.dll ]] || die "install.exe did not install the mod (see $WIN_OUT/install.out)"
  fi
  ME3_WIN=$LOCALAPP/Programs/garyttierney/me3/bin/me3.exe
fi

# 1. Build and stage the DLL with the test flags.
mkdir -p "$RUN"
rm -f "$RUN"/wayfarers_codex_autoload.hold "$RUN"/wayfarers_codex.log "$RUN"/wayfarers_codex_selftest.json "$RUN"/wayfarers_codex_tour.json \
  "$RUN"/*.out "$RUN"/wayfarers_codex_warp.txt "$RUN"/wayfarers_codex_tour.txt \
  "$RUN"/wayfarers_codex_selftest.enable "$RUN"/tour_*.png "$RUN"/page.png "$RUN"/page.txt \
  "$RUN"/wayfarers_codex_fake_version.txt "$RUN"/wayfarers_codex_map_source.txt \
  "$RUN"/wayfarers_codex_walk.txt "$RUN"/wayfarers_codex_walk.json "$RUN"/walk_*.png \
  "$RUN"/wayfarers_codex_guide.txt "$RUN"/wayfarers_codex_guidetest.json "$RUN"/guide_*.png \
  "$RUN"/gates_*.png "$RUN"/page-gates-* "$RUN"/gates-trace.jsonl \
  "$RUN"/guide_*.json "$RUN"/tour_game_*.png \
  "$RUN"/wayfarers_codex_pickup.txt "$RUN"/wayfarers_codex_pickup.json "$RUN"/page-items*.png \
  "$RUN"/wayfarers_codex_gather.txt "$RUN"/wayfarers_codex_gather.json \
  "$RUN"/wayfarers_codex_defeat.txt "$RUN"/wayfarers_codex_defeat.json "$RUN"/page-places-boss.png \
  "$RUN"/wayfarers_codex_lang.txt "$RUN"/wayfarers_codex_port.txt \
  "$RUN"/wayfarers_codex_textdiff.enable "$RUN"/wayfarers_codex_death.enable \
  "$RUN"/wayfarers_codex_travel_test.enable "$RUN"/wayfarers_codex_travel_cmd.txt \
  "$RUN"/wayfarers_codex_kills.txt "$RUN"/wayfarers_codex_killtest.json \
  "$RUN"/wayfarers_codex_frame.txt "$RUN"/wayfarers_codex_frame.json \
  "$RUN"/wayfarers_codex_autoload.hold.stop \
  "$RUN"/wayfarers_codex_frame_samples.jsonl "$RUN"/page-frame.png "$RUN"/page-frame.txt \
  "$RUN"/wayfarers_codex_notice.enable "$RUN"/notice_*.png "$RUN"/notice.out
rm -rf "$RUN/map-source-broken"
[[ -n ${ITEM_LANG:-} ]] && echo "$ITEM_LANG" > "$RUN/wayfarers_codex_lang.txt"
[[ $PORT != 47811 ]] && echo "$PORT" > "$RUN/wayfarers_codex_port.txt"
[[ ${TEXT_DIFF:-0} == 1 ]] && touch "$RUN/wayfarers_codex_textdiff.enable"
[[ ${NOTICE:-0} == 1 ]] && touch "$RUN/wayfarers_codex_notice.enable"
# The single icons are cut anew, so the run sees one cut and then kept.
[[ $ITEM_DETAILS == 1 ]] && rm -rf "${RUN:?}/wayfarers_codex/icons/one"
rm -f "$RUN/wayfarers_codex_quests_log.enable" "$RUN"/quests*.out "$RUN"/page-quests.png "$RUN"/page-quests.txt
[[ $QUESTS == 1 ]] && touch "$RUN/wayfarers_codex_quests_log.enable"
if [[ ${FRESH_ITEMS:-0} == 1 ]]; then
  rm -f "$RUN/wayfarers_codex/items.json" "$RUN/wayfarers_codex/items.json.partial"
  rm -f "$RUN/wayfarers_codex/details.json" "$RUN/wayfarers_codex/details.json.partial"
  rm -rf "${RUN:?}/wayfarers_codex/icons"
fi
if [[ ${FRESH_PLACES:-0} == 1 ]]; then
  rm -f "$RUN/wayfarers_codex/places.json" "$RUN/wayfarers_codex/places.json.partial"
  rm -rf "${RUN:?}/wayfarers_codex/symbols" "${RUN:?}/wayfarers_codex/symbols.partial"
fi
if [[ ${FRESH_MAP:-0} == 1 ]]; then
  for m in map map-underground map-dlc; do
    rm -rf "${RUN:?}/wayfarers_codex/$m" "$RUN/wayfarers_codex/$m.partial"
  done
fi
trial_features=(--features game-tests)
if [[ ${WALK_TRIAL_GUARD:-0} == 1 ]]; then
  [[ $STAGE_DLL == 1 && $ERSC == 0 && $WALK == 1 && ${WALK_TRIALS:-0} == 1 && -n ${CODEX_SLOT:-} ]] || die "protected trials require a test build in an isolated offline WALK slot"
  trial_features=(--features game-tests,walk-trial-guard)
fi
if [[ $STAGE_DLL == 1 ]]; then
  cargo build -q -p codex-dll "${trial_features[@]}" --release --target $WIN --manifest-path "$ROOT/Cargo.toml"
  cp "$CARGO_TARGET_DIR/$WIN/release/wayfarers_codex.dll" "$RUN/"
fi
[[ -f $RUN/wayfarers_codex.dll ]] || die "no wayfarers_codex.dll in $RUN"
touch "$RUN/wayfarers_codex_autoload.enable"
# The autoload presses only what the save gate below allows.
: > "$RUN/wayfarers_codex_autoload.hold"
# Routes, markers, LAN setting and devices: the test's own data folder,
# fresh every run (LAN access off unless LAN=1).
[[ -d $RUN/wayfarers_codex ]] && chmod u+w "$RUN/wayfarers_codex"
rm -rf "$RUN/wayfarers_codex/routes" "$RUN/wayfarers_codex/markers.json" "$RUN/wayfarers_codex/state.json" \
  "$RUN/wayfarers_codex/config.toml" "$RUN/wayfarers_codex/devices.json" "$RUN/lan.out" "$RUN"/lan-*
if [[ $LAN == 1 ]]; then
  mkdir -p "$RUN/wayfarers_codex"
  printf '[lan]\nenabled = true\n' > "$RUN/wayfarers_codex/config.toml"
fi
# FOLLOW_MODS=0: the page's switch off, as saved in config.toml.
if [[ ${FOLLOW_MODS:-1} == 0 ]]; then
  mkdir -p "$RUN/wayfarers_codex"
  printf '[items]\nfollow_mods = false\n' >> "$RUN/wayfarers_codex/config.toml"
fi
# The explored maps are kept from run to run (the restart check): the last
# EXPLORED=1 run's, from any slot, then what is there before this run.
EXPLORED_LAST=${CODEX_SLOT_SHARED:-$S}/explored-last
rm -f "$RUN/explored.out" "$RUN/explored-api.json"
if [[ $EXPLORED == 1 && -d $EXPLORED_LAST ]]; then
  mkdir -p "$RUN/wayfarers_codex/explored"
  cp "$EXPLORED_LAST"/*.json "$RUN/wayfarers_codex/explored/" 2> /dev/null || true
fi
python3 -I - "$RUN/wayfarers_codex/explored" "$RUN/explored-before.json" << 'PY'
import json, os, sys
out = {}
d = sys.argv[1]
for f in sorted(os.listdir(d)) if os.path.isdir(d) else []:
    if f.endswith(".json"):
        try:
            out[f[:-5]] = json.load(open(os.path.join(d, f)))["maps"]
        except Exception as e:
            out[f[:-5]] = {"error": str(e)}
json.dump(out, open(sys.argv[2], "w"))
PY
if [[ $READONLY == 1 ]]; then
  # A data folder the game cannot write to (as under Program Files): no
  # map, no routes. Writable again when the run ends.
  [[ -d $RUN/wayfarers_codex ]] && chmod -R u+w "$RUN/wayfarers_codex"
  rm -rf "$RUN/wayfarers_codex"
  mkdir -p "$RUN/wayfarers_codex"
  chmod 555 "$RUN/wayfarers_codex"
fi
if [[ $TOUR == 1 ]]; then
  echo "$TOUR_GRACES" > "$RUN/wayfarers_codex_tour.txt"
  # The route: the tour's graces in tour order, with a decoy in Caelid
  # (never visited) third. Expected: every grace reached, the decoy
  # skipped when the grace after it is reached.
  mkdir -p "$RUN/wayfarers_codex/routes"
  python3 -I - "$RUN/wayfarers_codex" $TOUR_GRACES << PY
import json, sys
px = {$(for g in "${!GRACE_PX[@]}"; do set -- ${GRACE_PX[$g]}; printf '%s: ("%s", %s, %s), ' "$g" "$1" "$2" "$3"; done)}
out, graces = sys.argv[1], sys.argv[2:]
wps = [{"name": f"grace {g}", "map": px[int(g)][0], "x": px[int(g)][1], "y": px[int(g)][2]}
       for g in graces if int(g) in px]
wps.insert(min(2, len(wps)), {"name": "decoy (never visited)", "map": "overworld", "x": 8200, "y": 6400})
route = {"format": "wayfarers-codex-route", "version": 1, "name": "Tour check", "radius_m": 30, "waypoints": wps}
json.dump(route, open(f"{out}/routes/tour-check.json", "w"), indent=1)
json.dump({"active": "tour-check"}, open(f"{out}/state.json", "w"))
PY
elif [[ $WALK == 1 ]]; then
  # What the page shows while a case walks inside a small dungeon (stage
  # 42): its plan, the floor, the dot and where the player is inside.
  rm -rf "$RUN"/walk_plan_* "$RUN"/brave-plan-*
  plan_probes=()
  PLAN_PROBE='JSON.stringify((() => { const D = window.codexDungeon, s = D && D.shown(), p = typeof latest === "undefined" ? null : latest;
    return { t: Date.now(), plans: D && D.dg.status ? D.dg.status.state : null, n: D && D.dg.status && D.dg.status.dungeons ? Object.keys(D.dg.status.dungeons).length : 0,
      shown: s ? { id: s.id, floor: s.floor, floors: s.plan.floors.length } : null, at: D ? D.playerAt() : null,
      block: p ? p.block : null, inside: p && p.inside ? [p.inside.x, p.inside.y, p.global ? p.global.y : null] : null,
      dot: map.hasLayer(marker) ? [marker.getLatLng().lng, -marker.getLatLng().lat] : null,
      img: !!document.querySelector(".leaflet-dungeon-pane img.dungeon-floor"),
      bar: $("dungeon-bar").hidden ? null : $("dungeon-name").textContent + " | " + $("dungeon-floor-label").textContent }; })())'
  # The cases for the DLL (label grace x y), and a route through their
  # targets so the page draws the path being walked (reached within 90 m:
  # a path ends at the walkable point nearest its target).
  # Optional start=x,y,h puts the player on this floor within the grace's block.
  # Words with `=` (stage 57: `flags=+id,-id` set before the case's
  # warp, `expect=<min>-<max>` metres of path) go to the DLL as they are.
  awk '{$3 = ""; print}' <<< "$WALK_CASES" > "$RUN/wayfarers_codex_walk.txt"
  # First, on the first case's path: how the path follows a character
  # that leaves it (WALK_STRAY=0: not).
  [[ ${WALK_STRAY:-1} == 1 ]] && echo stray >> "$RUN/wayfarers_codex_walk.txt"
  mkdir -p "$RUN/wayfarers_codex/routes"
  python3 -I - "$RUN/wayfarers_codex" << PY
import json, sys
out = sys.argv[1]
cases = [[w for w in l.split() if "=" not in w] for l in '''$WALK_CASES'''.splitlines() if l.strip()]
wps = [{"name": c[0], "map": c[2], "x": float(c[3]), "y": float(c[4]), **({"h": float(c[5])} if len(c) > 5 else {})}
       for c in cases]
route = {"format": "wayfarers-codex-route", "version": 1, "name": "Walk test", "radius_m": 90, "waypoints": wps}
json.dump(route, open(f"{out}/routes/walk-test.json", "w"), indent=1)
json.dump({"active": "walk-test"}, open(f"{out}/state.json", "w"))
PY
  # Both modes: the guide's phases follow the walk cases in the same game.
  if [[ $GUIDE == 1 ]]; then
    echo "${GUIDE_SPIKES:-}" > "$RUN/wayfarers_codex_guide.txt"
    [[ -n $OWN_SCRIPT ]] && touch "$RUN/wayfarers_codex_travel_test.enable"
    [[ -n $PICKUP_ASKED ]] && echo "$PICKUP_ASKED" > "$RUN/wayfarers_codex_pickup.txt"
  fi
elif [[ $GUIDE == 1 ]]; then
  # The guide checks after the warp, on a route of their own (the run
  # folder's routes are left as they are; the checks add theirs).
  [[ -n $WARP ]] && echo "$WARP" > "$RUN/wayfarers_codex_warp.txt"
  # The first checks are of the drawn guide: start in that style (the
  # default is the grace light, and a run before may have left another).
  mkdir -p "$RUN/wayfarers_codex"
  if grep -q '^style = ' "$RUN/wayfarers_codex/config.toml" 2> /dev/null; then
    sed -i 's/^style = .*/style = "drawn"/' "$RUN/wayfarers_codex/config.toml"
  elif [[ ! -e $RUN/wayfarers_codex/config.toml ]]; then
    printf '[guide]\nstyle = "drawn"\n' > "$RUN/wayfarers_codex/config.toml"
  fi
  { [[ -n $WARP ]] && echo "place ${WARP%% *}"; [[ ${GUIDE_CHECKS:-1} == 1 ]] && echo checks; echo rays
    [[ ${GUIDE_GRACE:-1} == 1 ]] && echo grace
    echo "${GUIDE_SPIKES:-}"; } \
    > "$RUN/wayfarers_codex_guide.txt"
elif [[ $FRAME == 1 ]]; then
  [[ -n $WARP ]] && echo "$WARP" > "$RUN/wayfarers_codex_warp.txt"
  echo "$FRAME_STEPS" > "$RUN/wayfarers_codex_frame.txt"
elif [[ $UNSUPPORTED == 1 ]]; then
  # An unknown game version, and game files the map cannot be built from:
  # an executable without the archive keys and archives of noise. Nothing
  # from the game is copied.
  echo "9.9.9.9" > "$RUN/wayfarers_codex_fake_version.txt"
  mkdir -p "$RUN/map-source-broken"
  head -c 65536 /dev/urandom > "$RUN/map-source-broken/eldenring.exe"
  head -c 65536 /dev/urandom > "$RUN/map-source-broken/Data0.bhd"
  head -c 65536 /dev/urandom > "$RUN/map-source-broken/Data0.bdt"
  echo "map-source-broken" > "$RUN/wayfarers_codex_map_source.txt"
else
  touch "$RUN/wayfarers_codex_selftest.enable"
  [[ -n $WARP ]] && echo "$WARP" > "$RUN/wayfarers_codex_warp.txt"
  [[ $TOUCH == 1 ]] && echo "$PICKUP" > "$RUN/wayfarers_codex_pickup.txt"
  [[ $TRAVEL == 1 ]] && touch "$RUN/wayfarers_codex_travel_test.enable"
  [[ $GATHER == 1 ]] && printf '%s\nfar %s\nback %s\n' "$GATHER_PICKUPS" "$GATHER_FAR" "$GATHER_BACK" > "$RUN/wayfarers_codex_gather.txt"
  [[ $PLACES == 1 && -n ${CODEX_SLOT:-} ]] && echo "$DEFEAT" > "$RUN/wayfarers_codex_defeat.txt"
  if [[ $LOGBOOK == 1 && -n ${CODEX_SLOT:-} ]]; then
    touch "$RUN/wayfarers_codex_death.enable"
    # The slot keeps its mod folder between runs: this run's logbook starts anew.
    rm -rf "${RUN:?}/wayfarers_codex/logbook"
  fi
  if [[ $DEATH == 1 ]]; then
    # Walks 12 m from where the self-test leaves it, dies there, and warps
    # back there after the respawn (which is off the open map).
    if [[ -n $DEATH_IN ]]; then
      # Stage 50c: the death waits for the run's go (after the travel to
      # the respawn's grace), at the point it names; no warp back. The
      # travel test's commands light the grace in the run's save copy.
      echo "0 wait stay" > "$RUN/wayfarers_codex_death.enable"
      touch "$RUN/wayfarers_codex_travel_test.enable"
    else
      echo 12 > "$RUN/wayfarers_codex_death.enable"
    fi
    # Two waypoints away from the spawn, so nothing is reached by itself;
    # a 5 m reach keeps the death's apart from the respawn's place.
    mkdir -p "$RUN/wayfarers_codex/routes"
    python3 -I - "$RUN/wayfarers_codex" << 'PY'
import json, sys
out = sys.argv[1]
w = [dict(id=i + 1, name=n, x=x, y=y, map="overworld") for i, (n, x, y) in
     enumerate([("first", 3000.0, 6500.0), ("second", 3000.0, 6300.0)])]
json.dump(dict(format="wayfarers-codex-route", version=1, name="Death check", radius_m=5, waypoints=w),
          open(f"{out}/routes/death-check.json", "w"), indent=1)
json.dump(dict(active="death-check"), open(f"{out}/state.json", "w"))
PY
  fi
  if [[ $KILLS == 1 ]]; then
    echo "kills" > "$RUN/wayfarers_codex_kills.txt"
    # The run's own logbook starts anew: the counts are this run's.
    rm -rf "${RUN:?}/wayfarers_codex/logbook"
  fi
fi
# A release DLL beside every kind of test flag: it must ignore them all.
KEYS_ARGS=()
if [[ $RELEASE_DLL == 1 ]]; then
  python3 -I "$ROOT/scripts/check-release.py" --dll "$RUN/wayfarers_codex.dll" || die "the DLL in $RUN is not a release build"
  echo 9.9.9.9 > "$RUN/wayfarers_codex_fake_version.txt"
  echo 47899 > "$RUN/wayfarers_codex_port.txt"
  echo japanese > "$RUN/wayfarers_codex_lang.txt"
  echo no-such-folder > "$RUN/wayfarers_codex_map_source.txt"
  touch "$RUN/wayfarers_codex_travel_test.enable" "$RUN/wayfarers_codex_quests_log.enable"
  echo "interact" > "$RUN/wayfarers_codex_travel_cmd.txt"
  # The key presses: a DLL of the test's own, outside the mod's folder.
  mkdir -p "$S/test-keys"
  x86_64-w64-mingw32-gcc -O1 -shared -o "$S/test-keys/test_keys.dll" "$ROOT/scripts/test-keys.c" -luser32
  rm -f "$RUN/wayfarers_codex_autoload.hold.stop"
  export CODEX_TEST_KEYS="Z:$RUN/wayfarers_codex_autoload.hold"
  KEYS_ARGS=(-n "$S/test-keys/test_keys.dll")
  [[ $WIN_ME3 == 1 ]] && KEYS_ARGS=(-n "$(winpath "$S/test-keys/test_keys.dll")")
fi
NATIVES="[[natives]]
path = 'wayfarers_codex.dll'"
if [[ $ERSC == 1 ]]; then
  [[ -f $ERSC_SRC/ersc.dll ]] || die "Seamless Co-op not found in $ERSC_SRC"
  # A fresh copy every run; only the copy's settings are changed: its own
  # save file extension (see ERSC_EXT), a password so it does not ask, no
  # splash screens, muted.
  rm -rf "$RUN/SeamlessCoop"
  # -L: ERSC_SRC may be a link (the scratch's SeamlessCoop); the copy must
  # be files, so that the edit below never reaches the original.
  cp -rL "$ERSC_SRC" "$RUN/SeamlessCoop"
  sed -i -e "s/^save_file_extension *=.*/save_file_extension = $ERSC_EXT/" \
    -e 's/^cooppassword *=.*/cooppassword = codextest/' \
    -e 's/^skip_splash_screens *=.*/skip_splash_screens = 1/' \
    -e 's/^default_boot_master_volume *=.*/default_boot_master_volume = 0/' \
    "$RUN/SeamlessCoop/ersc_settings.ini"
  grep -q "^save_file_extension = $ERSC_EXT\$" "$RUN/SeamlessCoop/ersc_settings.ini" \
    || die "could not set Seamless Co-op's save file extension in the test copy"
  # Seamless Co-op first, as the release's co-op profile does.
  NATIVES="[[natives]]
path = 'SeamlessCoop/ersc.dll'

$NATIVES"
fi
PACKAGES=""
if [[ -n $MODS ]]; then
  # The mod's files reach the game through me3, as a player's would.
  PACKAGES="[[packages]]
id = 'test-mod'
path = '$MODS'
"
fi
cat > "$RUN/test.me3" << EOF
profileVersion = "v1"
savefile = "$TEST_SAVE"

[[supports]]
game = "eldenring"

$NATIVES

$PACKAGES
EOF
LAUNCH_PROFILE=$RUN/test.me3
SAVE_ARGS=()
if [[ -n $PROFILE ]]; then
  LAUNCH_PROFILE=$PROFILE
  SAVE_ARGS=(--savefile "$TEST_SAVE")
fi

# The game's save folder, read only: file names, sizes and change times
# before and after the run show which saves the run wrote (the player's own
# must not change). The folder's per-account name is never printed.
SAVES_GLOB="$REAL_STEAM/steamapps/compatdata/1245620/pfx/drive_c/users/steamuser/AppData/Roaming/EldenRing"
# Test runs of the save check only: watch a scratch copy of the folder
# instead, and write into it as the player's game would. The game itself
# never sees it, so only with a prefix of the run's own.
if [[ -n ${CODEX_SAVES_DIR:-} ]]; then
  [[ $OWN_PREFIX == 1 ]] || die "CODEX_SAVES_DIR works only for a run with a prefix of its own (scripts/game-slot.sh)"
  SAVES_GLOB=$CODEX_SAVES_DIR
fi
# The test save (me3's `savefile`) sits in the player's save folder beside
# their own saves. A fresh setup has none: it is made once from the
# snapshot $S/test-save/$TEST_SAVE (a character kept for tests), as a new
# file only, never over one. Runs in a game slot read the snapshot only.
if [[ -z ${CODEX_SLOT:-} && -z ${CODEX_SAVES_DIR:-} ]]; then
  have=0 accounts=()
  for d in "$SAVES_GLOB"/*/; do
    [[ -d $d ]] || continue
    accounts+=("$d")
    [[ -f $d$TEST_SAVE ]] && have=$((have + 1))
  done
  if [[ $have == 0 ]]; then
    [[ -f $S/test-save/$TEST_SAVE ]] || die "no test save: put a save for tests at $S/test-save/$TEST_SAVE (docs/testing.md)"
    [[ ${#accounts[@]} == 1 ]] || die "the test save is in no save folder, and there are ${#accounts[@]} under $SAVES_GLOB: copy $S/test-save/$TEST_SAVE into the one the game uses"
    cp -n "$S/test-save/$TEST_SAVE" "${accounts[0]}$TEST_SAVE" && [[ -f ${accounts[0]}$TEST_SAVE ]] \
      || die "could not make the test save from $S/test-save/$TEST_SAVE"
    echo "run-test: made the test save $TEST_SAVE from the snapshot in $S/test-save" >&2
  fi
fi
# Whether the player's own game ran beside this run (or was allowed to): its
# writes into the real save folder are then not the run's (save-gate.py).
# Only a run with a prefix of its own may be beside it.
OWNER_SEEN=${CODEX_BESIDE_OWNER:-0}
owner_note() {
  [[ $OWNER_SEEN == 1 || $OWN_PREFIX != 1 ]] && return 0
  [[ -z $(owner_games) ]] || OWNER_SEEN=1
}
owner_note
save_snapshot() {
  local d
  for d in "$SAVES_GLOB"/*/; do
    [[ -d $d ]] || continue
    (cd "$d" && find . -maxdepth 1 -type f -printf '%f %s %T@\n' | sort)
  done
}
save_snapshot > "$RUN/saves-before.out"

# Which save files are opened or written during the run (names only).
SAVE_DIRS=()
for d in "$SAVES_GLOB"/*/; do [[ -d $d ]] && SAVE_DIRS+=("$d"); done
[[ ${#SAVE_DIRS[@]} -gt 0 ]] || die "the game's save folder was not found under $SAVES_GLOB"
WATCHERS=()
watch_saves() {  # <out file> <folder>...
  : > "$1"
  python3 -I "$ROOT/scripts/watch-saves.py" "$@" &
  WATCHERS+=($!)
  for _ in $(seq 1 20); do grep -q watching "$1" && break; sleep 0.25; done
}
GS=""
HOLDER=""
finish() {
  [[ -n $GS ]] && stop_ours
  browser_sweep "$S/brave-profile" "$RUN"/brave-plan-*
  kill "${WATCHERS[@]}" 2> /dev/null || true
  [[ -n $HOLDER ]] && { kill "$HOLDER" 2> /dev/null || true; }
  [[ $READONLY == 1 ]] && { chmod 755 "$RUN/wayfarers_codex" || true; }
  desktop_guard_end
  true
}
trap finish EXIT

descendants() {  # all PIDs below $1
  local kids
  kids=$(pgrep -P "$1" || true)
  for k in $kids; do echo "$k"; descendants "$k"; done
}

stop_ours() {
  [[ ${KEEP:-0} == 1 ]] && { echo "KEEP=1: game left running (gamescope pid $GS)"; return; }
  local pids
  pids="$(descendants "$GS") $GS"
  # Wine starts the game under its own server; add every eldenring.exe and
  # wineserver whose parent chain reaches our gamescope.
  for p in $(pgrep -x eldenring.exe; pgrep -x wineserver); do
    local q=$p
    while [[ $q -gt 1 ]]; do
      [[ $q == "$GS" ]] && { pids+=" $p"; break; }
      q=$(ps -o ppid= -p "$q" 2> /dev/null | tr -d ' ') || break
      [[ -n $q ]] || break
    done
  done
  kill -TERM $pids 2> /dev/null || true
  for _ in $(seq 1 20); do
    local alive=0
    for p in $pids; do kill -0 "$p" 2> /dev/null && alive=1; done
    [[ $alive == 0 ]] && break
    sleep 0.5
  done
  kill -KILL $pids 2> /dev/null || true
  for p in $pids; do
    [[ $(ps -o comm= -p "$p" 2> /dev/null) == eldenring.exe ]] && echo "warning: this run's eldenring.exe ($p) is still running"
  done
  true
}

ME3_ARGS=(--windows-binaries-dir "$ME3/bin/win64")
GS_BACKEND=headless
[[ ${SHOW_GAMES:-0} == 1 || -e $S/show-games ]] && GS_BACKEND=wayland
# Beside the owner's game (CODEX_BESIDE_OWNER=1, scripts/slot.sh): never a
# window, 30 frames a second, lowest CPU and disk priority.
GENTLE=()
GS_RATE=()
if [[ ${CODEX_BESIDE_OWNER:-0} == 1 ]]; then
  GS_BACKEND=headless
  GENTLE=(nice -n 19 ionice -c3)
  GS_RATE=(-r 30)
  export VKD3D_FRAME_RATE=30 DXVK_FRAME_RATE=30
fi
# An optional trial first sets up at X,Y,H then uses WASD to approach
# U,V,K. Add trial=X,Y,H,U,V,K to a WALK case and use WALK_TRIALS=1.
# drive=only with WALK_TRIAL_GUARD=1 tests the physical edge even when
# its graph route is unavailable. This never counts as a path success.
# With WALK_TRIAL_GUARD=1, append then=X,Y,H to follow more short
# legs after the same setup. jump=M taps Space (WALK_JUMP_KEY=F for F)
# at M metres along the current leg. Require an actual airborne rise.
# For a straight descent retry, steer=align follows the line with a 1 m
# lookahead and taps movement on legs under 7 m. Keep the exact same
# endpoints, setup, landing and bracketing controls. No input in the air.
# Calibrate on flat ground first. A character with no death still loses
# HP to falls, so bracket each damage check with a known damaging fall.
# No input on the desktop. Keep the trials separate from the stray test.
if [[ $WALK == 1 && ${WALK_TRIALS:-0} == 1 ]]; then
  [[ $GS_BACKEND == headless && ${WALK_STRAY:-1} == 0 ]] || die "controller trials require hidden WALK with WALK_STRAY=0"
  echo controller-trials >> "$RUN/wayfarers_codex_walk.txt"
  if [[ ${WALK_TRIAL_GUARD:-0} == 1 ]]; then
    echo protected-trials >> "$RUN/wayfarers_codex_walk.txt"
    case ${WALK_JUMP_KEY:-Space} in
      Space) ;;
      F) echo jump-on-f >> "$RUN/wayfarers_codex_walk.txt" ;;
      *) die "WALK_JUMP_KEY must be Space or F" ;;
    esac
  fi
fi

launch_game() {  # <me3 log file>: starts the game in gamescope (hidden unless SHOW_GAMES), sets GS
  # A shown game needs the desktop's display back (desktop-guard.sh took
  # it from the script); inside, the game has gamescope's own.
  local shown=()
  [[ $GS_BACKEND == wayland && -n ${CODEX_DESKTOP_WAYLAND:-} ]] \
    && shown=(env "WAYLAND_DISPLAY=$CODEX_DESKTOP_WAYLAND" "DISPLAY=$CODEX_DESKTOP_DISPLAY")
  if [[ $WIN_ME3 == 1 ]]; then
    # The Windows me3.exe in the test prefix, the profile by its name in
    # me3's profile folder, as a Windows player would. Without the
    # installer: the unpacked .me3 file, with the command me3's installer
    # registered for a double-click (me3.exe launch -p "%1"; checked below).
    # Explorer itself is not there to click.
    local open=("$(winpath "$ME3_WIN")" launch --auto-detect -p wayfarers-codex)
    [[ $WIN_MANUAL == 1 ]] && open=("$(winpath "$ME3_WIN")" launch -p "$WIN_DIR\wayfarers-codex.me3")
    open+=("${KEYS_ARGS[@]}")
    "${GENTLE[@]}" "${shown[@]}" gamescope --backend "$GS_BACKEND" -W 1280 -H 720 "${GS_RATE[@]}" -- \
      bash -c "$(declare -f proton_run); $(declare -p OWN_STEAM proton_dir slr_dir); proton_run \"\$@\"" _ \
      "${open[@]}" > "$1" 2>&1 &
  else
    "${GENTLE[@]}" "${shown[@]}" gamescope --backend "$GS_BACKEND" -W 1280 -H 720 "${GS_RATE[@]}" -- \
      "$ME3/bin/me3" "${ME3_ARGS[@]}" \
      launch -p "$LAUNCH_PROFILE" --auto-detect "${SAVE_ARGS[@]}" "${KEYS_ARGS[@]}" > "$1" 2>&1 &
  fi
  GS=$!
}

# The gate below waits for the first save file the game opens in
# GATE_WATCH; it must be GATE_SAVE.
GATE_WATCH=$RUN/saves-watch.out
GATE_SAVE=$TEST_SAVE
if [[ $OWN_PREFIX == 1 ]]; then
  # Seamless Co-op renames the save (ER0000.<save_file_extension>; "sl2" is
  # refused and becomes "co2"), and me3's `savefile` does not follow the
  # rename. So the co-op run gets a Steam folder and Wine prefix of its own
  # (own_steam above); me3 is pointed at it with --steam-dir. The Windows
  # me3 run has its own too (made before step 1). A run in a game slot
  # gets one so that several games can run at once (one game per prefix),
  # with me3's redirect to the test save's copy as usual. The real save
  # folder is watched and must see nothing at all.
  if [[ $ERSC == 1 ]]; then
    own_steam "$S/ersc-steam" "$RUN/prefix-setup.out"
    no_controllers "$RUN/prefix-setup.out"
    test_graphics
    ME3_ARGS=(--steam-dir "$OWN_STEAM" "${ME3_ARGS[@]}")
  elif [[ $WIN_ME3 != 1 ]]; then
    own_steam "$S/slot-steam" "$RUN/prefix-setup.out"
    no_controllers "$RUN/prefix-setup.out"
    test_graphics
    ME3_ARGS=(--steam-dir "$OWN_STEAM" "${ME3_ARGS[@]}")
  fi
  # The test save's copy: under the co-op name, or as the Windows
  # player's ER0000.sl2, in the test prefix's save folder (same account
  # folder name), fresh every run.
  real=()
  for d in "${SAVE_DIRS[@]}"; do [[ -f $d/$TEST_SAVE ]] && real+=("$d"); done
  [[ ${#real[@]} == 1 ]] || die "expected the test save in exactly one save folder, found ${#real[@]}"
  TEST_SAVES="$TEST_PFX/drive_c/users/steamuser/AppData/Roaming/EldenRing/$(basename "${real[0]}")"
  mkdir -p "$TEST_SAVES"
  find "$TEST_SAVES" -maxdepth 1 -type f \( -name 'ER0000.*' -o -name "$TEST_SAVE*" \) -delete
  GATE_SAVE=ER0000.$ERSC_EXT
  [[ $WIN_ME3 == 1 ]] && GATE_SAVE=ER0000.sl2
  [[ $ERSC != 1 && $WIN_ME3 != 1 ]] && GATE_SAVE=$TEST_SAVE
  # In a game slot the copy comes from the snapshot game-slot.sh made while
  # no slot ran: reading the real folder here would show up in the save
  # watch of another slot's run.
  SAVE_SRC=${real[0]}$TEST_SAVE
  if [[ -n ${CODEX_SLOT:-} ]]; then
    SAVE_SRC=$CODEX_SLOT_SHARED/test-save/$TEST_SAVE
    [[ -f $SAVE_SRC ]] || die "no test save snapshot at $SAVE_SRC (start slot runs with scripts/game-slot.sh)"
  fi
  cp "$SAVE_SRC" "$TEST_SAVES/$GATE_SAVE"
  watch_saves "$RUN/test-saves-watch.out" "$TEST_SAVES"
  GATE_WATCH=$RUN/test-saves-watch.out
fi
# Watched from here on: the copy above is the only read of the real folder
# (none in a game slot).
watch_saves "$RUN/saves-watch.out" "${SAVE_DIRS[@]}"

# Another program on the port: a Linux listener on 127.0.0.1:47811 that
# never answers, let go 15 s after the DLL said the port is taken.
if [[ $PORT_BUSY == 1 ]]; then
  python3 -I -c 'import socket, sys, time
s = socket.socket()
# Linux: over connections of earlier runs still in TIME_WAIT, never over
# a listener.
s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
s.bind(("127.0.0.1", int(sys.argv[1])))
s.listen()
print("holding", flush=True)
time.sleep(3600)' "$PORT" > "$RUN/holder.out" 2>&1 &
  HOLDER=$!
  for _ in $(seq 1 20); do grep -q holding "$RUN/holder.out" && break; sleep 0.25; done
  grep -q holding "$RUN/holder.out" || die "could not hold port $PORT for the test (is it in use?)"
  (
    for _ in $(seq 1 600); do
      grep -q 'could not start the server' "$RUN/wayfarers_codex.log" 2> /dev/null && break
      sleep 0.5
    done
    sleep 15
    echo "released after the DLL's message + 15 s at $(date +%s)" >> "$RUN/holder.out"
    kill "$HOLDER" 2> /dev/null
  ) &
fi

# 2. Start the game in a hidden gamescope.
launch_game "$RUN/launch.out"

# The test save, never the player's: me3 writes its launch settings before it
# starts the game; anything but our test save stops the run here.
save_seen=""
if [[ $WIN_ME3 == 1 ]]; then
  # The profile from me3's profile folder has no savefile: the test
  # prefix's ER0000.sl2 is the test save's copy (checked by the gate).
  echo "save file: ER0000.sl2 in the test prefix, a copy of $TEST_SAVE" > "$RUN/save.out"
else
for _ in $(seq 1 60); do
  save_seen=$(sed 's/\x1b\[[0-9;]*m//g' "$RUN/launch.out" 2> /dev/null \
    | grep -o 'savefile: [A-Za-z]*([^)]*)\|savefile: None' | head -1 || true)
  [[ -n $save_seen ]] && break
  kill -0 $GS 2> /dev/null || break
  sleep 0.5
done
[[ $save_seen == "savefile: Some(\"$TEST_SAVE\")" ]] \
  || die "me3 does not use the test save (${save_seen:-no launch settings seen}); game stopped"
echo "save file: $TEST_SAVE (checked in me3's launch settings)" > "$RUN/save.out"
fi

# Before the game may load a save: it opens its save after the first key
# press ("press any button"), and the next press would be "Continue". So
# the autoload is held and allowed one press at a time (every 5 s) while
# scripts/watch-saves.py watches the save folder (read only). The first save
# file the game opens decides: the test save releases the autoload; any
# other save stops the run before the next press, so a player's save is at
# most read, never continued. In the co-op run the real save folder must
# see no save file at all.
# (The unsupported run sends no input: the DLL stays passive.)
save_name_re='\.(sl2|co2|bak|'"$ERSC_EXT"')$'
saves_in() { awk '$2 != "watching" {print $3}' "$1" 2> /dev/null | grep -E "$save_name_re" || true; }
# The real save folder's files the run must stop for.
real_saves_used() {
  owner_note
  python3 -I "$ROOT/scripts/save-gate.py" events "$RUN/saves-watch.out" "$OWNER_SEEN" || echo "(the save check itself failed)"
}
if [[ $UNSUPPORTED != 1 ]]; then
  granted=0
  last_grant=0
  verdict=""
  for _ in $(seq 1 360); do
    kill -0 $GS 2> /dev/null || { verdict="game exited"; break; }
    owner_note
    if [[ $OWN_PREFIX == 1 && -n $(real_saves_used) ]]; then
      verdict="the real save folder was used: $(real_saves_used | head -1)"
      break
    fi
    opened=$(saves_in "$GATE_WATCH" | head -1)
    if [[ -n $opened ]]; then
      if [[ $opened == "$GATE_SAVE" || $opened == "$GATE_SAVE.bak" ]]; then
        verdict="test save"
      else
        verdict="other save: $opened"
      fi
      break
    fi
    if ((SECONDS - last_grant >= 5 && granted < 24)); then
      granted=$((granted + 1))
      echo "$granted" > "$RUN/wayfarers_codex_autoload.hold"
      last_grant=$SECONDS
    fi
    sleep 0.5
  done
  [[ $verdict == "test save" ]] \
    || die "the game did not open the test save first (${verdict:-no save opened after $granted presses}); game stopped"
  sleep 1
  if saves_in "$GATE_WATCH" | grep -vqxE "$GATE_SAVE(\.bak)?"; then
    die "the game opened another save besides the test save; game stopped"
  fi
  if [[ $OWN_PREFIX == 1 ]]; then
    [[ -z $(real_saves_used) ]] || die "the real save folder was used; game stopped"
  fi
  if [[ $GATE_SAVE == "$TEST_SAVE" ]]; then
    sed 's/\x1b\[[0-9;]*m//g' "$RUN/launch.out" | grep -o 'override=.*' | grep -qE "[\\/]$TEST_SAVE$" \
      || die "the test save was opened but me3 logged no redirect to it; game stopped"
    how="me3 redirect"
  else
    how="in the test prefix"
  fi
  rm -f "$RUN/wayfarers_codex_autoload.hold"
  echo "save gate: the first save the game opened was $GATE_SAVE ($how), after $granted allowed presses" >> "$RUN/save.out"
fi

# 3. Follow the run.
api() { curl -s -m 2 -H "Host: localhost:$PORT" "http://127.0.0.1:$PORT$1" || true; }
# Page screenshot while the game runs (headless browser, own profile).
shot() {  # <out.png> <query> [wait ms]
  if [[ -n $PAGE_BROWSER ]] && command -v node > /dev/null; then
    node "$ROOT/scripts/page-shot.mjs" "$PAGE_BROWSER" "$S/brave-profile" \
      "http://localhost:$PORT/$2" "$1" "${3:-4000}" >> "$RUN/brave.out" 2>&1 || true
  fi
}
# Screenshot of the game itself: gamescope's own, from the display our
# gamescope runs (found in its child's environment).
GS_DISPLAY=""
game_shot() {  # <out.png>
  command -v gamescopectl > /dev/null || return 0
  if [[ -z $GS_DISPLAY ]]; then
    local p
    for p in $(descendants "$GS"); do
      GS_DISPLAY=$(tr '\0' '\n' < "/proc/$p/environ" 2> /dev/null | sed -n 's/^GAMESCOPE_WAYLAND_DISPLAY=//p' | head -1)
      [[ -n $GS_DISPLAY ]] && break
    done
  fi
  [[ -n $GS_DISPLAY ]] || { echo "no gamescope display found for the screenshot" >> "$RUN/shots.out"; return 0; }
  rm -f "$1"
  GAMESCOPE_WAYLAND_DISPLAY=$GS_DISPLAY gamescopectl screenshot "$1" >> "$RUN/shots.out" 2>&1 || true
  for _ in $(seq 1 20); do [[ -s $1 ]] && break; sleep 0.25; done
  [[ -s $1 ]] || echo "screenshot $1 not written" >> "$RUN/shots.out"
}
field() {  # <name>: a top-level field of the JSON on stdin
  python3 -I -c 'import json,sys
try: r=json.load(sys.stdin) or {}
except Exception: r={}
print(r.get(sys.argv[1], ""))' "$1"
}
# The page's view of the items: the event stream, recorded with times.
SSE_PID=""
if [[ $TOUCH == 1 ]]; then
  : > "$RUN/items-events.out"
  python3 -I "$ROOT/scripts/sse-record.py" $PORT "$RUN/items-events.out" items picked &
  SSE_PID=$!
fi
items_state() { api /api/items | field state; }
# Walk cases and guide phases in one game: what follows the cases.
FOLLOW_PID=""
walk_over=0
if [[ $WALK == 1 && $GUIDE == 1 ]]; then
  GS_PID=$GS python3 -I "$ROOT/scripts/${OWN_SCRIPT:-walk-guide.py}" "$PORT" "$RUN" > "$RUN/walk-guide.out" 2>&1 &
  FOLLOW_PID=$!
fi
start=$(date +%s)
last=""
shot_done=""
shot2_done=""
: > "$RUN/status.out"
result="timeout"
while (($(date +%s) - start < TIMEOUT_S)); do
  kill -0 $GS 2> /dev/null || { result="game exited"; break; }
  owner_note
  st=$(api /api/position | python3 -I -c 'import json,sys
try: p=json.load(sys.stdin)
except Exception: print("down"); raise SystemExit
print(p["status"], p["block"], p["frame"])' 2> /dev/null || echo down)
  map_json=$(api /api/map)
  map_state=$(field state <<< "$map_json")
  # Every map's state: overworld=ready underground=building dlc=absent.
  maps_state=$(python3 -I -c 'import json,sys
try: m=json.load(sys.stdin).get("maps") or {}
except Exception: m={}
print(" ".join(k + "=" + str(v.get("state")) for k, v in m.items()))' <<< "$map_json")
  # The walking paths' state (built after the maps).
  paths_state=$(api /api/path | python3 -I -c 'import json,sys
try: print(json.load(sys.stdin)["status"]["state"])
except Exception: print("down")')
  st="$st | map $map_state ($maps_state) | paths $paths_state | items $(items_state)"
  # A mod package: the game's own view right after the moved item's pickup
  # (its popup shows the mod's name and picture).
  if [[ -n $MODS && -z ${mods_shot:-} ]] && api /api/pickup | grep -q '"finished": true'; then
    game_shot "$RUN/mods-game-pickup.png"
    mods_shot=1
  fi
  # The banner shows for a few seconds after the game takes the line.
  if [[ ${NOTICE:-0} == 1 && -z ${notice_shot:-} ]] && grep -q "guide notice: queued" "$RUN/wayfarers_codex.log" 2>/dev/null; then
    for i in 1 2 3 4; do game_shot "$RUN/notice_$i.png"; sleep 1.5; done
    grep "guide: \|guide notice" "$RUN/wayfarers_codex.log" > "$RUN/notice.out"
    notice_shot=1
  fi
  if [[ $st != "$last" ]]; then
    printf '%4ss  %s\n' $(($(date +%s) - start)) "$st" >> "$RUN/status.out"
    last=$st
  fi
  if [[ $TOUR == 1 ]]; then
    tour=$(api /api/tour)
    phase=$(field phase <<< "$tour")
    current=$(field current <<< "$tour")
    if [[ $phase == dwell && $current != "$shot_done" ]]; then
      nn=$(printf %02d "$current")
      # The page first: the game is still fading in from the loading
      # screen for the first seconds of the dwell.
      shot "$RUN/tour_$nn.png" "?zoom=0" 2500
      game_shot "$RUN/tour_game_$nn.png"
      api /api/guide > "$RUN/guide_$nn.json"
      # The walking path from this grace to the route's next waypoint.
      api /api/path | python3 -I -c 'import json,sys
try: v=json.load(sys.stdin)
except Exception: raise SystemExit
v["place"]=int(sys.argv[1]); print(json.dumps(v))' "$current" >> "$RUN/paths.out"
      shot_done=$current
    fi
    if [[ $(field finished <<< "$tour") == True ]]; then
      result="tour finished"
      break
    fi
  elif [[ $WALK == 1 && $walk_over == 0 ]]; then
    walk=$(api /api/walk)
    wphase=$(field phase <<< "$walk")
    wcase=$(field current <<< "$walk")
    wfail=$(field failures <<< "$walk")
    # The path drawn, once per case; each failed point (at most 12).
    if [[ $wphase == point && $wcase != "${walk_case_shot:-}" ]]; then
      shot "$RUN/walk_case_$(printf %02d "$wcase").png" "?zoom=-1" 2500
      game_shot "$RUN/walk_game_$(printf %02d "$wcase").png"
      walk_case_shot=$wcase
      # A case inside a small dungeon (stage 42): the page watched while
      # the character is put along the path in it (walk_plan_*.probe.jsonl).
      label=$(sed -n "$((wcase + 1))p" <<< "$WALK_CASES" | awk '{print $1}')
      if [[ $label == ${WALK_PLAN_CASES:-stormfoot-*} ]] && [[ -n $PAGE_BROWSER ]]; then
        PAGE_SHOT_PROBE=$PLAN_PROBE PAGE_SHOT_PROBE_S=${WALK_PLAN_S:-60} node "$ROOT/scripts/page-shot.mjs" "$PAGE_BROWSER" "$RUN/brave-plan-$wcase" \
          "http://localhost:$PORT/?zoom=1" "$RUN/walk_plan_$(printf %02d "$wcase")_$label.png" 3000 >> "$RUN/brave.out" 2>&1 &
        plan_probes+=($!)
      fi
    fi
    if [[ $wphase == failed && ${wfail:-0} != "${walk_fail_shot:-0}" && ${wfail:-0} -le 12 ]]; then
      shot "$RUN/walk_fail_$(printf %02d "$wfail").png" "?zoom=0" 2000
      walk_fail_shot=$wfail
    fi
    if [[ $(field finished <<< "$walk") == True ]]; then
      result="walk finished"
      [[ $GUIDE == 1 ]] || break
      walk_over=1
    fi
  elif [[ $GUIDE == 1 && -n $OWN_SCRIPT ]]; then
    # The script follows the phases, takes the pictures and ends the run.
    if ! kill -0 "$FOLLOW_PID" 2> /dev/null; then
      result="$OWN_SCRIPT finished"
      break
    fi
  elif [[ $GUIDE == 1 ]]; then
    gt=$(api /api/guidetest)
    gphase=$(field phase <<< "$gt")
    if [[ -n $gphase && $gphase != "$shot_done" && $(field frames <<< "$gt") -ge 150 ]]; then
      game_shot "$RUN/guide_$gphase.png"
      [[ $gphase == ahead ]] && shot "$RUN/page-guide.png" "?zoom=0" 2500
      if [[ -n $FOLLOW_PID && $gphase == lift_* ]] && [[ -n $PAGE_BROWSER ]]; then
        node "$ROOT/scripts/page-shot.mjs" "$PAGE_BROWSER" "$S/brave-profile" "http://localhost:$PORT/?zoom=1" \
          "$RUN/page-$gphase.png" 3000 "$RUN/page-$gphase.txt" >> "$RUN/brave.out" 2>&1 || true
      fi
      shot_done=$gphase
    fi
    # The game's light effects pulse: a second look at the spike phases.
    if [[ $gphase == @(fx|grace|pause)* && $gphase != "$shot2_done" && $(field frames <<< "$gt") -ge 290 ]]; then
      game_shot "$RUN/guide_${gphase}_b.png"
      shot2_done=$gphase
    fi
    # A look of the grace light: a row of screenshots once its rays stand
    # (they pulse; scripts/ray-contrast.py compares the rows).
    # A "burst" phase: ten shots, to see whether a frame differs from the next.
    if [[ $gphase == @(look|burst)* && $gphase != "${burst_done:-}" && $(field frames <<< "$gt") -ge 240 ]]; then
      for i in $(seq 1 "$([[ $gphase == burst* ]] && echo 10 || echo 5)"); do
        game_shot "$RUN/guide_${gphase}_s$i.png"
        sleep 0.3
      done
      burst_done=$gphase
    fi
    # A walk: every stop, once the character stands there.
    gstop=$(field shot <<< "$gt")
    if [[ -n $gstop && $gstop != "${stop_done:-}" ]]; then
      game_shot "$RUN/guide_$gstop.png"
      stop_done=$gstop
    fi
    if [[ $(field done <<< "$gt") == True ]]; then
      # Then the pickup and what it ticks off, seen by walk-guide.py.
      [[ -n $FOLLOW_PID ]] && { timeout 120 tail --pid="$FOLLOW_PID" -f /dev/null || true; }
      sleep 2
      result="guide checks finished"
      break
    fi
  elif [[ $FRAME == 1 ]]; then
    if [[ $(api /api/frametest | field finished) == True ]] \
      && { [[ $QUESTS != 1 ]] || [[ ! $(api /api/quests | field state) =~ ^(off|waiting|building)$ ]]; }; then
      sleep 2
      result="frame test finished"
      break
    fi
  elif [[ $UNSUPPORTED == 1 ]]; then
    if [[ $st == unsupported*"| map failed "* ]]; then
      result="unsupported reported"
      break
    fi
  elif [[ $RELEASE_DLL == 1 ]]; then
    # In the world: no more key presses; then everything built.
    if [[ $st == @(tracking|unmapped)* ]]; then
      : > "$RUN/wayfarers_codex_autoload.hold.stop"
      if [[ $map_state == ready && ! $maps_state =~ =(off|building) && $paths_state == ready && $(items_state) == ready ]]; then
        sleep 5
        result="release checked"
        break
      fi
    fi
  elif api /api/selftest | grep -q '"finished": true' && [[ $map_state == ready || $map_state == failed ]] \
    && [[ ! $maps_state =~ =(off|building) ]] && [[ $paths_state != building ]] \
    && [[ ! $(items_state) =~ ^(off|waiting|building)$ ]] \
    && { [[ $(items_state) != ready ]] || grep -qE '^.*icons (ready|failed)|icons: panic' "$RUN/wayfarers_codex.log"; } \
    && { [[ $TOUCH != 1 ]] || api /api/pickup | grep -q '"finished": true'; } \
    && { [[ $GATHER != 1 ]] || api /api/gathertest | grep -q '"finished": true'; } \
    && { [[ ! -f $RUN/wayfarers_codex_defeat.txt ]] || [[ -f $RUN/wayfarers_codex_defeat.json ]]; } \
    && { [[ $PLACES != 1 ]] || [[ ! $(api /api/places | field state) =~ ^(off|waiting|building)$ ]]; }; then
    result="self-test finished"
    break
  fi
  sleep 1
done

# Unknown game version: the game must keep running with the DLL passive,
# the page must say why, and the server must keep working.
unsupported_checks() {
  local out=$RUN/unsupported.out
  : > "$out"
  say() { echo "$*" >> "$out"; }
  pass() { say "$([[ $1 == 1 ]] && echo PASS || echo FAIL)  $2"; }
  local t0=$SECONDS alive=1
  while ((SECONDS - t0 < STAY_S)); do
    if ! kill -0 $GS 2> /dev/null || ! own_game; then
      alive=0
      break
    fi
    sleep 2
  done
  pass "$alive" "game still running ${STAY_S} s after the DLL reported the unknown version"
  local game
  game=$(api /api/game)
  say "/api/game: $game"
  pass "$([[ $(field supported <<< "$game") == False && $(field simulated <<< "$game") == True ]] && grep -q '9.9.9.9' <<< "$game" && echo 1)" \
    "/api/game: not supported, found 9.9.9.9 (simulated by the test flag)"
  pass "$([[ $(api /api/position | field status) == unsupported ]] && echo 1)" "/api/position: unsupported"
  pass "$([[ $(api /api/map | field state) == failed ]] && echo 1)" "/api/map: failed ($(api /api/map | field error))"
  pass "$([[ $(api /api/items | field state) == unsupported ]] && echo 1)" "/api/items: $(api /api/items | field state) (no item list without the game's params)"
  pass "$(! grep -qE 'items: read|params for the item list' "$RUN/wayfarers_codex.log" && echo 1)" "DLL log: no params copied, no flags read"
  local log=$RUN/wayfarers_codex.log
  pass "$(grep -q 'staying passive' "$log" && echo 1)" "DLL log: staying passive"
  pass "$(! grep -q 'frame task registered' "$log" && ! grep -q 'legacy map conversions' "$log" && echo 1)" \
    "DLL log: no frame task registered, no game structures read"
  pass "$(! grep -q 'autoload:' "$log" && echo 1)" "DLL log: no test input sent (autoload not started)"
  # The server keeps working: a route can be made and read back.
  local st
  st=$(curl -s -o /dev/null -w '%{http_code}' -m 3 -H "Host: localhost:$PORT" -H 'Content-Type: application/json' \
    --data '{"name":"Unsupported check"}' "http://127.0.0.1:$PORT/api/routes" || true)
  pass "$([[ $st == 201 || $st == 200 ]] && api /api/data | grep -q 'Unsupported check' && echo 1)" "routes still work (POST $st)"
  # The page, as the player sees it.
  if [[ -n $PAGE_BROWSER ]] && command -v node > /dev/null; then
    node "$ROOT/scripts/page-shot.mjs" "$PAGE_BROWSER" "$S/brave-profile" "http://localhost:$PORT/" \
      "$RUN/page.png" 4000 "$RUN/page.txt" >> "$RUN/brave.out" 2>&1 || true
    pass "$(grep -q 'Unsupported game version' "$RUN/page.txt" && grep -q 'version 9.9.9.9' "$RUN/page.txt" \
      && grep -q '2.7.2.0 (worldwide)' "$RUN/page.txt" && echo 1)" \
      "page: 'Unsupported game version' with the version found and the supported ones"
    pass "$(grep -q 'The map could not be built from your game files' "$RUN/page.txt" && echo 1)" \
      "page: the map build failure is shown"
  else
    say "SKIP  page checks: needs a browser and node"
  fi
  # me3's log: no crash reported.
  pass "$(! sed 's/\x1b\[[0-9;]*m//g' "$RUN/launch.out" | grep -qiE 'panic|crash|exception' && echo 1)" \
    "me3 log: no panic, crash or exception"
  pass "$(kill -0 $GS 2> /dev/null && own_game && echo 1)" "game still running at the end"
}
if [[ $UNSUPPORTED == 1 && $result == "unsupported reported" ]]; then
  unsupported_checks
fi
# A release DLL in the game: it works, and no test flag moves it.
release_checks() {
  local out=$RUN/release.out log=$RUN/wayfarers_codex.log game t
  : > "$out"
  pass() { echo "$([[ $1 == 1 ]] && echo PASS || echo FAIL)  $2" >> "$out"; }
  game=$(api /api/game)
  pass "$([[ $(field supported <<< "$game") == True && $(field simulated <<< "$game") == False ]] && echo 1)" "the game's real version read, not the flag file's: $(field found <<< "$game")"
  pass "$(grep -qF "serving http://127.0.0.1:$PORT/" "$log" && echo 1)" "served on $PORT, not on the flag file's port"
  pass "$([[ $(api /api/position | field status) == @(tracking|unmapped) ]] && echo 1)" "live position: $(api /api/position | field status)"
  pass "$([[ $(api /api/map | field state) == ready && $(items_state) == ready ]] && echo 1)" "map and item list ready"
  for t in selftest tour walk pickup gathertest guidetest frametest; do
    pass "$(! api "/api/$t" | grep -q finished && echo 1)" "/api/$t: no test report"
  done
  pass "$(! grep -qiE 'test flag|self-test|autoload|warp|simulated|TEST_BUILD|travel test|^.{0,20}quest [a-z-]+:' "$log" && echo 1)" "DLL log: no word of a test"
  pass "$([[ -f $RUN/wayfarers_codex_travel_cmd.txt && ! -e $RUN/wayfarers_codex_selftest.json ]] && echo 1)" "the test's command file untouched, no test report written"
  pass "$(! grep -qiE 'msg/jpnjp' "$log" && echo 1)" "the flag file's language not used"
  pass "$(kill -0 $GS 2> /dev/null && own_game && echo 1)" "game still running at the end"
}
if [[ $RELEASE_DLL == 1 ]]; then
  release_checks
fi
# LAN access, from the Linux side through this PC's LAN address (the one
# the DLL found), while the game still runs.
lan_checks() {
  local out=$RUN/lan.out jar=$RUN/lan-cookies.txt
  : > "$out"
  say() { echo "$*" >> "$out"; }
  pass() { say "$([[ $1 == 1 ]] && echo PASS || echo FAIL)  $2"; }
  local view ip lan
  view=$(api /api/lan)
  ip=$(python3 -I -c 'import json,sys
try: print((json.load(sys.stdin)["addresses"] or [""])[0])
except Exception: print("")' <<< "$view")
  if [[ -z $ip ]]; then
    say "FAIL  the DLL found no LAN address (view: ${view:0:200})"
    return
  fi
  lan="http://$ip:$PORT"
  local linux_ip
  linux_ip=$(ip -4 route get 192.0.2.1 2> /dev/null | sed -n 's/.* src \([0-9.]*\).*/\1/p' || true)
  say "LAN address found by the DLL under Wine: $(python3 -I -c 'import json,sys; print(len(json.load(sys.stdin)["addresses"]))' <<< "$view" || true) address(es); first one is Linux's default-route address: $([[ $ip == "$linux_ip" ]] && echo yes || echo no)"
  say "listen error: $(field listen_error <<< "$view")"
  code() { curl -s -o /dev/null -w '%{http_code}' -m 3 "$@" || true; }
  # Who the server takes the asker for, as Wine reports the peer.
  peer_of() {
    local p
    p=$( (curl -s -m 3 "$@" || true) | field peer)
    if [[ $p == "$ip" ]]; then echo "this PC's LAN address"; elif [[ $p == 127.* || $p == ::1 ]]; then echo "$p"; else echo "another address (not shown)"; fi
  }
  say "peer seen by the DLL for a loopback connection: $(peer_of -H "Host: localhost:$PORT" "http://127.0.0.1:$PORT/api/session")"
  say "peer seen by the DLL for a LAN-address connection: $(peer_of "$lan/api/session")"
  pass "$([[ $( (curl -s -m 3 "$lan/api/session" || true) | field local) == False ]] && echo 1)" "LAN-address connection is not taken for this PC"

  # Unpaired: pairing screen only.
  pass "$([[ $(code "$lan/") == 200 ]] && (curl -s -m 3 "$lan/" || true) | grep -q 'pair-form' && echo 1)" "unpaired: / is the pairing screen"
  local st
  for path in /api/position /events /map/0/14_28.jpg /api/data /api/lan /api/items/list /api/items/picked; do
    st=$(code "$lan$path")
    pass "$([[ $st == 403 ]] && echo 1)" "unpaired: $path refused ($st)"
  done
  st=$(code -H "Host: localhost:$PORT" "$lan/api/position")
  pass "$([[ $st == 403 ]] && echo 1)" "unpaired with Host: localhost refused ($st)"

  # Pairing with the code from the localhost admin endpoint.
  local pin
  pin=$(api /api/lan | field code)
  st=$(curl -s -o "$RUN/lan-pair.out" -w '%{http_code}' -m 3 -c "$jar" -H 'Content-Type: application/json' \
    --data "{\"code\":\"$pin\",\"name\":\"run-test\"}" "$lan/api/pair" || true)
  pass "$([[ $st == 200 ]] && grep -q codex_device "$jar" && echo 1)" "paired with the code from /api/lan ($st)"
  local p
  p=$(curl -s -m 3 -b "$jar" "$lan/api/position" || true)
  pass "$([[ $(field status <<< "$p") == tracking ]] && echo 1)" "paired: /api/position over LAN: $(field status <<< "$p") map $(field map <<< "$p")"
  st=$(code -b "$jar" "$lan/map/0/14_28.jpg")
  pass "$([[ $st == 200 ]] && echo 1)" "paired: tile over LAN ($st)"
  st=$(code -b "$jar" "$lan/api/lan")
  pass "$([[ $st == 403 ]] && echo 1)" "paired: LAN admin still refused over LAN ($st)"
  local items_lan
  items_lan=$(curl -s -m 3 -b "$jar" "$lan/api/items/picked" || true)
  pass "$([[ $(code -b "$jar" "$lan/api/items/list") == 200 && $(field known <<< "$items_lan") == True ]] && echo 1)" \
    "paired: item list and picked-up flags over LAN ($(python3 -I -c 'import json,sys; print(len(json.load(sys.stdin)["flags"]))' <<< "$items_lan" 2> /dev/null || echo no) picked)"
  # The live stream over LAN for 3 s, then the removal cuts it.
  curl -s -N -m 8 -b "$jar" "$lan/events" > "$RUN/lan-events.out" 2>&1 &
  local ev=$!
  sleep 3
  local n
  n=$(grep -c '^event: position' "$RUN/lan-events.out" || true)
  pass "$([[ $n -ge 10 ]] && echo 1)" "paired: live position over LAN: $n events in 3 s"
  pass "$(grep -q '^event: picked' "$RUN/lan-events.out" && grep -q '^event: items' "$RUN/lan-events.out" && echo 1)" \
    "paired: the event stream over LAN sends the items and the picked-up flags"
  local id
  id=$(api /api/lan | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["devices"][0]["id"])' 2> /dev/null || true)
  curl -s -o /dev/null -m 3 -X DELETE -H "Host: localhost:$PORT" "http://127.0.0.1:$PORT/api/lan/devices/$id" || true
  local t0=$SECONDS
  wait $ev 2> /dev/null || true
  pass "$(grep -q '"reason":"removed"' "$RUN/lan-events.out" && [[ $((SECONDS - t0)) -le 2 ]] && echo 1)" "removed: open event stream got bye and ended ($((SECONDS - t0)) s)"
  st=$(code -b "$jar" "$lan/api/position")
  pass "$([[ $st == 403 ]] && echo 1)" "removed: /api/position refused again ($st)"

  # LAN off through the admin endpoint: the LAN address refuses
  # connections, localhost still works.
  curl -s -o /dev/null -m 5 -H "Host: localhost:$PORT" -H 'Content-Type: application/json' \
    --data '{"enabled":false}' "http://127.0.0.1:$PORT/api/lan" || true
  local rc=0
  curl -s -o /dev/null -m 3 "$lan/" || rc=$?
  pass "$([[ $rc == 7 ]] && echo 1)" "LAN off: LAN address refuses connections (curl exit $rc, 7 = refused)"
  pass "$([[ $(api /api/position | field status) != "" ]] && echo 1)" "LAN off: localhost still served"
  pass "$(grep -q 'enabled = false' "$RUN/wayfarers_codex/config.toml" && echo 1)" "LAN off saved in config.toml"
  # Read-only look at the host firewall (a real phone goes through it; a
  # connection from this PC to its own LAN address does not).
  local fw=""
  command -v firewall-cmd > /dev/null && fw+="firewalld: $(firewall-cmd --state 2>&1 | head -1 || true); "
  command -v ufw > /dev/null && fw+="ufw: $(ufw status 2>&1 | head -1 || true); "
  if command -v nft > /dev/null; then
    local rules
    if rules=$(nft list ruleset 2> /dev/null); then
      fw+="nft: $(grep -c . <<< "$rules") lines, input policy drop: $(grep -qE 'hook input.*policy drop' <<< "$rules" && echo yes || echo no); "
    else
      fw+="nft: ruleset not readable without root; "
    fi
  fi
  say "firewall (read-only): ${fw:-no firewall tool found}"
}
if [[ $LAN == 1 && $result == "self-test finished" ]]; then
  lan_checks
fi
# Waypoints with their height, paths between the maps (DEPTH=1).
if [[ $DEPTH == 1 && $result == "self-test finished" ]]; then
  rm -f "$RUN/depth.out" "$RUN/depth.out.door" "$RUN"/page-depth-*.png
  python3 -I "$ROOT/scripts/depth-check.py" "$PORT" "$RUN/depth.out" doors > /dev/null 2>> "$RUN/depth.err" \
    || echo "FAIL  the door checks ran (see depth.err)" >> "$RUN/depth.out"
  if read -r dx dy < "$RUN/depth.out.door" 2> /dev/null; then
    shot "$RUN/page-depth-door.png" "?zoom=1&x=$dx&y=$dy" 5000
    shot "$RUN/page-depth-door-wide.png" "?zoom=0" 5000
  fi
  python3 -I "$ROOT/scripts/depth-check.py" "$PORT" "$RUN/depth.out" cross > /dev/null 2>> "$RUN/depth.err" \
    || echo "FAIL  the checks across the maps ran (see depth.err)" >> "$RUN/depth.out"
  shot "$RUN/page-depth-cross-overworld.png" "?zoom=-1&x=4250&y=7100" 5000
  shot "$RUN/page-depth-cross-underground.png" "?map=underground&zoom=0&x=4720&y=6980" 5000
  # The places stage 21 joined, and the ways back to Limgrave.
  python3 -I "$ROOT/scripts/depth-check.py" "$PORT" "$RUN/depth.out" joined > /dev/null 2>> "$RUN/depth.err" \
    || echo "FAIL  the checks of the joined places ran (see depth.err)" >> "$RUN/depth.out"
  depth_follow() {  # <grace> <shot name> <query>
    python3 -I "$ROOT/scripts/depth-check.py" "$PORT" "$RUN/depth.out" follow "$1" > /dev/null 2>> "$RUN/depth.err" || true
    shot "$RUN/page-depth-joined-$2.png" "$3" 6000
  }
  depth_follow "Forbidden Lands" forbidden-lands "?zoom=-3&x=4400&y=5300"
  shot "$RUN/page-depth-joined-leyndell-lifts.png" "?zoom=-1&x=4500&y=3550" 6000
  # Stage 23a's regions.
  depth_follow "Consecrated Snowfield" snowfield "?zoom=0&x=5440&y=2880"
  depth_follow "Dynasty Mausoleum Entrance" mohgwyn-medal "?zoom=0&x=1900&y=5420"
  depth_follow "Forge of the Giants" forge "?zoom=-1&x=6450&y=3020"
  depth_follow "Maliketh, the Black Blade" farum-azula "?zoom=0&x=5380&y=2650"
  depth_follow "Malenia, Goddess of Rot" haligtree "?zoom=-1&x=5600&y=1250"
  depth_follow "Rykard, Lord of Blasphemy" volcano-manor "?zoom=0&x=2330&y=2850"
  depth_follow "Night's Sacred Ground" sacred-ground "?map=underground&zoom=0&x=4800&y=6850"
  depth_follow "Astel, Naturalborn of the Void" astel "?map=underground&zoom=-1&x=1750&y=5650"
  depth_follow "Lake of Rot Shoreside" lake-of-rot "?map=underground&zoom=-1&x=2300&y=4700"
  depth_follow "Highroad Cave" highroad-cave "?zoom=1&x=4040&y=6440"
  depth_follow "Altus Highway Junction" dectus "?zoom=0&x=2700&y=3700"
  python3 -I "$ROOT/scripts/depth-check.py" "$PORT" "$RUN/depth.out" back > /dev/null 2>> "$RUN/depth.err" \
    || echo "FAIL  the checks of the ways back ran (see depth.err)" >> "$RUN/depth.out"
  shot "$RUN/page-depth-back.png" "?zoom=-2&x=3350&y=6800" 6000
  shot "$RUN/page-depth-back-stairs.png" "?zoom=1&x=3010&y=6370" 6000
  # The small dungeons (stage 23c): reached from their marks, and a route
  # to a boss inside.
  rm -f "$RUN/depth.out.inside" "$RUN/depth.out.inside.json"
  python3 -I "$ROOT/scripts/depth-check.py" "$PORT" "$RUN/depth.out" inside > /dev/null 2>> "$RUN/depth.err" \
    || echo "FAIL  the checks of the small dungeons ran (see depth.err)" >> "$RUN/depth.out"
  if read -r dx dy < "$RUN/depth.out.inside" 2> /dev/null; then
    shot "$RUN/page-depth-inside.png" "?zoom=1&x=$dx&y=$dy" 6000
    shot "$RUN/page-depth-inside-wide.png" "?zoom=0&x=$dx&y=$dy" 6000
  fi
  # The Realm of Shadow's ways (stage 23b), when the game has the DLC:
  # paths between its graces, the way in from the cocoon on both maps.
  if api /api/places/list | grep -q '"map":"dlc"'; then
    python3 -I "$ROOT/scripts/depth-check.py" "$PORT" "$RUN/depth.out" shadow > /dev/null 2>> "$RUN/depth.err" \
      || echo "FAIL  the checks of the Realm of Shadow's ways ran (see depth.err)" >> "$RUN/depth.out"
    shot "$RUN/page-depth-shadow-cocoon.png" "?map=underground&zoom=1&x=5560&y=6790" 6000
    shot "$RUN/page-depth-shadow-dlc.png" "?map=dlc&zoom=-2&x=5100&y=5400" 6000
    shot "$RUN/page-depth-shadow-keep.png" "?map=dlc&zoom=0&x=5440&y=4520" 6000
  fi
  python3 -I "$ROOT/scripts/depth-check.py" "$PORT" "$RUN/depth.out" done > /dev/null 2>> "$RUN/depth.err" || true
fi
# The page inside the small dungeons the walk went through (stage 42).
if [[ $WALK == 1 ]]; then
  for pid in "${plan_probes[@]}"; do wait "$pid" 2> /dev/null || true; done
  python3 -I - "$RUN" << 'PY' > "$RUN/plan.out"
import glob, json, math, os, sys
run = sys.argv[1]
files = sorted(glob.glob(f"{run}/walk_plan_*.png.probe.jsonl"))
seen_inside = 0
for f in files:
    label = os.path.basename(f).split("_", 3)[3].split(".png")[0]
    rows = []
    for line in open(f):
        try:
            rows.append(json.loads(line))
        except ValueError:
            pass
    rows = [r for r in rows if "error" not in r]
    # The first sample after the block changes (a warp to the next case,
    # stage 50d) is taken before the page has had its turn: not judged.
    rows = [r for i, r in enumerate(rows) if i == 0 or r.get("block") == rows[i - 1].get("block")]
    ready = [r for r in rows if r.get("plans") == "ready"]
    print(f"INFO  {label}: {len(rows)} samples, plans {rows[-1].get('plans') if rows else None} ({rows[-1].get('n') if rows else 0} dungeons)")
    inside = [r for r in ready if r.get("inside") and r.get("block")]
    outside = [r for r in ready if not r.get("inside")]
    if outside:
        land = [r for r in outside if not r.get("shown") and not r.get("bar")]
        print(("PASS" if len(land) == len(outside) else "FAIL") + f"  {label}: outside a dungeon, the land map ({len(land)} of {len(outside)} samples without a plan)")
    if not inside:
        # A case that leaves its dungeon within seconds (out from a grace
        # inside) may be out before the page watches.
        print(f"INFO  {label}: not seen inside a small dungeon while watched")
        continue
    seen_inside += 1
    on = [r for r in inside if r.get("shown") and r["shown"]["id"] == r["block"][:6] and r.get("at") and r.get("img") and r.get("bar")]
    print(("PASS" if len(on) == len(inside) else "FAIL") + f"  {label}: inside, the page showed the dungeon's plan ({len(on)} of {len(inside)} samples; {inside[-1]['block'][:6]}, {on[-1]['bar'] if on else '-'})")
    near = [r for r in on if r.get("dot") and math.dist(r["dot"], r["inside"][:2]) < 2]
    print(("PASS" if near and len(near) == len(on) else "FAIL") + f"  {label}: the dot where the player is inside ({len(near)} of {len(on)} samples within 2 m)")
    dots = [r["dot"] for r in near]
    span = max((math.dist(a, b) for a in dots for b in dots), default=0)
    print(("PASS" if span > 20 else "FAIL") + f"  {label}: the dot moved on the plan ({span:.0f} m between its farthest spots)")
    follow = [r for r in on if r["shown"]["floor"] == r["at"]["floor"]]
    floors = sorted({r["at"]["floor"] for r in on})
    print(("PASS" if len(follow) >= len(on) - 1 else "FAIL") + f"  {label}: the floor shown is the player's ({len(follow)} of {len(on)} samples; floors {[f + 1 for f in floors]} of {on[-1]['shown']['floors'] if on else '-'})")
if files:
    print(("PASS" if seen_inside else "FAIL") + f"  the page watched the player inside a small dungeon ({seen_inside} of {len(files)} cases watched)")
else:
    # No case of WALK_PLAN_CASES in this run's WALK_CASES (stage 50c).
    print("INFO  no case watched inside a small dungeon: none of WALK_PLAN_CASES in the cases")
PY
fi
api /api/selftest > "$RUN/selftest.out"
api /api/items > "$RUN/items-status.out"
# The flags are read a few times a second: give a pickup just reported
# time to reach the server.
[[ $TOUCH == 1 ]] && sleep 2
api /api/items/picked > "$RUN/items-picked.out"
api /api/places > "$RUN/places-status.out"
api /api/pickup > "$RUN/pickup.out"
api /api/gathertest > "$RUN/gathertest.out"
api /api/tour > "$RUN/tour.out"
api /api/walk > "$RUN/walk.out"
# Walk cases with `expect=<min>-<max>` (stage 57: a gate open or closed by
# the case's `flags=`): the path's length must lie in the range. Stage
# 57b: `closed=<gate id>` (the path ends at that closed way, named) or
# `closed=none`, and `via=<kind>` (it takes a connection of that kind:
# lift, warp...) or `via=none`; `items=+id,-id` (key items held or not)
# count in the case's world.
if [[ $WALK == 1 ]]; then
  python3 -I - "$RUN/walk.out" << PY > "$RUN/gates.out"
import json, sys
want = {}
physical_only = set()
for l in '''$WALK_CASES'''.splitlines():
    w = l.split()
    keys = {t.split("=", 1)[0]: t.split("=", 1)[1] for t in w if "=" in t}
    if not ({"expect", "closed", "via", "drop", "trial", "unreachable"} & keys.keys()):
        continue
    lo, hi = (float(x) for x in keys["expect"].split("-")) if "expect" in keys else (0.0, 1e9)
    world = " ".join(x for x in w if x.startswith(("flags=", "items="))) or "no flags"
    if keys.get("drive") == "only" and "trial" in keys and not ({"expect","closed","via","drop","unreachable"} & keys.keys()):
        physical_only.add(w[0])
    want[w[0]] = (lo, hi, keys.get("closed"), keys.get("via"), world, keys.get("drop"), keys.get("trial"), keys.get("cross","yes"), keys.get("unreachable"))
try:
    cases = json.load(open(sys.argv[1])).get("cases", [])
except (OSError, ValueError):
    cases = []
for label, (lo, hi, closed, via, world, drop, trial, cross, unreachable) in want.items():
    c = next((c for c in cases if c.get("label") == label), None)
    if not c:
        print(f"FAIL  {label}: not walked ({world})")
        continue
    m = c.get("length_m") or 0
    way = c.get("way") or {}
    got_closed = str(way.get("closed")) if way.get("closed") is not None else "none"
    got_via = ",".join(way.get("via") or []) or "none"
    if unreachable is not None:
        ok = (unreachable == "yes" and c.get("note") == "no path: unreachable"
              and not c.get("path") and not way.get("notes") and not way.get("closed_says"))
        print(("PASS" if ok else "FAIL") + f"  {label}: expected no walking path, got {c.get('note') or 'route'}")
        continue
    if trial is not None:
        measured = c.get("trial") or {}
        outcome = measured.get("outcome")
        samples = measured.get("samples", [])
        expected = "crossed" if cross == "yes" else "stopped short"
        verdict = outcome == expected and any(any(s["keys"]) for s in samples)
        if "${WALK_TRIAL_GUARD:-0}" == "1":
            verdict = verdict and measured.get("protected") and not measured.get("clamped")
        print(("PASS" if verdict else "FAIL") + f"  {label}: controller {outcome}, expected {expected}, {len(samples)} frames, HP lost {measured.get('hp_lost')} of {measured.get('max_hp')}, clamped {measured.get('clamped')}, protected {measured.get('protected')}")
        if label in physical_only:
            continue
    if drop is not None:
        drops = [n["down_m"] for n in way.get("notes", []) if n["kind"] == "drop"]
        print(("PASS" if float(drop) in drops else "FAIL") + f"  {label}: expected a {drop} m drop, marks {drops}")
    note = c.get("note") or ""
    # Held back by the game at the closed way it was to end at: that way.
    held_at_gate = closed not in (None, "none") and closed == got_closed and "holds the character" in note
    ok = lo <= m <= hi and (not note or held_at_gate)
    ok = ok and (closed is None or closed == got_closed) and (via is None or via == got_via or (via != "none" and via in got_via.split(",")))
    print(("PASS" if ok else "FAIL") + f"  {label}: path {m:.0f} m, expected {lo:.0f}-{hi:.0f} m; closed {got_closed}"
          + (f" (expected {closed})" if closed else "") + (f": {way.get('closed_says')}" if way.get("closed_says") else "")
          + f"; via {got_via}" + (f" (expected {via})" if via else "")
          + f" ({world}){'; ' + c['note'] if c.get('note') else ''}")
if not want:
    print("INFO  no walk case expects a length")
PY
fi
api /api/map > "$RUN/map.out"
api /api/position > "$RUN/position.out"
api /api/data > "$RUN/data.out"
api /api/path > "$RUN/path.out"
shot "$RUN/page.png" "?zoom=0"
# One tile through the server (Church of Elleh): must be a JPEG.
curl -s -m 5 -H "Host: localhost:$PORT" -o "$RUN/tile.out" \
  "http://127.0.0.1:$PORT/map/0/14_28.jpg" || true
# And one of each other map: the Siofra River grace and the Gravesite
# Plain grace (absent without the DLC).
curl -s -m 5 -H "Host: localhost:$PORT" -o "$RUN/tile-underground.out" \
  "http://127.0.0.1:$PORT/map/underground/0/19_24.jpg" || true
curl -s -m 5 -H "Host: localhost:$PORT" -o "$RUN/tile-dlc.out" \
  "http://127.0.0.1:$PORT/map/dlc/0/17_23.jpg" || true

# Which save files the run wrote: only the test save (and its .bak) may,
# and beside the player's game what that game writes (save-gate.py).
save_checks() {
  save_snapshot > "$RUN/saves-after.out"
  owner_note
  python3 -I "$ROOT/scripts/save-gate.py" listing "$RUN/saves-before.out" "$RUN/saves-after.out" "$OWNER_SEEN" \
    $([[ $OWN_PREFIX == 1 ]] || echo "$TEST_SAVE") > "$RUN/saves.out"
}
save_checks

# Seamless Co-op next to our DLL: load order, what each did, the saves.
ersc_checks() {
  local out=$RUN/ersc.out plain=$RUN/launch.plain
  : > "$out"
  say() { echo "$*" >> "$out"; }
  pass() { say "$([[ $1 == 1 ]] && echo PASS || echo FAIL)  $2"; }
  sed 's/\x1b\[[0-9;]*m//g' "$RUN/launch.out" | grep -v '^\[gamescope\]' > "$plain"
  say "me3 attach config natives (in order):"
  grep -o 'natives: \[.*\], early_natives' "$plain" | head -1 | grep -o 'ModFile("[^"]*")' \
    | sed 's/.*[\/]\([^\/]*\)")$/  \1/' >> "$out" || true
  say "me3 log lines about the two DLLs:"
  grep -iE 'ersc|wayfarers_codex|native' "$plain" | grep -v 'attach_config\|injector_command' \
    | sed 's/^ *//' | cut -c1-220 | head -20 | sed 's/^/  /' >> "$out" || true
  pass "$(grep -q 'loaded' "$RUN/wayfarers_codex.log" && echo 1)" "our DLL loaded next to ersc.dll"
  pass "$(grep -q 'frame task registered' "$RUN/wayfarers_codex.log" && echo 1)" "our frame task registered"
  if [[ $GUIDE == 1 ]]; then
    # The guide run has no self-test: its own checks follow (guide.out).
    say "INFO  the guide run instead of the self-test: see the guide checks"
  else
    pass "$(grep -q '"passed": true' "$RUN/selftest.out" && echo 1)" "self-test passed"
  fi
  pass "$([[ $(field status < "$RUN/position.out") == tracking ]] && echo 1)" "live position: $(field status < "$RUN/position.out")"
  pass "$([[ $(field state < "$RUN/map.out") == ready ]] && echo 1)" "map: $(field state < "$RUN/map.out")"
  pass "$(kill -0 $GS 2> /dev/null && own_game && echo 1)" "game still running at the end"
  pass "$([[ -z $(real_saves_used) ]] && echo 1)" "real save folder: no save file of the run's opened or written"
  say "save files used in the test prefix: $(awk '$2 != "watching" {print $3}' "$RUN/test-saves-watch.out" | sort -u | tr '\n' ' ')"
  say "Seamless Co-op's own files in the run folder after the run:"
  (cd "$RUN/SeamlessCoop" && find . -type f -newer "$RUN/test.me3" -printf '  %P\n') >> "$out" 2> /dev/null || true
}
if [[ $ERSC == 1 ]]; then
  ersc_checks
fi

# Checks of the Windows-path modes, each into its own .out file.
check_file() { CHECK_OUT=$1; : > "$CHECK_OUT"; }
say() { echo "$*" >> "$CHECK_OUT"; }
check() { say "$([[ $1 == 1 ]] && echo PASS || echo FAIL)  $2"; }
alive() { kill -0 $GS 2> /dev/null && own_game && echo 1; }
no_crash() { ! sed 's/\x1b\[[0-9;]*m//g' "$RUN/launch.out" | grep -qiE 'panic|crash|exception' && echo 1; }
DLL_LOG=$RUN/wayfarers_codex.log
page_text() {  # <png> <txt>
  [[ -n $PAGE_BROWSER ]] && command -v node > /dev/null \
    && node "$ROOT/scripts/page-shot.mjs" "$PAGE_BROWSER" "$S/brave-profile" "http://localhost:$PORT/" \
      "$1" 4000 "$2" >> "$RUN/brave.out" 2>&1
}

if [[ $READONLY == 1 ]]; then
  check_file "$RUN/readonly.out"
  check "$(grep -q 'cannot be written' "$DLL_LOG" && echo 1)" "DLL log: the data folder cannot be written"
  check "$([[ -n $(field folder_error < "$RUN/data.out") ]] && echo 1)" "/api/data: folder_error: $(field folder_error < "$RUN/data.out")"
  check "$(grep -q '"passed": true' "$RUN/selftest.out" && echo 1)" "self-test passed (the position works)"
  check "$([[ $(field state < "$RUN/map.out") == failed ]] && echo 1)" "map: $(field state < "$RUN/map.out") ($(field error < "$RUN/map.out" | cut -c1-90))"
  st=$(curl -s -o /dev/null -w '%{http_code}' -m 3 -H "Host: localhost:$PORT" -H 'Content-Type: application/json' \
    --data '{"name":"Read-only check"}' "http://127.0.0.1:$PORT/api/routes" || true)
  check "$([[ $st == 500 ]] && echo 1)" "saving a route fails with an error (HTTP $st), no crash"
  if page_text "$RUN/page-readonly.png" "$RUN/page-readonly.txt"; then
    check "$(grep -q 'Your routes and markers cannot be saved' "$RUN/page-readonly.txt" && echo 1)" "page: 'Your routes and markers cannot be saved' (screenshot page-readonly.png)"
  else
    say "SKIP  page check: needs a browser and node"
  fi
  check "$(no_crash)" "me3 log: no panic, crash or exception"
  check "$(alive)" "game still running at the end"
fi

if [[ $PORT_BUSY == 1 ]]; then
  check_file "$RUN/port.out"
  check "$(grep -q "could not start the server on port $PORT: the port is in use .*another program uses this port" "$DLL_LOG" && echo 1)" \
    "DLL log: $(grep -o "could not start the server on port $PORT: the port is in use" "$DLL_LOG" | head -1)"
  check "$(grep -q 'Trying again every 5 seconds' "$DLL_LOG" && echo 1)" "DLL log: says it tries again"
  rel=$(sed -n 's/.* at \([0-9]*\)$/\1/p' "$RUN/holder.out" | head -1)
  served=$(sed -n 's/^\[\([0-9]*\)\] serving http.*(the port is free now)$/\1/p' "$DLL_LOG" | head -1)
  check "$([[ -n $rel && -n $served ]] && (((served / 1000) - rel <= 10)) && echo 1)" \
    "page served $([[ -n $rel && -n $served ]] && echo "$(((served / 1000) - rel)) s" || echo never) after the other program let go"
  check "$(grep -q '"passed": true' "$RUN/selftest.out" && echo 1)" "self-test passed after that"
  check "$(no_crash)" "me3 log: no panic, crash or exception"
  check "$(alive)" "game still running at the end"
fi

if [[ $WIN_ME3 == 1 ]]; then
  check_file "$RUN/win.out"
  if [[ $WIN_MANUAL == 1 ]]; then
    # The command me3's installer registered for .me3 files.
    opens=$(sed -n '/^\[Software\\\\Classes\\\\me3.mod-profile\\\\shell\\\\open\\\\command\]/,/^$/s/^@="\(.*\)"$/\1/p' "$TEST_PFX/user.reg" | head -1)
    say "no installer: $(basename "$WIN_ZIP") unpacked into C:\\Games; a .me3 file opens with: ${opens:-(not registered)}"
    check "$([[ $opens == *me3.exe* && $opens == *'launch -p'* ]] && echo 1)" "me3's installer registered .me3 files"
    check "$([[ -d $RUN/wayfarers_codex/map && ! -e $LOCALAPP/WayfarersCodex/wayfarers_codex.log ]] && echo 1)" "the data folder was made beside the DLL, in the unpacked folder"
    check "$([[ ! -e $OWN_STEAM/steamapps/common/ELDEN\ RING/Game/wayfarers_codex ]] && echo 1)" "nothing of the mod's in the game folder"
  else
    say "install.exe in the test prefix ($(sed -n 's/^  OK       \(me3 [0-9.]*\):.*/Windows \1/p' "$WIN_OUT/install.out"), $(grep '^exit' "$WIN_OUT/install.out")):"
    sed -n 's/^  \(OK\|NOTE\|MISSING\) /    \1 /p' "$WIN_OUT/install.out" | cut -c1-150 >> "$CHECK_OUT"
    check "$(grep -q '^Ready\.' "$WIN_OUT/install.out" && echo 1)" "install.exe: Ready"
    prof=$TEST_PFX/drive_c/users/steamuser/AppData/Local/garyttierney/me3/config/profiles/wayfarers-codex.me3
    check "$(head -1 "$prof" 2> /dev/null | grep -q "Wayfarer's Codex installer" && echo 1)" "install.exe put wayfarers-codex.me3 into me3's profile folder"
  fi
  # The Windows me3 logs into its own folder in the prefix.
  plain=$RUN/me3-windows.log
  sed 's/\x1b\[[0-9;]*m//g' "$(ls -t "$TEST_PFX"/drive_c/users/steamuser/AppData/Local/garyttierney/me3/data/logs/wayfarers-codex/*.log | head -1)" > "$plain"
  check "$(grep -qF 'ModFile("'"${WIN_DIR//\\/\\\\}"'\\wayfarers_codex.dll")' "$plain" && ! grep -q 'failed to load native mod' "$plain" && echo 1)" \
    "Windows me3 loaded the profile's DLL: $(grep -o 'ModFile("[^"]*")' "$plain" | head -1) (log: me3-windows.log)"
  check "$(! grep -qE 'panicked at|deferred attach failed' "$plain" && echo 1)" "Windows me3 log: no panic, no failed attach"
  check "$(grep -qF "running on Wine/Proton from $WIN_DIR" "$DLL_LOG" && echo 1)" "the DLL ran from $WIN_DIR"
  check "$(! grep -q FAIL "$RUN/release.out" && echo 1)" "the release checks passed"
  check "$([[ $(field status < "$RUN/position.out") == tracking ]] && echo 1)" "live position: $(field status < "$RUN/position.out")"
  check "$([[ $(field state < "$RUN/map.out") == ready ]] && echo 1)" "map: $(field state < "$RUN/map.out")"
  check "$(no_crash)" "me3 log: no panic, crash or exception"
  check "$(alive)" "game still running at the end"
fi

# The quest tracker (QUESTS=1): the list built from the game's files, the
# flags the frame steps set on the page, and the Quests tab following them.
quests_checks() {
  check_file "$RUN/quests.out"
  sleep 3
  api /api/quests > "$RUN/quests-status.out"
  curl -s -m 20 -H "Host: localhost:$PORT" -o "$RUN/quests-list.out" "http://127.0.0.1:$PORT/api/quests/list" || true
  api /api/items/picked > "$RUN/quests-picked.out"
  api /api/frametest > "$RUN/frametest.out"
  [[ -n $PAGE_BROWSER ]] && command -v node > /dev/null \
    && node "$ROOT/scripts/page-shot.mjs" "$PAGE_BROWSER" "$S/brave-profile" "http://localhost:$PORT/?tab=quests&quest=ranni&spoiler=0" \
      "$RUN/page-quests.png" 6000 "$RUN/page-quests.txt" >> "$RUN/brave.out" 2>&1 || true
  check "$(grep -q 'quests ready: build' "$DLL_LOG" && echo 1)" "DLL log: $(grep -o 'quests ready: .*' "$DLL_LOG" | tail -1)"
  check "$(! grep -qE 'quests failed|quests: panic' "$DLL_LOG" && echo 1)" "DLL log: no quests failure or panic"
  python3 -I - "$RUN" "$DLL_LOG" "$QUEST_FLAGS_ON" >> "$CHECK_OUT" << 'PY'
import json, os, re, sys
run, log, flags_on = sys.argv[1], sys.argv[2], [int(f) for f in sys.argv[3].split()]
def check(ok, what):
    print(("PASS  " if ok else "FAIL  ") + what)
def load(name):
    try:
        return json.load(open(os.path.join(run, name)))
    except Exception:
        return {}
st, q, picked, frame = load("quests-status.out"), load("quests-list.out"), load("quests-picked.out"), load("frametest.out")
lines, npcs = q.get("lines") or [], {n["id"]: n for n in q.get("npcs") or []}
check(st.get("state") == "ready" and st.get("count") == len(lines) and len(lines) >= 40,
      f"/api/quests: {st.get('state')}, {st.get('count')} questlines, build {st.get('build')}")
stats = q.get("stats") or {}
check(len(npcs) >= 60 and stats.get("scripts_unreadable") == 0 and not stats.get("names_without_character")
      and not stats.get("steps_without_place"),
      f"the list from the game's files: {len(npcs)} NPCs, {stats.get('places')} places ({stats.get('places_unsure')} not sure), "
      f"{stats.get('scripts')} scripts, {stats.get('scripts_unreadable')} unreadable; names without a character "
      f"{stats.get('names_without_character')}, steps without a place {len(stats.get('steps_without_place') or [])}")
check(not stats.get("names_not_in_game"), f"every item, NPC and place name of the steps is in the game's texts: missing {stats.get('names_not_in_game')}")
check(frame.get("finished") is True and all(s.get("ok", s.get("passed", True)) for s in frame.get("steps") or []),
      f"the frame steps set the flags: finished {frame.get('finished')}")
on = set(picked.get("flags") or [])
check(picked.get("known") is True and all(f in on for f in flags_on) and 3746 not in on,
      f"the page's flags hold the quest flags set in the game: {[f for f in flags_on if f in on]} (3746 off: {3746 not in on})")
def lit(l):
    if isinstance(l, int):
        return (l in on) if l > 0 else (-l not in on)
    lo, hi = l["r"]
    hits = [f in on for f in range(lo, hi + 1)]
    return [not any(hits), all(hits), any(hits), not all(hits)][l["s"]]
holds = lambda cond: any(all(lit(l) for l in every) for every in cond or [])
def state(line):
    done = [holds(s["done"]) for s in line["steps"]]
    later = False
    for i in reversed(range(len(done))):
        if line["steps"][i]["kind"] != "optional":
            done[i] = done[i] or later
            later = later or done[i]
    step = next((i for i, s in enumerate(line["steps"]) if not done[i] and s["kind"] != "optional"), None)
    end = next((e for e in line["ends"] if holds(e["when"])), None)
    dead = any(f in on for f in line.get("dead") or [])
    p = ({"done": "Done", "failed": "Failed", "locked": "Locked"}[end["kind"]] if end else "Failed" if dead
         else "Done" if step is None else "Active" if any(done) or holds(line["met"]) else "NotMet")
    return p, (step if p in ("Active", "NotMet") else None)
def standing(line):
    out = []
    for i in line["npcs"]:
        here = [p for p in (npcs.get(i) or {}).get("places", []) if not p.get("always") and holds(p["when"])]
        sure = any(not p.get("unsure") for p in here)
        out += [p.get("near") or p["block"] for p in here if not (sure and p.get("unsure"))]
    return out
by = {l["id"]: l for l in lines}
def summary(i):
    p, step = state(by[i])
    return f"{p}{'' if step is None else f' step {step + 1}'} at [{', '.join(standing(by[i]))}]"
text = open(log, errors="replace").read()
def logged(i):
    found = re.findall(rf"quest {re.escape(i)}(?: now)?: (.*)", text)
    return found[-1].strip() if found else None
if "ranni" in by:
    p, step = state(by["ranni"])
    cur = by["ranni"]["steps"][step] if step is not None else {}
    check(p == "Active" and "Bring the blade" in cur.get("text", ""),
          f"Ranni's line follows the flags: {p}, step {None if step is None else step + 1}: {cur.get('text', '')[:60]}")
    check(len(standing(by["ranni"])) == 1 and standing(by["ranni"])[0] in ("Ranni's Rise", "Ranni's Chamber"),
          f"Ranni stands at her tower: {standing(by['ranni'])}")
    check(cur.get("at", {}).get("map") == "overworld" and cur.get("at", {}).get("h", 0) > 100,
          f"the step has a map position with height for Go here: {cur.get('at')}")
for i, place in (("blaidd", "Mistwood"), ("sellen", "Waypoint Ruins")):
    if i in by:
        own = [p.get("near") for p in (npcs.get(by[i]["npcs"][0]) or {}).get("places", []) if not p.get("always") and holds(p["when"])]
        check(len(own) == 1 and place in own[0], f"{by[i]['name']} stands at: {own} (wanted: only {place})")
if "sellen" in by:
    check(state(by["sellen"])[0] == "Active", f"Sellen's line: {summary('sellen')}")
for i in ("ranni", "blaidd", "sellen"):
    if i in by:
        check(logged(i) == summary(i), f"DLL log, quest {i}: {logged(i)} (the page's rules give: {summary(i)})")
m = re.search(r"quests: (\d+) lines listed", text)
check(bool(m) and int(m.group(1)) == len(lines), f"DLL log: {m.group(0) if m else 'no list of the lines'}")
seen = re.findall(r"quest ranni now: (.*)", text)
print(("PASS  " if seen else "NOTE  ") + f"DLL log: Ranni's line moved on while the game ran: {seen[-1].strip() if seen else 'not seen (the list was built after the last flag was set)'}")
try:
    page = open(os.path.join(run, "page-quests.txt"), errors="replace").read()
except OSError:
    page = ""
check("Ranni the Witch" in page and "In progress: step" in page and "Ranni's Rise" in page and "Bring the blade" in page,
      "the page's Quests tab shows Ranni in progress, at Ranni's Rise, with the step to bring the blade"
      + ("" if page else " (no page text: no browser?)"))
PY
  check "$(no_crash)" "me3 log: no panic, crash or exception"
  check "$(alive)" "game still running at the end"
}
if [[ $QUESTS == 1 ]]; then
  quests_checks
elif [[ $FRAME == 1 ]]; then
  check_file "$RUN/frame.out"
  api /api/frametest > "$RUN/frametest.out"
  python3 -I - "$RUN/frametest.out" "$RUN/position.out" >> "$CHECK_OUT" << 'PY'
import json, sys
def load(p):
    try:
        return json.load(open(p)) or {}
    except Exception:
        return {}
r, pos = load(sys.argv[1]), load(sys.argv[2])
def check(ok, text):
    print(("PASS" if ok else "FAIL") + "  " + text)
check(r.get("finished") is True, f"frame test finished ({len(r.get('steps') or [])} steps)")
for s in r.get("steps") or []:
    if s["step"].split()[0] in ("wait", "flag"):
        print("      " + s["step"] + ": " + s["note"])
    else:
        check(s["passed"], s["step"] + ": " + s["note"])
died = next((s for s in r.get("steps") or [] if s["step"].startswith("die")), None)
if died:
    p = died.get("position") or {}
    m = p.get("map") or {}
    check(p.get("status") == "tracking" and m.get("live") is True and m.get("name") == "overworld",
          f"after the cutscene: {p.get('status')}, block {p.get('block')}, frame {p.get('frame')}, "
          f"map {m.get('name')} ({m.get('x')}, {m.get('y')}) live {m.get('live')}")
    # The Stranded Graveyard lies under the hills south-west of the Church
    # of Elleh (pixel 3671, 7217): a few hundred metres from it.
    d = ((m.get("x", 0) - 3671) ** 2 + (m.get("y", 0) - 7217) ** 2) ** 0.5
    check(50 < d < 450, f"that point is {d:.0f} m from the Church of Elleh's")
check((r.get("max_error_m") or 0) < 3.0,
      f"largest distance between the tracked position and the game's own while known: "
      f"{r.get('max_error_m', 0):.2f} m at {r.get('max_error_at') or '-'}")
m = pos.get("map") or {}
check(pos.get("status") == "tracking" and m.get("live") is True and not pos.get("settling"),
      f"/api/position at the end: {pos.get('status')}, block {pos.get('block')}, frame {pos.get('frame')}, "
      f"map {m.get('name')} live {m.get('live')}")
PY
  say "      tracker log: $(grep -c 'tracker: the frame' "$DLL_LOG") times anchored anew"
  grep 'tracker: the frame' "$DLL_LOG" | cut -c1-260 | sed 's/^/        /' >> "$CHECK_OUT"
  if page_text "$RUN/page-frame.png" "$RUN/page-frame.txt"; then
    check "$(grep -qx 'tracking' "$RUN/page-frame.txt" && ! grep -q 'area not on a map\|finding your position' "$RUN/page-frame.txt" && echo 1)" \
      "page: says 'tracking' (screenshot page-frame.png)"
  else
    say "SKIP  page check: needs a browser and node"
  fi
  check "$(no_crash)" "me3 log: no panic, crash or exception"
  check "$(alive)" "game still running at the end"
fi

if [[ $GUIDE == 1 ]]; then
  check_file "$RUN/guide.out"
  api /api/guidetest > "$RUN/guidetest.out"
  api /api/guide > "$RUN/guide-api.out"
  python3 -I - "$RUN/guidetest.out" "$RUN/guide-api.out" ${OWN_SCRIPT:+own} >> "$CHECK_OUT" << 'PY'
import json, sys
try:
    r = json.load(open(sys.argv[1])) or {}
except Exception:
    r = {}
ph = {p["name"]: p for p in r.get("phases", [])}
checks = "ahead" in ph
CAP = 48  # codex_core::grace::CAP (the rays); the line's is 32 (codex_core::line::CAP)
FLOW_CAP = 96  # FLOW_HELD in codex-dll's guide.rs: the flowing lights with those still fading
def check(ok, text):
    print(("PASS" if ok else "FAIL") + "  " + text)
for name in ("ahead", "depth0", "depth1", "depth2", "depth3", "behind", "near", "colour") if checks else ():
    p = ph.get(name, {})
    check(p.get("drawn_max", 0) > 0, f"{name}: drew {p.get('drawn_max', 0)} shapes (HUD state {p.get('hud')})")
for name in ("off", "menu") if checks else ():
    p = ph.get(name, {})
    check(name in ph and p.get("drawn_last", 1) == 0, f"{name}: drew {p.get('drawn_last')} shapes at the end (HUD state {p.get('hud')})")
# The grace light phases: lights of the game's own effects stand along
# the way (the line, since stage 16) with the styles that have them, every effect is given back in a
# menu, with the drawn style and after a failure, and the drawn guide
# stands in then.
before = r.get("rays_before")
glows_before = r.get("glows_before")
def g(name, key, default=None):
    return ph.get(name, {}).get(key, default)
if "grace" in ph:
    check(g("grace", "grace_max", 0) > 0 and g("grace", "drawn_max", 1) == 0,
          f"grace: {g('grace', 'grace_last')} lights of the game's own effect along the way, {g('grace', 'drawn_max')} shapes drawn")
    check(g("grace_clear", "grace_last", 0) > g("grace", "grace_last", 99) and g("grace_clear", "level", 0) > 0.2
          and g("grace_clear", "drawn_max", 1) == 0,
          f"grace_clear: {g('grace_clear', 'grace_last')} lights with the brightness clear after 6 s "
          f"(subtle: {g('grace', 'grace_last')}; level {g('grace_clear', 'level', 0):.2f} on the way from subtle to clear)")
    check(g("grace_both", "grace_last", 0) > 0 and g("grace_both", "drawn_last", 0) > 0,
          f"grace_both: {g('grace_both', 'grace_last')} lights and {g('grace_both', 'drawn_last')} shapes")
    check(g("grace_turn", "grace_last", 0) > 0, f"grace_turn: {g('grace_turn', 'grace_last')} lights after the route changed")
    check(g("grace_menu", "grace_held", 0) > 0,
          f"grace_menu: {g('grace_menu', 'grace_held')} effects held with a menu open (HUD state {g('grace_menu', 'hud')})")
    check(g("grace_back", "grace_last", 0) > 0, f"grace_back: {g('grace_back', 'grace_last')} lights again after the menu")
    check("grace_drawn" in ph and g("grace_drawn", "grace_held", 1) == 0 and g("grace_drawn", "drawn_last", 0) > 0
          and g("grace_drawn", "rays") == before and g("grace_drawn", "glows") == glows_before,
          f"grace_drawn: {g('grace_drawn', 'grace_held')} effects held with the drawn style, {g('grace_drawn', 'drawn_last')} shapes; "
          f"ray effects in the game {g('grace_drawn', 'rays')} (before the test: {before}), "
          f"item glow effects {g('grace_drawn', 'glows')} (before: {glows_before})")
    check("grace_fail" in ph and g("grace_fail", "grace_held", 1) == 0 and g("grace_fail", "drawn_last", 0) > 0
          and bool(g("grace_fail", "grace_failed")),
          f"grace_fail: after a failure {g('grace_fail', 'grace_held')} effects held, the drawn guide stands in "
          f"({g('grace_fail', 'drawn_last')} shapes): {g('grace_fail', 'grace_failed')}")
    try:
        api = json.load(open(sys.argv[2])).get("grace") or {}
    except Exception:
        api = {}
    check(api.get("available") is False and "restart" in (api.get("reason") or ""),
          f"grace_fail: the page is told: {api.get('reason')}")
# Walks along the guide's way: what stood at each stop.
stops = {}
for st in r.get("walk", []):
    stops.setdefault(st["phase"], []).append(st)
for name, ss in stops.items():
    held = [st["held"] for st in ss]
    standing = [st["standing"] for st in ss]
    drawn = [st["drawn"] for st in ss]
    rays = [st["rays"] for st in ss]
    print(f"INFO  {name}: {len(ss)} stops over {ss[-1]['walked_m']:.0f} m ({'walking path' if ss[0]['path'] else 'no walking path'}), "
          f"clock {ss[0]['clock']} to {ss[-1]['clock']}, level {ss[0].get('level', 0):.2f} to {ss[-1].get('level', 0):.2f}; "
          f"lights standing per stop {standing}, effects held {held}, "
          f"ray effects in the game {rays} (before the test: {before}), shapes drawn {drawn}")
    if name.startswith("walk_nopath"):
        # A waypoint no walking path leads to: nothing to walk, no grace
        # light and no drawn shapes.
        check(not any(st["path"] for st in ss) and max(standing) == 0 and set(drawn) == {0},
              f"{name}: no walking path, {max(standing)} lights standing, shapes drawn {drawn}")
    else:
        cap = FLOW_CAP if any(st.get("flow_running") for st in ss) else CAP
        check(len(ss) >= 2 and max(held) <= cap, f"{name}: {len(ss)} stops, at most {max(held)} effects held at once (cap {cap})")
    if before is not None and None not in rays:
        # (An instance we ended is dropped by the game before we give
        # our reference back: between the lights standing and all held.)
        # (The line is made of item glows, which the game also has for
        # the items lying about and which come and go along a walk: with
        # the line, no ray effect is ours.)
        check(all(x == before for x in rays)
              or all(st["standing"] + before <= x <= st["held"] + before for x, st in zip(rays, ss)),
              f"{name}: besides its own, the game holds only our ray effects at every stop (none with the line)")
if "routeoff" in ph:
    check(g("routeoff", "grace_held", 1) == 0 and g("routeoff", "rays") == before,
          f"routeoff: {g('routeoff', 'grace_held')} effects held after the route was switched off; "
          f"ray effects in the game {g('routeoff', 'rays')} (before the test: {before})")
# Stage 67: a lift that is not active yet, then active.
# (With a script of its own the phases only put the character and set the
# flag: the script judges its own routes, walk-guide.out.)
for l in r.get("lifts", []) if len(sys.argv) < 4 else []:
    off, on, gate = l["off"], l["on"], l["gate"]
    if l["phase"].startswith("lift_free"):
        # A way nothing closes (flag 0): the route goes through it.
        check(on["found"] and on["closed"] is None,
              f"{l['phase']}: the route is not stopped at {gate} (closed {on['closed']}, "
              f"{on['length_m']:.0f} m, \"{on['says']}\")")
        continue
    if l["phase"].startswith("lift_wall"):
        # A hidden wall: the route ends at it and says so, then leads on.
        check(off["found"] and off["closed"] == gate and off["says"] == "Hit this wall to open the way.",
              f"{l['phase']}: standing: the route ends at the wall (closed {off['closed']}, "
              f"{off['length_m']:.0f} m, \"{off['says']}\")")
        check(on["found"] and on["closed"] is None and on["length_m"] > off["length_m"],
              f"{l['phase']}: gone: the route leads through (closed {on['closed']}, {on['length_m']:.0f} m)")
        check((l.get("changed_after") or 9999) <= 180,
              f"{l['phase']}: another route {l.get('changed_after')} frames after the flag")
        continue
    check(off["found"] and (off["closed"] != gate or off["inactive"]) and (off["inactive"] or off["length_m"] > on["length_m"]),
          f"{l['phase']}: not active: the route is not led onto the lift (closed {off['closed']}, "
          f"{off['length_m']:.0f} m, \"{off['says']}\")")
    check(on["found"] and not on["inactive"] and (on["closed"] == gate or "lift" in on["via"]),
          f"{l['phase']}: active: the route takes the lift (closed {on['closed']}, "
          f"{on['length_m']:.0f} m, \"{on['says']}\")")
    check((l.get("changed_after") or 9999) <= 180,
          f"{l['phase']}: another route {l.get('changed_after')} frames after the flag")
check(not any(n.startswith("lift_") for n in ph) or r.get("lifts"), "the lift phases have a result")
check(r.get("done") is True, "all phases ran")
for p in r.get("phases", []):
    if p["name"].startswith(("fx", "grace", "walk", "pause", "look")):
        print(f"INFO  frame time in {p['name']}: mean {p.get('frame_ms', 0):.2f} ms, longest {p.get('frame_ms_max', 0):.1f} ms; "
              f"{p.get('grace_last', 0)} lights, {p.get('grace_held', 0)} effects held, level {p.get('level', 0):.2f}, clock {p.get('clock', '')}")
for line in r.get("rays", []):
    print("INFO  ray " + line)
for line in r.get("spikes", []):
    print("INFO  spike " + line)
PY
  check "$(grep -q 'guide: [0-9]* graces on the maps' "$DLL_LOG" && echo 1)" "DLL log: $(grep -o 'guide: [0-9]* graces on the maps.*' "$DLL_LOG" | head -1)"
  check "$(grep -q 'guide: [0-9]* graces discovered' "$DLL_LOG" && echo 1)" "DLL log: $(grep -o 'guide: [0-9]* graces discovered' "$DLL_LOG" | tail -1)"
  check "$(grep -q 'guide: [0-9]* place names' "$DLL_LOG" && echo 1)" "DLL log: $(grep -o 'guide: [0-9]* place names.*' "$DLL_LOG" | head -1)"
  named=$(python3 -I -c 'import json, sys; g = json.load(open(sys.argv[1]))["graces"]; print(g["named"], "of", g["known"])' "$RUN/guide-api.out" 2> /dev/null)
  check "$([[ ${named%% *} -gt 300 ]] 2> /dev/null && echo 1)" "graces named from the game's text: ${named:-none}"
  # Stage 23a: a walk whose route goes on (then=...) has the legs after
  # its waypoint along their walking paths.
  if [[ ${GUIDE_SPIKES:-} == *then=* ]]; then
    check "$(grep -qE 'legs after waypoint [0-9]+ of .*: [1-9][0-9]* along their walking paths' "$DLL_LOG" && echo 1)" \
      "the legs after the waypoint follow their walking paths: $(grep -o 'legs after waypoint.*' "$DLL_LOG" | head -3 | tr '\n' ';')"
  fi
  check "$(! grep -q 'panic in the in-game guide' "$DLL_LOG" && echo 1)" "no panic in the guide"
  check "$(no_crash)" "me3 log: no panic, crash or exception"
  check "$(alive)" "game still running at the end"
  say "INFO  game screenshots: $(ls "$RUN"/guide_*.png 2> /dev/null | wc -l) (guide_<phase>.png)"
fi
# The item list, the Church of Elleh block and the live pickup.
items_checks() {
  check_file "$RUN/items.out"
  curl -s -m 10 -H "Host: localhost:$PORT" -o "$RUN/items-list.out" "http://127.0.0.1:$PORT/api/items/list" || true
  # The details (stage 19) are built right after the icons.
  local i
  for i in $(seq 30); do
    grep -qE 'details ready|details failed|details: ' "$DLL_LOG" && break
    sleep 1
  done
  api /api/items > "$RUN/details-status.out"
  curl -s -m 10 -H "Host: localhost:$PORT" -o "$RUN/details.out" "http://127.0.0.1:$PORT/api/details" || true
  # The icon set: its manifest, and what the server sends for each sheet.
  curl -s -m 10 -H "Host: localhost:$PORT" -o "$RUN/icons-manifest.out" "http://127.0.0.1:$PORT/icons/items.json" || true
  : > "$RUN/icons-sheets.out"
  local sheet
  for sheet in items-64.png items-32.png; do
    echo "$sheet $(curl -s -m 20 -H "Host: localhost:$PORT" -o "$RUN/icons-$sheet" -w '%{http_code} %{content_type} %{size_download}' \
      "http://127.0.0.1:$PORT/icons/$sheet" || true) $(head -c 8 "$RUN/icons-$sheet" 2> /dev/null | od -An -tx1 | tr -d ' \n')" >> "$RUN/icons-sheets.out"
    rm -f "$RUN/icons-$sheet"
  done
  [[ -n $SSE_PID ]] && { kill "$SSE_PID" 2> /dev/null || true; wait "$SSE_PID" 2> /dev/null || true; }
  shot "$RUN/page-items.png" "?zoom=3&x=3700&y=7300&items=1" 5000
  python3 -I - "$RUN" "$DLL_LOG" << 'PY' >> "$CHECK_OUT"
import json, os, re, sys
run, log = sys.argv[1], sys.argv[2]
def load(n):
    try:
        return json.load(open(os.path.join(run, n)))
    except (OSError, ValueError):
        return None
def check(ok, text):
    print(("PASS" if ok else "FAIL") + "  " + text)
st = load("items-status.out") or {}
f = load("items-list.out") or {}
check(st.get("state") == "ready" and f.get("entries"), f"/api/items: {st.get('state')}, {len(f.get('entries') or [])} entries, lang {st.get('lang')}, build {st.get('build')}")
text = open(log, errors="replace").read() if os.path.exists(log) else ""
m = re.search(r"items ready: .*", text)
print(f"      DLL log: {m.group(0) if m else 'no items line'}")
m = re.search(r"items: read (\d+) flags in (\d+) µs", text)
check(bool(m), f"flags read in the frame task: {m.group(1) + ' flags in ' + m.group(2) + ' µs' if m else 'never'}")
# The texts (stage 22): from the game's memory, and the same as its files'.
m = re.search(r"texts from the game's memory: .*|texts: not read .*", text)
check(st.get("texts") == "game" and f.get("texts_from") == "game" and bool(m) and "not read" not in m.group(0),
      f"names and texts from the running game: /api/items says {st.get('texts')}, the list {f.get('texts_from')}; DLL log: {m.group(0) if m else 'no texts line'}")
m = re.search(r"mods: .*", text)
print(f"      DLL log: {m.group(0) if m else 'no mods line'}")
if os.path.exists(os.path.join(run, "wayfarers_codex_textdiff.enable")):
    m = re.search(r"texts diff: (\d+) texts compared \(game \| files\), (\d+) differ", text)
    check(bool(m) and int(m.group(1)) > 20000 and int(m.group(2)) == 0,
          "every name and text from the game's memory equals the game's files': "
          + (f"{m.group(1)} compared, {m.group(2)} differ" if m else (re.search(r"texts diff: .*", text) or ["no diff line"])[0]))
    for l in re.findall(r"texts diff: (?!\d+ texts).*", text)[:20]:
        print("      " + l)
# The icons (stage 14a): built after the list, every listed item's icon in
# the set or named as missing in the game's files, both sheets served.
ic = load("icons-manifest.out") or {}
m = re.search(r"icons ready: .*", text)
print(f"      DLL log: {m.group(0) if m else (re.search(r'icons failed.*|icons: panic.*', text) or [None])[0] or 'no icons line'}")
# Every item of the list: the entries', the merchants' wares, what a ware
# is paid with and the bell bearings (stage 24a).
wares = [w for sh in f.get("shops") or [] for w in sh["wares"]]
bells = [sl["bell"] for mm in f.get("merchants") or [] for sl in mm["sells"] if sl.get("bell")]
used = {i.get("ic") for e in f.get("entries") or [] for i in e["items"] if i.get("ic")}
used |= {i.get("ic") for i in wares + bells + [p for w in wares for p in w.get("pay") or []] if i.get("ic")}
ids, missing = set(ic.get("ids") or []), set(ic.get("missing") or [])
check(bool(st.get("icons")) and st.get("icons") == ic.get("build") and len(ids) > 1000 and used == ids | missing and len(missing) <= len(used) // 10,
      f"icon set: build {st.get('icons')}, {len(ids)} icons for {len(used)} used by the list, {len(missing)} not in the game's files, built in {ic.get('build_seconds', 0):.1f} s")
sheets = {l.split()[0]: l.split()[1:] for l in open(os.path.join(run, "icons-sheets.out")) if l.strip()}
want_sheets = {s["file"]: s["bytes"] for s in ic.get("sheets") or []}
check(len(want_sheets) == 2 and all(sheets.get(n, [])[:1] == ["200"] and sheets[n][1] == "image/png" and int(sheets[n][2]) == b
      and sheets[n][3] == "89504e470d0a1a0a" for n, b in want_sheets.items()),
      f"icon sheets served as PNG: {', '.join(f'{n} {b // 1024} KB' for n, b in want_sheets.items())} ({sum(want_sheets.values()) / 1e6:.1f} MB)")
# The details (stage 19): what the game's params and texts say about the
# listed items and bosses, as the game has them (version 1.16.1).
d = load("details.out") or {}
dst = load("details-status.out") or {}
m = re.search(r"details ready: .*", text)
print(f"      DLL log: {m.group(0) if m else (re.search(r'details failed.*|details: .*', text) or [None])[0] or 'no details line'}")
listed = {f"{i['t']}:{i['id']}" for e in f.get("entries") or [] for i in e["items"]}
listed |= {f"{i['t']}:{i['id']}" for i in wares + bells}
di, ds, db = d.get("items") or {}, d.get("skills") or {}, d.get("bosses") or {}
kinds = {}
for v in di.values():
    kinds[v["k"]] = kinds.get(v["k"], 0) + 1
check(bool(dst.get("details")) and dst.get("details") == d.get("build") and len(di) > 0.9 * len(listed) and set(di) <= listed
      and all(kinds.get(k, 0) >= n for k, n in (("weapon", 250), ("armour", 250), ("talisman", 80), ("spell", 100), ("ash", 60), ("spirit", 40), ("goods", 300))),
      f"/api/details: build {dst.get('details')}, facts for {len(di)} of {len(listed)} listed items {dict(sorted(kinds.items()))}, {len(ds)} skills, {len(db)} bosses")
# Equipment and magic always have numbers (a weapon given with a set Ash
# of War has its base weapon's).
NEED = {"weapons", "shields", "armour", "talismans", "sorceries", "incantations", "ashes_of_war", "spirit_ashes"}
bare = sorted({i["name"] for e in f.get("entries") or [] for i in e["items"] if i["cat"] in NEED and f"{i['t']}:{i['id']}" not in di})
check(not bare, f"every listed weapon, shield, armour piece, talisman, spell, Ash of War and spirit ash has facts ({len(bare)} without{': ' + ', '.join(bare[:8]) if bare else ''})")
def facts(key, **want):
    v = di.get(key) or {}
    return all(v.get(k) == w for k, w in want.items()), f"{key} {({k: v.get(k) for k in want})}"
def skill(key):
    return (ds.get(str((di.get(key) or {}).get("skill"))) or {}).get("name")
known = [
    facts("2:9000000", wgt=5.5, atk=[115, 0, 0, 0, 0], scl=["D", "D", "", "", ""], req=[11, 15, 0, 0, 0], crit=100),
    facts("2:34070000", req=[0, 0, 0, 40, 0], atk=[25, 0, 0, 0, 15], scl=["", "", "", "C", ""]),
    facts("4:1040", wgt=1.5),
    facts("1:4710", fp=18, st=29, slots=1, req=[0, 0, 18, 0, 0]),
    facts("1:232000", fp=55),
    facts("1:207000", hp=660),
]
check(all(k[0] for k in known), "known items as the game has them (Uchigatana, Erdtree Seal, Erdtree's Favor, Rock Sling, Lone Wolf Ashes, Mimic Tear Ashes): "
      + "; ".join(k[1] for k in known))
labels = d.get("labels") or {}
if d.get("lang") == "engus":
    u, seal = di.get("2:9000000") or {}, di.get("2:34070000") or {}
    words = {"type": u.get("type"), "skill": skill("2:9000000"), "effect": u.get("fx"), "upgrade": u.get("up"), "seal": seal.get("up"),
             "weight": labels.get("weight"), "scaling": labels.get("scaling"), "ash": (di.get("5:10000") or {}).get("aff")}
    check(words == {"type": "Katana", "skill": "Unsheathe", "effect": ["Causes blood loss buildup"], "upgrade": {"mat": "Smithing Stone [1]", "max": 25},
                    "seal": {"mat": "Somber Smithing Stone [1]", "max": 10}, "weight": "Weight", "scaling": "Attribute Scaling", "ash": "Heavy"},
          f"the game's own words: {words}")
else:
    check(len(labels) >= 40 and (d.get("stats") or {}).get("labels_from_game", 0) >= 40,
          f"labels in the game's language ({d.get('lang')}): {(d.get('stats') or {}).get('labels_from_game')} of {len(labels)} from its menu text")
# Bosses: Margit at Stormveil by his reward's flag (Talisman Pouch).
boss_flags = {e["flag"] for e in f.get("entries") or [] if e.get("source") == "boss" and e.get("who")}
with_row = sum(1 for b in db.values() if b.get("hp"))
margit = db.get("60510") or {}
check(set(map(int, db)) == boss_flags and with_row > 0.9 * len(db)
      and margit.get("hp") == 4174 and margit.get("neg") == [0, 0, -10, 0, 0, 0, 0, 40] and margit.get("res", [0])[4:] == [None, None],
      f"bosses: {len(db)} reward flags, {with_row} with their row; Margit: {margit.get('hp')} HP, absorption {margit.get('neg')}, resistances {margit.get('res')}")
godrick = db.get("171") or {}
check(godrick.get("about") == "1:2950" and godrick.get("pic_of") == "remembrance" and godrick.get("hp", 0) > 5000,
      f"Godrick: {godrick.get('hp')} HP, text and picture from {godrick.get('about')} ({godrick.get('pic_of')})")
dstats = d.get("stats") or {}
print(f"      bosses with a text of the game's: {len(dstats.get('bosses_with_text') or [])}, without: {len(dstats.get('bosses_without_text') or [])}, "
      f"without a row: {dstats.get('bosses_without_row')}; items without facts: {dstats.get('without_facts')}")
noicon = sorted({i["name"] for e in f.get("entries") or [] for i in e["items"] if not i.get("ic")})
print(f"      items without an icon id: {len(noicon)}" + (": " + ", ".join(noicon[:6]) if noicon else ""))
texts = f.get("texts") or {}
check(len(texts) > 1000 and all(len(t.get("caption") or "") <= 1500 for t in texts.values()),
      f"descriptions: {len(texts)} items with the game's text, {sum(1 for t in texts.values() if t.get('info'))} with a summary line")
cats = f.get("categories") or []
check(len(cats) == 27 and len(f.get("groups") or []) == 5 and set(f.get("hidden_at_first") or []) <= set(cats)
      and sum(1 for c in cats if (f.get("category_icons") or {}).get(c)) >= 25,
      f"categories: {len(cats)} in {len(f.get('groups') or [])} groups, {len(f.get('category_icons') or {})} with an icon, hidden at first: {', '.join(f.get('hidden_at_first') or [])}")
stats = f.get("stats") or {}
print(f"      by map: {stats.get('by_map')}")
print(f"      by kind: {stats.get('by_kind')}; by category: {stats.get('by_category')}")
print(f"      unmapped: {stats.get('unmapped_places')}; alternates: {stats.get('entries_with_alternates')}; dungeons: {len(f.get('dungeons') or [])}")
print(f"      by source: {stats.get('by_source')}")
# The Church of Elleh block's treasures and drops (research proof
# B/elleh.json): flag -> item id, count, pixel.
want = {1042367060: (10100, 1, 3650.0, 7208.6), 1042367030: (2901, 1, 3692.0, 7224.7),
        1042367040: (2900, 1, 3780.5, 7213.4), 1042367010: (1190, 2, 3747.1, 7422.4),
        1042367050: (10100, 1, 3811.3, 7381.7), 400049: (8920, 1, 3655.0, 7204.4)}
# Varré's gifts (400030-400032, 60270) have no marker since stage 43: he
# stands in several places. His last drop (400036) has one (stage 68).
varre = [400030, 400031, 400032, 60270]
got = {}
rewards = {}
for e in f.get("entries") or []:
    for p in e["places"]:
        if p["block"] == "m60_42_36" and p.get("x") is not None:
            v = (e["items"][0]["id"], e["items"][0]["n"], p.get("x"), p.get("y"), e.get("source"), e.get("who"))
            if e.get("source") in ("treasure", "enemy"):
                got[e["flag"]] = v
            elif e.get("source") != "gathering":
                rewards[e["flag"]] = v
def differ(got, want):
    return [fl for fl, w in want.items() if not (fl in got and got[fl][:2] == w[:2]
            and abs(got[fl][2] - w[2]) <= 0.1 and abs(got[fl][3] - w[3]) <= 0.1 and got[fl][4:4 + len(w) - 4] == w[4:])]
bad = differ(got, want)
check(not bad and set(got) == set(want), f"Church of Elleh block: {len(got)} entries, expected {len(want)}" + (f"; differ: {bad} extra: {sorted(set(got) - set(want))}" if bad or set(got) != set(want) else ", items and pixels match"))
# Its rewards (stage 11): the Tree Sentinel's Golden Halberd (research:
# 3700, 7249) and Renna's gifts by the church.
want = {530100: (18080000, 1, 3699.9, 7249.2, "boss", "Tree Sentinel"), 60110: (8158, 1, 3677.5, 7210.9, "npc"),
        400390: (232000, 1, 3677.5, 7210.9, "npc"),
        # What the talk scripts hand out (stage 24a): Kalé's.
        400042: (2030, 1, 3655.0, 7204.4, "npc", "Merchant Kalé")}
bad = differ(rewards, want)
check(not bad and set(rewards) == set(want), f"Church of Elleh rewards: {len(rewards)}, expected {len(want)}" + (f"; differ: {bad} extra: {sorted(set(rewards) - set(want))}" if bad or set(rewards) != set(want) else ", boss and NPC rewards, names and pixels match"))
picked = set((load("items-picked.out") or {}).get("flags") or [])
# Quest rewards whose event names no place: listed without a position.
listed = (stats.get("rewards") or {}).get("listed_without_place") or []
# And since stage 43 the gifts of NPCs in several places.
unknown = (stats.get("rewards") or {}).get("npc_place_unknown") or []
noplace = [e for e in f.get("entries") or [] if not any(p.get("x") is not None or p.get("dungeon") for p in e["places"])]
by = {}
for e in noplace:
    m = next((p.get("map") for p in e["places"] if p.get("map")), None) or "no map"
    by[m] = by.get(m, 0) + 1
check(len(noplace) > 0 and sorted(e["flag"] for e in noplace) == sorted(set(listed) | set(unknown)) and all(e["items"] for e in noplace),
      f"quest rewards without a place: {len(noplace)} listed without a marker, as the build reports ({len(listed)} + {len(unknown)} of NPCs in several places); by map {by}"
      + f"; picked up in the test save: {sum(e['flag'] in picked for e in noplace)}")
# Stage 24a: rewards a talk script or another event places, the goods the
# game does not have, the areas, the merchants and their shops.
rs = stats.get("rewards") or {}
check(len(rs.get("placed_by_talk") or []) >= 3 and len(rs.get("placed_by_event") or []) >= 10 and len(listed) <= 15
      and rs.get("talk_entries", 0) >= 50,
      f"rewards placed by a talk script: {len(rs.get('placed_by_talk') or [])}, by the event that sets their flag: {len(rs.get('placed_by_event') or [])}; "
      f"gifts the talk scripts hand out: {rs.get('talk_entries')}; left without a place: {len(listed)} ({rs.get('unplaced_flags')})")
# 17000: the goods some assets give when picked (stage 43), no item. A
# treasure with only such goods is left out before they are read (stage 68).
check(stats.get("goods_not_in_game") == [17000] and stats.get("treasures_without_items", 0) > 0
      and not any(i["name"].startswith("Item ") and i["t"] == 1 for e in f.get("entries") or [] for i in e["items"]),
      f"goods without a param row and a name are left out: {stats.get('goods_not_in_game')}")
areas = {a["id"]: a["name"] for a in f.get("areas") or []}
check(f.get("format") == 22 and areas.get("m10_00") == "Stormveil Castle" and areas.get("m14_00") == "Academy of Raya Lucaria" and len(areas) >= 20,
      f"areas: {len(areas)} blocks with a layout of their own and a name (m10_00: {areas.get('m10_00')})")
ms = f.get("merchants") or []
shops = {s["id"]: s for s in f.get("shops") or []}
mst = stats.get("merchants") or {}
check(len(ms) >= 40 and all(m.get("name") for m in ms) and all(any(p.get("x") is not None for p in m["places"]) for m in ms)
      and all(s["shop"] in shops for m in ms for s in m["sells"]) and all(s["wares"] for s in shops.values())
      and mst.get("talk_scripts_unreadable") == 0 and mst.get("rows_unknown_cost") == 0,
      f"merchants: {len(ms)} with a name and a place, {len(shops)} shops, {mst.get('wares')} wares; by map {mst.get('by_map')}; "
      f"talk scripts {mst.get('talk_scripts')} ({mst.get('talk_scripts_unreadable')} unreadable), with a shop {mst.get('talks_with_shops')}, "
      f"of those without a character {mst.get('talks_without_character')}")
kale = next((m for m in ms if m["id"] == "t800006000"), {"places": [{}], "sells": [{}]})
kw = {w["id"]: w for w in (shops.get(kale["sells"][0].get("shop")) or {"wares": []})["wares"]}
kit = kw.get(8500) or {}
check(kale.get("name") == "Merchant Kalé" and abs(kale["places"][0].get("x", 0) - 3655.0) <= 0.1 and abs(kale["places"][0].get("y", 0) - 7204.4) <= 0.1
      and len(kw) == 18 and (kit.get("runes"), kit.get("q"), kit.get("stock")) == (300, 1, 60120) and kit.get("ic", 0) > 0,
      f"Kalé at the Church of Elleh ({kale['places'][0].get('x')}, {kale['places'][0].get('y')}): {len(kw)} wares; the Crafting Kit: "
      f"{kit.get('runes')} runes, {kit.get('q')} sold, sold-out flag {kit.get('stock')}")
husks = next((m for m in ms if m.get("name") == "Twin Maiden Husks"), {"sells": []})
bells = [s for s in husks["sells"] if s.get("title")]
enia = next((m for m in ms if m.get("name") == "Finger Reader Enia"), {"sells": [{}]})
first = ((shops.get(enia["sells"][0].get("shop")) or {"wares": [{}]})["wares"][0])
check(len(bells) >= 30 and sum(1 for s in bells if s.get("unlock") and s.get("bell")) >= 30
      and not first.get("runes") and "Remembrance" in ((first.get("pay") or [{}])[0].get("name") or ""),
      f"Twin Maiden Husks: {len(husks['sells'])} shops, {len(bells)} behind a bell bearing ({sum(1 for s in bells if s.get('unlock') and s.get('bell'))} with its flag and item); "
      f"Enia's {first.get('name')} is paid with {(first.get('pay') or [{}])[0].get('name')}")
ware_flags = {w[k] for s in shops.values() for w in s["wares"] for k in ("stock", "rel") if w.get(k)} | {s["unlock"] for m in ms for s in m["sells"] if s.get("unlock")}
m = re.search(r"params for the item list: .* (\d+) shop rows", text)
check(m is not None and int(m.group(1)) > 1000, f"DLL log: {m.group(1) if m else '-'} shop rows copied from the game's memory; {len(ware_flags)} flags of wares and bell bearings are read with the items'")
# Stage 43: gathered and mined pickups (stage 45: limited ones among the picked),
# the enemy table's one-time drops, the altars' forms, NPCs in several
# places, all from the params the DLL copied from the game.
es = f.get("entries") or []
byf = {e["flag"]: e for e in es}
gs = stats.get("gathering") or {}
gath = [e for e in es if e.get("source") == "gathering"]
elleh = [e for e in gath if any(p["block"] == "m60_42_36" and p.get("x") is not None for p in e["places"])]
inside = [e for e in gath if any(p.get("dungeon") and p.get("inner") for p in e["places"])]
check(gs.get("assets", 0) > 15000 and gs.get("limited", 0) > 1000 and gs.get("respawning_entries", 0) > 1000
      and len(gath) == gs.get("limited", 0) + gs.get("respawning_entries", 0) and len(elleh) >= 10 and len(inside) > 300
      and all(e["flag"] >= 4000000000 for e in gath),
      f"gathered and mined: {gs.get('assets')} assets, {gs.get('limited')} limited, {gs.get('respawning')} that grow back "
      f"({gs.get('respawning_entries')} entries); {len(elleh)} in the Church of Elleh's block, {len(inside)} inside dungeons")
# Stage 45: gathered keys among the picked flags are limited ones only,
# each with its layout instance; those that grow back never.
gpicked = [byf.get(fl) for fl in picked if fl >= 4000000000]
check(all(e and e["source"] == "gathering" and not e.get("respawns") and isinstance(e.get("instance"), int) for e in gpicked)
      and all(isinstance(e.get("instance"), int) for e in gath if not e.get("respawns")),
      f"gathered among the picked flags: {len(gpicked)}, all limited ones ("
      + ", ".join(f"{e['asset']} {e['items'][0]['name']}" for e in gpicked[:6] if e) + f"); "
      f"every limited one has its layout instance ({gs.get('instance_not_suffix')} not at their name's suffix)")
# Stage 46: pickups that grow back inside a small dungeon, an entry each at
# its spot: the forges' Gas Stones (AEG463_810, lot 4638100) 7, 5 and 8.
gas = {}
for e in gath:
    if e["lot"] == 4638100 and e.get("respawns") and len(e["places"]) == 1 and e["places"][0].get("inner"):
        d = e["places"][0].get("dungeon")
        gas.setdefault(d, set()).add(tuple(e["places"][0]["inner"]))
gas_n = {d: len(v) for d, v in sorted(gas.items(), key=lambda kv: str(kv[0]))}
ri = [e for e in gath if e.get("respawns") and any(p.get("dungeon") for p in e["places"])]
check(gas_n == {"m42_00": 7, "m42_02": 5, "m42_03": 8} and gs.get("respawning_inside", 0) > 500
      and len(ri) == gs.get("respawning_inside") and all(len(e["places"]) == 1 and e["places"][0].get("inner") for e in ri)
      and not any(e.get("asset") or e.get("instance") is not None for e in ri),
      f"grow back inside dungeons: {len(ri)} entries, one each at its spot ({gs.get('respawning_inside')} by the build); "
      f"the forges' Gas Stones {gas_n}")
glove = sum(v for k, v in (gs.get("limited_by_item") or {}).items() if "Glovewort" in k)
stones = sum(v for k, v in (gs.get("limited_by_item") or {}).items() if "Smithing Stone" in k)
check(glove > 200 and stones > 150, f"gathered: {glove} gloveworts, {stones} smithing stones (ore veins and loose stones)")
drops = {fl: byf.get(fl) for fl in (32117700, 12017999, 35007990)}
check(all(e and e["source"] == "enemy" and e["places"] for e in drops.values()) and stats.get("enemy_table_drops", 0) > 200,
      "enemy table: " + ", ".join(f"{fl} {e['items'][0]['name'] if e else '-'}" for fl, e in drops.items())
      + f"; {stats.get('enemy_table_drops')} one-time drops of its chains ({stats.get('enemy_table_drops_known')} already listed)")
forms = rs.get("altar_forms") or []
check(len(forms) == 22 and not any(fl in byf for fl in forms) and 2045477900 in byf,
      f"altar forms left out: {len(forms)} (the Stone-Sheathed Sword {'kept' if 2045477900 in byf else 'missing'})")
unk = rs.get("npc_place_unknown") or []
nomark = lambda fl: fl in byf and not any(p.get("x") is not None or p.get("dungeon") for p in byf[fl]["places"])
check(len(unk) >= 40 and all(nomark(fl) for fl in unk) and all(fl in unk for fl in varre + [400180, 400271, 400170])
      # His last drop: the events place it at the palace alone (stage 68).
      and 400036 not in unk and [p.get("block") for p in byf[400036]["places"]] == ["m12_05"],
      f"NPCs in several places: {len(unk)} gifts and drops without a marker (Varré, Patches, Boc, Alexander among them)")
m = re.search(r"(\d+) assets to pick from, (\d+) enemy lot rows \((\d+) enemies\)", text)
check(m is not None and int(m.group(1)) > 300 and int(m.group(2)) > 400,
      f"DLL log: {m.group(1) if m else '-'} assets to pick from, {m.group(2) if m else '-'} enemy lot rows of {m.group(3) if m else '-'} enemies copied")
mine = [e for e in f.get("entries") or [] if e.get("source") in ("boss", "npc", "map_fragment") and e["flag"] in picked]
print(f"      rewards picked up in the test save: {len(mine)}" + (": " + ", ".join(f"{e['flag']} {e['items'][0]['name']} ({e['source']})" for e in mine[:8]) if mine else ""))
pk = load("pickup.out")
if pk is None:
    print("SKIP  live pickup: not run (ITEMS=1)")
    sys.exit()
check(pk.get("passed"), f"pickup: {pk.get('note')} (already picked in the test save: {pk.get('already_picked')}; {pk.get('distance_m')} m from it)")
flag, at = pk.get("flag"), pk.get("picked_unix_ms")
if not os.path.exists(os.path.join(run, "items-events.out")):
    print("SKIP  page stream of the pickup: not recorded (ITEMS=1)")
    sys.exit()
events = []
for line in open(os.path.join(run, "items-events.out"), errors="replace"):
    t, name, data = line.rstrip("\n").split(" ", 2)
    events.append((int(t), name, json.loads(data)))
first = next((d for _, n, d in events if n == "picked" and "all" in d), None)
check(first is not None and flag not in first["all"], f"page stream: first picked set has {len(first['all']) if first else '-'} flags, without {flag}")
seen = next((t for t, n, d in events if n == "picked" and flag in d.get("add", [])), None)
check(seen is not None and at is not None and 0 <= seen - at <= 2000,
      f"page stream: flag {flag} added {'%d ms after the game set it' % (seen - at) if seen and at else 'never'}")
picked = (load("items-picked.out") or {}).get("flags") or []
check(flag in picked, f"/api/items/picked at the end: {len(picked)} flags, {flag} {'in' if flag in picked else 'missing'}")
PY
}
if [[ $ITEMS == 1 || -f $RUN/items-status.out ]] && [[ $UNSUPPORTED != 1 && $PLACES != 1 && -z $MODS ]]; then
  items_checks
fi

# Stage 45: a gathered pickup picked up through the game, its state read
# live, from the table of unloaded tiles and after the tile loaded again.
gather_checks() {
  check_file "$RUN/gather.out"
  python3 -I - "$RUN" "$DLL_LOG" >> "$RUN/gather.out" << 'PY'
import json, os, re, sys
run, log = sys.argv[1], sys.argv[2]
def load(name):
    try:
        return json.load(open(os.path.join(run, name)))
    except Exception:
        return None
def check(ok, text):
    print(("PASS" if ok else "FAIL") + "  " + text)
text = open(log, errors="replace").read() if os.path.exists(log) else ""
r = load("gathertest.out")
if not r:
    check(False, "gather test: no report (the DLL did not run it)")
    sys.exit()
check(r.get("passed"), f"gather test: {r.get('note')} ({r.get('asset')} key {r.get('key')}, {r.get('presses')} presses, "
      f"{r.get('distance_m')} m from it; already picked in the save: {r.get('already_picked')})")
for name, want in (("live", "loaded"), ("away", "table"), ("back", "loaded")):
    c = r.get(name) or {}
    check(c.get("ok"), f"{name}: picked {c.get('picked')} from {c.get('source')} (want {want}); tile loaded {c.get('tile_loaded')}, "
          f"in the save table {c.get('tile_in_table')}; neighbour {r.get('neighbour')} picked {c.get('neighbour_picked')}")
st = load("items-status.out") or {}
check(st.get("gathered") is True, f"/api/items: gathered state read = {st.get('gathered')}")
picked = (load("items-picked.out") or {}).get("flags") or []
key, nkey = r.get("key"), r.get("neighbour_key")
check(key in picked and nkey not in picked, f"/api/items/picked at the end: key {key} {'in' if key in picked else 'missing'}, "
      f"neighbour {nkey} {'in (wrong)' if nkey in picked else 'not in'}")
f = load("items-list.out") or {}
lim = [e for e in f.get("entries") or [] if e.get("source") == "gathering" and not e.get("respawns")]
check(lim and all(isinstance(e.get("instance"), int) for e in lim),
      f"item list: {len(lim)} limited gathered pickups, all with their layout instance; "
      f"{(f.get('stats') or {}).get('gathering', {}).get('instance_not_suffix')} not at their name's suffix")
for pat in (r"geom: the save table of unloaded tiles (found|was not found)[^\n]*", r"geom: first read[^\n]*",
            r"geom: \d+ listed assets matched[^\n]*", r"items: cost of \d+ polls[^\n]*", r"items: read \d+ flags in[^\n]*"):
    m = re.search(pat, text)
    print("INFO  " + (m.group(0) if m else f"(no log line: {pat})"))
m = re.search(r"geom: (\d+) listed assets matched in the loaded tiles, (\d+) whose part name", text)
check(m is not None and int(m.group(1)) > 0 and m.group(2) == "0",
      f"the instances' offsets: {m.group(1) if m else '-'} listed assets matched by model and instance, their part names agree")
PY
  check "$(no_crash)" "me3 log: no panic, crash or exception"
  check "$(alive)" "game still running at the end"
}
if [[ $GATHER == 1 ]]; then
  [[ -f $RUN/items-list.out ]] || curl -s -m 10 -H "Host: localhost:$PORT" -o "$RUN/items-list.out" "http://127.0.0.1:$PORT/api/items/list" || true
  gather_checks
fi

# A mod package (MODS=<folder>): the item list, texts and icons the game
# run built with the mod's files, against the package's expect.json.
mods_checks() {
  check_file "$RUN/mods.out"
  local get="curl -s -m 20 -H Host:localhost:$PORT" i
  for i in $(seq 30); do
    grep -qE 'details ready|details failed|details: ' "$DLL_LOG" && break
    sleep 1
  done
  api /api/items > "$RUN/items-status.out"
  $get -o "$RUN/items-list.out" "http://127.0.0.1:$PORT/api/items/list" || true
  $get -o "$RUN/details.out" "http://127.0.0.1:$PORT/api/details" || true
  $get -o "$RUN/icons-manifest.out" "http://127.0.0.1:$PORT/icons/items.json" || true
  $get -o "$RUN/mods-items-64.png" "http://127.0.0.1:$PORT/icons/items-64.png" || true
  [[ -n $SSE_PID ]] && { kill "$SSE_PID" 2> /dev/null || true; wait "$SSE_PID" 2> /dev/null || true; }
  shot "$RUN/mods-page.png" "?zoom=3&x=3700&y=7300&items=1" 5000
  python3 -I - "$RUN" "$DLL_LOG" "$MODS" "${MODS_CHECKS:-1}" "${FOLLOW_MODS:-1}" << 'PY' >> "$CHECK_OUT"
import json, os, re, sys
run, log, mods, checks, follow = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4] == "1", sys.argv[5] != "0"
def load(n):
    try:
        return json.load(open(os.path.join(run, n)))
    except (OSError, ValueError):
        return None
def check(ok, text):
    print(("PASS" if ok else "FAIL") + "  " + text)
st = load("items-status.out") or {}
f = load("items-list.out") or {}
entries = f.get("entries") or []
text = open(log, errors="replace").read() if os.path.exists(log) else ""
if not follow:
    # The switch off: nothing of the mod in the list, though the game runs it.
    ex = json.load(open(os.path.join(mods, "expect.json")))
    check("mods: following mods is switched off" in text and "texts from the game's memory" not in text,
          "DLL log: " + ((re.search(r"mods: .*", text) or ["no mods line"])[0]))
    check(st.get("state") == "ready" and st.get("texts") == "files" and st.get("mod_folders") == 0 and len(entries) > 3000,
          f"/api/items: {st.get('state')}, {len(entries)} entries, texts from {st.get('texts')}, {st.get('mod_folders')} mod folders")
    by_flag = {e["flag"]: e for e in entries}
    items = {(i["t"], i["id"]): i for e in entries for i in e["items"]}
    rn, mv, ad = ex["renamed"], ex["moved"], ex["added"]
    e = by_flag.get(mv["flag"]) or {}
    at = [(p.get("x"), p.get("y")) for p in e.get("places") or []]
    check((items.get((rn["t"], rn["id"])) or {}).get("name") == rn["was"] and at == [(3747.1, 7422.4)] and ad["instead_of"] in by_flag,
          f"the list is the game's own: {(items.get((rn['t'], rn['id'])) or {}).get('name')!r} at {at} (the game's: {rn['was']!r} at (3747.1, 7422.4)), "
          f"the treasure the mod replaces (flag {ad['instead_of']}) is {'listed' if ad['instead_of'] in by_flag else 'missing'}")
    ic = load("icons-manifest.out") or {}
    try:
        from PIL import Image
        sheet = Image.open(os.path.join(run, "mods-items-64.png")).convert("RGBA")
        n = (ic.get("ids") or []).index(ex["icon"]["id"])
        px = sheet.getpixel((n % ic["cols"] * 64 + 16, n // ic["cols"] * 64 + 16))[:3]
        check(max(abs(a - b) for a, b in zip(px, ex["icon"]["quarters"][0])) > 40, f"the icon is the game's own, not the mod's picture (pixel {px})")
    except Exception as err:
        check(False, f"the icon: not checked ({err})")
    sys.exit()
m = re.search(r"mods: (\d+) folders \(([^)]*)\), (\d+) files.*", text)
check(bool(m) and int(m.group(1)) >= 1 and int(m.group(3)) >= 1 and "me3" in m.group(2),
      f"the mod's folder is found through me3's launch configuration: {m.group(0) if m else 'no mods line'}")
check(st.get("state") == "ready" and len(entries) > 3000 and st.get("mod_folders", 0) >= 1,
      f"/api/items: {st.get('state')}, {len(entries)} entries, build {st.get('build')}, texts from {st.get('texts')}, "
      f"{st.get('mod_folders')} mod folders, {st.get('mod_files')} map and script files of mods")
for pat in (r"texts from the game's memory: .*|texts: not read .*", r"items: \d+ map layouts and .*", r"items ready: .*",
            r"icons: the menu pictures are a mod's.*", r"icons ready: .*|icons failed.*", r"details ready: .*|details failed.*"):
    m = re.search(pat, text)
    print(f"      DLL log: {m.group(0) if m else 'no line for ' + pat[:24]}")
stats = f.get("stats") or {}
unnamed = sorted({i["name"] for e in entries for i in e["items"] if re.fullmatch(r"(Item|Weapon|Armour|Talisman|Ash of War) \d+", i["name"])})
ic = load("icons-manifest.out") or {}
print(f"      list: by map {stats.get('by_map')}; items without a name of the game's: {len(unnamed)}"
      + (": " + ", ".join(unnamed[:8]) if unnamed else "") + f"; icons {len(ic.get('ids') or [])}, not in the files {len(ic.get('missing') or [])}")
if not checks:
    print("INFO  no expectations for this package (MODS_CHECKS=0): the list is reported only")
    sys.exit()
ex = json.load(open(os.path.join(mods, "expect.json")))
check(stats.get("msb_from_mods") == ex["files"]["map_layouts"] and st.get("texts") == "game",
      f"sources: {stats.get('msb_from_mods')} map layout of the mod's (expected {ex['files']['map_layouts']}), texts from {st.get('texts')}")
by_flag = {e["flag"]: e for e in entries}
def near(e, want):
    return [p for p in (e or {}).get("places") or [] if p.get("block") == want["block"] and p.get("x") is not None
            and abs(p["x"] - want["x"]) <= 0.2 and abs(p["y"] - want["y"]) <= 0.2]
mv = ex["moved"]
e = by_flag.get(mv["flag"])
check(bool(near(e, mv)) and len(e["places"]) == 1,
      f"the moved item: flag {mv['flag']} {e['items'][0]['name'] if e else 'missing'} at {[(p.get('x'), p.get('y')) for p in (e or {}).get('places', [])]}, the mod puts it at ({mv['x']}, {mv['y']})")
ad = ex["added"]
e = by_flag.get(ad["flag"])
check(bool(near(e, ad)) and ad["instead_of"] not in by_flag and e.get("source") == "treasure",
      f"the added item: flag {ad['flag']} {e['items'][0]['name'] if e else 'missing'} ({(e or {}).get('source')}) at "
      f"{[(p.get('block'), p.get('x'), p.get('y')) for p in (e or {}).get('places', [])]}, the mod puts it at ({ad['x']}, {ad['y']}); "
      f"the treasure it replaces (flag {ad['instead_of']}) is {'still listed' if ad['instead_of'] in by_flag else 'gone'}")
items = {(i["t"], i["id"]): i for e in entries for i in e["items"]}
rn = ex["renamed"]
got = items.get((rn["t"], rn["id"])) or {}
cap = ((f.get("texts") or {}).get(f"{rn['t']}:{rn['id']}") or {}).get("caption")
check(got.get("name") == rn["name"] and cap == rn["caption"],
      f"the changed name and text: {got.get('name')!r} (the game's own: {rn['was']!r}), text {cap!r}")
nm = ex["named"]
got = items.get((nm["t"], nm["id"])) or {}
check(got.get("name") == nm["name"], f"the new name: item {nm['id']} is {got.get('name')!r} (nameless in the game's own texts)")
# The icon: the mod's picture in the built sheet.
icon = ex["icon"]
ids = ic.get("ids") or []
try:
    from PIL import Image
    sheet = Image.open(os.path.join(run, "mods-items-64.png")).convert("RGBA")
    at = ids.index(icon["id"])
    cell, cols = 64, ic["cols"]
    x0, y0 = at % cols * cell, at // cols * cell
    seen = [sheet.getpixel((x0 + cx, y0 + cy))[:3] for cy in (16, 48) for cx in (16, 48)]
    ok = all(max(abs(a - b) for a, b in zip(s, w)) <= 16 for s, w in zip(seen, icon["quarters"]))
    sheet.crop((x0, y0, x0 + cell, y0 + cell)).resize((256, 256), Image.NEAREST).save(os.path.join(run, "mods-icon.png"))
    check(ok, f"the new icon: icon {icon['id']} in the built sheet has the mod's picture (quarters {seen}, the mod's {icon['quarters']})")
except Exception as err:
    check(False, f"the new icon: not checked ({err})")
pk = load("pickup.out") or {}
check(pk.get("passed") and pk.get("flag") == mv["flag"],
      f"the moved item picked up in the game where the mod put it: {pk.get('note')} ({pk.get('distance_m')} m from it)")
picked = set((load("items-picked.out") or {}).get("flags") or [])
check(mv["flag"] in picked, f"/api/items/picked at the end: {len(picked)} flags, {mv['flag']} {'in' if mv['flag'] in picked else 'missing'}")
PY
  # The page itself, in a headless browser, against the running game.
  if [[ ${MODS_CHECKS:-1} == 1 && ${FOLLOW_MODS:-1} != 0 ]]; then
    if [[ -n $PAGE_BROWSER ]] && command -v node > /dev/null; then
      node "$ROOT/scripts/page-test.mjs" "$PAGE_BROWSER" "$S/brave-profile" "http://localhost:$PORT" "$RUN" modslive \
        "$MODS/expect.json" >> "$CHECK_OUT" 2>> "$RUN/brave.out" || true
    else
      say "FAIL  page: not checked (no browser)"
    fi
  fi
  check "$(! grep -qiE 'items failed|items: panic|icons: panic|icons failed|details failed|panic' "$DLL_LOG" && echo 1)" "no panic or failure in the DLL log"
  check "$(no_crash)" "me3 log: no panic, crash or exception"
  check "$(alive)" "game still running at the end"
}
if [[ -n $MODS && $UNSUPPORTED != 1 ]]; then
  mods_checks
fi

# The places: the list and symbols as the game run built them, the save's
# lit graces and defeated bosses, the grace lit live, and the page itself.
places_checks() {
  check_file "$RUN/places.out"
  # The symbols are cut after the places are ready.
  local i
  for i in $(seq 30); do
    [[ $(api /api/places | field symbols) == True ]] && break
    sleep 1
  done
  api /api/places > "$RUN/places-status.out"
  local get="curl -s -m 10 -H Host:localhost:$PORT"
  $get -o "$RUN/places-list.out" "http://127.0.0.1:$PORT/api/places/list" || true
  $get -o "$RUN/places-symbols.out" "http://127.0.0.1:$PORT/api/places/symbols" || true
  api /api/guide > "$RUN/guide-api.out"
  $get -o "$RUN/places-details.out" "http://127.0.0.1:$PORT/api/details" || true
  rm -rf "${RUN:?}/places-symbols"
  mkdir -p "$RUN/places-symbols"
  local icon
  for icon in $(python3 -I -c 'import json, sys
try: print(*[s["icon"] for s in json.load(open(sys.argv[1]))["symbols"]])
except Exception: pass' "$RUN/places-symbols.out"); do
    $get -o "$RUN/places-symbols/$icon.png" "http://127.0.0.1:$PORT/places/symbol/$icon.png" || true
  done
  [[ -n $SSE_PID ]] && { kill "$SSE_PID" 2> /dev/null || true; wait "$SSE_PID" 2> /dev/null || true; }
  python3 -I - "$RUN" "$DLL_LOG" << 'PY' >> "$CHECK_OUT"
import json, os, sys
run, log = sys.argv[1], sys.argv[2]
def load(n):
    try:
        return json.load(open(os.path.join(run, n)))
    except (OSError, ValueError):
        return None
def check(ok, text):
    print(("PASS" if ok else "FAIL") + "  " + text)
    return ok
st = load("places-status.out") or {}
check(st.get("state") == "ready" and st.get("symbols") is True,
      f"/api/places: {st.get('state')}, build {st.get('build')}, {st.get('count')} places, symbols {st.get('symbols')}"
      + (f", error {st.get('error')}" if st.get("error") else ""))
f = load("places-list.out") or {}
places = f.get("places") or []
kinds = {}
for p in places:
    kinds[p["kind"]] = kinds.get(p["kind"], 0) + 1
maps = {}
for p in places:
    maps[p["map"]] = maps.get(p["map"], 0) + 1
check(kinds.get("grace", 0) >= 300 and kinds.get("boss", 0) >= 100 and len(kinds) >= 20
      and all(kinds.get(k, 0) >= n for k, n in (("catacombs", 15), ("cave", 15), ("legacy", 8), ("church", 15), ("evergaol", 8))),
      f"places by kind: {dict(sorted(kinds.items()))}")
dlc = maps.get("dlc", 0)
check(maps.get("overworld", 0) >= 500 and maps.get("underground", 0) >= 30 and (dlc == 0 or dlc >= 100),
      f"places by map: {dict(sorted(maps.items()))}" + ("" if dlc else " (no DLC installed)"))
by_id = {p["id"]: p for p in places}
def at(pid, name, map_, x, y, tol=1.0):
    p = by_id.get(pid)
    ok = bool(p) and p["map"] == map_ and abs(p["x"] - x) <= tol and abs(p["y"] - y) <= tol and (name is None or p.get("name") == name)
    return ok, f"{pid} {p.get('name') if p else 'missing'} at {(p['x'], p['y']) if p else '-'} on {p['map'] if p else '-'}"
# Known places: the pixels of the map alignment checks (stages 2 and 7).
known = [at("g61423600", None, "overworld", 3671.3, 7216.7), at("g100001", None, "overworld", 3302.8, 6828.9),
         at("g120203", None, "underground", 4939.9, 6928.3), at("p100000", None, "overworld", 3212.0, 6781.0)]
if dlc:
    known.append(at("g61464000", None, "dlc", 4797.6, 6237.9))
check(all(k[0] for k in known), "known places on each map at their pixels: " + "; ".join(k[1] for k in known))
lang = f.get("lang")
if lang == "engus":
    names = {pid: (by_id.get(pid) or {}).get("name") for pid in ("g61423600", "p100000", "p300200")}
    check(names == {"g61423600": "Church of Elleh", "p100000": "Stormveil Castle", "p300200": "Stormfoot Catacombs"},
          f"names from the game's text: {names}")
else:
    named = sum(1 for p in places if p.get("name"))
    check(named > len(places) * 0.9, f"names in the game's language ({lang}): {named} of {len(places)} named")
# Regions and dungeons (stage 19).
with_region = sum(1 for p in places if p.get("region"))
if lang == "engus":
    regions = {pid: ((by_id.get(pid) or {}).get("region"), (by_id.get(pid) or {}).get("dungeon")) for pid in ("g61423600", "g100003", "p300200", "g300200")}
    check(regions == {"g61423600": ("Limgrave", None), "g100003": ("Stormveil Castle", None), "p300200": ("Limgrave", "m30_02"), "g300200": ("Limgrave", "m30_02")}
          and with_region > 0.95 * len(places),
          f"regions and dungeons: {regions}; {with_region} of {len(places)} places have a region")
else:
    check(with_region > 0.95 * len(places), f"regions: {with_region} of {len(places)} places have one")
stats = f.get("stats") or {}
# Stage 24b: the places stage 14b could not place, by the game's own rows
# followed backwards; what is left has no name (rows the game does not use).
late = [at("g190000", None, "overworld", 4677.8, 3927.6), at("b510030", None, "overworld", 2775.6, 6649.8),
        at("b510230", None, "overworld", 4710.5, 4007.3), at("b510320", None, "underground", 5387.8, 7141.8),
        at("b510330", None, "underground", 5025.5, 6283.3)]
# Bosses whose own row has no name take their health bar's (the Scadutree
# Avatar, the Mountaintops' Erdtree Avatars): no boss is left out.
if dlc:
    late.append(at("b510620", "Scadutree Avatar" if lang == "engus" else None, "dlc", 5647.6, 4206.3))
late.append(at("b65050", "Erdtree Avatar" if lang == "engus" else None, "overworld", 6228.0, 2106.3))
check(all(k[0] for k in late) and stats.get("graces_unmapped") == 0 and stats.get("points_unmapped") == 0
      and stats.get("bosses_unplaced") == 0,
      "places tied to the map from the other side: " + "; ".join(k[1] for k in late)
      + f"; rows without a place and a name: {stats.get('unused_rows')}; bosses unplaced {stats.get('bosses_unplaced')}")
if lang == "engus":
    regions = {pid: (by_id.get(pid) or {}).get("region") for pid in ("g190000", "b510230", "b510320", "b510330")}
    check(regions == {"g190000": "Stone Platform", "b510230": "Stone Platform", "b510320": "Siofra River", "b510330": "Nokron, Eternal City"},
          f"their regions: {regions}")
# The bosses' fights, texts and pictures (the details, built with the list).
det = load("places-details.out") or {}
db = det.get("bosses") or {}
ds = det.get("stats") or {}
fights = {k: v for k, v in db.items() if len(v.get("fight") or []) > 1}
def fight_of(flag):
    return [(m.get("name"), m.get("hp"), m.get("ph"), bool(m.get("shares"))) for m in (db.get(str(flag)) or {}).get("fight") or []]
check(len(fights) >= 20 and all(m.get("hp", 0) > 0 or m.get("same") for v in fights.values() for m in v["fight"]),
      f"details: {len(db)} boss entries, {len(fights)} with a fight of several health bars ({len(ds.get('fights') or [])} bosses)")
if lang == "engus":
    rennala, duo, godfrey = fight_of(197), fight_of(510140), fight_of(510070)
    check([m[2] for m in rennala] == [1, 2] and rennala[0][1] != rennala[1][1]
          and [m[0] for m in duo] == ["Godskin Duo", "Godskin Apostle", "Godskin Noble"] and [m[3] for m in duo] == [False, True, True]
          and [m[0] for m in godfrey] == ["Godfrey, First Elden Lord", "Hoarah Loux, Warrior"],
          f"fights: Rennala {rennala}; Godskin Duo {duo}; Godfrey {godfrey}")
by, pics = ds.get("texts_by") or {}, ds.get("pictures_by") or {}
with_text, without = ds.get("bosses_with_text") or [], ds.get("bosses_without_text") or []
check(len(with_text) >= 100 and len(without) <= 40 and sum(by.get(k, 0) for k in ("ashes", "named", "mention")) >= 30,
      f"boss texts: {len(with_text)} bosses with a text of the game {by}, {len(without)} without; pictures {pics}")
print("      without a text: " + ", ".join(without)[:900])
print(f"      left out: no place {stats.get('no_place')}, graces unmapped {stats.get('graces_unmapped')}, "
      f"points unmapped {stats.get('points_unmapped')}, bosses unplaced {stats.get('bosses_unplaced')}, unnamed {stats.get('unnamed')}")
# Symbols: every one the places use is cut and served as a PNG.
sym = (load("places-symbols.out") or {}).get("symbols") or []
used = sorted({p["icon"] for p in places if p["icon"]})
have = {s["icon"] for s in sym}
def png(icon):
    try:
        b = open(os.path.join(run, "places-symbols", f"{icon}.png"), "rb").read()
    except OSError:
        return None
    if b[:8] != b"\x89PNG\r\n\x1a\n":
        return None
    return int.from_bytes(b[16:20], "big"), int.from_bytes(b[20:24], "big")
sizes = {s["icon"]: png(s["icon"]) for s in sym}
check(len(used) >= 60 and set(used) <= have and all(sizes.values()),
      f"symbols: {len(used)} used by the places, {len(sym)} cut, {sum(1 for v in sizes.values() if v)} served as PNG"
      + (f"; missing {sorted(set(used) - have)}" if set(used) - have else ""))
g = next((s for s in sym if s["icon"] == 1), None)
check(bool(g) and 40 <= g["w"] <= 120 and abs(g["ax"] - g["w"] / 2) < 2 and sizes.get(1) and sizes[1][0] >= 60,
      f"the grace's symbol: drawn {g and (g['w'], g['h'])}, anchor {g and (g['ax'], g['ay'])}, picture {sizes.get(1)}")
# The save: lit graces and defeated bosses.
picked = set((load("items-picked.out") or {}).get("flags") or [])
found = lambda p: any(fl in picked for fl in p["flags"])
graces = [p for p in places if p["kind"] == "grace"]
lit = [p for p in graces if found(p)]
gc = (load("guide-api.out") or {}).get("graces") or {}
check(len(lit) >= 2 and "g61423600" in {p["id"] for p in lit} and abs(len(lit) - gc.get("discovered", -99)) <= 3,
      f"graces lit in the test save: {len(lit)} of {len(graces)} by the places' flags, {gc.get('discovered')} of {gc.get('known')} "
      f"by the guide's own read of the game")
print("      lit: " + ", ".join(sorted(p.get("name") or p["id"] for p in lit))[:600])
bosses = [p for p in places if p["kind"] == "boss"]
beaten = [p for p in bosses if found(p)]
# The test save's character may have defeated none: then the page must
# show none (its count is compared below).
print(("PASS" if beaten else "INFO") + f"  bosses defeated in the test save: {len(beaten)} of {len(bosses)}"
      + (": " + ", ".join(p["name"] for p in beaten[:10]) if beaten else " (none yet: the page must show none)"))
shown = [p for p in places if p["kind"] not in ("grace", "boss") and found(p)]
print(f"      other places discovered: {len(shown)} of {len(places) - len(graces) - len(bosses)}")
# The grace lit live.
pk = load("pickup.out")
if pk is None:
    print("SKIP  live grace: not run")
    sys.exit()
flag, at_ms = pk.get("flag"), pk.get("picked_unix_ms")
grace = next((p for p in graces if flag in p["flags"]), None)
check(pk.get("passed") and grace is not None,
      f"a grace lit in the game: {grace.get('name') if grace else flag}: {pk.get('note')} "
      f"(lit before the run: {pk.get('already_picked')}; {pk.get('distance_m')} m from it)")
events = []
for line in open(os.path.join(run, "items-events.out"), errors="replace"):
    t, name, data = line.rstrip("\n").split(" ", 2)
    events.append((int(t), name, json.loads(data)))
first = next((d for _, n, d in events if n == "picked" and "all" in d), None)
check(first is not None and flag not in first["all"], f"page stream: first set has {len(first['all']) if first else '-'} flags, without {flag}")
seen = next((t for t, n, d in events if n == "picked" and flag in d.get("add", [])), None)
check(seen is not None and at_ms is not None and 0 <= seen - at_ms <= 2000,
      f"page stream: flag {flag} added {'%d ms after the game set it' % (seen - at_ms) if seen and at_ms else 'never'}")
check(flag in picked, f"/api/items/picked at the end: {len(picked)} flags, {flag} {'in' if flag in picked else 'missing'}")
# A boss whose reward flags were set in this run (a slot's own copy of the
# test save): defeated, with its rewards picked up (stage 24b).
df = load("wayfarers_codex_defeat.json")
defeated = None
if df is None:
    print("SKIP  a boss defeated in the run: not in a slot (the flags are set in a slot's copy of the test save only)")
else:
    dflags = df.get("flags") or []
    boss = next((p for p in bosses if dflags and set(dflags) <= set(p["flags"])), None)
    check(df.get("passed") and boss is not None,
          f"a boss's reward flags set in the game: {boss.get('name') if boss else dflags}: {df.get('note')} "
          f"(left out, a flag set before: {df.get('already_set')})")
    check(first is not None and not set(dflags) & set(first["all"]),
          f"page stream: the first set has none of {dflags}: the boss was not defeated before")
    at = df.get("set_unix_ms")
    seen = [next((t for t, n, d in events if n == "picked" and fl in d.get("add", [])), None) for fl in dflags]
    check(bool(seen) and all(t is not None and 0 <= t - at <= 2000 for t in seen),
          "page stream: the flags added " + ", ".join("%d ms" % (t - at) if t is not None else "never" for t in seen) + " after the game set them")
    check(bool(dflags) and set(dflags) <= picked and boss is not None and found(boss),
          f"/api/items/picked at the end: {dflags} {'in' if set(dflags) <= picked else 'missing'}: the boss counts as defeated")
    if boss is not None:
        defeated = {"id": boss["id"], "x": boss["x"], "y": boss["y"], "map": boss["map"], "name": boss.get("name"), "rewards": len(boss["flags"])}
# What the page must show (scripts/page-test.mjs placeslive).
ow = [p for p in graces if p["map"] == "overworld"]
unlit = next((p for p in ow if not found(p)), None)
json.dump({"total": len(places), "graces": f"{sum(1 for p in ow if found(p))} / {len(ow)}",
           "bosses": "%d / %d" % (sum(1 for p in bosses if p["map"] == "overworld" and found(p)), sum(1 for p in bosses if p["map"] == "overworld")),
           "lit": grace and {"x": grace["x"], "y": grace["y"], "name": grace.get("name")},
           "unlit": unlit and {"x": unlit["x"], "y": unlit["y"], "name": unlit.get("name")},
           "defeated": defeated,
           "elleh": {"x": 3671.3, "y": 7216.7}},
          open(os.path.join(run, "places-expect.json"), "w"))
PY
  check "$(grep -q 'places ready: build' "$DLL_LOG" && echo 1)" "DLL log: $(grep -o 'places ready: .*' "$DLL_LOG" | tail -1)"
  check "$(grep -q 'place symbols ready' "$DLL_LOG" && echo 1)" "DLL log: $(grep -o 'place symbols ready.*' "$DLL_LOG" | tail -1)"
  check "$(! grep -qi 'places: panic\|places failed' "$DLL_LOG" && echo 1)" "no panic or failure in the places build"
  # The page itself, in a headless browser, against the running game.
  if [[ -f $RUN/places-expect.json ]] && [[ -n $PAGE_BROWSER ]] && command -v node > /dev/null; then
    node "$ROOT/scripts/page-test.mjs" "$PAGE_BROWSER" "$S/brave-profile" "http://localhost:$PORT" "$RUN" placeslive \
      "$RUN/places-expect.json" >> "$CHECK_OUT" 2>> "$RUN/brave.out" || true
  else
    say "FAIL  page: not checked (no expectations, or no browser)"
  fi
  check "$(no_crash)" "me3 log: no panic, crash or exception"
  check "$(alive)" "game still running at the end"
}
if [[ $PLACES == 1 && $UNSUPPORTED != 1 ]]; then
  places_checks
fi

# The explored map (EXPLORED=1): told apart per character, grown by the
# self-test's walk, served live, written to the data folder, and the run
# before's cells read back after this restart.
explored_checks() {
  check_file "$RUN/explored.out"
  # The DLL writes a growing explored map every 10 s.
  sleep 12
  api /api/explored > "$RUN/explored-api.json"
  api /api/position > "$RUN/explored-position.json"
  local key
  key=$(grep -o 'character in the game: slot[0-9x]*-[0-9a-f]*' "$DLL_LOG" | tail -1 | sed 's/.*: //')
  check "$([[ -n $key ]] && echo 1)" "DLL log: the character told apart (${key:-none}; the key holds no name)"
  check "$(grep -q "explored map: character $key" "$DLL_LOG" && echo 1)" "DLL log: $(grep -o 'explored map: character .*' "$DLL_LOG" | tail -1)"
  python3 -I - "$RUN" "$key" >> "$CHECK_OUT" << 'PY'
import json, os, sys
run, key = sys.argv[1], sys.argv[2]
def check(ok, what):
    print(("PASS  " if ok else "FAIL  ") + what)
try:
    api = json.load(open(os.path.join(run, "explored-api.json")))
except Exception:
    api = {}
pos = {}
try:
    pos = json.load(open(os.path.join(run, "explored-position.json"))).get("map") or {}
except Exception:
    pass
cells = set((api.get("maps") or {}).get("overworld", []))
check(bool(api.get("character")) and api.get("recording") is True,
      f"/api/explored: a character, recording {api.get('recording')}")
check(len(cells) > 0, f"/api/explored: {len(cells)} cells explored on the overworld")
cm, grid = api.get("cell_m", 64), api.get("grid", 256)
here = None
if pos.get("name") == "overworld" and pos.get("live"):
    here = int(pos["y"] // cm) * grid + int(pos["x"] // cm)
check(here is not None and here in cells, f"the cell where the character stands ({pos.get('x', 0):.0f}, {pos.get('y', 0):.0f}) is explored")
path = os.path.join(run, "wayfarers_codex", "explored", f"{key}.json")
try:
    saved = json.load(open(path))
    file_cells = set(saved["maps"].get("overworld", []))
    check(cells <= file_cells and saved["character"]["key"] == key,
          f"written to explored/{key}.json: {len(file_cells)} cells, all served ones in it")
except Exception as e:
    check(False, f"written to explored/{key}.json: {e}")
before = json.load(open(os.path.join(run, "explored-before.json"))).get(key)
if before is None:
    print(f"INFO  restart: no explored map of {key} before this run (its first run): run EXPLORED=1 once more")
else:
    b = set(before.get("overworld", []))
    check(bool(b) and b <= cells, f"restart: all {len(b)} cells of the run before are served again ({len(cells - b)} new)")
PY
  check "$(! grep -qi 'panic' "$DLL_LOG" && echo 1)" "DLL log: no panic"
  check "$(no_crash)" "me3 log: no panic, crash or exception"
  check "$(alive)" "game still running at the end"
  # For the next EXPLORED=1 run, in whichever slot.
  mkdir -p "$EXPLORED_LAST"
  cp "$RUN/wayfarers_codex/explored"/*.json "$EXPLORED_LAST/" 2> /dev/null || true
}
if [[ $EXPLORED == 1 && $UNSUPPORTED != 1 && $result == "self-test finished" ]]; then
  explored_checks
fi

# The logbook (LOGBOOK=1): the character's readings, the self-test's walk
# on the trail, the files; in a slot a death and the respawn after it.
logbook_checks() {
  check_file "$RUN/logbook.out"
  local died=0
  [[ -f $RUN/wayfarers_codex_death.enable ]] && died=1
  # The death comes 5 s after the self-test; the respawn's load after it.
  # The totals are written every 10 s.
  sleep $((died == 1 ? 40 : 12))
  api /api/logbook > "$RUN/logbook-api.json"
  api "/api/logbook/events?limit=1000" > "$RUN/logbook-events.json"
  api "/api/logbook/trail?map=overworld" > "$RUN/logbook-trail.json"
  local key
  key=$(grep -o 'character in the game: slot[0-9x]*-[0-9a-f]*' "$DLL_LOG" | tail -1 | sed 's/.*: //')
  check "$(grep -q 'logbook: the character.s data read' "$DLL_LOG" && echo 1)" "DLL log: $(grep -o 'logbook: the character.s data read.*' "$DLL_LOG" | tail -1)"
  check "$(grep -q "logbook: character $key" "$DLL_LOG" && echo 1)" "DLL log: $(grep -o 'logbook: character .*' "$DLL_LOG" | tail -1)"
  [[ $died == 1 ]] && check "$(grep -q 'logbook test: the character.s hit points set to 0' "$DLL_LOG" && echo 1)" "DLL log: the test death was made"
  python3 -I - "$RUN" "$key" "$died" >> "$CHECK_OUT" << 'PY'
import json, os, sys
run, key, died = sys.argv[1], sys.argv[2], sys.argv[3] == "1"
def check(ok, what):
    print(("PASS  " if ok else "FAIL  ") + what)
def load(name):
    try:
        return json.load(open(os.path.join(run, name)))
    except Exception:
        return {}
v, ev, tr = load("logbook-api.json"), load("logbook-events.json"), load("logbook-trail.json")
c = v.get("character") or {}
t = v.get("totals") or {}
check(c.get("key") == key and bool(key), f"/api/logbook: the character {c.get('key')} (the explored map's key)")
lvl = c.get("level")
check(isinstance(lvl, int) and 1 <= lvl <= 713, f"level {lvl}")
a = c.get("attributes") or {}
names = ["vigor", "mind", "endurance", "strength", "dexterity", "intelligence", "faith", "arcane"]
ok = len(a) == 8 and all(isinstance(a.get(n), int) and 1 <= a[n] <= 99 for n in names)
check(ok, "attributes " + " ".join(str(a.get(n)) for n in names))
if ok and isinstance(lvl, int):
    # The game's rule: level = sum of the attributes - 79.
    check(sum(a.values()) - 79 == lvl, f"the attributes add up to the level ({sum(a.values())} - 79)")
check(isinstance(c.get("runes_held"), int), f"runes held {c.get('runes_held')}")
check(isinstance(c.get("ng_cycle"), int) and 0 <= c["ng_cycle"] <= 7, f"NG cycle {c.get('ng_cycle')}")
e = c.get("equipment") or {}
check(all(isinstance(e.get(k), list) for k in ["right", "left", "armour", "talismans"]),
      f"equipment: {e}")
# The character card (stage 52): the armour by its place (an armour id
# tells it too: its hundreds digit) and the weapon held in each hand.
slots = e.get("armour_slots")
check(isinstance(slots, list) and len(slots) == 4 and sorted(x for x in slots if x) == sorted(e.get("armour") or [])
      and all(x is None or x // 100 % 10 == i for i, x in enumerate(slots)), f"armour by place (head, chest, arms, legs) {slots}")
for hand in ("right", "left"):
    h = e.get("held_" + hand)
    check(h == 110000 or h in (e.get(hand) or []), f"{hand} hand holds {h}")
n = c.get("equipment_names")
if n is None:
    print("INFO  equipment names: none yet (the item list's names come after its build)")
else:
    check(all(isinstance(x, str) and x for x in n.values()), f"equipment names: {', '.join(n.values())}")
check(isinstance(t.get("play_seconds"), int) and t["play_seconds"] > 0, f"play time {t.get('play_seconds')} s")
check(t.get("graces_lit") is not None, f"counted from the save: {t.get('graces_lit')} graces lit, {t.get('items_picked')} items, {t.get('bosses_defeated')} bosses, {t.get('quests_done')} quests")
print(f"INFO  walked {t.get('walked_m')} m, ridden {t.get('ridden_m')} m, explored {t.get('explored_pct')}")
pieces = tr.get("pieces") or []
check(sum(len(p) for p in pieces) >= 2, f"/api/logbook/trail: {len(pieces)} pieces, {sum(len(p) for p in pieces)} points on the overworld")
check(all((v.get("settings") or {}).get(x) is True for x in ("record", "trail", "journey")), f"settings {v.get('settings')}")
events = ev.get("events") or []
kinds = [x.get("kind") for x in events]
print(f"INFO  events: {', '.join(reversed(kinds)) or 'none'}")
if died:
    deaths = [x for x in events if x.get("kind") == "death"]
    check(len(deaths) == 1, f"one death event ({len(deaths)})")
    check(t.get("deaths") == 1, f"deaths {t.get('deaths')}")
    # The test's own warps before the death are travel; the respawn after it is not.
    td = max((x.get("t") or 0) for x in deaths) if deaths else 0
    after = [x for x in events if x.get("kind") == "travel" and (x.get("t") or 0) >= td]
    check(not after, f"the respawn is no travel (travel after the death: {len(after)})")
    if deaths:
        d = deaths[0]
        check(d.get("map") == "overworld" and d.get("region"), f"died at {d.get('x')}, {d.get('y')} in {d.get('region')}")
book = os.path.join(run, "wayfarers_codex", "logbook", key)
check(os.path.isfile(os.path.join(book, "totals.json")), f"logbook/{key}/totals.json written")
check(os.path.isfile(os.path.join(book, "trail-overworld.bin")), f"logbook/{key}/trail-overworld.bin written")
if died:
    check(os.path.isfile(os.path.join(book, "events.jsonl")), f"logbook/{key}/events.jsonl written")
PY
  # The logbook as the page shows it, the character card at its top
  # (stage 52), with the test save's gear and the game's icons.
  rm -f "$RUN/logbook.png"
  node "$ROOT/scripts/page-shot.mjs" "$PAGE_BROWSER" "$S/brave-profile" "http://localhost:$PORT/#logbook" "$RUN/logbook.png" 15000 > /dev/null 2>&1
  check "$([[ -s $RUN/logbook.png ]] && echo 1)" "screenshot of the logbook: $RUN/logbook.png"
  check "$(! grep -qi 'panic\|crashed' "$DLL_LOG" && echo 1)" "DLL log: no panic"
  check "$(no_crash)" "me3 log: no panic, crash or exception"
  check "$(alive)" "game still running at the end"
}
if [[ $LOGBOOK == 1 && $UNSUPPORTED != 1 && $result == "self-test finished" ]]; then
  logbook_checks
fi

# The death waypoint (DEATH=1, stage 51): the test death, the respawn, the
# bloodstain as the next waypoint; then reaching and hiding, with the
# waypoints moved under the live player.
death_checks() {
  check_file "$RUN/death.out"
  local waited=0 wait_s=180
  if [[ -n $DEATH_IN ]]; then
    # Stage 50c: to the respawn's grace first, then the go with the point.
    python3 -I "$ROOT/scripts/death-in.py" setup "$PORT" "$RUN" "$DLL_LOG" $DEATH_IN >> "$CHECK_OUT" 2>&1 \
      || say "FAIL  the death's setup stopped with an error"
    wait_s=300
  fi
  until grep -q 'route: the .* is the next waypoint' "$DLL_LOG" || ((waited >= wait_s)); do
    sleep 3
    waited=$((waited + 3))
  done
  say "INFO  death waypoint after ${waited}s"
  check "$(grep -q 'logbook test: the character.s hit points set to 0' "$DLL_LOG" && echo 1)" "DLL log: the test death was made"
  say "INFO  $(grep -o 'death: respawned.*' "$DLL_LOG" | tail -1)"
  check "$(grep -q "death: respawned; .*the game's bloodstain is" "$DLL_LOG" && echo 1)" "DLL log: the game's bloodstain was read after the respawn"
  check "$(grep -q 'route: the runes dropped is the next waypoint' "$DLL_LOG" && echo 1)" "DLL log: it became the next waypoint"
  sleep 5
  python3 -I - "$PORT" "$DLL_LOG" "$DEATH_IN" >> "$CHECK_OUT" << 'PY'
import json, math, re, sys, time, urllib.request
port, log = sys.argv[1], open(sys.argv[2], errors="replace").read()
base, host = f"http://127.0.0.1:{port}", f"localhost:{port}"

def call(path, body=None, method=None):
    req = urllib.request.Request(base + path, method=method or ("GET" if body is None else "PUT"),
                                 data=None if body is None else json.dumps(body).encode(),
                                 headers={"Host": host, "Origin": f"http://{host}", "Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=10) as r:
        return json.load(r)

def check(ok, what):
    print(("PASS  " if ok else "FAIL  ") + what)

def the_route():
    return next((r for r in call("/api/data")["routes"] if r["id"] == "death-check"), None)

def states(r):
    done = {d["waypoint"]: d["state"] for d in r["progress"]}
    return [(w["name"], done.get(w["id"], "pending")) for w in r["waypoints"]]

r = the_route()
w = r["waypoints"]
check([v["name"] for v in w] == ["Your runes", "first", "second"] and w[0].get("death") is True and r["next"] == 0,
      f"route: {states(r)}, next {r['next']}")
death = w[0]
print(f"INFO  death waypoint: {death['map']} {death['x']:.1f}, {death['y']:.1f}, height {death.get('h')}")
m = re.findall(r"died at (\w+) ([-\d.]+), ([-\d.]+);", log)
if m:
    mp, x, y = m[-1]
    off = math.hypot(death["x"] - float(x), death["y"] - float(y))
    check(mp == death["map"] and off < 10, f"the bloodstain is where the character died ({off:.1f} m off)")
else:
    check(False, "the log says where the character died")
t = call("/api/guide").get("target") or {}
check(t.get("waypoint") == death["id"] and t.get("name") == "Your runes",
      f"the in-game guide leads to it (target {t.get('name')!r}, {t.get('distance_m')} m, on the player's map {t.get('on_player_map')})")

if sys.argv[3:4] != [""]:
    sys.exit()  # DEATH_IN: scripts/death-in.py checks the rest

# The respawn is off the open map: the run warps back to it.
for _ in range(60):
    p = call("/api/position")
    here = p.get("map") or {}
    if p.get("status") == "tracking" and here.get("live"):
        break
    time.sleep(3)
check(p.get("status") == "tracking" and here.get("live"), f"back on the open map at {here.get('x')}, {here.get('y')}")

def move(name):
    """Puts the waypoint of that name under the live player."""
    r = the_route()
    at = call("/api/position")["map"]
    for v in r["waypoints"]:
        if v["name"] == name:
            v.update(x=at["x"], y=at["y"])
            v.pop("h", None)
    call("/api/routes/death-check", {k: r[k] for k in ("rev", "name", "radius_m", "waypoints")})
    time.sleep(3)
    return the_route()

r = move("first")
check(states(r) == [("Your runes", "pending"), ("first", "reached"), ("second", "pending")] and r["next"] == 0,
      f"the owner's next waypoint ticks off, the death's stays next: {states(r)}")
r = move("Your runes")
check(states(r) == [("first", "reached"), ("second", "pending")] and r["hidden"] == [],
      f"reached, the death waypoint goes: {states(r)}, hidden {r['hidden']}")
r = move("second")
d = call("/api/data")
check(d["active"] is None and d["finished"] == "death-check" and len(r["hidden"]) == 2 and len(r["waypoints"]) == 2,
      f"walked to its end: not followed, all hidden, kept (active {d['active']}, finished {d['finished']})")
PY
  if [[ -n $DEATH_IN ]]; then
    python3 -I "$ROOT/scripts/death-in.py" check "$PORT" "$RUN" "$DLL_LOG" $DEATH_IN >> "$CHECK_OUT" 2>&1 \
      || say "FAIL  the death's checks stopped with an error"
  fi
  check "$(! grep -qi 'panic\|crashed' "$DLL_LOG" && echo 1)" "DLL log: no panic"
  check "$(no_crash)" "me3 log: no panic, crash or exception"
  check "$(alive)" "game still running at the end"
}
if [[ $DEATH == 1 && $UNSUPPORTED != 1 && $result == "self-test finished" ]]; then
  death_checks
fi

# Any item's details and icon (ITEM_DETAILS=1, stage 36): items the
# game has whether or not the item list names them, with the numbers of
# their exact id (the game's 1.16 params: Longsword 110 physical, Heavy at
# +10 105 x 1.51, Moonveil at +3 73 and 87 x 1.435).
item_details_checks() {
  check_file "$RUN/item-details.out"
  local waited=0
  # The answers come once the item list is built.
  until [[ $(curl -s -o /dev/null -w '%{http_code}' -m 5 -H "Host: localhost:$PORT" "http://127.0.0.1:$PORT/api/details/item?t=weapon&id=2000000") == 200 ]]; do
    ((waited >= 600)) && break
    sleep 5
    waited=$((waited + 5))
  done
  say "INFO  item details answered after ${waited}s"
  local q
  for q in "weapon 2000000" "weapon 2000110" "weapon 9060003" "protector 1500000" "talisman 1000" "goods 10100" "2 31000000"; do
    set -- $q
    api "/api/details/item?t=$1&id=$2" > "$RUN/item-$1-$2.json"
  done
  local codes=""
  for q in "t=spoon&id=1" "t=weapon&id=x" "t=talisman&id=999999" "t=weapon"; do
    codes+="$(curl -s -o /dev/null -w '%{http_code}' -m 5 -H "Host: localhost:$PORT" "http://127.0.0.1:$PORT/api/details/item?$q") "
  done
  local t0 t1 t2
  t0=$(date +%s%N)
  curl -s -m 60 -H "Host: localhost:$PORT" "http://127.0.0.1:$PORT/api/icon?id=10040" -o "$RUN/icon-10040.png" -w '%{http_code} %{content_type}' > "$RUN/icon-first.txt" || true
  t1=$(date +%s%N)
  curl -s -m 60 -H "Host: localhost:$PORT" "http://127.0.0.1:$PORT/api/icon?id=10040" -o "$RUN/icon-10040b.png" > /dev/null || true
  t2=$(date +%s%N)
  local missing
  missing=$(curl -s -o /dev/null -w '%{http_code}' -m 60 -H "Host: localhost:$PORT" "http://127.0.0.1:$PORT/api/icon?id=65000")
  say "INFO  icon 10040: first $(((t1 - t0) / 1000000)) ms (cut), again $(((t2 - t1) / 1000000)) ms (kept)"
  api /api/logbook > "$RUN/item-logbook.json"
  python3 -I - "$RUN" "$codes" "$missing" >> "$CHECK_OUT" << 'PY'
import json, os, struct, sys
run, codes, missing = sys.argv[1], sys.argv[2].split(), sys.argv[3]
def check(ok, what):
    print(("PASS  " if ok else "FAIL  ") + what)
def load(name):
    try:
        return json.load(open(os.path.join(run, name)))
    except Exception:
        return {}
def show(v):
    keys = ["name", "icon", "k", "type", "level", "atk", "scl", "aff", "neg", "poise", "wgt", "upgrade"]
    return json.dumps({k: v[k] for k in keys if k in v}, ensure_ascii=False)
ls = load("item-weapon-2000000.json")
check(ls.get("name") == "Longsword" and ls.get("icon") == 10040 and ls.get("atk") == [110, 0, 0, 0, 0]
      and ls.get("scl") == ["D", "D", "", "", ""] and ls.get("req") == [10, 10, 0, 0, 0] and bool(ls.get("caption")),
      "a starting weapon (Longsword): " + show(ls))
check((ls.get("upgrade") or {}).get("affinity") is not None and (ls.get("upgrade") or {}).get("level") == 0
      and (ls.get("skills") or {}).get(str(ls.get("skill"))) is not None, f"... standard affinity, level 0, its skill: {ls.get('upgrade')}")
h = load("item-weapon-2000110.json")
u = h.get("upgrade") or {}
check(h.get("name") == "Heavy Longsword +10" and h.get("icon") == 10040 and h.get("level") == 10
      and h.get("atk") == [158, 0, 0, 0, 0] and (h.get("scl") or [""])[0] == "B" and h.get("aff"),
      "an upgraded, infused weapon (Heavy Longsword +10: 105 x 1.51): " + show(h))
check(u.get("row") == 2000100 and u.get("level") == 10 and u.get("reinforce") == 110 and u.get("affinity_id") == 1,
      f"... which level and affinity: {u}")
m = load("item-weapon-9060003.json")
mu = m.get("upgrade") or {}
check(m.get("name") == "Moonveil +3" and m.get("atk") == [104, 124, 0, 0, 0] and m.get("scl") == ["E", "C", "C", "", ""]
      and mu.get("max") == 10 and mu.get("affinity_id") is None and m.get("icon", 0) > 0,
      "a somber weapon at +3 (Moonveil: 73 and 87 x 1.435): " + show(m))
a = load("item-protector-1500000.json")
check(a.get("name") == "Knight Helm" and a.get("k") == "armour" and a.get("icon", 0) > 0 and a.get("poise") == 8
      and len(a.get("neg") or []) == 8 and "upgrade" not in a, "an armour piece (Knight Helm): " + show(a))
t = load("item-talisman-1000.json")
check(t.get("name") == "Crimson Amber Medallion" and t.get("k") == "talisman" and t.get("icon", 0) > 0
      and t.get("wgt") == 0.3 and bool(t.get("caption")), "a talisman (Crimson Amber Medallion): " + show(t))
g = load("item-goods-10100.json")
check(g.get("name") == "Smithing Stone [1]" and g.get("icon", 0) > 0 and g.get("k") == "goods", "goods (Smithing Stone [1]): " + show(g))
k = load("item-2-31000000.json")
check(k.get("name") == "Kite Shield" and k.get("k") == "weapon" and k.get("grd"), "a type by its number (2: Kite Shield): " + show(k))
check(codes == ["400", "400", "404", "400"], f"bad questions: unknown type, no number, unknown item, no id: {' '.join(codes)}")
first = open(os.path.join(run, "icon-first.txt")).read() if os.path.exists(os.path.join(run, "icon-first.txt")) else ""
png = open(os.path.join(run, "icon-10040.png"), "rb").read() if os.path.exists(os.path.join(run, "icon-10040.png")) else b""
size = struct.unpack(">II", png[16:24]) if png[:8] == b"\x89PNG\r\n\x1a\n" else None
check(first.startswith("200 image/png") and size == (128, 128), f"/api/icon?id=10040: {first}, {size}")
again = open(os.path.join(run, "icon-10040b.png"), "rb").read() if os.path.exists(os.path.join(run, "icon-10040b.png")) else b""
check(again == png and os.path.isfile(os.path.join(run, "wayfarers_codex", "icons", "one", "10040.png")),
      "... kept in the data folder (icons/one/10040.png) and served again from there")
check(missing == "404", f"an icon id the atlas does not have: {missing}")
c = (load("item-logbook.json").get("character") or {})
eq, icons, names = c.get("equipment") or {}, c.get("equipment_icons"), c.get("equipment_names") or {}
ids = [str(i) for k in ["right", "left", "armour", "talismans"] for i in (eq.get(k) or [])]
if not ids:
    print("INFO  no equipment on /api/logbook to check")
else:
    check(isinstance(icons, dict) and all(icons.get(i, 0) > 0 for i in ids),
          f"the logbook's equipment has its icons: {icons}")
    print(f"INFO  equipment: {', '.join(names.get(i, i) for i in ids)}")
PY
  # Each equipped item: its details answer names it as the logbook does.
  python3 -I - "$RUN/item-logbook.json" << 'PY' > "$RUN/item-equipped.txt"
import json, sys
try:
    c = json.load(open(sys.argv[1])).get("character") or {}
except Exception:
    c = {}
eq = c.get("equipment") or {}
for k, t in [("right", "weapon"), ("left", "weapon"), ("armour", "protector"), ("talismans", "talisman")]:
    for i in eq.get(k) or []:
        print(t, i, (c.get("equipment_names") or {}).get(str(i), ""))
PY
  local kind id name got
  while read -r kind id name; do
    got=$(api "/api/details/item?t=$kind&id=$id" | python3 -I -c 'import json,sys
try: print(json.load(sys.stdin).get("name") or "")
except Exception: print("")')
    check "$([[ -n $got && $got == "$name" ]] && echo 1)" "equipped $kind $id: the details name it as the logbook does ($got)"
  done < "$RUN/item-equipped.txt"
  check "$(grep -q 'item details: single items and icons are answered' "$DLL_LOG" && echo 1)" "DLL log: $(grep -o 'item details: single items.*' "$DLL_LOG" | tail -1)"
  check "$(! grep -qi 'panic\|crashed' "$DLL_LOG" && echo 1)" "DLL log: no panic"
  check "$(no_crash)" "me3 log: no panic, crash or exception"
  check "$(alive)" "game still running at the end"
}
if [[ $ITEM_DETAILS == 1 && $UNSUPPORTED != 1 && $result == "self-test finished" ]]; then
  item_details_checks
fi

# Travel to a grace from the page (TRAVEL=1, stage 55).
if [[ $TRAVEL == 1 && $UNSUPPORTED != 1 && $result == "self-test finished" ]]; then
  check_file "$RUN/travel.out"
  python3 -I "$ROOT/scripts/travel-test.py" "$PORT" "$RUN" "$DLL_LOG" >> "$RUN/travel.out" 2>&1 \
    || say "FAIL  the travel test stopped with an error"
  api /api/traveltest > "$RUN/traveltest.out"
  check "$(no_crash)" "me3 log: no panic, crash or exception"
  check "$(alive)" "game still running at the end"
fi

# The kill count (KILLS=1): the kill test's report, the overview, the file,
# the watch's cost.
kills_checks() {
  check_file "$RUN/kills.out"
  local i
  for i in $(seq 1 120); do
    api /api/killtest > "$RUN/killtest-api.json"
    grep -q '"finished": true' "$RUN/killtest-api.json" && break
    sleep 1
  done
  # The totals are written every 10 s.
  sleep 12
  api /api/logbook > "$RUN/kills-logbook.json"
  local key
  key=$(grep -o 'character in the game: slot[0-9x]*-[0-9a-f]*' "$DLL_LOG" | tail -1 | sed 's/.*: //')
  check "$(grep -q 'kill test finished' "$DLL_LOG" && echo 1)" "DLL log: $(grep -o 'kill test finished.*' "$DLL_LOG" | tail -1)"
  grep -o 'kill test: the game.s list has.*' "$DLL_LOG" | tail -1 | cut -c1-600 | sed 's/^/INFO  DLL log: /' >> "$CHECK_OUT"
  grep -o 'kills: .*' "$DLL_LOG" | head -16 | sed 's/^/INFO  DLL log: /' >> "$CHECK_OUT"
  python3 -I - "$RUN" "$key" >> "$CHECK_OUT" << 'PY'
import json, os, sys
run, key = sys.argv[1], sys.argv[2]
def check(ok, what):
    print(("PASS  " if ok else "FAIL  ") + what)
def load(name):
    try:
        return json.load(open(os.path.join(run, name)))
    except Exception:
        return {}
kt, v = load("killtest-api.json"), load("kills-logbook.json")
check(kt.get("finished") is True, f"the kill test finished ({kt.get('note') or 'no note'})")
print(f"INFO  the game's list: {kt.get('listed')} characters, the farthest {kt.get('farthest_m')} m (all watched)")
cases = {c.get("name"): c for c in kt.get("cases", [])}
what = {
    "bullet": "the player's projectile kills an enemy beside the player",
    "far": "the player's projectile kills an enemy past 85 m",
    "enemy-bullet": "another character's projectile kills an enemy beside the player",
    "partner": "killed by another player's handle (set in memory)",
    "fall-near": "no killer, beside the player (set in memory): the radius rule",
    "fall-far": "no killer, 20 to 60 m away (set in memory)",
    "gone": "a summon the game no longer knows, near (set in memory): the radius rule",
    "summon": "the player's own spirit summon's projectile kills an enemy",
    "partner-summon": "the same summon marked as a partner's kills an enemy",
}
for name, text in what.items():
    c = cases.get(name) or {}
    check(c.get("ok") is True,
          f"case {name} ({text}): expected {c.get('expect')}, got {c.get('got')} "
          f"({c.get('npc_param')} {c.get('model')}, {c.get('dist_m')} m, killed by {c.get('killer')})")
far = cases.get("far") or {}
check((far.get("dist_m") or 0) > 80, f"the far kill was past the old watch range of 80 m ({far.get('dist_m')} m)")
exp = kt.get("expected")
check(exp == 5, f"five deaths must count ({exp})")
check(kt.get("counted") == exp, f"counted after the cases: {kt.get('counted')} of {exp}")
check(kt.get("counted_later") == exp, f"counted five seconds later (once per death): {kt.get('counted_later')} of {exp}")
br = kt.get("by_rule") or {}
check((br.get("player"), br.get("summon"), br.get("near")) == (2, 1, 2), f"the watch's counts by rule: {br}")
pct, us, mx = kt.get("frame_pct"), kt.get("per_frame_us"), (kt.get("cost") or {}).get("max_us")
looks = (kt.get("cost") or {}).get("looks")
check(isinstance(pct, (int, float)) and pct < 0.1,
      f"the watch's cost: {us and round(us, 2)} µs a frame, {pct and round(pct, 4)} % of a 60 fps frame "
      f"(under 0.1 %), longest look {mx} µs, {looks} looks")
t = v.get("totals") or {}
k = v.get("kills") or []
check((t.get("kills") or 0) + (t.get("critters") or 0) == exp, f"/api/logbook totals.kills {t.get('kills')} + critters {t.get('critters')}")
check(sum(x.get("count", 0) for x in k if not x.get("critter")) == t.get("kills") and sum(x.get("count", 0) for x in k if x.get("critter")) == (t.get("critters") or 0),
      f"kills[]: {[(x.get('name'), x.get('model'), x.get('count'), 'critter' if x.get('critter') else 'enemy') for x in k]}")
killed = {c.get("npc_param") for c in kt.get("cases", []) if c.get("ok") and c.get("expect") != "none"}
listed = {p for x in k for p in x.get("npc_param_ids", [])}
check(killed and killed <= listed, f"the kills' rows listed ({sorted(killed)} in {sorted(listed)})")
check(t.get("kills_near") == sum(x.get("near", 0) for x in k if not x.get("critter")), f"totals.kills_near {t.get('kills_near')} (the radius rule's, enemies only)")
check(sum(x.get("near", 0) for x in k) == 2, f"kills[].near: {[(x.get('model'), x.get('count'), x.get('near')) for x in k]}")
check(all(set(x) >= {"name", "npc_name_id", "model", "npc_param_ids", "count", "near", "regions"} for x in k), "kills[] has the contract's fields")
rk = sum(r.get("kills", 0) for r in v.get("regions") or [])
check(rk == t.get("kills"), f"regions[].kills add up: {[(r.get('region'), r.get('kills')) for r in v.get('regions') or [] if r.get('kills')]}")
check((v.get("settings") or {}).get("kills") is True, f"settings {v.get('settings')}")
try:
    tj = json.load(open(os.path.join(run, "wayfarers_codex", "logbook", key, "totals.json")))
except Exception:
    tj = {}
check(tj.get("kills") == exp and tj.get("kills_near") == 2 and bool(tj.get("kill_params")), f"logbook/{key}/totals.json: kills {tj.get('kills')}, near {tj.get('kills_near')}, rows {sorted((tj.get('kill_params') or {}).keys())}")
s = kt.get("survey") or []
print(f"INFO  survey: {len(s)} characters; teams {sorted({x.get('team') for x in s})}, types {sorted({x.get('chr_type') for x in s})}")
PY
  check "$(! grep -qi 'panic\|crashed' "$DLL_LOG" && echo 1)" "DLL log: no panic"
  check "$(no_crash)" "me3 log: no panic, crash or exception"
  check "$(alive)" "game still running at the end"
}
if [[ $KILLS == 1 && $result == "self-test finished" ]]; then
  kills_checks
fi
guard "the game run"
echo "desktop guard: no menu entry, icon or file type outside the prefix" >> "$RUN/save.out"

# 4. Summary.
echo "result: $result after $(($(date +%s) - start))s"
echo "status changes:"
sed 's/^/  /' "$RUN/status.out"
python3 -I "$ROOT/scripts/run-test-summary.py" "$RUN"
if [[ $WALK == 1 ]]; then
  echo "world state checks:"
  sed 's/^/  /' "$RUN/gates.out" 2> /dev/null || echo "  none"
  echo "dungeon plan checks:"
  sed 's/^/  /' "$RUN/plan.out" 2> /dev/null || echo "  none"
fi
if [[ $DEPTH == 1 ]]; then
  echo "depth checks:"
  sed 's/^/  /' "$RUN/depth.out" 2> /dev/null || echo "  none (the self-test did not finish)"
fi
if [[ $LAN == 1 ]]; then
  echo "lan checks:"
  sed 's/^/  /' "$RUN/lan.out" 2> /dev/null || echo "  none (the self-test did not finish)"
fi
if [[ $RELEASE_DLL == 1 ]]; then
  echo "release checks:"
  sed 's/^/  /' "$RUN/release.out" 2> /dev/null || echo "  none"
fi
if [[ $UNSUPPORTED == 1 ]]; then
  echo "unsupported checks:"
  sed 's/^/  /' "$RUN/unsupported.out" 2> /dev/null || echo "  none (the DLL did not report it)"
fi
[[ -f $RUN/items.out && $PLACES != 1 ]] && { echo "item checks:"; sed 's/^/  /' "$RUN/items.out"; }
[[ -n $MODS ]] && { echo "mod package checks:"; sed 's/^/  /' "$RUN/mods.out" 2> /dev/null || echo "  none (the self-test did not finish)"; }
[[ $PLACES == 1 ]] && { echo "places checks:"; sed 's/^/  /' "$RUN/places.out" 2> /dev/null || echo "  none"; }
[[ $EXPLORED == 1 ]] && { echo "explored checks:"; sed 's/^/  /' "$RUN/explored.out" 2> /dev/null || echo "  none (the self-test did not finish)"; }
[[ $LOGBOOK == 1 ]] && { echo "logbook checks:"; sed 's/^/  /' "$RUN/logbook.out" 2> /dev/null || echo "  none (the self-test did not finish)"; }
[[ $DEATH == 1 ]] && { echo "death checks:"; sed 's/^/  /' "$RUN/death.out" 2> /dev/null || echo "  none (the self-test did not finish)"; }
[[ $GATHER == 1 ]] && { echo "gathered pickup checks:"; sed 's/^/  /' "$RUN/gather.out" 2> /dev/null || echo "  none"; }
[[ $KILLS == 1 ]] && { echo "kill checks:"; sed 's/^/  /' "$RUN/kills.out" 2> /dev/null || echo "  none (the self-test did not finish)"; }
[[ $TRAVEL == 1 ]] && { echo "travel checks:"; sed 's/^/  /' "$RUN/travel.out" 2> /dev/null || echo "  none (the self-test did not finish)"; }
[[ $ITEM_DETAILS == 1 ]] && { echo "item details checks:"; sed 's/^/  /' "$RUN/item-details.out" 2> /dev/null || echo "  none (the self-test did not finish)"; }
[[ $READONLY == 1 ]] && { echo "read-only data folder checks:"; sed 's/^/  /' "$RUN/readonly.out"; }
[[ $PORT_BUSY == 1 ]] && { echo "port in use checks:"; sed 's/^/  /' "$RUN/port.out"; }
[[ $WIN_ME3 == 1 ]] && { echo "windows me3 checks:"; sed 's/^/  /' "$RUN/win.out"; }
[[ $GUIDE == 1 ]] && { echo "guide checks:"; sed 's/^/  /' "$RUN/guide.out"; }
[[ $FRAME == 1 && $QUESTS != 1 ]] && { echo "frame checks:"; sed 's/^/  /' "$RUN/frame.out"; }
[[ $QUESTS == 1 ]] && { echo "quests checks:"; sed 's/^/  /' "$RUN/quests.out" 2> /dev/null || echo "  none"; }
if [[ $ERSC == 1 ]]; then
  echo "seamless co-op checks:"
  sed 's/^/  /' "$RUN/ersc.out" 2> /dev/null || echo "  none"
fi
echo "saves:"
sed 's/^/  /' "$RUN/save.out" "$RUN/saves.out" 2> /dev/null || echo "  not checked"
echo "  save files opened or written during the run: $(awk '$2 != "watching" {print $3}' "$RUN/saves-watch.out" 2> /dev/null | sort -u | tr '\n' ' ')"
echo "dll log:"
sed 's/^/  /' "$RUN/wayfarers_codex.log" 2> /dev/null | tail -20
[[ -s $RUN/page.png ]] && echo "page screenshot: $RUN/page.png" || echo "page screenshot: none (see $RUN/brave.out)"
if ls "$RUN"/walk_*.png > /dev/null 2>&1; then
  echo "walk screenshots: $(ls "$RUN"/walk_*.png | wc -l) in $RUN"
fi
if ls "$RUN"/tour_*.png > /dev/null 2>&1; then
  echo "tour screenshots: $(ls "$RUN"/tour_[0-9]*.png | wc -l) of the page, $(ls "$RUN"/tour_game_*.png 2> /dev/null | wc -l) of the game in $RUN"
fi
if ls "$RUN"/guide_[0-9]*.json > /dev/null 2>&1; then
  echo "guide at each tour grace (next waypoint, distance, fast travel):"
  for f in "$RUN"/guide_[0-9]*.json; do
    python3 -I -c 'import json,sys
try: g=json.load(open(sys.argv[1])) or {}
except Exception: g={}
t=g.get("target") or {}
ft=t.get("fast_travel") or {}
d=t.get("distance_m")
print("  %s: next %s %s, %s, on the map %s, fast travel %s" % (sys.argv[1].rsplit("_",1)[1][:2], t.get("index"), t.get("name"),
  "%.0f m" % d if d is not None else "-", t.get("on_player_map"),
  ("grace %s (%.0f m from it)" % (ft.get("name") or ft.get("grace"), ft.get("distance_m"))) if ft else "none"))' "$f"
  done
fi
echo "files: $RUN"
