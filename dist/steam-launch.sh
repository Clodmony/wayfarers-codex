#!/bin/sh
# Wayfarer’s Codex: start Elden Ring with the mod from Steam's Play button,
# so that Steam Input (controllers), the overlay and Proton work as for any
# game. Set up by `./install.sh --steam`, which also prints this line:
#   Steam > Elden Ring > Properties > General > Launch Options:
#     "/path/to/steam-launch.sh" %command%
# Steam then starts the game as it always does, and this script only swaps
# the game's program at the end of Steam's command for me3's Windows program
# (me3-win/me3.exe beside it), which starts the game with the mod. Without
# me3-win/me3.exe the game starts without the mod.
here=$(cd "$(dirname "$0")" && pwd)
ME3_EXE=${CODEX_ME3_EXE:-$here/me3-win/me3.exe}
PROFILE=${CODEX_PROFILE:-$here/wayfarers-codex.me3}
winpath() { printf 'Z:%s' "$(printf '%s' "$1" | tr / '\\')"; }
# Diagnosis: with a file "proton-log" beside this script, Proton writes its
# log (steam-1245620.log) into the folder "proton-logs" here.
if [ -f "$here/proton-log" ]; then
  mkdir -p "$here/proton-logs"
  export PROTON_LOG=1 PROTON_LOG_DIR="$here/proton-logs"
fi
found=
for a do
  shift
  case $a in
    */start_protected_game.exe | */eldenring.exe)
      if [ -z "$found" ] && [ -f "$ME3_EXE" ]; then
        found=1
        set -- "$@" "$ME3_EXE" launch -g eldenring \
          -e "$(winpath "$(dirname "$a")/eldenring.exe")" -p "$(winpath "$PROFILE")"
        continue
      fi ;;
  esac
  set -- "$@" "$a"
done
[ -n "$found" ] || echo "steam-launch.sh: me3-win/me3.exe or the game program not found; starting the game without the mod" >&2
exec "$@"
