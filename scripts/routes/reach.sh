#!/usr/bin/env bash
# reach.sh <old commit> [commit] : every place, with every door open, before and after the fire, from The First
# Step and from the graces: one that is lost against the old commit, or whose way got much longer, fails by name
# (REACH_ALLOW: a list of allowed ones, reach/cmp.py). And from each grace by itself: one that is locked in, or
# loses a place states/graces.json.gz does not name, fails (GRACES=accept takes this run as the known one).
set -uo pipefail; . "$(dirname "$0")/env.sh"; need points.json paths; H=$ROUTE_WORK/reach; mkdir -p "$H"; e=0
o=$(git -C "$REPO" rev-parse --short=7 "${1:?the old commit}^{commit}") && c=$(git -C "$REPO" rev-parse --short=7 "${2:-HEAD}^{commit}") || exit 2
for x in $o $c; do
  [[ -x $H/reach-$x ]] || {
    tree $x "$H/src" || exit 2; P=$H/src/crates/codex-core/src
    cp "$R/reach/reach.rs" "$P/paths/route_reach.rs"; cat "$R/reach/near.rs" >> "$P/paths/spread.rs"; printf '\n#[cfg(test)]\nmod route_reach;\n' >> "$P/paths.rs"
    B=$(tests "$H/src" "$H/target" "$H/build-$x.log"); [[ -x $B ]] || { grep -m5 -A7 '^error' "$H/build-$x.log"; echo "FAIL  the count: the build of $x failed"; exit 2; }
    cp "$B" "$H/reach-$x"; }
done
r() { nice -n 15 "$1" --ignored --nocapture --exact "paths::route_reach::$2" > "$3" 2>&1; }
for x in $o $c; do
  [[ -s $H/$x.tsv ]] || { REACH_OUT=$H/$x.tmp r "$H/reach-$x" reach "$H/$x.log" && mv "$H/$x.tmp" "$H/$x.tsv"; } &
done; TN=$T r "$H/reach-$c" graces "$H/graces-$c.log" & wait
for x in $o $c; do [[ -s $H/$x.tsv ]] || { tail -3 "$H/$x.log"; echo "FAIL  the count of $x broke off"; exit 2; }; done
python3 "$R/reach/cmp.py" "$H/$o.tsv" "$H/$c.tsv" ${REACH_ALLOW:+"$REACH_ALLOW"} > "$H/$o-$c.txt" || e=1; head -60 "$H/$o-$c.txt" | cut -c1-220
python3 "$R/states/graces.py" "$H/graces-$c.log" ${GRACES:+"$GRACES"} || e=1
[[ $e == 0 ]] && echo "PASS  the count of every place" || echo "FAIL  the count of every place"; exit $e
