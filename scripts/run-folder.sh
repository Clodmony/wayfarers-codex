# Sourced by run-test.sh: which folder a test run may clean.
#
# A run starts with a clean data folder: it deletes the routes, markers,
# settings and paired devices in RUN, with some options the logbook and the
# built lists too. RUN can be given from outside, so before the first of
# that, own_run_folder looks where it really leads. It must be
#   - inside the scratch folder, links followed;
#   - not the mod's install for Steam's Play button, nor in or around it,
#     wherever the scratch folder is;
#   - made by a test script: one given from outside must be new, empty or
#     carry the mark RUN_MARK (a script that unpacks a folder for a run puts
#     it there);
# and its data folder must not be a link to another one.
RUN_MARK=.codex-test-run

own_run_folder() {  # <run folder> <scratch folder> <1: given from outside>; says why not
  local run scratch data install part
  run=$(realpath -m -- "$1") && scratch=$(realpath -m -- "$2") || { echo "cannot tell where $1 leads"; return 1; }
  for part in "${XDG_DATA_HOME:-$HOME/.local/share}" "$HOME/.local/share"; do
    install=$(realpath -m -- "$part/wayfarers-codex")
    if [[ $run/ == "$install"/* || $install/ == "$run"/* ]]; then
      echo "$1 is the player's own install ($install)"
      return 1
    fi
  done
  if [[ $run != "$scratch"/?* ]]; then
    echo "$1 leads to $run, outside the scratch folder $scratch"
    return 1
  fi
  data=$(realpath -m -- "$run/wayfarers_codex")
  if [[ $data != "$run/wayfarers_codex" ]]; then
    echo "the data folder in $1 is a link to $data"
    return 1
  fi
  if [[ $3 == 1 && ! -e $run/$RUN_MARK && -n $(ls -A -- "$run" 2> /dev/null) ]]; then
    echo "$1 was not made by a test script (it has no $RUN_MARK)"
    return 1
  fi
}
