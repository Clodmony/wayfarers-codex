//! Our two me3 profiles and the player's own entries in them.
//!
//! The release zip carries `wayfarers-codex.me3` and
//! `wayfarers-codex-coop.me3`, so a first unpack is ready to start. Unpacking
//! a newer zip over the folder replaces them, and with them the mods a
//! player added (`[[packages]]`, other `[[natives]]`). So whoever sees a
//! profile (the DLL on every start)
//! keeps a copy of the player's entries in the data folder
//! (`wayfarers_codex/profile-mods/<profile>.txt`), which no zip holds. When
//! a profile comes back without any entries of the player's and the copy
//! has some, they are put back, but only if the profile looks reset by an
//! update rather than emptied by the player:
//!
//! - the copy was made by another version (the zip brought a new release), or
//! - the profile is not newer than the copy (an unzip dates its files to the
//!   release, so a re-unpack of the same zip; an edit dates it now).
//!
//! A player who removes some of their entries keeps the rest, and the copy
//! follows. One who removes all of them changes the file after the copy
//! was made, so nothing comes back, and the copy is dropped.
//!
//! The entry rules are tested against the cases in
//! `crates/codex-core/testdata/profiles`. (The installers of releases up to
//! 0.5.6 wrote profiles by the same rules; they are gone since 0.5.7.)

use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What [`player_entries`] reports for a file it cannot read safely.
pub const UNREADABLE: &str = "(the file could not be read safely: copy your own [[packages]] and [[natives]] entries from it)";

/// What a profile holds of the player's.
#[derive(Debug, Default, PartialEq)]
pub struct Entries {
    /// The entries to append to the new profile, as they are written.
    pub carried: String,
    /// The paths of those entries, to tell the player.
    pub kept: Vec<String>,
    /// What cannot safely be carried over.
    pub not_carried: Vec<String>,
}

/// A table of a profile; the first one is what stands above any table.
#[derive(Default)]
struct Table<'a> {
    /// Comment lines right above the header.
    lead: String,
    /// A blank line stands between it and what is above.
    spaced: bool,
    head: &'a str,
    name: String,
    array: bool,
    body: String,
    /// The statements without their comments, lines joined.
    statements: Vec<String>,
}

impl Table<'_> {
    fn whole(&self) -> String {
        format!("{}\n{}", self.head, self.body)
    }

    /// The value of `key`, quotes removed, any backslashes as one `/`.
    fn value(&self, key: &str) -> Option<String> {
        let v = self.statements.iter().find_map(|s| value_of(s, key))?;
        let v = v.trim_matches([' ', '\t']);
        let v = ['"', '\'']
            .iter()
            .find_map(|&q| v.strip_prefix(q)?.strip_suffix(q))
            .unwrap_or(v);
        let mut out = String::new();
        let mut slash = false;
        for c in v.chars() {
            if c != '\\' {
                out.push(c);
            } else if !slash {
                out.push('/');
            }
            slash = c == '\\';
        }
        Some(out)
    }
}

/// What follows `key =` in a statement that sets it.
fn value_of<'a>(statement: &'a str, key: &str) -> Option<&'a str> {
    let s = statement.trim_start_matches([' ', '\t']);
    let s = s.strip_prefix(['"', '\'']).unwrap_or(s);
    let s = s.strip_prefix(key)?;
    let s = s.strip_prefix(['"', '\'']).unwrap_or(s);
    s.trim_start_matches([' ', '\t']).strip_prefix('=')
}

/// A string value that is exactly `want`, in either quotes.
fn is_string(value: &str, want: &str) -> bool {
    let v = value.trim_matches([' ', '\t']);
    let mut chars = v.chars();
    matches!(chars.next(), Some('"' | '\''))
        && matches!(chars.next_back(), Some('"' | '\''))
        && chars.as_str() == want
}

/// Follows strings and brackets over the lines of a profile.
#[derive(Default)]
struct Scan {
    depth: i32,
    /// Something it does not follow (strings over several lines).
    broken: bool,
}

impl Scan {
    /// The line without its comment.
    fn line(&mut self, s: &str) -> String {
        let mut out = String::new();
        let mut quote = None;
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            if let Some(q) = quote {
                if q == '"' && c == '\\' {
                    out.push(c);
                    out.extend(chars.next());
                    continue;
                }
                if c == q {
                    quote = None;
                }
            } else {
                match c {
                    '#' => break,
                    '"' | '\'' => {
                        let mut next = chars.clone();
                        if next.next() == Some(c) && next.next() == Some(c) {
                            self.broken = true;
                            return out;
                        }
                        quote = Some(c);
                    }
                    '[' | '{' => self.depth += 1,
                    ']' | '}' => self.depth -= 1,
                    _ => {}
                }
            }
            out.push(c);
        }
        if quote.is_some() || self.depth < 0 {
            self.broken = true;
        }
        out
    }
}

/// Where the comment and blank lines since the last statement belong.
#[derive(Clone, Copy, PartialEq)]
enum Before {
    /// Another statement: all are part of the table.
    Statement,
    /// The next table: those up to the first blank one end the table above,
    /// those after the last blank one head the next.
    Table,
    /// The end: those up to the first blank one.
    End,
}

/// Returns the lines that head the next table, and whether a blank one
/// stood among them.
fn settle(table: &mut Table, pending: &mut Vec<(&str, bool)>, before: Before) -> (String, bool) {
    let first = pending.iter().position(|p| p.1);
    let last = pending.iter().rposition(|p| p.1);
    let upto = match (before, first) {
        (Before::Statement, _) => pending.len(),
        (_, Some(first)) => first,
        (Before::Table, None) => 0,
        (Before::End, None) => pending.len(),
    };
    for (line, _) in &pending[..upto] {
        table.body.push_str(line);
        table.body.push('\n');
    }
    let mut lead = String::new();
    if before == Before::Table {
        for (line, _) in &pending[last.map_or(0, |l| l + 1)..] {
            lead.push_str(line);
            lead.push('\n');
        }
    }
    pending.clear();
    (lead, first.is_some())
}

/// `[[name]]` (true) or `[name]` (false).
fn header(code: &str) -> Option<bool> {
    let (inner, array) = match code.strip_prefix("[[").and_then(|c| c.strip_suffix("]]")) {
        Some(inner) => (inner, true),
        None => (code.strip_prefix('[')?.strip_suffix(']')?, false),
    };
    let inner = inner.trim_matches([' ', '\t']);
    (!inner.is_empty()
        && inner
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')))
    .then_some(array)
}

/// The player's entries in a profile: every `[[packages]]` and
/// `[[natives]]` table but ours (our DLL; with `coop` Seamless Co-op's
/// too), with their sub-tables.
pub fn player_entries(profile: &[u8], coop: bool) -> Entries {
    let unreadable = || Entries {
        not_carried: vec![UNREADABLE.into()],
        ..Entries::default()
    };
    let Ok(text) = std::str::from_utf8(profile) else {
        return unreadable();
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut scan = Scan::default();
    let mut tables = vec![Table::default()];
    let mut pending = Vec::new();
    for raw in text.split_terminator('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        let trimmed = line.trim_start_matches([' ', '\t']);
        if scan.depth == 0 && (trimmed.is_empty() || trimmed.starts_with('#')) {
            pending.push((raw, !line.contains('#')));
            continue;
        }
        let last = tables.last_mut().expect("never empty");
        if scan.depth == 0 && trimmed.starts_with('[') {
            let code = scan.line(line);
            let code = code.trim_matches([' ', '\t']);
            let (lead, spaced) = settle(last, &mut pending, Before::Table);
            let array = header(code);
            scan.broken |= array.is_none();
            tables.push(Table {
                lead,
                spaced,
                head: raw,
                name: code.replace(['[', ']', ' ', '\t'], ""),
                array: array == Some(true),
                ..Table::default()
            });
            continue;
        }
        settle(last, &mut pending, Before::Statement);
        let start = scan.depth == 0;
        let code = scan.line(line);
        match last.statements.last_mut() {
            Some(s) if !start => {
                s.push(' ');
                s.push_str(&code);
            }
            _ => last.statements.push(code),
        }
        last.body.push_str(raw);
        last.body.push('\n');
    }
    settle(
        tables.last_mut().expect("never empty"),
        &mut pending,
        Before::End,
    );

    let mut out = Entries::default();
    let mut top = String::new();
    for s in &tables[0].statements {
        // Ours since 0.6.0: the shipped profiles switch Arxan off.
        if value_of(s, "disable_arxan").is_some_and(|v| v.trim() == "true") {
            continue;
        }
        match value_of(s.trim_start_matches([' ', '\t']), "profileVersion")
            .filter(|_| s.trim_start_matches([' ', '\t']).starts_with('p'))
        {
            Some(v) => scan.broken |= !is_string(v, "v1"),
            None => {
                top.push_str(s);
                top.push('\n');
            }
        }
    }
    if scan.broken || scan.depth != 0 {
        return unreadable();
    }
    let mut report = |text: &str| {
        out.not_carried
            .push(text.trim_end_matches('\n').to_string())
    };
    if !top.is_empty() {
        report(&top);
    }
    let mut k = 1;
    while k < tables.len() {
        // A table with the sub-tables under it ([natives.x] and the like).
        let prefix = format!("{}.", tables[k].name);
        let next = k
            + 1
            + tables[k + 1..]
                .iter()
                .take_while(|t| t.name.starts_with(&prefix))
                .count();
        let group = &tables[k..next];
        k = next;
        let table = &group[0];
        let all: String = group.iter().map(Table::whole).collect();
        let kind = if table.array { table.name.as_str() } else { "" };
        let only_one = group.len() == 1 && table.statements.len() == 1;
        if kind == "supports" {
            let ours = only_one
                && value_of(&table.statements[0], "game")
                    .is_some_and(|v| is_string(v, "eldenring"));
            if !ours {
                report(&all);
            }
            continue;
        }
        if kind != "natives" && kind != "packages" {
            report(&all);
            continue;
        }
        let path = table
            .value("path")
            .filter(|p| !p.is_empty())
            .or_else(|| table.value("source"))
            .unwrap_or_default();
        if kind == "natives" && is_our_native(&path, coop) {
            // Ours is written anew; changes to it are the player's to redo.
            if !only_one {
                report(&all);
            }
            continue;
        }
        for (i, t) in group.iter().enumerate() {
            if i == 0 || t.spaced {
                out.carried.push('\n');
            }
            out.carried.push_str(&t.lead);
            out.carried.push_str(&t.whole());
        }
        out.kept.push(if path.is_empty() {
            format!("[[{kind}]]")
        } else {
            path
        });
    }
    out
}

fn is_our_native(path: &str, coop: bool) -> bool {
    let path = format!("/{}", path.to_ascii_lowercase());
    path.ends_with("/wayfarers_codex.dll") || (coop && path.ends_with("/seamlesscoop/ersc.dll"))
}

/// Our profiles, as the release zip carries them; the co-op one second.
pub const PROFILES: [&str; 2] = ["wayfarers-codex.me3", "wayfarers-codex-coop.me3"];

/// The co-op profile (Seamless Co-op's DLL is ours there too).
pub fn is_coop(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with("-coop.me3")
}

/// This release, as the copies of the player's entries name it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The folder in the data folder that holds the copies.
pub const RECORD_DIR: &str = "profile-mods";

const VERSION_LINE: &str = "# version ";

/// Where the copy of the player's entries in the profile `name` is kept.
pub fn record_path(data_dir: &Path, name: &str) -> PathBuf {
    data_dir.join(RECORD_DIR).join(format!("{name}.txt"))
}

/// The copy's text: a few comment lines, then the entries as they are
/// appended to a profile (they start with a blank line).
pub fn record_text(name: &str, version: &str, carried: &str) -> String {
    format!(
        "# The mods you added to {name}, as Wayfarer’s Codex last saw them.\n\
         # If an update replaces the profile, they are put back from here.\n\
         # Change the profile, not this file.\n\
         {VERSION_LINE}{version}\n{carried}"
    )
}

/// A copy of the player's entries.
#[derive(Debug, PartialEq)]
pub struct Record {
    /// The release that made it.
    pub version: String,
    pub entries: Entries,
}

/// Reads a copy; `None` for one without entries or that is not ours.
pub fn read_record(text: &[u8], coop: bool) -> Option<Record> {
    let s = std::str::from_utf8(text).ok()?;
    let version = s
        .lines()
        .take_while(|l| l.starts_with('#'))
        .find_map(|l| l.strip_prefix(VERSION_LINE))?
        .trim()
        .to_string();
    let entries = player_entries(text, coop);
    (!entries.carried.is_empty() && entries.not_carried.is_empty())
        .then_some(Record { version, entries })
}

/// What to put back into a profile that is `current` now: the copy's
/// entries, when the profile holds nothing of the player's and looks reset
/// by an update (see the module's text). `not_newer`: the profile was last
/// changed no later than the copy.
pub fn to_restore<'a>(
    current: &[u8],
    coop: bool,
    record: Option<&'a Record>,
    version: &str,
    not_newer: bool,
) -> Option<&'a Entries> {
    let record = record?;
    let clean = player_entries(current, coop) == Entries::default();
    (clean && (record.version != version || not_newer)).then_some(&record.entries)
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

/// The entries to put back into the profile `name` in `data_dir`'s folder,
/// whose bytes are `current` and which was last changed at `changed`.
pub fn due(
    data_dir: &Path,
    name: &str,
    current: &[u8],
    changed: Option<SystemTime>,
    version: &str,
) -> Option<Entries> {
    let path = record_path(data_dir, name);
    let coop = is_coop(name);
    let record = read_record(&std::fs::read(&path).ok()?, coop)?;
    let not_newer = changed.zip(modified(&path)).is_some_and(|(p, r)| p <= r);
    let e = to_restore(current, coop, Some(&record), version, not_newer)?;
    Some(Entries {
        carried: e.carried.clone(),
        kept: e.kept.clone(),
        not_carried: Vec::new(),
    })
}

/// Keeps the copy in step with the profile `name` as it now is: its
/// entries, or no copy when it has none. A profile that cannot be read
/// safely leaves the copy as it is.
pub fn remember(data_dir: &Path, name: &str, profile: &[u8], version: &str) -> io::Result<()> {
    let e = player_entries(profile, is_coop(name));
    if e.not_carried.iter().any(|t| t == UNREADABLE) {
        return Ok(());
    }
    let path = record_path(data_dir, name);
    if e.carried.is_empty() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let text = record_text(name, version, &e.carried);
    if std::fs::read(&path).is_ok_and(|b| b == text.as_bytes()) {
        return Ok(());
    }
    std::fs::create_dir_all(data_dir.join(RECORD_DIR))?;
    put(&path, text.as_bytes())
}

/// On a start: puts the player's entries back into the profile `profile`
/// if an update took them out, then keeps the copy in step. Returns the
/// entries put back (their paths), none for a profile that is not there.
pub fn keep_track(profile: &Path, data_dir: &Path, version: &str) -> io::Result<Vec<String>> {
    let name = profile
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut bytes = match std::fs::read(profile) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    // A copy that is there but cannot be read is no missing one: the
    // profile and the copy stay as they are this start.
    let record = record_path(data_dir, &name);
    if let crate::kept::Kept::Held(why) = crate::kept::read_kept(&record) {
        let shown = format!("the copy of {name} in {RECORD_DIR}");
        return Err(io::Error::other(crate::kept::held_sentence(&shown, &why)));
    }
    let mut restored = Vec::new();
    if let Some(e) = due(data_dir, &name, &bytes, modified(profile), version) {
        append(&mut bytes, &e.carried);
        put(profile, &bytes)?;
        restored = e.kept;
    }
    remember(data_dir, &name, &bytes, version)?;
    Ok(restored)
}

/// What a start does with our two profiles in `dir`, the DLL's folder, with
/// the data folder `data`: [`keep_track`] for each. Returns the body of
/// `/api/profiles` (`{"restored":[{"profile":…,"entries":[…]}]}`, for the
/// page's notice) and the lines to log.
pub fn on_start(dir: &Path, data: &Path, version: &str) -> (String, Vec<String>) {
    let mut restored = Vec::new();
    let mut problems = Vec::new();
    let mut log = Vec::new();
    for name in PROFILES {
        match keep_track(&dir.join(name), data, version) {
            Ok(kept) if !kept.is_empty() => {
                log.push(format!(
                    "profiles: put the player's entries back into {name} (an unpacked zip had replaced it): {}; they load from the next start",
                    kept.join(" ")
                ));
                restored.push(serde_json::json!({ "profile": name, "entries": kept }));
            }
            Ok(_) => {}
            Err(e) => {
                log.push(format!("profiles: {name}: {e}"));
                problems.push(format!("{name}: {e}"));
            }
        }
    }
    (
        serde_json::json!({ "restored": restored, "problems": problems }).to_string(),
        log,
    )
}

/// Appends entries to a profile's bytes, on a line of their own.
pub fn append(profile: &mut Vec<u8>, carried: &str) {
    if !profile.is_empty() && !profile.ends_with(b"\n") {
        profile.extend_from_slice(if profile.contains(&b'\r') {
            b"\r\n"
        } else {
            b"\n"
        });
    }
    profile.extend_from_slice(carried.as_bytes());
}

/// Writes a file through a temporary one and a rename, so a failed write
/// never leaves half a file.
pub fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write as _;
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".new");
    // On the disk before the rename: a power cut never leaves it empty.
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const SHIPPED: &str = include_str!("../../../dist/wayfarers-codex.me3");
    const SHIPPED_COOP: &str = include_str!("../../../dist/wayfarers-codex-coop.me3");
    const UI_MOD: &str = "\n# my UI mod\n[[packages]]\nid = 'ui'\npath = 'mods/ui'\n";
    const OTHER_DLL: &str =
        "\n[[natives]]\npath = 'mods/fps.dll'\n\n[natives.load_after]\nid = 'x'\n";

    /// A fresh folder next to the test binary.
    fn temp_dir(name: &str) -> PathBuf {
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().join("codex-profile-core").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn set_time(path: &Path, t: SystemTime) {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(t)
            .unwrap();
    }

    /// An unzip over the folder: the release's file, dated to the release.
    fn unzip(path: &Path, text: &str) {
        std::fs::write(path, text).unwrap();
        set_time(
            path,
            SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000),
        );
    }

    /// The player's own edit, a moment after anything before it.
    fn edit(path: &Path, text: &str) {
        std::fs::write(path, text).unwrap();
        set_time(path, SystemTime::now() + Duration::from_secs(5));
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    /// The cases the installers of releases up to 0.5.6 were tested with:
    /// what is carried over, and what is reported as not carried.
    #[test]
    fn reads_the_shared_cases() {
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

    /// The profiles of the zip hold nothing of the player's, so a fresh unpack
    /// has nothing to keep or put back.
    #[test]
    fn the_shipped_profiles_hold_nothing_of_the_players() {
        for (text, coop) in [(SHIPPED, false), (SHIPPED_COOP, true)] {
            assert_eq!(player_entries(text.as_bytes(), coop), Entries::default());
        }
    }

    #[test]
    fn the_arxan_line_is_ours_only_as_shipped() {
        let with = |v: &str| format!("profileVersion = \"v1\"\ndisable_arxan = {v}\n");
        assert_eq!(
            player_entries(with("true").as_bytes(), false),
            Entries::default()
        );
        let changed = player_entries(with("false").as_bytes(), false);
        assert_eq!(changed.not_carried, ["disable_arxan = false"]);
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

    #[test]
    fn a_copy_reads_back_as_written() {
        for (name, profile) in [
            (
                "wayfarers-codex.me3",
                format!("{SHIPPED}{UI_MOD}{OTHER_DLL}"),
            ),
            (
                "wayfarers-codex-coop.me3",
                format!("\u{feff}{SHIPPED_COOP}{OTHER_DLL}").replace('\n', "\r\n"),
            ),
        ] {
            let coop = is_coop(name);
            // As it is appended to a profile (blank lines between tables as
            // plain new lines, the tables' own as they were).
            let carried = player_entries(profile.as_bytes(), coop).carried;
            assert!(carried.contains("[[natives]]"), "{carried:?}");
            let text = record_text(name, "9.9.9", &carried);
            let r = read_record(text.as_bytes(), coop).unwrap();
            assert_eq!(r.version, "9.9.9");
            assert_eq!(r.entries.carried, carried, "{name}");
            assert!(r.entries.not_carried.is_empty());
        }
        let r = read_record(record_text("p.me3", "1", UI_MOD).as_bytes(), false).unwrap();
        assert_eq!(r.entries.kept, ["mods/ui"]);
        // Not a copy: no version line, or nothing in it.
        assert_eq!(read_record(UI_MOD.as_bytes(), false), None);
        assert_eq!(
            read_record(record_text("p", "1", "").as_bytes(), false),
            None
        );
    }

    #[test]
    fn puts_back_only_into_a_profile_that_looks_reset_by_an_update() {
        let record = read_record(record_text("p", "1.0.0", UI_MOD).as_bytes(), false).unwrap();
        let r = Some(&record);
        let shipped = SHIPPED.as_bytes();
        // Another release brought the profile, or it is not newer than the copy.
        assert!(to_restore(shipped, false, r, "1.0.1", false).is_some());
        assert!(to_restore(shipped, false, r, "1.0.0", true).is_some());
        // Same release, changed after the copy: the player removed them.
        assert!(to_restore(shipped, false, r, "1.0.0", false).is_none());
        // Something of the player's is there: never a partial put-back.
        let some = format!("{SHIPPED}{OTHER_DLL}");
        assert!(to_restore(some.as_bytes(), false, r, "1.0.1", true).is_none());
        let other = format!("savefile = 'x'\n{SHIPPED}");
        assert!(to_restore(other.as_bytes(), false, r, "1.0.1", true).is_none());
        assert!(to_restore(b"[[natives]\n", false, r, "1.0.1", true).is_none());
        assert!(to_restore(shipped, false, None, "1.0.1", true).is_none());
        // The co-op profile's Seamless Co-op entry is ours.
        assert!(to_restore(SHIPPED_COOP.as_bytes(), true, r, "1.0.1", false).is_some());
        let bom_crlf = format!("\u{feff}{}", SHIPPED.replace('\n', "\r\n"));
        assert!(to_restore(bom_crlf.as_bytes(), false, r, "1.0.1", false).is_some());
    }

    #[test]
    fn an_unzip_over_puts_the_added_mods_back_once() {
        let dir = temp_dir("unzip");
        let data = dir.join("wayfarers_codex");
        let profile = dir.join("wayfarers-codex.me3");
        let copy = record_path(&data, "wayfarers-codex.me3");
        // First unpack: ready as it is, nothing kept.
        unzip(&profile, SHIPPED);
        assert!(keep_track(&profile, &data, "1.0.0").unwrap().is_empty());
        assert_eq!(read(&profile), SHIPPED);
        assert!(!copy.exists());
        // The player adds two mods; the next start keeps a copy.
        let added = format!("{SHIPPED}{UI_MOD}{OTHER_DLL}");
        edit(&profile, &added);
        assert!(keep_track(&profile, &data, "1.0.0").unwrap().is_empty());
        assert_eq!(
            read(&copy),
            record_text(
                "wayfarers-codex.me3",
                "1.0.0",
                &format!("{UI_MOD}{OTHER_DLL}")
            )
        );
        // A newer zip over it: they come back on its first start, once.
        unzip(&profile, &format!("# newer\n{SHIPPED}"));
        let back = keep_track(&profile, &data, "1.1.0").unwrap();
        assert_eq!(back, ["mods/ui", "mods/fps.dll"]);
        assert_eq!(
            read(&profile),
            format!("# newer\n{SHIPPED}{UI_MOD}{OTHER_DLL}")
        );
        assert!(read(&copy).contains("# version 1.1.0\n"));
        assert!(keep_track(&profile, &data, "1.1.0").unwrap().is_empty());
        assert_eq!(
            read(&profile),
            format!("# newer\n{SHIPPED}{UI_MOD}{OTHER_DLL}")
        );
        // The same zip unpacked again: its date is older than the copy.
        unzip(&profile, &format!("# newer\n{SHIPPED}"));
        assert_eq!(keep_track(&profile, &data, "1.1.0").unwrap().len(), 2);
    }

    /// A copy that is there but cannot be read is not taken for none: the
    /// profile and the copy stay, and the next start puts the mods back.
    #[test]
    fn a_held_copy_is_left_as_it_is() {
        let dir = temp_dir("held");
        let data = dir.join("wayfarers_codex");
        let profile = dir.join("wayfarers-codex.me3");
        let copy = record_path(&data, "wayfarers-codex.me3");
        edit(&profile, &format!("{SHIPPED}{UI_MOD}"));
        keep_track(&profile, &data, "1.0.0").unwrap();
        let kept = read(&copy);
        unzip(&profile, &format!("# newer\n{SHIPPED}"));
        if !crate::kept::hold_for_test(&copy) {
            crate::kept::release_for_test(&copy);
            eprintln!("skipped: files cannot be made unreadable here");
            return;
        }
        let e = keep_track(&profile, &data, "1.1.0").unwrap_err();
        crate::kept::release_for_test(&copy);
        assert!(e.to_string().contains("could not be read"), "{e}");
        assert_eq!(read(&copy), kept);
        assert_eq!(read(&profile), format!("# newer\n{SHIPPED}"));
        assert_eq!(keep_track(&profile, &data, "1.1.0").unwrap(), ["mods/ui"]);
    }

    #[test]
    fn what_the_player_removed_stays_removed() {
        let dir = temp_dir("removed");
        let data = dir.join("wayfarers_codex");
        let profile = dir.join("wayfarers-codex.me3");
        let copy = record_path(&data, "wayfarers-codex.me3");
        edit(&profile, &format!("{SHIPPED}{UI_MOD}{OTHER_DLL}"));
        keep_track(&profile, &data, "1.0.0").unwrap();
        // One removed: the copy follows, the other stays.
        edit(&profile, &format!("{SHIPPED}{OTHER_DLL}"));
        assert!(keep_track(&profile, &data, "1.0.0").unwrap().is_empty());
        assert_eq!(read(&profile), format!("{SHIPPED}{OTHER_DLL}"));
        assert!(!read(&copy).contains("mods/ui"));
        // An update brings back only what was left.
        unzip(&profile, SHIPPED);
        assert_eq!(
            keep_track(&profile, &data, "1.1.0").unwrap(),
            ["mods/fps.dll"]
        );
        // All removed: nothing comes back, now or on the next update.
        edit(&profile, SHIPPED);
        assert!(keep_track(&profile, &data, "1.1.0").unwrap().is_empty());
        assert_eq!(read(&profile), SHIPPED);
        assert!(!copy.exists());
        unzip(&profile, SHIPPED);
        assert!(keep_track(&profile, &data, "1.2.0").unwrap().is_empty());
        assert_eq!(read(&profile), SHIPPED);
    }

    #[test]
    fn the_coop_profile_and_crlf_profiles_too() {
        let dir = temp_dir("coop");
        let data = dir.join("wayfarers_codex");
        let coop = dir.join("wayfarers-codex-coop.me3");
        let crlf = OTHER_DLL.replace('\n', "\r\n");
        let mine = format!("\u{feff}{}{crlf}", SHIPPED_COOP.replace('\n', "\r\n"));
        edit(&coop, &mine);
        keep_track(&coop, &data, "1.0.0").unwrap();
        unzip(&coop, SHIPPED_COOP);
        assert_eq!(keep_track(&coop, &data, "1.1.0").unwrap(), ["mods/fps.dll"]);
        let carried = player_entries(mine.as_bytes(), true).carried;
        assert!(carried.contains("path = 'mods/fps.dll'\r\n"));
        assert_eq!(read(&coop), format!("{SHIPPED_COOP}{carried}"));
        // A profile it cannot read is left alone, and so is the copy.
        let copy = read(&record_path(&data, "wayfarers-codex-coop.me3"));
        edit(&coop, "[[natives]\n");
        assert!(keep_track(&coop, &data, "1.1.0").unwrap().is_empty());
        assert_eq!(read(&coop), "[[natives]\n");
        assert_eq!(read(&record_path(&data, "wayfarers-codex-coop.me3")), copy);
        // No profile: nothing.
        assert!(
            keep_track(&dir.join("none.me3"), &data, "1")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn appends_on_a_line_of_its_own() {
        let mut p = b"a = 1".to_vec();
        append(&mut p, "\n[[packages]]\n");
        assert_eq!(p, b"a = 1\n\n[[packages]]\n");
        let mut p = b"a = 1\r\nb = 2".to_vec();
        append(&mut p, "x");
        assert_eq!(p, b"a = 1\r\nb = 2\r\nx");
    }
}
