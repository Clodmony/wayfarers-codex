#!/usr/bin/env bash
# shut.sh [commit] : every gate shut alone, and all that are shut in a new game: what does the full net of the
# game's ground reach that the mod's network does not? From the graces, from both sides of the gate and from
# dead-end ground near it. shut/known.tsv holds the known differences with a reason each; any other fails by name.
# The capital after the fire is a part of its own (burnt), against the net of that city alone.
# And: from both sides of each shut gate the mod must show the way that is open. About 90 s.
set -uo pipefail; . "$(dirname "$0")/env.sh"; need points.json paths net
c=$(git -C "$REPO" rev-parse --short=7 "${1:-HEAD}^{commit}") || exit 2; H=$ROUTE_WORK/shut; O=$H/$c; mkdir -p "$O/mod" "$O/out"; e=0
tree "$c" "$H/src" || exit 2; P=$H/src/crates/codex-core/src/paths
sed -i 's/^    points: \[u32; 2\],/    pub(super) points: [u32; 2],/' "$P/exact.rs"
for n in dump ground names; do cp "$R/shut/$n.rs" "$P/shut_$n.rs"; printf '\n#[cfg(test)]\nmod shut_%s;\n' $n >> "$P/../paths.rs"; done
g++ -O2 -std=c++20 -pthread -o "$H/gates" "$R/shut/gates.cpp" 2> "$H/g++.log" & g=$!
B=$(tests "$H/src" "$H/target" "$O/build.log"); [[ -x $B ]] || { grep -m5 -A5 '^error' "$O/build.log"; echo "FAIL  shut gates: the build failed"; exit 2; }
wait $g || { head -5 "$H/g++.log"; echo "FAIL  shut gates: gates.cpp did not build"; exit 2; }
r() { nice -n 15 "$B" --include-ignored --nocapture "$1" 2>&1 | grep -aE 'panicked|test result|STEP'; }
{ T2_OUT=$O/mod r t2_dump & N3_OUT=$O/mod/gates.jsonl r n3_gates & T3_OUT=$O/names.jsonl r t3_names & wait; } > "$O/probe.said"
[[ $(grep -c 'test result: ok' "$O/probe.said") == 3 ]] || { tail -5 "$O/probe.said"; echo "FAIL  shut gates: a probe broke off"; exit 2; }
python3 "$R/shut/traps.py" "$O/mod" > "$O/traps.said"
maps='overworld underground dlc'; [[ -d $ROUTE_DATA/net/burnt ]] && maps+=' burnt' || echo 'SKIPPED: the burnt capital, its net is not there'
for m in $maps; do
  (SRC=$H/src python3 "$R/shut/gates.py" "$O/mod/$m" && COPY=1 nice -n 15 "$H/gates" "$ROUTE_DATA/net/$m" "$O/mod/$m" "$O/out/$m" "$T" 2> "$O/out/$m.log") &
done; wait
python3 "$R/shut/known.py" "$O/out" "$R/shut/known.tsv" > "$O/known.said" || e=1; tail -n 40 "$O/known.said"
grep STEP\ asked "$O/probe.said"; grep -q 'not the open way 0$' "$O/probe.said" || { echo "FAIL  the mod stops at a shut gate though a way is open:"; grep -m5 '"ok":false' "$O/names.jsonl" | cut -c1-260; e=1; }
[[ $e == 0 ]] && echo "PASS  shut gates against the net" || echo "FAIL  shut gates against the net"; exit $e
