#!/usr/bin/env bash
# Tests install.exe unattended under Wine against made-up Steam layouts, no
# game needed.
#
#   scripts/install-test-windows.sh [release.zip]   # default: the newest
#                                   # Windows zip in ~/dev-scratch/wayfarers-codex/dist
#
# Each case gets a Wine prefix of its own under $S/install-test-windows/
# <case>/ (never ~/.wine, never a Proton prefix) with a Windows user name of
# its own, a fake Steam (registry SteamPath and its folder under
# C:\Program Files (x86)\Steam), a second library on drive D:, a fake game
# (an eldenring.exe holding only a version resource), and, where the case
# wants it, me3 installed by its official installer (me3_installer.exe /S,
# downloaded once into $S/dl). The real Steam, game, me3 and home folder are
# never used. Prints one PASS/FAIL line per check; exit 1 if any failed.
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# Wine's windows (wineboot's "updating the prefix", a message box) must
# never show on the desktop or take its focus: the whole test runs on a
# display of its own, gamescope's headless one, where nothing is seen.
# CODEX_TEST_SHOW=1 runs it on the desktop instead.
if [[ -z ${CODEX_HEADLESS:-} && ${CODEX_TEST_SHOW:-0} != 1 ]]; then
  command -v gamescope > /dev/null || { echo "install-test-windows: gamescope is not installed (or set CODEX_TEST_SHOW=1)"; exit 1; }
  rcdir=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}; mkdir -p "$rcdir"; rc=$(mktemp "$rcdir/itw-rc.XXXXXX")
  env -u WAYLAND_DISPLAY CODEX_HEADLESS=1 CODEX_HEADLESS_RC="$rc" \
    gamescope --backend headless -W 640 -H 480 -- bash "$0" "$@"
  code=$(cat "$rc" 2> /dev/null); rm -f "$rc"
  exit "${code:-1}"
fi
[[ -n ${CODEX_HEADLESS_RC:-} ]] && trap 'echo $? > "$CODEX_HEADLESS_RC"' EXIT
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
. "$ROOT/scripts/slot.sh"
T=$S/install-test-windows
ZIP=${1:-$(ls -t "$S"/dist/wayfarers-codex-*-windows.zip 2> /dev/null | head -1)}
[[ -f $ZIP ]] || { echo "install-test-windows: no Windows release zip (run scripts/package.sh)"; exit 1; }
command -v wine > /dev/null || { echo "install-test-windows: wine is not installed"; exit 1; }
ME3_VERSION=0.13.0
ME3_SETUP=$S/dl/me3-windows-$ME3_VERSION/me3_installer.exe
if [[ ! -f $ME3_SETUP ]]; then
  mkdir -p "$(dirname "$ME3_SETUP")"
  curl -sSfL -o "$ME3_SETUP" "https://github.com/garyttierney/me3/releases/download/v$ME3_VERSION/me3_installer.exe" \
    || { echo "install-test-windows: could not download me3_installer.exe"; exit 1; }
fi

for p in "$T"/*/pfx; do [[ -d $p ]] && WINEPREFIX=$p wineserver -k 2> /dev/null; done
rm -rf "$T"
mkdir -p "$T"
unzip -q "$ZIP" -d "$T/zip"
SRC=$T/zip/wayfarers-codex
# No Mono or Gecko prompts; no winemenubuilder (see desktop-guard.sh).
. "$ROOT/scripts/desktop-guard.sh"
export WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml=;$WINE_NO_MENUS"
desktop_guard_start
failed=0
pass() {  # <condition 1/0> <text>
  if [[ $1 == 1 ]]; then echo "PASS  $2"; else echo "FAIL  $2"; failed=1; fi
}

# A fake eldenring.exe: noise around a version resource's fixed part.
fake_exe() {  # <file> <a.b.c.d>
  python3 -I - "$@" << 'PY'
import struct, sys
a, b, c, d = (int(x) for x in sys.argv[2].split("."))
fixed = struct.pack("<13I", 0xFEEF04BD, 0x10000, (a << 16) | b, (c << 16) | d,
                    (a << 16) | b, (c << 16) | d, 0x3F, 0, 0x40004, 1, 0, 0, 0)
open(sys.argv[1], "wb").write(b"MZ" + bytes(4094) + fixed + bytes(2048))
PY
}

# Current case: its folder, prefix, user, and Windows paths.
C="" PFX="" WUSER="" USERDIR=""
# Every Wine step is followed by the desktop guard; on a find the whole
# script stops (also from inside $(...)).
w() {
  local rc=0
  WINEPREFIX=$PFX USER=$WUSER wine "$@" || rc=$?
  desktop_guard_check "wine $(basename "$1") in $PFX" || { echo "FAIL  stopped by the desktop guard"; kill -TERM $$; exit 3; }
  return $rc
}
winpath() { WINEPREFIX=$PFX USER=$WUSER winepath -u "$1" 2> /dev/null; }

# A case: <name> [user=<name>] [game] [me3] [ersc] [version=<v>] [nosteam]
#   [steamlib] (the game in Steam's own folder instead of drive D:)
case_setup() {
  local name=$1; shift
  local game=0 me3=0 ersc=0 version=2.7.2.0 nosteam=0 steamlib=0
  WUSER=player
  for a in "$@"; do
    case $a in
      game) game=1 ;; me3) me3=1 ;; ersc) ersc=1 ;; nosteam) nosteam=1 ;; steamlib) steamlib=1 ;;
      version=*) version=${a#version=} ;; user=*) WUSER=${a#user=} ;;
    esac
  done
  C=$T/$name
  PFX=$C/pfx
  mkdir -p "$C"
  w wineboot -i > "$C/wineboot.out" 2>&1
  USERDIR=$PFX/drive_c/users/$WUSER
  [[ -d $USERDIR ]] || { echo "FAIL  $name: Wine did not make the user folder for $WUSER"; failed=1; }
  # Drive D: for a second Steam library.
  mkdir -p "$C/drive_d"
  ln -sfn "$C/drive_d" "$PFX/dosdevices/d:"
  [[ $nosteam == 1 ]] || {
    local steam="$PFX/drive_c/Program Files (x86)/Steam" lib="$C/drive_d/SteamLibrary" libwin='D:\\SteamLibrary'
    [[ $steamlib == 1 ]] && { lib=$steam; libwin='C:\\Program Files (x86)\\Steam'; }
    mkdir -p "$steam/steamapps/common" "$steam/config" "$lib/steamapps/common"
    printf '"libraryfolders"\n{\n\t"0"\n\t{\n\t\t"path"\t\t"C:\\\\Program Files (x86)\\\\Steam"\n\t\t"apps"\n\t\t{\n\t\t\t"228980"\t\t"1000"\n\t\t}\n\t}\n\t"1"\n\t{\n\t\t"path"\t\t"%s"\n\t}\n}\n' \
      "$libwin" > "$steam/steamapps/libraryfolders.vdf"
    printf '"InstallConfigStore"\n{\n}\n' > "$steam/config/config.vdf"
    w reg add 'HKCU\Software\Valve\Steam' /v SteamPath /t REG_SZ /d 'c:/program files (x86)/steam' /f > /dev/null 2>&1
    if [[ $game == 1 ]]; then
      printf '"AppState"\n{\n\t"appid"\t\t"1245620"\n\t"installdir"\t\t"ELDEN RING"\n}\n' > "$lib/steamapps/appmanifest_1245620.acf"
      mkdir -p "$lib/steamapps/common/ELDEN RING/Game"
      fake_exe "$lib/steamapps/common/ELDEN RING/Game/eldenring.exe" "$version"
      if [[ $ersc == 1 ]]; then
        mkdir -p "$lib/steamapps/common/ELDEN RING/Game/SeamlessCoop"
        echo "not a real DLL" > "$lib/steamapps/common/ELDEN RING/Game/SeamlessCoop/ersc.dll"
      fi
    fi
  }
  if [[ $me3 == 1 ]]; then
    w "$ME3_SETUP" /S > "$C/me3-setup.out" 2>&1
  fi
}

# Steam's folder and registry entry, for the "never changes Steam" check.
steam_state() {
  (cd "$PFX/drive_c/Program Files (x86)/Steam" 2> /dev/null && find . -type f -exec sha256sum {} + | sort)
  w reg query 'HKCU\Software\Valve\Steam' 2> /dev/null | tr -d '\r'
}

run_install() {  # <out> [args...]: install.exe from the unpacked zip
  local out=$1; shift
  w "$SRC/install.exe" --no-pause "$@" > "$out" 2>&1
  echo $? > "$out.rc"
}
rc() { cat "$1.rc"; }
has() { grep -qF -- "$2" "$1"; }
LOCAL() { echo "$USERDIR/AppData/Local"; }
ME3_PROFILES() { echo "$(LOCAL)/garyttierney/me3/config/profiles"; }

python3 -I -c 'import sys; d=open(sys.argv[1],"rb").read(); sys.exit(0 if b"asInvoker" in d and b"requireAdministrator" not in d else 1)' "$SRC/install.exe"
pass "$([[ $? == 0 ]] && echo 1)" "install.exe's manifest asks for no admin rights (asInvoker)"

# 1. Everything there: the game on drive D:, me3 by its own installer,
#    a user name with spaces and non-ASCII letters. Run twice, uninstall.
case_setup full user="Zoë Ångström" game me3
before=$(steam_state)
run_install "$C/1.out"
DIR="$(LOCAL)/WayfarersCodex"
pass "$([[ $(rc "$C/1.out") == 0 ]] && has "$C/1.out" Ready. && echo 1)" "full (user Zoë Ångström): exit $(rc "$C/1.out"), Ready"
pass "$(has "$C/1.out" 'OK       Elden Ring: D:\SteamLibrary\steamapps\common\ELDEN RING' && echo 1)" "full: game found in the library on drive D:"
pass "$(has "$C/1.out" 'OK       Game version 2.7.2.0' && echo 1)" "full: game version supported"
pass "$(has "$C/1.out" "OK       me3 $ME3_VERSION" && echo 1)" "full: me3 $ME3_VERSION found (official installer)"
pass "$(has "$C/1.out" 'Installed to C:\users\Zoë Ångström\AppData\Local\WayfarersCodex' && echo 1)" "full: installed to %LOCALAPPDATA%\\WayfarersCodex (non-ASCII path printed right)"
pass "$([[ -f $DIR/wayfarers_codex.dll && -f $DIR/install.exe && -d $DIR/wayfarers_codex && ! -e $DIR/wayfarers_codex/map ]] && cmp -s "$SRC/wayfarers_codex.dll" "$DIR/wayfarers_codex.dll" && echo 1)" \
  "full: DLL (same as the zip's), install.exe and an empty data folder installed"
pass "$(grep -q "path = 'wayfarers_codex.dll'" "$DIR/wayfarers-codex.me3" && echo 1)" "full: the install folder's profile keeps relative paths"
prof="$(ME3_PROFILES)/wayfarers-codex.me3"
pass "$([[ -f $prof ]] && head -1 "$prof" | grep -q "Made by the Wayfarer's Codex installer" \
  && grep -qF 'path = "C:\\users\\Zoë Ångström\\AppData\\Local\\WayfarersCodex\\wayfarers_codex.dll"' "$prof" && echo 1)" \
  "full: profile in me3's profile folder with the DLL's absolute path"
pass "$(has "$C/1.out" 'me3 launch --auto-detect -p wayfarers-codex' && echo 1)" "full: start command by profile name"
pass "$(has "$C/1.out" 'NOTE     Seamless Co-op is not in the game folder' && echo 1)" "full: no Seamless Co-op: noted"
pass "$(grep -qF "path = 'SeamlessCoop/ersc.dll'" "$DIR/wayfarers-codex-coop.me3" && echo 1)" "full: co-op profile as shipped"
pass "$([[ $before == "$(steam_state)" ]] && echo 1)" "full: Steam's folder and registry entry unchanged"
# Data the player made, then the installed copy runs again.
mkdir -p "$DIR/wayfarers_codex/routes" "$DIR/wayfarers_codex/map" "$DIR/wayfarers_codex/map-underground" \
  "$DIR/wayfarers_codex/map-dlc.partial" "$DIR/wayfarers_codex/paths.partial" "$DIR/wayfarers_codex/dungeons" \
  "$DIR/wayfarers_codex/dungeons.partial" "$DIR/wayfarers_codex/icons" "$DIR/wayfarers_codex/logbook" "$DIR/wayfarers_codex/explored"
echo x > "$DIR/wayfarers_codex/dungeons/plans.json"
echo '{"name":"mine"}' > "$DIR/wayfarers_codex/routes/mine.json"
echo '[]' > "$DIR/wayfarers_codex/markers.json"
# Everything else that is the player's.
for f in state.json config.toml devices.json logbook/slot0.json explored/slot0.json; do
  echo "# keep $f" > "$DIR/wayfarers_codex/$f"
done
player_data() {
  (cd "$DIR/wayfarers_codex" && sha256sum routes/mine.json markers.json state.json config.toml devices.json \
    logbook/slot0.json explored/slot0.json 2>&1)
}
kept=$(player_data)
w "$DIR/install.exe" --no-pause > "$C/2.out" 2>&1; echo $? > "$C/2.out.rc"
pass "$([[ $(rc "$C/2.out") == 0 ]] && has "$C/2.out" Ready. && [[ -f $DIR/wayfarers_codex/routes/mine.json ]] && echo 1)" \
  "full: run again from the installed copy: Ready, data kept"
pass "$(grep -c 'Made by the Wayfarer' "$prof" | grep -qx 1 && grep -c '^path = ' "$prof" | grep -qx 1 && echo 1)" "full: me3 profile replaced, not doubled"
run_install "$C/3.out"
pass "$([[ $(rc "$C/3.out") == 0 ]] && echo 1)" "full: run a third time from the zip: exit $(rc "$C/3.out")"
run_install "$C/u.out" --uninstall
pass "$([[ ! -e $DIR/wayfarers_codex/dungeons && ! -e $DIR/wayfarers_codex/dungeons.partial ]] && echo 1)" "full: uninstall removes the dungeons' floor plans"
pass "$([[ $(player_data) == "$kept" ]] && echo 1)" "full: uninstall keeps routes, markers, logbook, explored maps, settings and devices unchanged"
pass "$([[ ! -e $DIR/wayfarers_codex.dll && ! -e $DIR/install.exe && ! -e $DIR/wayfarers_codex/map && ! -e $DIR/wayfarers_codex/map-underground \
  && ! -e $DIR/wayfarers_codex/map-dlc.partial && ! -e $DIR/wayfarers_codex/paths.partial && ! -e $DIR/wayfarers_codex/icons && -f $DIR/wayfarers_codex/routes/mine.json && -f $DIR/wayfarers_codex/markers.json ]] && echo 1)" \
  "full: uninstall removes the mod and the map, keeps routes and markers"
pass "$([[ ! -e $prof && ! -e $(ME3_PROFILES)/wayfarers-codex-coop.me3 && -f $(ME3_PROFILES)/eldenring-default.me3 ]] && echo 1)" \
  "full: uninstall removes our me3 profiles, not me3's own"
pass "$(has "$C/u.out" 'Kept your routes, markers, settings and paired devices' && echo 1)" "full: uninstall says the data is kept"
run_install "$C/u2.out" --uninstall
pass "$([[ $(rc "$C/u2.out") == 0 ]] && has "$C/u2.out" 'not installed' && echo 1)" "full: uninstall again: nothing to do"

# 2. Seamless Co-op in the game folder; the game in Steam's own folder
#    under Program Files (x86) (read only for the installer).
case_setup coop game me3 ersc steamlib
gamedir="$PFX/drive_c/Program Files (x86)/Steam/steamapps/common/ELDEN RING"
before_game=$(cd "$gamedir" && find . -type f -exec sha256sum {} + | sort)
run_install "$C/1.out"
DIR="$(LOCAL)/WayfarersCodex"
pass "$([[ $(rc "$C/1.out") == 0 ]] && has "$C/1.out" 'OK       Elden Ring: C:\Program Files (x86)\Steam\steamapps\common\ELDEN RING' && echo 1)" "coop: game under Program Files (x86) found"
pass "$(has "$C/1.out" 'OK       Seamless Co-op found in the game folder' && echo 1)" "coop: Seamless Co-op found"
pass "$(grep -qF 'path = "C:\\Program Files (x86)\\Steam\\steamapps\\common\\ELDEN RING\\Game\\SeamlessCoop\\ersc.dll"' "$DIR/wayfarers-codex-coop.me3" \
  && grep -qF "path = 'wayfarers_codex.dll'" "$DIR/wayfarers-codex-coop.me3" && echo 1)" "coop: co-op profile loads the game's ersc.dll, then ours"
pass "$(grep -qF 'ersc.dll"' "$(ME3_PROFILES)/wayfarers-codex-coop.me3" && grep -qF 'WayfarersCodex\\wayfarers_codex.dll"' "$(ME3_PROFILES)/wayfarers-codex-coop.me3" && echo 1)" \
  "coop: me3 folder's co-op profile has both absolute paths"
pass "$([[ $before_game == "$(cd "$gamedir" && find . -type f -exec sha256sum {} + | sort)" ]] && echo 1)" \
  "coop: nothing written into the game folder (same files, same contents)"
w "$DIR/install.exe" --no-pause > "$C/2.out" 2>&1
pass "$(grep -c '^path = .*SeamlessCoop' "$DIR/wayfarers-codex-coop.me3" | grep -qx 1 && grep -qF 'ELDEN RING\\Game\\SeamlessCoop\\ersc.dll"' "$DIR/wayfarers-codex-coop.me3" && echo 1)" \
  "coop: run again: co-op profile the same"
rm -rf "$gamedir/Game/SeamlessCoop"
w "$DIR/install.exe" --no-pause > "$C/3.out" 2>&1
pass "$(grep -qF "path = 'SeamlessCoop/ersc.dll'" "$DIR/wayfarers-codex-coop.me3" && echo 1)" "coop: Seamless Co-op removed, run again: co-op profile back to the shipped one"

# 3. Missing pieces, each explained; exit 2.
case_setup nogame me3
run_install "$C/1.out"
pass "$([[ $(rc "$C/1.out") == 2 ]] && has "$C/1.out" 'MISSING  Elden Ring was not found' && has "$C/1.out" 'Not ready yet' && echo 1)" "game missing: exit $(rc "$C/1.out"), explained"
case_setup nome3 game
run_install "$C/1.out"
pass "$([[ $(rc "$C/1.out") == 2 ]] && has "$C/1.out" 'MISSING  me3 (the mod loader) is not installed' && has "$C/1.out" 'me3_installer.exe' && echo 1)" "me3 missing: exit $(rc "$C/1.out"), points to me3's installer"
pass "$(has "$C/1.out" 'OK       Elden Ring:' && [[ ! -d "$(LOCAL)/garyttierney" ]] && echo 1)" "me3 missing: game still found, no me3 folder made"
pass "$(has "$C/1.out" "me3 launch --auto-detect -p \"C:\\users\\player\\AppData\\Local\\WayfarersCodex\\wayfarers-codex.me3\"" && echo 1)" "me3 missing: start command with the profile's full path"
case_setup nosteam nosteam
run_install "$C/1.out"
pass "$([[ $(rc "$C/1.out") == 2 ]] && has "$C/1.out" 'MISSING  Steam was not found' && has "$C/1.out" '--steam-dir' && echo 1)" "no Steam: exit $(rc "$C/1.out"), explained"
case_setup oldgame game me3 version=2.6.1.0
run_install "$C/1.out"
pass "$([[ $(rc "$C/1.out") == 2 ]] && has "$C/1.out" 'MISSING  Game version 2.6.1.0 (eldenring.exe) is not supported' && has "$C/1.out" 'supported: 2.7.2.0 2.7.2.1' && echo 1)" \
  "unsupported game version: exit $(rc "$C/1.out"), versions listed"

# 4. Where it installs: --dir with spaces and non-ASCII letters; never
#    under Program Files; me3's own files of the same name left alone.
case_setup dirs game me3
mkdir -p "$(ME3_PROFILES)"
printf 'profileVersion = "v1"\n# the player'"'"'s own\n' > "$(ME3_PROFILES)/wayfarers-codex.me3"
run_install "$C/1.out" --dir 'D:\Spiele\Mods für ER\Wayfarer’s Codex'
d="$C/drive_d/Spiele/Mods für ER/Wayfarer’s Codex"
pass "$([[ $(rc "$C/1.out") == 0 && -f $d/wayfarers_codex.dll && -d $d/wayfarers_codex ]] && echo 1)" "--dir with spaces and non-ASCII letters: installed there"
pass "$(grep -q "the player's own" "$(ME3_PROFILES)/wayfarers-codex.me3" && has "$C/1.out" 'is not ours; left as it is' && echo 1)" \
  "a profile of the player's with our name in me3's folder is left alone (and said)"
pass "$(has "$C/1.out" "me3 launch --auto-detect -p \"D:\\Spiele\\Mods für ER\\Wayfarer’s Codex\\wayfarers-codex.me3\"" && echo 1)" "then the start command uses the profile's full path"
run_install "$C/2.out" --dir 'C:\Program Files (x86)\Wayfarer’s Codex'
pass "$([[ $(rc "$C/2.out") == 1 && ! -e "$PFX/drive_c/Program Files (x86)/Wayfarer’s Codex" ]] && has "$C/2.out" 'Program Files' && echo 1)" \
  "--dir under Program Files (x86): refused, nothing written"
run_install "$C/3.out" --uninstall --dir 'D:\Spiele\Mods für ER\Wayfarer’s Codex'
pass "$([[ ! -e $d/wayfarers_codex.dll && -f "$(ME3_PROFILES)/wayfarers-codex.me3" ]] && echo 1)" "uninstall --dir: removed; the player's profile untouched"

# 5. Not the installed files: run with a file missing next to install.exe.
case_setup partial game me3
cp -r "$SRC" "$C/partial"
rm "$C/partial/wayfarers_codex.dll"
w "$C/partial/install.exe" --no-pause > "$C/1.out" 2>&1; echo $? > "$C/1.out.rc"
pass "$([[ $(rc "$C/1.out") == 1 ]] && has "$C/1.out" 'wayfarers_codex.dll is missing next to install.exe' && [[ ! -d "$(LOCAL)/WayfarersCodex" ]] && echo 1)" \
  "release files missing: refused, nothing installed"

# 6. An update keeps the mods the player added to our profiles, in the
#    install folder and in me3's profile folder (the same scenarios as
#    install-test.sh). The newer release's profiles differ by one comment
#    line, so it shows that ours are written anew.
newer_release() {
  cp -r "$SRC" "$C/newer"
  for f in wayfarers-codex.me3 wayfarers-codex-coop.me3; do sed -i '2i # newer release' "$C/newer/$f"; done
}
newer_install() {  # <out>
  w "$C/newer/install.exe" --no-pause > "$1" 2>&1
  echo $? > "$1.rc"
}
installed_run() {  # <out>: the install folder's own install.exe
  w "$DIR/install.exe" --no-pause > "$1" 2>&1
  echo $? > "$1.rc"
}
# The natives' paths, then the packages (id=path), of a profile; | between.
entries() {  # <profile>
  python3 -I -c '
import sys, tomllib
p = tomllib.loads(open(sys.argv[1], encoding="utf-8-sig").read())
print("|".join([n["path"] for n in p.get("natives", [])] + [k.get("id", "") + "=" + k["path"] for k in p.get("packages", [])]))' "$1"
}
added() {
  cat << 'EOF'

# My UI mod
[[packages]]
id = "ui-mod"
path = 'ui-mod'   # beside the profile

[[natives]]
path = "C:\\mods\\second.dll"
load_after = [
  # ours first
  { id = "wayfarers_codex.dll", optional = true },
]
[natives.initializer]
delay = { ms = 1000 }
EOF
}
W='C:\users\player\AppData\Local\WayfarersCodex'
OURS="$W\\wayfarers_codex.dll"
no_copy() { ! ls "$@"/*.before-update* > /dev/null 2>&1; }

case_setup mods game me3
newer_release
run_install "$C/1.out"
DIR="$(LOCAL)/WayfarersCodex"
P=$(ME3_PROFILES)
for f in wayfarers-codex.me3 wayfarers-codex-coop.me3; do
  added >> "$DIR/$f"
  added >> "$P/$f"
  # One more in me3's copy only: the two copies are kept apart.
  printf "\n[[packages]]\npath = 'me3-only'\n" >> "$P/$f"
done
newer_install "$C/2.out"
pass "$([[ $(rc "$C/2.out") == 0 ]] && has "$C/2.out" Ready. && [[ $(grep -c 'kept your own entries: ui-mod C:/mods/second.dll' "$C/2.out") == 4 ]] && echo 1)" \
  "mods: update exit $(rc "$C/2.out"), says what it kept in all four profiles"
ok_text=1
for f in wayfarers-codex.me3 wayfarers-codex-coop.me3; do
  [[ $(cat "$DIR/$f") == "$(cat "$C/newer/$f"; added)" ]] || ok_text=0
done
pass "$ok_text" "mods: install folder: the newer release's profile, then the player's lines unchanged"
pass "$([[ $(entries "$P/wayfarers-codex.me3") == "$OURS|C:\\mods\\second.dll|ui-mod=ui-mod|=me3-only" ]] && has "$P/wayfarers-codex.me3" '# newer release' \
  && head -1 "$P/wayfarers-codex.me3" | grep -q "Made by the Wayfarer's Codex installer" && echo 1)" \
  "mods: me3's copy: written anew, ours once, then its own entries"
pass "$([[ $(entries "$P/wayfarers-codex-coop.me3") == "$W\\SeamlessCoop\\ersc.dll|$OURS|C:\\mods\\second.dll|ui-mod=ui-mod|=me3-only" ]] && echo 1)" \
  "mods: me3's co-op copy too"
pass "$(no_copy "$DIR" "$P" && ! has "$C/2.out" 'not everything' && echo 1)" "mods: no copy and no notice"
sums=$(sha256sum "$DIR"/*.me3 "$P"/wayfarers-*.me3)
newer_install "$C/3.out"
pass "$([[ $(rc "$C/3.out") == 0 && $(sha256sum "$DIR"/*.me3 "$P"/wayfarers-*.me3) == "$sums" ]] && echo 1)" "mods: updating again changes nothing"
sums=$(sha256sum "$DIR"/*.me3)
entries_before=$(for f in "$P"/wayfarers-*.me3; do entries "$f"; done)
installed_run "$C/4.out"
pass "$([[ $(rc "$C/4.out") == 0 && $(sha256sum "$DIR"/*.me3) == "$sums" \
  && $(for f in "$P"/wayfarers-*.me3; do entries "$f"; done) == "$entries_before" ]] && no_copy "$DIR" "$P" && echo 1)" \
  "mods: the installed install.exe: the folder's profiles unchanged, me3's keep their entries"

# The player's DLL before Seamless Co-op's, then Seamless Co-op installed.
case_setup modsersc game me3
newer_release
run_install "$C/1.out"
DIR="$(LOCAL)/WayfarersCodex"
P=$(ME3_PROFILES)
sed -i "0,/^\[\[natives\]\]/s//[[natives]]\npath = 'early.dll'\n\n[[natives]]/" "$DIR/wayfarers-codex-coop.me3"
g="$C/drive_d/SteamLibrary/steamapps/common/ELDEN RING/Game"
mkdir -p "$g/SeamlessCoop"; echo x > "$g/SeamlessCoop/ersc.dll"
E='D:\SteamLibrary\steamapps\common\ELDEN RING\Game\SeamlessCoop\ersc.dll'
installed_run "$C/2.out"
pass "$([[ $(rc "$C/2.out") == 0 && $(entries "$DIR/wayfarers-codex-coop.me3") == "early.dll|$E|wayfarers_codex.dll" ]] && echo 1)" \
  "mods, co-op: the installed install.exe repoints ersc's entry only"
newer_install "$C/3.out"
pass "$([[ $(rc "$C/3.out") == 0 && $(entries "$DIR/wayfarers-codex-coop.me3") == "$E|wayfarers_codex.dll|early.dll" ]] && echo 1)" \
  "mods, co-op: an update keeps the player's DLL, ersc once ($(rc "$C/3.out"))"
# A byte order mark and Windows line ends, in both copies.
for p in "$DIR/wayfarers-codex.me3" "$P/wayfarers-codex.me3"; do
  { printf '\357\273\277'; { cat "$p"; printf '\n[[packages]]\npath = "mod"\n'; } | sed 's/$/\r/'; } > "$C/crlf"
  cp "$C/crlf" "$p"
done
newer_install "$C/4.out"
pass "$([[ $(rc "$C/4.out") == 0 && $(entries "$DIR/wayfarers-codex.me3") == 'wayfarers_codex.dll|=mod' \
  && $(entries "$P/wayfarers-codex.me3") == "$OURS|=mod" ]] && no_copy "$DIR" "$P" && echo 1)" \
  "mods: profiles with a byte order mark and CRLF line ends ($(rc "$C/4.out"))"

# What is not carried over: the old profile kept beside it, in each folder.
case_setup inline game me3
newer_release
run_install "$C/1.out"
DIR="$(LOCAL)/WayfarersCodex"
P=$(ME3_PROFILES)
p=$DIR/wayfarers-codex.me3
q=$P/wayfarers-codex.me3
mark=$(head -1 "$q")
printf "profileVersion = \"v1\"\npackages = [\n  {path = 'mod'},\n]\n\n[[supports]]\ngame = \"eldenring\"\n\n[[natives]]\npath = 'wayfarers_codex.dll'\n" > "$p"
{ echo "$mark"; cat "$p"; } > "$q"
cp "$p" "$C/old1"; cp "$q" "$C/old1.me3dir"
newer_install "$C/2.out"
pass "$([[ $(rc "$C/2.out") == 0 ]] && cmp -s "$p.before-update" "$C/old1" && cmp -s "$q.before-update" "$C/old1.me3dir" \
  && cmp -s "$p" "$C/newer/wayfarers-codex.me3" && [[ $(entries "$q") == "$OURS" ]] && echo 1)" \
  "inline array: the old profiles kept as .before-update, new ones written ($(rc "$C/2.out"))"
pass "$(has "$C/2.out" 'not everything of yours in wayfarers-codex.me3 was carried over' && has "$C/2.out" 'WayfarersCodex\wayfarers-codex.me3.before-update' \
  && has "$C/2.out" 'config\profiles\wayfarers-codex.me3.before-update' && has "$C/2.out" "Add these again to $W\\wayfarers-codex.me3" && has "$C/2.out" "{path = 'mod'}" \
  && ! has "$C/2.out" 'yours in wayfarers-codex-coop.me3' && echo 1)" "inline array: the notices name the files and what to add again"
printf "profileVersion = \"v1\"\nsavefile = \"x.sl2\"\n\n[[natives]]\npath = 'wayfarers_codex.dll'\nenabled = false\n\n[[packages]]\npath = 'mod'\n" > "$p"
cp "$p" "$C/old2"
newer_install "$C/3.out"
pass "$([[ $(rc "$C/3.out") == 0 ]] && cmp -s "$p.before-update" "$C/old1" && cmp -s "$p.before-update.2" "$C/old2" && echo 1)" \
  "not carried twice: a second copy, the first one kept ($(rc "$C/3.out"))"
pass "$(has "$C/3.out" 'savefile = "x.sl2"' && has "$C/3.out" 'enabled = false' && [[ $(entries "$p") == 'wayfarers_codex.dll|=mod' ]] && echo 1)" \
  "unknown key and a change to our entry: listed, the added package carried"
printf 'profileVersion = "v1"\n\n[[packages]]\npath = """\nmod"""\n' > "$p"
newer_install "$C/4.out"
pass "$([[ $(rc "$C/4.out") == 0 ]] && cmp -s "$p" "$C/newer/wayfarers-codex.me3" && [[ -f $p.before-update.3 ]] && has "$C/4.out" 'could not be read safely' && echo 1)" \
  "a string over lines: kept as a copy, nothing carried ($(rc "$C/4.out"))"

# 7. Unpacking a newer zip over the install folder (the README's update
#    without the installer) replaces its profiles; me3's folder's are not
#    in the zip. A copy of the player's entries in the data folder (kept by
#    the DLL on every start and by the installers) brings them back.
copy_of() { echo "$DIR/wayfarers_codex/profile-mods/$1.txt"; }
unzip_over() {  # <release folder>: its files over the install folder, with their dates
  cp -p "$1"/* "$DIR/"
}
case_setup unzipped game me3
newer_release
touch -d '2020-01-01 12:00' "$C/newer"/*
# A first unpack is ready as it is.
pass "$([[ $(entries "$SRC/wayfarers-codex.me3") == 'wayfarers_codex.dll' && $(entries "$SRC/wayfarers-codex-coop.me3") == 'SeamlessCoop/ersc.dll|wayfarers_codex.dll' ]] && echo 1)" \
  "first unpack: both profiles of the zip ready as they are"
run_install "$C/1.out"
DIR="$(LOCAL)/WayfarersCodex"
P=$(ME3_PROFILES)
for f in wayfarers-codex.me3 wayfarers-codex-coop.me3; do added >> "$DIR/$f"; added >> "$P/$f"; done
installed_run "$C/2.out"
ok_copy=1
for f in wayfarers-codex.me3 wayfarers-codex-coop.me3; do
  c=$(copy_of "$f")
  [[ -f $c ]] && grep -q '^# version ' "$c" && grep -qF 'C:\\mods\\second.dll' "$c" || ok_copy=0
done
pass "$([[ $(rc "$C/2.out") == 0 && $ok_copy == 1 && ! -e $P/wayfarers_codex ]] && echo 1)" \
  "unzip over: the player's entries of the install folder's profiles kept in the data folder"
copies=$(sha256sum "$(copy_of wayfarers-codex.me3)" "$(copy_of wayfarers-codex-coop.me3)")
me3_sums=$(sha256sum "$P"/wayfarers-*.me3)
unzip_over "$C/newer"
pass "$(cmp -s "$DIR/wayfarers-codex.me3" "$C/newer/wayfarers-codex.me3" && [[ $(sha256sum "$(copy_of wayfarers-codex.me3)" "$(copy_of wayfarers-codex-coop.me3)") == "$copies" \
  && $(sha256sum "$P"/wayfarers-*.me3) == "$me3_sums" ]] && echo 1)" \
  "unzip over: the zip replaced the folder's profiles; the copies and me3's profiles untouched"
installed_run "$C/3.out"
ok_text=1
for f in wayfarers-codex.me3 wayfarers-codex-coop.me3; do
  [[ $(cat "$DIR/$f") == "$(cat "$C/newer/$f"; added)" ]] || ok_text=0
done
pass "$([[ $(rc "$C/3.out") == 0 && $(grep -c 'put back your own entries, which the unpacked zip had replaced: ui-mod C:/mods/second.dll' "$C/3.out") == 2 ]] && echo 1)" \
  "unzip over, then install.exe there: says what it put back in both profiles ($(rc "$C/3.out"))"
pass "$([[ $ok_text == 1 && $(entries "$P/wayfarers-codex.me3") == "$OURS|C:\\mods\\second.dll|ui-mod=ui-mod" ]] && no_copy "$DIR" "$P" && echo 1)" \
  "unzip over, then install.exe there: the newer profiles with the player's lines; me3's keep theirs"
sums=$(sha256sum "$DIR"/*.me3)
installed_run "$C/4.out"
pass "$([[ $(rc "$C/4.out") == 0 && $(sha256sum "$DIR"/*.me3) == "$sums" ]] && ! has "$C/4.out" 'put back' && echo 1)" \
  "unzip over, then install.exe twice: nothing added twice"
# Another release's copy (as one made by an older version), the zip's
# profile changed since: the release's version tells it was an update.
unzip_over "$SRC"
touch "$DIR/wayfarers-codex.me3"
sed -i 's/^# version .*/# version 0.0.1/' "$(copy_of wayfarers-codex.me3)"
newer_install "$C/5.out"
pass "$([[ $(rc "$C/5.out") == 0 ]] && has "$C/5.out" 'wayfarers-codex.me3: put back your own entries' \
  && [[ $(cat "$DIR/wayfarers-codex.me3") == "$(cat "$C/newer/wayfarers-codex.me3"; added)" ]] && echo 1)" \
  "unzip over, then install.exe from the zip's folder: a copy of another version is put back ($(rc "$C/5.out"))"
# Removed on purpose (all of the plain profile's): stays removed.
sleep 1
cp "$C/newer/wayfarers-codex.me3" "$DIR/wayfarers-codex.me3"
touch "$DIR/wayfarers-codex.me3"
installed_run "$C/6.out"
pass "$([[ $(rc "$C/6.out") == 0 ]] && ! has "$C/6.out" 'wayfarers-codex.me3: put back' && cmp -s "$DIR/wayfarers-codex.me3" "$C/newer/wayfarers-codex.me3" \
  && [[ ! -e $(copy_of wayfarers-codex.me3) && -f $(copy_of wayfarers-codex-coop.me3) ]] && echo 1)" \
  "removed on purpose: not put back, its copy dropped, the co-op profile's kept ($(rc "$C/6.out"))"
run_install "$C/u.out" --uninstall
pass "$([[ $(rc "$C/u.out") == 0 && ! -e $DIR/wayfarers_codex/profile-mods ]] && echo 1)" "uninstall: the copies go with the profiles"

for p in "$T"/*/pfx; do WINEPREFIX=$p wineserver -k 2> /dev/null; done
desktop_guard_check "all cases (after wineserver -k)" || { echo "FAIL  stopped by the desktop guard"; exit 3; }
desktop_guard_end
pass 1 "desktop guard: no menu entry, icon or file type outside the prefixes"
echo "outputs: $T/<case>/*.out"
exit $failed
