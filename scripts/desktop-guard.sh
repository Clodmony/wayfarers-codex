# Sourced by the scripts that run Wine or Proton in prefixes of their own.
# desktop_guard_start keeps the desktop untouched in two ways.
#
# No window: Wine's windows (wineboot's "updating the prefix", a message
# box) must never show on the desktop or take its focus. It starts a
# display of the script's own, gamescope's headless one, where nothing is
# seen, and points the script and everything it starts at it (DISPLAY set,
# WAYLAND_DISPLAY unset), so no Wine call needs anything of its own.
# CODEX_TEST_SHOW=1 leaves the desktop's display (windows show). A watcher
# (watch-wine-display.py) notes any Wine process of the run that has the
# desktop's DISPLAY or WAYLAND_DISPLAY, and desktop_guard_check fails on it.
#
# Wine's winemenubuilder copies a prefix's Start menu entries, icons and
# file types into the desktop's folders outside the prefix (me3's
# installer makes all three). The scripts turn it off with
# WINEDLLOVERRIDES containing $WINE_NO_MENUS, and check after each Wine
# step that nothing in those folders appeared or changed since the script
# started:
#   desktop_guard_start || exit 1 # once, before the first Wine step
#   desktop_guard_check <step>    # after each; on a find: prints the
#                                 # files or processes and returns 1 (the
#                                 # caller stops)
# A find can also be another program's doing; the run stops either way,
# for a person to look.

WINE_NO_MENUS="winemenubuilder.exe=d"
DESKTOP_GUARD_SCRIPTS=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)

desktop_guard_dirs() {
  local data=${XDG_DATA_HOME:-$HOME/.local/share} conf=${XDG_CONFIG_HOME:-$HOME/.config} desk
  desk=$(xdg-user-dir DESKTOP 2> /dev/null || true)
  printf '%s\n' "$data/applications" "$data/icons" "$data/mime" "$conf/menus" "$HOME/Desktop" ${desk:+"$desk"} | sort -u
}

# Starts the script's own display and switches the script over to it. The
# display lasts as long as the script (its only program waits for the
# script's process), however the script ends.
headless_start() {  # <folder>
  command -v gamescope > /dev/null \
    || { echo "desktop-guard: gamescope is not installed (or set CODEX_TEST_SHOW=1 to show Wine's windows)" >&2; return 1; }
  local f=$1/.headless.$$ i
  rm -f "$f"
  env -u WAYLAND_DISPLAY gamescope --backend headless -W 640 -H 480 -- \
    bash -c 'echo "$DISPLAY" > "$1.partial" && mv "$1.partial" "$1"; exec tail --pid="$2" -f /dev/null' _ "$f" "$$" \
    > "$f.log" 2>&1 < /dev/null &
  for i in $(seq 1 300); do
    [[ -s $f ]] && break
    kill -0 $! 2> /dev/null || break
    sleep 0.1
  done
  [[ -s $f ]] || { echo "desktop-guard: the headless display did not start (see $f.log)" >&2; return 1; }
  export DISPLAY
  DISPLAY=$(cat "$f")
  unset WAYLAND_DISPLAY
  rm -f "$f" "$f.log"
}

desktop_guard_start() {
  local dir=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
  mkdir -p "$dir"
  DESKTOP_GUARD_MARK=$dir/.desktop-guard.$$
  : > "$DESKTOP_GUARD_MARK"
  DESKTOP_GUARD_WINDOWS=""
  [[ ${CODEX_TEST_SHOW:-0} == 1 ]] && return 0
  # The desktop's display, and the mark every program of this run inherits.
  # A script started by another one keeps the outer script's.
  export CODEX_DESKTOP_DISPLAY=${CODEX_DESKTOP_DISPLAY-${DISPLAY:-}}
  export CODEX_DESKTOP_WAYLAND=${CODEX_DESKTOP_WAYLAND-${WAYLAND_DISPLAY:-}}
  export CODEX_WINE_RUN=${CODEX_WINE_RUN:-$$.$RANDOM}
  headless_start "$dir" || return 1
  DESKTOP_GUARD_WINDOWS=$dir/.desktop-windows.$$
  : > "$DESKTOP_GUARD_WINDOWS"
  python3 -I "$DESKTOP_GUARD_SCRIPTS/watch-wine-display.py" "$DESKTOP_GUARD_WINDOWS" "$$" < /dev/null > /dev/null 2>&1 &
  DESKTOP_GUARD_WATCHER=$!
}

desktop_guard_check() {  # <step>
  local d found
  if [[ -n ${DESKTOP_GUARD_WINDOWS:-} ]]; then
    # One look now, besides what the watcher saw meanwhile.
    python3 -I "$DESKTOP_GUARD_SCRIPTS/watch-wine-display.py" "$DESKTOP_GUARD_WINDOWS" once
    if [[ -s $DESKTOP_GUARD_WINDOWS ]] || ! kill -0 "$DESKTOP_GUARD_WATCHER" 2> /dev/null; then
      {
        echo "desktop-guard: STOP after $1: Wine on the desktop's display (or its watcher is gone):"
        sort -u "$DESKTOP_GUARD_WINDOWS" | head -20 | sed 's/^/  /'
      } >&2
      return 1
    fi
  fi
  found=$(desktop_guard_dirs | while IFS= read -r d; do
    # icon-theme.cache is the desktop's own index, refreshed by itself
    # whenever it likes; a new icon itself is still caught.
    [[ -d $d ]] && find "$d" -newer "$DESKTOP_GUARD_MARK" \( -type f -o -type l \) ! -name icon-theme.cache -print 2> /dev/null
  done | head -20)
  [[ -z $found ]] && return 0
  {
    echo "desktop-guard: STOP after $1: files outside the Wine prefix appeared or changed:"
    printf '%s\n' "$found" | sed 's/^/  /'
  } >&2
  return 1
}

desktop_guard_end() {
  [[ -n ${DESKTOP_GUARD_WINDOWS:-} ]] && { kill "$DESKTOP_GUARD_WATCHER" 2> /dev/null; rm -f "$DESKTOP_GUARD_WINDOWS"; }
  DESKTOP_GUARD_WINDOWS=""
  rm -f "$DESKTOP_GUARD_MARK"
}
