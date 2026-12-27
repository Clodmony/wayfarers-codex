#!/usr/bin/env bash
# Builds the release zip from the committed source: one zip for Windows and
# Linux, with the DLL as its only program and no script in it.
#
#   scripts/package.sh        # -> ~/dev-scratch/wayfarers-codex/dist/
#                             #    wayfarers-codex-<version>.zip (+ .sha256)
#   INSTALLERS=1 scripts/package.sh   # also the two zips the installer tests
#                             # use, never for players: dist-installers/
#                             # wayfarers-codex-<version>-linux.zip and
#                             # wayfarers-codex-<version>-windows.zip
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
# The installer tests' zips also hold install.sh and steam-launch.sh (Linux) or
# install.exe (Windows; built from crates/codex-install, with the manifest and
# version resource from MinGW's windres).
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
S=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
. "$ROOT/scripts/slot.sh"
DIST=${DIST:-$S/dist}
INSTALLERS=${INSTALLERS:-0}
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
if [[ $INSTALLERS == 1 ]]; then (cd "$SRC" && cargo build -q --release --locked -p codex-install --target $WIN); fi

# 3. The release folder, and with INSTALLERS=1 the test ones: the same and an installer.
STAGE=$S/package-stage/$PKG_NAME
rm -rf "$STAGE"
mkdir -p "$STAGE/common"
C=$STAGE/common
cp "$TARGET/$WIN/release/wayfarers_codex.dll" "$C/"
cp "$SRC/dist/wayfarers-codex.me3" "$SRC/dist/wayfarers-codex-coop.me3" "$C/"
cp "$SRC/README.md" "$SRC/MANUAL.md" "$SRC/LICENSE-MIT" "$SRC/LICENSE-APACHE" "$C/"
(cd "$SRC" && cargo metadata --locked --format-version 1 --filter-platform $WIN) > "$STAGE/metadata.json"
python3 -I "$SRC/scripts/notices.py" "$STAGE/metadata.json" "$SRC" "$C/THIRD-PARTY-NOTICES.txt" > /dev/null
kinds=(release)
[[ $INSTALLERS != 1 ]] || kinds+=(linux windows)
for os in "${kinds[@]}"; do
  mkdir -p "$STAGE/$os"
  cp -r "$C" "$STAGE/$os/wayfarers-codex"
done
if [[ $INSTALLERS == 1 ]]; then
  cp "$SRC/dist/install.sh" "$SRC/dist/steam-launch.sh" "$STAGE/linux/wayfarers-codex/"
  cp "$TARGET/$WIN/release/install.exe" "$STAGE/windows/wayfarers-codex/"
fi

# 4. The zips: sorted entries, dated to the commit, fixed permissions.
for os in "${kinds[@]}"; do
if [[ $os == release ]]; then out=$DIST; zip=$out/wayfarers-codex-$version.zip
else out=$DIST-installers; zip=$out/wayfarers-codex-$version-$os.zip; fi
mkdir -p "$out"
python3 -I - "$STAGE/$os" "$zip" "$epoch" << 'PY'
import os, sys, time, zipfile
stage, out, epoch = sys.argv[1], sys.argv[2], int(sys.argv[3])
date = time.gmtime(max(epoch, 315532800))[:6]
names = ["wayfarers-codex/"] + sorted("wayfarers-codex/" + f for f in os.listdir(os.path.join(stage, "wayfarers-codex")))
with zipfile.ZipFile(out + ".tmp", "w") as z:
    for name in names:
        info = zipfile.ZipInfo(name, date)
        info.create_system = 3  # Unix, so the permissions below count
        if name.endswith("/"):
            info.external_attr = (0o40755 << 16) | 0x10
            z.writestr(info, b"")
            continue
        info.compress_type = zipfile.ZIP_DEFLATED
        mode = 0o755 if name.endswith(".sh") else 0o644
        info.external_attr = (0o100000 | mode) << 16
        with open(os.path.join(stage, name), "rb") as f:
            z.writestr(info, f.read(), compresslevel=9)
os.replace(out + ".tmp", out)
PY
python3 -I "$SRC/scripts/check-release.py" "$zip"
(cd "$out" && sha256sum "$(basename "$zip")" > "$(basename "$zip").sha256")
echo "package: $zip"
echo "package: commit $commit, version $version, $os sha256 $(cut -d' ' -f1 < "$zip.sha256")"
done
