#!/usr/bin/env bash
# Verifies the workspace unattended and prints a one-line result per step.
# Full output goes to $LOG (default: ./target-verify.log in the scratch dir).
#
#   scripts/verify.sh            # all steps
#   CARGO_TARGET_DIR=... LOG=... scripts/verify.sh
#   QUICK=1 scripts/verify.sh    # while working: format, clippy, unit
#                                # tests, Windows build, syntax and the page
#                                # test (PAGE_PHASES picks its phases); no
#                                # tests under Wine, no zips, no installers
#                                # (the full run is for releases)
#
# The release steps build the zip from the committed source (HEAD) twice,
# in two build folders, and compare the zips; commit first.
set -u
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
ROOT=$PWD
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
. scripts/slot.sh
# In a game slot (scripts/game-slot.sh): the log, zips, prefixes and the page
# test's port are the slot's own.
[[ -n ${CODEX_SLOT:-} ]] && LOG=${LOG:-$S/verify.log}
LOG="${LOG:-${CARGO_TARGET_DIR:-target}/verify.log}"
mkdir -p "$(dirname "$LOG")"
: > "$LOG"
WIN=x86_64-pc-windows-gnu
failed=0
results=()

step() {
  local name="$1"; shift
  echo "=== $name" >> "$LOG"
  if "$@" >> "$LOG" 2>&1; then
    results+=("PASS  $name")
  else
    results+=("FAIL  $name")
    failed=1
  fi
}

# Only Windows system libraries may be imported (the DLL and install.exe).
imports_ok() {  # <file> <extra allowed names, regex>
  local objdump bad
  objdump=$(command -v x86_64-w64-mingw32-objdump || command -v objdump)
  "$objdump" -p "$1" > "$LOG.imports"
  bad=$(grep 'DLL Name' "$LOG.imports" | awk '{print tolower($3)}' \
    | grep -v -E '^(kernel32|ntdll|ws2_32|oleaut32|user32|userenv|bcryptprimitives|advapi32'"$2"'|api-ms-win-.*)\.dll$' || true)
  [ -z "$bad" ] || { echo "unexpected imports in $1: $bad"; return 1; }
  ls -l "$1"
}
dll_imports_ok() {
  local dll="${CARGO_TARGET_DIR:-target}/$WIN/release/wayfarers_codex.dll"
  imports_ok "$dll" "" || return 1
  grep -q 'DllMain' "$LOG.imports" || { echo "DllMain not exported"; return 1; }
  imports_ok "${CARGO_TARGET_DIR:-target}/$WIN/release/install.exe" "|shell32|ole32"
}
# codex-core's tests built for Windows and run under Wine (Winsock, the
# exclusive listener), in a Wine prefix of their own in the scratch folder.
core_tests_wine() {
  local pfx=$S/wine/core-tests/pfx
  mkdir -p "$(dirname "$pfx")"
  . scripts/desktop-guard.sh
  desktop_guard_start || return 1
  WINEPREFIX=$pfx WINEDEBUG=-all WINEDLLOVERRIDES="mscoree,mshtml=;$WINE_NO_MENUS" USER=player \
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine cargo test -p codex-core -p codex-items -p codex-dll --target "$WIN"
  local rc=$?
  WINEPREFIX=$pfx wineserver -k 2> /dev/null
  desktop_guard_check "codex-core tests under Wine" || rc=3
  desktop_guard_end
  return $rc
}

step "format"                 cargo fmt --all --check
step "clippy (linux)"         cargo clippy --workspace --all-targets -- -D warnings
step "tests (core, map, items, installer)" cargo test -p codex-core -p codex-map -p codex-items -p codex-install
step "clippy (windows)"      cargo clippy -p codex-dll -p codex-map -p codex-items -p codex-core -p codex-install --all-targets --target "$WIN" -- -D warnings
step "build (windows)"        cargo build -p codex-dll -p codex-install --release --target "$WIN"
step "dll, exe imports"       dll_imports_ok
if [[ ${QUICK:-} == 1 ]]; then
  results+=("SKIP  tests under Wine (QUICK=1)")
elif command -v wine > /dev/null; then
  step "tests (core, items, dll) under Wine" core_tests_wine
else
  results+=("SKIP  tests (core) under Wine: wine is not installed")
fi
step "harness: the player's game" scripts/harness-test.sh
step "game versions agree"    bash -c 'cargo metadata --locked --format-version 1 --filter-platform '"$WIN"' | python3 -I scripts/check-versions.py .'
step "release scripts syntax" bash -c 'bash -n dist/install.sh && bash -n scripts/package.sh && bash -n scripts/install-test.sh && bash -n scripts/install-test-windows.sh && bash -n scripts/owner-game.sh && bash -n scripts/harness-test.sh && for f in scripts/notices.py scripts/check-release.py scripts/check-versions.py scripts/save-gate.py; do python3 -I -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" "$f" || exit 1; done'
if command -v node > /dev/null; then
  step "page script syntax"   bash -c 'for f in web/*.js; do node --check "$f" || exit 1; done'
  step "test scripts syntax"  bash -c 'bash -n scripts/run-test.sh && bash -n scripts/fresh-install-test.sh && bash -n scripts/windows-layout-test.sh && bash -n scripts/desktop-guard.sh && bash -n scripts/slot.sh && bash -n scripts/game-slot.sh && bash -n scripts/tour-each.sh && bash -n scripts/page-test.sh && node --check scripts/page-shot.mjs && node --check scripts/page-test.mjs && python3 -I -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/run-test-summary.py && python3 -I -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/watch-saves.py && python3 -I -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/sse-record.py && python3 -I -c "import ast,sys; ast.parse(open(sys.argv[1]).read())" scripts/travel-test.py'
fi
# The release zips (allow-list, no game files, no local paths), built twice
# from HEAD in different folders: both builds must be identical. Then the
# installers against made-up Steam folders (install.exe under Wine).
release_reproducible() {
  DIST="$S/dist-repro" PKG_NAME=repro scripts/package.sh || return 1
  local a b os ok=0 v
  # This version's zips only: dist keeps older releases too.
  v=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)
  for os in linux windows; do
    a=$(cut -d' ' -f1 "$S/dist/wayfarers-codex-$v-$os.zip.sha256" 2> /dev/null)
    b=$(cut -d' ' -f1 "$S/dist-repro/wayfarers-codex-$v-$os.zip.sha256" 2> /dev/null)
    echo "first build $os $a, second build $b"
    [ -n "$a" ] && [ "$a" = "$b" ] || ok=1
  done
  return $ok
}
if [[ ${QUICK:-} == 1 ]]; then
  results+=("SKIP  release zips, reproducible build, installer tests (QUICK=1)")
else
step "release zips"           scripts/package.sh
step "release reproducible"   release_reproducible
step "installer (fake Steam)" scripts/install-test.sh
fi
if [[ ${QUICK:-} == 1 ]]; then
  :
elif command -v wine > /dev/null; then
  step "install.exe (Wine, fake Steam)" scripts/install-test-windows.sh
else
  results+=("SKIP  install.exe (Wine, fake Steam): wine is not installed")
fi
# The page in a headless browser, against the preview (needs a built map).
if command -v brave > /dev/null && [ -f "${MAP_DIR:-$S/run-test/wayfarers_codex/map}/map.json" ]; then
  step "page test (browser)"  scripts/page-test.sh
else
  results+=("SKIP  page test (browser): needs brave and a built map")
fi

printf '%s\n' "${results[@]}"
grep -E '^test result:' "$LOG" | head -3
grep -E '^page-test |^check-release: |^package: commit|^first build ' "$LOG"
awk '/^=== /{on = ($0 == "=== installer (fake Steam)")} on && /^(PASS|FAIL)  /{n[$1]++} END{printf "installer checks: %d passed, %d failed\n", n["PASS"], n["FAIL"]}' "$LOG"
awk '/^=== /{on = ($0 == "=== install.exe (Wine, fake Steam)")} on && /^(PASS|FAIL)  /{n[$1]++} END{printf "install.exe checks: %d passed, %d failed\n", n["PASS"], n["FAIL"]}' "$LOG"
echo "log: $LOG"
exit $failed
