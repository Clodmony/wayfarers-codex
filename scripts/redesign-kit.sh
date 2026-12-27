#!/usr/bin/env bash
# Builds the redesign kit: the page running from disk (index.html, no
# server, no game) with made-up progress in a small part of the game, its
# screenshots and a README for whoever redesigns it, as a zip.
#
#   scripts/redesign-kit.sh <game data folder>   # -> $S/redesign-kit/wayfarers-codex-redesign.zip
#
# The game data folder is a `wayfarers_codex/` folder a test game run
# built (scripts/run-test.sh: map, map-underground, map-dlc, items.json,
# details.json, icons/, places.json, symbols/, quests.json, paths/), never
# a player's. Its map pictures and icons come from the game's files: the
# kit is for a redesign, not to publish.
#
# Steps (scripts/redesign-kit/): a page-preview with that data and
# made-up progress (a route, two markers, items near the walk picked up, a
# logbook), record.mjs tours the page in a headless browser and records its
# answers and 90 s of the event stream, trim.py cuts them down to central
# Limgrave and ten questlines, build.py makes the site (the page's own
# files, demo-shim.js standing in for the server, the pictures it needs),
# check.mjs opens it from disk, checks it and takes the screenshots.
# Stops only what it started. Needs node, a browser (scripts/page-browser.sh), python3 with PIL.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
K=$ROOT/scripts/redesign-kit
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
G=${1:?usage: scripts/redesign-kit.sh <game data folder>}
G=$(cd "$G" && pwd)
OUT=$S/redesign-kit
PORT=${KIT_PORT:-47890}
export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$S/target}

die() { echo "redesign-kit: $*" >&2; exit 1; }
for f in map/map.json map-underground/map.json map-dlc/map.json items.json details.json icons/items.json places.json quests.json symbols; do
  [[ -e $G/$f ]] || die "$G has no $f (a test run's data folder is needed)"
done
python3 -c "import PIL" 2> /dev/null || die "python3 needs PIL (python-pillow)"
. "$ROOT/scripts/page-browser.sh"
[[ -n $PAGE_BROWSER ]] || die "$NO_PAGE_BROWSER"
curl -s -m 1 "http://127.0.0.1:$PORT/" > /dev/null && die "port $PORT is in use"

cargo build -q -p codex-core --example page-preview --manifest-path "$ROOT/Cargo.toml"
rm -rf "$OUT"
mkdir -p "$OUT/data" "$OUT/places"
cp -r "$G/paths" "$OUT/data/paths" 2> /dev/null || true
cp "$G/places.json" "$OUT/places/"
cp -r "$G/symbols" "$OUT/places/symbols"
# Made-up progress: every other item within 900 px of the walk picked up.
python3 -I - "$G/items.json" "$OUT/picked.txt" << 'PY'
import json, math, sys
it = json.load(open(sys.argv[1]))
flags = [e["flag"] for i, e in enumerate(it["entries"]) if i % 2 == 0 and any(
    p.get("map") == "overworld" and p.get("x") is not None and math.hypot(p["x"] - 3671, p["y"] - 7216) < 900
    for p in e.get("places", []))]
open(sys.argv[2], "w").write(" ".join(map(str, flags)) + "\n")
PY
echo 3 > "$OUT/deaths.txt"

PREVIEW=""
. "$ROOT/scripts/browser-sweep.sh"
trap 'browser_sweep "$OUT/brave-record" "$OUT/brave-check"; [[ -n $PREVIEW ]] && kill "$PREVIEW" 2> /dev/null && wait "$PREVIEW" 2> /dev/null; true' EXIT
PREVIEW_LOGBOOK=1 PREVIEW_DEATHS_FILE=$OUT/deaths.txt PREVIEW_ITEMS=$G/items.json PREVIEW_ICONS=$G/icons \
  PREVIEW_DETAILS=$G/details.json PREVIEW_PLACES=$OUT/places PREVIEW_QUESTS=$G/quests.json \
  PREVIEW_PICKED_FILE=$OUT/picked.txt PREVIEW_GRACE=1 PREVIEW_CHARACTER="Demo Wayfarer" \
  "$CARGO_TARGET_DIR/debug/examples/page-preview" "$G/map" "$OUT/data" "$PORT" > "$OUT/preview.out" 2>&1 &
PREVIEW=$!
for _ in $(seq 1 50); do
  curl -s -m 1 -H "Host: localhost:$PORT" "http://127.0.0.1:$PORT/api/data" > /dev/null && break
  sleep 0.2
done

# A route at Limgrave and two markers.
U=http://127.0.0.1:$PORT
post() { curl -sf -H "Host: localhost:$PORT" -H "Content-Type: application/json" "$@"; }
r=$(post -X POST "$U/api/routes" -d '{"name":"Limgrave loop"}')
id=$(python3 -I -c 'import json,sys; print(json.loads(sys.argv[1])["id"])' "$r")
rev=$(python3 -I -c 'import json,sys; print(json.loads(sys.argv[1])["rev"])' "$r")
post -X PUT "$U/api/routes/$id" -d "{\"rev\":$rev,\"name\":\"Limgrave loop\",\"radius_m\":30,\"waypoints\":[
  {\"name\":\"Gatefront Ruins\",\"x\":3785.8,\"y\":6963.0,\"h\":93.2,\"map\":\"overworld\"},
  {\"name\":\"Agheel Lake North\",\"x\":3888.0,\"y\":6983.9,\"h\":88.8,\"map\":\"overworld\"},
  {\"name\":\"Murkwater Cave\",\"x\":4043.2,\"y\":6978.9,\"h\":62.9,\"map\":\"overworld\"},
  {\"name\":\"Waypoint Ruins\",\"x\":4231.2,\"y\":7228.9,\"h\":90.8,\"map\":\"overworld\"}]}" > /dev/null
post -X POST "$U/api/active" -d "{\"route\":\"$id\"}" > /dev/null
post -X POST "$U/api/markers" -d '{"label":"Smithing stone miner","x":3760,"y":7110,"map":"overworld","color":"gold"}' > /dev/null
post -X POST "$U/api/markers" -d '{"label":"Come back with a torch","x":3590,"y":7330,"map":"overworld","color":"red"}' > /dev/null

node "$K/record.mjs" "http://localhost:$PORT" "$OUT/brave-record" "$OUT/recorded.json"
kill "$PREVIEW" 2> /dev/null; wait "$PREVIEW" 2> /dev/null || true
PREVIEW=""
python3 -I "$K/trim.py" "$OUT/recorded.json" "$OUT/recorded-small.json"
python3 -I "$K/build.py" "$ROOT" "$G" "$OUT/recorded-small.json" "$OUT/site/wayfarers-codex-redesign"
node "$K/check.mjs" "$OUT/site/wayfarers-codex-redesign" "$OUT/brave-check" "$OUT/site/wayfarers-codex-redesign/screenshots"
python3 -I -c "import shutil, sys; shutil.make_archive(sys.argv[1], 'zip', sys.argv[2], 'wayfarers-codex-redesign')" \
  "$OUT/wayfarers-codex-redesign" "$OUT/site"
rm -rf "$OUT/brave-record" "$OUT/brave-check"
echo "redesign kit: $OUT/wayfarers-codex-redesign.zip"
