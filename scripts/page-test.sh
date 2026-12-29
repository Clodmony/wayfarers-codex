#!/usr/bin/env bash
# Scripted test of the page, no game and no person needed.
#
# Starts `page-preview` (made-up walk around the Church of Elleh) on an empty
# data folder in scratch, drives the page in a headless browser
# (scripts/page-test.mjs main), restarts the preview on the same folder and
# checks everything came back (persist). Then the mod's version and the note
# after an update (version). Then LAN access (lan): a fresh data
# folder with LAN access off; the PC page switches it on and a second
# browser context opens the page through this PC's LAN address, as a phone
# would. Then as on Windows with a data folder that cannot be written
# (windows): the page's notice and the Windows firewall hint. Then the
# maps (maps): the preview's player moves between the overworld, the
# underground and the DLC, on a fresh data folder; and a player without the
# DLC (nodlc). Then the walking paths (paths) over the preview's made-up
# path graph, the items layer with a made-up item list (items), the places
# layer with made-up places and symbols (places), the Quests tab with
# made-up NPCs and questlines (quests) and their rewards (questrewards), and the
# in-game guide's settings, its style choice and the fast travel bar (guide),
# and a game without the grace light (guidenone), then quick routes and
# the explored map (quick), the death waypoint, passed and walked routes
# (waypoints), many places in their best order (bestorder, stage 53),
# route stops that wait on a quest (queststops, stage 72),
# then stage 20's polish (polish: the bar and the
# layers box, the phone's drawer handle, a waypoint on a place, the
# details as a sheet on phones; POLISH_SHOTS=<folder> takes JPEG
# screenshots with captions.txt), the merchants with their wares and
# the areas' item lists (merchants), and the logbook (logbook, with the
# preview's own; logbookfix, made-up edge cases; LOGBOOK_SHOTS=<folder>
# takes their screenshots), and the small dungeons' floor plans
# (dungeons, stage 42). Prints the
# checks and stops only what it started.
#
#   PAGE_PHASES="main guide" scripts/page-test.sh   # only these phases
#   (persist needs main; skipped phases print "page-test <phase>: skipped")
#   lookup: an item the list does not name opens its details and icon from
#   the game (/api/details/item, /api/icon; stage 36), with a made-up game
#
# Needs: the built maps (scripts/run-test.sh builds them into
# $CODEX_SCRATCH/run-test/wayfarers_codex/map, map-underground, map-dlc), node
# and a browser (scripts/page-browser.sh).
#
#   scripts/page-test.sh
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
. "$ROOT/scripts/slot.sh"
. "$ROOT/scripts/browser-sweep.sh"
. "$ROOT/scripts/page-browser.sh"
OUT=$S/page-test
MAP=${MAP_DIR:-$S/run-test/wayfarers_codex/map}
PORT=${PAGE_TEST_PORT:-$([[ -n ${CODEX_SLOT:-} ]] && echo $((SLOT_PAGE_PORT_BASE + CODEX_SLOT)) || echo 47813)}
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$S/target}

die() { echo "page-test: $*" >&2; exit 1; }
[[ -f $MAP/map.json ]] || die "no built map in $MAP (run scripts/run-test.sh once)"
for m in map-underground map-dlc; do
  [[ -f $(dirname "$MAP")/$m/map.json ]] || die "no built $m next to $MAP (run scripts/run-test.sh once)"
done
command -v node > /dev/null || die "node is not installed"
[[ -n $PAGE_BROWSER ]] || die "$NO_PAGE_BROWSER"
if curl -s -m 1 "http://127.0.0.1:$PORT/" > /dev/null; then
  die "port $PORT is in use"
fi

cargo build -q -p codex-core --example page-preview --manifest-path "$ROOT/Cargo.toml"
rm -rf "$OUT"
mkdir -p "$OUT/data"

# Every preview started is remembered and stopped on exit: a preview left
# running would keep the shared game lock's file open after this script ends.
PREVIEW=""
PREVIEWS=()
start_preview() {  # [data folder]
  stop_preview
  "$CARGO_TARGET_DIR/debug/examples/page-preview" "$MAP" "${1:-$OUT/data}" "$PORT" >> "$OUT/preview.out" 2>&1 &
  PREVIEW=$!
  PREVIEWS+=("$PREVIEW")
  for _ in $(seq 1 50); do
    curl -s -m 1 -H "Host: localhost:$PORT" "http://127.0.0.1:$PORT/api/data" > /dev/null && return
    sleep 0.1
  done
  die "preview did not start (see $OUT/preview.out)"
}
stop_preview() {
  [[ -n $PREVIEW ]] && kill "$PREVIEW" 2> /dev/null && wait "$PREVIEW" 2> /dev/null || true
  PREVIEW=""
}
stop_all_previews() {
  stop_preview
  local pid
  for pid in "${PREVIEWS[@]}"; do
    kill "$pid" 2> /dev/null && wait "$pid" 2> /dev/null || true
  done
}
trap 'browser_sweep "$OUT/brave-profile" "$OUT"/brave-profile-*; stop_all_previews' EXIT
trap 'exit 130' INT TERM HUP

# Each phase has a browser profile of its own: the watcher of the phase before
# stops every process of its profile, and on a busy machine that was already
# the next phase's browser ("ended by itself (SIGKILL)").
PHASES_RUN=0
run() {  # <phase> [data folder]
  if [[ -n ${PAGE_PHASES:-} && " $PAGE_PHASES " != *" $1 "* ]]; then
    echo "page-test $1: skipped (PAGE_PHASES)"
    return 0
  fi
  PHASES_RUN=$((PHASES_RUN + 1))
  node "$ROOT/scripts/page-test.mjs" "$PAGE_BROWSER" "$OUT/brave-profile-$PHASES_RUN-$1" "http://localhost:$PORT" "$OUT" "$@"
}

status=0
# Screenshots of the details with a game run's own data (stage 19), and
# nothing else: DETAILS_DATA is a data folder a game run built (items.json,
# details.json, icons/, places.json, symbols/), DETAILS_SHOTS the folder
# the JPEGs and captions.txt go to. Nothing of either is in the repo.
if [[ -n ${DETAILS_SHOTS:-} ]]; then
  [[ -f ${DETAILS_DATA:-}/details.json ]] || die "DETAILS_DATA must be a data folder with details.json"
  mkdir -p "$DETAILS_SHOTS" "$OUT/shots-data" "$OUT/shots-places"
  cp "$DETAILS_DATA/places.json" "$OUT/shots-places/"
  rm -rf "$OUT/shots-places/symbols"
  cp -r "$DETAILS_DATA/symbols" "$OUT/shots-places/symbols"
  echo "${DETAILS_PICKED:-}" > "$OUT/shots-picked.txt"
  PREVIEW_ITEMS=$DETAILS_DATA/items.json PREVIEW_ICONS=$DETAILS_DATA/icons PREVIEW_DETAILS=$DETAILS_DATA/details.json \
    PREVIEW_PLACES=$OUT/shots-places PREVIEW_PICKED_FILE=$OUT/shots-picked.txt start_preview "$OUT/shots-data"
  node "$ROOT/scripts/page-test.mjs" "$PAGE_BROWSER" "$OUT/brave-profile" "http://localhost:$PORT" "$OUT" detailshots "$DETAILS_SHOTS" || status=1
  stop_preview
  echo "screenshots: $DETAILS_SHOTS"
  exit $status
fi
# Screenshots of the Quests tab with a game run's own data (stage 25), and
# nothing else: QUESTS_DATA is a data folder a game run built (quests.json,
# places.json, symbols/), QUESTS_PICKED the flags that are set, QUESTS_SHOTS
# the folder the JPEGs and captions.txt go to. Nothing of either is in the repo.
if [[ -n ${QUESTS_SHOTS:-} ]]; then
  [[ -f ${QUESTS_DATA:-}/quests.json ]] || die "QUESTS_DATA must be a data folder with quests.json"
  mkdir -p "$QUESTS_SHOTS" "$OUT/qshots-data" "$OUT/qshots-places"
  cp "$QUESTS_DATA/places.json" "$OUT/qshots-places/"
  rm -rf "$OUT/qshots-places/symbols"
  [[ -d $QUESTS_DATA/symbols ]] && cp -r "$QUESTS_DATA/symbols" "$OUT/qshots-places/symbols"
  echo "${QUESTS_PICKED:-}" > "$OUT/qshots-picked.txt"
  PREVIEW_PLACES=$OUT/qshots-places PREVIEW_QUESTS=$QUESTS_DATA/quests.json PREVIEW_PICKED_FILE=$OUT/qshots-picked.txt \
    start_preview "$OUT/qshots-data"
  node "$ROOT/scripts/page-test.mjs" "$PAGE_BROWSER" "$OUT/brave-profile" "http://localhost:$PORT" "$OUT" questshots "$QUESTS_SHOTS" || status=1
  stop_preview
  echo "screenshots: $QUESTS_SHOTS"
  exit $status
fi
# The questlines' rewards (stage 34), with a game run's (or the offline
# build's) quests, item list, icons and details: QUESTS_DATA as above with
# items.json, icons/ and details.json, QUEST_REWARD_SHOTS the folder.
if [[ -n ${QUEST_REWARD_SHOTS:-} ]]; then
  for f in quests.json items.json details.json icons/items.json places.json; do
    [[ -f ${QUESTS_DATA:-}/$f ]] || die "QUESTS_DATA must be a data folder with $f"
  done
  mkdir -p "$QUEST_REWARD_SHOTS" "$OUT/qrshots-data" "$OUT/qrshots-places"
  cp "$QUESTS_DATA/places.json" "$OUT/qrshots-places/"
  rm -rf "$OUT/qrshots-places/symbols"
  [[ -d $QUESTS_DATA/symbols ]] && cp -r "$QUESTS_DATA/symbols" "$OUT/qrshots-places/symbols"
  echo "${QUESTS_PICKED:-}" > "$OUT/qrshots-picked.txt"
  PREVIEW_ITEMS=$QUESTS_DATA/items.json PREVIEW_ICONS=$QUESTS_DATA/icons PREVIEW_DETAILS=$QUESTS_DATA/details.json \
    PREVIEW_PLACES=$OUT/qrshots-places PREVIEW_QUESTS=$QUESTS_DATA/quests.json PREVIEW_PICKED_FILE=$OUT/qrshots-picked.txt \
    start_preview "$OUT/qrshots-data"
  node "$ROOT/scripts/page-test.mjs" "$PAGE_BROWSER" "$OUT/brave-profile" "http://localhost:$PORT" "$OUT" questrewardshots "$QUEST_REWARD_SHOTS" || status=1
  stop_preview
  echo "screenshots: $QUEST_REWARD_SHOTS"
  exit $status
fi
# The same for the merchants and the areas' lists (stage 24a):
# MERCHANT_DATA is a data folder a game run built, MERCHANT_SHOTS the
# folder the JPEGs and captions.txt go to.
if [[ -n ${MERCHANT_SHOTS:-} ]]; then
  [[ -f ${MERCHANT_DATA:-}/items.json ]] || die "MERCHANT_DATA must be a data folder with items.json"
  mkdir -p "$MERCHANT_SHOTS" "$OUT/shots-data" "$OUT/shots-places"
  cp "$MERCHANT_DATA/places.json" "$OUT/shots-places/"
  rm -rf "$OUT/shots-places/symbols"
  cp -r "$MERCHANT_DATA/symbols" "$OUT/shots-places/symbols"
  echo "${MERCHANT_PICKED:-}" > "$OUT/shots-picked.txt"
  PREVIEW_ITEMS=$MERCHANT_DATA/items.json PREVIEW_ICONS=$MERCHANT_DATA/icons PREVIEW_DETAILS=$MERCHANT_DATA/details.json \
    PREVIEW_PLACES=$OUT/shots-places PREVIEW_PICKED_FILE=$OUT/shots-picked.txt start_preview "$OUT/shots-data"
  node "$ROOT/scripts/page-test.mjs" "$PAGE_BROWSER" "$OUT/brave-profile" "http://localhost:$PORT" "$OUT" merchantshots "$MERCHANT_SHOTS" || status=1
  stop_preview
  echo "screenshots: $MERCHANT_SHOTS"
  exit $status
fi
# main, persist, maps and places walk a whole route and look at every waypoint of
# it: the old way, with "hide passed waypoints and finished routes" off
# (stage 51). The waypoints phase covers the new one.
old_way() { printf '[guide]\nhide_passed = false\n' > "$1/config.toml"; }
old_way "$OUT/data"
PREVIEW_HOLD_FILE=$OUT/hold start_preview
run main "$OUT/hold" || status=1
rm -f "$OUT/hold"
stop_preview
start_preview
run persist || status=1
stop_preview
# "Keep screen on" for phones and tablets (a simulated touch device).
mkdir -p "$OUT/awake-data"
start_preview "$OUT/awake-data"
run awake || status=1
stop_preview
# The mod's version on the page and the note after an update.
mkdir -p "$OUT/version-data"
start_preview "$OUT/version-data"
run version || status=1
stop_preview
mkdir -p "$OUT/lan-data"
# (The walk passes the route's waypoints: they stay in the list, as below.)
printf '[lan]\nenabled = false\n[guide]\nhide_passed = false\n' > "$OUT/lan-data/config.toml"
start_preview "$OUT/lan-data"
run lan "$OUT/lan-data" || status=1
stop_preview
# As on Windows, with a data folder that cannot be written. Beside it, our
# profiles as a newer zip unpacked over them left them, with the copy of the
# player's mods an older release kept (stage 58): the start puts them back.
mkdir -p "$OUT/ro-data" "$OUT/profiles/wayfarers_codex/profile-mods"
chmod 555 "$OUT/ro-data"
cp "$ROOT/dist/wayfarers-codex.me3" "$ROOT/dist/wayfarers-codex-coop.me3" "$OUT/profiles/"
touch -d '2020-01-01 12:00' "$OUT/profiles"/*.me3
printf "# version 0.0.1\n\n[[packages]]\nid = 'ui'\npath = 'mods/ui-mod'\n" \
  > "$OUT/profiles/wayfarers_codex/profile-mods/wayfarers-codex.me3.txt"
PREVIEW_PROFILES=$OUT/profiles PREVIEW_PLATFORM=windows start_preview "$OUT/ro-data"
run windows "$OUT/ro-data" || status=1
stop_preview
chmod 755 "$OUT/ro-data"
# The maps: the player moved between them through the place file.
mkdir -p "$OUT/maps-data"
old_way "$OUT/maps-data"
echo overworld > "$OUT/place.txt"
PREVIEW_PLACE_FILE=$OUT/place.txt PREVIEW_HOLD_FILE=$OUT/place.txt-hold start_preview "$OUT/maps-data"
run maps "$OUT/place.txt" || status=1
stop_preview
# Co-op partners, pretended: the phase writes who is in the session.
mkdir -p "$OUT/coop-data"
echo '[]' > "$OUT/partners.json"
PREVIEW_PARTNERS_FILE=$OUT/partners.json PREVIEW_NO_CAVE=1 start_preview "$OUT/coop-data"
run coop "$OUT/partners.json" || status=1
stop_preview
# Two whole mods as partners, each with a page of its own; the second one
# on a port of its own, stopped with all others at the end.
if [[ -z ${PAGE_PHASES:-} || " $PAGE_PHASES " == *" together "* ]]; then
  mkdir -p "$OUT/tog-mail" "$OUT/tog-b"
  PREVIEW_COOP_MAIL="$OUT/tog-mail:2:1:Bo" PREVIEW_NO_CAVE=1 \
    "$CARGO_TARGET_DIR/debug/examples/page-preview" "$MAP" "$OUT/tog-b" "$((PORT + 100))" >> "$OUT/preview.out" 2>&1 &
  PREVIEWS+=("$!")
fi
mkdir -p "$OUT/tog-a"
PREVIEW_COOP_MAIL="$OUT/tog-mail:1:2:Ada" PREVIEW_NO_CAVE=1 start_preview "$OUT/tog-a"
run together "http://localhost:$((PORT + 100))" || status=1
stop_preview
mkdir -p "$OUT/nodlc-data"
PREVIEW_NO_DLC=1 start_preview "$OUT/nodlc-data"
run nodlc || status=1
stop_preview
mkdir -p "$OUT/paths-data"
# No cave visit: the bar's text and the path are checked from the live
# position, which a visit (10 s of every 30) takes away. The place file
# puts the player into the made-up cave under the walk and back.
echo overworld > "$OUT/paths-place.txt"
PREVIEW_PATHS=1 PREVIEW_NO_CAVE=1 PREVIEW_PLACE_FILE=$OUT/paths-place.txt start_preview "$OUT/paths-data"
run paths "$OUT/paths-place.txt" || status=1
stop_preview
# The items layer with a made-up item list and a made-up icon set (no game
# data): near the walk, in a cave (Groveside Cave's id, made-up entrance)
# and in the DLC. `items-old.json` is the same list as stage 11 wrote it
# (format 3, the twelve older categories, no icons).
mkdir -p "$OUT/items-data" "$OUT/items-old-data" "$OUT/icons"
python3 -I - "$OUT/items.json" "$OUT/items-old.json" "$OUT/icons" << 'PY'
import json, struct, sys, zlib
cx, cy = 3671.3, 7216.7
OLD = {"smithing_stones": "upgrade_materials", "bell_bearings": "key_items", "character_upgrades": "key_items",
       "maps": "key_items"}
def item(name, cat, n=1, id=1, ic=0):
    return {"name": name, "n": n, "id": id, "t": 1, "cat": cat, "ic": ic}
def at(dx, dy, m="overworld"):
    return {"block": "m60_42_36", "map": m, "x": round(cx + dx, 1), "y": round(cy + dy, 1)}
cave = {"block": "m31_03", "dungeon": "m31_03"}
entries = [
    (101, "ground", [item("Test Stone [1]", "smithing_stones", 1, 10100, 300)], [at(-40, 0)]),
    (102, "corpse", [item("Test Rune [2]", "runes", 1, 2900, 50)], [at(0, -40)]),
    (103, "chest", [item("Test Blade", "weapons", 1, 5000, 700), item("Test Arrow", "ammunition", 10, 5001, 701)], [at(40, 0)]),
    (104, "enemy", [item("Test Bell Bearing", "bell_bearings", 1, 8920, 400)], [at(0, 40)]),
    (105, "ground", [item("Test Seed", "character_upgrades", 1, 10010, 383)], [at(-80, -80), {"block": "m12_02", "map": "underground", "x": 3700, "y": 5000}]),
    (106, "ground", [item("<b>Bold</b> & <img src=x onerror=alert(1)>", "key_items", 1, 8000, 228)], [at(80, 80)]),
    (201, "ground", [item("Cave Herb", "crafting_materials", 3, 20650, 1110)], [cave]),
    (202, "corpse", [item("Cave Talisman", "talismans", 1, 1000, 18750)], [cave]),
    (203, "corpse", [item("Cave Rune", "runes", 1, 2901, 51)], [cave]),
    # Icon 999 is not in the icon set: this one stays a dot.
    (301, "ground", [item("Shadow Item", "consumables", 1, 2000000, 999)], [{"block": "m61_45_41", "map": "dlc", "x": 5400, "y": 4900}]),
]
# Rewards (format 3): a boss's, an NPC's, a map fragment, and two quest
# rewards without a place (one with the overworld's block, one shared, on
# no map). The entries above have no source, as in a list of format 1.
rewards = [
    (107, "reward", "boss", "Test Boss", [item("Boss Halberd", "weapons", 1, 5100, 702)], [at(-40, 80)]),
    (108, "chest", "map_fragment", None, [item("Map: Test Land", "maps", 1, 8600, 261)], [at(40, 80)]),
    (109, "reward", "npc", "Test Maiden", [item("Test Bell", "key_items", 1, 8001, 229)], [at(-80, 40)]),
    (110, "reward", "npc", None, [item("Quest Seed", "key_items", 1, 8002, 228)], [{"block": "m60_42_36", "map": "overworld"}]),
    (111, "reward", "npc", None, [item("Quest Charm", "talismans", 1, 1001, 18751)], [{"block": "common"}]),
]
groups = [
    {"id": "equipment", "categories": ["weapons", "shields", "ammunition", "armour", "talismans"]},
    {"id": "magic", "categories": ["sorceries", "incantations", "ashes_of_war", "spirit_ashes"]},
    {"id": "key", "categories": ["key_items", "great_runes", "cookbooks", "bell_bearings", "maps", "notes", "tools"]},
    {"id": "upgrades", "categories": ["character_upgrades", "crystal_tears", "smithing_stones", "somber_stones", "gloveworts", "containers"]},
    {"id": "materials", "categories": ["crafting_materials", "consumables", "multiplayer", "runes", "other"]},
]
texts = {
    "1:10100": {"info": "Reinforce test armaments", "caption": "A stone made up for the page test.\n\nSecond paragraph <i>as text</i>."},
    "1:5000": {"caption": "A blade made up for the page test."},
    "1:5001": {"info": "Ten made-up arrows"},
    "1:8920": {"caption": "A bell bearing made up for the page test."},
    "1:2900": {"info": "Use to gain test runes", "caption": "A made-up rune."},
}
dungeons = [{"id": "m31_03", "name": "Test Cave", "map": "overworld", "x": round(cx + 120, 1), "y": round(cy - 100, 1)}]
def file(fmt):
    es = [{"flag": fl, "kind": k, "lot": fl, "items": it, "places": pl} for fl, k, it, pl in entries] \
       + [dict({"flag": fl, "kind": k, "source": s, "lot": fl, "items": it, "places": pl}, **({"who": w} if w else {}))
          for fl, k, s, w, it, pl in rewards]
    f = {"format": fmt, "fingerprint": "test", "build": f"test0{fmt}", "lang": "engus", "build_seconds": 0.0,
         "dungeons": dungeons, "entries": es, "stats": {}}
    if fmt >= 4:
        f.update(categories=[c for g in groups for c in g["categories"]], groups=groups,
                 hidden_at_first=["ammunition", "crafting_materials", "multiplayer", "runes"],
                 category_icons={"weapons": 700, "ammunition": 701, "talismans": 18750, "key_items": 228, "bell_bearings": 400,
                                 "maps": 261, "character_upgrades": 383, "smithing_stones": 300, "crafting_materials": 1110,
                                 "runes": 50},
                 texts=texts)
    else:
        f["categories"] = ["weapons", "armour", "talismans", "spells", "ashes_of_war", "spirit_ashes", "key_items",
                           "upgrade_materials", "crafting_materials", "consumables", "runes", "other"]
        f["entries"] = json.loads(json.dumps(es))
        for e in f["entries"]:
            for i in e["items"]:
                i["cat"] = OLD.get(i["cat"], "other" if i["cat"] == "ammunition" else i["cat"])
                del i["ic"]
    return f
json.dump(file(4), open(sys.argv[1], "w"), indent=1)
json.dump(file(3), open(sys.argv[2], "w"), indent=1)

# The icon set: one flat colour per icon (index n: red 40 + 12 n, green
# 200 - 10 n, blue 90), in sheets of 64 and 32 pixels.
ids = sorted({i["ic"] for _, _, it, _ in entries for i in it} | {i["ic"] for *_, it, _ in rewards for i in it} - {999})
ids = [i for i in ids if i != 999]
cols = 4
rows = -(-len(ids) // cols)
def png(cell):
    w, h = cols * cell, rows * cell
    raw = bytearray()
    for y in range(h):
        raw.append(0)
        for x in range(w):
            n = (y // cell) * cols + x // cell
            raw += bytes([40 + 12 * n, 200 - 10 * n, 90, 255] if n < len(ids) else [0, 0, 0, 0])
    def chunk(t, d):
        return struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) \
        + chunk(b"IDAT", zlib.compress(bytes(raw))) + chunk(b"IEND", b"")
sheets = []
for cell in (64, 32):
    data = png(cell)
    open(f"{sys.argv[3]}/items-{cell}.png", "wb").write(data)
    sheets.append({"file": f"items-{cell}.png", "cell": cell, "bytes": len(data)})
json.dump({"format": 1, "stamp": "test", "build": "icons01", "cols": cols, "sheets": sheets, "ids": ids, "missing": [999],
           "build_seconds": 0.0}, open(f"{sys.argv[3]}/items.json", "w"))
PY
echo "102 201" > "$OUT/picked.txt"
PREVIEW_ITEMS=$OUT/items.json PREVIEW_ICONS=$OUT/icons PREVIEW_PICKED_FILE=$OUT/picked.txt start_preview "$OUT/items-data"
run items "$OUT/picked.txt" || status=1
stop_preview
pass_line() { if [[ $1 == 1 ]]; then echo "PASS  $2"; else echo "FAIL  $2"; status=1; fi; }
if [[ -z ${PAGE_PHASES:-} || " $PAGE_PHASES " == *" items "* ]]; then
  pass_line "$(grep -qx 'hidden = "runes"' "$OUT/items-data/config.toml" 2> /dev/null && echo 1)" \
    "items: the hidden categories are in config.toml ($(grep '^hidden' "$OUT/items-data/config.toml" 2> /dev/null))"
fi
# A list as stage 11 wrote it and no icon set: dots, the older categories.
echo "102 201" > "$OUT/picked.txt"
PREVIEW_ITEMS=$OUT/items-old.json PREVIEW_PICKED_FILE=$OUT/picked.txt start_preview "$OUT/items-old-data"
run itemsold "$OUT/picked.txt" || status=1
stop_preview
# Gathered and mined pickups (stage 43): a glovewort (once) near the
# walk, a stone mined in the cave, nodes that grow back at two spots. The
# glovewort's key is in the picked file: it must still not be ticked,
# until the gathered pickups' state counts as read (stage 45: the file
# <picked file>.read, which the phase makes and removes).
python3 -I - "$OUT" << 'PY'
import json, sys
out = sys.argv[1]
items = json.load(open(f"{out}/items.json"))
items["build"] = "gtest43"
items["format"] = 12
cx, cy = 3671.3, 7216.7
def at(dx, dy):
    return {"block": "m60_42_36", "map": "overworld", "x": round(cx + dx, 1), "y": round(cy + dy, 1)}
def item(name, cat, id, ic):
    return {"name": name, "n": 1, "id": id, "t": 1, "cat": cat, "ic": ic}
items["entries"] += [
    {"flag": 4000000000, "kind": "gathered", "source": "gathering", "lot": 999000, "asset": "m60_42_36_00/AEG099_920_9000",
     "items": [item("Test Glovewort [1]", "gloveworts", 10900, 300)], "places": [at(-120, 0)]},
    {"flag": 4000000001, "kind": "gathered", "source": "gathering", "lot": 999001, "asset": "m31_03_00/AEG099_860_9000",
     "items": [item("Mined Stone [1]", "smithing_stones", 10100, 300)],
     "places": [{"block": "m31_03", "dungeon": "m31_03", "inner": [cx + 140, cy - 100, 10.0]}]},
    {"flag": 4000000002, "kind": "gathered", "source": "gathering", "lot": 999002, "respawns": True,
     "items": [item("Test Herb", "crafting_materials", 20650, 1110)], "places": [at(-120, -40), at(-120, 40)]},
]
json.dump(items, open(f"{out}/gathered-items.json", "w"), indent=1)
PY
echo "102 201 4000000000" > "$OUT/gathered-picked.txt"
rm -f "$OUT/gathered-picked.txt.read"
PREVIEW_ITEMS=$OUT/gathered-items.json PREVIEW_ICONS=$OUT/icons PREVIEW_PICKED_FILE=$OUT/gathered-picked.txt \
  PREVIEW_GATHERED_FILE=$OUT/gathered-picked.txt.read start_preview "$OUT/gathered-data"
run gathered "$OUT/gathered-picked.txt" || status=1
stop_preview
# The places layer with made-up places and symbols (no game data): around
# the walk, one on each other map; symbols for three of the kinds only.
mkdir -p "$OUT/places-data" "$OUT/places/symbols"
python3 -I - "$OUT/places" << 'PY'
import json, struct, sys, zlib
out = sys.argv[1]
CX, CY = 3671.3, 7216.7
def place(pid, kind, name, x, y, icon, flags, map="overworld", **more):
    p = {"id": pid, "kind": kind, "map": map, "x": x, "y": y, "icon": icon, "flags": flags}
    if name:
        p["name"] = name
    p.update(more)
    return p
places = [
    place("g1", "grace", "Test Grace", CX - 40, CY, 1, [9001]),
    place("g2", "grace", "Hidden Grace", CX + 40, CY, 1, [9002]),
    place("p1", "catacombs", "Test Catacombs", CX, CY - 40, 4, [9003]),
    place("p2", "legacy", "Test Castle", CX, CY + 40, 50, [9004]),
    place("p3", "evergaol", "Test Evergaol", CX - 80, CY - 80, 9, [9005]),
    place("p4", "statue", None, CX + 80, CY + 80, 85, [9006]),
    place("p5", "shack", "<b>Bold</b> Shack<img src=x onerror=window.placesXss=1>", CX + 80, CY - 80, 6, [9011]),
    place("b9007", "boss", "Test Boss", CX - 80, CY + 40, 0, [9007, 9008], **{"in": "Test Cave"}),
    place("b9009", "boss", "Lurking Boss", CX + 80, CY + 40, 0, [9009]),
    place("g3", "grace", "Deep Grace", 3700, 5000, 1, [9010], map="underground"),
    place("p6", "cross", "Shadow Cross", 4480, 6016, 208, [], map="dlc"),
]
json.dump({"format": 1, "fingerprint": "test", "build": "ptest1", "lang": "engus", "places": places, "stats": {}},
          open(f"{out}/places.json", "w"), indent=1)
def png(w, h, rgba):
    raw = b"".join(b"\0" + bytes(rgba) * w for _ in range(h))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))
symbols = []
for icon, (w, h, color) in {1: (78, 78, (240, 200, 60, 255)), 4: (100, 92, (120, 150, 190, 255)),
                            50: (132, 110, (230, 225, 205, 255))}.items():
    open(f"{out}/symbols/{icon}.png", "wb").write(png(w, h, color))
    symbols.append({"icon": icon, "w": w, "h": h, "ax": w / 2, "ay": h / 2})
json.dump({"format": 1, "stamp": "test", "symbols": symbols}, open(f"{out}/symbols/symbols.json", "w"))
PY
echo "9001 9003 9008" > "$OUT/places-picked.txt"
old_way "$OUT/places-data"
PREVIEW_PLACES=$OUT/places PREVIEW_PICKED_FILE=$OUT/places-picked.txt start_preview "$OUT/places-data"
run places "$OUT/places-picked.txt" || status=1
stop_preview
# Travel to a grace (stage 55): the places above with a made-up game that
# travels (PREVIEW_TRAVEL: refuse.txt is why it says no, asked.txt the
# graces travelled to).
rm -rf "$OUT/travel" "$OUT/travel-data"
mkdir -p "$OUT/travel" "$OUT/travel-data" "$OUT/travel-places"
# Two of the preview's made-up graces, which the guide suggests, are places
# too (finding 44: its hint is a button).
rm -rf "$OUT/travel-places/symbols"
cp -r "$OUT/places/symbols" "$OUT/travel-places/symbols"
python3 -I - "$OUT" << 'PY'
import json, sys
out = sys.argv[1]
places = json.load(open(f"{out}/places/places.json"))
places["build"] = "ptravel1"
places["places"] += [
    {"id": "g61433100", "kind": "grace", "name": "Preview grace south", "map": "overworld", "x": 4072, "y": 8579, "icon": 1, "flags": [9101]},
    {"id": "g61454100", "kind": "grace", "name": "Preview grace shadow", "map": "dlc", "x": 4480, "y": 5880, "icon": 1, "flags": [9102]}]
json.dump(places, open(f"{out}/travel-places/places.json", "w"), indent=1)
PY
echo "9001 9003 9008 9101 9102" > "$OUT/travel-picked.txt"
PREVIEW_TRAVEL=$OUT/travel PREVIEW_NO_CAVE=1 PREVIEW_PLACES=$OUT/travel-places PREVIEW_PICKED_FILE=$OUT/travel-picked.txt start_preview "$OUT/travel-data"
run travel "$OUT/travel" || status=1
stop_preview
# The spiritsprings (stage 39): the made-up springs of the preview's
# walking paths, with the places above for the names in their popups.
mkdir -p "$OUT/springs-data"
echo "9001 9003 9008" > "$OUT/springs-picked.txt"
PREVIEW_PATHS=1 PREVIEW_NO_CAVE=1 PREVIEW_PLACES=$OUT/places PREVIEW_PICKED_FILE=$OUT/springs-picked.txt start_preview "$OUT/springs-data"
run springs "$OUT/springs-picked.txt" || status=1
stop_preview
# The small dungeons' floor plans (stage 42): a made-up plan of the
# preview's made-up cave (codex-map's plan-sample builds it with the real
# code from a made-up floor), two items and a grace in it at their spots,
# one item without a spot (it only counts at the entrance).
if [[ -z ${PAGE_PHASES:-} || " $PAGE_PHASES " == *" dungeons "* ]]; then
  mkdir -p "$OUT/dungeons-data" "$OUT/dungeons-places"
  cargo run -q -p codex-map --example plan-sample --manifest-path "$ROOT/Cargo.toml" -- "$OUT/dungeons" > /dev/null
  rm -rf "$OUT/dungeons-places/symbols"
  cp -r "$OUT/places/symbols" "$OUT/dungeons-places/symbols"
  python3 -I - "$OUT" << 'PY'
import json, sys
out = sys.argv[1]
items = json.load(open(f"{out}/items.json"))
items["build"] = "dtest42"
items["dungeons"].append({"id": "m31_07", "name": "Test Hollow", "map": "overworld", "x": 3640.0, "y": 7248.0, "h": 60.0})
def inside(flag, name, inner):
    place = {"block": "m31_07", "dungeon": "m31_07"}
    if inner:
        place["inner"] = inner
    return {"flag": flag, "kind": "ground", "lot": flag, "places": [place],
            "items": [{"name": name, "n": 1, "id": 10100, "t": 1, "cat": "smithing_stones", "ic": 300}]}
items["entries"] += [inside(401, "Upper Stone", [3680.0, 7248.0, 60.0]), inside(402, "Lower Stone", [3740.0, 7260.0, 40.0]),
                     inside(403, "Somewhere Stone", None)]
json.dump(items, open(f"{out}/dungeons-items.json", "w"), indent=1)
places = json.load(open(f"{out}/places/places.json"))
places["places"].append({"id": "g42", "kind": "grace", "name": "Hollow Grace", "map": "overworld", "x": 3640.0, "y": 7248.0,
                         "icon": 1, "flags": [9042], "dungeon": "m31_07", "in": "Test Hollow", "inner": [3720.0, 7236.0, 40.0]})
json.dump(places, open(f"{out}/dungeons-places/places.json", "w"), indent=1)
PY
  echo overworld > "$OUT/dungeons-place.txt"
  PREVIEW_PATHS=1 PREVIEW_NO_CAVE=1 PREVIEW_DUNGEONS=$OUT/dungeons PREVIEW_ITEMS=$OUT/dungeons-items.json \
    PREVIEW_PLACES=$OUT/dungeons-places PREVIEW_PLACE_FILE=$OUT/dungeons-place.txt start_preview "$OUT/dungeons-data"
  run dungeons "$OUT/dungeons-place.txt" || status=1
  stop_preview
else
  run dungeons
fi
# The Quests tab (stage 25): made-up NPCs and questlines on the places' map.
mkdir -p "$OUT/quests-data"
python3 - "$OUT/quests.json" <<'PY'
import json, sys
CX, CY = 3671.3, 7216.7
def place(entity, x, y, h, near, when, **more):
    p = {"entity": entity, "block": "m60_42_36", "near": near, "when": when}
    if x is not None:
        p.update({"map": more.pop("map", "overworld"), "x": x, "y": y, "h": h})
    p.update(more)
    return p
npcs = [
    {"id": 501, "name": "Test Witch", "places": [
        place(7001, CX - 60, CY - 20, 91.5, "Test Church", [[9101]]),
        place(7002, CX + 60, CY - 20, 120.5, "Test Tower", [[9102], [9103]]),
        place(7003, CX, CY + 90, 80.0, "Test Arena", [], always=True)]},
    {"id": 502, "name": "Test Wolf", "places": [place(7010, CX - 60, CY + 60, 61.5, "Test Woods", [[9111, -9112]])]},
    {"id": 503, "name": "Test Hermit", "places": [place(7020, None, None, None, "Test Hold", [[{"r": [9120, 9122], "s": 2}]])]},
    {"id": 504, "name": "Shadow Knight", "places": [place(7030, 4480, 6016, 208.0, "Shadow Cross", [[9131]], map="dlc")]},
]
def step(text, done, kind="step", **more):
    return {"text": text, "kind": kind, "done": done, **more}
lines = [
    {"id": "witch", "name": "Test Witch", "npcs": [501], "wiki": "Test Witch", "dlc": False, "met": [[9150]], "dead": [9159],
     "steps": [step("Meet the witch at the church.", [[9150]], "optional", npc=501),
               step("Serve the witch in her tower.", [[9151]], at={"map": "overworld", "x": CX + 60, "y": CY - 20, "h": 120.5}, near="Test Tower"),
               step("Bring her the Test Blade.", [[9152]], "no_return", note="Ends the wolf's line."),
               step("Take the ring from the vault.", [[9153]], at={"map": "overworld", "x": CX + 90, "y": CY + 20, "h": 50.0}, near="Test Vault")],
     "ends": [{"text": "The witch is free.", "kind": "done", "when": [[9153]]}], "sure": "Made up."},
    {"id": "wolf", "name": "Test Wolf", "npcs": [502], "wiki": "Test Wolf", "dlc": False, "met": [[9160]], "dead": [9169],
     "steps": [step("Find the howl in the woods.", [[9160]], npc=502), step("Fight beside the wolf.", [[9161]], npc=502)],
     "ends": [{"text": "The wolf went mad.", "kind": "failed", "when": [[9165]]}], "sure": "Made up."},
    {"id": "hermit", "name": "Test Hermit", "npcs": [503], "wiki": "Test Hermit", "dlc": False, "met": [[9170]], "dead": [9179],
     "steps": [step("Talk to the hermit in the hold.", [[9170]], npc=503), step("Bring him the key.", [[9171]], npc=503)],
     "ends": [], "sure": "Made up."},
    {"id": "knight", "name": "Shadow Knight", "npcs": [504], "wiki": "Shadow Knight", "dlc": True, "met": [[9180]], "dead": [],
     "steps": [step("Greet the knight at the cross.", [[9180]], npc=504)], "ends": [], "sure": "Made up."},
]
json.dump({"format": 1, "fingerprint": "test", "build": "qtest1", "lang": "engus", "npcs": npcs, "lines": lines, "stats": {}},
          open(sys.argv[1], "w"), indent=1)
PY
echo "9101 9111 9160 9121 9131" > "$OUT/quests-picked.txt"
PREVIEW_PLACES=$OUT/places PREVIEW_QUESTS=$OUT/quests.json PREVIEW_PICKED_FILE=$OUT/quests-picked.txt start_preview "$OUT/quests-data"
run quests "$OUT/quests-picked.txt" || status=1
stop_preview
# The page with a controller (stage 54): the places, items and quests
# above, a made-up game that travels, a stand-in for the Gamepad API in the
# page, and keys alone. PAD_SHOTS=<folder> takes screenshots.
rm -rf "$OUT/pad-travel" "$OUT/pad-data"
mkdir -p "$OUT/pad-travel" "$OUT/pad-data"
[[ -n ${PAD_SHOTS:-} ]] && mkdir -p "$PAD_SHOTS" && rm -f "$PAD_SHOTS/captions.txt"
echo "9001 9003 9008" > "$OUT/pad-picked.txt"
PREVIEW_NO_CAVE=1 PREVIEW_TRAVEL=$OUT/pad-travel PREVIEW_ITEMS=$OUT/items.json PREVIEW_ICONS=$OUT/icons \
  PREVIEW_PLACES=$OUT/places PREVIEW_QUESTS=$OUT/quests.json PREVIEW_PICKED_FILE=$OUT/pad-picked.txt start_preview "$OUT/pad-data"
run pad "$OUT/pad-data" || status=1
stop_preview
# The questlines' rewards (stage 34): the same lines with rewards that
# name the made-up item list's entries, a second end for the witch, and
# the item list with its icons for the details a reward opens.
mkdir -p "$OUT/qrewards-data"
python3 -I - "$OUT/quests.json" "$OUT/quests-rewards.json" <<'PY'
import json, sys
q = json.load(open(sys.argv[1]))
def item(name, id, ic, cat="key_items", n=1):
    return {"name": name, "n": n, "id": id, "t": 1, "cat": cat, "ic": ic}
witch = next(l for l in q["lines"] if l["id"] == "witch")
witch["ends"].append({"text": "The witch turned on you.", "kind": "failed", "when": [[9158]]})
witch["rewards"] = [
    {"how": "gift", "flag": 109, "items": [item("Test Bell", 8001, 229)], "step": 0, "who": "Test Maiden"},
    {"how": "pickup", "flag": 101, "items": [item("Test Stone [1]", 10100, 300, "smithing_stones")], "step": 1},
    {"how": "shop", "flag": 9190, "items": [item("Test Lantern", 2070, 228, "tools")], "step": 2, "who": "Test Merchant",
     "runes": 500, "rel": 9152},
    {"how": "pickup", "flag": 103, "items": [item("Test Blade", 5000, 700, "weapons"), item("Test Arrow", 5001, 701, "ammunition", 10)], "step": 3},
    {"how": "body", "flag": 104, "items": [item("Test Bell Bearing", 8920, 400, "bell_bearings")], "end": 0, "locked_by": [1],
     "opens": {"by": "Twin Maiden Husks", "n": 12}},
    {"how": "boss", "flag": 107, "items": [item("Boss Halberd", 5100, 702, "weapons")], "end": 1, "locked_by": [0], "who": "Test Boss"},
    {"how": "body", "flag": 102, "items": [item("Test Rune [2]", 2900, 50, "runes")], "dead": True},
    {"how": "gift", "flag": 110, "items": [item("Quest Seed", 8002, 228)]},
]
wolf = next(l for l in q["lines"] if l["id"] == "wolf")
wolf["rewards"] = [{"how": "pickup", "flag": 105, "items": [item("Test Seed", 10010, 383, "character_upgrades")], "step": 1}]
q["format"] = 2
q["build"] = "qtest2"
json.dump(q, open(sys.argv[2], "w"), indent=1)
PY
echo "9160 9111" > "$OUT/qrewards-picked.txt"
PREVIEW_ITEMS=$OUT/items.json PREVIEW_ICONS=$OUT/icons PREVIEW_PLACES=$OUT/places PREVIEW_QUESTS=$OUT/quests-rewards.json \
  PREVIEW_PICKED_FILE=$OUT/qrewards-picked.txt start_preview "$OUT/qrewards-data"
run questrewards "$OUT/qrewards-picked.txt" || status=1
stop_preview
# Items and places together: one search over both.
mkdir -p "$OUT/search-data"
echo "102 9001" > "$OUT/search-picked.txt"
PREVIEW_ITEMS=$OUT/items.json PREVIEW_ICONS=$OUT/icons PREVIEW_PLACES=$OUT/places PREVIEW_PICKED_FILE=$OUT/search-picked.txt \
  start_preview "$OUT/search-data"
run search || status=1
stop_preview
# The details (stage 19): the made-up items with made-up facts (a weapon
# with a skill, a talisman in the cave, a material with a long list, a
# boss's numbers), and the places with a region each, the cave as a
# catacomb with its boss and grace, a castle as a legacy dungeon.
mkdir -p "$OUT/details-data" "$OUT/details-places"
rm -rf "$OUT/details-places/symbols"
cp -r "$OUT/places/symbols" "$OUT/details-places/symbols"
python3 -I - "$OUT" << 'PY'
import json, sys
out = sys.argv[1]
items = json.load(open(f"{out}/items.json"))
items["build"] = "test05"
items["texts"].update({
    "1:5100": {"info": "A halberd for the test", "caption": "The halberd of the Test Boss, who guards a made-up cave.\n\nIt was never wielded.\n\nA third paragraph, long enough to be folded away until asked for."},
    "1:1000": {"info": "Raises made-up vigor", "caption": "A talisman made up for the page test."},
})
# Where the talisman lies inside the cave (stage 23c): Go here leads there.
dg = next(d for d in items["dungeons"] if d["id"] == "m31_03")
for e in items["entries"]:
    if e["flag"] == 202:
        e["places"][0]["inner"] = [round(dg["x"] + 30, 1), round(dg["y"] - 20, 1), 55.5]
json.dump(items, open(f"{out}/details-items.json", "w"), indent=1)
long_skill = "A skill made up for the page test.\nHold the halberd high.\nFollow up with a normal or strong attack.\nA fourth line.\nA fifth line that only shows once unfolded."
details = {
    "format": 1, "fingerprint": "test", "build": "dtest1", "lang": "engus",
    # Some of the game's words (made up); the rest falls back to English.
    "labels": {"weight": "Test Weight", "skill": "Test Skill", "physical": "Bodily", "slash": "VS Cut", "holy": "Sacred"},
    "skills": {"7": {"name": "Test Sweep", "text": long_skill, "fp": [0, 8, 12]}},
    "items": {
        "1:5100": {"k": "weapon", "type": "Test Halberd", "wgt": 8.5, "atk": [129, 0, 0, 40, 0], "crit": 100,
                   "scl": ["D", "E", "", "", ""], "req": [14, 12, 0, 0, 0], "grd": [58.0, 31.0, 31.0, 31.0, 31.0], "boost": 37,
                   "skill": 7, "skill_fixed": True, "up": {"mat": "Test Stone [1]", "max": 25}, "fx": ["Causes made-up buildup"]},
        "1:5000": {"k": "weapon", "type": "Test Sword", "wgt": 3.5, "atk": [110, 0, 0, 0, 0], "crit": 100,
                   "scl": ["D", "D", "", "", ""], "req": [10, 10, 0, 0, 0]},
        "1:1000": {"k": "talisman", "wgt": 0.8},
        "1:10100": {"k": "goods", "held": 999, "stored": 999,
                    "crafts": [f"Test Pot {n}" for n in range(1, 9)]},
        "1:8920": {"k": "goods", "held": 1, "stored": 1},
        "1:2900": {"k": "goods", "held": 99, "stored": 600, "consumed": True, "fp": 5,
                   "from": [["Test Root", 1], ["Test Moth", 2]]},
    },
    "bosses": {"107": {"npc": 1, "hp": 4174, "neg": [0.0, 0.0, -10.0, 0.0, 0.0, 0.0, 0.0, 40.0],
                       "res": [316, 316, 316, 316, None, None], "about": "1:5100", "pic": 702, "pic_of": "reward"},
               # Stage 24b: a fight of three phases (one on the same row again, one that
               # shares the bar), a text from an item no pickup gives, its ashes' picture.
               "9009": {"npc": 3, "hp": 9000, "neg": [10.0, 10.0, 10.0, 10.0, 40.0, -20.0, 0.0, 0.0],
                        "res": [200, None, 200, 200, None, None], "from": "Lurking Shackle", "how": "named",
                        "text": "A shackle made up to bind the Lurking Boss.", "pic": 300, "pic_of": "ashes",
                        "pic_name": "Lurking Ashes", "fight": [
                   {"name": "Lurker, First Form", "npc": 2, "hp": 3000, "neg": [0.0, 0.0, -10.0, 0.0, 0.0, 20.0, 0.0, 0.0],
                    "res": [100, 100, 100, 100, None, None], "ph": 1},
                   {"name": "Lurking Boss", "npc": 3, "hp": 9000, "neg": [10.0, 10.0, 10.0, 10.0, 40.0, -20.0, 0.0, 0.0],
                    "res": [200, None, 200, 200, None, None], "ph": 2},
                   {"name": "Lurking Boss, Unbound", "npc": 3, "hp": 9000, "neg": [10.0, 10.0, 10.0, 10.0, 40.0, -20.0, 0.0, 0.0],
                    "res": [200, None, 200, 200, None, None], "ph": 3, "same": True},
                   {"name": "Lurking Helper", "npc": 4, "hp": 500, "neg": [0.0] * 8, "res": [50] * 6, "ph": 3, "shares": True}]}},
    "stats": {},
}
json.dump(details, open(f"{out}/details.json", "w"), indent=1)
places = json.load(open(f"{out}/places/places.json"))
places["build"] = "ptest2"
places["format"] = 2
cave = next(d for d in items["dungeons"] if d["id"] == "m31_03")
for p in places["places"]:
    p["region"] = "Testgrave"
    if p["id"] == "p1":      # the catacombs are the items' cave
        p["dungeon"] = "m31_03"
    if p["id"] == "b9007":   # its boss, with the items' boss reward
        p.update(id="b107", flags=[107], dungeon="m31_03")
    if p["id"] in ("p2", "g2", "b9009"):  # the legacy dungeon, its grace and boss
        p["region"] = "Test Castle"
places["places"].append({"id": "g4", "kind": "grace", "name": "Cave Grace", "map": "overworld", "x": cave["x"], "y": cave["y"] + 60,
                         "icon": 1, "flags": [9012], "region": "Testgrave", "dungeon": "m31_03",
                         "inner": [round(cave["x"] + 5, 1), round(cave["y"] + 3, 1), 70.0]})
json.dump(places, open(f"{out}/details-places/places.json", "w"), indent=1)
PY
echo "9001 9003 9012" > "$OUT/details-picked.txt"
PREVIEW_ITEMS=$OUT/details-items.json PREVIEW_ICONS=$OUT/icons PREVIEW_DETAILS=$OUT/details.json PREVIEW_PLACES=$OUT/details-places \
  PREVIEW_PICKED_FILE=$OUT/details-picked.txt start_preview "$OUT/details-data"
run details "$OUT/details-picked.txt" || status=1
stop_preview
# Any item's details (stage 36): the questlines' rewards with two items
# the item list does not name (an upgraded weapon the made-up game knows,
# a talisman it does not), the details above, and a made-up game that
# answers /api/details/item and /api/icon from a folder.
rm -rf "$OUT/lookup-data" "$OUT/lookup"
mkdir -p "$OUT/lookup-data" "$OUT/lookup"
python3 -I - "$OUT" << 'PY'
import json, struct, sys, zlib
out = sys.argv[1]
q = json.load(open(f"{out}/quests-rewards.json"))
q["build"] = "qtest3"
wolf = next(l for l in q["lines"] if l["id"] == "wolf")
wolf["rewards"] += [
    {"how": "gift", "flag": 9311, "items": [{"name": "Heavy Test Sword +10", "n": 1, "id": 2000110, "t": 2, "cat": "weapons", "ic": 10040}], "step": 0},
    {"how": "gift", "flag": 9312, "items": [{"name": "Lost Charm", "n": 1, "id": 999, "t": 4, "cat": "talismans", "ic": 31999}], "step": 0},
]
json.dump(q, open(f"{out}/quests-lookup.json", "w"), indent=1)
# The made-up game's answer, as the DLL gives it: facts flattened, with
# the name, texts, icon, the skill and the upgrade.
answer = {"t": 2, "id": 2000110, "name": "Heavy Test Sword +10", "info": "A sword made heavy for the test",
          "caption": "A made-up sword, upgraded ten times.", "icon": 10040,
          "k": "weapon", "type": "Test Straight Sword", "level": 10, "wgt": 3.5, "atk": [158, 0, 0, 0, 0], "crit": 100,
          "scl": ["B", "", "", "", ""], "req": [10, 10, 0, 0, 0], "skill": 8, "aff": "Heavy",
          "skills": {"8": {"name": "Test Square", "text": "A skill of the made-up game.", "fp": [0, 6, 8]}},
          "upgrade": {"row": 2000100, "base": 2000000, "level": 10, "max": 25, "affinity_id": 1, "affinity": "Heavy", "reinforce": 110}}
json.dump({"2:2000110": answer}, open(f"{out}/lookup/items.json", "w"), indent=1)
# A small icon (16 px, one colour).
def png(w, h, rgba):
    raw = b"".join(b"\0" + bytes(rgba) * w for _ in range(h))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) \
        + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")
open(f"{out}/lookup/10040.png", "wb").write(png(16, 16, (200, 160, 60, 255)))
PY
echo "9160 9111" > "$OUT/lookup-picked.txt"
PREVIEW_ITEMS=$OUT/details-items.json PREVIEW_ICONS=$OUT/icons PREVIEW_DETAILS=$OUT/details.json PREVIEW_PLACES=$OUT/places \
  PREVIEW_QUESTS=$OUT/quests-lookup.json PREVIEW_LOOKUP=$OUT/lookup PREVIEW_PICKED_FILE=$OUT/lookup-picked.txt \
  start_preview "$OUT/lookup-data"
run lookup "$OUT/lookup" || status=1
stop_preview
# Merchants and the areas' item lists (stage 24a): the details' list as
# format 11 writes it, with two made-up merchants (one with a bell
# bearing's stock and two places), a castle's block with items of its own
# and a cellar block beside it; the castle's mark carries its block's id.
mkdir -p "$OUT/merchants-data" "$OUT/merchants-places"
rm -rf "$OUT/merchants-places/symbols"
cp -r "$OUT/places/symbols" "$OUT/merchants-places/symbols"
python3 -I - "$OUT" << 'PY'
import json, sys
out = sys.argv[1]
CX, CY = 3671.3, 7216.7
f = json.load(open(f"{out}/details-items.json"))
f.update(format=11, build="test09")
def item(name, cat, n, id, ic):
    return {"name": name, "n": n, "id": id, "t": 1, "cat": cat, "ic": ic}
def at(block, dx, dy):
    return {"block": block, "map": "overworld", "x": round(CX + dx, 1), "y": round(CY + dy, 1)}
f["areas"] = [{"id": "m10_00", "name": "Test Castle"}, {"id": "m10_02", "name": "Test Cellar"},
              {"id": "m12_09", "name": "Far Depths"}]
for flag, kind, it, pl in [
    (401, "chest", item("Castle Blade", "weapons", 1, 5200, 700), at("m10_00", -20, 150)),
    (402, "ground", item("Castle Stone", "smithing_stones", 1, 10100, 300), at("m10_00", 0, 160)),
    (403, "corpse", item("Castle Stone", "smithing_stones", 2, 10100, 300), at("m10_00", 20, 150)),
    (404, "corpse", item("Castle Rune", "runes", 1, 2900, 50), at("m10_00", 30, 170)),
    (405, "ground", item("Cellar Charm", "talismans", 1, 1000, 18750), at("m10_02", 0, 190)),
    (406, "ground", item("Deep Stone", "smithing_stones", 1, 10100, 300), at("m12_09", 900, 900)),
]:
    f["entries"].append({"flag": flag, "kind": kind, "source": "treasure", "lot": flag, "items": [it], "places": [pl]})
ware = lambda row, it, **more: dict(row=row, **it, **more)
f["shops"] = [
    {"id": 100, "wares": [
        ware(100, item("Test Blade", "weapons", 1, 5000, 700), runes=800, q=1, stock=7001),
        ware(101, item("Test Arrow", "ammunition", 10, 5001, 701), runes=20),
        ware(102, item("Late Charm", "talismans", 1, 1001, 18751), q=1, stock=7003, rel=7005,
             pay=[{"name": "Test Heart", "id": 9, "n": 2, "ic": 228}]),
    ]},
    {"id": 200, "wares": [
        ware(200, item("Husk Stone", "smithing_stones", 1, 10100, 300), runes=1200, q=3, stock=7002),
        ware(201, item("<b>Bold</b> Ware<img src=x onerror=window.waresXss=1>", "key_items", 1, 8000, 228), runes=5),
    ]},
]
f["merchants"] = [
    {"id": "t1", "name": "Test Merchant", "places": [at("m60_42_36", 60, -60)], "sells": [{"shop": 100}]},
    {"id": "t2", "name": "Test Husks", "places": [at("m60_42_36", -60, -60), at("m60_42_36", -100, -100)],
     "sells": [{"shop": 200}, {"shop": 100, "title": "Test Bell Bearing", "unlock": 7010,
                               "bell": item("Test Bell Bearing", "bell_bearings", 1, 8920, 400)}]},
]
json.dump(f, open(f"{out}/merchants-items.json", "w"), indent=1)
places = json.load(open(f"{out}/details-places/places.json"))
places["build"] = "ptest3"
for p in places["places"]:
    if p["id"] == "p2":  # the castle's mark, as the game's map point names its block
        p.update(id="p100000", y=CY + 140)
json.dump(places, open(f"{out}/merchants-places/places.json", "w"), indent=1)
PY
echo "9001 402" > "$OUT/merchants-picked.txt"
PREVIEW_ITEMS=$OUT/merchants-items.json PREVIEW_ICONS=$OUT/icons PREVIEW_DETAILS=$OUT/details.json PREVIEW_PLACES=$OUT/merchants-places \
  PREVIEW_PICKED_FILE=$OUT/merchants-picked.txt start_preview "$OUT/merchants-data"
run merchants "$OUT/merchants-picked.txt" || status=1
stop_preview
# The logbook (stage 33b). `logbook`:
# the preview's own logbook (PREVIEW_LOGBOOK=1: a made-up history through
# the real recorder; a live death through PREVIEW_DEATHS_FILE), settings
# and forget on the server. `logbookfix`: what the preview does not make
# (no logbook, no character, bosses before recording, the equipment's
# details and fallbacks, paging) and every number of a made-up character,
# from a fake server inside the test. Its item list and details make the
# equipped blade (lot type 2) and talisman (4) known items.
# LOGBOOK_SHOTS (a folder) takes the screenshots with captions.txt.
[[ -n ${LOGBOOK_SHOTS:-} ]] && mkdir -p "$LOGBOOK_SHOTS"
mkdir -p "$OUT/logbook-data" "$OUT/logbookfix-data"
echo 0 > "$OUT/logbook-deaths.txt"
echo "" > "$OUT/logbook-picked.txt"
# The made-up game answers the preview character's longsword (stage 36);
# its shield it does not know.
rm -rf "$OUT/logbook-lookup"
mkdir -p "$OUT/logbook-lookup"
python3 -I - "$OUT/logbook-lookup" << 'PY2'
import json, struct, sys, zlib
answer = {"t": 2, "id": 2000000, "name": "Preview Longsword", "info": "A sword of the made-up game",
          "caption": "A longsword made up for the logbook's test.", "icon": 700,
          "k": "weapon", "type": "Test Straight Sword", "wgt": 3.5, "atk": [121, 0, 0, 0, 0], "crit": 100,
          "scl": ["C", "D", "", "", ""], "req": [10, 10, 0, 0, 0]}
json.dump({"2:2000000": answer}, open(f"{sys.argv[1]}/items.json", "w"), indent=1)
# The longsword's single icon (128 px, stage 52's card), one plain colour.
def png(w, h, rgba):
    def chunk(k, d): return struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress((b"\0" + bytes(rgba) * w) * h)) + chunk(b"IEND", b""))
open(f"{sys.argv[1]}/700.png", "wb").write(png(128, 128, (200, 160, 60, 255)))
PY2
PREVIEW_LOGBOOK=1 PREVIEW_DEATHS_FILE=$OUT/logbook-deaths.txt PREVIEW_ITEMS=$OUT/items.json PREVIEW_ICONS=$OUT/icons \
  PREVIEW_DETAILS=$OUT/details.json PREVIEW_LOOKUP=$OUT/logbook-lookup PREVIEW_PICKED_FILE=$OUT/logbook-picked.txt start_preview "$OUT/logbook-data"
LOGBOOK_SHOTS=${LOGBOOK_SHOTS:-} run logbook "$OUT/logbook-deaths.txt" || status=1
stop_preview
python3 -I - "$OUT" << 'PY2'
import json, sys
out = sys.argv[1]
items = json.load(open(f"{out}/items.json"))
for e in items["entries"]:
    for i in e["items"]:
        if i["id"] == 5000: i["t"] = 2
        if i["id"] == 1000: i["t"] = 4
items["texts"]["2:5000"] = items["texts"].pop("1:5000")
json.dump(items, open(f"{out}/logbook-items.json", "w"), indent=1)
details = json.load(open(f"{out}/details.json"))
details["items"]["2:5000"] = details["items"].pop("1:5000")
details["items"]["4:1000"] = details["items"].pop("1:1000")
json.dump(details, open(f"{out}/logbook-details.json", "w"), indent=1)
PY2
PREVIEW_ITEMS=$OUT/logbook-items.json PREVIEW_ICONS=$OUT/icons PREVIEW_DETAILS=$OUT/logbook-details.json \
  PREVIEW_PICKED_FILE=$OUT/logbook-picked.txt start_preview "$OUT/logbookfix-data"
LOGBOOK_SHOTS=${LOGBOOK_SHOTS:-} run logbookfix "$OUT/logbookfix-data" || status=1
stop_preview
# Quick routes, Go here on items, places and bosses, right-click, and the
# explored map growing with the preview's walk (stage 17b). QUICK_SHOTS
# (a folder) takes its JPEG screenshots.
mkdir -p "$OUT/quick-data"
echo "9001" > "$OUT/quick-picked.txt"
PREVIEW_ITEMS=$OUT/items.json PREVIEW_ICONS=$OUT/icons PREVIEW_PLACES=$OUT/places PREVIEW_PICKED_FILE=$OUT/quick-picked.txt \
  start_preview "$OUT/quick-data"
run quick "$OUT/quick-data" || status=1
stop_preview
# The death waypoint, passed waypoints and walked routes, the question on a
# walked route, its guide bar, Delete at the top (stage 51). Two routes with
# a death's waypoint, away from the preview's walk; "walk" is followed.
mkdir -p "$OUT/waypoints-data/routes"
python3 - "$OUT/waypoints-data" << 'PY51'
import json, sys
def route(name, names, x, y):
    w = [dict(id=i + 1, name=n, x=x + 40 * i, y=y, map="overworld", death=n == "Your runes") for i, n in enumerate(names)]
    return dict(format="wayfarers-codex-route", version=1, name=name, radius_m=30, waypoints=w)
data = sys.argv[1]
json.dump(route("walk", ["Your runes", "a", "b", "c"], 3450, 6990), open(f"{data}/routes/walk.json", "w"))
json.dump(route("other", ["Your runes"], 3450, 7450), open(f"{data}/routes/other.json", "w"))
json.dump({"active": "walk"}, open(f"{data}/state.json", "w"))
PY51
PREVIEW_NO_CAVE=1 start_preview "$OUT/waypoints-data"
run waypoints "$OUT/waypoints-data" || status=1
stop_preview
# Many places at once in their best order (stage 53): made-up items, a
# small dungeon (the preview's made-up cave), graces and a boss on both
# sides of the preview's wall, an item picked up, a grace lit, an item on
# the island no walk reaches; Add all from the Items tab, the dungeon's
# popup and a box drawn on the map, the summary, the limit, Best order
# with undo (and the death waypoint kept first), and a single new
# waypoint put where it adds the least walking, with its setting.
if [[ -z ${PAGE_PHASES:-} || " $PAGE_PHASES " == *" bestorder "* ]]; then
  mkdir -p "$OUT/order-data/routes" "$OUT/order-places"
  python3 -I - "$OUT" << 'PY53'
import json, sys
out = sys.argv[1]
items = json.load(open(f"{out}/items.json"))
items["build"] = "order53"
def item(name, cat, id, ic):
    return {"name": name, "n": 1, "id": id, "t": 1, "cat": cat, "ic": ic}
def at(x, y, h=100.0):
    return {"block": "m60_42_36", "map": "overworld", "x": x, "y": y, "h": h}
def inner(x, y, h):
    return {"block": "m31_07", "dungeon": "m31_07", "inner": [x, y, h]}
E = lambda flag, name, place, cat="smithing_stones", ic=300: {"flag": flag, "kind": "ground", "lot": flag,
    "items": [item(name, cat, 10100 + flag % 100, ic)], "places": [place]}
items["entries"] = [
    E(5301, "West Stone", at(3700, 7100)),
    E(5302, "Picked Stone", at(3720, 7150)),
    E(5303, "South Stone", at(3760, 7380)),
    E(5304, "East Stone", at(3850, 7100)),
    E(5305, "Far East Stone", at(3850, 7380)),
    E(5306, "Island Stone", at(4150, 7150)),
    E(5311, "Hollow Blade", inner(3700, 7248, 60.0), "weapons", 700),
    E(5312, "Hollow Stone", inner(3750, 7248, 60.0)),
    E(5313, "Chamber Stone", inner(3720, 7300, 20.0)),
]
items["dungeons"] = [{"id": "m31_07", "name": "Test Hollow", "map": "overworld", "x": 3640.0, "y": 7248.0, "h": 100.0}]
json.dump(items, open(f"{out}/order-items.json", "w"), indent=1)
# Beside the graphs too: the dungeon's entrance for the walking paths.
json.dump({"dungeons": items["dungeons"]}, open(f"{out}/order-data/items.json", "w"))
def place(pid, kind, name, x, y, flags, **more):
    p = {"id": pid, "kind": kind, "map": "overworld", "x": x, "y": y, "h": 100.0, "icon": 1, "flags": flags, "name": name}
    p.update(more)
    return p
places = [
    place("g531", "grace", "Lit Grace", 3600, 7300, [9001], region="Test Vale"),
    place("g532", "grace", "East Grace", 3900, 7300, [9532], region="Test Shore"),
    place("b533", "boss", "East Boss", 3850, 7200, [9533]),
    place("d534", "cave", "Test Hollow", 3640, 7248, [9534], dungeon="m31_07"),
    place("g535", "grace", "Hollow Grace", 3640, 7248, [9535], dungeon="m31_07", inner=[3760.0, 7248.0, 60.0], **{"in": "Test Hollow"}),
]
json.dump({"format": 1, "fingerprint": "test", "build": "ptest53", "lang": "engus", "places": places, "stats": {}},
          open(f"{out}/order-places/places.json", "w"), indent=1)
# A route with the place of the last death first, in a poor order.
w = [dict(id=1, name="Your runes", x=3450, y=7450, map="overworld", h=100.0, death=True),
     dict(id=2, name="East", x=3850, y=7100, map="overworld"), dict(id=3, name="West", x=3700, y=7100, map="overworld")]
json.dump(dict(format="wayfarers-codex-route", version=1, name="With a death", radius_m=5, waypoints=w),
          open(f"{out}/order-data/routes/with-a-death.json", "w"))
PY53
  echo "9001 5302" > "$OUT/order-picked.txt"
  PREVIEW_PATHS=1 PREVIEW_NO_CAVE=1 PREVIEW_ITEMS=$OUT/order-items.json PREVIEW_ICONS=$OUT/icons \
    PREVIEW_PLACES=$OUT/order-places PREVIEW_PICKED_FILE=$OUT/order-picked.txt start_preview "$OUT/order-data"
  run bestorder "$OUT/order-data" || status=1
  stop_preview
else
  echo "page-test bestorder: skipped (PAGE_PHASES)"
fi
# Route stops that wait on a quest (stage 72): the questlines above with
# rewards on made-up item flags, on the walking paths' land.
if [[ -z ${PAGE_PHASES:-} || " $PAGE_PHASES " == *" queststops "* ]]; then
  rm -rf "$OUT/qstops-data"
  mkdir -p "$OUT/qstops-data"
  python3 -I - "$OUT/quests.json" "$OUT/qstops-quests.json" << 'PY72'
import json, sys
q = json.load(open(sys.argv[1]))
def item(name, id):
    return {"name": name, "n": 1, "id": id, "t": 1, "cat": "key_items", "ic": 228}
line = {l["id"]: l for l in q["lines"]}
line["witch"]["rewards"] = [
    {"how": "gift", "flag": 5402, "items": [item("Gift Crown", 8102)], "step": 3},
    {"how": "gift", "flag": 5407, "items": [item("New Crown", 8107)], "step": 3},
    {"how": "pickup", "flag": 5405, "items": [item("Ready Seed", 8105)], "step": 1},
    {"how": "shop", "flag": 5401, "items": [item("Free Stone", 8101)], "step": 3, "who": "Test Merchant", "runes": 100},
]
# Dies at either end (as Thops, stage 72): locked by neither.
line["witch"]["ends"].append({"text": "The witch fell in her tower.", "kind": "failed", "when": [[9157]]})
line["witch"]["rewards"].append({"how": "body", "flag": 5409, "items": [item("Witch Bell", 8109)], "end": 0})
# A chest opened with the key of the step before (the Dark Moon Ring's).
line["witch"]["rewards"] += [
    {"how": "pickup", "flag": 5411, "items": [item("Test Blade", 8111)], "step": 2},
    {"how": "pickup", "flag": 5410, "items": [item("Vault Ring", 8110)], "step": 3},
]
# A step done by nothing but the pickup itself (Thops's Barrier): the
# scarab is there once the witch has left her tower (9158).
line["witch"]["steps"].append({"text": "A scarab drops the Scarab Ash.", "kind": "optional", "done": [[5412]]})
line["witch"]["rewards"].append({"how": "body", "flag": 5412, "items": [item("Scarab Ash", 8112)], "step": 4, "from": [[9158]]})
line["hermit"]["rewards"] = [{"how": "gift", "flag": 5408, "items": [item("Hermit Gift", 8108)], "step": 1}]
line["wolf"]["rewards"] = [
    {"how": "body", "flag": 5403, "items": [item("Body Bell", 8103)], "dead": True},
    {"how": "pickup", "flag": 5404, "items": [item("Wolf Fang", 8104)], "step": 1},
    # Only on his body at the road (9168): killed elsewhere, it is lost.
    {"how": "body", "flag": 5450, "items": [item("Road Bow", 8150)], "dead": True, "from": [[9169, 9168]]},
]
q["format"] = 2
q["build"] = "qtest72"
json.dump(q, open(sys.argv[2], "w"), indent=1)
PY72
  echo "9150 9151 9160 9111 9165" > "$OUT/qstops-picked.txt"
  PREVIEW_PATHS=1 PREVIEW_NO_CAVE=1 PREVIEW_ITEMS=$OUT/items.json PREVIEW_ICONS=$OUT/icons PREVIEW_PLACES=$OUT/places \
    PREVIEW_QUESTS=$OUT/qstops-quests.json PREVIEW_PICKED_FILE=$OUT/qstops-picked.txt start_preview "$OUT/qstops-data"
  run queststops "$OUT/qstops-picked.txt" || status=1
  stop_preview
else
  echo "page-test queststops: skipped (PAGE_PHASES)"
fi
# What blocks the items (web/gates.js, codex-core's itemgates.rs): made-up
# gates and items on the walking paths' land; the phase writes the file the
# gates are read from (<picked file>.gates), absent at first: not read.
if [[ -z ${PAGE_PHASES:-} || " $PAGE_PHASES " == *" itemgates "* ]]; then
  rm -rf "$OUT/gates-data"
  mkdir -p "$OUT/gates-data/routes"
  python3 -I - "$OUT/items.json" "$OUT/gates-items.json" "$OUT/gates-data/routes/old-route.json" << 'PYGATES'
import json, sys
f = json.load(open(sys.argv[1]))
lock = lambda id, says, **k: dict(id=id, kind="lock", says=says, how=k.pop("how", says + "."), **k)
f["gates"] = [
    lock("area", "In a far land, not open yet", how="In a far land, which opens late.", flags=[[7001]], far=True),
    lock("key", "Sealed: needs a Test Key", flags=[[7002]], items=[[8901, 1]]),
    lock("manor", "Locked: beat the boss of Test Manor first", says_named="Locked: beat Sir Test in Test Manor", flags=[[7003]]),
    lock("tower", "Sealed: a quest nearby opens it", says_named="Sealed: serve the Test Witch", met=[7005], flags=[[7004]]),
    dict(id="door", kind="door", says="The door opens from inside: come in from the roof", how="Come in from the roof.", flags=[[7006]]),
    dict(id="drop", kind="drop", says="Dropped by an enemy here", how="Dropped by an enemy here: kill it.", tag_only=True),
    dict(id="scarab", kind="drop", says="Kill the Test Scarab (it flees, back after a rest)", how="Carried by a Test Scarab: kill it."),
    dict(id="boss", kind="boss", says="Reward for beating the boss here", how="Reward for beating the boss here.", tag_only=True),
    dict(id="night", kind="night", says="Comes at night", how="Comes only at night.", tag_only=True),
]
def entry(flag, name, x, y, *gates):
    return dict(flag=flag, kind="chest", source="treasure", lot=flag, gates=list(gates),
                items=[dict(name=name, n=1, id=flag, t=1, cat="key_items", ic=228)],
                places=[dict(map="overworld", x=x, y=y, h=100.0, block="m60_44_36")])
f["entries"] += [
    entry(5501, "Free Stone", 3700, 7100), entry(5502, "Locked Crown", 3850, 7100, "area", "key", "drop"),
    entry(5503, "Dropped Ash", 3760, 7380, "drop"), entry(5504, "Far Rune", 3850, 7380, "area"),
    entry(5505, "Tower Stone", 3720, 7150, "manor", "tower"), entry(5506, "Old Blade", 3700, 7300, "key"),
    entry(5507, "Roof Sword", 3740, 7250, "door"), entry(5508, "Night Charm", 3770, 7200, "night"),
    entry(5509, "New Crown", 3810, 7210, "key"), entry(5510, "New Ash", 3800, 7200, "drop"),
    entry(5511, "Unnamed Seed", 3790, 7350, "key"), entry(5512, "Cave Staff", 3810, 7310, "key"),
    entry(5513, "Twin Hood", 3830, 7330, "key"), entry(5514, "Twin Robe", 3830, 7330, "key"),
    entry(5515, "Scarab Ash", 3750, 7300, "scarab"),
]
# Inside a small dungeon: no spot on the map, only the one in there.
f["entries"][-4]["places"] = [dict(block="m31_03", dungeon="m31_03", inner=[3810.0, 7310.0, 100.0])]
# A long route: many drops and boss rewards among a few of the others.
LONG = ["drop", "drop", "boss", "drop", "scarab", "drop", "drop", "key", "drop", "boss", "drop", "drop", None, "drop", "door", "drop",
        "boss", "drop", "drop", "manor"]
NAMES = ["Smithing Stone [3]", "Golden Rune [5]", "Bear Talisman", "Arteria Leaf", "Ash of War: Test Step", "Broadsword", "Kukri",
         "Imbued Test Key", "Warped Axe", "Remembrance of the Test Lord", "Beast Blood", "Knight Helm", "Stonesword Key", "Rune Arc",
         "Sword of Night and Test", "Glintstone Kris", "Great Rune", "Larval Tear", "Somber Smithing Stone [7]", "Test Snow Hat"]
f["entries"] += [entry(5520 + i, n, 3600 + 25 * (i % 6), 7080 + 60 * (i // 6), *([g] if g else [])) for i, (n, g) in enumerate(zip(NAMES, LONG))]
# An enemy on a perch 12 m over the walker's round: no walk leads up there.
f["entries"].append(entry(5516, "Perch Stone", 3731, 7217, "drop"))
f["entries"][-1]["places"][0]["h"] = 112.0
# Another on the round itself, at the player's height.
f["entries"].append(entry(5517, "Yard Stone", 3731, 7217, "drop"))
f["build"] = "gatestest"
json.dump(f, open(sys.argv[2], "w"))
# A route as 0.5.6 wrote it: its stops do not name their items' flags.
w = [dict(id=1, name="Old Blade", x=3700, y=7300, map="overworld", h=100.0), dict(id=2, name="Spot", x=3720, y=7320, map="overworld"),
     # Unnamed in spoiler-free mode; in a small dungeon; one of two on its spot.
     dict(id=3, name="Item", x=3790, y=7350, map="overworld", h=100.0), dict(id=4, name="Cave Staff", x=3810, y=7310, map="overworld", h=100.0),
     dict(id=5, name="Item", x=3830, y=7330, map="overworld", h=100.0),
     # A quest's reward: there once the witch has left (9158).
     dict(id=6, name="Item", x=3750, y=7300, map="overworld", h=100.0)]
json.dump(dict(format="wayfarers-codex-route", version=1, name="An old route", radius_m=5, waypoints=w), open(sys.argv[3], "w"))
PYGATES
  echo "9001" > "$OUT/gates-picked.txt"
  rm -f "$OUT/gates-picked.txt.gates"
  python3 -I -c 'import json, sys
q = json.load(open(sys.argv[1]))
w = next(l for l in q["lines"] if l["id"] == "witch")
w["rewards"] = [{"how": "gift", "flag": 5501, "step": 3, "items": [{"name": "Free Stone", "n": 1, "id": 5501, "t": 1, "cat": "key_items", "ic": 228}]},
                {"how": "body", "flag": 5515, "step": 3, "from": [[9158]], "items": [{"name": "Scarab Ash", "n": 1, "id": 5515, "t": 1, "cat": "key_items", "ic": 228}]}]
q["build"] = "gatesquests"
json.dump(q, open(sys.argv[2], "w"))' "$OUT/quests.json" "$OUT/gates-quests.json"
  PREVIEW_PATHS=1 PREVIEW_NO_CAVE=1 PREVIEW_ITEMS=$OUT/gates-items.json PREVIEW_ICONS=$OUT/icons PREVIEW_PLACES=$OUT/places \
    PREVIEW_QUESTS=$OUT/gates-quests.json PREVIEW_PICKED_FILE=$OUT/gates-picked.txt PREVIEW_GATES_FILE=$OUT/gates-picked.txt.gates \
    start_preview "$OUT/gates-data"
  run itemgates "$OUT/gates-picked.txt" || status=1
  stop_preview
else
  echo "page-test itemgates: skipped (PAGE_PHASES)"
fi
mkdir -p "$OUT/polish-data"
[[ -n ${POLISH_SHOTS:-} ]] && mkdir -p "$POLISH_SHOTS"
echo "9001 9003 9012" > "$OUT/polish-picked.txt"
PREVIEW_ITEMS=$OUT/details-items.json PREVIEW_ICONS=$OUT/icons PREVIEW_DETAILS=$OUT/details.json PREVIEW_PLACES=$OUT/details-places \
  PREVIEW_PICKED_FILE=$OUT/polish-picked.txt start_preview "$OUT/polish-data"
POLISH_SHOTS=${POLISH_SHOTS:-} run polish "$OUT/polish-data" || status=1
stop_preview
mkdir -p "$OUT/guide-data"
printf '[lan]\nenabled = false\n' > "$OUT/guide-data/config.toml"
PREVIEW_GRACE=1 start_preview "$OUT/guide-data"
run guide "$OUT/guide-data" || status=1
stop_preview
# A game without the grace light (the reason as the DLL gives it), with a
# config.toml as 0.3.0 wrote it with the hidden mist trail switch on.
mkdir -p "$OUT/guide-none-data"
printf '[guide]\nenabled = true\ntrail = false\nmist_trail = true\n' > "$OUT/guide-none-data/config.toml"
PREVIEW_GRACE="the game's effect functions were not found in this game version (create: not found)" \
  start_preview "$OUT/guide-none-data"
run guidenone "$OUT/guide-none-data" || status=1
stop_preview
echo "files: $OUT (screenshots page-*.png, phone-*.png; data in data/ and lan-data/)"
exit $status
