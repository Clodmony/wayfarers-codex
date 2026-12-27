#!/usr/bin/env bash
# table.sh <old commit> [commit] : what the tables themselves must hold (table/tablecheck.py): moved ends, ground
# at every boss, and, when the judge is there, every new jump, doubt, steep walk and sure step asked at it.
set -uo pipefail; . "$(dirname "$0")/env.sh"; need points.json; mkdir -p "$ROUTE_WORK/table"
o=$(git -C "$REPO" rev-parse --short=7 "${1:?the old commit}^{commit}") && c=$(git -C "$REPO" rev-parse --short=7 "${2:-HEAD}^{commit}") || exit 2
for x in $o $c; do mkdir -p "$ROUTE_WORK/table/$x"; for m in overworld underground dlc; do git -C "$REPO" show "$x:crates/codex-core/src/paths/exact_$m.bin" > "$ROUTE_WORK/table/$x/exact_$m.bin" || exit 2; done; done
j=--judge; [[ -d $ROUTE_DATA/judge ]] || { echo "SKIPPED: the steps are not asked, $ROUTE_DATA/judge is not there"; j=; }
nice -n 15 python3 "$R/table/tablecheck.py" "$ROUTE_WORK/table/$c" "$ROUTE_WORK/table/$o" $j && echo "PASS  table check" || { echo "FAIL  table check"; exit 1; }
