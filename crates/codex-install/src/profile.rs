//! The player's own entries in our me3 profiles: an update writes the
//! release's profile and carries them over. The rules are those of
//! `install.sh` (its `player_entries`); both are tested against the cases in
//! `testdata/profiles`.

// Used by the Windows build only; tested everywhere.
#![cfg_attr(not(windows), allow(dead_code))]

use std::io;
use std::path::{Path, PathBuf};

const UNREADABLE: &str = "(the file could not be read safely: copy your own [[packages]] and [[natives]] entries from it)";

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
    pub notices: Vec<Notice>,
}

/// Writes the profile `target`: `new`, then the player's entries of the
/// profile it replaces. `replace` is false when `target` already is the
/// release's own file (the installer run from the install folder). On an
/// error `target` is as it was.
pub fn install(target: &Path, new: &[u8], replace: bool, coop: bool) -> io::Result<Done> {
    let folder = target.parent().unwrap_or(Path::new(""));
    let previous = match std::fs::read(target) {
        Ok(b) => replace.then_some(b),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };

    let mut done = Done::default();
    let mut out = new.to_vec();
    if let Some(bytes) = previous {
        let entries = player_entries(&bytes, coop);
        out.extend_from_slice(entries.carried.as_bytes());
        done.kept = entries.kept;
        if !entries.not_carried.is_empty() {
            done.notices.push(Notice {
                target: target.to_path_buf(),
                old: target.to_path_buf(),
                copy: keep_copy(folder, target, &bytes)?,
                what: entries.not_carried.join("\n"),
            });
        }
    }
    put(target, &out)?;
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

/// Writes a file through a temporary one and a rename, so a failed write
/// never leaves half a file.
pub fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".new");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let done = install(&target, SHIPPED.as_bytes(), true, false).unwrap();
        assert!(done.kept.is_empty() && done.notices.is_empty());
        assert_eq!(std::fs::read(&target).unwrap(), SHIPPED.as_bytes());
        // The shipped profiles hold nothing of the player's.
        for (text, coop) in [(SHIPPED, false), (SHIPPED_COOP, true)] {
            assert_eq!(player_entries(text.as_bytes(), coop), Entries::default());
        }
        std::fs::write(&target, format!("{SHIPPED}{ADDED}")).unwrap();
        for _ in 0..2 {
            let done = install(&target, newer.as_bytes(), true, false).unwrap();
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
            let done = install(&target, SHIPPED.as_bytes(), true, false).unwrap();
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
}
