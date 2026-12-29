# Contributing to Wayfarer’s Codex

Issues and pull requests are welcome: bug reports, ideas, fixes, and
reports of what does not work with your setup or your mods. For a bug,
the issue form asks for your version, your system and the mod's log.

## What you need

Everything is built on a **Linux** host: the tools, the unit tests and the
page run on Linux, and the DLL is cross-built for Windows.

- **Rust** (stable, edition 2024) from [rustup](https://rustup.rs/), with
  the Windows target, clippy and rustfmt:

  ```sh
  rustup target add x86_64-pc-windows-gnu
  rustup component add clippy rustfmt
  ```

- **MinGW-w64** for the Windows target: its GCC (the linker) and
  `windres` (the DLL's version resource). On Debian or
  Ubuntu `gcc-mingw-w64-x86-64` and `binutils-mingw-w64-x86-64`, on Arch
  `mingw-w64-gcc`. Another `windres` can be named with `WINDRES=`.
- **Python 3** and `git` for the release scripts; `zip` is not needed.
- For the page tests: **Node.js** and a browser (headless): Brave,
  Playwright's Chromium, or the one `PAGE_BROWSER` names (Firefox too).
- For the tests under Wine: **Wine**.

## Building

```sh
cargo build --workspace                     # the tools and the tests (Linux)
cargo build -p codex-dll --release --target x86_64-pc-windows-gnu
```

The second line gives `wayfarers_codex.dll` (the mod) under
`target/x86_64-pc-windows-gnu/release/`. Code that only the scripted
game tests use (flag files, key presses, warps) sits behind codex-dll's
`game-tests` feature, which only `scripts/run-test.sh` turns on: a normal
build does not contain it. `scripts/check-release.py` refuses a zip with test
code in it, and `scripts/no-test-code.sh` checks that it does.

`scripts/build-release.sh <tag> <folder>` builds the zip we publish: in a
container (docker or podman) with a fixed compiler, linker and C library, so
GitHub's release build and yours hold the same files.

`scripts/package.sh` builds the release zip from the committed source
(`git archive HEAD`, so commit first), the same way every time: local paths
are remapped out of the DLL, the zip entries are sorted and dated to the
commit, and `scripts/check-release.py` checks what is inside. The zip and
its `.sha256` file go to `$CODEX_SCRATCH/dist`. It is one zip for Windows and
Linux with the DLL as its only program: no installer and no script, since
players unpack it themselves. (`dist/steam-setup.sh` and `dist/steam-launch.sh`,
for Steam's Play button on Linux, are downloaded from this repository and are
not in the zip.)

The test and release scripts keep their work in one scratch folder, never
in the repository: `CODEX_SCRATCH`, by default
`~/dev-scratch/wayfarers-codex`.

## Tests

- **Unit tests:** `cargo test --workspace`.
- **Everything that needs no game:** `QUICK=1 scripts/verify.sh` runs the
  format check, clippy for Linux and for Windows, the unit tests, the
  Windows build and its imports, the scripts' syntax and the page tests.
  Without `QUICK=1` it also runs the tests under Wine, builds the zip
  twice and compares both. The Steam setup script's test
  (`scripts/steam-setup-test.sh`, with made-up me3 archives) runs either way.
  Scripts that run Wine or Proton hide its windows in a headless gamescope
  of their own and fail if a Wine process reaches the desktop's display
  (`scripts/desktop-guard.sh`; `CODEX_TEST_SHOW=1` shows them).
- **A test game counts as yours in Steam:** while one runs, Steam shows
  Elden Ring as running and will not start your own. Setting up a test
  prefix does not count: it runs without Proton's `steam.exe`
  (`proton_prefix` in `scripts/run-test.sh`).
- **Page tests:** `scripts/page-test.sh` drives the page in a headless
  browser against `page-preview`, a made-up player walking near the Church
  of Elleh. It needs the maps built once from your game by a game run;
  `PAGE_PHASES="main items"` picks phases. To look at the page yourself:
  `cargo run -p codex-core --example page-preview -- <map folder> <data
  folder>` and open <http://localhost:47812>.
- **Game tests:** `scripts/run-test.sh` starts Elden Ring with the mod in a
  hidden display and drives it from the DLL (the self-test, map tours,
  items, places, the guide, LAN access and more; its header lists the
  modes). They need your own copy of the game, Steam and me3, and a save
  of a character kept for tests (`CodexTest.sl2`, copied from
  `$CODEX_SCRATCH/test-save/` into the game's save folder when missing; me3
  points the game at it). They never use or change a player's own saves,
  settings or install: the save folder is watched, and a run fails if
  anything else in it changes. `scripts/game-slot.sh` runs several at once.
  [docs/testing.md](docs/testing.md) says which tests a change needs,
  [docs/test-slots.md](docs/test-slots.md) how the slots work.

GitHub Actions runs the format check, clippy, the unit tests and the
Windows build on every push and pull request; a `v*` tag builds the release
zips into a draft release. No game tests run there.

## Where things are

- `crates/codex-core`: positions and the map's coordinates, the tracker,
  routes, markers and the store, the logbook, LAN pairing, and the local
  web server that serves the page.
- `crates/codex-map`: reads the game's archives (BHD/BDT, DCX, binders,
  textures, Oodle) and builds the map tiles, the walking paths from the
  game's navigation meshes and the small dungeons' floor plans. The ways
  the mod shows come from the calculated network laid over them
  (`crates/codex-core/src/paths/exact.rs` and its `exact_*.bin`, one per
  map, each made for exactly one build of that map's path file).
- `crates/codex-items`: the item list, places, quests, merchants, details
  and map symbols, read from the game's params, map layouts, event
  scripts and texts; tools such as `codex-paths-build` and
  `codex-items-build` run the same code offline.
- `crates/codex-dll`: the DLL me3 loads into the game. It reads the game
  through [fromsoftware-rs](https://github.com/vswarte/fromsoftware-rs)
  and runs the server.
- `web/`: the page (plain JavaScript, Leaflet), embedded in the DLL.
- `dist/`: the two me3 profiles that go into the zip, and the two scripts for
  Steam's Play button on Linux (not in the zip).
- `scripts/`: verify, package, the page, game and Steam setup tests.
- `docs/`: notes for contributors: testing, the test slots, the logbook's
  API, and research on item tracking, navigation and the grace light.

## Ground rules

- The mod is for offline play only, with Easy Anti-Cheat off. Nothing that
  helps online play, cheating against other players or getting around
  anti-cheat.
- No game files in the repository or a release: everything is read from
  the player's own copy at run time. Test data made from game files stays
  in the scratch folder.
- The player's data stays on their PC; the page talks only to the mod.
- `cargo fmt` and `cargo clippy -- -D warnings` clean, with tests for what
  you change.

By contributing you agree that your work is licensed as the project is:
MIT OR Apache-2.0, at the user's option.
