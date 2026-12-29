# Which tests when

Not every change needs every test. While working, run the tests that touch
the change; the full set runs once, for a release.

## While working

- **Always:** `QUICK=1 scripts/verify.sh` (format, clippy for Linux and
  Windows, unit tests, the Windows build, script syntax, the page test).
  Skips the tests under Wine, the release zip and the reproducible build.
- **Page test, browser and size:** every tab is 1280 x 800, whatever the
  browser's window leaves it; `PAGE_SIZE=1280x657` looks at another size
  (checks that click a fixed map point under the bar then fail).
  `PAGE_BROWSER=<path to firefox>` runs the same checks in Firefox, on a
  profile and home folder of its own (`scripts/firefox-bridge.mjs`). A failed
  check leaves a picture of the page, `fail-<phase>-<n>.png`, in the page
  test's scratch folder.
- **Writing page checks:** give `check` its condition as a function
  (`await check("...", async () => ...)`): it looks again until the
  condition holds, instead of once after a pause. Clicks are held for 80 ms
  like a person's, so a control that is drawn anew meanwhile fails.
- **Page test, only some phases:** `PAGE_PHASES="main items"
  scripts/page-test.sh` (phases: main, persist (needs main), version (the mod's
  version on the page, the note after an update), lan, windows,
  maps, nodlc, paths, items, itemsold, places, springs (the
  spiritsprings' marks, their Layers row, the popup, spoiler-free, a path
  and a planned route through a made-up spring), quests (the Quests tab, the
  NPC markers, spoiler-free, Go here, with made-up questlines), search,
  guide, guidenone,
  quick: quick routes, Go here, right-click, the explored map, hover
  help, the panel's collapse button; pad: the page with a controller (a
  stand-in for the Gamepad API) and with keys only (stage 54),
  `PAD_SHOTS=<folder>` takes screenshots; bestorder: Add all from the Items
  tab, a dungeon's popup and a box drawn on the map, the summary, the
  include-done box, the limit, Best order with undo, a new waypoint put
  where it adds the least walking, its setting and fallbacks (stage 53);
  waypoints: the death waypoint in the
  list, passed waypoints and walked routes going from sight, the question
  on a walked route, its guide bar, Delete at the top; details: the facts in the popups of items,
  bosses and places, with made-up details; logbook: the Logbook view against the
  preview's own logbook (a made-up history through the real recorder, a
  live death, settings and forget on the server); logbookfix: the
  Logbook's edge cases and every number of a made-up character, from a
  fake server inside the test (`LOGBOOK_SHOTS=<folder>` takes both
  phases' screenshots); polish: the next-waypoint bar
  at the bottom and the layers box, the phone's tool bar and drawer, a waypoint on a
  place, the details as a sheet on phones, at 1280, 390 and 360 px;
  gathered: gathered and mined pickups, without and with their picked-up
  state read (stage 45); merchants: the merchants' markers, stock and wares, the search, the
  areas' item lists and the legacy dungeon's popup, with made-up data;
  lookup: reward chips of items the item list does not name, their icon
  from `/api/icon` and their details from `/api/details/item`, with a
  made-up game in the preview's `PREVIEW_LOOKUP` folder).
  `QUICK=1 PAGE_PHASES=... scripts/verify.sh` passes them on.
- **Game runs**, only the ones the change touches (all through
  `scripts/game-slot.sh`, see `docs/test-slots.md`):

| Changed | Run |
|---|---|
| position, tracker, coordinates, maps | self-test (`run-test.sh`), `TOUR=1` |
| the tracker's frame (physics origin) | `FRAME=1` as well |
| items, rewards, icons, the details | `ITEMS=1` (`FRESH_ITEMS=1` when the list's or the details' format or content changes: it removes both) |
| the picked-up state of gathered pickups (the geometry reader, `crates/codex-dll/src/geom.rs`) | the gathered page phase; `GATHER=1` in a slot (picks a Trina's Lily or Arteria Leaf near the Church of Elleh in the slot's copy of the test save; checks the reader live, with the tile unloaded after a warp away, and after the warp back) |
| travel to a grace from the page (`/api/travel`, `crates/codex-dll/src/travel.rs`, `web/travel.js`) | `TRAVEL=1` (the refusals, the setting, travels between lit graces of the test save with the position checked, from a rest at a grace, to a grace of the underground and of the DLC lit in the run's copy of the save; `scripts/travel-test.py`) and the travel page phase |
| any single item's details and icon (`/api/details/item`, `/api/icon`, the logbook's equipment icons) | `ITEM_DETAILS=1` (a starting weapon, armour, a talisman, upgraded weapons; an icon cut and kept; the equipment's icons) and the lookup page phase |
| places, symbols, bosses (fights, texts, pictures, the defeated state) | `PLACES=1` (`FRESH_PLACES=1 FRESH_ITEMS=1` when a format or the content changes). In a slot the run also sets the reward flags of a boss of `DEFEAT` in its own copy of the test save and checks that the page shows it defeated with its rewards picked up; outside a slot that part is skipped |
| quests (the NPCs' places, the questlines, the Quests tab) | the quests page phase; `QUESTS=1` (sets quest flags in the test save copy and checks the list, the flags and the page; the list rebuilds itself when the questlines or the places change) |
| where texts and files are read from (the game's memory, mods' files) | `ITEMS=1 FRESH_ITEMS=1 TEXT_DIFF=1` (every text from the game's memory against the text files: none may differ) and `MODS=<package>` (below) |
| guide, grace light, effects | `GUIDE=1` (`ERSC=1 GUIDE=1` when it touches co-op) |
| walking paths | the path page phase; `WALK=1` when the graph changes (a case's words: `flags=+id,-id` sets or clears event flags before its warp, `items=+id,-id` counts key items as held or not for the paths, `expect=<min>-<max>` the path's metres, `closed=<gate id>\|none` the closed way it must end at, `via=<kind>\|none` the connection it must take; checked in `gates.out`); `DEPTH=1` for waypoint heights and the connections between the maps |
| the calculated network (`exact_*.bin`), the gates or their table | `scripts/stock-tests.sh` (needs the stock paths; its first question is whether each table fits them) and `scripts/routes/run.sh <old commit>` (places reached, ways changed, doors; a check without its data says SKIPPED). A table is made for the points of one build of the map's path file: after a change to how that file is built, make the tables anew and put the new digests into `STOCK` in `paths.rs`, and put the drop survey's answer that ships with the mod together anew: `codex-paths-build <game folder> <data folder> <rows.json> cuts`, then the three `<map>.survey.bin` one after the other into `codex-map/src/collision/known_drops.bin` (an answer that does not fit costs a player the survey's minutes, never a wrong way) |
| the ways inside dungeons and castles (`dungeon_ways.rs`, `legacy_areas.rs`, ladders, lifts, the gap joins) | offline, `codex-paths-build check-inside <paths folder> <places.json> <items.json> [out.json]` plans from each small dungeon's mark, each legacy area's entrances and each open-world castle's or ruin's graces to every grace, boss and item inside and lists the misses (compare before and after: no dungeon or area may get worse; the last lines are the floors, `grep FAIL`); `INSIDE_ONLY=small\|legacy` runs one part; `INSIDE_PIECES=<ids>` adds the graph's pieces, `INSIDE_BOX=x0,y0,x1,y1` the nodes and edges there; `check-path <paths folder> <map> <x,y,h> <x,y,h> [dungeon]` runs the guide's search (with the entrance fallback; `CHECK_POINTS=1` prints its points); `check-near <paths folder> <map> <x,y,h> [r] [dh]` lists the nodes there with their edges. In the game, `WALK=1` with a case to a grace inside |
| the best order and the cheapest slot for a new waypoint (`crates/codex-core/src/order.rs`, `/api/path/order`, `web/select.js`) | the order unit tests and the bestorder page phase; offline, `codex-paths-build check-order <paths folder> <places.json> <items.json> <dungeon id or area name> [x,y,h]` orders everything in a dungeon or a legacy dungeon's area and prints the lengths in the list's order, a straight-line order and the best order (`ORDER_LIST=1` lists the legs); that it counts the guide's metres on the stock maps, leg by leg: the ignored test `best_order_counts_the_guides_metres_on_the_stock_maps` with `CODEX_ORDER_CASE` |
| spiritsprings | the springs page phase; `DEPTH=1` (routes to Saintsbridge and the Ninth Mt. Gelmir Campsite must take a spring); offline, `codex-paths-build check-links <paths folder> <places.json>` lists every spring, its ledges and what a route makes of it |
| version gate, game patterns | `UNSUPPORTED=1`, self-test |
| what a release holds (the `game-tests` feature, `scripts/check-release.py`, `scripts/package.sh`) | `scripts/no-test-code.sh`; `scripts/fresh-install-test.sh` (the zip's own DLL in the game with test flag files beside it, which must do nothing; `scripts/test-keys.c` presses the keys) |
| LAN | `LAN=1`, the lan page phase |
| the explored map, the character read | `EXPLORED=1` (twice: the second run checks the first one's cells come back) |
| the logbook's readings | `LOGBOOK=1` (in a slot: a death too) |
| the death waypoint (`crates/codex-core/src/death.rs`, `crates/codex-dll/src/death.rs`), hiding of passed waypoints and walked routes | the store tests, the waypoints page phase; `DEATH=1` in a slot (the character dies with runes: the bloodstain becomes the next waypoint and the guide's target; then waypoints moved under the live player are reached and hidden); `DEATH=1 DEATH_IN="<grace flag> <x> <y> <h> [dungeon] [warp=<grace row>]"` for a death inside a dungeon or castle (stage 50c: the respawn at the grace travelled to, or outside with `warp=`; the path back to the bloodstain, the guide, the dungeon plan; `scripts/death-in.py`) |
| the logbook's kill count (the kill watch) | `KILLS=1` in a slot (enemies die at Gatefront case by case: the player's projectile near and past 85 m, their spirit summon's, another character's, a summon marked as a partner's, no killer near and further off; the counts, the rule in the data, the overview, the file, the watch's frame cost) |
| page only | the page phases it touches; no game run |
| packaging, the Steam setup script (`dist/steam-setup.sh`, `steam-launch.sh`) | the full `scripts/verify.sh`; for the script alone `scripts/steam-setup-test.sh` |
| the zip's layout or profiles | `scripts/check-release.py` on the zip (part of `package.sh`), then `scripts/fresh-install-test.sh`, and the same with `WINDOWS=1` |
| whose game is running, the save gate (`slot.sh`, `save-gate.py`) | `scripts/harness-test.sh` (part of `verify.sh`, made-up process lists and folders); for a real run, `CODEX_SAVES_DIR=<copy of the save folder>` points the watch at a copy to write into |

Screenshots of the details with a game's own data (never in the repo):
`DETAILS_DATA=<data folder a game run built> DETAILS_SHOTS=<folder>
scripts/page-test.sh` takes them (JPEG, with `captions.txt`) and runs
nothing else; `DETAILS_PICKED="<flags>"` sets what counts as picked up.
`MERCHANT_DATA=<data folder> MERCHANT_SHOTS=<folder>` does the same for
the merchants and the areas' lists (`MERCHANT_PICKED="<flags>"`).

The mod package for `MODS=`: `scripts/mod-test-package.sh` builds it in
the scratch folder (`mod-test/package`) from the game's own files: a map
layout with a corpse moved and a treasure that gives another lot, a text
binder with a changed and a new name, the menu's layout and texture files
with a repainted icon, and `expect.json` with what the page must show.
`MODS=<folder> scripts/run-test.sh` loads it through me3 (`[[packages]]`
in the test profile), checks the list, texts and icon sheet, picks the
moved item up where the mod put it and runs the page's `modslive` phase
(run folder `run-mods`, checks in `mods.out`). `MODS_CHECKS=0` with
`MODS_NAME=<name>` loads any other package folder and only reports. The
package is made of the game's data: never in the repo or a release.

## Before a pull request

`QUICK=1 scripts/verify.sh` and the game runs from the table for what the
stage changed, each once, green.

## For a release

The full `scripts/verify.sh` (with the tests under Wine, the zip built
twice, the Steam setup test), every game run (self-test, `TOUR`, `ITEMS`,
`PLACES`, `GUIDE`, `UNSUPPORTED`, `LAN`, `ERSC`), the fresh unpack from
the zip (`scripts/fresh-install-test.sh`), and the same the Windows way (`WINDOWS=1`).
