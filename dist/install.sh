#!/usr/bin/env bash
# Wayfarer’s Codex installer for Linux (Steam + Proton + me3).
#
#   ./install.sh                 install or update, then check the setup
#   ./install.sh --uninstall     remove the mod, keep routes, markers, pairings
#   ./install.sh --dir <folder>  install somewhere else than the default
#                                ~/.local/share/wayfarers-codex
#   ./install.sh --steam-dir <folder>  Steam's folder, if it is not found
#   ./install.sh --steam         also set up starting from Steam's Play
#                                button (needed for controllers with Steam
#                                Input): downloads me3's Windows programs
#                                from me3's GitHub release (the version of
#                                your me3) into the install folder
#
# What it does:
#   - copies the mod (wayfarers_codex.dll, two me3 profiles, README,
#     licences) into the install folder and creates the data folder next to
#     the DLL (wayfarers_codex/: the map, routes, markers, settings);
#   - finds Elden Ring in your Steam library folders;
#   - checks that me3 (the mod loader) is installed;
#   - checks which Proton Steam uses for Elden Ring, as me3 needs one that
#     is installed;
#   - points the Seamless Co-op profile at the ersc.dll in your game folder,
#     if Seamless Co-op is installed there;
#   - on an update, keeps the mods you added to the two profiles
#     ([[packages]] and [[natives]] entries). If a profile holds something
#     else of yours, the old one is kept beside it (<name>.me3.before-update)
#     and you are told what to add again. A copy of those entries stays in
#     the data folder (wayfarers_codex/profile-mods), so they come back even
#     when a new zip was unpacked over the folder first.
# It only reads Steam's files and never changes them, nor the game folder,
# nor me3's settings. Running it again is safe: it updates the mod files and
# leaves your data alone.
set -u

SUPPORTED_VERSIONS="2.7.2.0 2.7.2.1"
# This release (the crates' version; scripts/check-versions.py checks it).
CODEX_VERSION=0.5.5
ME3_TESTED=0.13.0
# me3's release archive of ME3_TESTED (me3-linux-amd64.tar.gz), for --steam.
ME3_TESTED_SHA256=f31579deebf75b4702059694b664bdd8917c4773ab0c266715ca8f92e1e93fc1
APPID=1245620
PORT=47811
FILES="wayfarers_codex.dll wayfarers-codex.me3 wayfarers-codex-coop.me3 README.md MANUAL.md LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES.txt install.sh steam-launch.sh"
ME3_WIN=me3-win
DATA=wayfarers_codex
# The copies of the player's entries in the profiles, in the data folder.
RECORDS=profile-mods

SRC=$(cd "$(dirname "$0")" && pwd)
DEFAULT_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/wayfarers-codex"
DIR=$DEFAULT_DIR
STEAM_DIR=""
UNINSTALL=0
STEAM_LAUNCH=0
while [ $# -gt 0 ]; do
  case "$1" in
    --dir) DIR=${2:?--dir needs a folder}; shift 2 ;;
    --steam-dir) STEAM_DIR=${2:?--steam-dir needs a folder}; shift 2 ;;
    --uninstall) UNINSTALL=1; shift ;;
    --steam) STEAM_LAUNCH=1; shift ;;
    -h | --help) sed -n '2,/^set -u/p' "$0" | sed '$d;s/^# \{0,1\}//'; exit 0 ;;
    *) echo "install.sh: unknown option $1 (see --help)" >&2; exit 1 ;;
  esac
done
case "$DIR" in /*) ;; *) DIR="$(pwd)/$DIR" ;; esac
DIR=${DIR%/}
# Run in the folder it installs to (a zip unpacked there, --dir . and the
# like): nothing is copied, and the profiles are edited where they are.
SAME=0
[ "$SRC" -ef "$DIR" ] && SAME=1

problems=0
ok() { printf '  OK       %s\n' "$*"; }
note() { printf '  NOTE     %s\n' "$*"; }
missing() { printf '  MISSING  %s\n' "$*"; problems=$((problems + 1)); }
hint() { printf '           %s\n' "$@"; }

# --- uninstall ------------------------------------------------------------

if [ $UNINSTALL = 1 ]; then
  if [ ! -f "$DIR/wayfarers_codex.dll" ] && [ ! -f "$DIR/wayfarers-codex.me3" ]; then
    echo "Wayfarer’s Codex is not installed in $DIR (nothing removed)."
    exit 0
  fi
  for f in $FILES wayfarers_codex.log proton-log; do rm -f "$DIR/$f"; done
  rm -rf "${DIR:?}/$ME3_WIN" "${DIR:?}/proton-logs"
  # The maps, the walking paths, the dungeons' floor plans, the item list and
  # the icons are made from your game files and are rebuilt on the next start.
  for m in map map-underground map-dlc paths dungeons icons; do
    rm -rf "${DIR:?}/$DATA/$m" "${DIR:?}/$DATA/$m.partial"
  done
  rm -f "$DIR/$DATA/items.json" "$DIR/$DATA/items.json.partial"
  # So are the places and their map symbols.
  rm -f "$DIR/$DATA/places.json" "$DIR/$DATA/places.json.partial"
  rm -f "$DIR/$DATA/quests.json" "$DIR/$DATA/quests.json.partial"
  rm -f "$DIR/$DATA/details.json" "$DIR/$DATA/details.json.partial"
  rm -rf "${DIR:?}/$DATA/symbols" "${DIR:?}/$DATA/symbols.partial"
  # The copies of the mods added to the profiles go with the profiles.
  rm -rf "${DIR:?}/$DATA/$RECORDS"
  echo "Removed Wayfarer’s Codex from $DIR."
  echo "If you set Elden Ring's Launch Options in Steam to steam-launch.sh, clear them."
  if [ -d "$DIR/$DATA" ] && [ -n "$(ls -A "$DIR/$DATA" 2> /dev/null)" ]; then
    echo "Kept your routes, markers, settings and paired devices in"
    echo "  $DIR/$DATA"
    echo "Delete that folder too if you do not want them any more:"
    echo "  rm -r \"$DIR/$DATA\""
  else
    rmdir "$DIR/$DATA" 2> /dev/null
    rmdir "$DIR" 2> /dev/null
  fi
  exit 0
fi

echo "Wayfarer’s Codex installer"
echo

# --- the player's own entries in the profiles -----------------------------------

# Reads a profile and prints the entries in it that are the player's: every
# [[packages]] and [[natives]] table but ours (our DLL; in the co-op profile
# Seamless Co-op's too), with their sub-tables, as they are written. What it
# cannot safely carry over goes to the file $REPORT names, the paths of the
# carried entries to the one $KEPT names. COOP_PROFILE=1: the co-op profile.
player_entries() {  # <profile>
  awk '
    # The line without its comment; follows brackets over lines. Sets
    # "broken" for what it does not follow (strings over several lines).
    function scan(s,   i, n, c, q, out) {
      n = length(s); q = ""; out = ""
      for (i = 1; i <= n; i++) {
        c = substr(s, i, 1)
        if (q != "") {
          if (q == "\"" && c == "\\") { out = out c substr(s, i + 1, 1); i++; continue }
          if (c == q) q = ""
        } else if (c == "#") break
        else if (c == "\"" || c == "\047") {
          if (substr(s, i, 3) == c c c) { broken = 1; return out }
          q = c
        } else if (c == "[" || c == "{") depth++
        else if (c == "]" || c == "}") depth--
        out = out c
      }
      if (q != "" || depth < 0) broken = 1
      return out
    }
    # Takes the comment and blank lines since the last statement. Before
    # another statement ("more") all are part of the table; before the next
    # table ("table") and at the end ("end") those up to the first blank one
    # end the table above, and those after the last blank one head the next.
    function settle(before,   i, first, last, upto) {
      first = 0; last = 0; lead = ""
      for (i = 1; i <= np; i++) if (blank[i]) { if (!first) first = i; last = i }
      upto = np
      if (before == "table") upto = first ? first - 1 : 0
      spaced = (first > 0)
      if (before == "end" && first) upto = first - 1
      for (i = 1; i <= upto; i++) body[nb] = body[nb] pending[i] "\n"
      if (before == "table") for (i = last + 1; i <= np; i++) lead = lead pending[i] "\n"
      np = 0
    }
    function value(k, key,   i, v) {
      for (i = 1; i <= ns[k]; i++) {
        v = stmt[k, i]
        if (v !~ ("^[ \t]*[\"\047]?" key "[\"\047]?[ \t]*=")) continue
        sub(/^[^=]*=[ \t]*/, "", v)
        sub(/[ \t]+$/, "", v)
        if (v ~ /^".*"$/ || v ~ /^\047.*\047$/) v = substr(v, 2, length(v) - 2)
        gsub(/\\+/, "/", v)
        return v
      }
      return ""
    }
    function ours(path) {
      path = "/" tolower(path)
      if (path ~ /\/wayfarers_codex\.dll$/) return 1
      return ENVIRON["COOP_PROFILE"] == 1 && path ~ /\/seamlesscoop\/ersc\.dll$/
    }
    function report(text) {
      sub(/\n+$/, "", text)
      print text > ENVIRON["REPORT"]
    }
    function whole(k) { return head[k] "\n" body[k] }
    BEGIN { nb = 0; np = 0; depth = 0; broken = 0 }
    NR == 1 { sub(/^\357\273\277/, "") }
    {
      line = $0; sub(/\r$/, "", line)
      if (depth == 0 && line ~ /^[ \t]*(#.*)?$/) {
        pending[++np] = $0; blank[np] = (line !~ /#/)
        next
      }
      if (depth == 0 && line ~ /^[ \t]*\[/) {
        code = scan(line); sub(/[ \t]+$/, "", code); sub(/^[ \t]+/, "", code)
        settle("table")
        nb++; leads[nb] = lead; gap[nb] = spaced; head[nb] = $0; body[nb] = ""; ns[nb] = 0
        if (code ~ /^\[\[[ \t]*[A-Za-z0-9_.-]+[ \t]*\]\]$/) arr[nb] = 1
        else if (code ~ /^\[[ \t]*[A-Za-z0-9_.-]+[ \t]*\]$/) arr[nb] = 0
        else broken = 1
        gsub(/[][ \t]/, "", code); name[nb] = code
        next
      }
      settle("more")
      start = (depth == 0)
      code = scan(line)
      if (start) stmt[nb, ++ns[nb]] = code
      else stmt[nb, ns[nb]] = stmt[nb, ns[nb]] " " code
      body[nb] = body[nb] $0 "\n"
    }
    END {
      settle("end")
      for (i = 1; i <= ns[0]; i++) {
        if (stmt[0, i] ~ /^[ \t]*profileVersion[ \t]*=/) {
          if (stmt[0, i] !~ /=[ \t]*["\047]v1["\047][ \t]*$/) broken = 1
        } else other = other stmt[0, i] "\n"
      }
      if (broken || depth != 0) {
        report("(the file could not be read safely: copy your own [[packages]] and [[natives]] entries from it)")
        exit
      }
      if (other != "") report(other)
      for (k = 1; k <= nb; k = next_k) {
        # A table with the sub-tables under it ([natives.x] and the like).
        for (next_k = k + 1; next_k <= nb && index(name[next_k], name[k] ".") == 1; next_k++) continue
        all = whole(k)
        for (i = k + 1; i < next_k; i++) all = all whole(i)
        kind = arr[k] ? name[k] : ""
        if (kind == "supports") {
          if (next_k != k + 1 || ns[k] != 1 || stmt[k, 1] !~ /^[ \t]*game[ \t]*=[ \t]*["\047]eldenring["\047][ \t]*$/) report(all)
          continue
        }
        if (kind != "natives" && kind != "packages") { report(all); continue }
        path = value(k, "path")
        if (path == "") path = value(k, "source")
        if (kind == "natives" && ours(path)) {
          # Ours is written anew; changes to it are the player'\''s to redo.
          if (next_k != k + 1 || ns[k] != 1) report(all)
          continue
        }
        for (i = k; i < next_k; i++) printf "%s%s%s\n%s", (i == k || gap[i] ? "\n" : ""), leads[i], head[i], body[i]
        print (path == "" ? "[[" kind "]]" : path) > ENVIRON["KEPT"]
      }
    }
  ' "$1"
}

PROFILE_NOTICES=""
# Keeps a copy of a profile beside ours and remembers what to say about it.
keep_profile() {  # <old profile> <our profile's name> <what was not carried>
  local old=$1 name=$2 copy="$DIR/${1##*/}.before-update" n=1
  while [ -e "$copy" ] && ! cmp -s "$old" "$copy"; do
    n=$((n + 1))
    copy="$DIR/${old##*/}.before-update.$n"
  done
  cp -f "$old" "$copy" || { echo "install.sh: cannot write $copy; $old is unchanged" >&2; exit 1; }
  PROFILE_NOTICES="$PROFILE_NOTICES  NOTE     $name: not everything of yours in ${old##*/} was carried over.
           Your old profile is kept as $copy
           Add these again to $DIR/$name:
$(printf '%s\n' "$3" | sed 's/^/             /')
"
}

# The copy of the player's entries in the profile <name>: an unpacked zip
# replaces the profiles but never the data folder. The DLL keeps it on every
# start, install.exe as this script does (crates/codex-core/src/profile.rs).
record_of() {  # <name>
  printf '%s/%s/%s/%s.txt' "$DIR" "$DATA" "$RECORDS" "$1"
}

# Prints the entries to put back into the profile <file>, named <name>: the
# copy's, when the profile holds nothing of the player's and looks reset by
# an update (the copy is of another release, or the profile is not newer
# than the copy; a player's own edit makes it newer). Their paths go to the
# file $KEPT names.
restore_due() {  # <file> <name>
  local file=$1 rec ver coop=0 out
  rec=$(record_of "$2")
  case $2 in *-coop.me3) coop=1 ;; esac
  [ -f "$file" ] && [ -f "$rec" ] || return 0
  ver=$(sed -n 's/^# version //p' "$rec" | head -1)
  [ -n "$ver" ] || return 0
  [ "$ver" != "$CODEX_VERSION" ] || [ ! "$file" -nt "$rec" ] || return 0
  out="$DIR/$2.check"
  rm -f "$out.report"
  COOP_PROFILE=$coop REPORT="$out.report" KEPT=/dev/null player_entries "$file" > "$out" || return 1
  if [ -s "$out" ] || [ -s "$out.report" ]; then
    rm -f "$out" "$out.report"
    return 0
  fi
  COOP_PROFILE=$coop REPORT="$out.report" KEPT="$KEPT" player_entries "$rec" > "$out" || return 1
  [ -s "$out.report" ] || cat "$out"
  rm -f "$out" "$out.report"
}

# Keeps the copy in step with the profile <name> as now written: its
# entries, or no copy when it has none. One that cannot be read safely
# leaves the copy alone.
remember() {  # <name>
  local name=$1 rec coop=0 out="$DIR/$1.remember"
  rec=$(record_of "$name")
  case $name in *-coop.me3) coop=1 ;; esac
  rm -f "$out.report"
  COOP_PROFILE=$coop REPORT="$out.report" KEPT=/dev/null player_entries "$DIR/$name" > "$out" || { rm -f "$out"; return 0; }
  if grep -q 'could not be read safely' "$out.report" 2> /dev/null; then
    :
  elif [ -s "$out" ]; then
    {
      printf '# The mods you added to %s, as Wayfarer’s Codex last saw them.\n' "$name"
      printf '# If an update replaces the profile, they are put back from here.\n'
      printf '# Change the profile, not this file.\n'
      printf '# version %s\n' "$CODEX_VERSION"
      cat "$out"
    } > "$out.text"
    if ! cmp -s "$out.text" "$rec"; then
      mkdir -p "$DIR/$DATA/$RECORDS" && cp -f "$out.text" "$rec.new" && mv -f "$rec.new" "$rec" \
        || note "could not keep a copy of your entries in $name ($rec)."
    fi
  else
    rm -f "$rec"
  fi
  rm -f "$out" "$out.report" "$out.text"
}

# Puts the new profile $DIR/<name>.new in place, with the player's entries of
# the profile it replaces, or of the data folder's copy if an unpacked zip
# replaced it already.
install_profile() {  # <name>
  local name=$1 new="$DIR/$1.new" coop=0
  case $name in *-coop.me3) coop=1 ;; esac
  if [ $SAME = 0 ] && [ -f "$DIR/$name" ]; then
    rm -f "$new.report" "$new.kept"
    COOP_PROFILE=$coop REPORT="$new.report" KEPT="$new.kept" \
      player_entries "$DIR/$name" > "$new.add" && cat "$new.add" >> "$new" \
      || { echo "install.sh: cannot carry over $DIR/$name; it is unchanged" >&2; exit 1; }
    [ -s "$new.report" ] && keep_profile "$DIR/$name" "$name" "$(cat "$new.report")"
    if [ -s "$new.kept" ]; then
      ok "$name: kept your own entries: $(tr '\n' ' ' < "$new.kept" | sed 's/ $//')"
    fi
    rm -f "$new.add" "$new.report" "$new.kept"
  fi
  rm -f "$new.kept"
  KEPT="$new.kept" restore_due "$DIR/$name" "$name" > "$new.add" \
    || { echo "install.sh: cannot read $DIR/$name; it is unchanged" >&2; exit 1; }
  if [ -s "$new.add" ]; then
    cat "$new.add" >> "$new"
    ok "$name: put back your own entries, which the unpacked zip had replaced: $(tr '\n' ' ' < "$new.kept" | sed 's/ $//')"
  fi
  rm -f "$new.add" "$new.kept"
  mv -f "$new" "$DIR/$name" || { echo "install.sh: cannot write $DIR/$name" >&2; exit 1; }
  remember "$name"
}

# --- copy the mod -----------------------------------------------------------

for f in $FILES; do
  if [ ! -f "$SRC/$f" ]; then
    echo "install.sh: $f is missing next to install.sh; unpack the whole release zip and run it from there." >&2
    exit 1
  fi
done
mkdir -p "$DIR/$DATA" || { echo "install.sh: cannot create $DIR" >&2; exit 1; }
if [ $SAME = 0 ]; then
  for f in $FILES; do
    # The two profiles keep the player's entries: see install_profile.
    case $f in *.me3) continue ;; esac
    cp -f "$SRC/$f" "$DIR/$f.new" && mv -f "$DIR/$f.new" "$DIR/$f" \
      || { echo "install.sh: cannot write $DIR/$f" >&2; exit 1; }
  done
  chmod 755 "$DIR/install.sh" "$DIR/steam-launch.sh"
fi
echo "Installed to $DIR"
echo "  data folder (map, routes, markers, settings): $DIR/$DATA"
echo
echo "Checking your setup:"

# (Run from the install folder this is the folder's own profile, which
# keeps its entries; install_profile still puts back what a zip took out.)
cp -f "$SRC/wayfarers-codex.me3" "$DIR/wayfarers-codex.me3.new" \
  || { echo "install.sh: cannot write $DIR/wayfarers-codex.me3" >&2; exit 1; }
install_profile wayfarers-codex.me3

# --- Steam and the game -------------------------------------------------------

# Steam's own folder: the usual places, Flatpak and Snap included.
if [ -z "$STEAM_DIR" ]; then
  for d in "$HOME/.local/share/Steam" "$HOME/.steam/steam" "$HOME/.steam/root" \
    "$HOME/.var/app/com.valvesoftware.Steam/.local/share/Steam" "$HOME/snap/steam/common/.local/share/Steam"; do
    if [ -f "$d/steamapps/libraryfolders.vdf" ] || [ -d "$d/steamapps" ]; then
      STEAM_DIR=$(cd "$d" && pwd -P)
      break
    fi
  done
fi

# Library folders: Steam's own plus those in libraryfolders.vdf.
libraries() {
  [ -n "$STEAM_DIR" ] || return 0
  echo "$STEAM_DIR"
  local vdf="$STEAM_DIR/steamapps/libraryfolders.vdf"
  [ -f "$vdf" ] && sed -n 's/^[[:space:]]*"path"[[:space:]]*"\(.*\)"[[:space:]]*$/\1/p' "$vdf" | sed 's/\\\(.\)/\1/g'
}

GAME=""
if [ -z "$STEAM_DIR" ]; then
  missing "Steam was not found."
  hint "Install Steam and Elden Ring, or give Steam's folder: ./install.sh --steam-dir <folder>"
else
  while IFS= read -r lib; do
    acf="$lib/steamapps/appmanifest_$APPID.acf"
    [ -f "$acf" ] || continue
    installdir=$(sed -n 's/^[[:space:]]*"installdir"[[:space:]]*"\(.*\)"[[:space:]]*$/\1/p' "$acf" | head -1)
    cand="$lib/steamapps/common/${installdir:-ELDEN RING}"
    if [ -f "$cand/Game/eldenring.exe" ]; then
      GAME=$cand
      break
    fi
  done < <(libraries | awk '!seen[$0]++')
  if [ -n "$GAME" ]; then
    ok "Elden Ring: $GAME"
  else
    missing "Elden Ring was not found in your Steam library folders."
    hint "Install it with Steam (and start it once), then run ./install.sh again."
  fi
fi

# The game's version (eldenring.exe's version resource), if python3 is there.
if [ -n "$GAME" ] && command -v python3 > /dev/null; then
  version=$(python3 -I -c '
import struct, sys
data = open(sys.argv[1], "rb").read()
i = data.rfind(struct.pack("<I", 0xFEEF04BD))
if i >= 0:
    ms, ls = struct.unpack("<II", data[i + 16:i + 24])
    print(f"{ms >> 16}.{ms & 0xFFFF}.{ls >> 16}.{ls & 0xFFFF}")
' "$GAME/Game/eldenring.exe" 2> /dev/null)
  if [ -z "$version" ]; then
    note "The game's version could not be read; the map page will say if it is not supported."
  elif printf '%s\n' $SUPPORTED_VERSIONS | grep -qx "$version"; then
    ok "Game version $version (eldenring.exe) is supported."
  else
    missing "Game version $version (eldenring.exe) is not supported by this release (supported: $SUPPORTED_VERSIONS)."
    hint "The game still runs with the mod, but the map page shows \"unsupported game version\"" \
      "and no live position. Look for a Wayfarer’s Codex release for this game version."
  fi
fi

# --- me3 ------------------------------------------------------------------------

ME3=$(command -v me3 2> /dev/null || true)
[ -z "$ME3" ] && [ -x "$HOME/.local/bin/me3" ] && ME3="$HOME/.local/bin/me3"
if [ -z "$ME3" ]; then
  missing "me3 (the mod loader) is not installed."
  hint "Install it as its documentation describes: https://me3.help/" \
    "(Linux: the installer script there, or the release archive's install-user.sh)." \
    "Then run ./install.sh again."
else
  me3_version=$("$ME3" --version 2> /dev/null | grep -oE '[0-9]+\.[0-9]+(\.[0-9]+)?' | head -1)
  if [ -z "$me3_version" ]; then
    note "me3 found at $ME3, but it did not say its version."
  elif [ "$(printf '%s\n%s\n' "$ME3_TESTED" "$me3_version" | sort -V | head -1)" = "$ME3_TESTED" ]; then
    ok "me3 $me3_version: $ME3"
  else
    note "me3 $me3_version is older than the version this release was tested with ($ME3_TESTED); update it if the game does not start."
  fi
  case ":$PATH:" in
    *":$(dirname "$ME3"):"*) ;;
    *) note "me3 is not on your PATH; use the full path in the commands below: $ME3" ;;
  esac
fi

# --- Proton -----------------------------------------------------------------------

# The Proton chosen for Elden Ring in Steam (Properties > Compatibility),
# from Steam's config.vdf: CompatToolMapping > 1245620 > name. me3 starts the
# game with that Proton; with no choice it uses Proton 8.0.
proton_choice() {
  local vdf="$STEAM_DIR/config/config.vdf"
  [ -f "$vdf" ] || return 0
  awk -v app="\"$APPID\"" '
    { gsub(/^[ \t]+|[ \t]+$/, "") }
    $0 == "\"CompatToolMapping\"" { in_map = 1; depth = 0; next }
    in_map && $0 == "{" { depth++; next }
    in_map && $0 == "}" { depth--; if (depth == 0) exit; if (depth == 1) in_app = 0; next }
    in_map && depth == 1 && $0 == app { in_app = 1; next }
    in_app && depth == 2 && $1 == "\"name\"" { v = $0; sub(/^"name"[ \t]+/, "", v); gsub(/"/, "", v); print v; exit }
  ' "$vdf"
}
# Is the compatibility tool with this internal name installed?
tool_installed() {
  # Folder names have spaces: split words on new lines only.
  local IFS=$'\n'
  local name=$1 lib f
  for f in "$STEAM_DIR"/compatibilitytools.d/*/compatibilitytool.vdf /usr/share/steam/compatibilitytools.d/*/compatibilitytool.vdf; do
    [ -f "$f" ] && grep -q "\"$name\"" "$f" && return 0
  done
  local pattern
  case "$name" in
    proton_experimental) pattern="Proton - Experimental" ;;
    proton_hotfix) pattern="Proton Hotfix" ;;
    proton_[0-9]*) pattern="Proton ${name#proton_}.0*" ;;
    *) return 2 ;;
  esac
  while IFS= read -r lib; do
    for f in "$lib"/steamapps/common/$pattern/proton; do
      [ -f "$f" ] && return 0
    done
  done < <(libraries | awk '!seen[$0]++')
  return 1
}
if [ -n "$STEAM_DIR" ]; then
  tool=$(proton_choice)
  how="In Steam: Elden Ring > Properties > Compatibility > tick \"Force the use of a specific Steam Play compatibility tool\" and choose Proton Experimental (or another installed Proton). Close Steam once so it saves the choice, start it again, then run ./install.sh again."
  if [ -z "$tool" ]; then
    if tool_installed proton_8; then
      note "No Proton is chosen for Elden Ring in Steam; me3 will use Proton 8.0, which is installed."
    else
      missing "No Proton is chosen for Elden Ring in Steam, and Proton 8.0 (what me3 then uses) is not installed."
      hint "$how"
    fi
  else
    tool_installed "$tool"
    case $? in
      0) ok "Proton for Elden Ring: $tool (installed)" ;;
      1)
        missing "Steam is set to run Elden Ring with \"$tool\", which is not installed."
        hint "$how"
        ;;
      *) note "Steam runs Elden Ring with \"$tool\"; could not confirm it is installed." ;;
    esac
  fi
fi

# --- Seamless Co-op -------------------------------------------------------------

COOP="$DIR/wayfarers-codex-coop.me3"
ersc=""
[ -n "$GAME" ] && [ -f "$GAME/Game/SeamlessCoop/ersc.dll" ] && ersc="$GAME/Game/SeamlessCoop/ersc.dll"
# TOML basic string: backslashes and quotes escaped.
toml_str() { printf '"%s"' "$(printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g')"; }
if [ -n "$ersc" ]; then
  line="path = $(toml_str "$ersc")"
else
  line="path = 'SeamlessCoop/ersc.dll'"
fi
# Seamless Co-op's [[natives]] path, wherever it stands: an installed profile
# may hold the player's own entries too. (The line goes through the
# environment: awk -v would undo its backslashes.)
LINE=$line awk '
  /^[ \t]*\[/ { native = /^[ \t]*\[\[[ \t]*natives[ \t]*\]\]/ }
  native && !done && /^path = / && tolower($0) ~ /seamlesscoop[\/\\]+ersc\.dll/ { print ENVIRON["LINE"]; done = 1; next }
  { print }
' "$SRC/wayfarers-codex-coop.me3" > "$COOP.new" || { echo "install.sh: cannot write $COOP" >&2; exit 1; }
install_profile wayfarers-codex-coop.me3
if [ -n "$ersc" ]; then
  ok "Seamless Co-op found in the game folder; wayfarers-codex-coop.me3 loads it."
else
  note "Seamless Co-op is not in the game folder (Game/SeamlessCoop/ersc.dll). For co-op, install it" \
    && hint "there and run ./install.sh again, or put its SeamlessCoop folder into $DIR."
fi

# --- Steam's Play button (--steam) ------------------------------------------------

# me3's Windows programs (me3.exe, its launcher and mod host) beside the mod,
# for steam-launch.sh. Fetched from me3's own GitHub release only when asked;
# CODEX_ME3_ARCHIVE=<me3-linux-amd64.tar.gz> uses a downloaded archive instead.
if [ $STEAM_LAUNCH = 1 ]; then
  ver=${me3_version:-$ME3_TESTED}
  tmp="$DIR/.me3-download"
  rm -rf "${tmp:?}"
  mkdir -p "$tmp"
  archive=${CODEX_ME3_ARCHIVE:-}
  if [ -z "$archive" ]; then
    url="https://github.com/garyttierney/me3/releases/download/v$ver/me3-linux-amd64.tar.gz"
    echo "  ...      downloading me3 $ver's release from $url"
    archive="$tmp/me3-linux-amd64.tar.gz"
    if command -v curl > /dev/null; then
      curl -fsSL -o "$archive" "$url" || rm -f "$archive"
    elif command -v wget > /dev/null; then
      wget -q -O "$archive" "$url" || rm -f "$archive"
    fi
  fi
  if [ ! -s "$archive" ]; then
    missing "Could not get me3 $ver's release archive (no internet, or neither curl nor wget)."
    hint "Download me3-linux-amd64.tar.gz of me3 $ver from https://github.com/garyttierney/me3/releases" \
      "and run: CODEX_ME3_ARCHIVE=<that file> ./install.sh --steam"
  else
    sum=$(sha256sum "$archive" 2> /dev/null | cut -d' ' -f1)
    if [ "$ver" = "$ME3_TESTED" ] && [ "$sum" != "$ME3_TESTED_SHA256" ]; then
      missing "me3 $ver's archive does not match the checksum this release knows; not used."
    elif tar -xzf "$archive" -C "$tmp" 2> /dev/null && exe=$(find "$tmp" -path '*/win64/me3.exe' | head -1) && [ -n "$exe" ]; then
      [ "$ver" = "$ME3_TESTED" ] || note "me3 $ver is newer than the tested $ME3_TESTED; its archive's checksum is not known here."
      rm -rf "${DIR:?}/$ME3_WIN"
      mkdir -p "$DIR/$ME3_WIN"
      cp -f "$(dirname "$exe")"/* "$DIR/$ME3_WIN/"
      for l in LICENSE-MIT LICENSE-APACHE; do
        lf=$(find "$tmp" -maxdepth 2 -name "$l" | head -1)
        [ -n "$lf" ] && cp -f "$lf" "$DIR/$ME3_WIN/me3-$l"
      done
      ok "me3 $ver's Windows programs for Steam's Play button: $DIR/$ME3_WIN"
    else
      missing "me3 $ver's archive has no bin/win64/me3.exe; not used."
    fi
  fi
  rm -rf "${tmp:?}"
fi

# --- how to start ------------------------------------------------------------------

me3_cmd=me3
[ -n "$ME3" ] && case ":$PATH:" in *":$(dirname "$ME3"):"*) ;; *) me3_cmd=$ME3 ;; esac
echo
echo "Start Elden Ring with the mod (Steam must be running; play offline):"
echo "  $me3_cmd launch --auto-detect -p \"$DIR/wayfarers-codex.me3\""
echo "With Seamless Co-op:"
echo "  $me3_cmd launch --auto-detect -p \"$DIR/wayfarers-codex-coop.me3\""
echo "Then open http://localhost:$PORT in a browser. The first start builds the map"
echo "from your game files (a few seconds)."
echo
if [ -f "$DIR/$ME3_WIN/me3.exe" ]; then
  echo "Or start from Steam's Play button (controllers with Steam Input work this way):"
  echo "  Steam > Elden Ring > Properties > General > Launch Options:"
  echo "    \"$DIR/steam-launch.sh\" %command%"
  echo "  (clear the Launch Options to play without the mod)"
else
  echo "Playing with a controller? Run ./install.sh --steam once: it sets up starting"
  echo "from Steam's Play button, which Steam Input needs."
fi
echo
echo "Uninstall: \"$DIR/install.sh\" --uninstall --dir \"$DIR\""
echo "  (keeps your routes, markers and paired devices in $DIR/$DATA)"
echo
if [ -n "$PROFILE_NOTICES" ]; then
  echo "Your me3 profiles:"
  printf '%s\n' "$PROFILE_NOTICES"
fi
if [ $problems -gt 0 ]; then
  echo "Not ready yet: fix what is marked MISSING above and run ./install.sh again."
  exit 2
fi
echo "Ready."
exit 0
