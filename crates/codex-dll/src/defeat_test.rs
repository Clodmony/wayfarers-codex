//! Test-only: a boss's flags set in the game, for the page's defeated state.
//!
//! Enabled only by the file `wayfarers_codex_defeat.txt` next to the DLL, for
//! scripted runs with a copy of the test save (stage 24b). Each line holds
//! the event flags of one boss's rewards (`171 510010`). Once the other
//! checks are done, the flags of the first line that has none set are set,
//! as the game sets them when the boss dies and gives its rewards; the page
//! must then show the boss defeated and its rewards picked up. The result
//! goes to `wayfarers_codex_defeat.json`.

use std::path::Path;

use eldenring::cs::CSEventFlagMan;
use fromsoftware_shared::FromStatic;
use serde::Serialize;

use crate::game::log;

/// Frames in the world, with the other checks done, before the flags are
/// set: the page's stream has sent its first set by then.
const WAIT_FRAMES: u32 = 120;
/// Flags of one boss at most (a line with more is not a boss's).
const MAX_FLAGS: usize = 8;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub finished: bool,
    pub passed: bool,
    pub note: String,
    /// The flags set by this run.
    pub flags: Vec<u32>,
    /// Lines left out because a flag of theirs was set before.
    pub already_set: Vec<Vec<u32>>,
    pub set_unix_ms: u64,
}

pub struct DefeatTest {
    bosses: Vec<Vec<u32>>,
    waited: u32,
    done: bool,
}

/// The flags of a line; `None` for a line that is no list of flags.
fn parse_line(line: &str) -> Option<Vec<u32>> {
    let flags: Vec<u32> = line
        .split_whitespace()
        .map(|f| f.parse().ok().filter(|&f| f > 0))
        .collect::<Option<_>>()?;
    (!flags.is_empty() && flags.len() <= MAX_FLAGS).then_some(flags)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl DefeatTest {
    pub fn from_flag_file(dir: &Path) -> Option<DefeatTest> {
        let text = std::fs::read_to_string(dir.join("wayfarers_codex_defeat.txt")).ok()?;
        let bosses: Vec<Vec<u32>> = text.lines().filter_map(parse_line).collect();
        log(&format!("defeat test enabled: {} bosses", bosses.len()));
        Some(DefeatTest {
            bosses,
            waited: 0,
            done: false,
        })
    }

    /// Called every frame with the player in the world; `ready`: the other
    /// tests are done.
    pub fn step(&mut self, ready: bool, dir: Option<&Path>) {
        if self.done || !ready {
            return;
        }
        self.waited += 1;
        if self.waited < WAIT_FRAMES {
            return;
        }
        self.done = true;
        let report = self.set();
        log(&format!(
            "defeat test finished: passed={}: {}",
            report.passed, report.note
        ));
        if let Some(dir) = dir {
            let json = serde_json::to_string_pretty(&report).unwrap_or_default();
            let _ = std::fs::write(dir.join("wayfarers_codex_defeat.json"), json);
        }
    }

    fn set(&self) -> Report {
        let mut report = Report {
            finished: true,
            ..Default::default()
        };
        let Ok(man) = (unsafe { CSEventFlagMan::instance_mut() }) else {
            report.note = "no event flag manager".into();
            return report;
        };
        let flags = &mut man.virtual_memory_flag;
        for boss in &self.bosses {
            if boss.iter().any(|&f| flags.get_flag(f)) {
                report.already_set.push(boss.clone());
                continue;
            }
            for &f in boss {
                flags.set_flag(f, true);
            }
            report.set_unix_ms = now_ms();
            report.passed = boss.iter().all(|&f| flags.get_flag(f));
            report.flags = boss.clone();
            report.note = format!("flags {boss:?} set");
            return report;
        }
        report.note = format!(
            "every one of the {} bosses had a flag set",
            self.bosses.len()
        );
        report
    }
}

#[cfg(test)]
mod tests {
    use super::parse_line;

    #[test]
    fn lines_of_flags() {
        assert_eq!(parse_line("171 510010"), Some(vec![171, 510010]));
        assert_eq!(parse_line("  530100 "), Some(vec![530100]));
        assert_eq!(parse_line(""), None);
        assert_eq!(parse_line("# Godrick"), None);
        assert_eq!(parse_line("171 x"), None);
        assert_eq!(parse_line("0"), None);
        assert_eq!(parse_line("1 2 3 4 5 6 7 8 9"), None);
    }
}
