# Several test games at once

The scripted game runs used to share one lock (`$S/game.lock`, where `$S`
is the scratch folder), so only one game, page test or verify run could go
at a time. Game slots let several run side by side.

## Use

    scripts/game-slot.sh scripts/run-test.sh
    scripts/game-slot.sh env TOUR=1 scripts/run-test.sh
    scripts/game-slot.sh scripts/verify.sh
    CODEX_SLOTS=3 scripts/game-slot.sh ...      # more slots (default 2)

`game-slot.sh` waits for a free slot, runs the command with `CODEX_SLOT` set
and keeps the slot until the command ends. Nothing the command starts
keeps the slot afterwards (the lock files are closed for it).

## What a slot changes (`scripts/slot.sh`)

- **Scratch:** every script writes into `$S/slot-<n>`: run folders, Steam
  folders and Wine prefixes, release zips, browser profiles, logs. The
  portable me3 and downloads are links to the shared ones. Until a slot has
  built its own map, the page test uses the shared one.
- **Ports:** the DLL serves on 47830 + n (the test flag file
  `wayfarers_codex_port.txt` next to the DLL; only a test build reads it, a
  release's DLL serves on 47811 in a slot too, one such run at a time),
  the page test's preview on 47850 + n.
- **Prefix and save:** every game runs in a Steam folder and Wine prefix
  of the slot's own (`$S/slot-<n>/slot-steam`; the co-op and Windows-flow
  runs keep their own kinds of folder), with a fresh copy of the test save
  each run and me3's redirect to it. The player's save folder is only read
  (the copy) and watched: it must see nothing.
- **Other games:** a run refuses to start beside the player's own game
  (see below), beside a test run from outside the slots and beside one of
  the same slot; "is the game still running" counts only the slot's own
  game.

Runs outside a slot are unchanged: port 47811, the player's prefix with
me3's redirect to the test save.

## Beside the owner's game

    CODEX_BESIDE_OWNER=1 CODEX_SLOTS=1 scripts/game-slot.sh env DEPTH=1 scripts/run-test.sh

Only when the owner allowed it for that run, and in a slot only (outside
one the scripts refuse it). The owner's game then no longer blocks the
run; a game of the same slot still does. The run is gentle: gamescope
always headless (the show-games flag file and `SHOW_GAMES` are ignored, no
window appears), 30 frames a second (`VKD3D_FRAME_RATE`,
`DXVK_FRAME_RATE`, gamescope `-r 30`), the game and its gamescope under
`nice -n 19 ionice -c3`. One game (`CODEX_SLOTS=1`), one short run at a time.
The run stops only what runs under its own gamescope and uses the slot's
port, prefix and copy of the test save, as every slot run does. Check
afterwards that the owner's game is still running.

## Whose game is it

Never told by paths: a test game carries the owner's real
`STEAM_COMPAT_DATA_PATH` too (the harness starts Proton with the slot's
own; inside the Wine session it becomes the real one, and `WINEPREFIX`
stays the slot's). The harness marks what it starts instead: `run-test.sh`
exports `CODEX_TEST_GAME`, `game-slot.sh` `CODEX_SLOT`, and every process of a
test game inherits them. An `eldenring.exe` without a mark, or Steam's
`reaper` with `SteamLaunch AppId=1245620`, is the owner's
(`owner_games` in `scripts/slot.sh`). Scripts outside the harness ask
`scripts/owner-game.sh` (exit 0: the owner is playing).

## The save-folder check

The test game never writes the owner's save folder; it is watched anyway
(`scripts/save-gate.py`). Without the owner's game, any use of a save file
there stops the run and any change fails it. When the owner's game runs
beside a slot run (allowed with `CODEX_BESIDE_OWNER=1`, or started during the
run), their game and Steam write `ER0000.sl2`, `ER0000.sl2.bak` and
`steam_autocloud.vdf`: those are reported as INFO and reads are ignored.
Everything else still stops or fails the run: the co-op names
(`ER0000.co2`, `ER0000.codextest`), the test save, any new or removed file.
`CODEX_SAVES_DIR=<folder>` (slot runs only) watches a copy of the save folder
instead, to try this without touching the real one.

## The old lock

`game-slot.sh` holds `$S/game.lock` shared, so a run started the old way
(`flock -o $S/game.lock <command>`, exclusive) waits for all slots and the
slots wait for it. Always use `flock -o`: without it, a program the
command starts (a preview server, a browser, Wine's services) inherits the
lock and keeps it after the command ends.

## Memory

Each game takes about 2.5 to 5 GB. With 30 GB and builds running beside,
two slots are the default; check free memory before raising `CODEX_SLOTS`.

## Lock watcher

`scripts/lock-watch.sh` (unattended, one line per event) stops processes
that keep a lock after their run ended: only when the process that took
the lock (from `/proc/locks`) is gone and the lock is still held, seen
twice in a row 30 s apart. A live run's detached helpers (Wine's services)
are left alone. Locks held over 60 minutes are only logged.

## Graphics

Games in an own prefix (every slot and the co-op runs) start with the
game's low graphics settings (`GraphicsConfig.xml` in the test prefix:
quality low, ambient occlusion, depth of field, motion blur and
anti-aliasing off), which spares the graphics card when several games run;
the guide's runs (`GUIDE=1`) keep full graphics for their screenshots.
`TEST_GRAPHICS=full` or `low` overrides. A test game takes about 4 GB of
memory either way, so the number of slots is bound by memory: four on a
32 GB PC.
