//! A review pack of the small dungeons' floor plans (stage 42): per
//! dungeon and floor a picture of the plan with what the page draws on it
//! (graces, the way in, bosses with their names, items with their number
//! at a spot, doors, fog walls, seals, lifts, ladders, the ways between
//! floors, a scale bar, north and a legend), and an index of all
//! dungeons, for checking the plans against what is known of each
//! dungeon. Ground no way of the plan leads to from the way in (the
//! plan's `unreached`) is marked with a question mark and listed.
//!
//!   cargo run --release -p codex-map --example plan-pack -- \
//!     <plans folder> <items.json> <places.json> <out folder> [font.ttf] [bold.ttf]
//!
//! The plans folder is a data folder's `dungeons/` (as a game run or
//! `codex-paths-build plans` writes it); items.json and places.json are the
//! same run's. Writes `<block>_<floor>.png` (floor 1 the highest) and
//! `index.md` into the out folder. The font is any TrueType font (default
//! Noto Sans from /usr/share/fonts/noto). Everything it reads and writes
//! comes from the player's game files: keep it in scratch, never in the
//! repo.
//!
//! A thing that stands on no floor's ground (an item on a shelf, a boss
//! over a pit) is drawn hollow on the floor whose ground near it is
//! nearest in height (`Plan::floor_near`). A fight with several foes is
//! named for all of them from the item list's fight (as the places list
//! names it since stage 42's review), so an older run's lists show it
//! too.

// A drawing kit's calls take a shape's corners, line and fill colours.
#![allow(clippy::too_many_arguments)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use codex_map::floorplan::{PLANS_INDEX, Plan};
use serde_json::Value;

// --- colours ------------------------------------------------------------------

type Rgba = [u8; 4];
const BG: Rgba = [16, 17, 20, 255];
const TEXT: Rgba = [244, 244, 245, 255];
const MUTED: Rgba = [164, 165, 174, 255];
const ACCENT: Rgba = [255, 135, 80, 255];
const GOLD: Rgba = [255, 205, 96, 255];
const TEAL: Rgba = [148, 217, 210, 255];
const BAD: Rgba = [255, 120, 105, 255];
const DARK: Rgba = [30, 32, 38, 255];

// --- a small canvas -----------------------------------------------------------

/// Premultiplied RGBA; every coordinate given is multiplied by `k` (the
/// marks are drawn twice as large and scaled down, for smooth edges).
struct Canvas {
    w: usize,
    h: usize,
    k: f32,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(w: usize, h: usize, k: f32, bg: Option<Rgba>) -> Canvas {
        let c = bg.map_or([0.0; 4], |b| premul(b, 1.0));
        Canvas {
            w,
            h,
            k,
            px: vec![c; w * h],
        }
    }

    fn blend(&mut self, x: i64, y: i64, c: Rgba, cov: f32) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h || cov <= 0.0 {
            return;
        }
        let s = premul(c, cov.min(1.0));
        let d = &mut self.px[y as usize * self.w + x as usize];
        for i in 0..4 {
            d[i] = s[i] + d[i] * (1.0 - s[3]);
        }
    }

    /// Even-odd fill at pixel centres.
    fn poly(&mut self, pts: &[(f32, f32)], c: Rgba) {
        let pts: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| (x * self.k, y * self.k)).collect();
        let y0 = pts
            .iter()
            .map(|p| p.1)
            .fold(f32::MAX, f32::min)
            .floor()
            .max(0.0) as i64;
        let y1 = pts
            .iter()
            .map(|p| p.1)
            .fold(f32::MIN, f32::max)
            .ceil()
            .min(self.h as f32) as i64;
        let mut xs = Vec::new();
        for y in y0..y1 {
            let cy = y as f32 + 0.5;
            xs.clear();
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                if (a.1 <= cy) != (b.1 <= cy) {
                    xs.push(a.0 + (cy - a.1) / (b.1 - a.1) * (b.0 - a.0));
                }
            }
            xs.sort_by(f32::total_cmp);
            for pair in xs.chunks(2) {
                if let [l, r] = pair {
                    for x in (l - 0.5).ceil() as i64..=(r - 0.5).floor() as i64 {
                        self.blend(x, y, c, 1.0);
                    }
                }
            }
        }
    }

    fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, c: Rgba) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = (dx * dx + dy * dy).sqrt().max(1e-3);
        let (nx, ny) = (-dy / l * width / 2.0, dx / l * width / 2.0);
        self.poly(
            &[
                (a.0 + nx, a.1 + ny),
                (b.0 + nx, b.1 + ny),
                (b.0 - nx, b.1 - ny),
                (a.0 - nx, a.1 - ny),
            ],
            c,
        );
    }

    fn outline(&mut self, pts: &[(f32, f32)], width: f32, c: Rgba) {
        for i in 0..pts.len() {
            self.line(pts[i], pts[(i + 1) % pts.len()], width, c);
            self.ellipse(pts[i].0, pts[i].1, width / 2.0, width / 2.0, c);
        }
    }

    fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, c: Rgba) {
        let pts: Vec<_> = (0..48)
            .map(|i| {
                let a = i as f32 / 48.0 * std::f32::consts::TAU;
                (cx + rx * a.cos(), cy + ry * a.sin())
            })
            .collect();
        self.poly(&pts, c);
    }

    /// An ellipse with an outline of `width` (fill `None`: a ring).
    fn ring(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        width: f32,
        line: Rgba,
        fill: Option<Rgba>,
    ) {
        if let Some(f) = fill {
            self.ellipse(cx, cy, rx + width / 2.0, ry + width / 2.0, line);
            self.ellipse(cx, cy, rx - width / 2.0, ry - width / 2.0, f);
        } else {
            let pts: Vec<_> = (0..48)
                .map(|i| {
                    let a = i as f32 / 48.0 * std::f32::consts::TAU;
                    (cx + rx * a.cos(), cy + ry * a.sin())
                })
                .collect();
            self.outline(&pts, width, line);
        }
    }

    fn rect(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: Rgba) {
        self.poly(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], c);
    }

    fn boxed(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, line: Rgba, fill: Rgba) {
        self.rect(
            x0 - width / 2.0,
            y0 - width / 2.0,
            x1 + width / 2.0,
            y1 + width / 2.0,
            line,
        );
        self.rect(
            x0 + width / 2.0,
            y0 + width / 2.0,
            x1 - width / 2.0,
            y1 - width / 2.0,
            fill,
        );
    }

    /// Text with its top-left at (x, y), `halo` a dark border round it.
    fn text(
        &mut self,
        f: &Fonts,
        bold: bool,
        size: f32,
        x: f32,
        y: f32,
        s: &str,
        c: Rgba,
        halo: bool,
    ) {
        let font = if bold { &f.bold } else { &f.regular };
        let scale = PxScale::from(size * self.k);
        let sf = font.as_scaled(scale);
        let offsets: Vec<(f32, f32)> = if halo {
            let r = 2.5 * self.k;
            (0..16)
                .map(|i| {
                    let a = i as f32 / 16.0 * std::f32::consts::TAU;
                    (r * a.cos(), r * a.sin())
                })
                .chain([(0.0, 0.0)])
                .collect()
        } else {
            vec![]
        };
        for (pass, colour) in [(0, BG), (1, c)] {
            if pass == 0 && !halo {
                continue;
            }
            let offs: &[(f32, f32)] = if pass == 0 { &offsets } else { &[(0.0, 0.0)] };
            for &(ox, oy) in offs {
                let mut pen = x * self.k + ox;
                let mut last = None;
                for ch in s.chars() {
                    let id = sf.glyph_id(ch);
                    if let Some(prev) = last {
                        pen += sf.kern(prev, id);
                    }
                    let g = id.with_scale_and_position(
                        scale,
                        ab_glyph::point(pen, y * self.k + oy + sf.ascent()),
                    );
                    if let Some(o) = font.outline_glyph(g) {
                        let b = o.px_bounds();
                        o.draw(|gx, gy, cov| {
                            self.blend(
                                b.min.x as i64 + gx as i64,
                                b.min.y as i64 + gy as i64,
                                colour,
                                cov,
                            )
                        });
                    }
                    pen += sf.h_advance(id);
                    last = Some(id);
                }
            }
        }
    }

    /// Halves the size (k 2 → 1).
    fn half(&self) -> Canvas {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut out = Canvas::new(w, h, self.k / 2.0, None);
        for y in 0..h {
            for x in 0..w {
                let mut s = [0.0; 4];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let p = self.px[(2 * y + dy) * self.w + 2 * x + dx];
                    for i in 0..4 {
                        s[i] += p[i] / 4.0;
                    }
                }
                out.px[y * w + x] = s;
            }
        }
        out
    }

    fn over(&mut self, top: &Canvas, ox: usize, oy: usize) {
        for y in 0..top.h.min(self.h.saturating_sub(oy)) {
            for x in 0..top.w.min(self.w.saturating_sub(ox)) {
                let s = top.px[y * top.w + x];
                let d = &mut self.px[(y + oy) * self.w + x + ox];
                for i in 0..4 {
                    d[i] = s[i] + d[i] * (1.0 - s[3]);
                }
            }
        }
    }

    fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut data = Vec::with_capacity(self.w * self.h * 3);
        for p in &self.px {
            for c in &p[..3] {
                data.push((c * 255.0).round().clamp(0.0, 255.0) as u8);
            }
        }
        let file = std::io::BufWriter::new(std::fs::File::create(path)?);
        let mut enc = png::Encoder::new(file, self.w as u32, self.h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()?.write_image_data(&data)?;
        Ok(())
    }
}

fn premul(c: Rgba, cov: f32) -> [f32; 4] {
    let a = c[3] as f32 / 255.0 * cov;
    [
        c[0] as f32 / 255.0 * a,
        c[1] as f32 / 255.0 * a,
        c[2] as f32 / 255.0 * a,
        a,
    ]
}

/// A floor's picture, scaled to w × h (area average down, bilinear up).
fn picture(path: &Path, w: usize, h: usize) -> Canvas {
    let dec = png::Decoder::new(std::fs::File::open(path).expect("floor picture"));
    let mut reader = dec.read_info().expect("png");
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).expect("png frame");
    let (sw, sh) = (info.width as usize, info.height as usize);
    let src: Vec<[f32; 4]> = buf[..sw * sh * 4]
        .chunks(4)
        .map(|p| premul([p[0], p[1], p[2], p[3]], 1.0))
        .collect();
    let mut out = Canvas::new(w, h, 1.0, None);
    let (fx, fy) = (sw as f32 / w as f32, sh as f32 / h as f32);
    for y in 0..h {
        for x in 0..w {
            let mut s = [0.0; 4];
            if fx > 1.0 {
                let (x0, x1) = (
                    (x as f32 * fx) as usize,
                    (((x + 1) as f32 * fx) as usize).clamp(1, sw),
                );
                let (y0, y1) = (
                    (y as f32 * fy) as usize,
                    (((y + 1) as f32 * fy) as usize).clamp(1, sh),
                );
                let n = ((x1 - x0.min(x1 - 1)) * (y1 - y0.min(y1 - 1))) as f32;
                for yy in y0.min(y1 - 1)..y1 {
                    for xx in x0.min(x1 - 1)..x1 {
                        let p = src[yy * sw + xx];
                        for i in 0..4 {
                            s[i] += p[i] / n;
                        }
                    }
                }
            } else {
                let (u, v) = (
                    ((x as f32 + 0.5) * fx - 0.5).max(0.0),
                    ((y as f32 + 0.5) * fy - 0.5).max(0.0),
                );
                let (x0, y0) = ((u as usize).min(sw - 1), (v as usize).min(sh - 1));
                let (x1, y1) = ((x0 + 1).min(sw - 1), (y0 + 1).min(sh - 1));
                let (tx, ty) = (u - x0 as f32, v - y0 as f32);
                for (xx, yy, wgt) in [
                    (x0, y0, (1.0 - tx) * (1.0 - ty)),
                    (x1, y0, tx * (1.0 - ty)),
                    (x0, y1, (1.0 - tx) * ty),
                    (x1, y1, tx * ty),
                ] {
                    let p = src[yy * sw + xx];
                    for i in 0..4 {
                        s[i] += p[i] * wgt;
                    }
                }
            }
            out.px[y * w + x] = s;
        }
    }
    out
}

struct Fonts {
    regular: FontVec,
    bold: FontVec,
}

impl Fonts {
    fn width(&self, bold: bool, size: f32, s: &str) -> f32 {
        let sf = if bold { &self.bold } else { &self.regular }.as_scaled(PxScale::from(size));
        s.chars().map(|c| sf.h_advance(sf.glyph_id(c))).sum()
    }
}

// --- the marks ------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Grace,
    Entrance,
    Boss,
    Item,
    Door,
    Fog,
    Seal,
    Lift,
    Ladder,
    Up,
    Down,
    Drop,
    Unreached,
}

fn star(c: &mut Canvas, x: f32, y: f32, r: f32, fill: Rgba) {
    let pts: Vec<_> = (0..10)
        .map(|k| {
            let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
            let rr = if k % 2 == 0 { r } else { r * 0.45 };
            (x + rr * a.cos(), y + rr * a.sin())
        })
        .collect();
    c.poly(&pts, fill);
    c.outline(&pts, 1.5, [60, 40, 0, 255]);
}

/// A mark at (x, y); `hollow`: it stands on no floor's ground.
fn mark(
    c: &mut Canvas,
    f: &Fonts,
    kind: Kind,
    x: f32,
    y: f32,
    count: usize,
    to: Option<usize>,
    hollow: bool,
) {
    match kind {
        Kind::Grace => {
            c.ellipse(x, y, 13.0, 13.0, [0, 0, 0, 150]);
            if hollow {
                c.ring(x, y, 10.0, 10.0, 2.5, GOLD, None);
            } else {
                star(c, x, y, 11.0, GOLD);
            }
        }
        Kind::Entrance => {
            c.boxed(
                x - 12.0,
                y - 12.0,
                x + 12.0,
                y + 12.0,
                2.0,
                [10, 40, 30, 255],
                [128, 218, 187, 255],
            );
            c.poly(
                &[(x - 6.0, y - 6.0), (x + 7.0, y), (x - 6.0, y + 6.0)],
                [10, 40, 30, 255],
            );
        }
        Kind::Boss => {
            let d = [(x, y - 13.0), (x + 13.0, y), (x, y + 13.0), (x - 13.0, y)];
            if hollow {
                c.outline(&d, 3.0, BAD);
            } else {
                c.poly(&d, BAD);
                c.outline(&d, 1.5, [60, 0, 0, 255]);
                c.ellipse(x, y, 4.0, 4.0, [60, 0, 0, 255]);
            }
        }
        Kind::Item => {
            if hollow {
                c.ring(x, y, 6.0, 6.0, 2.5, ACCENT, None);
            } else {
                c.ring(x, y, 6.0, 6.0, 2.0, [40, 15, 0, 255], Some(ACCENT));
            }
            if count > 1 {
                c.text(
                    f,
                    true,
                    14.0,
                    x + 7.0,
                    y - 17.0,
                    &count.to_string(),
                    ACCENT,
                    true,
                );
            }
        }
        Kind::Door => c.boxed(
            x - 7.0,
            y - 9.0,
            x + 7.0,
            y + 9.0,
            2.0,
            [238, 232, 218, 255],
            [122, 92, 62, 255],
        ),
        Kind::Fog => c.ring(
            x,
            y,
            11.0,
            6.0,
            2.0,
            [90, 110, 160, 255],
            Some([220, 230, 255, 220]),
        ),
        Kind::Seal => {
            c.ring(x, y, 9.0, 9.0, 4.0, [224, 184, 74, 255], Some(DARK));
            c.rect(x - 1.5, y - 4.0, x + 1.5, y + 4.0, [224, 184, 74, 255]);
        }
        Kind::Unreached => {
            c.ring(
                x,
                y,
                12.0,
                12.0,
                2.5,
                [236, 92, 200, 255],
                Some([60, 20, 50, 200]),
            );
            c.text(
                f,
                true,
                16.0,
                x - 4.5,
                y - 11.5,
                "?",
                [236, 92, 200, 255],
                false,
            );
        }
        Kind::Lift => {
            c.boxed(
                x - 11.0,
                y - 11.0,
                x + 11.0,
                y + 11.0,
                2.0,
                TEAL,
                [40, 42, 50, 255],
            );
            c.poly(
                &[(x - 5.0, y - 2.0), (x, y - 8.0), (x + 5.0, y - 2.0)],
                TEAL,
            );
            c.poly(
                &[(x - 5.0, y + 2.0), (x, y + 8.0), (x + 5.0, y + 2.0)],
                TEAL,
            );
        }
        Kind::Ladder => {
            c.boxed(
                x - 8.0,
                y - 11.0,
                x + 8.0,
                y + 11.0,
                2.0,
                TEAL,
                [40, 42, 50, 255],
            );
            for k in [-5.0, 0.0, 5.0] {
                c.line((x - 5.0, y + k), (x + 5.0, y + k), 2.0, TEAL);
            }
        }
        Kind::Up | Kind::Down | Kind::Drop => {
            let drop = kind == Kind::Drop;
            let col = if drop {
                [170, 172, 182, 255]
            } else {
                [255, 255, 255, 255]
            };
            let q = if drop { 7.0 } else { 9.0 };
            let pts = if kind == Kind::Up {
                [(x - q, y + q * 0.7), (x, y - q), (x + q, y + q * 0.7)]
            } else {
                [(x - q, y - q * 0.7), (x, y + q), (x + q, y - q * 0.7)]
            };
            c.poly(&pts, if drop { [70, 72, 80, 255] } else { DARK });
            c.outline(&pts, 2.0, col);
        }
    }
    if let Some(to) = to {
        let col = if matches!(kind, Kind::Lift | Kind::Ladder) {
            TEAL
        } else {
            [255, 255, 255, 255]
        };
        c.text(
            f,
            true,
            13.0,
            x + 12.0,
            y - 9.0,
            &format!("{to}"),
            col,
            true,
        );
    }
}

/// A label beside a mark, flipped to its left at the right edge.
fn label(c: &mut Canvas, f: &Fonts, x: f32, y: f32, s: &str, width: f32) {
    let w = f.width(true, 15.0, s);
    let lx = if x + 16.0 + w > width - 6.0 {
        x - 16.0 - w
    } else {
        x + 16.0
    };
    c.text(f, true, 15.0, lx, y - 10.0, s, TEXT, true);
}

// --- what lies in a dungeon -------------------------------------------------------

struct Thing {
    kind: Kind,
    at: [f32; 3],
    name: Option<String>,
    count: usize,
}

struct Dungeon {
    block: String,
    name: String,
    kind: String,
    plan: Plan,
    things: Vec<Thing>,
    items: usize,
    items_no_spot: usize,
    bosses: Vec<String>,
    graces: Vec<String>,
}

/// The floor a spot is shown on (`Plan::floor_near`, web/dungeon.js
/// `floorOf`), and whether it stands on it.
fn floor_of(plan: &Plan, p: [f32; 3]) -> (usize, bool) {
    match plan.floor_at(p) {
        Some(f) => (f, true),
        None => (plan.floor_near(p).unwrap_or(0), false),
    }
}

/// The name of a fight with more than one foe from its start, as
/// `codex_items::places::fight_name` gives it (this example cannot use
/// that crate): its first phase's bars, a duo sharing one bar by the bar,
/// foes of one kind together ("Crystalian (Staff, Spear)", "Kindred of Rot
/// ×2"), kinds joined by "and".
fn fight_name(fight: &Value) -> Option<String> {
    let names: Vec<&str> = fight
        .as_array()?
        .iter()
        .filter(|m| m["phase"].as_u64() == Some(1) && !m["shares"].as_bool().unwrap_or(false))
        .filter_map(|m| m["name"].as_str())
        .collect();
    if names.len() < 2 {
        return None;
    }
    let mut kinds: Vec<(&str, Vec<Option<&str>>)> = Vec::new();
    for n in names {
        let (kind, sort) = match n.strip_suffix(')').and_then(|r| r.split_once(" (")) {
            Some((k, s)) => (k.trim(), Some(s.trim())),
            None => (n.trim(), None),
        };
        match kinds.iter_mut().find(|k| k.0 == kind) {
            Some(k) => k.1.push(sort),
            None => kinds.push((kind, vec![sort])),
        }
    }
    let parts: Vec<String> = kinds
        .into_iter()
        .map(|(kind, sorts)| {
            let mut named: Vec<&str> = sorts.iter().flatten().copied().collect();
            named.dedup();
            if sorts.len() == 1 {
                sorts[0].map_or(kind.to_string(), |s| format!("{kind} ({s})"))
            } else if named.len() == sorts.len() {
                format!("{kind} ({})", named.join(", "))
            } else {
                format!("{kind} ×{}", sorts.len())
            }
        })
        .collect();
    Some(parts.join(" and "))
}

fn at3(v: &Value) -> Option<[f32; 3]> {
    let a = v.as_array()?;
    Some([
        a.first()?.as_f64()? as f32,
        a.get(1)?.as_f64()? as f32,
        a.get(2)?.as_f64()? as f32,
    ])
}

fn load(plans: &Path, items: &Value, places: &Value) -> Vec<Dungeon> {
    let index: Value =
        serde_json::from_slice(&std::fs::read(plans.join(PLANS_INDEX)).expect("plans.json"))
            .expect("plans.json");
    let names: BTreeMap<&str, &str> = items["dungeons"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| Some((d["id"].as_str()?, d["name"].as_str()?)))
        .collect();
    let places = places["places"].as_array().cloned().unwrap_or_default();
    // A boss's place is `b<flag>`, its fight that entry's.
    let fights: BTreeMap<String, String> = items["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            Some((
                format!("b{}", e["flag"].as_u64()?),
                fight_name(&e["fight"])?,
            ))
        })
        .collect();
    let mut out = Vec::new();
    for block in index["dungeons"].as_object().expect("dungeons").keys() {
        let plan: Plan = serde_json::from_slice(
            &std::fs::read(plans.join(format!("{block}.json"))).expect("plan"),
        )
        .expect("plan");
        let mut things = Vec::new();
        let (mut bosses, mut graces) = (Vec::new(), Vec::new());
        let mut kind = String::new();
        let mut own_name = None;
        for p in places
            .iter()
            .filter(|p| p["dungeon"].as_str() == Some(block))
        {
            let name = p["id"]
                .as_str()
                .and_then(|id| fights.get(id).cloned())
                .unwrap_or_else(|| p["name"].as_str().unwrap_or("?").to_string());
            match p["kind"].as_str().unwrap_or("") {
                k @ ("grace" | "boss") => {
                    let grace = k == "grace";
                    if grace {
                        graces.push(name.clone())
                    } else {
                        bosses.push(name.clone())
                    }
                    if let Some(at) = at3(&p["inner"]) {
                        things.push(Thing {
                            kind: if grace { Kind::Grace } else { Kind::Boss },
                            at,
                            name: Some(name),
                            count: 1,
                        });
                    }
                }
                k => {
                    if kind.is_empty() || p["id"].as_str().is_some_and(|i| i.starts_with('p')) {
                        kind = k.to_string();
                        own_name = Some(name);
                    }
                }
            }
        }
        // Items: one mark per spot, with how many lie there.
        let mut spots: BTreeMap<[i64; 3], usize> = BTreeMap::new();
        let (mut n_items, mut no_spot) = (0, 0);
        for e in items["entries"].as_array().into_iter().flatten() {
            let mut here = false;
            for pl in e["places"].as_array().into_iter().flatten() {
                if pl["dungeon"].as_str() != Some(block) {
                    continue;
                }
                here = true;
                match at3(&pl["inner"]) {
                    Some(at) => {
                        *spots
                            .entry(at.map(|v| (v * 10.0).round() as i64))
                            .or_default() += 1
                    }
                    None => no_spot += 1,
                }
            }
            n_items += usize::from(here);
        }
        for (at, count) in spots {
            things.push(Thing {
                kind: Kind::Item,
                at: at.map(|v| v as f32 / 10.0),
                name: None,
                count,
            });
        }
        if let Some(e) = &plan.entrance {
            things.push(Thing {
                kind: Kind::Entrance,
                at: e.at,
                name: Some("Entrance".into()),
                count: 1,
            });
        }
        if kind.is_empty() {
            kind = "?".into();
        }
        let name = names
            .get(block.as_str())
            .map(|s| s.to_string())
            .or(own_name)
            .unwrap_or_else(|| block.clone());
        out.push(Dungeon {
            block: block.clone(),
            name,
            kind,
            plan,
            things,
            items: n_items,
            items_no_spot: no_spot,
            bosses,
            graces,
        });
    }
    out
}

// --- the pictures -----------------------------------------------------------------

fn nice_bar(m_per_px: f32) -> f32 {
    for m in [5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 500.0] {
        if m / m_per_px >= 96.0 {
            return m;
        }
    }
    1000.0
}

fn render(d: &Dungeon, plans: &Path, f: &Fonts, out: &Path) -> std::io::Result<Vec<String>> {
    let plan = &d.plan;
    let n = plan.floors.len();
    let scale = (1200.0 / plan.width as f32).min(1000.0 / plan.height as f32);
    let (pw, ph) = (
        (plan.width as f32 * scale) as usize,
        (plan.height as f32 * scale) as usize,
    );
    let width = pw.max(900);
    let left = ((width - pw) / 2) as f32;
    let m_per_px = plan.res / scale;
    let (bx, by) = (plan.bounds[0], plan.bounds[1]);
    let (head, foot) = (78.0, 112.0);
    let to_px = |p: [f32; 3]| (left + (p[0] - bx) / m_per_px, head + (p[1] - by) / m_per_px);
    let height = (head + ph as f32 + foot) as usize;
    let mut files = Vec::new();
    for (fi, fl) in plan.floors.iter().enumerate() {
        let mut img = Canvas::new(width, height, 1.0, Some(BG));
        img.over(
            &picture(&plans.join(&fl.image), pw, ph),
            left as usize,
            head as usize,
        );
        let mut ov = Canvas::new(width * 2, height * 2, 2.0, None);
        // The ways to other floors.
        for l in plan.links.iter().filter(|l| l.from as usize == fi) {
            let (x, y) = to_px(l.at);
            let kind = match l.kind.as_str() {
                "lift" => Kind::Lift,
                "ladder" => Kind::Ladder,
                "drop" => Kind::Drop,
                _ if l.dh > 0.0 => Kind::Up,
                _ => Kind::Down,
            };
            mark(&mut ov, f, kind, x, y, 1, Some(l.to as usize + 1), false);
        }
        // Doors, fog walls, lifts and ladders of the layouts.
        for m in plan.marks.iter().filter(|m| m.floor as usize == fi) {
            let kind = match m.kind.as_str() {
                "door" => Kind::Door,
                "lift" => Kind::Lift,
                "ladder" => Kind::Ladder,
                "imp" => Kind::Seal,
                // A way within one floor listed by hand (stage 47): not
                // a doorway; the pack shows ways between floors only.
                "way" => continue,
                _ => Kind::Fog,
            };
            let (x, y) = to_px(m.at);
            mark(&mut ov, f, kind, x, y, 1, None, false);
        }
        // Ground no way of the plan leads to.
        for u in plan.unreached.iter().filter(|u| u.floor as usize == fi) {
            let (x, y) = to_px(u.at);
            mark(&mut ov, f, Kind::Unreached, x, y, 1, None, false);
        }
        // Items, the entrance, bosses, graces (the last on top).
        let order = |k: Kind| match k {
            Kind::Item => 0,
            Kind::Entrance => 1,
            Kind::Boss => 2,
            _ => 3,
        };
        let mut here: Vec<(&Thing, bool)> = d
            .things
            .iter()
            .filter_map(|t| {
                let (floor, on) = if t.kind == Kind::Entrance {
                    (plan.entrance.as_ref().map_or(0, |e| e.floor as usize), true)
                } else {
                    floor_of(plan, t.at)
                };
                (floor == fi).then_some((t, on))
            })
            .collect();
        here.sort_by_key(|(t, _)| order(t.kind));
        let (mut n_here, mut spots_here) = (0, 0);
        for (t, on) in &here {
            let (x, y) = to_px(t.at);
            mark(&mut ov, f, t.kind, x, y, t.count, None, !on);
            if t.kind == Kind::Item {
                n_here += t.count;
                spots_here += 1;
            }
        }
        for (t, on) in &here {
            if let Some(name) = &t.name {
                let (x, y) = to_px(t.at);
                let s = if *on {
                    name.clone()
                } else {
                    format!("{name} (not on the ground here)")
                };
                label(&mut ov, f, x, y, &s, width as f32);
            }
        }
        // Title, north, scale, legend.
        let title = if n == 1 {
            format!("{} ({})", d.name, d.block)
        } else {
            format!("{} ({}) · floor {} of {}", d.name, d.block, fi + 1, n)
        };
        ov.text(f, true, 26.0, 18.0, 10.0, &title, TEXT, false);
        let sub = format!(
            "ground {:.0} to {:.0} m{} · items here: {} at {} spot{}",
            fl.low,
            fl.high,
            if n == 1 {
                ""
            } else {
                " · floor 1 is the highest"
            },
            n_here,
            spots_here,
            if spots_here == 1 { "" } else { "s" }
        );
        ov.text(f, false, 16.0, 18.0, 46.0, &sub, MUTED, false);
        let (nx, ny) = (width as f32 - 40.0, head + 40.0);
        ov.poly(
            &[
                (nx, ny - 22.0),
                (nx - 10.0, ny + 8.0),
                (nx, ny + 2.0),
                (nx + 10.0, ny + 8.0),
            ],
            TEXT,
        );
        ov.text(f, true, 16.0, nx - 5.5, ny + 10.0, "N", TEXT, true);
        let bar = nice_bar(m_per_px);
        let l = bar / m_per_px;
        let (sx, sy) = (20.0, head + ph as f32 - 26.0);
        ov.rect(sx - 1.0, sy - 1.0, sx + l + 1.0, sy + 7.0, BG);
        ov.rect(sx, sy, sx + l / 2.0, sy + 6.0, TEXT);
        ov.rect(sx + l / 2.0, sy, sx + l, sy + 6.0, [90, 92, 100, 255]);
        ov.text(f, false, 14.0, sx - 3.0, sy - 22.0, "0", TEXT, true);
        let bt = format!("{bar:.0} m");
        ov.text(
            f,
            false,
            14.0,
            sx + l - f.width(false, 14.0, &bt) / 2.0,
            sy - 22.0,
            &bt,
            TEXT,
            true,
        );
        let (mut lx, mut ly) = (20.0, head + ph as f32 + 20.0);
        let legend: &[(Kind, &str)] = &[
            (Kind::Grace, "Site of Grace"),
            (Kind::Entrance, "way in"),
            (Kind::Boss, "boss"),
            (Kind::Item, "items (number at one spot)"),
            (Kind::Door, "door"),
            (Kind::Fog, "fog wall, other seal"),
            (Kind::Seal, "imp statue (Stonesword Key)"),
            (Kind::Lift, "lift (to floor)"),
            (Kind::Ladder, "ladder (to floor)"),
            (Kind::Up, "way up to floor"),
            (Kind::Down, "way down to floor"),
            (Kind::Drop, "drop to floor"),
            (Kind::Unreached, "no way found to here from the way in"),
        ];
        for &(kind, text) in legend {
            if matches!(kind, Kind::Up | Kind::Down | Kind::Drop) && n == 1 {
                continue;
            }
            if kind == Kind::Unreached && plan.unreached.is_empty() {
                continue;
            }
            let w = 30.0 + f.width(false, 14.0, text) + 22.0;
            if lx + w > width as f32 {
                (lx, ly) = (20.0, ly + 32.0);
            }
            mark(&mut ov, f, kind, lx + 12.0, ly + 12.0, 1, None, false);
            ov.text(f, false, 14.0, lx + 30.0, ly + 2.0, text, MUTED, false);
            lx += w;
        }
        let hollow = "hollow: not on any floor's ground, shown on the floor nearest in height";
        if lx + 30.0 + f.width(false, 14.0, hollow) > width as f32 {
            (lx, ly) = (20.0, ly + 32.0);
        }
        mark(&mut ov, f, Kind::Item, lx + 12.0, ly + 12.0, 1, None, true);
        ov.text(f, false, 14.0, lx + 30.0, ly + 2.0, hollow, MUTED, false);
        img.over(&ov.half(), 0, 0);
        let file = format!("{}_{}.png", d.block, fi + 1);
        img.save(&out.join(&file))?;
        files.push(file);
    }
    Ok(files)
}

// --- the index ----------------------------------------------------------------------

fn area(block: &str) -> u32 {
    block.get(1..3).and_then(|a| a.parse().ok()).unwrap_or(0)
}

fn main() {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if args.len() < 4 {
        eprintln!(
            "usage: plan-pack <plans folder> <items.json> <places.json> <out folder> [font.ttf] [bold.ttf]"
        );
        std::process::exit(2);
    }
    let read = |p: &Path| -> Value {
        serde_json::from_slice(&std::fs::read(p).expect("read")).expect("json")
    };
    let (items, places) = (read(&args[1]), read(&args[2]));
    let out = &args[3];
    std::fs::create_dir_all(out).expect("out folder");
    let font = |i: usize, default: &str| {
        let p = args
            .get(i)
            .cloned()
            .unwrap_or_else(|| PathBuf::from(default));
        FontVec::try_from_vec(std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
            .expect("font")
    };
    let fonts = Fonts {
        regular: font(4, "/usr/share/fonts/noto/NotoSans-Regular.ttf"),
        bold: font(5, "/usr/share/fonts/noto/NotoSans-Bold.ttf"),
    };
    let dungeons = load(&args[0], &items, &places);
    let mut groups: BTreeMap<char, Vec<String>> = BTreeMap::new();
    let mut pictures = 0;
    for d in &dungeons {
        let files = render(d, &args[0], &fonts, out).expect("write picture");
        pictures += files.len();
        let group = match area(&d.block) {
            30 => 'B',
            40..=43 => 'C',
            _ => 'A',
        };
        let list = |v: &[String]| {
            if v.is_empty() {
                "-".to_string()
            } else {
                v.join(", ")
            }
        };
        let floors = d.plan.floors.len();
        let mut unreached: BTreeMap<u16, (usize, f32)> = BTreeMap::new();
        for u in &d.plan.unreached {
            let e = unreached.entry(u.floor + 1).or_default();
            e.0 += 1;
            e.1 += u.area;
        }
        let unreached = if unreached.is_empty() {
            "-".to_string()
        } else {
            unreached
                .iter()
                .map(|(fl, (n, a))| {
                    let whole = d.plan.floors[*fl as usize - 1].area;
                    let all = if *a >= 0.9 * whole { ", all of it" } else { "" };
                    format!(
                        "floor {fl}: {n} piece{} {a:.0} m²{all}",
                        if *n == 1 { "" } else { "s" }
                    )
                })
                .collect::<Vec<_>>()
                .join("; ")
        };
        groups.entry(group).or_default().push(format!(
            "- {} · {} · {} · {} · {} floor{} · {} items{} · bosses: {} · graces: {} · no way found to: {}",
            d.block,
            d.name,
            d.kind,
            d.plan.map,
            floors,
            if floors == 1 { "" } else { "s" },
            d.items,
            if d.items_no_spot > 0 {
                format!(" ({} without a spot inside)", d.items_no_spot)
            } else {
                String::new()
            },
            list(&d.bosses),
            list(&d.graces),
            unreached,
        ));
        println!(
            "{} {}: {floors} floor{}",
            d.block,
            d.name,
            if floors == 1 { "" } else { "s" }
        );
    }
    let title = |g: char| match g {
        'A' => "A. Lands Between: caves, tunnels and the other small dungeons (not catacombs)",
        'B' => "B. Lands Between: catacombs and hero's graves (area 30)",
        _ => "C. Realm of Shadow (areas 40-43)",
    };
    let mut md = String::from(
        "# Floor plans of the small dungeons: review pack\n\n\
         Per dungeon and floor `<block>_<floor>.png` (floor 1 is the highest). Drawn from the plans a game run \
         built from the game files (stage 42) and the same run's item and place lists. One line per dungeon: \
         block · name · kind · map · floors · items · bosses · graces · ground of at least 40 m² no way of \
         the plan leads to from the way in (by floor; marked ? on the pictures).\n",
    );
    for (g, lines) in &groups {
        md.push_str(&format!("\n## {} ({})\n\n", title(*g), lines.len()));
        for l in lines {
            md.push_str(l);
            md.push('\n');
        }
    }
    std::fs::write(out.join("index.md"), md).expect("index.md");
    let sizes: Vec<String> = groups
        .iter()
        .map(|(g, l)| format!("{g} {}", l.len()))
        .collect();
    println!(
        "{} dungeons, {pictures} pictures; groups: {}",
        dungeons.len(),
        sizes.join(", ")
    );
}
