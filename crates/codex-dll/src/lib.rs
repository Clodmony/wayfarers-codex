//! Wayfarer’s Codex: the DLL loaded into Elden Ring by a mod loader.
//!
//! Everything that does not need the game lives in `codex-core`; this crate
//! only reads the game and starts the server. It never panics into the game:
//! all per-frame work runs under `catch_unwind`.

/// The page, embedded so the DLL is a single file.
pub use codex_core::web::PAGE as ASSETS;

/// Port of the local web server.
pub const PORT: u16 = 47811;

/// In every build with the scripted tests' code, so `scripts/check-release.py`
/// can refuse to pack one.
#[cfg(feature = "game-tests")]
pub const TEST_BUILD: &str = "wayfarers_codex_TEST_BUILD";

#[cfg(feature = "game-tests")]
/// Test flag next to the DLL (never in a player install): another port, so
/// scripted runs of several games at once do not share 47811.
pub const PORT_FLAG: &str = "wayfarers_codex_port.txt";

#[cfg(feature = "game-tests")]
/// The port to serve on: the test flag's number when it holds a valid
/// port, else [`PORT`].
pub fn port_from_flag(flag: Option<&str>) -> u16 {
    flag.and_then(|s| s.trim().parse::<u16>().ok())
        .filter(|&p| p >= 1024)
        .unwrap_or(PORT)
}

#[cfg(all(test, feature = "game-tests"))]
mod tests {
    use super::*;

    #[test]
    fn port_flag() {
        assert_eq!(port_from_flag(None), PORT);
        assert_eq!(port_from_flag(Some("47831\n")), 47831);
        assert_eq!(port_from_flag(Some("80")), PORT);
        assert_eq!(port_from_flag(Some("x")), PORT);
        assert_eq!(port_from_flag(Some("70000")), PORT);
    }
}

#[cfg(windows)]
mod character;
#[cfg(windows)]
mod coop;

#[cfg(windows)]
mod game;

#[cfg(all(windows, feature = "game-tests"))]
mod autoload;

#[cfg(windows)]
mod travel;

#[cfg(all(windows, feature = "game-tests"))]
mod warp;

#[cfg(all(windows, feature = "game-tests"))]
mod frame_test;

#[cfg(windows)]
mod fx;

#[cfg(windows)]
mod guide;

#[cfg(all(windows, feature = "game-tests"))]
mod guide_test;

#[cfg(windows)]
mod map;

#[cfg(windows)]
mod version;

#[cfg(windows)]
mod items;

#[cfg(windows)]
mod geom;

#[cfg(all(windows, feature = "game-tests"))]
mod gather_test;

#[cfg(windows)]
mod texts;

#[cfg(windows)]
mod mods;

#[cfg(windows)]
mod death;
#[cfg(all(windows, feature = "game-tests"))]
mod defeat_test;
#[cfg(all(windows, feature = "game-tests"))]
mod kill_test;
#[cfg(windows)]
mod kills;
#[cfg(windows)]
mod logbook;
#[cfg(windows)]
mod lookup;
#[cfg(all(windows, feature = "game-tests"))]
mod pickup;

/// Public for the scratch tools, like [`params`].
#[cfg(windows)]
pub mod places;
#[cfg(windows)]
mod quests;
#[cfg(windows)]
mod world;

/// Public for the scratch tools, like [`params`].
#[cfg(windows)]
pub mod details;

/// The item build's params from the game's memory (public for the scratch
/// tools that check the build outside the game).
#[cfg(windows)]
pub mod params;
