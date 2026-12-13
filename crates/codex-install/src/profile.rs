//! The player's own entries in our me3 profiles: an update writes the
//! release's profile and carries them over, or puts them back from the data
//! folder's copy when the zip already replaced the profile (see
//! `codex_core::profile`). The rules are those of `install.sh` (its
//! `player_entries`); both are tested against the cases in
//! `testdata/profiles`.

// Used by the Windows build only; tested everywhere.
#![cfg_attr(not(windows), allow(dead_code))]

use std::io;
use std::path::{Path, PathBuf};

pub use codex_core::profile::put;
use codex_core::profile::{self as core, player_entries};

/// A copy of an old profile, and what the player is to add again.
#[derive(Debug, PartialEq)]
pub struct Notice {
    /// The profile that was written.
    pub target: PathBuf,
    /// The old profile, and the copy kept of it.
    pub old: PathBuf,
    pub copy: PathBuf,
    pub what: String,
}

impl Notice {
    /// The lines `install.sh` prints for it.
    pub fn lines(&self) -> Vec<String> {
        let name = |p: &Path| {
            p.file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        };
        let mut out = vec![
            format!(
                "  NOTE     {}: not everything of yours in {} was carried over.",
                name(&self.target),
                name(&self.old)
            ),
            format!(
                "           Your old profile is kept as {}",
                self.copy.display()
            ),
            format!("           Add these again to {}:", self.target.display()),
        ];
        out.extend(self.what.lines().map(|l| format!("             {l}")));
        out
    }
}

/// What [`install`] did beside writing the profile.
#[derive(Debug, Default)]
pub struct Done {
    pub kept: Vec<String>,
    /// Entries put back from the data folder's copy.
    pub restored: Vec<String>,
    pub notices: Vec<Notice>,
}

/// Writes the profile `target`: `new`, then the player's entries of the
/// profile it replaces. `replace` is false when `target` already is the
/// release's own file (the installer run from the install folder). `data`:
/// the install's data folder, for the profiles there (not those in me3's
/// folder): a profile an unpacked zip emptied gets the player's entries
/// back from the copy kept there, and the copy follows what is written.
/// On an error `target` is as it was.
pub fn install(
    target: &Path,
    new: &[u8],
    replace: bool,
    coop: bool,
    data: Option<&Path>,
) -> io::Result<Done> {
    let folder = target.parent().unwrap_or(Path::new(""));
    let current = match std::fs::read(target) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    let mut done = Done::default();
    let mut out = new.to_vec();
    if let Some(bytes) = current.as_ref().filter(|_| replace) {
        let entries = player_entries(bytes, coop);
        out.extend_from_slice(entries.carried.as_bytes());
        done.kept = entries.kept;
        if !entries.not_carried.is_empty() {
            done.notices.push(Notice {
                target: target.to_path_buf(),
                old: target.to_path_buf(),
                copy: keep_copy(folder, target, bytes)?,
                what: entries.not_carried.join("\n"),
            });
        }
    }
    if let (Some(data), Some(bytes)) = (data, &current) {
        let changed = std::fs::metadata(target).and_then(|m| m.modified()).ok();
        if let Some(e) = core::due(data, &name, bytes, changed, core::VERSION) {
            core::append(&mut out, &e.carried);
            done.restored = e.kept;
        }
    }
    put(target, &out)?;
    if let Some(data) = data {
        // The profile is written; a copy that cannot be is only a loss of
        // the safety net, said by the DLL's log on the next start.
        let _ = core::remember(data, &name, &out, core::VERSION);
    }
    Ok(done)
}

/// Keeps a profile as `<name>.before-update` in `folder`, or `.2`, `.3` if
/// an older copy there differs.
pub fn keep_copy(folder: &Path, old: &Path, bytes: &[u8]) -> io::Result<PathBuf> {
    let name = old.file_name().unwrap_or_default().to_string_lossy();
    let mut copy = folder.join(format!("{name}.before-update"));
    let mut n = 1;
    while copy.exists() && std::fs::read(&copy).is_ok_and(|b| b != bytes) {
        n += 1;
        copy = folder.join(format!("{name}.before-update.{n}"));
    }
    put(&copy, bytes)?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use codex_core::profile::{Entries, UNREADABLE};

    /// A fresh folder next to the test binary.
    fn temp_dir(name: &str) -> PathBuf {
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().join("codex-profile-tests").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The cases `scripts/install-test.sh` runs through `install.sh`.
    #[test]
    fn reads_the_shared_cases_as_install_sh_does() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/profiles");
        let mut cases = 0;
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "me3") {
                continue;
            }
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let coop = name.starts_with("coop-") || name == "plain-ersc";
            let got = player_entries(&std::fs::read(&path).unwrap(), coop);
            let want = |ext: &str| std::fs::read_to_string(path.with_extension(ext)).unwrap();
            assert_eq!(got.carried, want("add"), "{name}: carried");
            let report: String = got.not_carried.iter().map(|t| format!("{t}\n")).collect();
            assert_eq!(report, want("report"), "{name}: not carried");
            cases += 1;
        }
        assert!(cases >= 10, "{cases} cases");
    }

    #[test]
    fn names_the_kept_entries() {
        let p = b"[[packages]]\nid = 'a'\n\n[[packages]]\npath = 'm'\n\n[[natives]]\npath = \"C:\\\\x\\\\y.dll\"\n";
        assert_eq!(
            player_entries(p, false).kept,
            ["[[packages]]", "m", "C:/x/y.dll"]
        );
        assert_eq!(player_entries(b"\xff\xfe[\0", false), {
            Entries {
                not_carried: vec![UNREADABLE.into()],
                ..Entries::default()
            }
        });
    }

    const SHIPPED: &str = include_str!("../../../dist/wayfarers-codex.me3");
    const SHIPPED_COOP: &str = include_str!("../../../dist/wayfarers-codex-coop.me3");
    const ADDED: &str = "\n[[packages]]\npath = 'mod'\n";

    #[test]
    fn an_update_keeps_what_was_added() {
        let dir = temp_dir("update");
        let target = dir.join("wayfarers-codex.me3");
        let newer = format!("# newer\n{SHIPPED}");
        // Fresh: the release's bytes.
        let done = install(&target, SHIPPED.as_bytes(), true, false, None).unwrap();
        assert!(done.kept.is_empty() && done.notices.is_empty());
        assert_eq!(std::fs::read(&target).unwrap(), SHIPPED.as_bytes());
        // The shipped profiles hold nothing of the player's.
        for (text, coop) in [(SHIPPED, false), (SHIPPED_COOP, true)] {
            assert_eq!(player_entries(text.as_bytes(), coop), Entries::default());
        }
        std::fs::write(&target, format!("{SHIPPED}{ADDED}")).unwrap();
        for _ in 0..2 {
            let done = install(&target, newer.as_bytes(), true, false, None).unwrap();
            assert_eq!(done.kept, ["mod"]);
            assert!(done.notices.is_empty());
            assert_eq!(
                std::fs::read_to_string(&target).unwrap(),
                format!("{newer}{ADDED}")
            );
        }
    }

    #[test]
    fn keeps_a_copy_of_what_is_not_carried_and_never_overwrites_one() {
        let dir = temp_dir("copy");
        let target = dir.join("wayfarers-codex.me3");
        let mut copies = Vec::new();
        for old in ["packages = []\n", "natives = []\n"] {
            std::fs::write(&target, old).unwrap();
            let done = install(&target, SHIPPED.as_bytes(), true, false, None).unwrap();
            let [notice] = &done.notices[..] else {
                panic!("{done:?}")
            };
            assert_eq!(std::fs::read_to_string(&notice.copy).unwrap(), old);
            assert_eq!(notice.what, old.trim_end());
            assert!(notice.lines()[1].contains("before-update"), "{notice:?}");
            assert_eq!(std::fs::read_to_string(&target).unwrap(), SHIPPED);
            copies.push(notice.copy.clone());
        }
        assert_eq!(copies[0], dir.join("wayfarers-codex.me3.before-update"));
        assert_eq!(copies[1], dir.join("wayfarers-codex.me3.before-update.2"));
        assert_eq!(
            std::fs::read_to_string(&copies[0]).unwrap(),
            "packages = []\n"
        );
    }

    #[test]
    fn puts_back_what_an_unpacked_zip_replaced() {
        use codex_core::profile::{VERSION, record_path, record_text};
        let dir = temp_dir("unzipped");
        let data = dir.join("wayfarers_codex");
        let target = dir.join("wayfarers-codex.me3");
        let copy = record_path(&data, "wayfarers-codex.me3");
        // An install with an added mod keeps a copy of it.
        std::fs::write(&target, format!("{SHIPPED}{ADDED}")).unwrap();
        let done = install(&target, SHIPPED.as_bytes(), true, false, Some(&data)).unwrap();
        assert_eq!(done.kept, ["mod"]);
        assert!(done.restored.is_empty());
        let mine = std::fs::read_to_string(&copy).unwrap();
        assert_eq!(mine, record_text("wayfarers-codex.me3", VERSION, ADDED));
        // An older release's copy, and the zip unpacked over the folder.
        std::fs::write(&copy, mine.replace(VERSION, "0.0.1")).unwrap();
        std::fs::write(&target, SHIPPED).unwrap();
        // Run from that folder (the profile is the release's own file).
        let done = install(&target, SHIPPED.as_bytes(), false, false, Some(&data)).unwrap();
        assert_eq!(done.restored, ["mod"]);
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            format!("{SHIPPED}{ADDED}")
        );
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), mine);
        // Run from elsewhere over a folder the zip was unpacked into.
        std::fs::write(&copy, mine.replace(VERSION, "0.0.1")).unwrap();
        std::fs::write(&target, SHIPPED).unwrap();
        let done = install(&target, SHIPPED.as_bytes(), true, false, Some(&data)).unwrap();
        assert!(done.kept.is_empty());
        assert_eq!(done.restored, ["mod"]);
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            format!("{SHIPPED}{ADDED}")
        );
        // The player removed it since (after the copy, same release).
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&target, SHIPPED).unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&target)
            .unwrap()
            .set_modified(later)
            .unwrap();
        let done = install(&target, SHIPPED.as_bytes(), true, false, Some(&data)).unwrap();
        assert!(done.restored.is_empty() && done.kept.is_empty());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), SHIPPED);
        assert!(!copy.exists());
        // me3's folder's profiles keep no copy.
        let me3 = dir.join("me3").join("wayfarers-codex.me3");
        std::fs::create_dir_all(me3.parent().unwrap()).unwrap();
        std::fs::write(&me3, format!("{SHIPPED}{ADDED}")).unwrap();
        install(&me3, SHIPPED.as_bytes(), true, false, None).unwrap();
        assert!(!copy.exists());
    }
}
