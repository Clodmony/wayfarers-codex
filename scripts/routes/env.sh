# Read by the scripts beside it: where things are, a clean copy of a commit, a build of codex-core's tests.
# ROUTE_DATA: what is not in the repository (README.md). ROUTE_WORK: where copies, builds and results go.
R=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd); REPO=$(cd "$R/../.." && pwd)
SCRATCH=${CODEX_SCRATCH:-$HOME/dev-scratch/wayfarers-codex}
export ROUTE_DATA=${ROUTE_DATA:-$SCRATCH/route-data} ROUTE_WORK=${ROUTE_WORK:-$SCRATCH/route-checks}
export ROUTE_POINTS=${ROUTE_POINTS:-$ROUTE_DATA/points.json} CODEX_CARIA_PATHS=${CODEX_CARIA_PATHS:-$ROUTE_DATA/paths} PATH=$HOME/.cargo/bin:$PATH
export CARGO_PROFILE_RELEASE_INCREMENTAL=true CARGO_PROFILE_RELEASE_CODEGEN_UNITS=64 CARGO_PROFILE_RELEASE_OPT_LEVEL=2 CARGO_PROFILE_RELEASE_LTO=off
T=${THREADS:-3} J=${JOBS:-3}
need() { local f; for f in "$@"; do [[ -e $ROUTE_DATA/$f ]] || { echo "SKIPPED: $ROUTE_DATA/$f is not there"; exit 3; }; done; }
# tree <commit> <folder>: that commit's files, only the changed ones written, so that a second build is short
tree() {
  local tmp; tmp=$(mktemp -d "$ROUTE_WORK/tree.XXXXXX") && git -C "$REPO" archive "$1" | tar -x -C "$tmp" && mkdir -p "$2" \
    && rsync -rlp --checksum --delete "$tmp/" "$2/"; local rc=$?; rm -rf "$tmp"; return $rc
}
# tests <source> <build folder> <log>: builds codex-core's tests there and prints the program's path
tests() {
  (cd "$1" && CARGO_TARGET_DIR=$2 nice -n 15 cargo test --release --locked --offline -p codex-core --lib --no-run -j "$J" --message-format=json 2> "$3") \
    | python3 -I -c 'import json,sys
for l in sys.stdin:
    m = json.loads(l) if l.startswith("{") else {}
    if m.get("executable") and m.get("profile", {}).get("test"): print(m["executable"])' | tail -1
}
