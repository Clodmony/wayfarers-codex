#!/usr/bin/env bash
# states.sh [commit] [accept] : every place counted with the doors in their real states, the calculated network
# against the old one: nothing opened, every door shut alone, every pair in a dungeon, every three in the big
# ones. Fails when a place is lost that states/known.json.gz does not name for that state, or a door cannot be
# passed from its front. And once as a first-time player finds the lifts: each one that has to be switched on from its
# other stop stands still until that stop is come to; and once with every gate shut, each opened only from the side the game opens it from
# (first.py, first-deeds.tsv: what events open and where; first-known.tsv: places lost all the same, with the reason). accept: this run's losses are the known ones from now on. A few minutes.
set -uo pipefail; . "$(dirname "$0")/env.sh"; need points.json paths
c=$(git -C "$REPO" rev-parse --short=7 "${1:-HEAD}^{commit}") || exit 2; H=$ROUTE_WORK/states; export SC=$H/$c; mkdir -p "$SC"/{spec,out} "$H/bench/src/bin"
tree "$c" "$H/wt" || exit 2; P=$H/wt/crates/codex-core/src
cp "$R/states/state_count.rs" "$P/paths/"; sed -i '0,/^pub mod area;/s//pub mod area;\npub mod state_count;/' "$P/paths.rs"
cp "$R/states/Cargo.toml" "$H/bench/"; cp "$R/states/state-count.rs" "$H/bench/src/bin/"
(cd "$H/bench" && CARGO_TARGET_DIR=$H/target nice -n 15 cargo build --release --offline -j "$J") > "$SC/out/build.log" 2>&1 || { grep -m5 -A7 '^error' "$SC/out/build.log"; echo "FAIL  door states: the build failed"; exit 2; }
cp "$H/target/release/state-count" "$SC/"; b() { nice -n 15 "$SC/state-count" "$@"; }; p=$CODEX_CARIA_PATHS q=$ROUTE_POINTS
{ b dump "$p" "$SC/out/gates.tsv" 2> "$SC/out/dump.log" && python3 "$R/states/spec.py" && python3 "$R/states/many.py"; } > "$SC/out/spec.log" 2>&1 || { tail -3 "$SC/out/dump.log" "$SC/out/spec.log"; echo "FAIL  door states: no list of doors"; exit 2; }
b run "$p" "$q" "$SC/spec/base.jsonl" "$SC/out/base.jsonl" 1 2> "$SC/out/base.log" & x=$!
b fronts "$p" "$q" "$SC/out/fronts.tsv" 2> "$SC/out/fronts.log" & y=$!
b fast "$p" "$q" "$SC/spec/many.jsonl" "$SC/out/many.jsonl" "$T" 2> "$SC/out/many.log" & z=$!
b first "$p" "$q" "$SC/out/first.tsv" "$R/states/first-deeds.tsv" 2> "$SC/out/first.log" & f=$!
wait $x && wait $y && wait $z && wait $f || { echo "FAIL  door states: a count broke off"; exit 2; }
e=0; python3 "$R/states/first.py" "$SC/out/first.tsv" || e=1
python3 "$R/states/judge-run.py" "$SC" "${@:2}" && [[ $e == 0 ]] && echo "PASS  door states" || { echo "FAIL  door states"; exit 1; }
