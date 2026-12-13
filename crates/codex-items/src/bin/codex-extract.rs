//! Copies files out of a game folder's archives, unpacked, for work in
//! the scratch folder (the test mod package of `scripts/mod-test-package.sh`;
//! never into the repository or a release):
//!
//!   wine codex-extract.exe <game folder> <out folder> <game path>...
//!
//! A game path is as in the archives (`/map/mapstudio/m60_42_36_00.msb.dcx`);
//! the file is written to `<out folder>/<game path without .dcx>`. With
//! `--binder` before a path, the names and ids of the binder's files are
//! printed as well. Windows only: it needs the game's Oodle library.

#[cfg(windows)]
fn main() -> Result<(), String> {
    use codex_map::archive::{Archive, find_pem_keys};
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        return Err(
            "usage: codex-extract <game folder> <out folder> [--binder] <game path>...".into(),
        );
    }
    let game_dir = std::path::Path::new(&args[1]);
    let out_dir = std::path::Path::new(&args[2]);
    let oodle = codex_map::oodle::Oodle::load(game_dir)?;
    let exe = std::fs::read(game_dir.join("eldenring.exe")).map_err(|e| e.to_string())?;
    let keys = find_pem_keys(&exe);
    drop(exe);
    let mut archives = Vec::new();
    for name in ["DLC", "Data0", "Data1", "Data2", "Data3"] {
        if let Ok(a) = Archive::open(game_dir, name, &keys) {
            archives.push((name, a));
        }
    }
    let mut list = false;
    for path in &args[3..] {
        if path == "--binder" {
            list = true;
            continue;
        }
        let Some((name, archive)) = archives.iter_mut().find(|(_, a)| a.find(path).is_some())
        else {
            println!("{path}: not in the archives");
            continue;
        };
        let mut bytes = archive.read(path)?;
        let mut rel = path.trim_start_matches('/').to_string();
        if let Some(plain) = rel.strip_suffix(".dcx") {
            bytes = codex_map::game::decompress_dcx(&oodle, &bytes)?;
            rel = plain.to_string();
        }
        let out = out_dir.join(&rel);
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
        println!("{path}: {} bytes from {name}", bytes.len());
        if list {
            for f in codex_map::binder::parse(&bytes)? {
                println!("  {} {} ({} bytes)", f.id, f.name, f.size);
            }
            list = false;
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!("codex-extract runs on Windows (or Wine) only: it needs the game's Oodle library");
}
