//! Builds the places and cuts their map symbols outside the game, for
//! testing under Wine:
//!
//!   wine codex-places-build.exe <game folder> <data folder> <params.json> <rows.json>
//!
//! The data folder must hold an `items.json`; `params.json` is the item
//! build's `GameParams` and `rows.json` the places' `PlaceParams`, both as
//! JSON (the game has them in memory; a scripted run can write them out).
//! Writes `places.json` and `symbols/` into the data folder as the DLL
//! does. Windows only: it needs the game's Oodle library.

#[cfg(windows)]
fn main() -> Result<(), String> {
    use codex_items::{places, symbols};
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 5 {
        return Err(
            "usage: codex-places-build <game folder> <data folder> <params.json> <rows.json>"
                .into(),
        );
    }
    let game_dir = std::path::Path::new(&args[1]);
    let data_dir = std::path::Path::new(&args[2]);
    let json = |path: &std::path::Path| -> Result<String, String> {
        std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
    };
    let params: codex_items::GameParams =
        serde_json::from_str(&json(args[3].as_ref())?).map_err(|e| e.to_string())?;
    let rows: places::PlaceParams =
        serde_json::from_str(&json(args[4].as_ref())?).map_err(|e| e.to_string())?;
    let items: codex_items::ItemsFile =
        serde_json::from_str(&json(&data_dir.join(codex_items::FILE))?)
            .map_err(|e| e.to_string())?;
    let oodle = codex_map::oodle::Oodle::load(game_dir)?;
    let mods = codex_map::mods::ModFiles::none();
    let names = || codex_items::GameFiles::open(game_dir, &mods, &oodle)?.names(&items.lang);
    let started = std::time::Instant::now();
    let r = places::ensure(data_dir, &params, &rows, &items, &names)?;
    println!(
        "places: build {}, {} places, {} flags ({}; {:.1}s)",
        r.file.build,
        r.file.places.len(),
        r.file.flags().len(),
        if r.built { "built now" } else { "built before" },
        started.elapsed().as_secs_f32()
    );
    println!(
        "stats: {}",
        serde_json::to_string(&r.file.stats).unwrap_or_default()
    );
    let started = std::time::Instant::now();
    let gfx = || {
        let exe = std::fs::read(game_dir.join("eldenring.exe")).map_err(|e| e.to_string())?;
        let keys = codex_map::archive::find_pem_keys(&exe);
        codex_map::archive::Archive::open(game_dir, "Data0", &keys)?.read(symbols::GFX_PATH)
    };
    let icons = || codex_map::icons::MenuIcons::open(game_dir, &mods, &oodle);
    let wanted = r.file.icons();
    let (file, missing, built) = symbols::ensure(data_dir, &r.file.build, &wanted, &gfx, &icons)?;
    println!(
        "symbols: {} of {} ({}; {:.1}s)",
        file.symbols.len(),
        wanted.len(),
        if built { "cut now" } else { "cut before" },
        started.elapsed().as_secs_f32()
    );
    for m in missing {
        println!("  left as a shape: {m}");
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "codex-places-build needs the game's Oodle library: build it for Windows and run it under Wine"
    );
}
