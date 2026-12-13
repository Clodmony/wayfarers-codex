#!/usr/bin/env bash
# Map alignment tour with one game start per grace, for the underground and
# the DLC: there the game often stops taking the test warp after the first
# one, so a chained tour ends early. Each grace gets
# its own unattended run-test.sh TOUR=1 run (test save, save-folder listing
# before and after, desktop guard, as always); the tour line and the save
# check of every run are collected in one summary.
#
#   scripts/tour-each.sh underground     # TOUR_UNDERGROUND of run-test.sh
#   scripts/tour-each.sh dlc             # TOUR_DLC
#   scripts/tour-each.sh 120200 61454100 # these graces
#
# Output: $CODEX_SCRATCH/tour-each/<grace>/ (each run's files), the summary on
# stdout and in $CODEX_SCRATCH/tour-each/summary.txt.
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
. "$ROOT/scripts/slot.sh"
OUT=$S/tour-each
[[ $# -gt 0 ]] || { echo "usage: tour-each.sh underground|dlc|<grace>..." >&2; exit 2; }

maps=overworld
case $1 in
  underground | dlc)
    maps=$1
    graces=$(sed -n "s/^TOUR_${1^^}=\"\(.*\)\"$/\1/p" "$ROOT/scripts/run-test.sh")
    ;;
  *) graces="$*" ;;
esac
[[ -n $graces ]] || { echo "tour-each: no graces" >&2; exit 2; }

mkdir -p "$OUT"
summary=$OUT/summary.txt
: > "$summary"
failed=0
for g in $graces; do
  log=$OUT/$g.log
  # The map name only picks the defaults; TOUR_GRACES names the grace.
  TOUR=1 TOUR_MAPS=$maps TOUR_GRACES=$g "$ROOT/scripts/run-test.sh" > "$log" 2>&1 || true
  rm -rf "${OUT:?}/$g"
  cp -r "$S/run-test" "$OUT/$g"
  line=$(grep -E "^ +$g " "$log" | head -1 || true)
  saves=$(grep -E '^  (PASS|FAIL)  no save file other than' "$log" | head -1 | sed 's/^  //' || true)
  [[ $line == *" PASS "* && $saves == PASS* ]] || failed=1
  echo "${line:-  $g: no tour result (see $log)}" | tee -a "$summary"
  echo "      saves: ${saves:-no save check}" | tee -a "$summary"
done
echo "tour-each: $([[ $failed == 0 ]] && echo 'all passed' || echo 'FAILED')" | tee -a "$summary"
exit $failed
