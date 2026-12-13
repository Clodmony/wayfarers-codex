//! Coverage of the enemy name table (stage 37) over the enemy rows the
//! game's map layouts place: how many of them get a name (the game's own
//! or the table's), how many are critters, and which models stay
//! `Unknown enemy`. `tests/data/enemy-rows.tsv` holds the rows (ids and
//! counts only, no game files). `-- --nocapture` prints the report.

use std::collections::{BTreeMap, BTreeSet};

use codex_core::kills::{ENEMY_NAMES, enemy_name, is_critter, lookup};

struct Row {
    model: u32,
    param: i32,
    game_named: bool,
    parts: u32,
}

fn rows() -> Vec<Row> {
    include_str!("data/enemy-rows.tsv")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            assert_eq!(f.len(), 5, "{l}");
            Row {
                model: f[0].parse().unwrap(),
                param: f[1].parse().unwrap(),
                game_named: f[3] == "1",
                parts: f[4].parse().unwrap(),
            }
        })
        .collect()
}

/// The game's name stands in for a named row (the test has no texts).
fn name(r: &Row) -> Option<&'static str> {
    let game = r.game_named.then_some("(the game's name)");
    enemy_name(game, r.model, r.param, ENEMY_NAMES)
}

#[test]
fn coverage_report() {
    let rows = rows();
    let all: u32 = rows.iter().map(|r| r.parts).sum();
    let (mut game, mut table, mut critters) = (0, 0, 0);
    let mut unknown: BTreeMap<u32, u32> = BTreeMap::new();
    let mut names: BTreeSet<&str> = BTreeSet::new();
    for r in &rows {
        match name(r) {
            Some(_) if r.game_named => game += r.parts,
            Some(n) => {
                table += r.parts;
                names.insert(n);
                if is_critter(None, r.model, r.param, ENEMY_NAMES) {
                    critters += r.parts;
                }
            }
            None => *unknown.entry(r.model).or_insert(0) += r.parts,
        }
    }
    let unknown_parts: u32 = unknown.values().sum();
    let pct = |n: u32| f64::from(n) * 100.0 / f64::from(all);
    println!(
        "enemy rows placed in the map layouts: {} rows, {all} parts",
        rows.len()
    );
    println!("  named by the game:  {game:>6} ({:.1} %)", pct(game));
    println!(
        "  named by the table: {table:>6} ({:.1} %), {} names; critters {critters} ({:.1} %)",
        pct(table),
        names.len(),
        pct(critters)
    );
    println!(
        "  Unknown enemy:      {unknown_parts:>6} ({:.1} %)",
        pct(unknown_parts)
    );
    let mut top: Vec<(u32, u32)> = unknown.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    println!(
        "  unknown by model: {}",
        top.iter()
            .map(|(m, n)| format!("c{m:04} {n}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    // Today: about 97 %. Most of the rest are the game's invisible event
    // characters (c0100–c0130, c1000), which cannot be killed.
    assert!(pct(game + table) >= 95.0, "{:.1} %", pct(game + table));
    let dummies: u32 = top
        .iter()
        .filter(|(m, _)| matches!(m, 100 | 110 | 120 | 130 | 1000))
        .map(|(_, n)| n)
        .sum();
    assert!(
        pct(unknown_parts - dummies) < 2.0,
        "real enemies left unknown: {top:?}"
    );
}

#[test]
fn every_table_entry_names_placed_enemies() {
    let rows = rows();
    for n in ENEMY_NAMES {
        // A model's own entry beside its ranges is the fallback for rows
        // the layouts do not place (a later game version's).
        let ranged = ENEMY_NAMES
            .iter()
            .any(|x| x.model == n.model && x.params.is_some());
        if n.params.is_none() && ranged {
            continue;
        }
        let hits: u32 = rows
            .iter()
            .filter(|r| !r.game_named && lookup(r.model, r.param, ENEMY_NAMES) == Some(n))
            .map(|r| r.parts)
            .sum();
        assert!(hits > 0, "no placed enemy row gets {n:?}");
    }
}
