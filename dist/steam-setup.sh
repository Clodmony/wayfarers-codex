#!/usr/bin/env bash
# Wayfarer’s Codex: set up starting from Steam's Play button on Linux.
#
#   bash steam-setup.sh                 in your mod folder (the one with
#                                       steam-launch.sh and the .dll)
#   bash steam-setup.sh --dir <folder>  another mod folder
#
# Steam Input (it turns a PlayStation or other controller into one the game
# understands) only works when Steam itself starts the game. This downloads
# me3's Windows programs (me3.exe, its launcher and mod host) from me3's own
# GitHub release, the version of your me3, into <folder>/me3-win, and prints
# the line to paste into Steam: Elden Ring > Properties > General > Launch
# Options. steam-launch.sh (beside this script) then swaps the game's
# program for me3's, which starts the game with the mod.
# The archive of the tested me3 version is checked against its checksum.
# Nothing else is changed: not Steam, not the game folder, not me3, not your
# data. Running it again is safe. To go back, clear the Launch Options.
#
# CODEX_ME3_ARCHIVE=<me3-linux-amd64.tar.gz> uses an archive you downloaded
# instead of the download.
set -u

# me3's release this one was tested with, and the checksum of its archive
# (me3-linux-amd64.tar.gz).
ME3_TESTED=0.14.0
ME3_TESTED_SHA256=0284fe3e7b223f3f8d7cfbd6011915f3916375e94f417dc266613a10adcfba17
ME3_WIN=me3-win

DIR=$(cd "$(dirname "$0")" && pwd)
while [ $# -gt 0 ]; do
  case "$1" in
    --dir) DIR=${2:?--dir needs a folder}; shift 2 ;;
    -h | --help) sed -n '2,/^set -u/p' "$0" | sed '$d;s/^# \{0,1\}//'; exit 0 ;;
    *) echo "steam-setup.sh: unknown option $1 (see --help)" >&2; exit 1 ;;
  esac
done
case "$DIR" in /*) ;; *) DIR="$(pwd)/$DIR" ;; esac
DIR=${DIR%/}
if [ ! -f "$DIR/steam-launch.sh" ]; then
  echo "steam-setup.sh: $DIR has no steam-launch.sh. Put steam-launch.sh of the same version into your mod folder," >&2
  echo "  or name that folder: bash steam-setup.sh --dir <folder>" >&2
  exit 1
fi

problems=0
ok() { printf '  OK       %s\n' "$*"; }
note() { printf '  NOTE     %s\n' "$*"; }
missing() { printf '  MISSING  %s\n' "$*"; problems=$((problems + 1)); }
hint() { printf '           %s\n' "$@"; }

echo "Wayfarer’s Codex: Steam's Play button"
echo

# The version of your me3, so that the Windows programs match it.
ME3=$(command -v me3 2> /dev/null || true)
[ -z "$ME3" ] && [ -x "$HOME/.local/bin/me3" ] && ME3="$HOME/.local/bin/me3"
me3_version=""
if [ -z "$ME3" ]; then
  note "me3 was not found; using me3 $ME3_TESTED's Windows programs. Install me3 as described at https://me3.help/"
else
  me3_version=$("$ME3" --version 2> /dev/null | grep -oE '[0-9]+\.[0-9]+(\.[0-9]+)?' | head -1)
  [ -n "$me3_version" ] || note "me3 found at $ME3, but it did not say its version; using $ME3_TESTED."
fi
ver=${me3_version:-$ME3_TESTED}

tmp="$DIR/.me3-download"
rm -rf "${tmp:?}"
mkdir -p "$tmp" || { echo "steam-setup.sh: cannot write to $DIR" >&2; exit 1; }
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
    "and run: CODEX_ME3_ARCHIVE=<that file> bash steam-setup.sh"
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

if [ $problems -gt 0 ]; then
  echo
  echo "Not ready yet: fix what is marked MISSING above and run it again."
  exit 2
fi
chmod 755 "$DIR/steam-launch.sh" 2> /dev/null
echo
echo "Now, in Steam: Elden Ring > Properties > General > Launch Options:"
echo "  \"$DIR/steam-launch.sh\" %command%"
echo "(clear the Launch Options to play without the mod)"
exit 0
