//! The walk record: where the player went with the height, and beside it the
//! ways the mod led and what of the gates' flags was on. With it a walk can
//! be checked against the route network: where the player got through though
//! no way was known, or went a much shorter one.
//!
//! - `walk-<map>.bin` (appended, 24 bytes a point, little endian): time in
//!   ms (u64), x, y, height (f32), marks (u32: [`MOUNTED`], [`INSIDE`]). A
//!   point with x = NaN starts a new piece. Unlike the trail it goes on in
//!   small dungeons. The trail files stay as they are, for older versions.
//! - `ways.jsonl` (appended, a line each): `{"t", "way": …}` for a way shown,
//!   `{"t", "on": […], "off": […]}` for the gates' flags; one with `"all"`
//!   gives all that are on.

use std::io::{Seek, SeekFrom, Write};
use std::path::Path;

use serde_json::{Value, json};

use crate::coords::MapName;
use crate::paths::Point;

pub const MOUNTED: u32 = 1;
/// In a small dungeon, or another place no map draws.
pub const INSIDE: u32 = 2;
/// The file of the ways and flags.
pub const WAYS: &str = "ways.jsonl";
const RECORD: usize = 24;
/// Points this near the line between their neighbours are left out...
const OFF_LINE_M: f32 = 0.5;
/// ... but the points are never further apart than this,
const STEP_M: f32 = 8.0;
/// nor longer, with any move.
const STEP_MS: u64 = 10_000;
const MOVE_M: f32 = 0.3;
/// Standing this long is a stop.
const STILL_MS: u64 = 2_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkPoint {
    pub t: u64,
    pub at: Point,
    pub marks: u32,
}

/// The file of one map's walk.
pub fn file(map: MapName) -> String {
    format!("walk-{}.bin", map.as_str())
}

fn dist(a: &Point, b: &Point) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// How far `p` lies from the line `a` to `b`.
fn off_line(a: &Point, b: &Point, p: &Point) -> f32 {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let l = d.iter().map(|v| v * v).sum::<f32>();
    let t = (0..3).map(|i| (p[i] - a[i]) * d[i]).sum::<f32>() / l.max(1e-6);
    let t = t.clamp(0., 1.);
    dist(p, &[a[0] + t * d[0], a[1] + t * d[1], a[2] + t * d[2]])
}

/// Leaves out the points that lie on the line between the others.
pub fn thinned(points: &[Point]) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::new();
    let mut from = 0;
    for i in 0..points.len() {
        let Some(last) = out.last() else {
            out.push(points[i]);
            continue;
        };
        if points[from + 1..i]
            .iter()
            .any(|p| off_line(last, &points[i], p) > OFF_LINE_M)
        {
            from = i - 1;
            out.push(points[from]);
        }
    }
    if points.len() > 1 {
        out.extend(points.last());
    }
    out
}

/// What is not written yet, and the points not decided on.
#[derive(Debug, Default)]
pub(super) struct Walk {
    pending: Vec<(MapName, Option<WalkPoint>)>,
    lines: Vec<String>,
    last: Option<(MapName, WalkPoint)>,
    held: Vec<WalkPoint>,
}

impl Walk {
    fn keep(&mut self, map: MapName, p: WalkPoint) {
        self.pending.push((map, Some(p)));
        self.last = Some((map, p));
        self.held.clear();
    }

    /// The walk ends here: a load screen, a warp, a pause.
    pub(super) fn end(&mut self) {
        if let (Some((map, _)), Some(&p)) = (self.last, self.held.last()) {
            self.keep(map, p);
        }
        self.last = None;
    }

    pub(super) fn add(&mut self, map: MapName, p: WalkPoint) {
        if (self.last)
            .is_some_and(|(m, l)| m != map || dist(&l.at, &p.at) > super::JUMP_M || p.t < l.t)
        {
            self.end();
        }
        let Some((_, last)) = self.last else {
            self.pending.push((map, None));
            self.keep(map, p);
            return;
        };
        let before = self.held.last().copied().unwrap_or(last);
        if last.marks != p.marks {
            if before != last {
                self.keep(map, before);
            }
            self.keep(map, p);
            return;
        }
        if dist(&before.at, &p.at) < MOVE_M {
            // Standing: where they stopped belongs to the walk.
            if before != last && p.t - before.t > STILL_MS {
                self.keep(map, before);
            }
            return;
        }
        let bends = |q: &WalkPoint| off_line(&last.at, &p.at, &q.at) > OFF_LINE_M;
        if before != last
            && (dist(&last.at, &p.at) > STEP_M
                || p.t - last.t > STEP_MS
                || self.held.iter().any(bends))
        {
            self.keep(map, before);
        }
        self.held.push(p);
    }

    pub(super) fn line(&mut self, v: &Value) {
        self.lines.push(v.to_string());
    }

    pub(super) fn forget(&mut self) {
        *self = Walk::default();
    }

    pub(super) fn is_empty(&self) -> bool {
        self.pending.is_empty() && self.lines.is_empty()
    }

    /// Appends what came since the last time.
    pub(super) fn save(&mut self, dir: &Path) -> Result<(), String> {
        let mut by_map = std::collections::BTreeMap::<MapName, Vec<u8>>::new();
        for (m, p) in self.pending.drain(..) {
            let buf = by_map.entry(m).or_default();
            let p = p.unwrap_or(WalkPoint {
                t: 0,
                at: [f32::NAN; 3],
                marks: 0,
            });
            buf.extend_from_slice(&p.t.to_le_bytes());
            p.at.iter()
                .for_each(|v| buf.extend_from_slice(&v.to_le_bytes()));
            buf.extend_from_slice(&p.marks.to_le_bytes());
        }
        let mut wrong = Ok(());
        for (m, buf) in by_map {
            let name = file(m);
            // Half a point at the end would shift every one after it.
            let whole = |len: u64, _: &mut std::fs::File| Ok(len - len % RECORD as u64);
            if let Err(e) = append(&dir.join(&name), &buf, whole) {
                wrong = Err(format!("{name}: {e}"));
            }
        }
        if !self.lines.is_empty() {
            let text = std::mem::take(&mut self.lines).join("\n") + "\n";
            // A line cut in the middle ends there: the reader leaves it out.
            let text = format!("\n{text}");
            if let Err(e) = append(&dir.join(WAYS), text.as_bytes(), |len, _| Ok(len)) {
                wrong = Err(format!("{WAYS}: {e}"));
            }
        }
        wrong
    }
}

/// Writes at the end `whole` finds, cutting what is over it.
fn append(
    path: &Path,
    bytes: &[u8],
    whole: impl Fn(u64, &mut std::fs::File) -> std::io::Result<u64>,
) -> std::io::Result<()> {
    // Not in append mode: cutting needs full write access on Windows.
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)?;
    let len = f.metadata()?.len();
    let end = whole(len, &mut f)?;
    if end != len {
        f.set_len(end)?;
    }
    f.seek(SeekFrom::Start(end))?;
    f.write_all(bytes)
}

/// The pieces of a walk file, the points since `since`.
pub fn read(bytes: &[u8], since: u64) -> Vec<Vec<WalkPoint>> {
    let mut pieces: Vec<Vec<WalkPoint>> = vec![Vec::new()];
    for r in bytes.as_chunks::<RECORD>().0 {
        let f = |i: usize| f32::from_le_bytes([r[i], r[i + 1], r[i + 2], r[i + 3]]);
        let p = WalkPoint {
            t: u64::from_le_bytes(r[0..8].try_into().unwrap_or_default()),
            at: [f(8), f(12), f(16)],
            marks: u32::from_le_bytes([r[20], r[21], r[22], r[23]]),
        };
        if p.at[0].is_nan() {
            pieces.push(Vec::new());
        } else if p.t >= since
            && p.at.iter().all(|v| v.is_finite())
            && let Some(last) = pieces.last_mut()
        {
            last.push(p);
        }
    }
    pieces.retain(|p| !p.is_empty());
    pieces
}

/// The lines of the ways file since `since`, and before them all flags that
/// were on by then.
pub fn read_lines(bytes: &[u8], since: u64) -> Vec<Value> {
    let mut on = std::collections::BTreeSet::new();
    let mut known = None;
    let mut out = Vec::new();
    for v in String::from_utf8_lossy(bytes)
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
    {
        let Some(t) = v["t"].as_u64() else { continue };
        if t >= since {
            out.push(v);
            continue;
        }
        let list = |k: &str| {
            let l = v[k].as_array().cloned().unwrap_or_default();
            l.into_iter().filter_map(|f| f.as_u64()).collect::<Vec<_>>()
        };
        if v["all"] == true {
            on.clear();
        }
        if v["on"].is_array() || v["off"].is_array() {
            on.extend(list("on"));
            list("off").iter().for_each(|f| {
                on.remove(f);
            });
            known = Some(t);
        }
    }
    if known.is_some() {
        out.insert(0, json!({ "t": since, "all": true, "on": on }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(t: u64, x: f32, y: f32, h: f32) -> WalkPoint {
        WalkPoint {
            t,
            at: [x, y, h],
            marks: 0,
        }
    }

    fn kept(w: &Walk) -> Vec<Option<Point>> {
        w.pending.iter().map(|p| p.1.map(|p| p.at)).collect()
    }

    #[test]
    fn a_straight_walk_takes_few_points_and_a_bend_or_a_drop_stays() {
        let mut w = Walk::default();
        // 20 m straight, round a corner, off a ledge 6 m high.
        for i in 0..=20 {
            w.add(MapName::Overworld, at(i * 200, i as f32, 0., 9.));
        }
        for i in 1..=6 {
            w.add(MapName::Overworld, at(4_000 + i * 200, 20., i as f32, 9.));
        }
        for i in 1..=6 {
            w.add(
                MapName::Overworld,
                at(5_200 + i * 100, 20., 6., 9. - i as f32),
            );
        }
        w.end();
        let k = kept(&w);
        assert_eq!(k[0], None);
        assert!(k.len() < 11, "{k:?}");
        for p in [[0., 0., 9.], [20., 6., 9.], [20., 6., 3.]] {
            let near = |q: &Option<Point>| q.is_some_and(|q| dist(&q, &p) < 1.1);
            assert!(k.iter().any(near), "{p:?} of {k:?}");
        }
    }

    #[test]
    fn it_is_read_back_as_it_was_and_half_a_point_harms_nothing() {
        let dir = std::env::temp_dir().join(format!("codex-walk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut w = Walk::default();
        w.add(MapName::Dlc, at(1_000, 1., 2., 3.));
        w.add(MapName::Dlc, at(2_000, 200., 2., 3.));
        w.save(&dir).unwrap();
        let path = dir.join(file(MapName::Dlc));
        let mut bytes = std::fs::read(&path).unwrap();
        bytes.extend([7; 5]);
        std::fs::write(&path, bytes).unwrap();
        w.add(
            MapName::Dlc,
            WalkPoint {
                marks: MOUNTED,
                ..at(3_000, 201., 2., 4.)
            },
        );
        w.save(&dir).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let got = read(&bytes, 0);
        assert_eq!(got.len(), 2);
        assert_eq!(got[1].len(), 2);
        assert_eq!((got[1][1].at, got[1][1].marks), ([201., 2., 4.], MOUNTED));
        assert_eq!(read(&bytes, 2_500), vec![vec![got[1][1]]]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_part_of_the_lines_starts_with_what_was_open_by_then() {
        let text = "{\"t\":1,\"all\":true,\"on\":[5,6]}\n{\"t\":2,\"on\":[7],\"off\":[5]}\n\
                    {\"t\":3,\"wa\n{\"t\":9,\"on\":[8],\"off\":[]}\n";
        let got = read_lines(text.as_bytes(), 4);
        assert_eq!(got[0], json!({ "t": 4, "all": true, "on": [6, 7] }));
        assert_eq!((got.len(), &got[1]["on"][0]), (2, &json!(8)));
    }

    #[test]
    fn a_way_keeps_its_bends() {
        let line: Vec<Point> = (0..=10).map(|i| [i as f32, 0., 0.]).collect();
        assert_eq!(thinned(&line), [[0., 0., 0.], [10., 0., 0.]]);
        let bent = [[0., 0., 0.], [5., 0., 0.], [5., 5., 0.], [5., 9., 0.]];
        assert_eq!(thinned(&bent), [bent[0], bent[1], bent[3]]);
        assert!(thinned(&[]).is_empty());
    }
}
