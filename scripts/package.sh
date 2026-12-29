#!/usr/bin/env bash
# Builds the release zip from the committed source: one zip for Windows and
# Linux, with the DLL as its only program and no script in it.
#
#   scripts/package.sh        # -> ~/dev-scratch/wayfarers-codex/dist/
#                             #    wayfarers-codex-<version>.zip (+ .sha256)
#   DIST=<folder> PKG_NAME=<n> scripts/package.sh   # another output folder and
#                             # build folder (the reproducibility check)
#
# The source is `git archive HEAD` (uncommitted changes are left out, with a
# warning), unpacked under $S/package-src/<PKG_NAME>, and built in its own
# target folder. Local paths are remapped out of the DLL (panic messages
# carry source paths) and the linker writes no time stamp, so the same
# commit gives the same zip on every machine with the same toolchain. Zip
# entries are sorted and dated to the commit.
#
# Zip contents (scripts/check-release.py checks them):
#   wayfarers-codex/wayfarers_codex.dll, wayfarers-codex.me3,
#   wayfarers-codex-coop.me3, README.md, MANUAL.md, LICENSE-MIT, LICENSE-APACHE,
#   THIRD-PARTY-NOTICES.txt
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
. "$ROOT/scripts/slot.sh"
DIST=${DIST:-$S/dist}
PKG_NAME=${PKG_NAME:-main}
WIN=x86_64-pc-windows-gnu
export PATH="$HOME/.cargo/bin:$PATH"
CARGO_HOME=${CARGO_HOME:-$HOME/.cargo}

cd "$ROOT"
commit=$(git rev-parse HEAD)
epoch=$(git log -1 --format=%ct HEAD)
if [[ -n $(git status --porcelain --untracked-files=no) ]]; then
  echo "package: warning: uncommitted changes are not in the zip (built from $commit)" >&2
fi

# 1. The committed source, in a fixed place.
SRC=$S/package-src/$PKG_NAME
TARGET=$S/package-target/$PKG_NAME
rm -rf "$SRC"
mkdir -p "$SRC" "$TARGET"
git archive --format=tar HEAD | tar -x -C "$SRC"
version=$(cd "$SRC" && cargo metadata --no-deps --locked --format-version 1 \
  | python3 -I -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "codex-dll"))')

# 2. The DLL, with no local paths in it.
export CARGO_TARGET_DIR=$TARGET
# Symbols are stripped too: the import libraries' symbol names carry the
# build folder.
export RUSTFLAGS="--remap-path-prefix=$SRC=/wayfarers-codex --remap-path-prefix=$CARGO_HOME=/cargo --remap-path-prefix=$TARGET=/target -C link-arg=-Wl,--no-insert-timestamp -C strip=symbols"
(cd "$SRC" && cargo build -q --release --locked -p codex-dll --target $WIN)

# 3. The release folder.
STAGE=$S/package-stage/$PKG_NAME
rm -rf "$STAGE"
mkdir -p "$STAGE/common"
C=$STAGE/common
cp "$TARGET/$WIN/release/wayfarers_codex.dll" "$C/"
cp "$SRC/dist/wayfarers-codex.me3" "$SRC/dist/wayfarers-codex-coop.me3" "$C/"
cp "$SRC/README.md" "$SRC/MANUAL.md" "$SRC/LICENSE-MIT" "$SRC/LICENSE-APACHE" "$C/"
(cd "$SRC" && cargo metadata --locked --format-version 1 --filter-platform $WIN) > "$STAGE/metadata.json"
python3 -I "$SRC/scripts/notices.py" "$STAGE/metadata.json" "$SRC" "$C/THIRD-PARTY-NOTICES.txt" > /dev/null
mkdir -p "$STAGE/release"
cp -r "$C" "$STAGE/release/wayfarers-codex"

# 4. The zip and its .sha256: named so only once check-release.py passed it.
zip=$DIST/wayfarers-codex-$version.zip
mkdir -p "$DIST"
python3 -I "$SRC/scripts/zip-release.py" "$STAGE/release" "$zip" "$epoch"
echo "package: $zip"
echo "package: commit $commit, version $version, sha256 $(cut -d' ' -f1 < "$zip.sha256")"
