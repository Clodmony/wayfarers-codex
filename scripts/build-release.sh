#!/usr/bin/env bash
# Builds the release zip of one commit or tag in a container with fixed tools,
# so the zip built on GitHub holds the same files as the one we tested.
#
#   scripts/build-release.sh <tag or commit> <output folder>
#
# Fixed: the image, the day of the Arch package archive (MinGW's gcc, linker
# and C library), the Rust version, and the folders (the linker sorts the
# DLL's import table by the paths of its input files). Needs docker or podman.
set -euo pipefail
ref=${1:?usage: build-release.sh <tag or commit> <output folder>}
mkdir -p "${2:?usage: build-release.sh <tag or commit> <output folder>}"
out=$(cd "$2" && pwd)
root=$(cd "$(dirname "$0")/.." && pwd)
commit=$(git -C "$root" rev-parse --verify "$ref^{commit}")

IMAGE=docker.io/library/archlinux@sha256:9ab5aada7a50a0605f5ec839d8f8ea9213b64739cc9a0e4785d63f3b076eff28
ARCHIVE=2026/12/26
RUST=1.100.1

# A clone of its own: the folder here may be a linked worktree.
src=$(mktemp -d "$out/.source-XXXXXX")
trap 'rm -rf "$src"' EXIT
git clone -q --bare --no-hardlinks "$root" "$src/repo.git"
git -C "$src/repo.git" fetch -q "$root" "$commit"

run=$(command -v docker || command -v podman) || { echo "build-release: needs docker or podman" >&2; exit 1; }
"$run" run --rm --security-opt label=disable \
  -v "$src:/src:ro" -v "$out:/out" \
  -e COMMIT="$commit" -e ARCHIVE="$ARCHIVE" -e RUST="$RUST" \
  "$IMAGE" bash -euo pipefail -c '
    export HOME=/home/build; mkdir -p "$HOME"; cd "$HOME"
    echo "Server = https://archive.archlinux.org/repos/$ARCHIVE/\$repo/os/\$arch" > /etc/pacman.d/mirrorlist
    pacman -Syyuu --noconfirm --needed git python curl gcc mingw-w64-gcc > pacman.log 2>&1 || { tail -30 pacman.log; exit 1; }
    pacman -Q mingw-w64-gcc mingw-w64-binutils mingw-w64-crt
    curl --proto "=https" --tlsv1.2 -sSf https://sh.rustup.rs -o rustup.sh
    sh rustup.sh -y -q --profile minimal --default-toolchain "$RUST" --target x86_64-pc-windows-gnu > rustup.log 2>&1 || { tail -30 rustup.log; exit 1; }
    export PATH=$HOME/.cargo/bin:$PATH
    rustc -V
    git config --global --add safe.directory "*"
    git config --global advice.detachedHead false
    git clone -q --no-hardlinks /src/repo.git "$HOME/source"; cd "$HOME/source"; git fetch -q origin "$COMMIT"; git checkout -q "$COMMIT"
    DIST=/out CODEX_SCRATCH=$HOME/scratch scripts/package.sh
  '
