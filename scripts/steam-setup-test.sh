#!/usr/bin/env bash
# Tests dist/steam-setup.sh (Steam's Play button on Linux) and steam-launch.sh
# unattended, with made-up me3 archives and a made-up home: no game, no
# Steam, no network. The real me3 archive (if $S/dl/me3-linux-0.14.0/me3-linux-amd64.tar.gz is
# there) is tried too, for its checksum.
#
#   scripts/steam-setup-test.sh
#
# Each case gets its own folder under $S/steam-setup-test/<case>/. Prints one
# PASS/FAIL line per check; exit 1 if any failed.
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
. "$ROOT/scripts/slot.sh"
T=$S/steam-setup-test
rm -rf "$T"
mkdir -p "$T"
failed=0
pass() {  # <condition 1/0> <text>
  if [[ $1 == 1 ]]; then echo "PASS  $2"; else echo "FAIL  $2"; failed=1; fi
}
has() { grep -qF -- "$2" "$1"; }

# A made-up me3 release archive: bin/win64 with three programs, two licences.
fake_archive() {  # <file> [no-exe]
  local d=$T/archive.$$
  rm -rf "$d"; mkdir -p "$d/me3/bin/win64"
  if [[ ${2:-} != no-exe ]]; then
    printf 'fake me3.exe' > "$d/me3/bin/win64/me3.exe"
    printf 'fake launcher' > "$d/me3/bin/win64/me3-launcher.exe"
    printf 'fake host' > "$d/me3/bin/win64/me3_mod_host.dll"
  fi
  echo mit > "$d/me3/LICENSE-MIT"; echo apache > "$d/me3/LICENSE-APACHE"
  tar -czf "$1" -C "$d" me3
  rm -rf "$d"
}
# A mod folder as an install of 0.5.7 leaves it, and one as an unzip does.
mod_folder() {  # <dir> [old]
  mkdir -p "$1/wayfarers_codex/routes"
  cp "$ROOT/dist/steam-launch.sh" "$ROOT/dist/wayfarers-codex.me3" "$ROOT/dist/wayfarers-codex-coop.me3" "$1/"
  echo dll > "$1/wayfarers_codex.dll"
  echo '{"keep": true}' > "$1/wayfarers_codex/markers.json"
  echo route > "$1/wayfarers_codex/routes/mine.json"
  [[ ${2:-} == old ]] && { echo '#!/bin/sh' > "$1/install.sh"; mkdir -p "$1/proton-logs"; }
  return 0
}
tree_sum() { (cd "$1" && find . -type f ! -path './me3-win/*' -exec sha256sum {} + | sort | sha256sum); }
# A fake home with a fake me3 that says its version.
fake_home() {  # <case> <me3 version | none>
  local h=$T/$1/home
  mkdir -p "$h/.local/bin" "$T/$1/bin"
  if [[ $2 != none ]]; then
    printf '#!/bin/sh\necho "me3 %s"\n' "$2" > "$h/.local/bin/me3"
    chmod 755 "$h/.local/bin/me3"
  fi
}
# Runs steam-setup.sh in a case's fake home; output in $T/<case>/out.N, status in $rc.
run() {  # <case> [args...]
  local c=$1; shift
  local n=1
  while [[ -e $T/$c/out.$n ]]; do n=$((n + 1)); done
  out=$T/$c/out.$n
  env -i HOME="$T/$c/home" PATH="${RUN_PATH:-$T/$c/bin:/usr/bin:/bin}" LANG=C.UTF-8 \
    ${ARCHIVE:+CODEX_ME3_ARCHIVE="$ARCHIVE"} bash "$ROOT/dist/steam-setup.sh" "$@" > "$out" 2>&1
  rc=$?
}

# 1. An older install folder (install.sh, data, routes): the setup puts me3's
#    Windows programs in, prints the Launch Options line, and changes nothing else.
fake_home old 0.99.1
D=$T/old/mod; mod_folder "$D" old
ARCHIVE=$T/old/me3.tar.gz; fake_archive "$ARCHIVE"
before=$(tree_sum "$D")
run old --dir "$D"
pass "$([[ $rc == 0 && -f $D/me3-win/me3.exe && -f $D/me3-win/me3-launcher.exe && -f $D/me3-win/me3_mod_host.dll \
  && -f $D/me3-win/me3-LICENSE-MIT && -f $D/me3-win/me3-LICENSE-APACHE ]] && has "$T/old/out.1" "OK       me3 0.99.1's Windows programs" && echo 1)" \
  "setup in an older install folder: me3's Windows programs installed (exit $rc)"
pass "$(has "$T/old/out.1" "\"$D/steam-launch.sh\" %command%" && echo 1)" "the Launch Options line is printed"
pass "$(has "$T/old/out.1" "newer than the tested" && echo 1)" "a me3 newer than the tested one is said"
pass "$([[ $(tree_sum "$D") == "$before" && ! -e $D/.me3-download ]] && echo 1)" "nothing else in the folder changed (profiles, data, routes, install.sh); no download folder left"
swapped=$("$D/steam-launch.sh" printf '%s\n' /steam/reaper SteamLaunch AppId=1245620 -- proton waitforexitandrun "/g/ELDEN RING/Game/start_protected_game.exe")
pass "$(printf '%s\n' "$swapped" | grep -qx "$D/me3-win/me3.exe" && printf '%s\n' "$swapped" | grep -qx 'Z:\\g\\ELDEN RING\\Game\\eldenring.exe' \
  && printf '%s\n' "$swapped" | grep -qxF "Z:${D//\//\\}\\wayfarers-codex.me3" && ! printf '%s\n' "$swapped" | grep -q start_protected_game && echo 1)" \
  "steam-launch.sh: Steam's game program swapped for me3.exe with the profile"
run old --dir "$D"
pass "$([[ $rc == 0 && $(tree_sum "$D") == "$before" ]] && echo 1)" "run again: same result, nothing else changed"

# 2. In its own folder, the default (no --dir), and a relative one.
fake_home here 0.99.1
D=$T/here/mod; mod_folder "$D"; cp "$ROOT/dist/steam-setup.sh" "$D/"
ARCHIVE=$T/here/me3.tar.gz; fake_archive "$ARCHIVE"
out=$T/here/out.1
env -i HOME="$T/here/home" PATH="$T/here/bin:/usr/bin:/bin" CODEX_ME3_ARCHIVE="$ARCHIVE" bash "$D/steam-setup.sh" > "$out" 2>&1; rc=$?
pass "$([[ $rc == 0 && -f $D/me3-win/me3.exe ]] && has "$out" "\"$D/steam-launch.sh\" %command%" && echo 1)" "no --dir: the folder the script is in ($rc)"
rm -rf "$D/me3-win"
(cd "$D/.." && env -i HOME="$T/here/home" PATH="$T/here/bin:/usr/bin:/bin" CODEX_ME3_ARCHIVE="$ARCHIVE" bash "$D/steam-setup.sh" --dir mod > "$T/here/out.2" 2>&1)
pass "$([[ -f $D/me3-win/me3.exe ]] && has "$T/here/out.2" "\"$D/steam-launch.sh\" %command%" && echo 1)" "--dir with a relative folder"

# 3. The tested me3 version: the archive's checksum is checked.
fake_home tested 0.14.0
D=$T/tested/mod; mod_folder "$D"
ARCHIVE=$T/tested/me3.tar.gz; fake_archive "$ARCHIVE"
echo old > "$D/me3-win-before"; mkdir -p "$D/me3-win"; echo kept > "$D/me3-win/me3.exe"
run tested --dir "$D"
pass "$([[ $rc == 2 && $(cat "$D/me3-win/me3.exe") == kept ]] && has "$T/tested/out.1" "does not match the checksum" && ! has "$T/tested/out.1" "%command%" && echo 1)" \
  "an archive with the wrong checksum is refused, the installed programs stay (exit $rc)"
printf 'not an archive' | gzip > "$T/tested/bad.tar.gz"
ARCHIVE=$T/tested/bad.tar.gz
run tested --dir "$D"
pass "$([[ $rc == 2 && $(cat "$D/me3-win/me3.exe") == kept ]] && echo 1)" "a file that is no archive is refused too (exit $rc)"
REAL=$S/dl/me3-linux-0.14.0/me3-linux-amd64.tar.gz
[[ -f $REAL ]] || REAL=$HOME/dev-scratch/wayfarers-codex/dl/me3-linux-0.14.0/me3-linux-amd64.tar.gz
if [[ -f $REAL ]]; then
  ARCHIVE=$REAL
  run tested --dir "$D"
  pass "$([[ $rc == 0 && -f $D/me3-win/me3.exe && -f $D/me3-win/me3-launcher.exe && -f $D/me3-win/me3_mod_host.dll ]] \
    && has "$T/tested/out.$(ls "$T"/tested/out.* | wc -l)" "OK       me3 0.14.0's Windows programs" && echo 1)" "me3's real 0.14.0 archive passes its checksum (exit $rc)"
else
  echo "SKIP  me3's real 0.14.0 archive: not found at $REAL"
fi

# 4. An archive of another version without its Windows programs.
fake_home noexe 0.99.1
D=$T/noexe/mod; mod_folder "$D"
ARCHIVE=$T/noexe/me3.tar.gz; fake_archive "$ARCHIVE" no-exe
run noexe --dir "$D"
pass "$([[ $rc == 2 && ! -e $D/me3-win ]] && has "$T/noexe/out.1" "has no bin/win64/me3.exe" && echo 1)" "an archive without bin/win64/me3.exe: refused (exit $rc)"

# 5. No me3 on the PC: the tested version's archive is wanted.
fake_home nome3 none
D=$T/nome3/mod; mod_folder "$D"
ARCHIVE=$T/nome3/me3.tar.gz; fake_archive "$ARCHIVE"
run nome3 --dir "$D"
pass "$([[ $rc == 2 ]] && has "$T/nome3/out.1" "me3 was not found" && has "$T/nome3/out.1" "does not match the checksum" && echo 1)" "no me3: the tested version is used, its checksum checked (exit $rc)"

# 6. No curl, no wget, no archive given: says what to do, changes nothing.
fake_home offline 0.99.1
D=$T/offline/mod; mod_folder "$D"
for t in bash sh dirname grep head cut find sed sha256sum tar gzip rm mkdir cp chmod cat tr sort; do ln -sf "$(command -v $t)" "$T/offline/bin/$t"; done
before=$(tree_sum "$D")
ARCHIVE="" RUN_PATH=$T/offline/bin run offline --dir "$D"
pass "$([[ $rc == 2 && $(tree_sum "$D") == "$before" && ! -e $D/me3-win ]] && has "$T/offline/out.1" "CODEX_ME3_ARCHIVE=<that file>" && echo 1)" "no download tool: told what to do, nothing changed (exit $rc)"

# 7. A folder without steam-launch.sh.
fake_home nolaunch 0.99.1
mkdir -p "$T/nolaunch/mod"
ARCHIVE=$T/old/me3.tar.gz
run nolaunch --dir "$T/nolaunch/mod"
pass "$([[ $rc == 1 && ! -e $T/nolaunch/mod/me3-win ]] && has "$T/nolaunch/out.1" "has no steam-launch.sh" && echo 1)" "a folder without steam-launch.sh: refused (exit $rc)"

# 8. Without the Windows programs the game starts without the mod.
swapped=$(CODEX_ME3_EXE=/nonexistent "$ROOT/dist/steam-launch.sh" printf '%s\n' /g/start_protected_game.exe 2> "$T/nolaunch/err")
pass "$(printf '%s\n' "$swapped" | grep -qx /g/start_protected_game.exe && has "$T/nolaunch/err" "starting the game without the mod" && echo 1)" \
  "steam-launch.sh without me3.exe: the game starts without the mod, and says so"

echo "outputs: $T/<case>/out.N"
exit $failed
