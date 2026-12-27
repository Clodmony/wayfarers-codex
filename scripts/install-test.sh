#!/usr/bin/env bash
# Tests install.sh unattended against made-up Steam layouts, no game needed.
#
#   scripts/install-test.sh [release.zip]   # default: the newest zip in
#                                           # ~/dev-scratch/wayfarers-codex/dist
#
# Each case gets its own folder under $S/install-test/<case>/ with a fake
# home (HOME points there), a fake Steam folder, a fake game, and a fake me3
# that only says its version. The real Steam, game, me3 and home folder are
# never used. Prints one PASS/FAIL line per check; exit 1 if any failed.
set -uo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
. "$ROOT/scripts/slot.sh"
T=$S/install-test
ZIP=${1:-$(ls -t "$S"/dist-installers/wayfarers-codex-*-linux.zip 2> /dev/null | head -1)}
[[ -f $ZIP ]] || { echo "install-test: no release zip (run INSTALLERS=1 scripts/package.sh)"; exit 1; }

rm -rf "$T"
mkdir -p "$T"
unzip -q "$ZIP" -d "$T/zip"
SRC=$T/zip/wayfarers-codex
failed=0
pass() {  # <condition 1/0> <text>
  if [[ $1 == 1 ]]; then echo "PASS  $2"; else echo "FAIL  $2"; failed=1; fi
}

# The profile cases install.exe's unit tests read too (crates/codex-install):
# install.sh's reader of the player's entries must give the same.
eval "$(sed -n '/^player_entries() {/,/^}/p' "$SRC/install.sh")"
cases=0 bad=""
for f in "$ROOT"/crates/codex-install/testdata/profiles/*.me3; do
  n=${f##*/}; n=${n%.me3}; coop=0
  case $n in coop-* | plain-ersc) coop=1 ;; esac
  : > "$T/case.report"
  COOP_PROFILE=$coop REPORT="$T/case.report" KEPT=/dev/null player_entries "$f" > "$T/case.add"
  cmp -s "$T/case.add" "${f%.me3}.add" && cmp -s "$T/case.report" "${f%.me3}.report" || bad="$bad $n"
  cases=$((cases + 1))
done
pass "$([[ $cases -ge 10 && -z $bad ]] && echo 1)" "shared profile cases: $cases read as expected${bad:+; differ:$bad}"

# A fake eldenring.exe: noise around a version resource's fixed part with
# this product version.
fake_exe() {  # <file> <a.b.c.d>
  python3 -I - "$@" << 'PY'
import struct, sys
a, b, c, d = (int(x) for x in sys.argv[2].split("."))
fixed = struct.pack("<13I", 0xFEEF04BD, 0x10000, (a << 16) | b, (c << 16) | d,
                    (a << 16) | b, (c << 16) | d, 0x3F, 0, 0x40004, 1, 0, 0, 0)
open(sys.argv[1], "wb").write(b"MZ" + bytes(4094) + fixed + bytes(2048))
PY
}

# A layout: <case> [game] [me3] [proton=<name>|none] [proton8] [ge] [ersc] [version=<v>] [nosteam]
layout() {
  local c=$1; shift
  local home=$T/$c/home steam=$T/$c/home/.local/share/Steam lib=$T/$c/library
  mkdir -p "$home" "$T/$c/bin"
  local game=0 me3=0 proton=proton_experimental p8=0 ge=0 ersc=0 version=2.7.2.0 nosteam=0
  for a in "$@"; do
    case $a in
      game) game=1 ;; me3) me3=1 ;; proton8) p8=1 ;; ge) ge=1 ;; ersc) ersc=1 ;; nosteam) nosteam=1 ;;
      proton=*) proton=${a#proton=} ;; version=*) version=${a#version=} ;;
    esac
  done
  [[ $nosteam == 1 ]] && return
  mkdir -p "$steam/steamapps/common/Proton - Experimental" "$steam/config" "$lib/steamapps/common"
  touch "$steam/steamapps/common/Proton - Experimental/proton"
  cat > "$steam/steamapps/libraryfolders.vdf" << EOF
"libraryfolders"
{
	"0"
	{
		"path"		"$steam"
		"apps"
		{
			"228980"		"1000"
		}
	}
	"1"
	{
		"path"		"$lib"
		"apps"
		{
			"1245620"		"60000000000"
		}
	}
}
EOF
  local mapping=""
  if [[ $proton != none ]]; then
    mapping="					\"1245620\"
					{
						\"name\"		\"$proton\"
						\"config\"		\"\"
						\"priority\"		\"250\"
					}"
  fi
  cat > "$steam/config/config.vdf" << EOF
"InstallConfigStore"
{
	"Software"
	{
		"Valve"
		{
			"Steam"
			{
				"CompatToolMapping"
				{
					"0"
					{
						"name"		"proton_experimental"
						"config"		""
						"priority"		"75"
					}
					"42910"
					{
						"name"		"proton_9"
						"config"		""
						"priority"		"250"
					}
$mapping
				}
			}
		}
	}
}
EOF
  if [[ $p8 == 1 ]]; then
    mkdir -p "$lib/steamapps/common/Proton 8.0"
    touch "$lib/steamapps/common/Proton 8.0/proton"
  fi
  if [[ $ge == 1 ]]; then
    mkdir -p "$steam/compatibilitytools.d/GE-Proton-Test"
    printf '"compatibilitytools"\n{\n  "compat_tools"\n  {\n    "GE-Proton-Test"\n    {\n      "install_path" "."\n    }\n  }\n}\n' \
      > "$steam/compatibilitytools.d/GE-Proton-Test/compatibilitytool.vdf"
  fi
  if [[ $game == 1 ]]; then
    printf '"AppState"\n{\n\t"appid"\t\t"1245620"\n\t"installdir"\t\t"ELDEN RING"\n}\n' \
      > "$lib/steamapps/appmanifest_1245620.acf"
    mkdir -p "$lib/steamapps/common/ELDEN RING/Game"
    fake_exe "$lib/steamapps/common/ELDEN RING/Game/eldenring.exe" "$version"
    if [[ $ersc == 1 ]]; then
      mkdir -p "$lib/steamapps/common/ELDEN RING/Game/SeamlessCoop"
      echo "not a real dll" > "$lib/steamapps/common/ELDEN RING/Game/SeamlessCoop/ersc.dll"
    fi
  fi
  if [[ $me3 == 1 ]]; then
    mkdir -p "$home/.local/bin"
    printf '#!/bin/sh\necho "me3 0.13.0"\n' > "$home/.local/bin/me3"
    chmod 755 "$home/.local/bin/me3"
  fi
}

# Runs the installer of the unpacked zip in a case's fake home.
run() {  # <case> [install.sh args...] ; output in $T/<case>/out.N, status in $rc
  local c=$1; shift
  local n=1
  while [[ -e $T/$c/out.$n ]]; do n=$((n + 1)); done
  out=$T/$c/out.$n
  env -i HOME="$T/$c/home" PATH="$T/$c/bin:/usr/bin:/bin" LANG=C.UTF-8 \
    bash "$SRC/install.sh" "$@" > "$out" 2>&1
  rc=$?
}
steam_hash() { (cd "$T/$1" && find home/.local/share/Steam library -type f -exec sha256sum {} + 2> /dev/null | sort | sha256sum); }
has() { grep -qF -- "$2" "$1"; }
DEST=.local/share/wayfarers-codex

# 1. Everything there: the game in a second library folder, me3 in
#    ~/.local/bin, Proton Experimental chosen and installed.
layout good game me3
before=$(steam_hash good)
run good
d=$T/good/home/$DEST
pass "$([[ $rc == 0 ]] && has "$out" "Ready." && echo 1)" "good: exit 0 and Ready ($rc)"
pass "$(has "$out" "OK       Elden Ring: $T/good/library/steamapps/common/ELDEN RING" && echo 1)" "good: game found in the second library folder"
pass "$(has "$out" "OK       Game version 2.7.2.0" && echo 1)" "good: game version read and supported"
pass "$(has "$out" "OK       me3 0.13.0" && echo 1)" "good: me3 found in ~/.local/bin"
pass "$(has "$out" "OK       Proton for Elden Ring: proton_experimental (installed)" && echo 1)" "good: Proton choice read and installed"
ok_files=1
for f in wayfarers_codex.dll wayfarers-codex.me3 wayfarers-codex-coop.me3 README.md MANUAL.md LICENSE-MIT LICENSE-APACHE THIRD-PARTY-NOTICES.txt install.sh; do
  [[ -f $d/$f ]] || ok_files=0
done
pass "$ok_files" "good: all files installed in ~/$DEST"
pass "$([[ -d $d/wayfarers_codex && -x $d/install.sh ]] && echo 1)" "good: data folder created, installer executable"
pass "$(cmp -s "$d/wayfarers_codex.dll" "$SRC/wayfarers_codex.dll" && cmp -s "$d/wayfarers-codex.me3" "$SRC/wayfarers-codex.me3" && echo 1)" \
  "good: DLL and profile are the release's"
pass "$(cmp -s "$d/wayfarers-codex-coop.me3" "$SRC/wayfarers-codex-coop.me3" && ! ls "$d"/*.before-update* > /dev/null 2>&1 && echo 1)" \
  "good: the co-op profile is the release's too, no copy of an old one"
pass "$(grep -qx "path = 'SeamlessCoop/ersc.dll'" "$d/wayfarers-codex-coop.me3" && has "$out" "Seamless Co-op is not in the game folder" && echo 1)" \
  "good: no Seamless Co-op: the co-op profile keeps its relative path and says how"
pass "$(has "$out" "me3 launch --auto-detect -p \"$d/wayfarers-codex.me3\"" && echo 1)" "good: prints the launch command"
pass "$(has "$out" "--uninstall" && echo 1)" "good: says how to uninstall"
pass "$([[ $(steam_hash good) == "$before" ]] && echo 1)" "good: Steam's files and the game folder unchanged"
pass "$([[ $(find "$T/good/home" -newer "$T/good/home/.local/bin/me3" -type f | grep -v "/$DEST/" | wc -l) == 0 ]] && echo 1)" \
  "good: nothing written outside the install folder"

# 2. Run twice: same result, the player's data kept.
mkdir -p "$d/wayfarers_codex/routes"
echo '{"keep": true}' > "$d/wayfarers_codex/routes/my-route.json"
echo '[lan]' > "$d/wayfarers_codex/config.toml"
sums=$(cd "$d" && sha256sum wayfarers_codex.dll *.me3 README.md install.sh)
run good
pass "$([[ $rc == 0 ]] && has "$out" "Ready." && echo 1)" "twice: second run exit 0 ($rc)"
pass "$([[ $(cd "$d" && sha256sum wayfarers_codex.dll *.me3 README.md install.sh) == "$sums" ]] && echo 1)" "twice: same files"
pass "$([[ -f $d/wayfarers_codex/routes/my-route.json && -f $d/wayfarers_codex/config.toml ]] && echo 1)" "twice: routes and settings kept"
# From the installed copy itself.
env -i HOME="$T/good/home" PATH="$T/good/bin:/usr/bin:/bin" bash "$d/install.sh" > "$T/good/out.self" 2>&1
pass "$([[ $? == 0 ]] && has "$T/good/out.self" "Ready." && echo 1)" "twice: running the installed install.sh works too"

# 2b. Used without the installer (unpacked into a folder of the player's,
# a mod added to the profile), then the installer run in that very folder.
layout inplace game me3
mine=$T/inplace/home/Games/wayfarers-codex
mkdir -p "$mine/wayfarers_codex/routes"
cp "$SRC"/* "$mine/"
printf "\n[[packages]]\nid = 'mine'\npath = 'mine/mod'\n" >> "$mine/wayfarers-codex.me3"
echo '{"keep": true}' > "$mine/wayfarers_codex/routes/my-route.json"
sums=$(cd "$mine" && sha256sum wayfarers_codex.dll *.me3 wayfarers_codex/routes/my-route.json)
(cd "$mine" && env -i HOME="$T/inplace/home" PATH="$T/inplace/bin:/usr/bin:/bin" LANG=C.UTF-8 bash ./install.sh --dir .) > "$T/inplace/out.1" 2>&1
pass "$([[ $? == 0 ]] && has "$T/inplace/out.1" "Ready." && echo 1)" "unpacked, then the installer there (--dir .): Ready"
pass "$([[ $(cd "$mine" && sha256sum wayfarers_codex.dll *.me3 wayfarers_codex/routes/my-route.json) == "$sums" ]] && echo 1)" \
  "unpacked, then the installer there: DLL, profiles (the player's mod once) and data as before"
pass "$([[ ! -e $T/inplace/home/$DEST ]] && ! ls "$mine"/*.before-update* > /dev/null 2>&1 && echo 1)" \
  "unpacked, then the installer there: no second install, no copy of a profile"

# 3. Uninstall: mod gone, map gone, data kept; again: nothing to do.
mkdir -p "$d/wayfarers_codex/map/0" "$d/wayfarers_codex/map-underground/0" "$d/wayfarers_codex/map-dlc.partial" \
  "$d/wayfarers_codex/paths" "$d/wayfarers_codex/dungeons" "$d/wayfarers_codex/dungeons.partial" "$d/wayfarers_codex/icons"
echo x > "$d/wayfarers_codex/icons/items-64.png"
echo x > "$d/wayfarers_codex/map/0/0_0.jpg"
echo x > "$d/wayfarers_codex/dungeons/plans.json"
# Everything that is the player's (routes/my-route.json and config.toml are
# there since case 2).
mkdir -p "$d/wayfarers_codex/logbook" "$d/wayfarers_codex/explored"
for f in markers.json state.json devices.json logbook/slot0.json explored/slot0.json; do
  echo "{\"keep\": \"$f\"}" > "$d/wayfarers_codex/$f"
done
player_data() {
  (cd "$d/wayfarers_codex" && sha256sum routes/my-route.json config.toml markers.json state.json devices.json \
    logbook/slot0.json explored/slot0.json 2>&1)
}
kept=$(player_data)
run good --uninstall
pass "$([[ $rc == 0 && ! -e $d/wayfarers_codex.dll && ! -e $d/wayfarers-codex.me3 && ! -e $d/install.sh && ! -e $d/wayfarers_codex/map \
  && ! -e $d/wayfarers_codex/map-underground && ! -e $d/wayfarers_codex/map-dlc.partial && ! -e $d/wayfarers_codex/paths && ! -e $d/wayfarers_codex/icons ]] && echo 1)" \
  "uninstall: mod files, the maps, the walking paths and the icons removed"
pass "$([[ ! -e $d/wayfarers_codex/dungeons && ! -e $d/wayfarers_codex/dungeons.partial ]] && echo 1)" "uninstall: the dungeons' floor plans removed"
pass "$([[ $(player_data) == "$kept" ]] && has "$out" "Kept your routes" && echo 1)" \
  "uninstall: routes, markers, logbook, explored maps, settings and devices kept unchanged, and said so"
run good --uninstall
pass "$([[ $rc == 0 ]] && has "$out" "not installed" && echo 1)" "uninstall twice: nothing to remove"

# 4. Game missing.
layout nogame me3
run nogame
pass "$([[ $rc == 2 ]] && has "$out" "MISSING  Elden Ring was not found" && has "$out" "Not ready yet" && echo 1)" "game missing: exit 2 and says so ($rc)"
pass "$([[ -f $T/nogame/home/$DEST/wayfarers_codex.dll ]] && echo 1)" "game missing: the mod is installed anyway, ready for a second run"

# 5. me3 missing.
layout nome3 game
run nome3
pass "$([[ $rc == 2 ]] && has "$out" "MISSING  me3 (the mod loader) is not installed" && has "$out" "https://me3.help/" && echo 1)" "me3 missing: exit 2, says where to get it ($rc)"

# 6. No Proton chosen for the game: Proton 8.0 missing / installed.
layout noproton game me3 proton=none
run noproton
pass "$([[ $rc == 2 ]] && has "$out" "No Proton is chosen for Elden Ring in Steam, and Proton 8.0" && has "$out" "Force the use of a specific Steam Play compatibility tool" && echo 1)" \
  "no Proton choice, no Proton 8.0: exit 2 with the Steam steps ($rc)"
layout proton8 game me3 proton=none proton8
run proton8
pass "$([[ $rc == 0 ]] && has "$out" "me3 will use Proton 8.0, which is installed" && echo 1)" "no Proton choice, Proton 8.0 installed: exit 0 with a note ($rc)"

# 7. The chosen Proton is not installed; a custom one (GE) is.
layout wrongproton game me3 proton=proton_9
run wrongproton
pass "$([[ $rc == 2 ]] && has "$out" "\"proton_9\", which is not installed" && echo 1)" "chosen Proton not installed: exit 2 ($rc)"
layout ge game me3 proton=GE-Proton-Test ge
run ge
pass "$([[ $rc == 0 ]] && has "$out" "OK       Proton for Elden Ring: GE-Proton-Test (installed)" && echo 1)" "custom Proton in compatibilitytools.d: found ($rc)"

# 8. Seamless Co-op in the game folder, in a library path with a quote.
layout ersc game me3 ersc
mv "$T/ersc/library" "$T/ersc/lib \"q\""
sed -i "s|$T/ersc/library|$T/ersc/lib \\\\\"q\\\\\"|" "$T/ersc/home/.local/share/Steam/steamapps/libraryfolders.vdf"
run ersc
coop=$T/ersc/home/$DEST/wayfarers-codex-coop.me3
pass "$([[ $rc == 0 ]] && has "$out" "Seamless Co-op found in the game folder" && echo 1)" "seamless co-op: found ($rc)"
want=$(python3 -I -c 'import json,sys; print("path = " + json.dumps(sys.argv[1]))' "$T/ersc/lib \"q\"/steamapps/common/ELDEN RING/Game/SeamlessCoop/ersc.dll")
pass "$(grep -qxF "$want" "$coop" && grep -qx "path = 'wayfarers_codex.dll'" "$coop" && echo 1)" "seamless co-op: profile loads the game folder's ersc.dll (TOML-escaped), then ours"
pass "$(python3 -I -c '
import sys, tomllib
p = tomllib.load(open(sys.argv[1], "rb"))
paths = [n["path"] for n in p["natives"]]
sys.exit(0 if paths[0].endswith("SeamlessCoop/ersc.dll") and paths[1] == "wayfarers_codex.dll" else 1)' "$coop" && echo 1)" \
  "seamless co-op: profile parses as TOML with both natives in order"

# 9. A game version this release does not support.
layout newgame game me3 version=2.8.0.0
run newgame
pass "$([[ $rc == 2 ]] && has "$out" "Game version 2.8.0.0 (eldenring.exe) is not supported" && echo 1)" "unsupported game version: exit 2 and says so ($rc)"

# 10. No Steam at all.
layout nosteam nosteam
run nosteam
pass "$([[ $rc == 2 ]] && has "$out" "MISSING  Steam was not found" && echo 1)" "no Steam: exit 2 and says so ($rc)"

# 11. --dir elsewhere, relative.
layout custom game me3
(cd "$T/custom" && env -i HOME="$T/custom/home" PATH="$T/custom/bin:/usr/bin:/bin" bash "$SRC/install.sh" --dir mods/codex > out.1 2>&1)
pass "$([[ $? == 0 && -f $T/custom/mods/codex/wayfarers_codex.dll && -d $T/custom/mods/codex/wayfarers_codex ]] && echo 1)" "--dir: installs into the folder given"

# 12. An update keeps the mods the player added to our profiles. The newer
#     release's profiles differ by one comment line, so it shows that ours are
#     written anew.
cp -r "$SRC" "$T/newer"
for f in wayfarers-codex.me3 wayfarers-codex-coop.me3; do sed -i '2i # newer release' "$T/newer/$f"; done
sed -i 's/^CODEX_VERSION=.*/CODEX_VERSION=9.9.9/' "$T/newer/install.sh"
# Dated as a release zip's files are when unpacked.
touch -d '2020-01-01 12:00' "$T/newer"/*
# The natives' paths, then the packages (id=path), of a profile.
entries() {  # <profile>
  python3 -I -c '
import sys, tomllib
p = tomllib.loads(open(sys.argv[1], encoding="utf-8-sig").read())
print(" ".join([n["path"] for n in p.get("natives", [])] + [k.get("id", "") + "=" + k["path"] for k in p.get("packages", [])]))' "$1"
}
# The player's additions: a package, a second DLL with keys over lines and a
# sub-table, and comments.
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
newer_run() {  # <case>: the newer release's install.sh
  local keep=$SRC
  SRC=$T/newer; run "$1"; SRC=$keep
}

layout mods game me3
run mods
d=$T/mods/home/$DEST
for f in wayfarers-codex.me3 wayfarers-codex-coop.me3; do added >> "$d/$f"; done
newer_run mods
pass "$([[ $rc == 0 ]] && has "$out" "Ready." && has "$out" "wayfarers-codex.me3: kept your own entries: ui-mod C:/mods/second.dll" \
  && has "$out" "wayfarers-codex-coop.me3: kept your own entries: ui-mod C:/mods/second.dll" && echo 1)" "mods: update exit 0 and says what it kept ($rc)"
pass "$([[ $(entries "$d/wayfarers-codex.me3") == 'wayfarers_codex.dll C:\mods\second.dll ui-mod=ui-mod' ]] && echo 1)" \
  "mods: the profile has ours once, then the added DLL and package"
pass "$([[ $(entries "$d/wayfarers-codex-coop.me3") == 'SeamlessCoop/ersc.dll wayfarers_codex.dll C:\mods\second.dll ui-mod=ui-mod' ]] && echo 1)" \
  "mods: the co-op profile too"
ok_text=1
for f in wayfarers-codex.me3 wayfarers-codex-coop.me3; do
  [[ $(cat "$d/$f") == "$(cat "$T/newer/$f"; added)" ]] || ok_text=0
done
pass "$ok_text" "mods: the newer release's profile, then the player's lines unchanged"
pass "$(! ls "$d"/*.before-update* > /dev/null 2>&1 && ! has "$out" "not everything" && echo 1)" "mods: no copy and no notice"
sums=$(cd "$d" && sha256sum *.me3)
newer_run mods
pass "$([[ $rc == 0 && $(cd "$d" && sha256sum *.me3) == "$sums" ]] && echo 1)" "mods: updating again changes nothing"
env -i HOME="$T/mods/home" PATH="$T/mods/bin:/usr/bin:/bin" bash "$d/install.sh" > "$T/mods/out.self" 2>&1
pass "$([[ $? == 0 && $(cd "$d" && sha256sum *.me3) == "$sums" ]] && echo 1)" "mods: the installed install.sh changes nothing"

# The player's DLL before Seamless Co-op's, then Seamless Co-op installed:
# the installed install.sh points ersc's own entry at it, not the first one.
layout modsersc game me3
run modsersc
d=$T/modsersc/home/$DEST
sed -i "0,/^\[\[natives\]\]/s//[[natives]]\npath = 'early.dll'\n\n[[natives]]/" "$d/wayfarers-codex-coop.me3"
mkdir -p "$T/modsersc/library/steamapps/common/ELDEN RING/Game/SeamlessCoop"
echo x > "$T/modsersc/library/steamapps/common/ELDEN RING/Game/SeamlessCoop/ersc.dll"
env -i HOME="$T/modsersc/home" PATH="$T/modsersc/bin:/usr/bin:/bin" bash "$d/install.sh" > "$T/modsersc/out.self" 2>&1
ersc_path="$T/modsersc/library/steamapps/common/ELDEN RING/Game/SeamlessCoop/ersc.dll"
pass "$([[ $? == 0 && $(entries "$d/wayfarers-codex-coop.me3") == "early.dll $ersc_path wayfarers_codex.dll" ]] && echo 1)" \
  "mods, co-op: the installed install.sh repoints ersc's entry only"
newer_run modsersc
pass "$([[ $rc == 0 && $(entries "$d/wayfarers-codex-coop.me3") == "$ersc_path wayfarers_codex.dll early.dll" ]] && echo 1)" \
  "mods, co-op: an update keeps the player's DLL, ersc once ($rc)"

# A byte order mark and Windows line ends.
printf '\357\273\277' > "$T/modsersc/crlf"
{ cat "$SRC/wayfarers-codex.me3"; printf '\n[[packages]]\npath = "mod"\n'; } | sed 's/$/\r/' >> "$T/modsersc/crlf"
cp "$T/modsersc/crlf" "$d/wayfarers-codex.me3"
newer_run modsersc
pass "$([[ $rc == 0 && $(entries "$d/wayfarers-codex.me3") == 'wayfarers_codex.dll =mod' && ! -e $d/wayfarers-codex.me3.before-update ]] && echo 1)" \
  "mods: a profile with a byte order mark and CRLF line ends ($rc)"

# What is not carried over: the old profile is kept beside it and named.
layout inline game me3
run inline
d=$T/inline/home/$DEST
p=$d/wayfarers-codex.me3
printf "profileVersion = \"v1\"\npackages = [\n  {path = 'mod'},\n]\n\n[[supports]]\ngame = \"eldenring\"\n\n[[natives]]\npath = 'wayfarers_codex.dll'\n" > "$p"
cp "$p" "$T/inline/old1"
newer_run inline
pass "$([[ $rc == 0 ]] && cmp -s "$p.before-update" "$T/inline/old1" && cmp -s "$p" "$T/newer/wayfarers-codex.me3" && echo 1)" \
  "inline array: the old profile kept as .before-update, the new one is the release's ($rc)"
pass "$(has "$out" "not everything of yours in wayfarers-codex.me3 was carried over" && has "$out" "$p.before-update" \
  && has "$out" "Add these again to $p" && has "$out" "{path = 'mod'}" && ! has "$out" "not everything of yours in wayfarers-codex-coop.me3" && echo 1)" \
  "inline array: the notice names the file and what to add again"
# A second one does not overwrite the first copy. Other top-level keys and
# changes to our own entry are listed; the added package is carried.
printf "profileVersion = \"v1\"\nsavefile = \"x.sl2\"\n\n[[natives]]\npath = 'wayfarers_codex.dll'\nenabled = false\n\n[[packages]]\npath = 'mod'\n" > "$p"
cp "$p" "$T/inline/old2"
newer_run inline
pass "$([[ $rc == 0 ]] && cmp -s "$p.before-update" "$T/inline/old1" && cmp -s "$p.before-update.2" "$T/inline/old2" && echo 1)" \
  "not carried twice: a second copy, the first one kept ($rc)"
pass "$(has "$out" 'savefile = "x.sl2"' && has "$out" "enabled = false" && [[ $(entries "$p") == 'wayfarers_codex.dll =mod' ]] && echo 1)" \
  "unknown key and a change to our entry: listed, the added package carried"
# What cannot be read safely: nothing carried.
printf 'profileVersion = "v1"\n\n[[packages]]\npath = """\nmod"""\n' > "$p"
newer_run inline
pass "$([[ $rc == 0 ]] && cmp -s "$p" "$T/newer/wayfarers-codex.me3" && [[ -f $p.before-update.3 ]] && has "$out" "could not be read safely" && echo 1)" \
  "a string over lines: kept as a copy, nothing carried ($rc)"

# 13. Unpacking a newer zip over an install (the README's update without the
#     installer) replaces the profiles. A copy of the player's entries in the
#     data folder (kept by the DLL on every start, and by the installers)
#     brings them back. ($T/newer is the newer release: another version.)
# What unzip does: the release's files over the folder, with their dates.
unzip_over() {  # <folder> <release folder>
  cp -p "$2"/* "$1/"
}
copy_of() { echo "$1/wayfarers_codex/profile-mods/$2.txt"; }

# 13a. A first unpack, no installer: both profiles load our DLL, and
#      nothing is kept for the player yet.
first=$T/first/Games/wayfarers-codex
mkdir -p "$first"
unzip -q "$ZIP" -d "$T/first/zip"
cp -p "$T/first/zip/wayfarers-codex"/* "$first/"
pass "$([[ $(entries "$first/wayfarers-codex.me3") == 'wayfarers_codex.dll' \
  && $(entries "$first/wayfarers-codex-coop.me3") == 'SeamlessCoop/ersc.dll wayfarers_codex.dll' && ! -e $first/wayfarers_codex ]] && echo 1)" \
  "first unpack: both profiles ready as they are, nothing else written"

# 13b. An install, mods added to both profiles, seen once (a start of the
#      game, or here the installed install.sh, keeps the copy).
layout unzipped game me3
run unzipped
d=$T/unzipped/home/$DEST
for f in wayfarers-codex.me3 wayfarers-codex-coop.me3; do added >> "$d/$f"; done
env -i HOME="$T/unzipped/home" PATH="$T/unzipped/bin:/usr/bin:/bin" LANG=C.UTF-8 bash "$d/install.sh" > "$T/unzipped/out.seen" 2>&1
ok_copy=1
for f in wayfarers-codex.me3 wayfarers-codex-coop.me3; do
  c=$(copy_of "$d" "$f")
  [[ -f $c ]] && grep -q '^# version ' "$c" && has "$c" "C:\\\\mods\\\\second.dll" && has "$c" "# My UI mod" || ok_copy=0
done
pass "$ok_copy" "unzip over: the player's entries of both profiles are kept in the data folder"
mods_text=$(cat "$d/wayfarers-codex.me3")

# 13c. The newer zip unpacked over it, no installer: the profiles are the
#      release's, the copies are untouched (the DLL puts them back on its
#      first start: unit tests and the game run cover that part).
copies=$(sha256sum "$(copy_of "$d" wayfarers-codex.me3)" "$(copy_of "$d" wayfarers-codex-coop.me3)")
unzip_over "$d" "$T/newer"
pass "$(cmp -s "$d/wayfarers-codex.me3" "$T/newer/wayfarers-codex.me3" \
  && [[ $(sha256sum "$(copy_of "$d" wayfarers-codex.me3)" "$(copy_of "$d" wayfarers-codex-coop.me3)") == "$copies" ]] && echo 1)" \
  "unzip over: the zip replaced the profiles, the copies in the data folder are untouched"

# 13d. Then the installer, from the unpacked folder itself: the entries are
#      back, after the newer release's text, and said so.
env -i HOME="$T/unzipped/home" PATH="$T/unzipped/bin:/usr/bin:/bin" LANG=C.UTF-8 bash "$d/install.sh" > "$T/unzipped/out.after" 2>&1
rc=$?
out=$T/unzipped/out.after
ok_text=1
for f in wayfarers-codex.me3 wayfarers-codex-coop.me3; do
  [[ $(cat "$d/$f") == "$(cat "$T/newer/$f"; added)" ]] || ok_text=0
done
pass "$([[ $rc == 0 ]] && has "$out" "wayfarers-codex.me3: put back your own entries, which the unpacked zip had replaced: ui-mod C:/mods/second.dll" \
  && has "$out" "wayfarers-codex-coop.me3: put back your own entries" && echo 1)" "unzip over, then the installer there: says what it put back ($rc)"
pass "$ok_text" "unzip over, then the installer there: both profiles are the newer release's with the player's lines"
pass "$(grep -qx '# version 9.9.9' "$(copy_of "$d" wayfarers-codex.me3)" && ! ls "$d"/*.before-update* > /dev/null 2>&1 && echo 1)" \
  "unzip over, then the installer there: the copies name the newer release, no .before-update"
sums=$(cd "$d" && sha256sum *.me3)
env -i HOME="$T/unzipped/home" PATH="$T/unzipped/bin:/usr/bin:/bin" LANG=C.UTF-8 bash "$d/install.sh" > "$T/unzipped/out.again" 2>&1
pass "$([[ $? == 0 && $(cd "$d" && sha256sum *.me3) == "$sums" ]] && ! has "$T/unzipped/out.again" "put back" && echo 1)" \
  "unzip over, then the installer twice: nothing added twice"

# 13e. The older zip unpacked over it again (a step back), then the
#      installer from another folder: back too.
unzip_over "$d" "$SRC"
run unzipped
pass "$([[ $rc == 0 ]] && has "$out" "wayfarers-codex.me3: put back your own entries" \
  && [[ $(cat "$d/wayfarers-codex.me3") == "$(cat "$SRC/wayfarers-codex.me3"; added)" ]] && echo 1)" \
  "unzip over, then the installer from the zip's folder: put back ($rc)"

# 13f. The same zip unpacked again over it (same release): its files are
#      older than the copy, so the entries come back.
unzip_over "$d" "$SRC"
run unzipped
pass "$([[ $rc == 0 ]] && has "$out" "wayfarers-codex.me3: put back your own entries" \
  && [[ $(cat "$d/wayfarers-codex.me3") == "$(cat "$SRC/wayfarers-codex.me3"; added)" ]] && echo 1)" \
  "the same zip unpacked again: put back ($rc)"

# 13g. The player removes their entries on purpose (here: all of the plain
#      profile's): they stay removed, now and after the next update.
sleep 1
cp "$SRC/wayfarers-codex.me3" "$d/wayfarers-codex.me3"
run unzipped
pass "$([[ $rc == 0 ]] && ! has "$out" "wayfarers-codex.me3: put back" && cmp -s "$d/wayfarers-codex.me3" "$SRC/wayfarers-codex.me3" \
  && [[ ! -e $(copy_of "$d" wayfarers-codex.me3) && -f $(copy_of "$d" wayfarers-codex-coop.me3) ]] && echo 1)" \
  "removed on purpose: not put back, its copy dropped, the co-op profile's kept ($rc)"
unzip_over "$d" "$T/newer"
run unzipped
pass "$([[ $rc == 0 ]] && cmp -s "$d/wayfarers-codex.me3" "$SRC/wayfarers-codex.me3" \
  && [[ $(cat "$d/wayfarers-codex-coop.me3") == "$(cat "$SRC/wayfarers-codex-coop.me3"; added)" ]] && echo 1)" \
  "removed on purpose, then an unzip over and the installer: still removed; the co-op profile's mods back ($rc)"

# 13h. Uninstall takes the copies with the profiles; the player's data stays.
echo '{"keep": true}' > "$d/wayfarers_codex/markers.json"
run unzipped --uninstall
pass "$([[ $rc == 0 && ! -e $d/wayfarers_codex/profile-mods && -f $d/wayfarers_codex/markers.json ]] && echo 1)" \
  "uninstall: the copies go with the profiles, markers kept ($rc)"

echo "outputs: $T/<case>/out.N"
exit $failed
