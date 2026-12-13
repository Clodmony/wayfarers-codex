//! Reading Steam's and the game's files, and writing me3 profiles: the
//! parts of the installer that need no Windows API, so they are tested on
//! any system.

// Used by the Windows build only; tested everywhere.
#![cfg_attr(not(windows), allow(dead_code))]

use std::path::{Path, PathBuf};

use codex_core::game_version::SUPPORTED;

/// Elden Ring's Steam app id.
pub const APPID: u32 = 1245620;

/// The me3 version this release was tested with.
pub const ME3_TESTED: (u32, u32, u32) = (0, 13, 0);

/// First line of the me3 profiles the installer writes into me3's profile
/// folder: only files starting with it are replaced or removed.
pub const PROFILE_MARK: &str = "# Made by the Wayfarer's Codex installer (install.exe).";

/// The values of `"<key>"  "<value>"` lines in a Valve KeyValues text
/// (`libraryfolders.vdf`, `appmanifest_*.acf`), unescaped (`\\` and `\"`).
pub fn vdf_values(text: &str, key: &str) -> Vec<String> {
    let want = format!("\"{key}\"");
    text.lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix(&want)?;
            let value = rest.trim().strip_prefix('"')?.strip_suffix('"')?;
            let mut out = String::with_capacity(value.len());
            let mut chars = value.chars();
            while let Some(c) = chars.next() {
                if c == '\\' {
                    match chars.next() {
                        Some(n) => out.push(n),
                        None => out.push('\\'),
                    }
                } else {
                    out.push(c);
                }
            }
            Some(out)
        })
        .collect()
}

/// Steam's library folders: Steam's own first, then those listed in
/// `steamapps\libraryfolders.vdf` (another drive, say), each once.
pub fn libraries(steam: &Path, libraryfolders: Option<&str>) -> Vec<PathBuf> {
    let mut out = vec![steam.to_path_buf()];
    for p in libraryfolders.map_or_else(Vec::new, |t| vdf_values(t, "path")) {
        let p = PathBuf::from(windows_path(&p));
        let key = |q: &Path| {
            q.to_string_lossy()
                .to_lowercase()
                .trim_end_matches(['\\', '/'])
                .to_string()
        };
        match out.iter().position(|q| key(q) == key(&p)) {
            // Steam's own folder as the file spells it (the registry has
            // it in lower case).
            Some(0) => out[0] = p,
            Some(_) => {}
            None => out.push(p),
        }
    }
    out
}

/// Steam writes some paths with forward slashes (`c:/program files
/// (x86)/steam` in the registry); Windows takes both, the player reads
/// backslashes.
pub fn windows_path(p: &str) -> String {
    if cfg!(windows) {
        p.replace('/', "\\")
    } else {
        p.to_string()
    }
}

/// The game folder in a library, from its app manifest.
pub fn game_in_library(lib: &Path, read: impl Fn(&Path) -> Option<String>) -> Option<PathBuf> {
    let steamapps = lib.join("steamapps");
    let acf = read(&steamapps.join(format!("appmanifest_{APPID}.acf")))?;
    let dir = vdf_values(&acf, "installdir")
        .into_iter()
        .next()
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| "ELDEN RING".into());
    let game = steamapps.join("common").join(dir);
    game.join("Game")
        .join("eldenring.exe")
        .is_file()
        .then_some(game)
}

/// The product version in an executable's version resource (its fixed
/// part, found by its signature), e.g. `2.7.2.0`.
pub fn exe_version(data: &[u8]) -> Option<String> {
    let sig = 0xFEEF04BDu32.to_le_bytes();
    let i = data.windows(4).rposition(|w| w == sig)?;
    let word = |o: usize| -> Option<u32> {
        Some(u32::from_le_bytes(
            data.get(i + o..i + o + 4)?.try_into().ok()?,
        ))
    };
    let (ms, ls) = (word(16)?, word(20)?);
    Some(format!(
        "{}.{}.{}.{}",
        ms >> 16,
        ms & 0xFFFF,
        ls >> 16,
        ls & 0xFFFF
    ))
}

/// The supported game versions, as `install.sh` and the page list them.
pub fn supported_versions() -> Vec<&'static str> {
    SUPPORTED.iter().map(|s| s.version).collect()
}

/// `me3 0.13.0` → (0, 13, 0).
pub fn me3_version(output: &str) -> Option<(u32, u32, u32)> {
    output.split_whitespace().find_map(|w| {
        let w = w.trim_start_matches('v');
        let mut n = w.split('.').map(|p| p.parse::<u32>().ok());
        let (a, b) = (n.next()??, n.next()??);
        Some((a, b, n.next().flatten().unwrap_or(0)))
    })
}

/// A TOML basic string: backslashes and quotes escaped, control
/// characters as `\uXXXX`; anything else (any language) as it is.
pub fn toml_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The `profile_dir` set in an me3.toml, if any.
pub fn me3_profile_dir(toml: &str) -> Option<String> {
    toml.lines().find_map(|line| {
        let (k, v) = line.split_once('=')?;
        if k.trim() != "profile_dir" {
            return None;
        }
        let v = v.trim();
        if let Some(lit) = v.strip_prefix('\'').and_then(|v| v.split_once('\'')) {
            return Some(lit.0.to_string());
        }
        let basic = v.strip_prefix('"')?;
        let mut out = String::new();
        let mut chars = basic.chars();
        while let Some(c) = chars.next() {
            match c {
                '"' => return Some(out),
                '\\' => match chars.next()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
        None
    })
}

/// A profile with each `path = ...` line of a `[[natives]]` table set to
/// `new(old path)`, a TOML value (`None` keeps the line).
pub fn set_native_paths(template: &str, new: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut prev = "";
    for line in template.lines() {
        if prev.trim() == "[[natives]]"
            && let Some(old) = line.trim().strip_prefix("path = ")
            && let Some(value) = new(&toml_value(old))
        {
            out.push_str(&format!("path = {value}\n"));
        } else {
            out.push_str(line);
            out.push('\n');
        }
        prev = line;
    }
    out
}

/// A TOML string value (`'literal'` or `"basic"`), read back.
fn toml_value(v: &str) -> String {
    let v = v.trim();
    if let Some(lit) = v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        return lit.to_string();
    }
    let basic = v
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(v);
    let mut out = String::new();
    let mut chars = basic.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('u') => {
                    let hex: String = chars.by_ref().take(4).collect();
                    out.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
                }
                Some(n) => out.push(n),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn is_ersc(path: &str) -> bool {
    path.replace('\\', "/")
        .to_lowercase()
        .ends_with("seamlesscoop/ersc.dll")
}

/// The co-op profile in the install folder: Seamless Co-op's DLL from the
/// game folder if it is there, else `SeamlessCoop/ersc.dll` next to the
/// profile as shipped. Works on the shipped profile and on one written
/// before.
pub fn coop_profile(template: &str, ersc: Option<&Path>) -> String {
    set_native_paths(template, |old| {
        is_ersc(old).then(|| match ersc {
            Some(p) => toml_str(&p.display().to_string()),
            None => "'SeamlessCoop/ersc.dll'".into(),
        })
    })
}

/// A profile for me3's profile folder: every DLL by its absolute path,
/// marked as ours.
pub fn me3_folder_profile(template: &str, dir: &Path, ersc: Option<&Path>) -> String {
    let body = set_native_paths(template, |old| {
        let path = match ersc {
            Some(p) if is_ersc(old) => p.to_path_buf(),
            _ if is_ersc(old) => dir.join("SeamlessCoop").join("ersc.dll"),
            _ => old
                .split('/')
                .fold(dir.to_path_buf(), |p, part| p.join(part)),
        };
        Some(toml_str(&path.display().to_string()))
    });
    format!(
        "{PROFILE_MARK}\n# The mod is in {}; run install.exe --uninstall there to remove it and this file.\n{body}",
        dir.display()
    )
}

/// Whether an existing file in me3's profile folder is one of ours (also
/// after an editor gave it a byte order mark).
pub fn is_ours(bytes: &[u8]) -> bool {
    bytes
        .strip_prefix(b"\xef\xbb\xbf")
        .unwrap_or(bytes)
        .starts_with(PROFILE_MARK.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_library_folders() {
        let vdf = r#""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"apps" { "228980" "1" }
	}
	"1"
	{
		"path"		"D:\\Spiele\\Zoë's \"Steam\" Library"
	}
}"#;
        assert_eq!(
            vdf_values(vdf, "path"),
            [
                r"C:\Program Files (x86)\Steam",
                r#"D:\Spiele\Zoë's "Steam" Library"#
            ]
        );
        let libs = libraries(Path::new(r"c:\program files (x86)\steam"), Some(vdf));
        assert_eq!(libs.len(), 2, "Steam's own folder once: {libs:?}");
        assert_eq!(libs[0], Path::new(r"C:\Program Files (x86)\Steam"));
        assert!(vdf_values("\"installdir\"\t\t\"ELDEN RING\"", "installdir") == ["ELDEN RING"]);
    }

    #[test]
    fn reads_exe_version() {
        let mut exe = b"MZ".to_vec();
        exe.extend([0u8; 300]);
        let fixed = [
            0xFEEF04BDu32,
            0x10000,
            0x20007,
            0x20000,
            0x20007,
            0x20000,
            0x3F,
            0,
        ];
        exe.extend(fixed.iter().flat_map(|w| w.to_le_bytes()));
        exe.extend([0u8; 64]);
        assert_eq!(exe_version(&exe).as_deref(), Some("2.7.2.0"));
        assert_eq!(exe_version(b"MZ no resource"), None);
        assert!(supported_versions().contains(&"2.7.2.0"));
    }

    #[test]
    fn reads_me3_version() {
        assert_eq!(me3_version("me3 0.13.0\n"), Some((0, 13, 0)));
        assert_eq!(me3_version("me3 v0.12"), Some((0, 12, 0)));
        assert_eq!(me3_version("error"), None);
        assert!(me3_version("me3 0.12.1").unwrap() < ME3_TESTED);
    }

    #[test]
    fn profile_dir_from_me3_toml() {
        assert_eq!(me3_profile_dir("crash_reporting = true\n"), None);
        assert_eq!(
            me3_profile_dir("profile_dir = 'D:\\me3 profiles'\n").as_deref(),
            Some(r"D:\me3 profiles")
        );
        assert_eq!(
            me3_profile_dir("profile_dir = \"D:\\\\Zoë\\\\profiles\" # mine\n").as_deref(),
            Some(r"D:\Zoë\profiles")
        );
    }

    const COOP: &str = "profileVersion = \"v1\"\n\n[[supports]]\ngame = \"eldenring\"\n\n[[natives]]\npath = 'SeamlessCoop/ersc.dll'\n\n[[natives]]\npath = 'wayfarers_codex.dll'\n";

    #[test]
    fn writes_profiles() {
        let ersc = Path::new("/games/ELDEN RING/Game/SeamlessCoop/ersc.dll");
        let coop = coop_profile(COOP, Some(ersc));
        assert!(
            coop.contains("path = \"/games/ELDEN RING/Game/SeamlessCoop/ersc.dll\"\n"),
            "{coop}"
        );
        assert!(coop.contains("path = 'wayfarers_codex.dll'\n"), "{coop}");
        assert_eq!(coop_profile(COOP, None), COOP);
        // Again on the written one: the same; without ersc: back to shipped.
        assert_eq!(coop_profile(&coop, Some(ersc)), coop);
        assert_eq!(coop_profile(&coop, None), COOP);

        let dir = Path::new("/users/Zoë \"Z\" O'Neil/WayfarersCodex");
        let p = me3_folder_profile(COOP, dir, None);
        assert!(is_ours(p.as_bytes()));
        assert!(
            p.contains(r#"path = "/users/Zoë \"Z\" O'Neil/WayfarersCodex/SeamlessCoop/ersc.dll""#),
            "{p}"
        );
        let from_written = me3_folder_profile(&coop, dir, Some(ersc));
        assert!(from_written.contains("path = \"/games/ELDEN RING/Game/SeamlessCoop/ersc.dll\"\n"));
        assert!(
            p.contains(r#"path = "/users/Zoë \"Z\" O'Neil/WayfarersCodex/wayfarers_codex.dll""#),
            "{p}"
        );
        assert!(!is_ours(COOP.as_bytes()));
        assert_eq!(toml_str("a\\b\u{1}"), "\"a\\\\b\\u0001\"");
    }
}
