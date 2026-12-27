//! Which Elden Ring executables this release can read.
//!
//! fromsoftware-rs finds some of what the mod uses by scanning the game's
//! own reflection data, which survives most patches, but other parts
//! (registering the per-frame task, waiting for the game to start, the
//! warp used by the test runs) use fixed addresses that it keeps per game
//! version. A new patch moves them. So before the DLL touches anything in
//! the game, it reads the version of `eldenring.exe` (its version resource,
//! the same number fromsoftware-rs goes by) and compares it with the list
//! below. If the version is not on it, the mod stays passive: no frame task,
//! no reads of game memory, the page says "unsupported game version" with
//! the version found and the supported ones, and the game runs as without
//! the mod.
//!
//! Keep [`SUPPORTED`] equal to the versions the pinned fromsoftware-rs has
//! addresses for (`eldenring/src/rva.rs`); `scripts/verify.sh` checks it.

use serde::Serialize;

/// Language ids of the executable's version resource.
pub const LANG_EN: u16 = 0x0009;
pub const LANG_JP: u16 = 0x0011;

/// A game executable this release supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Supported {
    /// Product version of `eldenring.exe`.
    pub version: &'static str,
    pub language: u16,
    /// The edition, as players know it.
    pub edition: &'static str,
}

/// The executables the pinned fromsoftware-rs has addresses for.
pub const SUPPORTED: &[Supported] = &[
    Supported {
        version: "2.7.2.0",
        language: LANG_EN,
        edition: "worldwide",
    },
    Supported {
        version: "2.7.2.1",
        language: LANG_JP,
        edition: "Japan",
    },
];

/// What the executable says about itself (its version resource).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExeInfo {
    pub product: String,
    /// Product version, e.g. `2.7.2.0`.
    pub version: String,
    /// Primary language id of the version resource.
    pub language: u16,
}

/// The result of the check, served at `/api/game` and shown on the page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct VersionCheck {
    pub supported: bool,
    /// The version found, e.g. `2.7.2.0 (worldwide)`, or `unknown`.
    pub found: String,
    /// The versions this release supports, in the same form.
    pub supported_versions: Vec<String>,
    /// Why the game is not supported, for the page and the log.
    pub reason: Option<String>,
    /// True if a test flag replaced the version read from the executable.
    pub simulated: bool,
}

fn edition(language: u16) -> &'static str {
    match language {
        LANG_EN => "worldwide",
        LANG_JP => "Japan",
        _ => "other edition",
    }
}

/// The supported versions, as the page shows them.
pub fn supported_list() -> Vec<String> {
    SUPPORTED
        .iter()
        .map(|s| format!("{} ({})", s.version, s.edition))
        .collect()
}

/// Lowercase letters and digits only: `ELDEN RING™` → `eldenring`.
fn normalize(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Whether a program is Elden Ring at all, in any version: its product name
/// says so, or its file name does (a renamed game still has the product name).
pub fn is_game(product: Option<&str>, file: Option<&str>) -> bool {
    product.is_some_and(|p| normalize(p) == "eldenring")
        || file.is_some_and(|f| normalize(f).starts_with("eldenring"))
}

/// Checks what the executable says. `read` is the version resource, or why
/// it could not be read. `simulated` replaces the version (test runs only).
pub fn check(read: Result<ExeInfo, String>, simulated: Option<&str>) -> VersionCheck {
    let unsupported = |found: String, reason: String| VersionCheck {
        supported: false,
        found,
        supported_versions: supported_list(),
        reason: Some(reason),
        simulated: simulated.is_some(),
    };
    let mut exe = match read {
        Ok(exe) => exe,
        Err(why) => {
            return unsupported(
                "unknown".into(),
                format!("the game's version could not be read: {why}"),
            );
        }
    };
    if let Some(v) = simulated {
        exe.version = v.trim().to_string();
    }
    let found = format!("{} ({})", exe.version, edition(exe.language));
    if normalize(&exe.product) != "eldenring" {
        return unsupported(
            found,
            format!(
                "the game's executable is \"{}\", not Elden Ring",
                exe.product
            ),
        );
    }
    let known = SUPPORTED
        .iter()
        .any(|s| s.version == exe.version && s.language == exe.language);
    if !known {
        return unsupported(
            found,
            "this release of Wayfarer’s Codex was made for another game version".into(),
        );
    }
    VersionCheck {
        supported: true,
        found,
        supported_versions: supported_list(),
        reason: None,
        simulated: simulated.is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_game_starts_the_mod() {
        assert!(is_game(Some("ELDEN RING™"), Some("eldenring.exe")));
        // Renamed for a launcher: the product name says it.
        assert!(is_game(
            Some("ELDEN RING™"),
            Some("start_protected_game.exe")
        ));
        // No readable resource: the file name does.
        assert!(is_game(None, Some("eldenring.exe")));
        assert!(!is_game(None, Some("rundll32.exe")));
        assert!(!is_game(
            Some("Microsoft® Windows® Operating System"),
            Some("rundll32.exe")
        ));
        assert!(!is_game(None, None));
    }

    fn exe(product: &str, version: &str, language: u16) -> Result<ExeInfo, String> {
        Ok(ExeInfo {
            product: product.into(),
            version: version.into(),
            language,
        })
    }

    #[test]
    fn current_versions_are_supported() {
        let c = check(exe("ELDEN RING™", "2.7.2.0", LANG_EN), None);
        assert!(c.supported, "{c:?}");
        assert_eq!(c.found, "2.7.2.0 (worldwide)");
        assert_eq!(c.reason, None);
        assert!(check(exe("ELDEN RING™", "2.7.2.1", LANG_JP), None).supported);
    }

    #[test]
    fn other_versions_are_not() {
        for (version, language) in [
            ("2.7.3.0", LANG_EN),
            ("2.6.1.0", LANG_EN),
            ("2.7.2.1", LANG_EN),
            ("2.7.2.0", LANG_JP),
            ("2.7.2.0", 0x0007),
            ("", LANG_EN),
        ] {
            let c = check(exe("ELDEN RING™", version, language), None);
            assert!(!c.supported, "{version} {language:#x}");
            assert!(c.reason.is_some());
            assert_eq!(c.supported_versions.len(), SUPPORTED.len());
        }
        let c = check(exe("ELDEN RING™", "2.8.0.0", LANG_EN), None);
        assert_eq!(c.found, "2.8.0.0 (worldwide)");
        assert_eq!(
            c.supported_versions,
            ["2.7.2.0 (worldwide)", "2.7.2.1 (Japan)"]
        );
    }

    #[test]
    fn other_games_and_unreadable_versions_are_not() {
        let c = check(exe("DARK SOULS™ III", "2.7.2.0", LANG_EN), None);
        assert!(!c.supported);
        assert!(c.reason.unwrap().contains("not Elden Ring"));
        let c = check(Err("no version resource".into()), None);
        assert!(!c.supported);
        assert_eq!(c.found, "unknown");
        assert!(c.reason.unwrap().contains("no version resource"));
    }

    #[test]
    fn a_simulated_version_replaces_the_real_one() {
        let c = check(exe("ELDEN RING™", "2.7.2.0", LANG_EN), Some("9.9.9.9\n"));
        assert!(!c.supported);
        assert!(c.simulated);
        assert_eq!(c.found, "9.9.9.9 (worldwide)");
        let c = check(exe("ELDEN RING™", "2.7.2.0", LANG_EN), Some("2.7.2.0"));
        assert!(c.supported && c.simulated);
    }

    #[test]
    fn serializes_for_the_page() {
        let json =
            serde_json::to_string(&check(exe("ELDEN RING", "3.0.0.0", LANG_EN), None)).unwrap();
        assert!(json.contains("\"supported\":false"));
        assert!(json.contains("\"found\":\"3.0.0.0 (worldwide)\""));
        assert!(json.contains("\"supported_versions\":[\"2.7.2.0 (worldwide)\""));
    }
}
