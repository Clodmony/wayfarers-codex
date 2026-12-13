//! Builds the quest tracker's file outside the game, for testing under
//! Wine:
//!
//!   wine codex-quests-build.exe <game folder> <data folder> <params.json> <rows.json> [flag...]
//!
//! The data folder must hold an `items.json` (the rewards come from it)
//! and a `places.json`;
//! `params.json` is the item build's `GameParams` and `rows.json` the
//! places' `PlaceParams`, both as JSON (the game has them in memory; a
//! scripted run can write them out). Writes `quests.json` into the data
//! folder as the DLL does and prints every line's state with the given
//! flags set. Windows only: it needs the game's Oodle library.

#[cfg(windows)]
fn main() -> Result<(), String> {
    use codex_items::{places, quests};
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 5 {
        return Err(
            "usage: codex-quests-build <game folder> <data folder> <params.json> <rows.json> [flag...]"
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
    let list: places::PlacesFile =
        serde_json::from_str(&json(&data_dir.join(places::FILE))?).map_err(|e| e.to_string())?;
    let items: codex_items::ItemsFile =
        serde_json::from_str(&json(&data_dir.join(codex_items::FILE))?)
            .map_err(|e| e.to_string())?;
    let oodle = codex_map::oodle::Oodle::load(game_dir)?;
    let mods = codex_map::mods::ModFiles::none();
    let source = || -> Result<Box<dyn codex_items::Source + '_>, String> {
        Ok(Box::new(codex_items::GameFiles::open(
            game_dir, &mods, &oodle,
        )?))
    };
    let names = || codex_items::GameFiles::open(game_dir, &mods, &oodle)?.names(&list.lang);
    let started = std::time::Instant::now();
    let r = quests::ensure(data_dir, &params, &rows, &list, &items, &source, &names)?;
    println!(
        "quests: build {}, {} lines, {} NPCs, {} flags ({}; {:.1}s)",
        r.file.build,
        r.file.lines.len(),
        r.file.npcs.len(),
        r.file.flags().len(),
        if r.built { "built now" } else { "built before" },
        started.elapsed().as_secs_f32()
    );
    println!(
        "stats: {}",
        serde_json::to_string(&r.file.stats).unwrap_or_default()
    );
    let set: Vec<u32> = args[5..].iter().filter_map(|a| a.parse().ok()).collect();
    for (id, text) in quests::summary(&r.file, &|f| set.contains(&f)) {
        println!("  {id}: {text}");
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "codex-quests-build needs the game's Oodle library: build it for Windows and run it under Wine"
    );
}
