//! The mod's log file, kept to a size: when it is full it becomes the older
//! file (one is kept) and a new one starts.

use std::io::Write;
use std::path::{Path, PathBuf};

/// A log this long is put aside before the next line. An evening writes
/// about a tenth of it; "Report a problem" reads as much.
pub const FULL: u64 = 4 << 20;

/// Where the log before this one is: `wayfarers_codex.old.log`.
pub fn older(log: &Path) -> PathBuf {
    log.with_extension("old.log")
}

/// Adds a line. A log that cannot be put aside (another program has it
/// open) goes on as it is: no line is lost for its size.
pub fn append(log: &Path, line: &str) -> std::io::Result<()> {
    if std::fs::metadata(log).is_ok_and(|m| m.len() >= FULL) {
        let _ = std::fs::rename(log, older(log));
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)?
        .write_all(format!("{line}\n").as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_log_is_put_aside_and_one_older_is_kept() {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("codex-logfile-tests");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("codex.log");
        let read = |p: &Path| std::fs::read_to_string(p).unwrap();
        append(&log, "one").unwrap();
        append(&log, "two").unwrap();
        assert_eq!(read(&log), "one\ntwo\n");
        assert!(!older(&log).exists());
        // A log of an earlier version, far too long: the next start's first
        // line begins a new one.
        for name in ["first", "second"] {
            std::fs::write(&log, name.repeat(FULL as usize / 5 + 1)).unwrap();
            append(&log, "loaded").unwrap();
            assert_eq!(read(&log), "loaded\n");
            assert!(read(&older(&log)).starts_with(name));
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        // The older one cannot be replaced: the log goes on.
        std::fs::remove_file(older(&log)).unwrap();
        std::fs::create_dir_all(older(&log).join("in the way")).unwrap();
        std::fs::write(&log, "x".repeat(FULL as usize)).unwrap();
        append(&log, "loaded").unwrap();
        assert!(read(&log).ends_with("xloaded\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
