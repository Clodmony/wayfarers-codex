# Sourced by the scripts that run Wine or Proton in prefixes of their own.
#
# Wine's winemenubuilder copies a prefix's Start menu entries, icons and
# file types into the desktop's folders outside the prefix (me3's
# installer makes all three). The scripts turn it off with
# WINEDLLOVERRIDES containing $WINE_NO_MENUS, and check after each Wine
# step that nothing in those folders appeared or changed since the script
# started:
#   desktop_guard_start           # once, before the first Wine step
#   desktop_guard_check <step>    # after each; on a find: prints the
#                                 # files and returns 1 (the caller stops)
# A find can also be another program's doing; the run stops either way,
# for a person to look.

WINE_NO_MENUS="winemenubuilder.exe=d"

desktop_guard_dirs() {
  local data=${XDG_DATA_HOME:-$HOME/.local/share} conf=${XDG_CONFIG_HOME:-$HOME/.config} desk
  desk=$(xdg-user-dir DESKTOP 2> /dev/null || true)
  printf '%s\n' "$data/applications" "$data/icons" "$data/mime" "$conf/menus" "$HOME/Desktop" ${desk:+"$desk"} | sort -u
}

desktop_guard_start() {
  local dir=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
  mkdir -p "$dir"
  DESKTOP_GUARD_MARK=$dir/.desktop-guard.$$
  : > "$DESKTOP_GUARD_MARK"
}

desktop_guard_check() {  # <step>
  local d found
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
  rm -f "$DESKTOP_GUARD_MARK"
}
