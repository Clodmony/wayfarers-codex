#!/usr/bin/env bash
# run.sh <old commit> [commit] : all four checks side by side; the summary of each at the end, exit 1 if one fails.
. "$(dirname "$0")/env.sh"; c=${2:-HEAD}; L=$ROUTE_WORK/run-$(date +%m%d-%H%M%S); mkdir -p "$L"; declare -A P
"$R/shut.sh" "$c" > "$L/shut" 2>&1 & P[shut]=$!; "$R/states.sh" "$c" > "$L/states" 2>&1 & P[states]=$!
"$R/reach.sh" "$1" "$c" > "$L/reach" 2>&1 & P[reach]=$!; "$R/table.sh" "$1" "$c" > "$L/table" 2>&1 & P[table]=$!
n=0; s=0; for k in shut states reach table; do wait "${P[$k]}"; x=$?; [[ $x == 0 || $x == 3 ]] || n=$((n + 1)); [[ $x == 3 ]] && s=$((s + 1)); echo "-- $k"; tail -n 25 "$L/$k"; done
echo "route checks: $n of 4 failed, $s SKIPPED"; [[ $n == 0 ]]
