# Sourced by the test scripts that start a headless browser through node
# (scripts/headless-browser.mjs): the backstop for their EXIT traps. Kills
# only processes started with exactly this run's --user-data-dir, never a
# browser by its name (the player may be using their own).
browser_sweep() {  # <profile dir>...
  local d re
  for d in "$@"; do
    re=$(printf '%s' "$d" | sed 's/[][\\.*^$+?(){}|]/\\&/g')
    pkill -KILL -f -- "(^| )--user-data-dir=$re( |\$)" || true
  done
}
