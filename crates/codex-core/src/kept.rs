//! Reading the player's files without ever taking "could not read" for
//! "empty".
//!
//! Only a file that is not there is empty. Any other error (a backup or
//! virus scanner holding the file for a moment, missing rights, a disk
//! error) leaves the file *held*: the caller keeps it as it is, does not
//! save over it this session, says so on the page and tries again later.
//! Text in a wrong encoding is not an error here: the bytes are read, and
//! the caller's parser sets such a file aside as it does broken JSON.

use std::path::Path;
use std::time::Duration;

/// What reading one of the player's files gave.
#[derive(Debug)]
pub enum Kept {
    /// Not there: start empty.
    Missing,
    Read(Vec<u8>),
    /// Could not be read (why): keep the file, do not save over it.
    Held(String),
}

/// How often [`read_kept`] tries a file that cannot be read, and how long
/// it waits between the tries: about a second in all.
const TRIES: u32 = 5;
#[cfg(not(test))]
const WAIT: Duration = Duration::from_millis(250);
#[cfg(test)]
const WAIT: Duration = Duration::from_millis(5);

/// Reads `path` once.
pub fn read_once(path: &Path) -> Kept {
    match std::fs::read(path) {
        Ok(b) => Kept::Read(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Kept::Missing,
        Err(e) => Kept::Held(e.to_string()),
    }
}

/// Reads `path`, trying again for about a second when it cannot be read.
/// It waits, so never call it on the game's frame thread.
pub fn read_kept(path: &Path) -> Kept {
    let mut got = read_once(path);
    for _ in 1..TRIES {
        if !matches!(got, Kept::Held(_)) {
            break;
        }
        std::thread::sleep(WAIT);
        got = read_once(path);
    }
    got
}

/// Files that stayed unreadable before [`Unread::read`] stops waiting for
/// more of them: a whole archive that is gone must not cost a second for
/// each of its files.
const WAIT_FOR: usize = 8;

/// The game's (and the mods') files one build could not read. What is built
/// without them is good for this evening, but must not pass for complete at
/// the next start: [`Unread::mark`].
#[derive(Debug, Default)]
pub struct Unread {
    files: Vec<String>,
}

impl Unread {
    /// Runs `read`, again for about a second while it fails. A file that
    /// stays unreadable is noted under `name`.
    pub fn read<T>(
        &mut self,
        name: &str,
        mut read: impl FnMut() -> Result<T, String>,
    ) -> Result<T, String> {
        let mut got = read();
        for _ in 1..TRIES {
            if got.is_ok() || self.files.len() >= WAIT_FOR {
                break;
            }
            std::thread::sleep(WAIT);
            got = read();
        }
        if got.is_err() && !self.files.iter().any(|f| f == name) {
            self.files.push(name.to_string());
        }
        got
    }

    pub fn files(&self) -> &[String] {
        &self.files
    }

    /// The fingerprint to keep a build under: `fingerprint` itself when
    /// every file was read, else one no start asks for, so the next start
    /// builds again (and the page does not take the later, complete build
    /// for this one).
    pub fn mark(files: &[String], fingerprint: &str) -> String {
        if files.is_empty() {
            return fingerprint.to_string();
        }
        // FNV-1a, 64 bit.
        let h = files
            .iter()
            .flat_map(|f| f.bytes().chain([0]))
            .fold(0xcbf29ce484222325u64, |h, b| {
                (h ^ b as u64).wrapping_mul(0x100000001b3)
            });
        format!("{fingerprint}_unread{}-{:08x}", files.len(), h >> 32)
    }
}

/// The page's sentence for a held file (`name` as the page shows it).
pub fn held_sentence(name: &str, why: &str) -> String {
    format!(
        "{name} could not be read ({why}); it is kept as it is and nothing is saved over it until it can be read again."
    )
}

/// Tests: makes `path` unreadable but replaceable (no read rights), as a
/// scanner holding it does. False where that cannot be done (not Unix, or
/// run as root, who reads it all the same): the test then skips.
#[cfg(test)]
pub(crate) fn hold_for_test(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).is_err() {
            return false;
        }
        if std::fs::read(path).is_ok() {
            release_for_test(path);
            return false;
        }
        true
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// Tests: makes a file of [`hold_for_test`] readable again.
#[cfg(test)]
pub(crate) fn release_for_test(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644));
    }
    #[cfg(not(unix))]
    let _ = path;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_file_is_empty() {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("codex-kept-tests");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(matches!(read_kept(&dir.join("none.json")), Kept::Missing));
        // A folder in the file's place cannot be read: held, never empty.
        std::fs::create_dir_all(dir.join("folder.json")).unwrap();
        assert!(matches!(read_kept(&dir.join("folder.json")), Kept::Held(_)));
        // Bytes that are no UTF-8 are read as they are.
        std::fs::write(dir.join("latin1.json"), b"{\"n\":\"caf\xe9\"}").unwrap();
        assert!(matches!(read_kept(&dir.join("latin1.json")), Kept::Read(b) if b.len() == 12));
    }

    #[test]
    fn a_file_is_tried_again_and_noted_when_it_stays_unreadable() {
        let mut unread = Unread::default();
        // Held for a moment: read in the end, nothing noted.
        let mut left = 2;
        let got = unread.read("a", || {
            if left > 0 {
                left -= 1;
                return Err("in use".to_string());
            }
            Ok(7)
        });
        assert_eq!((got, unread.files().len()), (Ok(7), 0));
        assert_eq!(Unread::mark(unread.files(), "fp"), "fp");
        // Held for good: noted once, and another fingerprint.
        for _ in 0..2 {
            assert!(unread.read("b", || Err::<(), _>("in use".into())).is_err());
        }
        assert_eq!(unread.files(), ["b"]);
        let one = Unread::mark(unread.files(), "fp");
        assert!(one.starts_with("fp_unread1-"), "{one}");
        assert_ne!(Unread::mark(&["c".to_string()], "fp"), one);
        // Many of them: no more waiting.
        let mut tries = 0;
        for i in 0..WAIT_FOR + 2 {
            tries = 0;
            let _ = unread.read(&i.to_string(), || {
                tries += 1;
                Err::<(), _>("gone".into())
            });
        }
        assert_eq!(tries, 1);
    }
}
