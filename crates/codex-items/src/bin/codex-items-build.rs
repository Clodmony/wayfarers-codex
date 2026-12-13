//! Builds the item list outside the game, for testing under Wine:
//!
//!   wine codex-items-build.exe <game folder> <data folder> <params.json> [language]
//!
//! `params.json` is the item build's `GameParams` as JSON (the game has
//! them in memory; a scripted run can write them out). Writes `items.json`
//! into the data folder as the DLL does, from the game's archives alone
//! (no mods' files, the texts from the text files), and prints what the
//! build found. Windows only: it needs the game's Oodle library.

#[cfg(windows)]
fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        return Err(
            "usage: codex-items-build <game folder> <data folder> <params.json> [language]".into(),
        );
    }
    let game_dir = std::path::Path::new(&args[1]);
    let data_dir = std::path::Path::new(&args[2]);
    let text = std::fs::read_to_string(&args[3]).map_err(|e| format!("{}: {e}", args[3]))?;
    let params: codex_items::GameParams = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let lang = codex_items::lang_folder(args.get(4).map_or("english", String::as_str));
    let oodle = codex_map::oodle::Oodle::load(game_dir)?;
    let started = std::time::Instant::now();
    let r = codex_items::ensure(
        game_dir,
        data_dir,
        &oodle,
        &params,
        "offline",
        codex_items::Sources::archives(lang),
        &mut |_, _| {},
    )?;
    let f = &r.file;
    println!(
        "items: build {}, {} entries, {} dungeons, {} areas, {} merchants, {} shops ({}; {:.1}s)",
        f.build,
        f.entries.len(),
        f.dungeons.len(),
        f.areas.len(),
        f.merchants.len(),
        f.shops.len(),
        if r.built { "built now" } else { "built before" },
        started.elapsed().as_secs_f32()
    );
    println!(
        "stats: {}",
        serde_json::to_string(&f.stats).unwrap_or_default()
    );
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "codex-items-build needs the game's Oodle library: build it for Windows and run it under Wine"
    );
}
