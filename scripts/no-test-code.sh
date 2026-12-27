#!/usr/bin/env bash
# A release DLL holds nothing of the scripted tests, and the check that says
# so sees it when one does: builds the DLL both ways, in its own folder.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
WIN=x86_64-pc-windows-gnu
T=${CARGO_TARGET_DIR:-$ROOT/target}/no-test-code
cd "$ROOT"
DLL=$T/$WIN/release/wayfarers_codex.dll
# As package.sh builds it: symbol names go, and with them the folder's own name
# (".../wayfarers-codex/target/no-test-code" reads like a test's file).
export RUSTFLAGS="-C strip=symbols"
check() { python3 -I scripts/check-release.py --dll "$DLL"; }
cargo build -q --locked --release -p codex-dll --target $WIN --target-dir "$T" --features game-tests
if check; then
  echo "FAIL  the check passes a test build"
  exit 1
fi
cargo build -q --locked --release -p codex-dll --target $WIN --target-dir "$T"
check || { echo "FAIL  the normal build holds test code"; exit 1; }
echo "PASS  a test build is refused, the normal build has no test code"
