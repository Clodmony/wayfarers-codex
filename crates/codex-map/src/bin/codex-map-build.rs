//! Builds the maps outside the game, for testing under Wine:
//!
//!   wine codex-map-build.exe <game folder> <data folder>
//!
//! Writes every map the game files have into its folder in the data folder
//! (`map`, `map-underground`, `map-dlc`), as the DLL does on first start.
//! Windows only: it needs the game's Oodle library.

#[cfg(windows)]
fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let [_, game_dir, data_dir] = &args[..] else {
        return Err("usage: codex-map-build <game folder> <data folder>".into());
    };
    let game_dir = std::path::Path::new(game_dir);
    let oodle = codex_map::oodle::Oodle::load(game_dir)?;
    let mut last = 0;
    let mut failed = false;
    codex_map::ensure_maps(
        game_dir,
        std::path::Path::new(data_dir),
        &oodle,
        &mut |layer, event| match event {
            codex_map::Event::Building(done, total) => {
                let pct = done * 10 / total.max(1);
                if pct != last || done == total {
                    println!("{}: {done}/{total}", layer.name);
                    last = pct;
                }
            }
            codex_map::Event::Ready(m) => println!(
                "{}: {}",
                layer.name,
                serde_json::to_string_pretty(&m).unwrap_or_default()
            ),
            codex_map::Event::Failed(e) => {
                println!("{}: failed: {e}", layer.name);
                failed = true;
            }
            codex_map::Event::NotInstalled => println!("{}: not installed", layer.name),
        },
    );
    if failed {
        return Err("a map could not be built".into());
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "codex-map-build needs the game's Oodle library: build it for Windows and run it under Wine"
    );
    std::process::exit(2);
}
