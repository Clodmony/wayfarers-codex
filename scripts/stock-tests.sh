#!/usr/bin/env bash
# Runs ALL of codex-core's stock tests: the ones marked "ignored", because
# they need the maps' stock paths and a few measured cases that are not in
# the repository. "cargo test" leaves them out without a word; this names
# every one that is skipped or fails.
#
#   scripts/stock-tests.sh              # all
#   scripts/stock-tests.sh gate fog     # those with one of the words
#
# One process per test, STOCK_JOBS (6) at a time, STOCK_TIMEOUT (300) seconds
# each; the one with a limit on the clock by itself at the end. PATHS_DIR: the stock paths. STOCK_CASES: the folder of the cases
# (order/, route/, under/, points.json); a test whose case is missing is
# skipped by name. STOCK_LOGS: where each test's output goes.
#
# scripts/stock-known.tsv names the tests that are known to fail, with the
# reason. They are printed every time and do not fail the run. A failure
# that is not on the list does, and so does a listed test that passes: its
# row has to go.
set -u
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
PATHS_DIR=${PATHS_DIR:-${CODEX_CARIA_PATHS:-$S/coarse-shift/data-new/paths}}
CASES=${STOCK_CASES:-$S/stock-cases}
LOGS=${STOCK_LOGS:-${CARGO_TARGET_DIR:-$PWD/target}/stock-tests}
KNOWN=$PWD/scripts/stock-known.tsv
[[ -f $PATHS_DIR/paths.json ]] || { echo "stock tests: no stock paths in $PATHS_DIR"; exit 1; }
PATHS_DIR=$(realpath "$PATHS_DIR")
mkdir -p "$LOGS"
rm -f "$LOGS"/*.log "$LOGS/results"

BIN=$(cargo test --release --locked -p codex-core --lib --no-run --message-format=json 2> "$LOGS/build.log" \
  | python3 -I -c 'import json,sys
for l in sys.stdin:
    m = json.loads(l) if l.startswith("{") else {}
    if m.get("executable") and m.get("profile", {}).get("test"): print(m["executable"])' | tail -1)
[[ -x $BIN ]] || { tail -20 "$LOGS/build.log"; echo "stock tests: the build failed"; exit 1; }

export CODEX_CARIA_PATHS=$PATHS_DIR CODEX_LIFT_FIXTURE=$PATHS_DIR CODEX_GATE_FIXTURE=$PATHS_DIR
export CODEX_ACADEMY_PATHS=$PATHS_DIR CODEX_NO_WAY_IN_PATHS=$PATHS_DIR
# The cases that are there.
[[ -d $CASES/under ]] && export CODEX_UNDERGROUND_PATHS=$CASES/under/paths CODEX_SHADE_PATHS=$CASES/under/paths
[[ -d $CASES/order ]] && export CODEX_ORDER_CASE=$CASES/order
[[ -d $CASES/route ]] && export CODEX_ROUTE_CASE=$CASES/route
[[ -f $CASES/points.json ]] && export CODEX_POINTS=$CASES/points.json

one() {
  local log="$LOGS/${1//::/.}.log" t0=$SECONDS word=ok why=""
  (cd crates/codex-core && timeout "${STOCK_TIMEOUT:-300}" "$BIN" --ignored --nocapture --exact "$1") > "$log" 2>&1
  local rc=$?
  if [[ $rc == 124 ]]; then
    word=FAILED why="took longer than ${STOCK_TIMEOUT:-300} s"
  elif [[ $rc != 0 ]] || ! grep -qa '1 passed' "$log"; then
    word=FAILED
    # A test that asks for a variable nobody set has no case here.
    why=$(grep -aoE 'CODEX_[A-Z_]+' "$log" | sort -u | while read -r v; do [[ -n ${!v:-} ]] || echo "$v"; done | head -1)
    if [[ -n $why ]]; then
      word=SKIPPED why="$why is not set"
    else
      why=$(grep -a -A1 'panicked at' "$log" | sed -n 2p | cut -c1-160)
    fi
  fi
  printf '%s\t%s\t%s\t%s\n' "$word" "$1" "$((SECONDS - t0))" "$why" >> "$LOGS/results"
}
export -f one
export BIN LOGS
"$BIN" --list --ignored "$@" 2> /dev/null | sed -n 's/: test$//p' > "$LOGS/names"
[[ -s $LOGS/names ]] || { echo "stock tests: none found"; exit 1; }
# A test with a limit on the clock runs by itself once the others are done:
# beside them it fails by their load, not by its own time.
ALONE='^plan::tests::the_academy_route_is_ordered_whole$'
# STOCK_ALONE=later leaves it out and says so, for a suite that has more
# running beside this; STOCK_ALONE=only runs nothing else, at its end.
case "${STOCK_ALONE:-}" in
  later) grep -E "$ALONE" "$LOGS/names" | sed 's/^/stock LATER    /'; sed -i -E "\\%$ALONE%d" "$LOGS/names" ;;
  only) sed -i -nE "\\%$ALONE%p" "$LOGS/names" ;;
esac
grep -vE "$ALONE" "$LOGS/names" | xargs -r -P "${STOCK_JOBS:-6}" -I{} bash -c 'one {}'
grep -E "$ALONE" "$LOGS/names" | xargs -r -P 1 -I{} bash -c 'one {}'

python3 -I - "$LOGS/results" "$KNOWN" "$LOGS/names" << 'PY'
import sys

rows = [l.rstrip("\n").split("\t") for l in open(sys.argv[1], encoding="utf-8", errors="replace")]
known = dict(l.rstrip("\n").split("\t", 1) for l in open(sys.argv[2], encoding="utf-8") if l.strip() and l[0] != "#")
names = open(sys.argv[3]).read().split()
got = {r[1]: r for r in rows}
bad = 0
for n in sorted(names):
    word, _, _, why = got.get(n, ["FAILED", n, "0", "did not end"])
    if word == "SKIPPED":
        print(f"stock SKIPPED  {n}: {why}")
    elif word == "FAILED" and n in known:
        print(f"stock known    {n}: {known[n]}")
    elif word == "FAILED":
        print(f"stock FAILED   {n}: {why}")
        bad += 1
    elif n in known:
        print(f"stock PASSES   {n}: take its row out of stock-known.tsv")
        bad += 1
count = lambda w: sum(r[0] == w for r in rows)
late = sorted(rows, key=lambda r: -int(r[2]))[0]
print(f"stock tests: {len(names)} in all, {count('ok')} ok, {count('SKIPPED')} skipped, {count('FAILED')} failed, "
      f"{sum(r[0] == 'FAILED' and r[1] in known for r in rows)} of them known; slowest {late[1]} {late[2]} s")
sys.exit(1 if bad else 0)
PY
