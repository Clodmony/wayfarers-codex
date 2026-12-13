//! Builds the item icons and the place symbols outside the game, for
//! checking what a mod's menu files give, under Wine:
//!
//!   wine codex-icons-build.exe <game folder> <data folder> [mod folder]...
//!
//! The data folder must hold an `items.json` (and a `places.json` for the
//! symbols); the game folder and the mod folders are only read. Writes
//! `icons/` and `symbols/` into the data folder as the DLL does and prints
//! where the pictures came from: how many from the mods' menu files, how
//! many from the game's own (the mods' copy lacks them), which are
//! missing, and how the mods' layouts differ from the game's. Windows
//! only: it needs the game's Oodle library.

#[cfg(windows)]
fn main() -> Result<(), String> {
    use codex_items::{icons, places, symbols};
    use codex_map::icons::{MenuIcons, Origin, mods_stamp, parse_layouts, paths};
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        return Err("usage: codex-icons-build <game folder> <data folder> [mod folder]...".into());
    }
    let game_dir = std::path::Path::new(&args[1]);
    let data_dir = std::path::Path::new(&args[2]);
    let roots: Vec<std::path::PathBuf> = args[3..].iter().map(Into::into).collect();
    let mods = codex_map::mods::ModFiles::scan(&roots);
    let json = |path: &std::path::Path| -> Result<String, String> {
        std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
    };
    let items: codex_items::ItemsFile =
        serde_json::from_str(&json(&data_dir.join(codex_items::FILE))?)
            .map_err(|e| e.to_string())?;
    let oodle = codex_map::oodle::Oodle::load(game_dir)?;
    let stamp = mods_stamp(&mods);
    println!(
        "mods: {} folders, menu files: {}",
        roots.len(),
        if stamp.is_empty() { "none" } else { &stamp }
    );

    // How the mods' layouts differ from the game's.
    let (layouts, _) = paths(&mods);
    if let Some(packed) = mods.read(layouts) {
        let unpack = |b: Vec<u8>| codex_map::game::decompress_dcx(&oodle, &b);
        let own = parse_layouts(&unpack(packed?)?)?;
        let exe = std::fs::read(game_dir.join("eldenring.exe")).map_err(|e| e.to_string())?;
        let keys = codex_map::archive::find_pem_keys(&exe);
        let mut archive = codex_map::archive::Archive::open(game_dir, "Data0", &keys)?;
        let game = parse_layouts(&unpack(archive.read(layouts)?)?)?;
        let mut only_mod: Vec<&String> = own.keys().filter(|n| !game.contains_key(*n)).collect();
        let mut only_game: Vec<&String> = game.keys().filter(|n| !own.contains_key(*n)).collect();
        let mut moved: Vec<&String> = own
            .iter()
            .filter(|(n, s)| game.get(*n).is_some_and(|g| g != *s))
            .map(|(n, _)| n)
            .collect();
        only_mod.sort();
        only_game.sort();
        moved.sort();
        println!(
            "layouts {layouts}: mod {} pictures, game {}; only in the mod {}, only in the game {}, elsewhere in the mod {}",
            own.len(),
            game.len(),
            only_mod.len(),
            only_game.len(),
            moved.len()
        );
        let icons = MenuIcons::open(game_dir, &mods, &oodle)?;
        let show = |what: &str, names: &[&String]| {
            let origins: std::collections::BTreeMap<String, usize> =
                names.iter().fold(Default::default(), |mut m, n| {
                    *m.entry(format!("{:?}", icons.origin(n))).or_default() += 1;
                    m
                });
            let first: Vec<&str> = names.iter().take(12).map(|n| n.as_str()).collect();
            println!("  {what}: cut from {origins:?}; first: {}", first.join(" "));
        };
        show("only in the mod", &only_mod);
        show("only in the game", &only_game);
        show("elsewhere in the mod", &moved);
        // The mod's own pictures that are not item icons or map symbols
        // (the button prompts): cut from the mod.
        let own_kind: Vec<&&String> = moved
            .iter()
            .chain(&only_mod)
            .filter(|n| !codex_map::icons::DRAWN.iter().any(|p| n.starts_with(p)))
            .collect();
        let wrong: Vec<String> = own_kind
            .iter()
            .filter_map(|n| match (icons.origin(n), icons.get(n)) {
                (Some(Origin::Mod), Ok(_)) => None,
                (origin, Ok(_)) => Some(format!("{n} ({origin:?})")),
                (_, Err(e)) => Some(e),
            })
            .collect();
        println!(
            "  the mod's other pictures (button prompts, tabs): {}, cut from the game's or not at all: {} {wrong:?}",
            own_kind.len(),
            wrong.len()
        );
        for note in &icons.notes {
            println!("  left out: {note}");
        }
    }

    let started = std::time::Instant::now();
    let r = icons::ensure(game_dir, data_dir, "offline", &items, &stamp, &mut || {
        Ok(Box::new(MenuIcons::open(game_dir, &mods, &oodle)?))
    })?;
    let f = &r.file;
    println!(
        "icons: build {}, {} icons, {} not in the game's files {:?}, {} from the mods' menu files, {} from the game's ({}; {:.1}s)",
        f.build,
        f.ids.len(),
        f.missing.len(),
        f.missing,
        f.from_mods,
        f.fell_back,
        if r.built { "built now" } else { "built before" },
        started.elapsed().as_secs_f32()
    );
    if !stamp.is_empty() {
        let atlases = MenuIcons::open(game_dir, &mods, &oodle)?;
        let fell: Vec<u32> = f
            .ids
            .iter()
            .copied()
            .filter(|&id| {
                atlases.origin(&codex_map::icons::item_icon_name(id)) == Some(Origin::Fallback)
            })
            .collect();
        if fell.len() <= 60 {
            println!("  from the game's: {fell:?}");
        } else {
            println!(
                "  from the game's: {:?} and {} more",
                &fell[..30],
                fell.len() - 30
            );
        }
    }

    let Ok(text) = json(&data_dir.join(places::FILE)) else {
        println!("symbols: no {} in the data folder", places::FILE);
        return Ok(());
    };
    let pf: places::PlacesFile = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let gfx = || {
        if let Some(bytes) = mods.read(symbols::GFX_PATH) {
            return bytes;
        }
        let exe = std::fs::read(game_dir.join("eldenring.exe")).map_err(|e| e.to_string())?;
        let keys = codex_map::archive::find_pem_keys(&exe);
        codex_map::archive::Archive::open(game_dir, "Data0", &keys)?.read(symbols::GFX_PATH)
    };
    let menu = || MenuIcons::open(game_dir, &mods, &oodle);
    let wanted = pf.icons();
    let symbol_stamp = format!("{}-{}", pf.build, codex_items::hash_of(&stamp));
    let (sf, missing, _) = symbols::ensure(data_dir, &symbol_stamp, &wanted, &gfx, &menu)?;
    println!(
        "symbols: {} of {}, {} from the mods' menu files, {} from the game's",
        sf.symbols.len(),
        wanted.len(),
        sf.from_mods,
        sf.fell_back
    );
    for m in missing {
        println!("  left as a shape: {m}");
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "codex-icons-build needs the game's Oodle library: build it for Windows and run it under Wine"
    );
}
