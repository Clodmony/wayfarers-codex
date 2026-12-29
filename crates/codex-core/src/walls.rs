//! Nearby walls. Geometry uses map metres [east, south, height]. A miss
//! is never evidence for closing a walk, even when a player has stopped.
use crate::coords::MapName;
use crate::kept::Kept;
use crate::paths::Point;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub map: MapName,
    pub ends: [Point; 2],
}

impl Link {
    pub(crate) fn same(self, other: Self) -> bool {
        self.map == other.map
            && (self.ends == other.ends || self.ends == [other.ends[1], other.ends[0]])
    }

    pub fn near(self, map: MapName, p: Point) -> bool {
        self.map == map
            && self
                .ends
                .iter()
                .all(|q| (q[0] - p[0]).hypot(q[1] - p[1]) <= 22. && (q[2] - p[2]).abs() <= 3.)
    }

    fn length(self) -> f32 {
        let [a, b] = self.ends;
        (b[0] - a[0]).hypot(b[1] - a[1])
    }

    fn at(self, metres: f32, side: f32, height: f32) -> Point {
        let [a, b] = self.ends;
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let n = self.length();
        [
            a[0] + (metres * dx - side * dy) / n,
            a[1] + (metres * dy + side * dx) / n,
            a[2] + height + metres * (b[2] - a[2]) / n,
        ]
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Wall {
    pub id: u64,
    pub link: Link,
    pub manual: bool,
}

#[derive(Default, Serialize, Deserialize)]
pub(crate) struct Book {
    #[serde(skip)]
    file: Option<PathBuf>,
    plan: String,
    pub closed: Vec<Wall>,
    last: u64,
    /// `walls.json` is there but could not be read (the page's sentence):
    /// never saved over, read again at the next save.
    #[serde(skip)]
    held: Option<String>,
}

const LIMIT: usize = 512;

impl Book {
    pub fn load(dir: Option<&Path>) -> Self {
        #[derive(Deserialize)]
        struct Plan {
            fingerprint: String,
        }
        let Some(dir) = dir else {
            return Self::default();
        };
        let file = dir.parent().map(|p| p.join("walls.json"));
        let plan = std::fs::read(dir.join("paths.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Plan>(&b).ok())
            .map(|p| p.fingerprint)
            .unwrap_or_default();
        let mut held = None;
        let saved = match file.as_ref().map(|p| (p, crate::kept::read_kept(p))) {
            None | Some((_, Kept::Missing)) => None,
            Some((_, Kept::Held(why))) => {
                held = Some(crate::kept::held_sentence("walls.json", &why));
                None
            }
            Some((p, Kept::Read(b))) => {
                let book = Self::parse(&b);
                if book.is_none() {
                    // Kept: the next save would overwrite it.
                    let _ = std::fs::rename(p, p.with_extension("json.unreadable"));
                }
                book
            }
        };
        let mut book = saved.unwrap_or_default();
        // Another build of the ways has other links. What the player marked
        // closes the ground there all the same, what the guide found it
        // finds again.
        if book.plan != plan {
            book.closed.retain(|w| w.manual);
        }
        Self {
            file,
            plan,
            held,
            ..book
        }
    }

    /// A walls file's book, if it parses and holds together.
    fn parse(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice::<Self>(bytes).ok().filter(|b| {
            b.closed.len() <= LIMIT
                && b.last < u64::MAX
                && b.closed.iter().enumerate().all(|(i, w)| {
                    w.id > 0
                        && w.id <= b.last
                        && w.link.ends.iter().flatten().all(|v| v.abs() < 1e6)
                        && b.closed[..i]
                            .iter()
                            .all(|x| x.id != w.id && !x.link.same(w.link))
                })
        })
    }

    /// Why `walls.json` is not saved, if it is held.
    pub fn problem(&self) -> Option<&str> {
        self.held.as_deref()
    }

    /// The closed links of a map, and whether the player marked each.
    pub fn links(&self, map: MapName) -> impl Iterator<Item = ([Point; 2], bool)> + '_ {
        self.closed
            .iter()
            .filter(move |w| w.link.map == map)
            .map(|w| (w.link.ends, w.manual))
    }

    pub fn close(&mut self, link: Link, manual: bool) -> Option<Wall> {
        if self.closed.len() >= LIMIT || self.closed.iter().any(|w| w.link.same(link)) {
            return None;
        }
        self.last = self.last.checked_add(1)?;
        let wall = Wall {
            id: self.last,
            link,
            manual,
        };
        self.closed.push(wall);
        Some(wall)
    }

    pub fn reopen(&mut self, id: u64, manual: bool) -> Option<Wall> {
        let i = self
            .closed
            .iter()
            .position(|w| w.id == id && (manual || !w.manual))?;
        Some(self.closed.remove(i))
    }

    /// Saves the walls; false if that failed. A held file is read again
    /// first: still held, nothing is written; readable, its walls are
    /// taken and the ones closed meanwhile added to them.
    pub fn save(&mut self) -> bool {
        let Some(p) = self.file.clone() else {
            return false;
        };
        if self.held.is_some() {
            let file = match crate::kept::read_once(&p) {
                Kept::Held(_) => return false,
                Kept::Missing => None,
                Kept::Read(b) => Self::parse(&b),
            };
            self.held = None;
            if let Some(mut f) = file {
                if f.plan != self.plan {
                    f.closed.retain(|w| w.manual);
                }
                for w in std::mem::take(&mut self.closed) {
                    f.close(w.link, w.manual);
                }
                self.closed = f.closed;
                self.last = f.last;
            }
        }
        crate::store::write_atomic(&p, &serde_json::to_vec(self).unwrap()).is_ok()
    }
}

// The measured controller is 0.40 m in radius and 1.50 m high. Test
// overlapping diameters at each step. With four neighbours every move
// follows a tested diameter, including a sideways move around a pillar.
const RADIUS: f32 = 0.40;
const PITCH: f32 = 0.45;
const RISE: f32 = 0.45;
const FLOOR_PROBE_HEIGHT: f32 = 0.85;
const HALF: usize = 9;
const WIDTH: usize = HALF * 2 + 1;
const HEIGHTS: [f32; 3] = [0.52, 0.95, 1.40];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Evidence {
    Unknown,
    Wall,
    Free,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Check {
    pub link: Link,
    pub reopen: Option<u64>,
    pub(crate) serial: u64,
}

#[derive(Clone, Copy, Default)]
enum Cell {
    #[default]
    Unseen,
    Floor(f32),
    Clear(f32),
    Solid(f32),
    Missing,
}

impl Cell {
    fn height(self) -> Option<f32> {
        match self {
            Self::Floor(z) | Self::Clear(z) | Self::Solid(z) => Some(z),
            _ => None,
        }
    }
}

/// File collision can exclude an actor, but some asset rows say too
/// little to decide whether the piece can move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backing {
    Fixed,
    Uncertain,
    Absent,
}

#[derive(Default)]
pub(crate) struct Pressure {
    start: Option<(Point, std::time::Instant, std::time::Instant)>,
}

impl Pressure {
    pub fn update(&mut self, link: Link, at: Point, input: [f32; 2], now: std::time::Instant) {
        let [a, b] = link.ends;
        let len = link.length();
        let (x, y) = ((b[0] - a[0]) / len, (b[1] - a[1]) / len);
        let (dx, dy) = (at[0] - a[0], at[1] - a[1]);
        let along = x * dx + y * dy;
        // Require real input down this walk, close to it, facing the
        // destination. Waiting, holding a menu and walking into a wall
        // beside another link are not votes.
        if !((-0.85..len).contains(&along)
            && (dx * y - dy * x).abs() < 1.1
            && (at[2] - a[2]).abs() < 1.5
            && x * input[0] + y * input[1] > 0.7)
        {
            self.start = None;
        } else if let Some((anchor, _, last)) = &mut self.start
            && now.saturating_duration_since(*last).as_millis() < 200
            && (at[0] - anchor[0]).hypot(at[1] - anchor[1]) < 0.25
            && (at[2] - anchor[2]).abs() < 0.25
        {
            *last = now;
        } else {
            self.start = Some((at, now, now));
        }
    }

    pub fn stuck(&self, now: std::time::Instant) -> bool {
        self.start.is_some_and(|(_, began, last)| {
            now.saturating_duration_since(last).as_millis() < 200
                && last.duration_since(began).as_secs() >= 2
        })
    }
}

/// A lazy flood fill. Route through unmeasured cells first, then test
/// that route. A new obstacle or step invalidates the candidate path,
/// but all readings survive until this check finishes. Start probing
/// alternative paths at the last obstruction. This avoids surveying the
/// entire approach just to prove a barrier across it.
pub struct Sweep {
    pub check: Check,
    step: f32,
    cells: Vec<Cell>,
    parent: Vec<usize>,
    queue: Vec<usize>,
    path: Vec<usize>,
    column: usize,
    body: usize,
    ends: usize,
}

impl Sweep {
    pub fn new(check: Check) -> Self {
        let len = check.link.length();
        let steps = (len / PITCH).ceil().clamp(2., 100.) as usize;
        let n = WIDTH * (steps + 1);
        Self {
            check,
            step: len / steps as f32,
            cells: vec![Cell::Unseen; n],
            parent: vec![0; n],
            queue: Vec::with_capacity(n),
            path: Vec::with_capacity(steps + WIDTH),
            column: 0,
            body: 0,
            ends: 0,
        }
    }

    /// The offline verifier and the survey use exactly the live probes.
    pub fn measure(link: Link, mut ray: impl FnMut(Point, Point) -> Option<Point>) -> Evidence {
        let mut s = Self::new(Check {
            link,
            reopen: None,
            serial: 0,
        });
        loop {
            if let Some(result) = s.advance(&mut ray) {
                return result;
            }
        }
    }

    fn goal(&self) -> usize {
        self.cells.len() - 1 - HALF
    }

    fn point(&self, i: usize) -> Point {
        self.check.link.at(
            (i / WIDTH) as f32 * self.step,
            (i % WIDTH) as f32 * PITCH - HALF as f32 * PITCH,
            0.,
        )
    }

    fn high_step(&self, i: usize, j: usize) -> bool {
        matches!((self.cells[i].height(), self.cells[j].height()), (Some(a), Some(b)) if (a-b).abs() > RISE)
    }

    fn route(&mut self) -> Option<Evidence> {
        self.queue.clear();
        self.parent.fill(usize::MAX);
        // The graph points are cell centres rounded to a quarter metre.
        // A player can be standing beside one, even touching a jamb.
        // Permit a landing within a metre on the same floor at either end.
        let goal = self.goal();
        let inset = self.cells.len() >= WIDTH * 6;
        let mut incomplete = false;
        for j in [HALF, HALF - 1, HALF + 1, HALF - 2, HALF + 2, HALF + WIDTH] {
            if (j == HALF + WIDTH && !inset) || self.high_step(HALF, j) {
                continue;
            }
            match self.cells[j] {
                Cell::Missing => incomplete = true,
                Cell::Solid(_) => (),
                _ => {
                    self.parent[j] = j;
                    self.queue.push(j);
                }
            }
        }
        let mut head = 0;
        let mut edge = None;
        while head < self.queue.len() {
            let i = self.queue[head];
            head += 1;
            if i.is_multiple_of(WIDTH) || i % WIDTH == WIDTH - 1 {
                // Keep the outside row for detecting unfinished detours.
                // Prove an escape only if every step up to it is usable.
                edge.get_or_insert(i);
                continue;
            }
            if (i.abs_diff(goal) <= 2 || (inset && i == goal - WIDTH)) && !self.high_step(i, goal) {
                return self.trace(i, Evidence::Free);
            }
            for j in [i + WIDTH, i + 1, i.wrapping_sub(1), i.wrapping_sub(WIDTH)] {
                if j >= self.cells.len()
                    || (j % WIDTH).abs_diff(i % WIDTH) > 1
                    || self.parent[j] != usize::MAX
                    || self.high_step(i, j)
                {
                    continue;
                }
                match self.cells[j] {
                    Cell::Missing => incomplete = true,
                    Cell::Solid(_) => (),
                    _ => {
                        self.parent[j] = i;
                        self.queue.push(j);
                    }
                }
            }
        }
        if !incomplete && let Some(i) = edge {
            return self.trace(i, Evidence::Unknown);
        }
        // A floor ray can hit ground inside an asset. Exhausting a search
        // from there says nothing about a player approaching on foot.
        // Verify one usable start before reporting a wall. The first
        // queued cell is a seed, so this costs at most one cell per try.
        if incomplete || self.queue.is_empty() {
            return Some(Evidence::Unknown);
        }
        self.trace(self.queue[0], Evidence::Wall)
    }

    fn trace(&mut self, i: usize, result: Evidence) -> Option<Evidence> {
        let mut j = i;
        loop {
            if !matches!(self.cells[j], Cell::Clear(_)) {
                self.path.push(j);
            }
            if j == self.parent[j] {
                break;
            }
            j = self.parent[j];
        }
        if self.path.is_empty() {
            return Some(result);
        }
        self.path
            .sort_by_key(|j| std::cmp::Reverse((j / WIDTH).abs_diff(self.column)));
        None
    }

    /// Spend at most one ray. Both endpoints must be on the expected
    /// floor, even if the first few centimetres are already obstructed.
    pub fn advance(&mut self, ray: impl FnOnce(Point, Point) -> Option<Point>) -> Option<Evidence> {
        let link = self.check.link;
        let [a, b] = link.ends;
        if self.ends < 2 {
            if !(0.75..=44.).contains(&link.length()) || (a[2] - b[2]).abs() > 1. {
                return Some(Evidence::Unknown);
            }
            let i = if self.ends == 0 { HALF } else { self.goal() };
            let [x, y, h] = self.point(i);
            let Some([_, _, z]) = ray([x, y, h + 0.6], [x, y, h - 0.6]) else {
                return Some(Evidence::Unknown);
            };
            if !z.is_finite() || (z - h).abs() > 0.50 {
                return Some(Evidence::Unknown);
            }
            self.cells[i] = Cell::Floor(z);
            self.ends += 1;
            return None;
        }
        if self.path.is_empty()
            && let Some(e) = self.route()
        {
            if e != Evidence::Wall {
                return Some(e);
            }
            // The short endpoint rays can start below a second surface
            // seen by every neighbouring step. Check both anchors from
            // the same height as the steps before trusting a barrier.
            let i = if self.ends == 2 { HALF } else { self.goal() };
            let [x, y, h] = self.point(i);
            let hit = ray([x, y, h + FLOOR_PROBE_HEIGHT], [x, y, h - 16.]);
            if !matches!((hit, self.cells[i].height()),
                (Some([_, _, z]), Some(floor)) if (z - floor).abs() <= RISE)
            {
                return Some(Evidence::Unknown);
            }
            self.ends += 1;
            return (self.ends == 4).then_some(Evidence::Wall);
        }
        let i = *self.path.last().unwrap();
        let [x, y, h] = self.point(i);
        let Some(z) = self.cells[i].height() else {
            // A deep, measured landing is a real step down. A miss,
            // even over a cliff, is never evidence of a blocked walk.
            if let Some([_, _, z]) = ray([x, y, h + FLOOR_PROBE_HEIGHT], [x, y, h - 16.])
                && z.is_finite()
                && (z - h).abs() <= 16.
            {
                self.cells[i] = Cell::Floor(z);
                // Only a measured rise between adjacent cells is a step.
                let prev = self.parent[i];
                let next = [i + WIDTH, i + 1, i.wrapping_sub(1), i.wrapping_sub(WIDTH)]
                    .into_iter()
                    .find(|&j| self.parent.get(j) == Some(&i) && self.high_step(i, j));
                if self.high_step(i, prev)
                    || next.is_some()
                    || (prev == i && self.high_step(HALF, i))
                    || (i >= self.goal() - WIDTH && self.high_step(i, self.goal()))
                {
                    self.path.clear();
                    self.column = i / WIDTH;
                }
            } else {
                self.cells[i] = Cell::Missing;
                self.column = i / WIDTH;
                self.path.clear();
            }
            return None;
        };
        let scale = RADIUS / link.length();
        let (dx, dy) = ((b[0] - a[0]) * scale, (b[1] - a[1]) * scale);
        let (u, v) = if self.body.is_multiple_of(2) {
            (dx, dy)
        } else {
            (-dy, dx)
        };
        let height = z + HEIGHTS[self.body / 2];
        if ray([x - u, y - v, height], [x + u, y + v, height]).is_some() {
            self.cells[i] = Cell::Solid(z);
            self.column = i / WIDTH;
            self.path.clear();
            self.body = 0;
        } else {
            self.body += 1;
            if self.body == 2 * HEIGHTS.len() {
                self.cells[i] = Cell::Clear(z);
                self.body = 0;
                self.path.pop();
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::{GraphBuilder, NoteKind};

    fn link() -> Link {
        Link {
            map: MapName::Overworld,
            ends: [[0., 0., 0.], [6., 0., 0.]],
        }
    }

    // A finite, two-sided vertical panel and a measured floor profile.
    fn survey(
        floor: impl Fn(f32, f32) -> Option<f32>,
        panel: impl Fn(f32, f32, f32) -> bool,
    ) -> Evidence {
        let mut rays = 0;
        Sweep::measure(link(), |a, b| {
            rays += 1;
            assert!(rays < 3000);
            if a[2] != b[2] {
                return floor(a[0], a[1])
                    .filter(|&h| h <= a[2] && h >= b[2])
                    .map(|h| [a[0], a[1], h]);
            }
            let x = if a[1] < 0. { 2.8 } else { 3.2 };
            (a[0] <= x && x <= b[0] && panel(x, a[1], a[2])).then_some([x, a[1], a[2]])
        })
    }

    #[test]
    fn body_search_detours_around_furniture_and_through_offset_openings() {
        use Evidence::*;
        // A level detour reaching the edge of the window remains open.
        assert_eq!(survey(|_, _| Some(0.), |_, _, _| true), Unknown);
        let floor = |_, y: f32| Some(if y.abs() < 3.5 { 0. } else { -2. });
        assert_eq!(survey(floor, |_, y, _| (y - 1.8).abs() > 0.6), Free);
        assert_eq!(survey(floor, |_, y, _| y.abs() < 1.5), Free);
        assert_eq!(survey(floor, |_, _, _| true), Wall);
        assert_eq!(survey(floor, |_, _, h| h > 1.35), Wall);
        assert_eq!(survey(floor, |_, _, h| h < 0.65), Wall);
    }

    #[test]
    fn a_floor_inside_a_solid_asset_is_not_a_starting_stance() {
        let measure = |width: f32| {
            Sweep::measure(link(), |a, b| {
                if a[2] != b[2] {
                    return Some([a[0], a[1], 0.]);
                }
                let x = (a[0] + b[0]) * 0.5;
                let y = (a[1] + b[1]) * 0.5;
                (x < 1. && y.abs() < width).then_some(a)
            })
        };
        assert_eq!(measure(1.), Evidence::Unknown);
        assert_eq!(measure(0.7), Evidence::Free);
    }

    #[test]
    fn different_floor_layers_at_the_same_point_do_not_prove_a_step() {
        // A level bed and a second sheet just above the origin of the
        // short endpoint probes, as on the Lake of Rot.
        let result = Sweep::measure(link(), |a, b| {
            (a[2] != b[2]).then(|| [a[0], a[1], if a[2] >= 0.67 { 0.67 } else { 0.19 }])
        });
        assert_eq!(result, Evidence::Unknown);
    }

    #[test]
    fn need_support_and_a_manageable_step_at_every_point() {
        use Evidence::*;
        let clear = |_, _, _| false;
        assert_eq!(
            survey(
                |x, _| Some(if (2.0..4.).contains(&x) { 0.3 } else { 0. }),
                clear
            ),
            Free
        );
        assert_eq!(
            survey(
                |x, y| Some(if y.abs() >= 3.5 {
                    -2.
                } else if (2.0..4.).contains(&x) {
                    0.7
                } else {
                    0.
                }),
                clear
            ),
            Wall
        );
        assert_eq!(
            survey(|x, _| (!(2.0..4.).contains(&x)).then_some(0.), clear),
            Unknown
        );
        assert_eq!(
            survey(|x, _| (x < 5.).then_some(0.), |_, _, _| true),
            Unknown
        );
        assert_eq!(survey(|_, _| None, clear), Unknown);
    }

    #[test]
    fn pressure_needs_two_seconds_of_input_toward_this_walk_without_progress() {
        let mut p = Pressure::default();
        let start = std::time::Instant::now();
        let time = |ms| start + std::time::Duration::from_millis(ms);
        for i in 0..=45 {
            let t = time(100 * i);
            p.update(
                link(),
                [if i < 25 { 1. } else { 1.4 }, 0., 0.],
                if i < 20 { [0., 1.] } else { [1., 0.] },
                t,
            );
            assert_eq!(p.stuck(t), i == 45);
        }
        assert!(!p.stuck(time(4800)));
        p.update(link(), [1.4, 0., 0.], [0., 0.], time(4900));
        assert!(!p.stuck(time(4900)));
    }

    #[test]
    fn walls_round_trip_by_plan_and_manual_beats_a_clear_lane() {
        let dir = std::env::temp_dir()
            .join(format!("codex-walls-{}", std::process::id()))
            .join("paths");
        std::fs::create_dir_all(&dir).unwrap();
        let plan = |s: &str| {
            std::fs::write(
                dir.join("paths.json"),
                serde_json::json!({"fingerprint":s}).to_string(),
            )
            .unwrap()
        };
        plan("first");
        let file = dir.parent().unwrap().join("walls.json");
        let _ = std::fs::remove_file(&file);
        assert!(Book::load(Some(&dir)).closed.is_empty());
        std::fs::write(&file, b"[bad").unwrap();
        let mut b = Book::load(Some(&dir));
        assert!(b.closed.is_empty());
        // A file that does not parse is set aside, never saved over.
        assert_eq!(
            std::fs::read(file.with_extension("json.unreadable")).unwrap(),
            b"[bad"
        );
        let w = b.close(link(), true).unwrap();
        assert!(b.save());
        let mut restored = Book::load(Some(&dir));
        assert_eq!(restored.closed, [w]);
        assert_eq!(restored.reopen(w.id, false), None);
        assert_eq!(restored.reopen(w.id, true), Some(w));
        assert_eq!(restored.close(link(), false).unwrap().id, w.id + 1);
        // Another build: what the player marked stays, what the guide found
        // goes.
        plan("next");
        assert_eq!(Book::load(Some(&dir)).closed, [w]);
        assert!(restored.save());
        assert!(Book::load(Some(&dir)).closed.is_empty());
        // A file that is there but cannot be read is never saved over;
        // readable again, the walls closed meanwhile join its own.
        let mut first = Book::load(Some(&dir));
        let kept = first.close(link(), true).unwrap();
        assert!(first.save());
        let before = std::fs::read(&file).unwrap();
        if crate::kept::hold_for_test(&file) {
            let mut b = Book::load(Some(&dir));
            assert!(b.problem().is_some_and(|p| p.contains("could not be read")));
            let mut other = link();
            other.ends[1][0] += 50.0;
            b.close(other, true).unwrap();
            assert!(!b.save());
            crate::kept::release_for_test(&file);
            assert_eq!(std::fs::read(&file).unwrap(), before);
            assert!(b.save());
            assert!(b.problem().is_none());
            let back = Book::load(Some(&dir));
            assert_eq!(back.closed.len(), 2);
            assert!(back.closed.iter().any(|w| w.link.same(kept.link)));
        } else {
            crate::kept::release_for_test(&file);
        }
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    /// Points all over the ground, a metre apart: one closed link alone would send
    /// the way round by the next.
    #[test]
    fn a_wall_the_player_marks_closes_the_way_across_its_width() {
        let mut b = GraphBuilder::default();
        let (wide, long) = (11, 13);
        for y in 0..wide {
            for x in 0..long {
                b.add_node([x as f32, y as f32, 0.]);
            }
        }
        // The same ground again, a floor higher.
        for x in 0..long {
            b.add_node([x as f32, 5., 6.]);
        }
        let id = |x: u32, y: u32| y * long + x;
        for y in 0..=wide {
            for x in 0..long - 1 {
                b.add_two_way(id(x, y), id(x + 1, y));
            }
        }
        for y in 0..wide - 1 {
            for x in 0..long {
                b.add_two_way(id(x, y), id(x, y + 1));
            }
        }
        let mut g = b.finish(link().map);
        let wall = [[5., 5., 0.], [6., 5., 0.]];
        let off = |g: &crate::paths::Graph, h: f32| {
            let way = g.find([0., 5., h], true, [12., 5.], Some(h)).unwrap();
            assert!(!way.no_way_in);
            (way.points.iter()).fold(0f32, |m, p| m.max((p[1] - 5.).abs()))
        };
        assert_eq!(off(&g, 0.), 0.);
        g.set_walls([(wall, false)].into_iter());
        assert_eq!(off(&g, 0.), 1., "one link found by the guide");
        g.set_walls([(wall, true)].into_iter());
        assert!(off(&g, 0.) > 2., "the player's word");
        assert_eq!(off(&g, 6.), 0., "the floor above is another way");
        // Also where another table has no such link.
        let beside = [[5.1, 5.1, 0.1], [5.9, 5.1, 0.1]];
        g.set_walls([(beside, true)].into_iter());
        assert!(off(&g, 0.) >= 2.);
        g.set_walls(std::iter::empty());
        assert_eq!(off(&g, 0.), 0.);
    }

    #[test]
    fn wall_closes_both_ways_without_hiding_a_gate_or_an_action() {
        use crate::ways::{Gate, GateKind, GateTable};
        let [p, q] = link().ends;
        let pair = || {
            let mut b = GraphBuilder::default();
            b.add_node(p);
            b.add_node(q);
            b.add_two_way(0, 1);
            b
        };
        let mut g = pair().finish(link().map);
        g.set_leaps(&[(0, 1, crate::paths::LEAP_COST_M)]);
        let find = |g: &crate::paths::Graph, a: Point, b: Point| {
            g.find(a, true, [b[0], b[1]], Some(b[2])).unwrap()
        };
        let price = find(&g, p, q).cost_m;
        g.set_walls([(link().ends, false)].into_iter());
        for [a, b] in [[p, q], [q, p]] {
            let path = find(&g, a, b);
            assert!(path.no_way_in && path.ends_short);
            assert_eq!(path.points, vec![a]);
        }
        g.set_walls(std::iter::empty());
        assert!(!find(&g, p, q).no_way_in);
        assert_eq!(find(&g, p, q).cost_m, price);
        for kind in [NoteKind::Lift, NoteKind::Ladder] {
            g.set_climbs(&[(0, 1, kind)]);
            assert!(g.wall_link(0, 1).is_none());
        }
        for kind in [
            GateKind::Door,
            GateKind::Boss,
            GateKind::OneWay,
            GateKind::Wall,
        ] {
            let mut b = pair();
            b.set_gates(GateTable {
                edges: vec![(1, 0, 0)],
                gates: vec![Gate::transition(kind, 1, [3., 0., 0.], String::new())],
                nodes: Vec::new(),
            });
            let g = b.finish(link().map);
            assert!(g.wall_link(0, 1).is_none() && g.wall_link(1, 0).is_none());
        }
    }
}
