#!/usr/bin/env bash
# Watches the shared game lock and its slot locks for leaks, unattended.
#
#   scripts/lock-watch.sh            # runs until stopped; one line per event
#   ONCE=1 scripts/lock-watch.sh     # one look, then exit
#
# Every 30 s it reads, for $S/game.lock and each $S/game-slot-<n>.lock,
# which processes took the lock (the kernel records it in /proc/locks). While
# that process lives, the run is fine, however its helpers (Wine's
# wineserver and services detach from their parents) are spread. When it
# has exited but the lock is still held, processes that inherited the
# lock file keep everyone waiting: after the same state is seen twice in a
# row, every process that has that lock file open, except waiting flock /
# game-slot.sh processes, is stopped (TERM, then KILL after 10 s) and
# logged. Only processes that have one of these lock files open can be
# stopped, so the player's own game and programs are never touched.
#
# Also logs (never acts on) a lock held longer than LONG_MIN minutes
# (default 60) by a live run, counted from when the watcher first saw it.
set -u
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
LONG_MIN=${LONG_MIN:-60}
INTERVAL=${INTERVAL:-30}
say() { echo "$(date '+%F %T') $*"; }

is_lock_path() {
  case $1 in
    "$S/game.lock" | "$S"/game-slot-*.lock) return 0 ;;
  esac
  return 1
}

lock_files() {
  local f
  for f in "$S/game.lock" "$S"/game-slot-*.lock; do [[ -e $f ]] && echo "$f"; done
}

holders_of() {  # pids with the lock file $1 open
  local d f
  for d in /proc/[0-9]*; do
    for f in "$d"/fd/*; do
      [[ $(readlink "$f" 2> /dev/null) == "$1" ]] && { echo "${d#/proc/}"; break; }
    done
  done
}

takers_of() {  # pids that took the lock on $1 (several for a shared lock; none when free)
  local ino
  ino=$(stat -c %i "$1") || return
  awk -v ino="$ino" '$2 == "FLOCK" && $0 !~ /->/ { split($6, a, ":"); if (a[3] == ino) print $5 }' /proc/locks
}

dead_taker_of() {  # the first taker of $1 that is gone, if any
  local t
  for t in $(takers_of "$1"); do
    kill -0 "$t" 2> /dev/null || { echo "$t"; return; }
  done
}

live_taker_of() {  # the first taker of $1 that lives, if any
  local t
  for t in $(takers_of "$1"); do
    kill -0 "$t" 2> /dev/null && { echo "$t"; return; }
  done
}

is_waiter() {  # a flock or game-slot.sh process
  local args
  args=$({ tr '\0' ' ' < "/proc/$1/cmdline"; } 2> /dev/null) || return 1
  [[ $(cat "/proc/$1/comm" 2> /dev/null) == flock || $args == *game-slot.sh* ]]
}

stop_pid() {
  kill -TERM "$1" 2> /dev/null
  for _ in $(seq 1 20); do kill -0 "$1" 2> /dev/null || break; sleep 0.5; done
  if kill -0 "$1" 2> /dev/null; then
    kill -KILL "$1" 2> /dev/null
    say "STOP  pid $1 killed (did not end on TERM)"
  else
    say "STOP  pid $1 ended on TERM"
  fi
}

declare -A long_said=() seen_dead=() since=() since_t=()
say "watching $S/game.lock and its slot locks (every ${INTERVAL}s)"
while :; do
  while read -r f; do
    t=$(live_taker_of "$f")
    if [[ -n $t ]]; then
      [[ ${since_t[$f]:-} == "$t" ]] || { since_t[$f]=$t; since[$f]=$SECONDS; }
      age=$((SECONDS - since[$f]))
      if [[ $age -gt $((LONG_MIN * 60)) && ${long_said[$f]:-} != "$t" ]]; then
        long_said[$f]=$t
        say "LONG  $(basename "$f") held $((age / 60)) min by pid $t: $({ tr '\0' ' ' < "/proc/$t/cmdline"; } 2> /dev/null | cut -c1-200)"
      fi
    fi
    # A taker that is gone while its lock is still held: act on the second
    # look. (Runs started with flock -o leave no holder behind, so the only
    # holders that are not flock or game-slot.sh are leftovers.)
    d=$(dead_taker_of "$f")
    if [[ -z $d ]]; then
      unset "seen_dead[$f]"
      continue
    fi
    if [[ ${seen_dead[$f]:-} != "$d" ]]; then
      seen_dead[$f]=$d
      continue
    fi
    for p in $(holders_of "$f"); do
      [[ $p == "$$" ]] && continue
      is_waiter "$p" && continue
      desc=$(ps -o etime=,args= -p "$p" 2> /dev/null | cut -c1-200)
      [[ -n $desc ]] || continue
      say "LEAK  $(basename "$f"): taker pid $d is gone; pid $p still holds it: $desc"
      stop_pid "$p"
    done
    unset "seen_dead[$f]"
  done < <(lock_files)
  [[ ${ONCE:-0} == 1 ]] && break
  sleep "$INTERVAL"
done
