//! install.exe: the Wayfarer’s Codex installer for Windows (Steam + me3).
//!
//! It does on Windows what `install.sh` does on Linux:
//! - copies the mod (the DLL, two me3 profiles, README, licences) into a
//!   folder the player owns, `%LOCALAPPDATA%\WayfarersCodex` (or `--dir`),
//!   and makes the data folder next to the DLL; no admin rights;
//! - finds Steam (the registry's `SteamPath`) and Elden Ring in Steam's
//!   library folders (`libraryfolders.vdf`, any drive) and reads the game's
//!   version;
//! - finds me3 (its installer's registry entry, `PATH`, or its default
//!   folder `%LOCALAPPDATA%\Programs\garyttierney\me3`) and its profile
//!   folder (`%LOCALAPPDATA%\garyttierney\me3\config\profiles`, or the
//!   `profile_dir` of its me3.toml), and puts two profiles there, marked as
//!   ours, so `me3 launch -p wayfarers-codex` works;
//! - points the co-op profile at Seamless Co-op's `ersc.dll` in the game
//!   folder, if it is there;
//! - on an update, keeps the mods the player added to those profiles, in
//!   its folder and in me3's (see profile.rs).
//!
//! It reads Steam's registry entries and files and never changes them, nor
//! the game folder, nor me3's own settings. Running it again is safe.
//! `--uninstall` removes the mod, the built maps and walking paths and keeps routes,
//! markers, settings and paired devices.

mod profile;
mod steam;

#[cfg(windows)]
mod win;

#[cfg(not(windows))]
fn main() {
    eprintln!("install.exe is the Windows installer; on Linux use install.sh.");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pause = !args.iter().any(|a| a == "--no-pause") && win::own_console();
    let code = match app::Options::parse(&args) {
        Ok(Some(o)) => app::run(&o),
        Ok(None) => {
            print!("{}", app::HELP);
            0
        }
        Err(e) => {
            eprintln!("install.exe: {e} (see install.exe --help)");
            1
        }
    };
    if pause {
        println!();
        println!("Press Enter to close this window.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    std::process::exit(code);
}

#[cfg(windows)]
mod app {
    use std::path::{Path, PathBuf};

    use crate::profile::{self, put};
    use crate::steam::{self, ME3_TESTED};
    use crate::win;

    pub const HELP: &str = "\
Wayfarer’s Codex installer for Windows (Steam + me3).

  install.exe                    install or update, then check the setup
  install.exe --uninstall        remove the mod, keep routes, markers, pairings
  install.exe --dir <folder>     install somewhere else than the default
                                 %LOCALAPPDATA%\\WayfarersCodex
  install.exe --steam-dir <folder>  Steam's folder, if it is not found
  install.exe --no-pause         do not wait for Enter at the end

It never needs admin rights and never changes Steam, the game folder or
me3's settings. Running it again is safe: it updates the mod and keeps your
data.
";

    const FILES: &[&str] = &[
        "wayfarers_codex.dll",
        "wayfarers-codex.me3",
        "wayfarers-codex-coop.me3",
        "README.md",
        "MANUAL.md",
        "LICENSE-MIT",
        "LICENSE-APACHE",
        "THIRD-PARTY-NOTICES.txt",
        "install.exe",
    ];
    const DATA: &str = "wayfarers_codex";
    const PROFILES: &[&str] = &["wayfarers-codex.me3", "wayfarers-codex-coop.me3"];
    /// The release's profiles, for when the folder's may hold the player's
    /// entries (the installer run from the install folder).
    const SHIPPED: &[&str] = &[
        include_str!("../../../dist/wayfarers-codex.me3"),
        include_str!("../../../dist/wayfarers-codex-coop.me3"),
    ];
    const PORT: u16 = 47811;

    pub struct Options {
        dir: Option<PathBuf>,
        steam_dir: Option<PathBuf>,
        uninstall: bool,
    }

    impl Options {
        /// `None`: help was asked for.
        pub fn parse(args: &[String]) -> Result<Option<Options>, String> {
            let mut o = Options {
                dir: None,
                steam_dir: None,
                uninstall: false,
            };
            let mut it = args.iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--dir" => o.dir = Some(it.next().ok_or("--dir needs a folder")?.into()),
                    "--steam-dir" => {
                        o.steam_dir = Some(it.next().ok_or("--steam-dir needs a folder")?.into())
                    }
                    "--uninstall" => o.uninstall = true,
                    "--no-pause" => {}
                    "-h" | "--help" | "/?" => return Ok(None),
                    other => return Err(format!("unknown option {other}")),
                }
            }
            Ok(Some(o))
        }
    }

    struct Report {
        problems: u32,
        /// What to say about the profiles at the end.
        notices: Vec<profile::Notice>,
    }

    impl Report {
        fn ok(&self, s: &str) {
            println!("  OK       {s}");
        }
        fn note(&self, s: &str) {
            println!("  NOTE     {s}");
        }
        fn missing(&mut self, s: &str) {
            println!("  MISSING  {s}");
            self.problems += 1;
        }
        fn hint(&self, lines: &[&str]) {
            for l in lines {
                println!("           {l}");
            }
        }
    }

    fn absolute(p: &Path) -> PathBuf {
        std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
    }

    fn default_dir() -> Option<PathBuf> {
        win::local_app_data().map(|d| d.join("WayfarersCodex"))
    }

    /// Writes one of our profiles with the player's entries of the one it
    /// replaces (see profile.rs) and says what it kept. False if it could
    /// not be written; the old one is then as it was.
    fn put_profile(
        r: &mut Report,
        target: &Path,
        new: &[u8],
        replace: bool,
        coop: bool,
        data: Option<&Path>,
    ) -> bool {
        match profile::install(target, new, replace, coop, data) {
            Ok(done) => {
                if !done.restored.is_empty() {
                    r.ok(&format!(
                        "{}: put back your own entries, which the unpacked zip had replaced: {}",
                        target.display(),
                        done.restored.join(" ")
                    ));
                }
                if !done.kept.is_empty() {
                    r.ok(&format!(
                        "{}: kept your own entries: {}",
                        target.display(),
                        done.kept.join(" ")
                    ));
                }
                r.notices.extend(done.notices);
                true
            }
            Err(e) => {
                r.note(&format!("could not write {} ({e}).", target.display()));
                false
            }
        }
    }

    /// Folders under which the player should not install: Program Files
    /// (needs admin rights; the game could not write its data there) and
    /// OneDrive (synced; files can be "online only").
    fn risky_place(dir: &Path) -> Option<&'static str> {
        let lower = |p: &Path| p.to_string_lossy().to_lowercase();
        let d = lower(dir);
        let under = |var: &str| {
            std::env::var_os(var)
                .map(|v| lower(Path::new(&v)))
                .is_some_and(|v| !v.is_empty() && d.starts_with(&v))
        };
        if under("ProgramFiles") || under("ProgramFiles(x86)") || under("ProgramW6432") {
            Some("Program Files")
        } else if under("OneDrive") || under("OneDriveConsumer") || under("OneDriveCommercial") {
            Some("OneDrive")
        } else {
            None
        }
    }

    pub fn run(o: &Options) -> i32 {
        let Some(dir) = o.dir.as_deref().map(absolute).or_else(default_dir) else {
            eprintln!(
                "install.exe: your local application data folder was not found; give a folder with --dir"
            );
            return 1;
        };
        if o.uninstall {
            return uninstall(&dir);
        }
        install(o, &dir)
    }

    fn me3_profile_folder(me3_install: Option<&Path>) -> Option<PathBuf> {
        let local = win::local_app_data()?;
        let config = local.join("garyttierney").join("me3").join("config");
        // me3 reads its install folder's config first, then the user's:
        // the later one wins.
        let mut dir = None;
        for toml in [
            me3_install.map(|d| d.join("config").join("me3.toml")),
            Some(config.join("me3.toml")),
        ]
        .into_iter()
        .flatten()
        {
            if let Some(p) = std::fs::read_to_string(&toml)
                .ok()
                .as_deref()
                .and_then(steam::me3_profile_dir)
            {
                dir = Some(PathBuf::from(p));
            }
        }
        Some(dir.unwrap_or_else(|| config.join("profiles")))
    }

    /// me3: its installer's registry entry, `PATH`, its default folder.
    fn find_me3() -> Option<(PathBuf, Option<PathBuf>)> {
        if let Some(d) = win::reg_string(win::HKCU, r"Software\garyttierney\me3", "Install_Dir") {
            let d = PathBuf::from(d);
            let exe = d.join("bin").join("me3.exe");
            if exe.is_file() {
                return Some((exe, Some(d)));
            }
        }
        if let Some(path) = std::env::var_os("PATH") {
            for p in std::env::split_paths(&path) {
                let exe = p.join("me3.exe");
                if exe.is_file() {
                    let install = p
                        .parent()
                        .filter(|_| p.ends_with("bin"))
                        .map(Path::to_path_buf);
                    return Some((exe, install));
                }
            }
        }
        let d = win::local_app_data()?
            .join("Programs")
            .join("garyttierney")
            .join("me3");
        let exe = d.join("bin").join("me3.exe");
        exe.is_file().then_some((exe, Some(d)))
    }

    fn writable(dir: &Path) -> Result<(), String> {
        codex_core::store::writable(dir)
    }

    fn install(o: &Options, dir: &Path) -> i32 {
        println!("Wayfarer’s Codex installer");
        println!();
        let src = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        for f in FILES {
            if !src.join(f).is_file() {
                eprintln!(
                    "install.exe: {f} is missing next to install.exe; unpack the whole release zip and run install.exe from there."
                );
                return 1;
            }
        }
        if let Some(place) = risky_place(dir) {
            eprintln!(
                "install.exe: {} is in {place}. Choose a folder of your own (the default is %LOCALAPPDATA%\\WayfarersCodex):",
                dir.display()
            );
            eprintln!(
                "  {}",
                if place == "OneDrive" {
                    "OneDrive syncs it and can keep files online only, so the game may not find the mod or save routes."
                } else {
                    "the game cannot write its map, routes and markers there without admin rights."
                }
            );
            return 1;
        }
        if let Err(e) = writable(&dir.join(DATA)) {
            eprintln!(
                "install.exe: cannot write to {} ({e}). Choose another folder with --dir.",
                dir.display()
            );
            return 1;
        }
        let same =
            absolute(&src).to_string_lossy().to_lowercase() == dir.to_string_lossy().to_lowercase();
        if !same {
            // The two profiles keep the player's entries: below.
            for f in FILES.iter().filter(|f| !PROFILES.contains(f)) {
                let copied = std::fs::read(src.join(f)).and_then(|b| put(&dir.join(f), &b));
                if let Err(e) = copied {
                    eprintln!("install.exe: cannot write {} ({e}).", dir.join(f).display());
                    if *f == "wayfarers_codex.dll" {
                        eprintln!(
                            "  Is Elden Ring running with the mod? Close the game and run install.exe again."
                        );
                    }
                    return 1;
                }
            }
        }
        println!("Installed to {}", dir.display());
        println!(
            "  data folder (map, routes, markers, settings): {}",
            dir.join(DATA).display()
        );
        println!();
        println!("Checking your setup:");
        let mut r = Report {
            problems: 0,
            notices: Vec::new(),
        };
        // The release's own profile; from the install folder itself it is
        // the folder's file, which stays.
        let plain = src.join(PROFILES[0]);
        let template = match std::fs::read(&plain) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("install.exe: cannot read {} ({e}).", plain.display());
                return 1;
            }
        };
        let data = dir.join(DATA);
        if !put_profile(
            &mut r,
            &dir.join(PROFILES[0]),
            &template,
            !same,
            false,
            Some(&data),
        ) {
            return 1;
        }

        // Steam and the game.
        let steam = o
            .steam_dir
            .as_deref()
            .map(absolute)
            .or_else(win::steam_dir)
            .filter(|d| d.join("steamapps").is_dir());
        let mut game = None;
        match &steam {
            None => {
                r.missing("Steam was not found.");
                r.hint(&["Install Steam and Elden Ring, or give Steam's folder: install.exe --steam-dir <folder>"]);
            }
            Some(steam) => {
                let vdf =
                    std::fs::read_to_string(steam.join("steamapps").join("libraryfolders.vdf"))
                        .ok();
                let libs = steam::libraries(steam, vdf.as_deref());
                game = libs
                    .iter()
                    .find_map(|l| steam::game_in_library(l, |p| std::fs::read_to_string(p).ok()));
                match &game {
                    Some(g) => r.ok(&format!("Elden Ring: {}", g.display())),
                    None => {
                        r.missing(&format!(
                            "Elden Ring was not found in your Steam library folders ({} searched).",
                            libs.len()
                        ));
                        r.hint(&["Install it with Steam (and start it once), then run install.exe again."]);
                    }
                }
            }
        }
        if let Some(g) = &game {
            let supported = steam::supported_versions();
            match std::fs::read(g.join("Game").join("eldenring.exe")).ok().as_deref().and_then(steam::exe_version) {
                None => r.note("The game's version could not be read; the map page will say if it is not supported."),
                Some(v) if supported.contains(&v.as_str()) => {
                    r.ok(&format!("Game version {v} (eldenring.exe) is supported."))
                }
                Some(v) => {
                    r.missing(&format!(
                        "Game version {v} (eldenring.exe) is not supported by this release (supported: {}).",
                        supported.join(" ")
                    ));
                    r.hint(&[
                        "The game still runs with the mod, but the map page shows \"unsupported game version\"",
                        "and no live position. Look for a Wayfarer’s Codex release for this game version.",
                    ]);
                }
            }
        }

        // me3 and its profile folder.
        let me3 = find_me3();
        let mut me3_named = false;
        match &me3 {
            None => {
                r.missing("me3 (the mod loader) is not installed.");
                r.hint(&[
                    "Install it as its documentation describes: https://me3.help/",
                    "(Windows: me3_installer.exe from its releases page). Then run install.exe again.",
                ]);
            }
            Some((exe, install)) => {
                match win::run_version(exe).as_deref().and_then(steam::me3_version) {
                    None => r.note(&format!("me3 found at {}, but it did not say its version.", exe.display())),
                    Some(v) if v >= ME3_TESTED => r.ok(&format!("me3 {}.{}.{}: {}", v.0, v.1, v.2, exe.display())),
                    Some(v) => r.note(&format!(
                        "me3 {}.{}.{} is older than the version this release was tested with ({}.{}.{}); update it if the game does not start.",
                        v.0, v.1, v.2, ME3_TESTED.0, ME3_TESTED.1, ME3_TESTED.2
                    )),
                }
                me3_named = profiles_in_me3(
                    &mut r,
                    install.as_deref(),
                    (!same).then_some(src.as_path()),
                    dir,
                    game.as_deref(),
                );
            }
        }

        // Seamless Co-op.
        let ersc = game
            .as_ref()
            .map(|g| g.join("Game").join("SeamlessCoop").join("ersc.dll"))
            .filter(|p| p.is_file());
        let template = std::fs::read_to_string(src.join(PROFILES[1])).unwrap_or_default();
        put_profile(
            &mut r,
            &dir.join(PROFILES[1]),
            steam::coop_profile(&template, ersc.as_deref()).as_bytes(),
            !same,
            true,
            Some(&data),
        );
        match &ersc {
            Some(_) => {
                r.ok("Seamless Co-op found in the game folder; wayfarers-codex-coop.me3 loads it.")
            }
            None => {
                r.note("Seamless Co-op is not in the game folder (Game\\SeamlessCoop\\ersc.dll). For co-op, install it");
                r.hint(&[&format!(
                    "there and run install.exe again, or put its SeamlessCoop folder into {}.",
                    dir.display()
                )]);
            }
        }

        // How to start.
        println!();
        println!("Start Elden Ring with the mod (Steam must be running; play offline):");
        println!("  double-click wayfarers-codex.me3 in {}", dir.display());
        if me3_named {
            println!("  or in a terminal: me3 launch --auto-detect -p wayfarers-codex");
        } else {
            println!(
                "  or in a terminal: me3 launch --auto-detect -p \"{}\"",
                dir.join("wayfarers-codex.me3").display()
            );
        }
        println!("With Seamless Co-op: wayfarers-codex-coop.me3 the same way.");
        println!("Then open http://localhost:{PORT} in a browser. The first start builds the map");
        println!("from your game files (a few seconds).");
        println!();
        println!("Phones and tablets: when you switch LAN access on (Devices tab), Windows asks");
        println!("whether ELDEN RING may use the network. Allow it for private networks.");
        println!();
        println!(
            "Uninstall: \"{}\" --uninstall",
            dir.join("install.exe").display()
        );
        println!(
            "  (keeps your routes, markers and paired devices in {})",
            dir.join(DATA).display()
        );
        println!();
        if !r.notices.is_empty() {
            println!("Your me3 profiles:");
            for line in r.notices.iter().flat_map(profile::Notice::lines) {
                println!("{line}");
            }
            println!();
        }
        if r.problems > 0 {
            println!("Not ready yet: fix what is marked MISSING above and run install.exe again.");
            return 2;
        }
        println!("Ready.");
        0
    }

    /// Our two profiles in me3's profile folder, with absolute paths, so
    /// `me3 launch -p wayfarers-codex` works. A file of the same name that
    /// is not ours is left alone. True if `-p wayfarers-codex` works.
    fn profiles_in_me3(
        r: &mut Report,
        me3_install: Option<&Path>,
        src: Option<&Path>,
        dir: &Path,
        game: Option<&Path>,
    ) -> bool {
        let Some(folder) = me3_profile_folder(me3_install) else {
            return false;
        };
        let ersc = game
            .map(|g| g.join("Game").join("SeamlessCoop").join("ersc.dll"))
            .filter(|p| p.is_file());
        let mut ok = true;
        for (i, name) in PROFILES.iter().enumerate() {
            let coop = i == 1;
            let target = folder.join(name);
            if std::fs::read(&target).is_ok_and(|t| !steam::is_ours(&t)) {
                r.note(&format!("{} is not ours; left as it is.", target.display()));
                ok = false;
                continue;
            }
            // Made from the release's profile, never from the folder's own
            // file: that holds its own entries of the player's.
            let template = match src {
                Some(src) => std::fs::read_to_string(src.join(name)).unwrap_or_default(),
                None => SHIPPED[i].to_string(),
            };
            let text = steam::me3_folder_profile(&template, dir, ersc.as_deref());
            if let Err(e) = std::fs::create_dir_all(&folder) {
                r.note(&format!("cannot create {} ({e}).", folder.display()));
                return false;
            }
            ok &= put_profile(r, &target, text.as_bytes(), true, coop, None);
        }
        if ok {
            r.ok(&format!(
                "me3 profiles wayfarers-codex and wayfarers-codex-coop in {}",
                folder.display()
            ));
        }
        ok
    }

    fn uninstall(dir: &Path) -> i32 {
        if !dir.join("wayfarers_codex.dll").is_file() && !dir.join("wayfarers-codex.me3").is_file()
        {
            println!(
                "Wayfarer’s Codex is not installed in {} (nothing removed).",
                dir.display()
            );
            return 0;
        }
        let me = std::env::current_exe().ok().map(|e| absolute(&e));
        let mut kept_self = false;
        let mut failed = Vec::new();
        for f in FILES.iter().copied().chain(["wayfarers_codex.log"]) {
            let p = dir.join(f);
            if !p.exists() {
                continue;
            }
            if me.as_deref().is_some_and(|m| {
                m.to_string_lossy()
                    .eq_ignore_ascii_case(&p.to_string_lossy())
            }) {
                // Windows does not let a running program delete itself.
                kept_self = true;
                continue;
            }
            if let Err(e) = std::fs::remove_file(&p) {
                failed.push(format!("{} ({e})", p.display()));
            }
        }
        // The maps, the walking paths, the dungeons' floor plans and the icons
        // are made from your game files and are rebuilt on the next start.
        for d in [
            "map",
            "map.partial",
            "map-underground",
            "map-underground.partial",
            "map-dlc",
            "map-dlc.partial",
            "paths",
            "paths.partial",
            "dungeons",
            "dungeons.partial",
            "icons",
            "symbols",
            "symbols.partial",
            // The copies of the mods added to the profiles go with the
            // profiles.
            codex_core::profile::RECORD_DIR,
        ] {
            let p = dir.join(DATA).join(d);
            if p.exists()
                && let Err(e) = std::fs::remove_dir_all(&p)
            {
                failed.push(format!("{} ({e})", p.display()));
            }
        }
        // So is the item list.
        // And the places and the details.
        for f in [
            "items.json",
            "items.json.partial",
            "details.json",
            "details.json.partial",
            "places.json",
            "places.json.partial",
            "quests.json",
            "quests.json.partial",
        ] {
            let p = dir.join(DATA).join(f);
            if p.exists()
                && let Err(e) = std::fs::remove_file(&p)
            {
                failed.push(format!("{} ({e})", p.display()));
            }
        }
        // Our profiles in me3's profile folder (only files we wrote).
        let me3_install = win::reg_string(win::HKCU, r"Software\garyttierney\me3", "Install_Dir")
            .map(PathBuf::from);
        if let Some(folder) = me3_profile_folder(me3_install.as_deref()) {
            for name in PROFILES {
                let p = folder.join(name);
                if std::fs::read_to_string(&p).is_ok_and(|t| {
                    steam::is_ours(t.as_bytes()) && t.contains(&dir.display().to_string())
                }) {
                    match std::fs::remove_file(&p) {
                        Ok(()) => println!("Removed {}", p.display()),
                        Err(e) => failed.push(format!("{} ({e})", p.display())),
                    }
                }
            }
        }
        if !failed.is_empty() {
            println!("Could not remove (is Elden Ring still running?):");
            for f in &failed {
                println!("  {f}");
            }
            return 1;
        }
        println!("Removed Wayfarer’s Codex from {}.", dir.display());
        let data = dir.join(DATA);
        let has_data = std::fs::read_dir(&data).is_ok_and(|mut d| d.next().is_some());
        if has_data {
            println!("Kept your routes, markers, settings and paired devices in");
            println!("  {}", data.display());
            println!("Delete that folder too if you do not want them any more.");
        } else {
            let _ = std::fs::remove_dir(&data);
        }
        if kept_self {
            println!(
                "install.exe itself stays (a running program cannot delete itself); delete {} when it has closed.",
                dir.join("install.exe").display()
            );
        } else if !has_data {
            let _ = std::fs::remove_dir(dir);
        }
        0
    }
}
