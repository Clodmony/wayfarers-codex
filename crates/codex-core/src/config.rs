//! Reading and changing single values of `config.toml` (the small subset
//! of TOML the mod writes: `[section]` headers, `key = value` lines and
//! `#` comments), keeping every other line of the file as it was.

/// The text before a `#` comment. A `#` inside a quoted string is kept.
fn strip_comment(line: &str) -> &str {
    let mut quoted = false;
    for (i, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '#' if !quoted => return &line[..i],
            _ => {}
        }
    }
    line
}

fn section_name(line: &str) -> Option<String> {
    let t = strip_comment(line).trim();
    let name = t.strip_prefix('[')?.strip_suffix(']')?;
    Some(name.trim().to_string())
}

fn key_of(line: &str) -> Option<&str> {
    strip_comment(line)
        .split_once('=')
        .map(|(k, _)| k.trim())
        .filter(|k| !k.is_empty())
}

/// The raw values in `[section]`, by key, with their line numbers (from 1),
/// in file order. Strings keep their quotes.
pub fn values(text: &str, section: &str) -> Vec<(String, String, usize)> {
    let mut current = String::new();
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if let Some(name) = section_name(line) {
            current = name;
        } else if current == section
            && let Some((k, v)) = strip_comment(line).split_once('=')
        {
            out.push((k.trim().to_string(), v.trim().to_string(), n + 1));
        }
    }
    out
}

/// A string value without its quotes, if it is a plain quoted string.
pub fn unquote(v: &str) -> Option<&str> {
    v.strip_prefix('"')?
        .strip_suffix('"')
        .filter(|s| !s.contains(['"', '\\']))
}

/// `text` with `key = value` in `[section]` (`value` already in TOML form:
/// `true`, `600`, `"#ffcc00"`). An existing line is replaced in place;
/// otherwise the key is added at the end of the section, and the section
/// at the end of the file (after `header`'s comment lines if the file is
/// new). Every other line stays as it was.
pub fn set(text: &str, section: &str, key: &str, value: &str, header: &str) -> String {
    let setting = format!("{key} = {value}");
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut done = false;
    let mut seen_section = false;
    for line in text.lines() {
        if let Some(name) = section_name(line) {
            if current == section && !done {
                // Before the blank lines that end the section.
                let at = out
                    .iter()
                    .rposition(|l| !l.trim().is_empty())
                    .map_or(0, |i| i + 1);
                out.insert(at, setting.clone());
                done = true;
            }
            current = name;
            seen_section |= current == section;
        } else if current == section && key_of(line) == Some(key) {
            if !done {
                out.push(setting.clone());
                done = true;
            }
            continue;
        }
        out.push(line.to_string());
    }
    if !done {
        if current != section || !seen_section {
            if out.is_empty() {
                out.extend(header.lines().map(String::from));
            } else if out.last().is_some_and(|l| !l.trim().is_empty()) {
                out.push(String::new());
            }
            out.push(format!("[{section}]"));
        }
        out.push(setting);
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
}

/// `text` without `key` in `[section]` (a setting the mod no longer
/// writes). Every other line stays as it was.
pub fn remove(text: &str, section: &str, key: &str) -> String {
    let mut current = String::new();
    let mut out = String::new();
    for line in text.lines() {
        if let Some(name) = section_name(line) {
            current = name;
        } else if current == section && key_of(line) == Some(key) {
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_of_a_section() {
        let text =
            "[lan]\nenabled = true # on\n\n[guide]\ncolor = \"#ff00aa\" # pink\npillar=false\n";
        let v = values(text, "guide");
        assert_eq!(
            v,
            vec![
                ("color".into(), "\"#ff00aa\"".into(), 5),
                ("pillar".into(), "false".into(), 6)
            ]
        );
        assert_eq!(unquote(&v[0].1), Some("#ff00aa"));
        assert_eq!(unquote("true"), None);
        assert_eq!(values(text, "lan")[0].1, "true");
        assert!(values(text, "other").is_empty());
    }

    #[test]
    fn set_keeps_every_other_line() {
        let text = "# mine\n[lan]\nenabled = true\n\n[guide]\npillar = true # keep\narrow = true\n";
        let t = set(text, "guide", "pillar", "false", "");
        assert_eq!(
            t,
            "# mine\n[lan]\nenabled = true\n\n[guide]\npillar = false\narrow = true\n"
        );
        // A new key goes at the end of its section, before the next one.
        let t = set(
            "[guide]\narrow = true\n\n[lan]\nenabled = false\n",
            "guide",
            "trail",
            "false",
            "",
        );
        assert_eq!(
            t,
            "[guide]\narrow = true\ntrail = false\n\n[lan]\nenabled = false\n"
        );
        // A new section goes at the end of the file.
        let t = set(
            "[lan]\nenabled = false\n",
            "guide",
            "color",
            "\"#00ff00\"",
            "",
        );
        assert_eq!(
            t,
            "[lan]\nenabled = false\n\n[guide]\ncolor = \"#00ff00\"\n"
        );
        // A new file starts with the header.
        let t = set("", "guide", "enabled", "true", "# Settings.\n");
        assert_eq!(t, "# Settings.\n[guide]\nenabled = true\n");
        // A '#' in a quoted string is not a comment.
        let t = set(
            "[guide]\ncolor = \"#123456\"\n",
            "guide",
            "color",
            "\"#abcdef\"",
            "",
        );
        assert_eq!(t, "[guide]\ncolor = \"#abcdef\"\n");
    }

    #[test]
    fn remove_takes_only_that_key_of_that_section() {
        let text = "[lan]\nold = 1\n\n[guide]\nold = true # gone\narrow = true\n";
        assert_eq!(
            remove(text, "guide", "old"),
            "[lan]\nold = 1\n\n[guide]\narrow = true\n"
        );
        assert_eq!(remove(text, "guide", "none"), text);
    }
}
