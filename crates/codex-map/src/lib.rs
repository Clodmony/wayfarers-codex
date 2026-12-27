//! Builds the world maps from the player's own Elden Ring install.
//!
//! On first start the mod reads the map tiles out of the game's archives
//! (no game art ships with the mod), picks the fully revealed variant of
//! each, and writes a zoom pyramid of JPEG tiles per map to its data
//! folder: the overworld first, then the underground and, if the player
//! has it, Shadow of the Erdtree ([`MAPS`]). A manifest per map records
//! which game files it was built from, so it is rebuilt only after a game
//! update.
//!
//! Map image space: level 0 pixels, one per metre, x east, y south; the
//! level 0 tile grid is the `m60` block grid, which the DLC's `m61` grid
//! shares (see `codex_core::coords::map_px`).

pub mod archive;
pub mod binder;
pub mod collision;
pub mod floorplan;
pub mod game;
pub mod havok;
pub mod icons;
pub mod inside;
pub mod masks;
pub mod mist;
pub mod mods;
pub mod nav_corridor;
pub mod navmesh;
#[cfg(windows)]
pub mod oodle;
pub mod pathgraph;
pub mod pyramid;
pub mod regions;
pub mod texture;

use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub type Result<T> = std::result::Result<T, String>;

/// Kraken decompression (the game's Oodle library).
pub trait Decompress {
    fn kraken(&self, comp: &[u8], raw_size: usize) -> Result<Vec<u8>>;
}

/// Bumped when the tile layout or encoding changes, to force a rebuild.
pub const FORMAT: u32 = 1;
const MANIFEST: &str = "map.json";
const JPEG_QUALITY: u8 = 85;

/// One of the maps the mod builds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapLayer {
    /// The map's name in URLs and files (`codex_core::coords::MapName`).
    pub name: &'static str,
    /// The game's tile layer.
    pub game_layer: &'static str,
    /// Its folder in the data folder.
    pub folder: &'static str,
    /// Built only when Shadow of the Erdtree is installed.
    pub dlc: bool,
}

/// Every map, in build order: the overworld first, so it is never kept
/// waiting by the others. The game's `M11` layer (160 placeholder tiles,
/// an empty mask) is no map the game shows.
pub const MAPS: [MapLayer; 3] = [
    MapLayer {
        name: "overworld",
        game_layer: "M00",
        folder: "map",
        dlc: false,
    },
    MapLayer {
        name: "underground",
        game_layer: "M01",
        folder: "map-underground",
        dlc: false,
    },
    MapLayer {
        name: "dlc",
        game_layer: "M10",
        folder: "map-dlc",
        dlc: true,
    },
];

/// Whether Shadow of the Erdtree is installed: Steam puts its archive
/// (`DLC.bhd` / `.bdt`) into the game folder only for players who own it.
/// Its map tiles are in `Data0` for everyone, so this is what decides.
pub fn dlc_installed(game_dir: &Path) -> bool {
    ["DLC.bhd", "DLC.bdt"]
        .iter()
        .all(|f| game_dir.join(f).is_file())
}

/// What happens to one map while [`ensure_maps`] works.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Level 0 tiles done and in all.
    Building(usize, usize),
    Ready(Manifest),
    Failed(String),
    /// The DLC is not installed: no map, and no error.
    NotInstalled,
}

/// Describes a finished map build (`map.json` in the map folder).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    /// The map's name (`overworld`, ...); empty in maps built by 0.1.
    #[serde(default)]
    pub map: String,
    /// The game files the map was built from (sizes and change times).
    pub fingerprint: String,
    /// Short id of the build, used to keep browser caches apart.
    pub build: String,
    /// Edge of the level 0 image in pixels.
    pub image_px: u32,
    pub tile_px: u32,
    /// Level 0 tiles per row and column.
    pub grid: u32,
    /// Lowest zoom level (one tile for the whole map).
    pub min_zoom: i32,
    pub tiles: usize,
    pub game_tiles: usize,
    pub build_seconds: f32,
}

/// Identifies the game's archive files by size and change time.
pub fn fingerprint(game_dir: &Path) -> Result<String> {
    let mut parts = vec![format!("f{FORMAT}")];
    for name in ["Data0.bhd", "Data0.bdt"] {
        let meta = std::fs::metadata(game_dir.join(name)).map_err(|e| format!("{name}: {e}"))?;
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        parts.push(format!("{}-{}", meta.len(), mtime));
    }
    Ok(parts.join("_"))
}

/// FNV-1a, 64 bit.
pub(crate) fn fnv64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    h
}

fn short_hash(text: &str) -> String {
    format!("{:012x}", fnv64(text.as_bytes()) >> 16)
}

/// The finished map in `map_dir` if it was built from these game files.
pub fn load_ready(map_dir: &Path, fingerprint: &str) -> Option<Manifest> {
    let text = std::fs::read_to_string(map_dir.join(MANIFEST)).ok()?;
    let m: Manifest = serde_json::from_str(&text).ok()?;
    (m.format == FORMAT && m.fingerprint == fingerprint && tile_path(map_dir, 0, 0, 0).exists())
        .then_some(m)
}

/// Where a tile lives: `<map_dir>/<z>/<x>_<y>.jpg`.
pub fn tile_path(map_dir: &Path, z: i32, x: u32, y: u32) -> PathBuf {
    map_dir.join(z.to_string()).join(format!("{x}_{y}.jpg"))
}

/// Returns the overworld map in `map_dir`, building it first if it is
/// missing or was built from other game files. `progress(done, total)`
/// counts level 0 tiles while building.
pub fn ensure(
    game_dir: &Path,
    map_dir: &Path,
    oodle: &dyn Decompress,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Manifest> {
    let fp = fingerprint(game_dir)?;
    if let Some(m) = load_ready(map_dir, &fp) {
        return Ok(m);
    }
    let mut game = game::GameTiles::open(game_dir, oodle)?;
    build(&mut game, &MAPS[0], map_dir, &fp, progress)
}

/// Makes sure every map in [`MAPS`] is in its folder in `data_dir`,
/// building the missing ones in order, and tells `on` about each. The
/// archive is opened once, and only if a map needs building; a failure
/// stops only the map it happens in (and the later ones if the archive
/// itself cannot be read).
pub fn ensure_maps(
    game_dir: &Path,
    data_dir: &Path,
    oodle: &dyn Decompress,
    on: &mut dyn FnMut(&MapLayer, Event),
) {
    let fp = fingerprint(game_dir);
    let dlc = dlc_installed(game_dir);
    let mut game: Option<game::GameTiles> = None;
    let mut archive_error: Option<String> = None;
    for layer in &MAPS {
        if layer.dlc && !dlc {
            on(layer, Event::NotInstalled);
            continue;
        }
        let fp = match &fp {
            Ok(fp) => fp,
            Err(e) => {
                on(layer, Event::Failed(e.clone()));
                continue;
            }
        };
        let dir = data_dir.join(layer.folder);
        if let Some(m) = load_ready(&dir, fp) {
            on(layer, Event::Ready(m));
            continue;
        }
        if game.is_none() && archive_error.is_none() {
            match game::GameTiles::open(game_dir, oodle) {
                Ok(g) => game = Some(g),
                Err(e) => archive_error = Some(e),
            }
        }
        let result = match (&mut game, &archive_error) {
            (Some(g), _) => build(g, layer, &dir, fp, &mut |done, total| {
                on(layer, Event::Building(done, total))
            }),
            (None, Some(e)) => Err(e.clone()),
            (None, None) => Err("the game's archive was not opened".into()),
        };
        on(
            layer,
            match result {
                Ok(m) => Event::Ready(m),
                Err(e) => Event::Failed(e),
            },
        );
    }
}

fn build(
    game: &mut game::GameTiles,
    layer: &MapLayer,
    map_dir: &Path,
    fp: &str,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<Manifest> {
    let started = Instant::now();
    let name = map_dir
        .file_name()
        .ok_or("map folder has no name")?
        .to_string_lossy();
    let partial = map_dir.with_file_name(format!("{name}.partial"));
    if partial.exists() {
        std::fs::remove_dir_all(&partial)
            .map_err(|e| format!("clear {}: {e}", partial.display()))?;
    }
    let tiles_of = game.layer(layer.game_layer)?;
    let grid = tiles_of.grid;
    let total = (grid * grid) as usize;
    let mut done = 0;
    progress(0, total);
    let mut tiles = 0;
    let result = pyramid::build(
        grid,
        &mut |col, row| {
            // Game cells count y from the south.
            let tile = game.tile(&tiles_of, col, grid - 1 - row)?;
            done += 1;
            progress(done, total);
            tile.map(|t| pyramid::flatten(t.width, t.height, &t.pixels))
                .transpose()
        },
        &mut |z, col, row, rgb| {
            let path = tile_path(&partial, z, col, row);
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            std::fs::write(&path, encode_jpeg(rgb)?)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            tiles += 1;
            Ok(())
        },
    );
    if let Err(e) = result {
        let _ = std::fs::remove_dir_all(&partial);
        return Err(e);
    }
    let manifest = Manifest {
        format: FORMAT,
        map: layer.name.to_string(),
        fingerprint: fp.to_string(),
        // The overworld keeps the id of 0.1's builds; the others get their
        // own, so no browser cache mixes two maps' tiles.
        build: if layer.name == MAPS[0].name {
            short_hash(fp)
        } else {
            short_hash(&format!("{fp}_{}", layer.name))
        },
        image_px: grid * pyramid::TILE as u32,
        tile_px: pyramid::TILE as u32,
        grid,
        min_zoom: -(pyramid::levels(grid) as i32),
        tiles,
        game_tiles: tiles_of.tile_count(),
        build_seconds: started.elapsed().as_secs_f32(),
    };
    let json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    std::fs::write(partial.join(MANIFEST), json).map_err(|e| format!("write manifest: {e}"))?;
    if map_dir.exists() {
        std::fs::remove_dir_all(map_dir)
            .map_err(|e| format!("replace {}: {e}", map_dir.display()))?;
    }
    std::fs::rename(&partial, map_dir).map_err(|e| format!("rename map folder: {e}"))?;
    Ok(manifest)
}

pub fn encode_jpeg(rgb: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(32 << 10);
    let size = pyramid::TILE as u16;
    jpeg_encoder::Encoder::new(&mut out, JPEG_QUALITY)
        .encode(rgb, size, size, jpeg_encoder::ColorType::Rgb)
        .map_err(|e| format!("jpeg: {e}"))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_tiles_encode() {
        let jpg = encode_jpeg(&pyramid::background()).unwrap();
        assert_eq!(&jpg[..2], &[0xFF, 0xD8]);
        assert!(jpg.len() < 8 << 10);
    }

    #[test]
    fn build_id_depends_on_fingerprint() {
        assert_ne!(short_hash("a"), short_hash("b"));
        assert_eq!(short_hash("a").len(), 12);
    }

    /// Stands in for Oodle; the broken archives below fail before it.
    pub(crate) struct NoOodle;
    impl Decompress for NoOodle {
        fn kraken(&self, _: &[u8], _: usize) -> Result<Vec<u8>> {
            Err("no Oodle in tests".into())
        }
    }

    /// A fresh folder under the test binary's target folder.
    pub(crate) fn test_dir(name: &str) -> PathBuf {
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().join("codex-map-tests").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A small RSA key (n = 1048583 × 1048589, e = 65537) as the PEM block
    /// the game's executable carries, and a "game" encrypting its index with
    /// the private exponent: every 5 bytes become one 6-byte block.
    const TINY_PEM: &str =
        "-----BEGIN RSA PUBLIC KEY-----\nMA0CBgEAAUAAWwIDAQAB\n-----END RSA PUBLIC KEY-----\n";
    fn tiny_encrypt(plain: &[u8]) -> Vec<u8> {
        let (n, d): (u128, u128) = (1_099_532_599_387, 907_112_244_897);
        let mut out = Vec::new();
        for chunk in plain.chunks(5) {
            let mut m = [0u8; 16];
            m[16 - chunk.len()..].copy_from_slice(chunk);
            let (mut c, mut b, mut e) = (1u128, u128::from_be_bytes(m), d);
            while e > 0 {
                if e & 1 == 1 {
                    c = c * b % n;
                }
                b = b * b % n;
                e >>= 1;
            }
            out.extend_from_slice(&c.to_be_bytes()[10..]);
        }
        out
    }

    /// A game folder with these files; `ensure` must fail with `expect`,
    /// write nothing, and leave an earlier map alone.
    fn fails_cleanly(name: &str, files: &[(&str, Vec<u8>)], expect: &str) {
        let dir = test_dir(name);
        let game = dir.join("game");
        std::fs::create_dir_all(&game).unwrap();
        for (f, bytes) in files {
            std::fs::write(game.join(f), bytes).unwrap();
        }
        let map = dir.join("map");
        std::fs::create_dir_all(map.join("0")).unwrap();
        std::fs::write(map.join(MANIFEST), "{\"older\": \"build\"}").unwrap();
        std::fs::write(tile_path(&map, 0, 0, 0), b"old tile").unwrap();
        let err = ensure(&game, &map, &NoOodle, &mut |_, _| {}).unwrap_err();
        assert!(err.contains(expect), "{name}: {err}");
        assert_eq!(
            std::fs::read(tile_path(&map, 0, 0, 0)).unwrap(),
            b"old tile",
            "{name}"
        );
        assert!(!dir.join("map.partial").exists(), "{name}");
    }

    #[test]
    fn a_changed_or_damaged_game_install_fails_cleanly() {
        let noise: Vec<u8> = (0..4096u32).map(|i| (i * 7919 % 251) as u8).collect();
        // Archives missing.
        fails_cleanly("missing", &[], "Data0.bhd");
        fails_cleanly(
            "no-bdt",
            &[("eldenring.exe", vec![0; 64]), ("Data0.bhd", noise.clone())],
            "Data0.bdt",
        );
        // The keys moved or changed: none in the executable, or one that
        // does not open the index.
        let both = |exe: Vec<u8>, bhd: Vec<u8>| {
            vec![
                ("eldenring.exe", exe),
                ("Data0.bhd", bhd),
                ("Data0.bdt", noise.clone()),
            ]
        };
        fails_cleanly(
            "no-keys",
            &both(noise.clone(), noise.clone()),
            "none of 0 keys opens Data0.bhd",
        );
        fails_cleanly(
            "wrong-key",
            &both(TINY_PEM.as_bytes().to_vec(), noise.clone()),
            "none of 1 keys opens Data0.bhd",
        );
        // The index opens but no longer holds the map files.
        let mut bhd5 = b"BHD5".to_vec();
        bhd5.resize(0x18, 0);
        bhd5[0x14] = 0x18; // no buckets, bucket table right after the header
        fails_cleanly(
            "no-map-files",
            &both(TINY_PEM.as_bytes().to_vec(), tiny_encrypt(&bhd5)),
            "/menu/71_maptile.tpfbhd not in archive",
        );
        // An index whose entries point far outside the data file, with a
        // size that must not be allocated.
        let mut big = b"BHD5".to_vec();
        big.resize(0x18, 0);
        big[0x10] = 1; // one bucket
        big[0x14] = 0x18;
        big.extend_from_slice(&1u32.to_le_bytes()); // one entry
        big.extend_from_slice(&0x20u32.to_le_bytes());
        big.extend_from_slice(&archive::path_hash("/menu/71_maptile.tpfbhd").to_le_bytes());
        big.extend_from_slice(&u32::MAX.to_le_bytes()); // size
        big.extend_from_slice(&0u32.to_le_bytes());
        big.extend_from_slice(&(1u64 << 40).to_le_bytes()); // offset
        big.extend_from_slice(&[0; 16]);
        fails_cleanly(
            "huge-entry",
            &both(TINY_PEM.as_bytes().to_vec(), tiny_encrypt(&big)),
            "refusing to read",
        );
    }

    /// Runs `ensure_maps` and gives each map's last event.
    fn last_events(game: &Path, data: &Path) -> Vec<(&'static str, Event)> {
        let mut last: Vec<(&'static str, Event)> = Vec::new();
        ensure_maps(game, data, &NoOodle, &mut |layer, ev| {
            last.retain(|(n, _)| *n != layer.name);
            last.push((layer.name, ev));
        });
        last
    }

    #[test]
    fn every_map_reports_its_own_result_and_the_dlc_needs_its_archive() {
        let dir = test_dir("maps");
        let game = dir.join("game");
        std::fs::create_dir_all(&game).unwrap();
        let data = dir.join("data");
        // No archives at all: each base map fails, the DLC is not there.
        let ev = last_events(&game, &data);
        assert_eq!(
            ev.iter().map(|e| e.0).collect::<Vec<_>>(),
            ["overworld", "underground", "dlc"]
        );
        assert!(matches!(&ev[0].1, Event::Failed(e) if e.contains("Data0.bhd")));
        assert!(matches!(&ev[1].1, Event::Failed(e) if e.contains("Data0.bhd")));
        assert_eq!(ev[2].1, Event::NotInstalled);
        assert!(!dlc_installed(&game));
        // Archives of noise, DLC files present: the DLC map fails as well,
        // with the same reason, and no folder is left behind.
        let noise: Vec<u8> = (0..4096u32).map(|i| (i * 7919 % 251) as u8).collect();
        for f in [
            "eldenring.exe",
            "Data0.bhd",
            "Data0.bdt",
            "DLC.bhd",
            "DLC.bdt",
        ] {
            std::fs::write(game.join(f), &noise).unwrap();
        }
        assert!(dlc_installed(&game));
        let ev = last_events(&game, &data);
        for (name, e) in &ev {
            assert!(
                matches!(e, Event::Failed(m) if m.contains("none of 0 keys opens Data0.bhd")),
                "{name}: {e:?}"
            );
        }
        for layer in MAPS {
            assert!(!data.join(layer.folder).exists());
            assert!(!data.join(format!("{}.partial", layer.folder)).exists());
        }
        // Maps built from these files already: ready without opening the
        // archive (which would fail).
        let fp = fingerprint(&game).unwrap();
        for layer in MAPS {
            let d = data.join(layer.folder);
            std::fs::create_dir_all(d.join("0")).unwrap();
            std::fs::write(tile_path(&d, 0, 0, 0), b"tile").unwrap();
            let m = Manifest {
                format: FORMAT,
                map: layer.name.into(),
                fingerprint: fp.clone(),
                build: layer.name.into(),
                image_px: 10496,
                tile_px: 256,
                grid: 41,
                min_zoom: -6,
                tiles: 1,
                game_tiles: 1,
                build_seconds: 1.0,
            };
            std::fs::write(d.join(MANIFEST), serde_json::to_string(&m).unwrap()).unwrap();
        }
        let ev = last_events(&game, &data);
        for (name, e) in &ev {
            assert!(
                matches!(e, Event::Ready(m) if m.map == *name),
                "{name}: {e:?}"
            );
        }
        // Without the DLC's files the DLC map is not offered, even if built.
        std::fs::remove_file(game.join("DLC.bdt")).unwrap();
        assert_eq!(last_events(&game, &data)[2].1, Event::NotInstalled);
    }

    #[test]
    fn a_manifest_of_0_1_still_loads() {
        let dir = test_dir("old-manifest");
        std::fs::create_dir_all(dir.join("0")).unwrap();
        std::fs::write(tile_path(&dir, 0, 0, 0), b"tile").unwrap();
        std::fs::write(
            dir.join(MANIFEST),
            r#"{"format":1,"fingerprint":"fp","build":"abc","image_px":10496,"tile_px":256,
                "grid":41,"min_zoom":-6,"tiles":2293,"game_tiles":1681,"build_seconds":4.2}"#,
        )
        .unwrap();
        let m = load_ready(&dir, "fp").unwrap();
        assert_eq!((m.build.as_str(), m.map.as_str()), ("abc", ""));
    }

    #[test]
    fn tile_paths_are_per_zoom() {
        let p = tile_path(Path::new("m"), -3, 1, 2);
        assert_eq!(p, Path::new("m").join("-3").join("1_2.jpg"));
    }
}
