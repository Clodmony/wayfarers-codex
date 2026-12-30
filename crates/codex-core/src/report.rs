//! "Report a problem" (stage 71): one text with where the player is, where
//! the guide leads and the session's log, for a player to attach to a bug
//! report. Nothing is sent: the page shows the text and saves it as a file.
//!
//! What says who the player is comes out: folders' user names, the mod's
//! folder, addresses on the home network, paired devices' names, Steam ids.

use std::path::{Path, PathBuf};

use crate::logfile;

/// The folder in the data folder the reports go to.
pub const REPORTS_DIR: &str = "reports";
/// Only the newest are kept.
const KEPT: usize = 20;
/// The log's lines in a report: the session's first and its last.
const FIRST_LINES: usize = 150;
const LAST_LINES: usize = 2_000;
/// How much of the log's end is read: a whole log and its last line.
const READ: u64 = logfile::FULL + (64 << 10);
/// The longest note.
const NOTE: usize = 4_000;

/// Where the report's parts are.
#[derive(Clone, Debug)]
pub struct Source {
    /// The log file.
    pub log: PathBuf,
    /// The mod's folder: its path is left out.
    pub mod_dir: PathBuf,
    /// Where [`REPORTS_DIR`] goes.
    pub data_dir: PathBuf,
    pub version: &'static str,
}

/// The log of the running session, shortened and cleaned.
pub fn session_log(src: &Source) -> String {
    let mut text = match read_end(&src.log) {
        Ok(t) => t,
        Err(e) => return format!("(the log could not be read: {})", e.kind()),
    };
    let is_start = |l: &str| l.contains("Wayfarer’s Codex ") && l.ends_with(" loaded");
    // The log was full during this session: it began in the older one.
    let whole = std::fs::metadata(&src.log).is_ok_and(|m| m.len() <= READ);
    if whole
        && !text.lines().any(is_start)
        && let Ok(before) = read_end(&logfile::older(&src.log))
    {
        text.insert_str(0, &before);
    }
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().rposition(|l| is_start(l)).unwrap_or(0);
    let lines = &lines[start..];
    let mut out: Vec<String> = Vec::new();
    if lines.len() > FIRST_LINES + LAST_LINES {
        out.extend(lines[..FIRST_LINES].iter().map(|l| l.to_string()));
        out.push(format!(
            "… {} lines left out …",
            lines.len() - FIRST_LINES - LAST_LINES
        ));
        out.extend(
            lines[lines.len() - LAST_LINES..]
                .iter()
                .map(|l| l.to_string()),
        );
    } else {
        out.extend(lines.iter().map(|l| l.to_string()));
    }
    clean(&out.join("\n"), &src.mod_dir)
}

fn read_end(path: &Path) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(READ)))?;
    let mut bytes = Vec::new();
    f.take(READ).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// `text` without what says who the player is.
pub fn clean(text: &str, mod_dir: &Path) -> String {
    let dir = mod_dir.to_string_lossy();
    let dir = dir.trim_end_matches(['/', '\\']);
    let mut text = text.to_string();
    if dir.len() > 3 {
        // As it is, as a debug text writes it, and the other way round.
        for d in [
            dir.replace('\\', "\\\\"),
            dir.to_string(),
            dir.replace('\\', "/"),
        ] {
            text = text.replace(&d, "<mod folder>");
        }
    }
    text.lines().map(clean_line).collect::<Vec<_>>().join("\n")
}

fn clean_line(line: &str) -> String {
    if let Some(i) = line.find("paired a device (") {
        return format!("{}paired a device (<name>) from <address>", &line[..i]);
    }
    words(&users(line))
}

/// The folder after `Users` or `home`, up to the next separator: a user's
/// name may hold spaces, so without one the rest goes.
fn users(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    let mut out = String::with_capacity(line.len());
    let mut at = 0;
    while let Some((i, len)) = ["users", "home"]
        .iter()
        .filter_map(|w| {
            lower[at..].match_indices(w).find_map(|(i, _)| {
                let i = at + i;
                let sep = |c: Option<char>| matches!(c, Some('/' | '\\'));
                (sep(line[..i].chars().next_back()) && sep(line[i + w.len()..].chars().next()))
                    .then_some((i, w.len()))
            })
        })
        .min()
    {
        let name = i + len;
        let name = name
            + line[name..]
                .find(|c| c != '/' && c != '\\')
                .unwrap_or(line.len() - name);
        let end = line[name..]
            .find(['/', '\\', '"'])
            .map_or(line.len(), |e| name + e);
        out.push_str(&line[at..name]);
        if end > name {
            out.push_str("<user>");
        }
        at = end;
    }
    out.push_str(&line[at..]);
    out
}

/// Addresses and Steam ids, word by word.
fn words(line: &str) -> String {
    let part = |c: char| c.is_ascii_hexdigit() || c == '.' || c == ':';
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(i) = rest.find(part) {
        out.push_str(&rest[..i]);
        let word = &rest[i..];
        let end = word.find(|c| !part(c)).unwrap_or(word.len());
        out.push_str(&word_without(&word[..end]));
        rest = &word[end..];
    }
    out.push_str(rest);
    out
}

fn word_without(word: &str) -> String {
    // An IPv4 address, with or without a port. A version is one too
    // ("2.7.2.0"): the networks at home start at 10.
    let (head, tail) = word.split_at(word.find(':').unwrap_or(word.len()));
    let bare = head.trim_end_matches('.');
    if let Ok(ip) = bare.parse::<std::net::Ipv4Addr>() {
        let first = ip.octets()[0];
        if first >= 10 && first != 127 {
            return format!("<address>{}{tail}", &head[bare.len()..]);
        }
        return word.to_string();
    }
    // (Not the "::f" of a name in the code: an address has digits too.)
    let ip = word.trim_end_matches([':', '.']);
    if ip.len() > 5
        && ip.bytes().any(|b| b.is_ascii_digit())
        && ip
            .parse::<std::net::Ipv6Addr>()
            .is_ok_and(|a| !a.is_loopback() && !a.is_unspecified())
    {
        return format!("<address>{}", &word[ip.len()..]);
    }
    if word.len() == 17 && word.starts_with("7656119") {
        return "<steam id>".into();
    }
    word.to_string()
}

/// The note as it goes into a report.
pub fn note(text: &str) -> String {
    text.trim().chars().take(NOTE).collect()
}

/// Saves a report; gives its path as the player's system writes it.
pub fn save(src: &Source, now_ms: u64, text: &str) -> std::io::Result<String> {
    save_as(src, "report", "txt", now_ms, text)
}

/// Saves a walk record ([`crate::logbook::Recorder::record`]) beside them.
pub fn save_walk(src: &Source, now_ms: u64, text: &str) -> std::io::Result<String> {
    save_as(src, "walk", "json", now_ms, text)
}

fn save_as(
    src: &Source,
    what: &str,
    end: &str,
    now_ms: u64,
    text: &str,
) -> std::io::Result<String> {
    let (start, end) = (format!("wayfarers-codex-{what}-"), format!(".{end}"));
    let dir = src.data_dir.join(REPORTS_DIR);
    std::fs::create_dir_all(&dir)?;
    let file = dir.join(format!("{start}{now_ms}{end}"));
    std::fs::write(&file, text)?;
    let mut old: Vec<PathBuf> = std::fs::read_dir(&dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&start) && n.ends_with(&end))
        })
        .collect();
    old.sort();
    for p in old.iter().rev().skip(KEPT) {
        let _ = std::fs::remove_file(p);
    }
    Ok(shown(&file.to_string_lossy()))
}

/// Under Proton the mod sees the PC's files on drive Z.
fn shown(path: &str) -> String {
    match path.strip_prefix("Z:\\") {
        Some(p) => format!("/{}", p.replace('\\', "/")),
        None => path.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_does_not_say_who_the_player_is() {
        let dir = Path::new("Z:\\games\\Jo\\codex");
        let of = |s: &str| clean(s, dir);
        for (line, want) in [
            ("from Z:\\games\\Jo\\codex\\map", "from <mod folder>\\map"),
            (
                "\"Z:\\\\games\\\\Jo\\\\codex\\\\a\"",
                "\"<mod folder>\\\\a\"",
            ),
            (
                "C:\\Users\\Jo Doe\\AppData\\x",
                "C:\\Users\\<user>\\AppData\\x",
            ),
            (
                "\"C:\\\\Users\\\\Jo\\\\x\"",
                "\"C:\\\\Users\\\\<user>\\\\x\"",
            ),
            (
                "Z:\\home\\jo\\a and /home/jo/b",
                "Z:\\home\\<user>\\a and /home/<user>/b",
            ),
            ("at /home/jo", "at /home/<user>"),
            (
                "listening on 192.168.1.70 port 47811",
                "listening on <address> port 47811",
            ),
            ("from 10.0.0.12:5123.", "from <address>:5123."),
            ("peer fe80::1c2d:3e4f", "peer <address>"),
            (
                "[1] paired a device (Jo's phone) from 192.168.1.9",
                "[1] paired a device (<name>) from <address>",
            ),
            ("save 76561198000000000 read", "save <steam id> read"),
        ] {
            assert_eq!(of(line), want, "{line}");
        }
        // The rest stays as it is.
        for line in [
            "game 2.7.2.0 on 127.0.0.1:47811 and 0.0.0.0",
            "[1797438276438] path to waypoint 15: the way closed at gate 14001850 (boss): Stop.",
            "paths::find at [1841.0098, 4747.377, 321.341] 12:34:56 — ’",
            "home is far, users too",
            "",
        ] {
            assert_eq!(of(line), line);
        }
    }

    #[test]
    fn the_last_session_is_taken_shortened_and_saved() {
        let dir = std::env::temp_dir().join(format!("codex-report-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = Source {
            log: dir.join("a.log"),
            mod_dir: dir.clone(),
            data_dir: dir.join("data"),
            version: "1.2.3",
        };
        assert!(session_log(&src).starts_with("(the log could not be read"));
        let long: String = (0..3_000).map(|i| format!("[3] line {i}\n")).collect();
        std::fs::write(
            &src.log,
            format!("[1] Wayfarer’s Codex 1 loaded\nold\n[2] Wayfarer’s Codex 1 loaded\n{long}"),
        )
        .unwrap();
        let log = session_log(&src);
        assert!(log.starts_with("[2] Wayfarer’s Codex 1 loaded\n[3] line 0\n"));
        assert!(log.contains("… 851 lines left out …") && log.ends_with("line 2999"));
        assert_eq!(log.lines().count(), FIRST_LINES + LAST_LINES + 1);

        // The log was put aside during the session: its start is in the
        // older one, which is not asked otherwise.
        std::fs::write(
            logfile::older(&src.log),
            "[1] Wayfarer’s Codex 1 loaded\nold\n[2] Wayfarer’s Codex 1 loaded\nfirst\n",
        )
        .unwrap();
        assert_eq!(session_log(&src), log);
        std::fs::write(&src.log, "second\n").unwrap();
        assert_eq!(
            session_log(&src),
            "[2] Wayfarer’s Codex 1 loaded\nfirst\nsecond"
        );

        for i in 0..25 {
            let p = save(&src, 1_797_438_276_000 + i, "text").unwrap();
            assert_eq!(std::fs::read_to_string(p).unwrap(), "text");
        }
        let left = std::fs::read_dir(dir.join("data/reports")).unwrap().count();
        assert_eq!(left, KEPT);
        assert_eq!(shown("Z:\\home\\jo\\r.txt"), "/home/jo/r.txt");
        assert_eq!(shown("C:\\Users\\jo\\r.txt"), "C:\\Users\\jo\\r.txt");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
