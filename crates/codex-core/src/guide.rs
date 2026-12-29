//! The in-game guide: where the next waypoint is from the player, in the
//! player's own coordinate frame, so the DLL can draw the way there in the
//! game world each frame; which discovered Site of Grace to fast travel to
//! when the waypoint is far; and the guide's settings (`[guide]` in
//! `config.toml`).
//!
//! The target is worked out beside the game (the progress thread, on every
//! new position) and kept in the hub behind its own small lock; the game
//! thread only `try_lock`s it and never waits.

pub mod notice;

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config;
use crate::coords::{BlockId, MapName, WorldMapper, px_to_global};
use crate::curve::flat;
use crate::navigate::cursor;
use crate::order::travel_shortens;
use crate::paths::{NoteKind, Point, WayNote};
use crate::pull::{Drawing, Edge, Step};
use crate::store::{NextWaypoint, RouteOptions, write_atomic};
use crate::tracker::{MapPoint, Position, Status};
use std::sync::Arc;

/// The HUD's boss slots only, as (visible, has a character). The game
/// can retain a handle after hiding a bar or clear it before hiding it.
/// Read anew each frame so leaving a fight needs no defeat event.
pub fn boss_bar_visible(slots: impl IntoIterator<Item = (bool, bool)>) -> bool {
    slots
        .into_iter()
        .any(|(visible, occupied)| visible && occupied)
}

/// The guide's colour when none is set: the gold of the game's grace light.
pub const DEFAULT_COLOR: &str = "#ffc850";
/// Fast travel is suggested whenever it is shorter ([`travel_shortens`]).
pub const DEFAULT_FAST_TRAVEL_M: f32 = 0.0;
pub const MIN_FAST_TRAVEL_M: f32 = 100.0;
pub const MAX_FAST_TRAVEL_M: f32 = 5000.0;
/// The default until 0.5.7 (`fast_travel_m`), written to every config as if
/// it was chosen: there it counts as untouched.
const OLD_FAST_TRAVEL_M: f32 = 600.0;
/// A travel pauses the way on foot in the game when the walk is longer
/// than this and the walk from the grace at most [`MUCH_CLOSER`] of it.
/// For a smaller saving the way stays lit. Also the rule for a grace whose
/// walk to the waypoint is not known: a straight line may cross a wall.
pub const FAR_TRAVEL_M: f32 = 600.0;
pub const MUCH_CLOSER: f32 = 0.5;
/// A travel that is suggested stays so until it saves this much less than
/// it takes to be suggested, and the way on foot that is lit stays lit
/// until the walk is this much past [`FAR_TRAVEL_M`]: no flicker while the
/// player stands or the walk is searched again a little longer.
pub const TRAVEL_HOLD_M: f32 = 40.0;

const NEW_CONFIG: &str = "# Wayfarer’s Codex settings.\n";

/// How the guide looks in the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GuideStyle {
    /// Arrows and trail, drawn with the game's debug renderer.
    Drawn,
    /// The grace light with an action cue.
    /// A game without the grace light shows the drawn guide instead.
    #[default]
    Grace,
    Both,
}

impl GuideStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            GuideStyle::Drawn => "drawn",
            GuideStyle::Grace => "grace",
            GuideStyle::Both => "both",
        }
    }

    pub fn parse(s: &str) -> Option<GuideStyle> {
        [GuideStyle::Drawn, GuideStyle::Grace, GuideStyle::Both]
            .into_iter()
            .find(|v| v.as_str() == s)
    }

    /// What the game shows of this style: (the drawn guide, the grace
    /// light). Where the game has no grace light (`grace_available` false:
    /// its effect functions were not found, or they failed), the drawn
    /// guide stands in.
    pub fn shows(self, grace_available: bool) -> (bool, bool) {
        match (self, grace_available) {
            (GuideStyle::Drawn, _) | (_, false) => (true, false),
            (GuideStyle::Grace, true) => (false, true),
            (GuideStyle::Both, true) => (true, true),
        }
    }
}

/// How bright the grace light is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GraceBrightness {
    /// One thin ray every few metres (the look of 0.3.1).
    Subtle,
    /// Several rays in one at each place: to be seen in daylight.
    Clear,
    /// Clear by day, subtle at night, by the game's clock.
    #[default]
    Day,
}

impl GraceBrightness {
    pub fn as_str(self) -> &'static str {
        match self {
            GraceBrightness::Subtle => "subtle",
            GraceBrightness::Clear => "clear",
            GraceBrightness::Day => "day",
        }
    }

    pub fn parse(s: &str) -> Option<GraceBrightness> {
        [
            GraceBrightness::Subtle,
            GraceBrightness::Clear,
            GraceBrightness::Day,
        ]
        .into_iter()
        .find(|v| v.as_str() == s)
    }

    /// How far from the subtle look (0) to the clear one (1) the grace
    /// light stands at `hour` of the game's clock (hours with their
    /// fraction; `None` when it cannot be read: then as by day).
    pub fn level(self, hour: Option<f32>) -> f32 {
        match self {
            GraceBrightness::Subtle => 0.0,
            GraceBrightness::Clear => 1.0,
            GraceBrightness::Day => hour.map_or(1.0, crate::grace::day_level),
        }
    }
}

/// What the grace light is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GraceShape {
    /// One golden thread near the ground along the way (since stage 16;
    /// the default until stage 32).
    Line,
    /// Rays that stand along the way every few metres (the look until
    /// 0.3.2).
    Rays,
    /// Light that runs along the way ahead of the player and leaves the
    /// guidance's own ribbons and sparkles behind (since stage 32, and
    /// the default: what a config or a page that names no shape gets).
    #[default]
    Flow,
}

impl GraceShape {
    pub fn as_str(self) -> &'static str {
        match self {
            GraceShape::Line => "line",
            GraceShape::Rays => "rays",
            GraceShape::Flow => "flow",
        }
    }

    pub fn parse(s: &str) -> Option<GraceShape> {
        [GraceShape::Line, GraceShape::Rays, GraceShape::Flow]
            .into_iter()
            .find(|v| v.as_str() == s)
    }
}

/// What the guide shows. Saved in `config.toml`, `[guide]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GuideSettings {
    /// The guide in the game at all.
    pub enabled: bool,
    /// Brief announcements when the next step changes.
    #[serde(default = "yes")]
    pub notices: bool,
    /// Chevrons on the ground a few metres ahead, pointing the way.
    pub arrow: bool,
    /// Short segments on the ground toward the waypoint.
    pub trail: bool,
    /// `#rrggbb`.
    pub color: String,
    /// The least walk (metres) a discovered grace is suggested for; 0:
    /// whenever the travel is shorter. In `config.toml` this is
    /// `fast_travel_from_m`; [`GuideSettings::parse`] reads the older
    /// `fast_travel_m` too.
    pub fast_travel_m: f32,
    /// Zero keeps each style's original range.
    #[serde(default)]
    pub path_ahead_m: u16,
    /// Drawn guide, grace light or both. (Until 0.3.0 the hidden
    /// `mist_trail` switch: on reads as both.)
    #[serde(default)]
    pub style: GuideStyle,
    /// How bright the grace light is (since 0.3.2; a config without it
    /// reads as brighter by day).
    #[serde(default)]
    pub brightness: GraceBrightness,
    /// Desired height of the grace light above its floor, in metres.
    #[serde(default = "default_height")]
    pub height_m: f64,
    /// The grace light as a line or as rays (a config without it reads
    /// as the line).
    #[serde(default)]
    pub shape: GraceShape,
    /// The place of the last death becomes the next waypoint (stage 51;
    /// about the routes, not the guide: it holds with the guide off).
    #[serde(default = "yes")]
    pub death_waypoint: bool,
    /// Passed waypoints and finished routes go from sight (stage 51; also
    /// about the routes).
    #[serde(default = "yes")]
    pub hide_passed: bool,
    /// A single new waypoint goes where it adds the least walking among
    /// the waypoints still ahead (stage 53); off: at the end, as before.
    /// The page asks `/api/path/order` where; about the routes too.
    #[serde(default = "yes")]
    pub insert_best: bool,
}

fn yes() -> bool {
    true
}

fn valid_fast_travel(m: f32) -> bool {
    m == 0.0 || (MIN_FAST_TRAVEL_M..=MAX_FAST_TRAVEL_M).contains(&m)
}

fn default_height() -> f64 {
    1.2
}

fn valid_height(m: f64) -> bool {
    matches!(m, 0.2 | 0.5 | 0.8 | 1.2)
}

impl Default for GuideSettings {
    fn default() -> Self {
        GuideSettings {
            enabled: true,
            notices: true,
            arrow: true,
            trail: true,
            color: DEFAULT_COLOR.into(),
            fast_travel_m: DEFAULT_FAST_TRAVEL_M,
            path_ahead_m: 0,
            style: GuideStyle::Grace,
            brightness: GraceBrightness::Day,
            height_m: default_height(),
            shape: GraceShape::Flow,
            death_waypoint: true,
            hide_passed: true,
            insert_best: true,
        }
    }
}

fn valid_color(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit())
}

impl GuideSettings {
    /// What these settings say about the routes.
    pub fn route_options(&self) -> RouteOptions {
        RouteOptions {
            death_waypoint: self.death_waypoint,
            hide_passed: self.hide_passed,
        }
    }

    /// The colour as RGB from 0 to 1.
    pub fn rgb(&self) -> [f32; 3] {
        let hex = if valid_color(&self.color) {
            &self.color
        } else {
            DEFAULT_COLOR
        };
        let c = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(255) as f32 / 255.0;
        [c(1), c(3), c(5)]
    }

    /// A missing setting or zero keeps each shape's own reach. Only the
    /// flow leads further than 80 m ([`GuideSettings::flow_look`]).
    pub fn ahead(&self, default: f32) -> f32 {
        match self.path_ahead_m {
            0 => default,
            metres => f32::from(metres.clamp(5, 80)),
        }
    }

    /// A short window still needs a visible light beyond the player's gap.
    pub fn line_look(&self, mut look: crate::line::Look) -> crate::line::Look {
        look.up = self.height_m as f32;
        look.ahead = self.ahead(look.ahead);
        if self.path_ahead_m == 5 {
            look.every = 1;
            look.gap = 0.;
        }
        look
    }

    pub fn flow_look(&self, mut look: crate::flow::Look) -> crate::flow::Look {
        look.up = self.height_m as f32;
        if self.path_ahead_m != 0 {
            look.ahead = f32::from(self.path_ahead_m);
            look.apart = look.apart.min((look.ahead - look.from).max(1.0));
        }
        look
    }

    pub fn ray_look(&self, mut look: crate::grace::Look) -> crate::grace::Look {
        look.up = self.height_m as f32;
        look
    }

    /// Checks a change from the page.
    pub fn check(&self) -> Result<(), String> {
        if !valid_height(self.height_m) {
            return Err("choose a grace light height of 0.2, 0.5, 0.8 or 1.2 m".into());
        }
        if !matches!(
            self.path_ahead_m,
            0 | 5 | 10 | 20 | 30 | 40 | 60 | 80 | 150 | 300 | 500
        ) {
            return Err(
                "choose the default path distance or 5, 10, 20, 30, 40, 60, 80, 150, 300 or 500 m"
                    .into(),
            );
        }
        if !valid_color(&self.color) {
            return Err("the guide's colour must be #rrggbb".into());
        }
        if !valid_fast_travel(self.fast_travel_m) {
            return Err(format!(
                "the fast travel distance must be {MIN_FAST_TRAVEL_M} to {MAX_FAST_TRAVEL_M} m, or empty"
            ));
        }
        Ok(())
    }

    /// The settings in a `config.toml` (defaults for what is missing) and
    /// what was wrong in it; a bad value keeps its default.
    pub fn parse(text: &str) -> (GuideSettings, Vec<String>) {
        let mut s = GuideSettings::default();
        let mut problems = Vec::new();
        // The setting of 0.3.0 and before, used when there is no style.
        let (mut style, mut mist_trail) = (None, false);
        // The distance under its new key and under the one of 0.5.7 and
        // before, whatever their order in the file.
        let (mut far, mut old_far) = (None, None);
        for (key, value, line) in config::values(text, "guide") {
            let flag = |v: &str| match v {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            };
            let bad = |what: &str| format!("config.toml line {line}: [guide] {key} must be {what}");
            match key.as_str() {
                "enabled" | "arrow" | "trail" | "mist_trail" | "death_waypoint" | "hide_passed"
                | "insert_best" | "notices" => match flag(&value) {
                    Some(on) => match key.as_str() {
                        "enabled" => s.enabled = on,
                        "notices" => s.notices = on,
                        "arrow" => s.arrow = on,
                        "trail" => s.trail = on,
                        "death_waypoint" => s.death_waypoint = on,
                        "hide_passed" => s.hide_passed = on,
                        "insert_best" => s.insert_best = on,
                        _ => mist_trail = on,
                    },
                    None => problems.push(bad("true or false")),
                },
                "color" => match config::unquote(&value).filter(|c| valid_color(c)) {
                    Some(c) => s.color = c.to_ascii_lowercase(),
                    None => problems.push(bad("a colour in quotes, \"#rrggbb\"")),
                },
                "style" => match config::unquote(&value).and_then(GuideStyle::parse) {
                    Some(v) => style = Some(v),
                    None => problems.push(bad("\"drawn\", \"grace\" or \"both\"")),
                },
                "brightness" => match config::unquote(&value).and_then(GraceBrightness::parse) {
                    Some(v) => s.brightness = v,
                    None => problems.push(bad("\"subtle\", \"clear\" or \"day\"")),
                },
                "height_m" => match value.parse::<f64>() {
                    Ok(m) if valid_height(m) => s.height_m = m,
                    _ => problems.push(bad("0.2, 0.5, 0.8 or 1.2")),
                },
                "shape" => match config::unquote(&value).and_then(GraceShape::parse) {
                    Some(v) => s.shape = v,
                    None => problems.push(bad("\"line\" or \"rays\"")),
                },
                "path_ahead_m" => match value.parse::<u16>() {
                    Ok(m @ (0 | 5 | 10 | 20 | 30 | 40 | 60 | 80 | 150 | 300 | 500)) => {
                        s.path_ahead_m = m
                    }
                    _ => problems.push(bad("0, 5, 10, 20, 30, 40, 60 or 80")),
                },
                "fast_travel_from_m" => match value.parse::<f32>() {
                    Ok(m) if valid_fast_travel(m) => far = Some(m),
                    _ => problems.push(bad(&format!(
                        "0 or a number from {MIN_FAST_TRAVEL_M} to {MAX_FAST_TRAVEL_M}"
                    ))),
                },
                "fast_travel_m" => match value.parse::<f32>() {
                    Ok(m) if (MIN_FAST_TRAVEL_M..=MAX_FAST_TRAVEL_M).contains(&m) => {
                        old_far = Some(m)
                    }
                    _ => problems.push(bad(&format!(
                        "a number from {MIN_FAST_TRAVEL_M} to {MAX_FAST_TRAVEL_M}"
                    ))),
                },
                // `ground_ribbon` and `ribbon_opacity` (a preview of 0.5.7 and
                // before that no release showed) are no longer read; the
                // lines stay in the file, and so do the other settings.
                _ => {}
            }
        }
        s.fast_travel_m = far
            .or(old_far.filter(|&m| m != OLD_FAST_TRAVEL_M))
            .unwrap_or(DEFAULT_FAST_TRAVEL_M);
        // No style written: the old hidden switch of 0.3.0 if it is on,
        // else the default (the grace light since 0.4.1).
        s.style = style.unwrap_or(if mist_trail {
            GuideStyle::Both
        } else {
            GuideStyle::default()
        });
        (s, problems)
    }

    /// Reads `[guide]` from `dir/config.toml`; defaults without one.
    pub fn load(dir: &Path) -> (GuideSettings, Vec<String>) {
        match std::fs::read_to_string(dir.join("config.toml")) {
            Ok(text) => GuideSettings::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                (GuideSettings::default(), vec![])
            }
            Err(e) => (
                GuideSettings::default(),
                vec![format!("config.toml: {e}; the guide uses its defaults")],
            ),
        }
    }

    /// `text` with every guide setting in `[guide]`, other lines kept
    /// (but the old `mist_trail`, which the style replaces, and the old
    /// `fast_travel_m`, whose 600 does not say whether it was chosen).
    pub fn write_into(&self, text: &str) -> String {
        let mut t = config::remove(text, "guide", "mist_trail");
        t = config::remove(&t, "guide", "fast_travel_m");
        for (key, value) in [
            ("enabled", self.enabled.to_string()),
            ("notices", self.notices.to_string()),
            ("arrow", self.arrow.to_string()),
            ("trail", self.trail.to_string()),
            ("color", format!("\"{}\"", self.color)),
            ("path_ahead_m", self.path_ahead_m.to_string()),
            ("fast_travel_from_m", format!("{}", self.fast_travel_m)),
            ("style", format!("\"{}\"", self.style.as_str())),
            ("brightness", format!("\"{}\"", self.brightness.as_str())),
            ("height_m", self.height_m.to_string()),
            ("shape", format!("\"{}\"", self.shape.as_str())),
            ("death_waypoint", self.death_waypoint.to_string()),
            ("hide_passed", self.hide_passed.to_string()),
            ("insert_best", self.insert_best.to_string()),
        ] {
            t = config::set(&t, "guide", key, &value, NEW_CONFIG);
        }
        t
    }

    /// Saves the settings in `dir/config.toml`, keeping its other lines.
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let path = dir.join("config.toml");
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("config.toml: {e}")),
        };
        write_atomic(&path, self.write_into(&text).as_bytes()).map_err(|e| e.to_string())
    }
}

/// A Site of Grace on a map (from the game's `BonfireWarpParam`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Grace {
    /// Its `BonfireWarpParam` row.
    pub id: u32,
    pub map: MapName,
    /// Map pixel.
    pub x: f32,
    pub y: f32,
    /// Global height for finding the grace's floor on the walking graph.
    #[serde(skip)]
    pub h: Option<f32>,
    /// Its name in the game's text (`PlaceName`), when known.
    pub name: Option<String>,
    /// The text id of its name.
    pub text_id: i32,
    /// Discovered by the player (its event flag is set).
    pub discovered: bool,
}

/// "Fast travel to this grace, then this way."
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FastTravel {
    pub grace: u32,
    pub name: Option<String>,
    pub map: MapName,
    pub x: f32,
    pub y: f32,
    /// From the grace to the waypoint. For suggestions, use the walk
    /// when known, otherwise the straight distance.
    pub distance_m: f32,
    /// The route's own travel (stage 60, "Best order"): the walk on from
    /// the grace, along the walking paths. None for the suggestion by
    /// distance.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foot_m: Option<f32>,
    /// It saves so much that the way on foot pauses in the game
    /// ([`FAR_TRAVEL_M`]); else the way stays lit beside the travel.
    pub pauses: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Stop,
    /// A verified interaction point, distinct from the end of the walk.
    Control,
    /// A drop that costs health or a jump whose miss is deadly: which one
    /// is given with the path on the page.
    Hurt,
    /// Keep the two floors separate without suggesting a direction.
    Break,
    Up,
    Down,
}

/// The cursor and the action sign belong to the current walk. Subsequent
/// walks after ledges are separate, display-only ranges in the same plan.
#[derive(Default)]
pub(crate) struct Run {
    pub drawing: Option<Arc<Drawing>>,
    pub seq: u64,
    pub points: std::ops::Range<usize>,
    pub stop: Option<Cue>,
    following: Vec<(std::ops::Range<usize>, Option<Cue>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Landing {
    pub points: Vec<Point>,
    pub stop: Option<Cue>,
}

pub fn unsupported(a: Point, b: Point) -> bool {
    let step = dist([a[0], a[1]], [b[0], b[1]]);
    let rise = (a[2] - b[2]).abs();
    // Up to a stair's height it is no ledge, also straight up: a way ends so
    // where the marker floats a little over its floor.
    (step <= 0.05 && rise >= 0.5) || rise > 1.0 + 0.85 * step
}

/// A missing floor sample is no permission to draw straight across.
/// Only a verified continuous floor can turn a steep step into a walk.
pub fn step_cue(a: Point, b: Point, note: Option<&WayNote>, step: Option<&Step>) -> Option<Cue> {
    // Words only: the walk goes on over it as over any other.
    let note = note.filter(|n| !n.kind.words_only());
    // A static collision sample cannot see the landing event.
    if note.is_some_and(|n| n.kind == NoteKind::Scripted) {
        return Some(Cue::Down);
    }
    if matches!(
        step,
        Some(Step::Edge {
            kind: Edge::Danger,
            ..
        })
    ) {
        return Some(Cue::Stop);
    }
    if let Some(n) = note {
        return Some(match n.kind {
            NoteKind::Drop if n.hp_pct >= 100 => Cue::Stop,
            NoteKind::Drop if n.hp_pct > 0 => Cue::Hurt,
            NoteKind::Drop => Cue::Down,
            NoteKind::Descent => Cue::Hurt,
            NoteKind::Jump if n.miss_kills() => Cue::Hurt,
            NoteKind::Jump => Cue::Break,
            NoteKind::Ladder | NoteKind::Lift if n.down_m < 0. => Cue::Up,
            NoteKind::Ladder | NoteKind::Lift if n.down_m > 0. => Cue::Down,
            _ => Cue::Break,
        });
    }
    if !unsupported(a, b) {
        return None;
    }
    match step {
        Some(Step::Walk(_)) => None,
        Some(Step::Edge {
            kind: Edge::Down, ..
        }) => Some(Cue::Down),
        _ if a[2] - b[2] >= crate::fall::KILLS_FROM_M => Some(Cue::Stop),
        _ => Some(Cue::Break),
    }
}

fn damage(b: &crate::ways::Blocked) -> Option<u8> {
    let d = b.descent.as_ref()?;
    (d.kind != "staged" && crate::fall::classify(d.depth_m) == crate::fall::Fall::Hurts)
        .then(|| crate::fall::hp_lost_pct(d.depth_m))
}

pub(crate) fn closed_text(b: &crate::ways::Blocked, rest_m: Option<f32>) -> String {
    let says = b.text(rest_m);
    match damage(b) {
        Some(pct) if !says.contains('%') => {
            format!("{says} A direct drop costs about {pct}% of your health.")
        }
        _ => says,
    }
}

fn closed_cue(b: &crate::ways::Blocked) -> Option<Cue> {
    use crate::ways::{GateKind, actions::Step};
    let action = b.action.as_deref();
    let first = action.and_then(|a| a.phases.first()).map(|p| p.step);
    match b.kind {
        GateKind::Wall => None,
        GateKind::Lift if matches!(first, Some(Step::Wait | Step::Ride)) => Some(Cue::Break),
        _ if matches!(first, Some(Step::Call | Step::Pull))
            && action.and_then(|a| a.control) == Some(b.at) =>
        {
            Some(Cue::Control)
        }
        GateKind::Descent if damage(b).is_some() => Some(Cue::Hurt),
        _ => Some(Cue::Stop),
    }
}

impl Run {
    pub fn of(
        path: &crate::navigate::PathInfo,
        points: &[Point],
        here: Option<crate::navigate::Here>,
        drawing: Option<Arc<Drawing>>,
        was: (u64, usize),
    ) -> Self {
        let stop = if let Some(via) = path.via.first() {
            Some(match (via.kind, via.dir) {
                ("lift" | "spring", "up") => Cue::Up,
                ("lift" | "spring", "down") => Cue::Down,
                _ => Cue::Break,
            })
        } else if path.no_way_in {
            // The nearest ground to a stop no way leads into, or the back
            // of a door that opens from its other side (finding 23): no X
            // there, it is no place to go to.
            Some(Cue::Break)
        } else if let Some(b) = &path.blocked {
            closed_cue(b)
        } else {
            (path.ends_short || path.ends_off_m.is_some()).then_some(Cue::Stop)
        };
        Self::split_from(
            path.seq,
            points,
            &path.notes,
            here.filter(|h| h.map == path.map && h.have_height)
                .map(|h| h.at),
            stop,
            drawing,
            if was.0 == path.seq { was.1 } else { 0 },
        )
    }

    #[cfg(test)]
    fn split(
        seq: u64,
        points: &[Point],
        notes: &[WayNote],
        here: Option<Point>,
        stop: Option<Cue>,
        drawing: Option<Arc<Drawing>>,
    ) -> Self {
        Self::split_from(seq, points, notes, here, stop, drawing, 0)
    }

    /// `passed`: where the run shown before on this very path began. An
    /// action the player was past stays so while they are on the ground
    /// behind it: a hop, or a floor the path runs a little above, does not
    /// bring back the stretch before it (every light would go out and
    /// start anew).
    fn split_from(
        seq: u64,
        points: &[Point],
        notes: &[WayNote],
        here: Option<Point>,
        stop: Option<Cue>,
        drawing: Option<Arc<Drawing>>,
        passed: usize,
    ) -> Self {
        let mut run = Self {
            drawing,
            seq,
            points: 0..points.len(),
            stop,
            following: Vec::new(),
        };
        // The action itself is not a walking segment. A player midway up
        // a ladder may already project closer to the top than the bottom.
        // Require the landing floor before advancing to the next run.
        let progress = here.and_then(|p| cursor(points, p, true));
        let mut notes = notes
            .iter()
            .filter_map(|n| {
                // Older smoothed paths can omit the takeoff. In that case
                // stop at the start of the containing segment.
                let index = points
                    .iter()
                    .position(|p| *p == n.at)
                    .or_else(|| cursor(points, n.at, true).map(|c| c.0))?;
                Some((index, n))
            })
            .peekable();
        for (i, &at) in points.iter().enumerate() {
            let note = notes.next_if(|(index, _)| *index == i).map(|(_, n)| n);
            // Multiple actions can project to one old smoothed segment.
            while notes.next_if(|(index, _)| *index <= i).is_some() {}
            // Words only break no line.
            let note = note.filter(|n| !n.kind.words_only());
            let next = points.get(i + 1);
            let step = next
                .filter(|&&b| unsupported(at, b))
                .and_then(|_| run.drawing.as_ref()?.step(i));
            let Some(cue) = step_cue(at, next.copied().unwrap_or(at), note, step) else {
                continue;
            };
            // The first supported point below a lip can be several
            // metres before the landing cell's centre. Projecting onto
            // the raw diagonal there would leave the cue overhead.
            if run.following.is_empty()
                && let (Some(player), Some(Step::Edge { landing, .. })) = (here, step)
                && (player[2] - at[2]).abs() > 0.5
                && landing.iter().any(|p| {
                    (player[2] - p[2]).abs() <= 0.5
                        && (player[0] - p[0]).hypot(player[1] - p[1]) <= 0.6
                })
            {
                run.points.start = i + 1;
                continue;
            }
            if run.following.is_empty()
                && i < passed
                && let (Some((j, q, _)), Some(player), Some(landing)) = (progress, here, next)
                && STILL_ON_M.contains(&(player[2] - q[2]))
                && (j > i || (j == i && (player[2] - landing[2]).abs() < (player[2] - at[2]).abs()))
            {
                run.points.start = i + 1;
                continue;
            }
            if run.following.is_empty()
                && let (Some((j, q, error)), Some(player), Some(landing)) = (progress, here, next)
                && error < WALK_OFF_M
                && (q[2] - player[2]).abs() <= 0.5
                && (j > i || (j == i && q == *landing && at != *landing))
            {
                run.points.start = i + 1;
                continue;
            }
            if let Some((range, end)) = run.following.last_mut() {
                range.end = i + 1;
                *end = Some(cue);
            } else {
                run.points.end = i + 1;
                run.stop = Some(cue);
            }
            // The light goes on behind every action the way itself goes on
            // behind (the owner, 26 Dec): a light that ends reads as a way
            // that ends.
            if next.is_none() {
                break;
            }
            run.following.push((i + 1..points.len(), stop));
        }
        run
    }

    pub fn apply_drawing(&self, t: &mut GuideTarget, mapper: &WorldMapper) -> Option<Vec<Point>> {
        let drawing = self.drawing.as_ref()?;
        let convert = |range| -> Option<Vec<_>> {
            if !t.path_heights || t.path_local.is_empty() {
                return None;
            }
            let frame = BlockId::parse(&t.frame)?;
            drawing
                .ground_run(range)?
                .into_iter()
                .map(|[x, y, h]| mapper.to_local(frame, &px_to_global(t.map, [x, y], h)))
                .collect()
        };
        let line = convert(self.points.clone());
        // Wait for the display worker's verdict on the gap. In particular
        // a seemingly short step can have a lethal pit between its ends.
        if line.is_some() {
            for (range, stop) in &self.following {
                let Some(points) = convert(range.clone()) else {
                    break;
                };
                t.landings.push(Landing {
                    points,
                    stop: *stop,
                });
            }
        }
        // A failed conversion or an incomplete piece must never expose
        // the raw diagonal of a step admitted on its collision samples.
        if line.is_none()
            && self
                .points
                .clone()
                .any(|i| matches!(drawing.step(i), Some(Step::Walk(_))))
        {
            return Some(Vec::new());
        }
        if line.is_some()
            && self.points.start == 0
            && let Some(corner) = &mut t.path_corner
        {
            // The incoming prefix stays pinned, but a verified stair
            // between two pins has extra height samples.
            let extra: usize = (0..*corner)
                .filter_map(|i| match drawing.step(i) {
                    Some(Step::Walk(samples)) => Some(samples.len()),
                    _ => None,
                })
                .sum();
            *corner += extra;
        }
        line
    }

    pub fn apply(self, t: &mut GuideTarget) {
        t.run = (self.seq, self.points.start);
        t.stop = self.stop;
        if self.points.start != 0 {
            t.path_corner = None;
            t.keys_from = None;
        }
        if self.points.start != 0 || self.points.end != t.path_local.len() {
            t.path_local = t.path_local.get(self.points).unwrap_or_default().to_vec();
        }
        if t.stop.is_some() {
            t.onward.clear();
            // Nothing leads on behind a stop, except for the one line.
            let legs = t.onward_legs.drain(..).filter(|l| l.heights);
            let legs: Vec<_> = legs.map(|l| l.points).collect();
            t.onward_rest.splice(0..0, legs);
        }
    }
}

/// Where the next waypoint is, from the player.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GuideTarget {
    /// The route's id, the waypoint's id, its place (from 0) and the
    /// route's length.
    pub route: String,
    pub waypoint: u32,
    pub index: usize,
    pub total: usize,
    pub name: String,
    /// The waypoint's map and pixel.
    pub map: MapName,
    pub px: [f32; 2],
    /// Whether the player is live on the waypoint's map (so the game can
    /// show the way).
    pub on_player_map: bool,
    /// The block whose coordinate frame `local` is in: the player's.
    pub frame: String,
    /// The waypoint in the player's frame; its height is the player's
    /// (waypoints have none). `None` when it is not on the player's map.
    pub local: Option<[f32; 3]>,
    /// Straight distance on the map, and the direction in degrees
    /// clockwise from north; from the player's last point on the map when
    /// not live.
    pub distance_m: Option<f32>,
    pub bearing_deg: Option<f32>,
    /// The way on foot along `path` from where the player is (metres on
    /// the map); `None` without a walking path or far off it.
    pub walk_m: Option<f32>,
    /// The small dungeon the player is in (`m31_03`), when in one: the
    /// distances count from the player's true place in there.
    pub inside: Option<String>,
    /// The small dungeon the waypoint lies in, when it was put on
    /// something in one.
    pub dungeon: Option<String>,
    /// A walking path to it, on its map (stage 10); `None` without one:
    /// then nothing is drawn in the game.
    pub path: Option<Vec<MapPoint>>,
    /// The walking path ends short of the waypoint: the way drawn ends
    /// where it does, and nothing leads on from there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub path_ends_short: bool,
    /// No way in to the waypoint is known from here
    /// ([`crate::navigate::PathInfo::no_way_in`]): the path only leads
    /// near it or to the back of a door, and nothing marks its end as a
    /// place to go to.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_way_in: bool,
    /// The current search and action-delimited stretch of the path.
    #[serde(skip)]
    pub run: (u64, usize),
    #[serde(skip)]
    pub stop: Option<Cue>,
    /// Separate floor runs for the lights. Never part of the cursor,
    /// the page path, the action cue, or the walking test's destination.
    #[serde(skip)]
    pub(crate) landings: Vec<Landing>,
    /// Interaction point at its actual height, used only for a verified control.
    #[serde(skip)]
    pub control_local: Option<Point>,
    /// The path search has answered and knows no walking path to it
    /// (not set while it has not answered yet).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_path: bool,
    /// The path's points in the player's frame (empty without a path).
    /// Their height is the path's when `path_heights`, else the player's.
    pub path_local: Vec<[f32; 3]>,
    /// While riding a lift the visible run begins on the exit floor.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lift_exit: bool,
    /// Stable ride and exit instruction for a hand lift. Before boarding
    /// it identifies the floor to mark. Announce it once aboard.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hand_lift: Option<String>,
    /// Whether `path_local` carries the path's own heights (the ground
    /// the path graph found), so that what is laid along it can stand on
    /// the right floor of a place with several.
    pub path_heights: bool,
    /// The route's waypoints after this one that are still to visit, as
    /// far as they are on the same map: their ids and their places in the
    /// player's frame (at the player's height). Empty when the waypoint is
    /// not on the player's map. What is laid along the way in the game
    /// goes on past the waypoint through these.
    #[serde(skip)]
    pub onward: Vec<(u32, [f32; 3])>,
    /// The walking paths of the legs after this waypoint (stage 23a):
    /// the first from this waypoint to `onward[0]`, the next from there
    /// to `onward[1]`... as far as they were found and are of use (see
    /// [`crate::navigate::onward_legs`]); what is laid along the way ends
    /// where they do. Empty until the player is near the waypoint.
    #[serde(skip)]
    pub onward_legs: Vec<OnwardLeg>,
    /// The way on past the first drop, jump, ladder or lift behind the
    /// waypoint, walk by walk ([`crate::glide::walks`] alone goes there).
    #[serde(skip)]
    pub onward_rest: Vec<Vec<[f32; 3]>>,
    /// The path goes round a waypoint just reached (stage 31): the index
    /// in `path_local` of its point. The way leads there until the
    /// player has passed it, then on ([`GuideTarget::path_start`]).
    #[serde(skip)]
    pub path_corner: Option<usize>,
    /// ... and the player has passed it (seen so by the path thread).
    #[serde(skip)]
    pub corner_passed: bool,
    /// The waypoint the golden line's lights are counted from and where
    /// it lies along `path_local` (metres on the ground plane from its
    /// first point), when that is not this waypoint: the one the way
    /// turned at, so the lights keep their numbers
    /// ([`crate::navigate::Corner`]).
    #[serde(skip)]
    pub keys_from: Option<(u32, f32)>,
    pub fast_travel: Option<FastTravel>,
    /// The page can still show a suggested grace and the game's refusal.
    /// In the game keep guiding on foot while travel is unavailable.
    #[serde(skip)]
    pub(crate) travel_blocked: bool,
    /// The waypoint itself is behind a connection (a well's lift down to
    /// the underground, a sending gate): `map`, `px`, `local` and the
    /// path are the connection's, where the guide leads first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub via_connection: bool,
    /// The waypoint lies inside this small dungeon (`m32_07`) and no way
    /// to it is known from where the player is: `px`, `local` and the
    /// path are the dungeon's entrance, where the guide leads; the rest
    /// of the way is inside (stage 50).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entrance: Option<String>,
    /// The way to the waypoint is closed in the player's world (stage
    /// 57): `px`, `local` and the path are the closed door or gate's,
    /// where the guide leads, and this says what opens it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed: Option<String>,
    /// The waypoint waits on a quest (stage 72, [`crate::store::Waypoint::needs`]): what
    /// the page wrote, for the banner to say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub needs: Option<String>,
    /// What blocks the waypoint's items (a seal, an enemy that carries
    /// them), read live from the game ([`crate::itemgates`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate: Option<crate::itemgates::Mark>,
    /// The player is in the area of the enemy that carries the stop's
    /// items ([`crate::dropstops`]): no way is shown, and this says what
    /// to look for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
    /// The stop is a later one walked to first: the route's own next one
    /// it goes before. The page shows this target as the next stop while
    /// that one is still the route's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<u32>,
}

impl GuideTarget {
    /// Travel leads to this waypoint and the player can take it: the
    /// game shows the travel cue, not the way on foot. Both a suggestion
    /// and the route's own travel (stage 60) pause the in-game walk when
    /// they save much ([`FastTravel::pauses`]); the route's own ends once
    /// the player is at the grace or the walk from the player is not
    /// longer than from it ([`planned_travel`]).
    pub fn travel_waits(&self) -> bool {
        self.travel_offered().is_some_and(|f| f.pauses)
    }

    /// The travel the player can take now, whether the way on foot pauses
    /// for it or stays lit beside it.
    pub fn travel_offered(&self) -> Option<&FastTravel> {
        self.fast_travel.as_ref().filter(|_| !self.travel_blocked)
    }
}

fn dist(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Degrees clockwise from north (map up), from `a` to `b` in map pixels.
pub fn bearing(a: [f32; 2], b: [f32; 2]) -> f32 {
    let deg = (b[0] - a[0]).atan2(a[1] - b[1]).to_degrees();
    if deg < 0.0 { deg + 360.0 } else { deg }
}

/// The walking path of one leg of the route past the next waypoint, in
/// the player's frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OnwardLeg {
    pub points: Vec<[f32; 3]>,
    /// Whether the points carry the path's own heights (else the
    /// player's).
    pub heights: bool,
    /// Whether it reaches its waypoint: the last leg may be cut off
    /// where what is laid along it ends anyway.
    pub whole: bool,
}

/// Gives `target` the walking paths of the legs after its waypoint:
/// `legs` are on the waypoint's map (pixel x, pixel y, height; non-finite when
/// unknown), one for each of `target.onward` from the first, the last
/// perhaps cut short (`cut`). Nothing when the waypoint is not on the
/// player's map.
pub fn lay_onward(
    target: &mut GuideTarget,
    position: &Position,
    mapper: Option<&WorldMapper>,
    legs: &[Vec<[f32; 3]>],
    cut: bool,
) {
    target.onward_legs.clear();
    target.onward_rest.clear();
    let (Some(mapper), Some(player), true) = (mapper, position.global, target.local.is_some())
    else {
        return;
    };
    let frame = BlockId::parse(&position.frame).unwrap_or(BlockId::NONE);
    for (i, leg) in legs.iter().enumerate().take(target.onward.len()) {
        // Do not light a vertical jump in a future leg even when there
        // are no action notes available for it.
        let end = leg.windows(2).position(|w| unsupported(w[0], w[1]));
        let leg = &leg[..end.map_or(leg.len(), |i| i + 1)];
        let heights = !leg.is_empty() && leg.iter().all(|p| p[2].is_finite());
        let points: Option<Vec<[f32; 3]>> = leg
            .iter()
            .map(|p| {
                let y = if heights { p[2] } else { player.y };
                mapper.to_local(frame, &px_to_global(target.map, [p[0], p[1]], y))
            })
            .collect();
        let Some(points) = points.filter(|p| !p.is_empty()) else {
            break;
        };
        target.onward_legs.push(OnwardLeg {
            points,
            heights,
            whole: end.is_none() && !(cut && i + 1 == legs.len()),
        });
        if end.is_some() {
            break;
        }
    }
}

/// Gives `target` what comes behind the legs [`lay_onward`] gave it, walk
/// by walk: what it left out of `legs` at a vertical step, and `rest`
/// ([`crate::navigate::Onward::rest`]).
pub fn lay_rest(
    target: &mut GuideTarget,
    position: &Position,
    mapper: &WorldMapper,
    legs: &[Vec<[f32; 3]>],
    rest: &[Vec<[f32; 3]>],
) {
    let laid = target.onward_legs.len();
    if laid == 0 || target.local.is_none() {
        return;
    }
    let frame = BlockId::parse(&position.frame).unwrap_or(BlockId::NONE);
    let left =
        (legs.get(laid - 1)).and_then(|l| l.get(target.onward_legs[laid - 1].points.len()..));
    let later = legs.iter().take(target.onward.len()).skip(laid);
    let all = left.into_iter().chain(later.chain(rest).map(Vec::as_slice));
    for walk in all.filter(|w| !w.is_empty()) {
        let points: Option<Vec<_>> = walk
            .iter()
            .map(|p| {
                let on_map = || px_to_global(target.map, [p[0], p[1]], p[2]);
                p[2].is_finite()
                    .then(|| mapper.to_local(frame, &on_map()))?
            })
            .collect();
        let Some(points) = points else { break };
        target.onward_rest.push(points);
    }
}

/// The discovered grace to fast travel to before walking to `to` on `map`
/// from where the player is (`from`, on the same map; `None` on another
/// map or in a dungeon), by straight lines alone: see
/// [`TravelDistances::suggest`]. `far_m`: the player's setting.
pub fn fast_travel(
    graces: &[Grace],
    map: MapName,
    to: [f32; 2],
    from: Option<[f32; 2]>,
    far_m: f32,
) -> Option<FastTravel> {
    TravelDistances::default().suggest(graces, map, to, from.map(|p| (map, p)), far_m, None)
}

/// The travel the guide told for this waypoint until now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Told {
    pub grace: u32,
    /// The route's own travel, not a suggestion.
    pub planned: bool,
    /// The way on foot paused for it.
    pub paused: bool,
}

/// Whether the way on foot pauses for a travel: the walk is long and the
/// walk from the grace much shorter. A way that was lit until now
/// (`told`, for the same grace) stays lit a little longer.
fn pauses(walk: f32, from_grace: f32, grace: u32, told: Option<Told>) -> bool {
    let lit = told.is_some_and(|t| t.grace == grace && !t.paused);
    let walk = walk - if lit { TRAVEL_HOLD_M } else { 0. };
    walk > FAR_TRAVEL_M && from_grace <= walk * MUCH_CLOSER
}

/// Either walk can be unknown. Fall back to straight distance only for
/// the missing side of the comparison.
#[derive(Clone, Copy, Default)]
pub(crate) struct TravelDistances {
    pub player: Option<f32>,
    /// What the walk counts for uncertain or harmful places on it.
    pub risk_m: f32,
    /// The search has answered that no way on foot leads there.
    pub no_way: bool,
    /// And nothing the player does where they are opens one
    /// ([`shut_in`]): this place is left by travelling.
    pub shut_in: bool,
    pub best: Option<crate::order::GraceWalk>,
    /// Something is still shut on the way from that grace
    /// ([`crate::order::FromGraces`]).
    pub best_shut: bool,
    /// The map has ways, and none is known from any lit grace: nothing is
    /// proposed, a grace near in a straight line may stand behind a cliff.
    pub no_grace: bool,
    /// The search over all maps has answered: what the way from the player
    /// costs by its measure, infinite when `best` saves more than the
    /// travel's price or no way is known from here.
    pub here_cost: Option<f32>,
}

impl TravelDistances {
    /// The grace to travel to, on whichever map it stands, by Best order's
    /// rule ([`travel_shortens`]): the travel and the way from it are
    /// shorter than the way from here, and not only by a riskier way. A way
    /// shut on both sides is weighed the same. On a map without ways: the
    /// nearest in a straight line, when it saves much. Never for a walk up
    /// to `far_m`. `here`: the player's map and place on it.
    pub(crate) fn suggest(
        self,
        graces: &[Grace],
        map: MapName,
        to: [f32; 2],
        here: Option<(MapName, [f32; 2])>,
        far_m: f32,
        told: Option<Told>,
    ) -> Option<FastTravel> {
        let line = here.filter(|h| h.0 == map).map(|h| dist(h.1, to));
        let shut_m = self.best.map_or(0., |b| b.risk_m);
        let walk = self
            .player
            .or_else(|| self.here_cost.map(|c| (c - shut_m).max(0.)))
            .unwrap_or_else(|| line.unwrap_or(f32::INFINITY));
        let mut lit = graces.iter().filter(|g| g.discovered);
        let held = |g: &Grace| match told {
            Some(t) if !t.planned && t.grace == g.id => TRAVEL_HOLD_M,
            _ => 0.,
        };
        let (g, d) = match self.best {
            Some(best) => {
                let g = lit.find(|g| g.id == best.grace)?;
                let longer = |m: f32| f64::from(m) + f64::from(held(g));
                let cost = f64::from(best.m + best.risk_m);
                let saves = match (self.player, self.here_cost) {
                    (None, _) if self.shut_in && !self.best_shut => true,
                    (None, Some(c)) => travel_shortens(longer(c), cost),
                    (None, None) if self.no_way || self.shut_in => true,
                    _ => {
                        travel_shortens(longer(walk), best.m.into())
                            && travel_shortens(longer(walk + self.risk_m), cost)
                    }
                };
                saves.then_some((g, best.m))?
            }
            None if self.no_grace => return None,
            None => {
                let (g, d) = lit
                    .filter(|g| g.map == map)
                    .map(|g| (g, dist([g.x, g.y], to)))
                    .min_by(|a, b| a.1.total_cmp(&b.1))?;
                let walk = walk + held(g);
                (walk > FAR_TRAVEL_M && d <= walk * MUCH_CLOSER).then_some((g, d))?
            }
        };
        // At the grace already. Two known walks say so better: it may be on
        // another floor.
        let walks = self.best.is_some() && (self.player.is_some() || self.here_cost.is_some());
        // Shut in: the travel is the way, however near the stop is.
        let leaves =
            self.shut_in && self.player.is_none() && self.best.is_some() && !self.best_shut;
        let near = far_m > 0. && walk + held(g) <= far_m && !leaves;
        if near || !walks && here.is_some_and(|h| at_grace(h, g)) {
            return None;
        }
        Some(FastTravel {
            grace: g.id,
            name: g.name.clone(),
            map: g.map,
            x: g.x,
            y: g.y,
            distance_m: d,
            foot_m: None,
            pauses: leaves || pauses(walk, d, g.id, told),
        })
    }
}

/// Whether the player (their map and place on it) stands at the grace.
fn at_grace(here: (MapName, [f32; 2]), g: &Grace) -> bool {
    here.0 == g.map && dist(here.1, [g.x, g.y]) <= TRAVEL_ARRIVED_M
}

/// What is known of the way on foot from the player to a waypoint with
/// the route's own travel, for [`planned_travel`] (stage 72, finding 27).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TravelWalk {
    /// The walk along the walking path the path thread found from the
    /// player; infinite when it found no way on foot (none, or only to a
    /// closed way). None while it has not answered for this waypoint.
    pub walk_m: Option<f32>,
    /// The player's height over (+) or under (−) the waypoint, when both
    /// are known.
    pub rise_m: Option<f32>,
    /// Whether the travel still waited for this waypoint until now: kept
    /// while the walk is searched again, so the guide does not flicker
    /// between the travel and the way on foot.
    pub waited: Option<bool>,
    /// What the guide told until now, the route's travel or a suggestion.
    pub told: Option<Told>,
    /// No way on foot leads on from where the player is, and nothing they
    /// can do there opens one ([`shut_in`]).
    pub shut_in: bool,
}

/// Whether a path that does not lead to its waypoint leaves the player
/// shut in: the only ways out are travelling and what is done elsewhere
/// (the sealing tree at the Church of the Bud before it can be burnt, a
/// door that opens from its other side). A lift to call, a lever, a door
/// or a gate whose key is held is opened right there: its own words lead
/// on.
pub(crate) fn shut_in(path: &crate::navigate::PathInfo) -> bool {
    use crate::ways::{GateKind, actions::Step};
    if !path.found {
        return path.reason == Some("unreachable");
    }
    if path.no_way_in {
        return true;
    }
    let Some(b) = &path.blocked else {
        return false;
    };
    if b.inactive || b.needs.iter().any(|n| n.held == Some(false)) || b.item_held == Some(false) {
        return true;
    }
    let first = b.action.as_deref().and_then(|a| a.phases.first());
    let done_here = matches!(
        b.kind,
        GateKind::Door
            | GateKind::Lift
            | GateKind::Ladder
            | GateKind::Lever
            | GateKind::Wall
            | GateKind::Descent
    ) || b.item_held == Some(true)
        || first.is_some_and(|p| matches!(p.step, Step::Open | Step::Pull | Step::Call));
    !done_here
}

/// The travel the route itself plans before the waypoint (stage 60): its
/// grace, named only once discovered (spoiler-free), as long as walking
/// on from the player is longer than the
/// walk on from the grace (`foot_m`, stage 72). Over at the grace itself.
/// Once over it comes back only when it is worth it anew
/// ([`travel_shortens`]).
/// While that walk is not known (`walk`), the last answer for the
/// waypoint holds; without one, the player's straight distance, counting
/// the height, against the grace's. The grace may stand on another map
/// than the waypoint, the well down to it say. `None` when the grace is
/// not known (the graces not read yet). `here`: the player's map and place.
pub fn planned_travel(
    graces: &[Grace],
    travel: &crate::store::Travel,
    map: MapName,
    to: [f32; 2],
    here: Option<(MapName, [f32; 2])>,
    walk: TravelWalk,
) -> Option<FastTravel> {
    let g = graces.iter().find(|g| g.id == travel.grace)?;
    let across = g.map != map;
    let d = if across {
        travel.foot_m
    } else {
        dist([g.x, g.y], to)
    };
    // The player's straight line to it, counting the height.
    let line = here
        .filter(|h| h.0 == map)
        .map(|h| dist(h.1, to).hypot(walk.rise_m.unwrap_or(0.0)));
    // At the grace (warped there, or walked), or the walk from here is not
    // longer than the one from the grace: the way on foot is led as usual.
    // A short straight line is no short walk (finding 27: 67 m straight
    // was a 416 m walk through a connection).
    let walks = |h: (MapName, [f32; 2])| {
        at_grace(h, g)
            || match (walk.walk_m, walk.waited) {
                (Some(m), Some(false)) => !travel_shortens(m.into(), travel.foot_m.into()),
                (Some(m), _) => m <= travel.foot_m,
                (None, Some(waited)) => !waited,
                (None, None) => line.is_some_and(|l| l <= d),
            }
    };
    if here.is_some_and(walks) {
        return None;
    }
    let told = walk.told.filter(|t| t.planned && t.grace == g.id);
    let pauses = match (walk.walk_m, told, line) {
        (Some(m), ..) => pauses(m, travel.foot_m, g.id, told),
        (None, Some(t), _) => t.paused,
        (None, None, Some(l)) => pauses(l, travel.foot_m, g.id, None),
        (None, None, None) => true,
    };
    Some(FastTravel {
        grace: g.id,
        name: g.discovered.then(|| g.name.clone()).flatten(),
        map: g.map,
        x: g.x,
        y: g.y,
        distance_m: d,
        foot_m: Some(travel.foot_m),
        pauses,
    })
}

/// Decide travel against the route waypoint before a walk substitutes
/// the entrance, gate or connection it reaches first. A path search
/// starting or finishing must not switch the travel instruction.
pub(crate) fn travel_for(
    next: &NextWaypoint,
    position: &Position,
    graces: &[Grace],
    settings: &GuideSettings,
    walk: TravelWalk,
    distances: impl FnOnce(Option<[f32; 2]>) -> TravelDistances,
) -> Option<FastTravel> {
    let w = &next.waypoint;
    let to = [w.x, w.y];
    let here = position
        .walking()
        .or(position.map)
        .map(|m| (m.name, [m.x, m.y]));
    let from = here.filter(|h| h.0 == w.map).map(|h| h.1);
    w.travel
        .as_ref()
        .and_then(|t| planned_travel(graces, t, w.map, to, here, walk))
        .or_else(|| {
            let far = settings.fast_travel_m;
            distances(from).suggest(graces, w.map, to, here, far, walk.told)
        })
}

/// The guide target for the next waypoint, seen from `position`; `None`
/// without one. `path` is a walking path to it on its map, if known, and
/// `heights` the height of each of its points (global metres; empty or
/// non-finite when unknown). `walk`: what is known of the way on foot,
/// for the route's own travel ([`planned_travel`]).
#[allow(clippy::too_many_arguments)]
pub fn target(
    next: &NextWaypoint,
    position: &Position,
    mapper: Option<&WorldMapper>,
    graces: &[Grace],
    settings: &GuideSettings,
    path: Option<Vec<MapPoint>>,
    heights: &[f32],
    walk: TravelWalk,
) -> GuideTarget {
    let travel = travel_for(next, position, graces, settings, walk, |_| {
        TravelDistances::default()
    });
    target_with_travel(next, position, mapper, travel, path, heights)
}

pub(crate) fn target_with_travel(
    next: &NextWaypoint,
    position: &Position,
    mapper: Option<&WorldMapper>,
    fast_travel: Option<FastTravel>,
    path: Option<Vec<MapPoint>>,
    heights: &[f32],
) -> GuideTarget {
    let w = &next.waypoint;
    let px = [w.x, w.y];
    // Inside a small dungeon the player's true place counts: the guide
    // goes on in there.
    let point = position
        .walking()
        .or(position.map)
        .filter(|m| m.name == w.map);
    // In there only along a walking path: a line straight
    // through the rock leads nowhere.
    let inside = position.inside.is_some() && position.map.is_none_or(|m| !m.live);
    let on_player_map = point.is_some_and(|m| m.live)
        && position.status == Status::Tracking
        && (!inside || path.as_ref().is_some_and(|p| !p.is_empty()));
    let from = point.map(|m| [m.x, m.y]);
    // Into the player's frame: the waypoint at the player's height.
    let frame = BlockId::parse(&position.frame).unwrap_or(BlockId::NONE);
    let at_height = |p: [f32; 2], y: f32| -> Option<[f32; 3]> {
        mapper?.to_local(frame, &px_to_global(w.map, p, y))
    };
    let to_local = |p: [f32; 2]| at_height(p, position.global?.y);
    let local = on_player_map.then(|| to_local(px)).flatten();
    let path_heights = path
        .as_ref()
        .is_some_and(|p| p.len() == heights.len() && heights.iter().all(|h| h.is_finite()));
    let path_local = match (&path, local) {
        (Some(points), Some(_)) => points
            .iter()
            .enumerate()
            .filter(|(_, p)| p.name == w.map)
            .filter_map(|(i, p)| match path_heights {
                true => at_height([p.x, p.y], heights[i]),
                false => to_local([p.x, p.y]),
            })
            .collect(),
        _ => Vec::new(),
    };
    let onward = match local {
        Some(_) => next
            .onward
            .iter()
            .map_while(|o| Some((o.id, to_local([o.x, o.y])?)))
            .collect(),
        None => Vec::new(),
    };
    GuideTarget {
        route: next.route.clone(),
        waypoint: w.id,
        index: next.index,
        total: next.total,
        name: w.name.clone(),
        map: w.map,
        px,
        on_player_map,
        frame: frame.name(),
        local,
        distance_m: from.map(|f| dist(f, px)),
        bearing_deg: from.map(|f| bearing(f, px)),
        walk_m: path.as_ref().zip(from).and_then(|(p, f)| {
            let heights = if path_heights { heights } else { &[] };
            walk_left(p, heights, f, position.global.map(|g| g.y))
        }),
        inside: inside.then(|| position.block.chars().take(6).collect()),
        dungeon: w.dungeon.clone(),
        path,
        path_ends_short: false,
        no_way_in: false,
        run: (0, 0),
        stop: None,
        landings: Vec::new(),
        control_local: w.h.and_then(|h| at_height(px, h)),
        no_path: false,
        path_local,
        lift_exit: false,
        hand_lift: None,
        path_heights,
        onward,
        onward_legs: Vec::new(),
        onward_rest: Vec::new(),
        path_corner: None,
        corner_passed: false,
        keys_from: None,
        fast_travel,
        travel_blocked: false,
        via_connection: false,
        entrance: None,
        closed: None,
        needs: Some(w.needs.trim())
            .filter(|n| !n.is_empty())
            .map(str::to_string),
        gate: None,
        look: None,
        before: next.before,
    }
}

// --- what the game draws -------------------------------------------------------------

/// Distances ahead of the player for the two arrows.
pub const CHEVRON_AHEAD: [f32; 2] = [2.6, 3.8];
pub const CHEVRON_LENGTH: f32 = 0.9;
pub const CHEVRON_HALF_WIDTH: f32 = 0.6;
/// Trail: segments of this length, this far apart, from `TRAIL_START` to
/// `TRAIL_END` metres ahead along the walking path.
pub const TRAIL_SEGMENT: f32 = 2.0;
/// Half the width of a trail dash (drawn as a flat strip).
pub const TRAIL_HALF_WIDTH: f32 = 0.12;
pub const TRAIL_STEP: f32 = 4.0;
pub const TRAIL_START: f32 = 5.0;
pub const TRAIL_END: f32 = 60.0;
/// Fully opaque from this far ahead; fainter nearer the player, and over
/// the last `TRAIL_FADE_OUT` metres.
pub const TRAIL_FADE_IN: f32 = 16.0;
pub const TRAIL_FADE_OUT: f32 = 20.0;
/// Shapes this close to the waypoint are left out.
pub const NEAR_WAYPOINT: f32 = 2.0;
/// Drawn a little above the player's feet, so the ground hides less of it.
pub const ABOVE_FEET: f32 = 0.25;
/// This near the route's travel grace (map metres) the player counts as
/// there: arrived by travel (the game puts the player a few metres off
/// it) or on foot.
pub const TRAVEL_ARRIVED_M: f32 = 40.0;

/// One shape for the game's debug renderer, in the player's frame (the
/// DLL adds the physics offset). Colours are RGBA from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// A line, or a flat strip on the ground `2 * half_width` wide.
    Line {
        from: [f32; 3],
        to: [f32; 3],
        half_width: f32,
        rgba: [f32; 4],
    },
    Capsule {
        bottom: [f32; 3],
        top: [f32; 3],
        radius: f32,
        rgba: [f32; 4],
    },
    Triangle {
        a: [f32; 3],
        b: [f32; 3],
        c: [f32; 3],
        rgba: [f32; 4],
    },
}

/// Snap a trail dash only if both ends have support on the same walk.
/// A cast that hits an upper landing at just one end would otherwise
/// stretch the strip vertically across the stairwell. Never substitute
/// the player's height for a missing hit.
pub fn ground_dash(
    mut from: [f32; 3],
    mut to: [f32; 3],
    path_heights: bool,
    mut floor: impl FnMut([f32; 3]) -> Option<f32>,
) -> Option<([f32; 3], [f32; 3])> {
    let expected_rise = to[1] - from[1];
    for p in [&mut from, &mut to] {
        p[1] -= ABOVE_FEET;
        let hit = floor(*p)?;
        // Leave room for steps and coarse path heights.
        if !hit.is_finite() || (path_heights && (hit - p[1]).abs() > 1.5) {
            return None;
        }
        p[1] = hit + ABOVE_FEET;
    }
    // Allow stairs up to 45 degrees. With known heights also reject
    // more than a metre of unexpected rise or fall over a two-metre dash.
    let rise = to[1] - from[1];
    if rise.abs() > TRAIL_SEGMENT || (path_heights && (rise - expected_rise).abs() > 1.0) {
        return None;
    }
    Some((from, to))
}

/// Keep the path height for floor probes, but measure spacing in x and z.
struct Walk {
    points: Vec<[f32; 3]>,
}

impl Walk {
    fn len(&self) -> f32 {
        self.points.windows(2).map(|w| flat(w[0], w[1])).sum()
    }

    /// The point `s` metres along, and the direction there.
    fn at(&self, mut s: f32) -> Option<([f32; 3], [f32; 2])> {
        for w in self.points.windows(2) {
            let l = flat(w[0], w[1]);
            if l <= f32::EPSILON {
                continue;
            }
            let d = [(w[1][0] - w[0][0]) / l, (w[1][2] - w[0][2]) / l];
            if s <= l {
                let p = std::array::from_fn(|i| w[0][i] + (w[1][i] - w[0][i]) * (s / l));
                return Some((p, d));
            }
            s -= l;
        }
        None
    }
}

impl GuideTarget {
    /// The first point of the path (`path`: `path_local` as x, z) on the
    /// way from `here` to the waypoint at `goal` ([`GuideTarget::path_start`]);
    /// `None` when there is no walking way to draw: without a path, or at
    /// or beyond the end of one that stops short of the waypoint.
    pub(crate) fn path_ahead(
        &self,
        path: &[[f32; 2]],
        here: [f32; 2],
        goal: [f32; 2],
    ) -> Option<usize> {
        let end = *path.last()?;
        let from = self.path_start(path, here);
        let past = self.path_ends_short
            && self.stop.is_none()
            && from + 1 >= path.len()
            && (here[0] - end[0]) * (goal[0] - end[0]) + (here[1] - end[1]) * (goal[1] - end[1])
                >= 0.0;
        (!past).then_some(from)
    }

    /// The first point of the path (`path`: `path_local` as x, z) that
    /// still lies ahead of a player at `here` ([`path_from`]); round a
    /// waypoint just reached, one up to its point until the player has
    /// passed it ([`crate::navigate::corner_passed`]) and is no longer
    /// short of it ([`crate::navigate::corner_short_of`]), then one after
    /// it: the way does not cut the corner, nor go back to it.
    pub(crate) fn path_start(&self, path: &[[f32; 2]], here: [f32; 2]) -> usize {
        use crate::navigate::{corner_passed, corner_short_of};
        match self.path_corner.filter(|c| *c + 1 < path.len()) {
            Some(c)
                if !(self.corner_passed || corner_passed(path, c, here))
                    || corner_short_of(path, c, here) =>
            {
                path_from(&path[..=c], here)
            }
            Some(c) => c + 1 + path_from(&path[c + 1..], here),
            None => path_from(path, here),
        }
    }
}

/// Off the path by more than this, the way left along it says nothing.
pub const WALK_OFF_M: f32 = 40.0;
/// How far above or below the path's floor a player is still on it once
/// they were (a hop, the steed's jump; metres).
pub(crate) const STILL_ON_M: std::ops::RangeInclusive<f32> = -4.0..=8.0;

/// The way left on foot along `path` for a player at `here`: to the
/// nearest place on it, and from there to its end (metres on the map).
/// With the path's `heights` and the player's `h`, a metre of height
/// counts as three in "nearest": a path that leaves a cave and comes back
/// over it is taken where it runs in the cave, beside the player, not on
/// the land over their head.
pub fn walk_left(
    path: &[MapPoint],
    heights: &[f32],
    here: [f32; 2],
    h: Option<f32>,
) -> Option<f32> {
    let h = h.filter(|_| heights.len() == path.len());
    let mut best: Option<(f32, f32)> = None;
    let mut rest = 0.0;
    // From the end backwards: `rest` is the way after the segment. Of
    // two places as near, the earlier one on the path counts.
    for k in (1..path.len()).rev() {
        let (a, b) = ([path[k - 1].x, path[k - 1].y], [path[k].x, path[k].y]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 {
            (((here[0] - a[0]) * dx + (here[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let q = [a[0] + t * dx, a[1] + t * dy];
        let off = dist(q, here);
        let up = h.map_or(0.0, |h| {
            3.0 * (heights[k - 1] + t * (heights[k] - heights[k - 1]) - h).abs()
        });
        if off <= WALK_OFF_M && best.is_none_or(|(d, _)| off + up <= d) {
            best = Some((off + up, off + dist(q, b) + rest));
        }
        rest += l2.sqrt();
    }
    best.map(|(_, m)| m)
}

/// The first point of `path` (x, z) that still lies ahead of a player at
/// `here`: the nearest one, or the one after it when the nearest lies
/// behind. `path.len()` for an empty path.
pub(crate) fn path_from(path: &[[f32; 2]], here: [f32; 2]) -> usize {
    let Some(nearest) =
        (0..path.len()).min_by(|&i, &j| dist(path[i], here).total_cmp(&dist(path[j], here)))
    else {
        return 0;
    };
    if nearest + 1 < path.len()
        && dist(here, path[nearest + 1]) < dist(path[nearest], path[nearest + 1])
    {
        nearest + 1
    } else {
        nearest
    }
}

/// The guide's shapes for this frame: the player at `player` (frame
/// position), the target and its path from [`target`]. Empty when the guide
/// is off or the waypoint is not on the player's map.
pub fn shapes(target: &GuideTarget, player: [f32; 3], settings: &GuideSettings) -> Vec<Shape> {
    let mut out = Vec::new();
    let Some(t) = target
        .local
        .filter(|_| settings.enabled && target.on_player_map)
    else {
        return out;
    };
    let [r, g, b] = settings.rgb();
    let rgba = |a: f32| [r, g, b, a.clamp(0.0, 1.0)];
    let y = player[1] + ABOVE_FEET;
    let here = [player[0], player[2]];
    let goal = [t[0], t[2]];
    let to_goal = dist(here, goal);

    let end = settings.ahead(TRAIL_END);
    let Some((walks, _, _)) = crate::grace::stretches(target, player, end) else {
        return out;
    };
    for (i, stretch) in walks.enumerate() {
        let offset = stretch.offset;
        let walk = Walk {
            points: stretch.points,
        };
        let length = walk.len();

        if i == 0 && settings.arrow && to_goal > NEAR_WAYPOINT && length > NEAR_WAYPOINT {
            for ahead in CHEVRON_AHEAD {
                let at = ahead.min(length - NEAR_WAYPOINT).max(0.);
                let Some((p, d)) = walk.at(at) else {
                    continue;
                };
                let side = [-d[1], d[0]];
                let Some((tip, _)) = walk.at(at + CHEVRON_LENGTH) else {
                    continue;
                };
                if flat(p, tip) + 0.001 < CHEVRON_LENGTH {
                    continue;
                }
                let corner = |sign: f32| {
                    [
                        p[0] + side[0] * CHEVRON_HALF_WIDTH * sign,
                        y,
                        p[2] + side[1] * CHEVRON_HALF_WIDTH * sign,
                    ]
                };
                out.push(Shape::Triangle {
                    a: [tip[0], y, tip[2]],
                    b: corner(1.0),
                    c: corner(-1.0),
                    rgba: rgba(0.9),
                });
            }
        }

        if settings.trail {
            let mut s = (TRAIL_START.min(end - TRAIL_SEGMENT) - offset).max(0.);
            while offset + s + TRAIL_SEGMENT <= end && s + TRAIL_SEGMENT < length - NEAR_WAYPOINT {
                if let (Some((a, _)), Some((b, _))) = (walk.at(s), walk.at(s + TRAIL_SEGMENT)) {
                    // Omit any dash that would shortcut a bend.
                    if flat(a, b) + 0.001 < TRAIL_SEGMENT {
                        s += TRAIL_STEP;
                        continue;
                    }
                    let near = ((offset + s - TRAIL_START) / (TRAIL_FADE_IN - TRAIL_START))
                        .clamp(0.25, 1.0);
                    let far = ((end - offset - s) / TRAIL_FADE_OUT).clamp(0.0, 1.0);
                    out.push(Shape::Line {
                        from: [a[0], a[1] + ABOVE_FEET, a[2]],
                        to: [b[0], b[1] + ABOVE_FEET, b[2]],
                        half_width: TRAIL_HALF_WIDTH,
                        rgba: rgba(near.min(far).max(0.15)),
                    });
                }
                s += TRAIL_STEP;
            }
        }
    }
    out
}

/// What the drawn guide shows in this frame under the settings' style:
/// all of [`shapes`] where the drawn guide is part of it (or stands in,
/// without the grace light: `grace_available` false). All styles keep
/// the small action symbol at the end of the walk.
pub fn drawn(
    target: &GuideTarget,
    player: [f32; 3],
    settings: &GuideSettings,
    grace_available: bool,
) -> Vec<Shape> {
    let (draw, grace) = settings.style.shows(grace_available);
    let mut out = if draw {
        shapes(target, player, settings)
    } else {
        Vec::new()
    };
    let grace_end = match settings.shape {
        GraceShape::Flow => crate::line::AHEAD,
        GraceShape::Line => crate::line::AHEAD,
        GraceShape::Rays => crate::grace::END,
    };
    let range =
        settings.ahead(if grace { grace_end } else { 0. }.max(if draw { TRAIL_END } else { 0. }));
    // A boarding walk may consist of a single node, with no length for
    // mist. Mark the floor with a ring of gold dashes in every style.
    // Aboard, move that marker to the start of the exit walk. Never
    // draw a walk through the air between the two.
    if settings.enabled
        && target.on_player_map
        && target.hand_lift.is_some()
        && let Some(&p) = if target.lift_exit {
            target.path_local.first()
        } else {
            target.path_local.last()
        }
        && flat(p, player).hypot(p[1] - player[1]) <= range
    {
        let rim = |i: f32| {
            let (s, c) = (i * std::f32::consts::FRAC_PI_4).sin_cos();
            [p[0] + 0.85 * c, p[1] + 0.18, p[2] + 0.85 * s]
        };
        for i in 0..8 {
            out.push(Shape::Capsule {
                bottom: rim(i as f32),
                top: rim(i as f32 + 0.6),
                radius: 0.055,
                rgba: [0.98, 0.65, 0.14, 0.95],
            });
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::coords::{LegacyConv, map_px};
    use crate::store::Waypoint;
    use crate::tracker::{RawSample, Tracker};

    #[test]
    fn only_a_visible_occupied_boss_slot_pauses_the_guide() {
        let empty = (false, false);
        let visible = (true, true);
        let hidden = (false, true);
        let cleared = (true, false);
        for (slots, paused) in [
            ([empty, empty, empty], false),
            ([visible, empty, empty], true),
            ([visible, visible, empty], true),
            ([hidden, visible, empty], true),
            ([hidden, cleared, visible], true),
            ([hidden, cleared, empty], false),
        ] {
            assert_eq!(boss_bar_visible(slots), paused);
        }
    }

    fn grace(id: u32, map: MapName, x: f32, y: f32, discovered: bool) -> Grace {
        Grace {
            id,
            map,
            x,
            y,
            name: Some(format!("Grace {id}")),
            h: None,
            text_id: id as i32,
            discovered,
        }
    }

    fn next(map: MapName, x: f32, y: f32) -> NextWaypoint {
        NextWaypoint {
            route: "r".into(),
            index: 2,
            total: 5,
            waypoint: Waypoint {
                id: 7,
                name: "Gate".into(),
                x,
                y,
                map,
                h: None,
                dungeon: None,
                grace: None,
                note: String::new(),
                items: Vec::new(),
                death: false,
                travel: None,
                needs: String::new(),
            },
            onward: Vec::new(),
            before: None,
        }
    }

    /// The player standing at `local` in `frame`, as the tracker reports it.
    fn player(m: &WorldMapper, frame: BlockId, local: [f32; 3]) -> Position {
        let mut t = Tracker::new();
        t.update(
            &RawSample {
                unix_ms: 1,
                player_ptr: 1,
                block: frame.0,
                previous_block: -1,
                havok: local,
                chunk: [0.0; 3],
                debug_blocks: [-1, -1],
                game: None,
            },
            m,
        )
    }

    #[test]
    fn the_way_left_is_taken_in_the_cave_under_the_path_not_on_the_land_over_it() {
        let pt = |x: f32, y: f32| MapPoint {
            name: MapName::Overworld,
            x,
            y,
            live: true,
        };
        // Out of a cave to the west (60 m, climbing from 60 to 100), then
        // back east on the land over it (112 m).
        let path = [pt(3700.0, 7248.0), pt(3640.0, 7248.0), pt(3752.0, 7248.0)];
        let heights = [60.0, 100.0, 100.0];
        // In the cave at its end: the whole way, by the heights.
        let here = [3700.0, 7248.0];
        let left = walk_left(&path, &heights, here, Some(60.0)).unwrap();
        assert!((left - 172.0).abs() < 0.01, "{left}");
        // 20 m further on in the cave; on the land over the same spot.
        let left = walk_left(&path, &heights, [3680.0, 7249.0], Some(73.0)).unwrap();
        assert!((left - 153.0).abs() < 0.01, "{left}");
        let left = walk_left(&path, &heights, [3680.0, 7249.0], Some(100.0)).unwrap();
        assert!((left - 73.0).abs() < 0.01, "{left}");
        // Without heights: the earlier place of two as near.
        assert!((walk_left(&path, &[], here, None).unwrap() - 172.0).abs() < 0.01);
        // Far off the path, or no path: nothing.
        assert_eq!(
            walk_left(&path, &heights, [3700.0, 7300.0], Some(60.0)),
            None
        );
        assert_eq!(walk_left(&path[..1], &[], here, None), None);
    }

    #[test]
    fn the_cursor_respects_the_corner_and_the_floor_at_a_crossing() {
        let mut t = on_map_target(
            [20., 12., 0.],
            vec![
                [0., 2., -10.],
                [0., 2., 10.],
                [-20., 12., 0.],
                [20., 12., 0.],
            ],
        );
        t.path_heights = true;
        let start = |t: &GuideTarget, y| crate::grace::way_points(t, [0., y, 0.]).unwrap().0;
        assert_eq!(start(&t, 2.)[1], t.path_local[1]);
        assert_eq!(start(&t, 12.)[1], t.path_local[3]);
        t.path_corner = Some(1);
        t.corner_passed = true;
        assert_eq!(start(&t, 12.)[1], t.path_local[3]);
        // Before the corner a coincident return leg cannot win.
        t.corner_passed = false;
        t.path_local.iter_mut().for_each(|p| p[1] = 2.);
        assert_eq!(start(&t, 2.)[1], t.path_local[1]);
    }

    #[test]
    fn a_drop_once_passed_stays_passed_in_a_hop_and_on_uneven_ground() {
        // Along a roof, 5.5 m down, and on to the next corner.
        let path = [
            [0., 0., 34.],
            [8., 0., 34.],
            [12., 0., 28.5],
            [30., 0., 28.5],
        ];
        let at = |p, was| Run::split_from(1, &path, &[], Some(p), None, None, was).points;
        // Above, and in the air of the drop: the way still leads there.
        assert_eq!(at([6., 0., 34.], 0), 0..2);
        assert_eq!(at([10., 0., 32.], 0), 0..2);
        // Landed: the stretch below. Not passed yet on a wrong height.
        assert_eq!(at([14., 0., 28.5], 0), 2..4);
        assert_eq!(at([20., 0., 29.7], 0), 0..2);
        // A hop, a hollow, a hop right at the foot: still below.
        for p in [[20., 0., 29.7], [20., 0., 27.4], [12.5, 0., 29.9]] {
            assert_eq!(at(p, 2), 2..4, "{p:?}");
        }
        // Back up there, or fallen to another floor: not any more.
        assert_eq!(at([6., 0., 34.], 2), 0..2);
        assert_eq!(at([20., 0., 18.], 2), 0..2);
    }

    #[test]
    fn the_light_goes_on_above_a_ladder_on_the_right_floor() {
        let path = [[0., 0., 10.], [0., 40., 10.], [0., 40., 25.], [0., 0., 25.]];
        let note = WayNote {
            kind: NoteKind::Ladder,
            at: path[1],
            down_m: -15.,
            hp_pct: 0,
            text: None,
        };
        let local = |p: Point| [p[0], p[2], p[1]];
        let plan = crate::pull::Plan {
            points: path.iter().map(|p| p.map(f64::from)).collect(),
            nodes: vec![None; 4],
            locked: vec![true; 3],
        };
        let pieces = plan.as_found();
        let drawing = Arc::new(Drawing { plan, pieces });
        let mapper = WorldMapper::new(vec![]);
        let guide = |here| {
            let mut t = on_map_target(local(path[3]), path.map(local).to_vec());
            t.path_heights = true;
            t.onward.push((2, [0., 25., -20.]));
            t.onward_legs.push(OnwardLeg {
                points: vec![[0., 25., -20.]],
                heights: true,
                whole: true,
            });
            let run = Run::split(
                11,
                &path,
                std::slice::from_ref(&note),
                Some(here),
                None,
                Some(drawing.clone()),
            );
            run.apply_drawing(&mut t, &mapper).unwrap();
            // The same places in this test's own frame.
            for (landing, (range, _)) in t.landings.iter_mut().zip(&run.following) {
                landing.points = path[range.clone()].iter().copied().map(local).collect();
            }
            run.apply(&mut t);
            t
        };
        let settings = GuideSettings::default();
        let player = local(path[0]);
        let t = guide(path[0]);
        assert_eq!((t.run, t.stop), ((11, 0), Some(Cue::Up)));
        assert_eq!(
            t.path_local,
            path[..2].iter().copied().map(local).collect::<Vec<_>>()
        );
        assert!(t.onward.is_empty());
        let line = crate::line::line(&t, player, &settings, &crate::line::Look::CLEAR).unwrap();
        assert!((line.curve.len() - 40.).abs() < 0.001);
        let rays = crate::grace::lights(&t, player, &settings, &crate::grace::Look::CLEAR);
        assert!(!rays.is_empty());
        // It leads on along the floor at the top, never up the ladder, and
        // no sign stands at its foot.
        let far = crate::line::Look {
            ahead: 200.,
            ..crate::line::Look::CLEAR
        };
        let line = crate::line::line(&t, player, &settings, &far).unwrap();
        let flow = line.flow(&crate::flow::Look::CLEAR, 0.);
        assert!(flow.iter().any(|r| r.at[1] == 10.) && flow.iter().any(|r| r.at[1] == 25.));
        assert!(flow.iter().all(|r| r.at[1] == 10. || r.at[1] == 25.));
        assert!(drawn(&t, player, &settings, true).is_empty());
        assert!(drawn(&t, local(path[1]), &settings, true).is_empty());
        assert_eq!(guide([0., 40., 23.]).stop, Some(Cue::Up));
        let after = guide(path[2]);
        assert_eq!((after.run, after.stop), ((11, 2), None));
        let (way, _) = crate::grace::way_points(&after, local(path[2])).unwrap();
        assert!(way.iter().all(|p| p[1] == 25.));
        assert_eq!(way.last(), Some(&local(path[3])));
    }

    #[test]
    fn vertical_only_unverified_and_noted_breaks_are_not_walks() {
        let path = [[0., 0., 25.], [0., 0., 10.]];
        for (kind, cue) in [
            (NoteKind::Drop, Cue::Down),
            (NoteKind::Jump, Cue::Break),
            (NoteKind::Lift, Cue::Down),
            (NoteKind::Ladder, Cue::Down),
        ] {
            let note = WayNote {
                kind,
                at: path[0],
                down_m: 15.,
                hp_pct: 0,
                text: None,
            };
            let run = Run::split(
                1,
                &path,
                std::slice::from_ref(&note),
                Some(path[0]),
                None,
                None,
            );
            assert_eq!((run.points, run.stop), (0..1, Some(cue)));
        }
        let run = Run::split(1, &path, &[], Some(path[0]), None, None);
        assert_eq!((run.points, run.stop), (0..1, Some(Cue::Break)));
        let run = Run::split(1, &path, &[], Some(path[1]), None, None);
        assert_eq!((run.points, run.stop), (1..2, None));
    }

    #[test]
    fn only_checked_ground_can_join_a_steep_step() {
        let path = [[0., 0., 10.], [2., 0., 6.], [6., 0., 6.]];
        let here = Some(path[0]);
        let run = |step| {
            let plan = crate::pull::Plan {
                points: path.iter().map(|p| p.map(f64::from)).collect(),
                nodes: vec![None; 3],
                locked: vec![true, true],
            };
            let mut pieces = vec![plan.original(0, "pin"), plan.original(1, "pin")];
            pieces[0].step = Some(step);
            Arc::new(Drawing { plan, pieces })
        };
        let split = |line, player| Run::split(1, &path, &[], player, None, line);
        let pending = split(None, here);
        assert_eq!((pending.points, pending.stop), (0..1, Some(Cue::Break)));
        let stair = run(Step::Walk(vec![[1., 0., 8.]]));
        let walking = split(Some(stair.clone()), here);
        assert_eq!(walking.stop, None);
        assert_eq!(
            stair.ground_run(walking.points).unwrap(),
            [path[0], [1., 0., 8.], path[1], path[2]]
        );
        let lip = [0.5, 0., 10.];
        let landed = [1., 0., 6.];
        let drop = run(Step::Edge {
            approach: vec![lip],
            landing: vec![landed],
            kind: Edge::Down,
        });
        let before = split(Some(drop.clone()), here);
        assert_eq!(before.stop, Some(Cue::Down));
        assert_eq!(drop.ground_run(before.points).unwrap(), [path[0], lip]);
        assert!(drop.ground_run(0..3).is_none());
        let after = split(Some(drop.clone()), Some(landed));
        assert_eq!(after.stop, None);
        assert_eq!(
            drop.ground_run(after.points).unwrap(),
            [landed, path[1], path[2]]
        );
        assert_eq!(
            step_cue([0., 0., 25.], path[1], None, None),
            Some(Cue::Stop)
        );
    }

    #[test]
    fn landing_is_a_separate_walk_even_at_the_lip() {
        let path = [[0., 0., 12.], [8., 0., 12.], [12., 0., 5.], [82., 0., 5.]];
        let plan = crate::pull::Plan {
            points: path.iter().map(|p| p.map(f64::from)).collect(),
            nodes: vec![None; 4],
            locked: vec![true; 3],
        };
        let mapper = WorldMapper::new(vec![]);
        let mut pieces: Vec<_> = (0..3).map(|i| plan.original(i, "pin")).collect();
        pieces[1].step = Some(Step::Edge {
            approach: vec![[8.5, 0., 12.]],
            landing: vec![[11.5, 0., 5.]],
            kind: Edge::Unknown,
        });
        let drawing = Arc::new(Drawing { plan, pieces });
        let settings = GuideSettings::default();
        for hp in [None, Some(0), Some(35)] {
            let notes = hp.map(|hp_pct| WayNote {
                kind: NoteKind::Drop,
                at: path[1],
                down_m: 7.,
                hp_pct,
                text: None,
            });
            let run = Run::split(
                7,
                &path,
                notes.as_slice(),
                Some(path[1]),
                None,
                Some(drawing.clone()),
            );
            let mut t = on_map_target([0.; 3], path.to_vec());
            t.path_heights = true;
            let points = run.apply_drawing(&mut t, &mapper).unwrap();
            run.apply(&mut t);
            t.path_local = points;
            let player = *t.path_local.last().unwrap();
            let start = t.landings[0].points[0];
            assert_eq!(flat(player, start), 3.);
            assert_eq!(
                t.stop,
                Some(match hp {
                    None => Cue::Break,
                    Some(0) => Cue::Down,
                    _ => Cue::Hurt,
                })
            );
            let look = crate::line::Look::CLEAR;
            let line = crate::line::line(&t, player, &settings, &look).unwrap();
            let spots = line.spots(&look);
            assert!(!spots.is_empty() && spots.iter().all(|p| p.at[1] == 5. && p.s <= look.ahead));
            let flow = crate::flow::Look::CLEAR;
            let runners = line.flow(&flow, 0.);
            assert!(
                !runners.is_empty() && runners.iter().all(|r| r.at[1] == 5. && r.s <= flow.ahead)
            );
            let rays = crate::grace::lights(&t, player, &settings, &crate::grace::Look::CLEAR);
            assert!(!rays.is_empty() && rays.iter().all(|r| r.at[1] == 5.));
            let short = crate::line::Look { ahead: 5., ..look };
            assert!(crate::line::line(&t, player, &settings, &short).is_none());
            let from = t.path_local[0];
            let line = crate::line::line(&t, from, &settings, &look).unwrap();
            let mut upper = std::collections::HashSet::new();
            for frame in 0..60 {
                for r in line.flow(&flow, frame as f64 / 30.) {
                    if r.at[1] == 12. {
                        upper.insert(r.key);
                    } else {
                        assert_eq!(r.at[1], 5.);
                        assert!(!upper.contains(&r.key));
                    }
                }
            }
            assert!(!upper.is_empty());
        }
    }

    #[test]
    fn previews_go_on_past_actions_and_avoid_stacked_floors() {
        let path = [
            [0., 0., 16.],
            [4., 0., 10.],
            [8., 0., 4.],
            [16., 0., 4.],
            [17., 0., 1.],
            [23., 0., 1.],
        ];
        for kind in [
            NoteKind::Ladder,
            NoteKind::Lift,
            NoteKind::Jump,
            NoteKind::Drop,
        ] {
            let note = WayNote {
                kind,
                at: path[3],
                down_m: 3.,
                hp_pct: 100,
                text: None,
            };
            let run = Run::split(
                1,
                &path,
                std::slice::from_ref(&note),
                Some(path[0]),
                None,
                None,
            );
            assert_eq!(run.following.len(), 3);
            assert_eq!(run.following[1].0, 2..4);
            assert_eq!(run.following[2].0, 4..6);
            let blocked = Run::split(
                1,
                &path,
                &[WayNote {
                    at: path[0],
                    ..note
                }],
                Some(path[0]),
                None,
                None,
            );
            assert_eq!(blocked.following.len(), 3);
        }
        let player = [0., 0., 0.];
        for y in [-8., 8.] {
            let mut t = on_map_target([20., y, 0.], vec![player]);
            t.stop = Some(Cue::Break);
            t.path_heights = true;
            t.landings.push(Landing {
                points: vec![[0., y, 0.], [1., y, 0.]],
                stop: None,
            });
            let look = crate::line::Look::CLEAR;
            assert!(crate::line::line(&t, player, &GuideSettings::default(), &look).is_none());
            t.landings[0].points = vec![[0., y, 0.], [12., y, 0.], [-12., y, 0.]];
            let line = crate::line::line(&t, player, &GuideSettings::default(), &look).unwrap();
            let spots = line.spots(&look);
            // It starts beside the player, and goes on where the way comes
            // back over or under them: a floor lies between.
            assert!(spots[0].at[0] >= 2.);
            assert!(spots.iter().any(|p| p.at[0] < -2.));
        }
    }

    /// The calculated network's points lie in no navmesh tile, so nothing
    /// judges the ledge: the light went out there (Deeproot Depths, 26 Dec).
    #[test]
    fn the_light_goes_on_below_an_edge_nothing_has_judged() {
        let path: [Point; 9] = [
            [4589.25, 3529.25, 500.04],
            [4590.75, 3529.25, 500.4],
            [4592.75, 3531.25, 500.06],
            [4594.25, 3532.25, 499.34],
            [4595.25, 3532.25, 494.97],
            [4594.75, 3533.25, 494.47],
            [4593.75, 3538.25, 492.07],
            [4587.75, 3539.75, 491.91],
            [4583.25, 3545.25, 490.89],
        ];
        let note = WayNote {
            kind: NoteKind::Through,
            at: path[3],
            down_m: 4.37,
            hp_pct: 0,
            text: Some("Walk slowly over the edge here.".into()),
        };
        let plan = crate::pull::Plan {
            points: path.iter().map(|p| p.map(f64::from)).collect(),
            nodes: vec![None; 9],
            locked: vec![true; 8],
        };
        let pieces = plan.as_found();
        let drawing = Arc::new(Drawing { plan, pieces });
        let mapper = WorldMapper::new(vec![]);
        let run = Run::split(
            23,
            &path,
            std::slice::from_ref(&note),
            Some([4587.04, 3530.06, 500.19]),
            None,
            Some(drawing),
        );
        assert_eq!(run.following.first().map(|f| f.0.clone()), Some(4..9));
        let mut t = on_map_target([0.; 3], vec![[0.; 3]; 9]);
        t.path_heights = true;
        let points = run.apply_drawing(&mut t, &mapper).unwrap();
        run.apply(&mut t);
        t.path_local = points;
        let player = t.path_local[0];
        let look = crate::flow::Look::CLEAR;
        let line = crate::line::line(
            &t,
            player,
            &GuideSettings::default(),
            &crate::line::Look {
                ahead: look.ahead,
                ..crate::line::Look::CLEAR
            },
        )
        .unwrap();
        let below = (0..60)
            .flat_map(|i| line.flow(&look, f64::from(i) / 10.))
            .filter(|r| r.at[1] < 495.)
            .count();
        assert!(below > 60, "{below}");
    }

    #[test]
    fn the_light_goes_on_behind_every_jump() {
        let path = [
            [0., 0., 20.],
            [8., 0., 20.],
            [24., 0., 22.5],
            [32., 0., 22.5],
        ];
        for (text, cue) in [
            (None, Cue::Break),
            (Some("Jump onto the stairs.".to_string()), Cue::Break),
            (
                Some(format!("Jump. {}", crate::fall::MISS_KILLS)),
                Cue::Hurt,
            ),
        ] {
            let note = WayNote {
                kind: NoteKind::Jump,
                at: path[1],
                down_m: -2.5,
                hp_pct: 0,
                text,
            };
            let run = Run::split(1, &path, &[note], Some(path[0]), None, None);
            assert_eq!((run.points, run.stop), (0..2, Some(cue)));
            // Never across the gap itself.
            let on = run.following.first().map(|f| f.0.clone());
            assert_eq!(on, Some(2..4));
            assert!(run.following.len() <= 1);
        }
    }

    #[test]
    fn a_hurting_drop_ends_the_walk_at_the_lip_without_a_sign() {
        let path = [[0., 0., 22.], [0., 8., 22.], [0., 10., 5.]];
        let note = WayNote {
            kind: NoteKind::Drop,
            at: path[1],
            down_m: 17.,
            hp_pct: 35,
            text: None,
        };
        let run = Run::split(
            1,
            &path,
            std::slice::from_ref(&note),
            Some(path[0]),
            None,
            None,
        );
        assert_eq!(run.stop, Some(Cue::Hurt));
        let player = [0., 22., 0.];
        let mut t = on_map_target([0., 5., 10.], path.map(|[x, y, z]| [x, z, y]).to_vec());
        t.path_heights = true;
        run.apply(&mut t);
        assert_eq!(t.path_local.last(), Some(&[0., 22., 8.]));
        for style in [GuideStyle::Drawn, GuideStyle::Grace, GuideStyle::Both] {
            let settings = GuideSettings {
                style,
                ..Default::default()
            };
            // The banner and the page say what it costs; no sign stands there.
            assert!(
                drawn(&t, player, &settings, true)
                    .iter()
                    .all(|s| !matches!(s, Shape::Capsule { .. }))
            );
        }
    }

    #[test]
    fn no_sign_stands_at_the_end_of_the_light() {
        let settings = GuideSettings::default();
        let mut t = on_map_target([0., 0., 20.], vec![[0.; 3], [0., 0., 20.]]);
        t.path_heights = true;
        t.closed = Some("Closed".into());
        for cue in [Cue::Stop, Cue::Control, Cue::Hurt, Cue::Up, Cue::Down] {
            t.stop = Some(cue);
            t.control_local = Some([0., 0., 20.]);
            assert!(drawn(&t, [0.; 3], &settings, true).is_empty());
            // And the light leads right up to it.
            let l = crate::line::line(&t, [0.; 3], &settings, &crate::line::Look::CLEAR).unwrap();
            assert_eq!(l.curve.len(), 20.);
        }
    }

    #[test]
    fn ahead_range_round_trips_and_bounds_every_style() {
        let (old, problems) = GuideSettings::parse("[guide]\nenabled = true");
        assert!(problems.is_empty());
        assert_eq!(old.ahead(40.), 40.);
        assert_eq!(old.ahead(80.), 80.);
        let mut json = serde_json::to_value(&old).unwrap();
        json.as_object_mut().unwrap().remove("path_ahead_m");
        assert_eq!(serde_json::from_value::<GuideSettings>(json).unwrap(), old);
        let t = on_map_target([0., 0., 200.], vec![]);
        for m in [5, 10, 20, 30, 40, 60, 80] {
            let s = GuideSettings {
                path_ahead_m: m,
                ..old.clone()
            };
            assert_eq!(GuideSettings::parse(&s.write_into("")), (s.clone(), vec![]));
            let max = m as f32;
            let line_look = s.line_look(crate::line::Look::SUBTLE);
            let l = crate::line::line(&t, [0.; 3], &s, &line_look).unwrap();
            let spots = l.spots(&line_look);
            assert!(!spots.is_empty() && spots.iter().all(|r| r.s <= max));
            let flow = s.flow_look(crate::flow::Look::SUBTLE);
            let runners = l.runners(&flow, 0.);
            assert!(!runners.is_empty() && runners.iter().all(|r| r.s <= max));
            let rays = crate::grace::lights(&t, [0.; 3], &s, &crate::grace::Look::SUBTLE);
            assert!(
                rays.iter().any(|r| r.ahead >= r.spawn_from) && rays.iter().all(|r| r.ahead <= max)
            );
            let mut dashes = 0;
            for shape in shapes(&t, [0.; 3], &s) {
                if let Shape::Line { to, .. } = shape {
                    dashes += 1;
                    assert!(to[2] <= max);
                }
            }
            assert!(dashes > 0);
        }
        let (bad, errors) = GuideSettings::parse("[guide]\npath_ahead_m = 200");
        assert_eq!(bad, old);
        assert_eq!(errors.len(), 1);
    }

    /// The ground ribbon (a preview no release showed) is gone: a
    /// `config.toml` of 0.5.7 and before that still holds its two lines
    /// loads without a word, keeps every other setting, and is saved with
    /// those lines and the rest as they were.
    #[test]
    fn a_config_with_the_old_ribbon_settings_still_loads_and_keeps_the_rest() {
        let text = "[lan]\nenabled = true\n\n[guide]\nenabled = true\nground_ribbon = true\nribbon_opacity = 50\ncolor = \"#00ffaa\"\npath_ahead_m = 80\nstyle = \"both\"\nbrightness = \"clear\"\nheight_m = 0.5\nshape = \"rays\"\ntrail = false\narrow = false\n";
        let (s, problems) = GuideSettings::parse(text);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(s.color, "#00ffaa");
        assert_eq!(s.path_ahead_m, 80);
        assert_eq!(s.style, GuideStyle::Both);
        assert_eq!(s.brightness, GraceBrightness::Clear);
        assert_eq!(s.height_m, 0.5);
        assert_eq!(s.shape, GraceShape::Rays);
        assert!(s.enabled && !s.trail && !s.arrow);
        // The old values, even ones the preview never accepted, are no problem.
        let (odd, problems) = GuideSettings::parse(
            "[guide]\nground_ribbon = yes\nribbon_opacity = 0\ntrail = false\n",
        );
        assert!(problems.is_empty(), "{problems:?}");
        assert!(!odd.trail);
        // Saved again, the file keeps its other sections and the old lines,
        // and reads back as the same settings.
        let saved = s.write_into(text);
        assert!(saved.contains("[lan]\nenabled = true\n"));
        assert!(saved.contains("ground_ribbon = true") && saved.contains("ribbon_opacity = 50"));
        let (again, problems) = GuideSettings::parse(&saved);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(again, s);
        // A page left open from 0.5.7 still sends the two fields.
        let mut json = serde_json::to_value(&s).unwrap();
        json["ground_ribbon"] = true.into();
        json["ribbon_opacity"] = 75.into();
        let sent: GuideSettings = serde_json::from_value(json).unwrap();
        assert_eq!(sent, s);
    }

    #[test]
    fn settings_read_and_write_config_toml() {
        let (s, problems) = GuideSettings::parse("");
        assert_eq!(s, GuideSettings::default());
        assert!(problems.is_empty());
        let text = "[lan]\nenabled = true\n\n[guide]\nenabled = false\ncolor = \"#00FFaa\" # mint\nfast_travel_m = 900\npillar = maybe\nfast_travel_m = 5\n";
        let (s, problems) = GuideSettings::parse(text);
        assert!(!s.enabled && s.arrow);
        assert_eq!(s.color, "#00ffaa");
        assert_eq!(s.fast_travel_m, 900.0);
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("line 9") && problems[0].contains("fast_travel_m"));
        let changed = GuideSettings {
            trail: false,
            style: GuideStyle::Grace,
            ..s.clone()
        };
        let out = changed.write_into(text);
        assert!(
            out.starts_with("[lan]\nenabled = true\n\n[guide]\n"),
            "{out}"
        );
        assert!(out.contains("style = \"grace\"\n"), "{out}");
        assert!(out.contains("pillar = maybe")); // Leave obsolete keys alone.
        assert_eq!(GuideSettings::parse(&out), (changed, vec![]));
        assert_eq!(
            GuideSettings::default().rgb(),
            [1.0, 200.0 / 255.0, 80.0 / 255.0]
        );
    }

    #[test]
    fn the_style_replaces_the_old_mist_trail_setting() {
        let style = |text: &str| GuideSettings::parse(text).0.style;
        // A config of 0.3.0: the hidden switch on reads as both, off (or
        // absent) as the default, the grace light (since 0.4.1); a style
        // written by the page stays.
        let old = "[guide]\nenabled = true\ntrail = false\nmist_trail = true\n";
        assert_eq!(style(old), GuideStyle::Both);
        assert_eq!(style("[guide]\nmist_trail = false\n"), GuideStyle::Grace);
        assert_eq!(style("[guide]\npillar = true\n"), GuideStyle::Grace);
        assert_eq!(style("[guide]\nstyle = \"drawn\"\n"), GuideStyle::Drawn);
        assert_eq!(GuideSettings::default().style, GuideStyle::Grace);
        // A style, once written, wins over a left-over switch, in any order.
        for text in [
            "[guide]\nstyle = \"grace\"\nmist_trail = true\n",
            "[guide]\nmist_trail = true\nstyle = \"grace\"\n",
        ] {
            assert_eq!(style(text), GuideStyle::Grace);
        }
        assert_eq!(style("[guide]\nstyle = \"both\"\n"), GuideStyle::Both);
        // A bad style keeps the default and is reported.
        let (s, problems) = GuideSettings::parse("[guide]\nstyle = \"fancy\"\nmist_trail = true\n");
        assert_eq!(s.style, GuideStyle::Both, "the old switch still counts");
        assert!(problems[0].contains("style") && problems[0].contains("line 2"));
        // Saving writes the style and takes the old switch out; the rest
        // of the file stays.
        let (s, _) = GuideSettings::parse(old);
        let out = s.write_into(&format!("# mine\n{old}\n[lan]\nenabled = false\n"));
        assert!(!out.contains("mist_trail"), "{out}");
        assert!(out.contains("style = \"both\"\n") && out.starts_with("# mine\n[guide]\n"));
        assert!(out.ends_with("[lan]\nenabled = false\n"), "{out}");
        assert_eq!(GuideSettings::parse(&out).0, s);
        // The page's JSON: the style by name; settings without one (an
        // older page still open) are the default, the grace light.
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["style"], "both");
        let mut without = json.clone();
        without.as_object_mut().unwrap().remove("style");
        let back: GuideSettings = serde_json::from_value(without).unwrap();
        assert_eq!(back.style, GuideStyle::Grace);
    }

    #[test]
    fn height_defaults_without_changing_older_guide_settings() {
        let old = "[lan]\nenabled = true\n[guide]\nstyle = \"both\"\nshape = \"rays\"\nbrightness = \"subtle\"\npath_ahead_m = 10\narrow = false\ncolor = \"#111abc\"\n";
        let (mut settings, problems) = GuideSettings::parse(old);
        assert!(problems.is_empty());
        assert_eq!(settings.height_m, 1.2);
        assert_eq!(settings.shape, GraceShape::Rays);
        assert_eq!(settings.style, GuideStyle::Both);
        assert_eq!(settings.brightness, GraceBrightness::Subtle);
        assert!(!settings.arrow);
        assert_eq!(settings.path_ahead_m, 10);
        assert_eq!(settings.color, "#111abc");
        let mut json = serde_json::to_value(&settings).unwrap();
        json.as_object_mut().unwrap().remove("height_m");
        assert_eq!(
            serde_json::from_value::<GuideSettings>(json).unwrap(),
            settings
        );
        for m in [0.2, 0.5, 0.8, 1.2] {
            settings.height_m = m;
            let written = settings.write_into(old);
            assert!(written.starts_with("[lan]\nenabled = true\n"));
            assert!(written.contains(&format!("height_m = {m}\n")));
            assert_eq!(GuideSettings::parse(&written), (settings.clone(), vec![]));
            assert_eq!(settings.line_look(Default::default()).up, m as f32);
            assert_eq!(settings.flow_look(Default::default()).up, m as f32);
            assert_eq!(settings.ray_look(crate::grace::Look::CLEAR).up, m as f32);
        }
        let (bad, errors) = GuideSettings::parse(&format!("{old}height_m = 1.1\n"));
        assert_eq!(bad, settings);
        assert_eq!(errors.len(), 1);
    }

    #[test]
    fn the_grace_lights_brightness_is_saved_and_old_configs_read_as_by_day() {
        // A config of 0.3.1 has no brightness: brighter by day.
        let old = "[guide]\nenabled = true\nstyle = \"grace\"\n";
        let (s, problems) = GuideSettings::parse(old);
        assert_eq!(s.brightness, GraceBrightness::Day);
        assert!(problems.is_empty() && s.style == GuideStyle::Grace);
        assert_eq!(GuideSettings::default().brightness, GraceBrightness::Day);
        for (text, want) in [
            ("subtle", GraceBrightness::Subtle),
            ("clear", GraceBrightness::Clear),
            ("day", GraceBrightness::Day),
        ] {
            let config = format!("[guide]\nbrightness = \"{text}\"\n");
            assert_eq!(GuideSettings::parse(&config).0.brightness, want);
            assert_eq!(want.as_str(), text);
        }
        // A bad one keeps the default and is reported.
        let (s, problems) = GuideSettings::parse("[guide]\nbrightness = \"blinding\"\n");
        assert_eq!(s.brightness, GraceBrightness::Day);
        assert!(problems[0].contains("brightness") && problems[0].contains("line 2"));
        // Saving writes it into the old file; the rest stays.
        let mut s = GuideSettings::parse(old).0;
        s.brightness = GraceBrightness::Subtle;
        let out = s.write_into(&format!("{old}\n[lan]\nenabled = false\n"));
        assert!(out.contains("brightness = \"subtle\"\n"), "{out}");
        assert!(out.contains("style = \"grace\"\n") && out.ends_with("[lan]\nenabled = false\n"));
        assert_eq!(GuideSettings::parse(&out).0, s);
        // The page's JSON: by name; a page from before the choice sends
        // none, which is the default.
        let json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["brightness"], "subtle");
        let mut without = json.clone();
        without.as_object_mut().unwrap().remove("brightness");
        let back: GuideSettings = serde_json::from_value(without).unwrap();
        assert_eq!(back.brightness, GraceBrightness::Day);
    }

    #[test]
    fn the_grace_lights_shape_is_saved_and_a_config_without_one_reads_as_the_flow() {
        let (s, problems) = GuideSettings::parse("[guide]\nstyle = \"grace\"\n");
        assert!(problems.is_empty());
        assert_eq!(s.shape, GraceShape::Flow);
        assert_eq!(GuideSettings::default().shape, GraceShape::Flow);
        // A choice made before the flow was there is kept.
        let (s, _) = GuideSettings::parse("[guide]\nshape = \"line\"\n");
        assert_eq!(s.shape, GraceShape::Line);
        let (s, _) = GuideSettings::parse("[guide]\nshape = \"rays\"\n");
        assert_eq!(s.shape, GraceShape::Rays);
        let (s, _) = GuideSettings::parse("[guide]\nshape = \"flow\"\n");
        assert_eq!(s.shape, GraceShape::Flow);
        assert!(s.write_into("").contains("shape = \"flow\"\n"));
        let (s, problems) = GuideSettings::parse("[guide]\nshape = \"dots\"\n");
        assert_eq!(s.shape, GraceShape::Flow);
        assert!(problems[0].contains("shape") && problems[0].contains("line 2"));
        let s = GuideSettings {
            shape: GraceShape::Rays,
            ..GuideSettings::default()
        };
        let out = s.write_into("");
        assert!(out.contains("shape = \"rays\"\n"), "{out}");
        assert_eq!(GuideSettings::parse(&out).0, s);
        // The page's JSON: without the shape (an older page) it is the flow.
        let mut json = serde_json::to_value(&s).unwrap();
        assert_eq!(json["shape"], "rays");
        json.as_object_mut().unwrap().remove("shape");
        let back: GuideSettings = serde_json::from_value(json).unwrap();
        assert_eq!(back.shape, GraceShape::Flow);
    }

    #[test]
    fn the_brightness_follows_the_games_clock_only_when_asked() {
        use crate::grace::{DAWN, DUSK, TWILIGHT};
        for hour in [0.0, 3.0, 6.0, 12.0, 19.0, 23.9] {
            assert_eq!(GraceBrightness::Subtle.level(Some(hour)), 0.0);
            assert_eq!(GraceBrightness::Clear.level(Some(hour)), 1.0);
        }
        let day = |h: f32| GraceBrightness::Day.level(Some(h));
        assert_eq!(day(12.0), 1.0);
        assert_eq!(day(DAWN + TWILIGHT), 1.0);
        assert_eq!(day(DUSK), 1.0);
        assert_eq!(day(0.0), 0.0);
        assert_eq!(day(23.0), 0.0);
        assert_eq!(day(DAWN), 0.0);
        assert_eq!(day(DUSK + TWILIGHT), 0.0);
        // Through dawn and dusk it changes little by little.
        assert!((day(DAWN + TWILIGHT / 2.0) - 0.5).abs() < 1e-3);
        assert!((day(DUSK + TWILIGHT / 4.0) - 0.75).abs() < 1e-3);
        let mut last = 0.0;
        for i in 0..=100 {
            let l = day(DAWN - 0.5 + i as f32 * (TWILIGHT + 1.0) / 100.0);
            assert!(l >= last && l - last < 0.03, "{i}: {last} -> {l}");
            last = l;
        }
        // A clock that cannot be read: as by day.
        assert_eq!(GraceBrightness::Day.level(None), 1.0);
        assert_eq!(GraceBrightness::Day.level(Some(f32::NAN)), 1.0);
        assert_eq!(GraceBrightness::Subtle.level(None), 0.0);
    }

    #[test]
    fn what_a_style_shows() {
        assert_eq!(GuideStyle::Drawn.shows(true), (true, false));
        assert_eq!(GuideStyle::Grace.shows(true), (false, true));
        assert_eq!(GuideStyle::Both.shows(true), (true, true));
        // Without the grace light the drawn guide stands in.
        for style in [GuideStyle::Drawn, GuideStyle::Grace, GuideStyle::Both] {
            assert_eq!(style.shows(false), (true, false));
        }
    }

    #[test]
    fn settings_are_checked() {
        let ok = GuideSettings::default();
        assert!(ok.check().is_ok());
        for bad in [
            GuideSettings {
                color: "red".into(),
                ..ok.clone()
            },
            GuideSettings {
                color: "#12345g".into(),
                ..ok.clone()
            },
            GuideSettings {
                fast_travel_m: 50.0,
                ..ok.clone()
            },
            GuideSettings {
                fast_travel_m: f32::NAN,
                ..ok.clone()
            },
        ] {
            assert!(bad.check().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn settings_saved_in_the_data_folder() {
        let dir = std::env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("codex-guide-tests");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(GuideSettings::load(&dir).0, GuideSettings::default());
        std::fs::write(dir.join("config.toml"), "[lan]\nenabled = true\n").unwrap();
        let s = GuideSettings {
            arrow: false,
            ..Default::default()
        };
        s.save(&dir).unwrap();
        assert_eq!(GuideSettings::load(&dir), (s, vec![]));
        let text = std::fs::read_to_string(dir.join("config.toml")).unwrap();
        assert!(
            text.starts_with("[lan]\nenabled = true\n\n[guide]\n"),
            "{text}"
        );
    }

    #[test]
    fn bearing_is_clockwise_from_north() {
        let a = [100.0, 100.0];
        assert_eq!(bearing(a, [100.0, 0.0]), 0.0);
        assert_eq!(bearing(a, [200.0, 100.0]), 90.0);
        assert_eq!(bearing(a, [100.0, 200.0]), 180.0);
        assert_eq!(bearing(a, [0.0, 100.0]), 270.0);
    }

    #[test]
    fn the_nearest_discovered_grace_when_it_is_much_closer() {
        let ow = MapName::Overworld;
        let graces = vec![
            grace(1, ow, 1000.0, 1000.0, true),
            grace(2, ow, 2100.0, 2000.0, true),
            // Closer, but not discovered, or on another map.
            grace(3, ow, 2010.0, 2000.0, false),
            grace(4, MapName::Dlc, 2000.0, 2000.0, true),
        ];
        let to = [2000.0, 2000.0];
        let ft = fast_travel(&graces, ow, to, Some([0.0, 0.0]), 600.0).unwrap();
        assert_eq!((ft.grace, ft.distance_m), (2, 100.0));
        assert_eq!(ft.name.as_deref(), Some("Grace 2"));
        // Near enough to walk: no suggestion.
        assert_eq!(
            fast_travel(&graces, ow, to, Some([1600.0, 2000.0]), 600.0),
            None
        );
        // Far, but the grace is not much closer than the player.
        assert_eq!(
            fast_travel(&graces, ow, to, Some([2000.0, 2150.0]), 100.0),
            None
        );
        // The far setting counts.
        assert!(fast_travel(&graces, ow, to, Some([1200.0, 2000.0]), 600.0).is_some());
        assert_eq!(
            fast_travel(&graces, ow, to, Some([1200.0, 2000.0]), 900.0),
            None
        );
        // From another map (or a dungeon): the nearest discovered grace.
        let ft = fast_travel(&graces, MapName::Dlc, to, None, 600.0).unwrap();
        assert_eq!(ft.grace, 4);
        // None discovered on the map: nothing.
        assert_eq!(
            fast_travel(&graces, MapName::Underground, to, None, 600.0),
            None
        );
    }

    #[test]
    fn the_way_on_foot_stays_lit_beside_a_travel() {
        let ow = MapName::Overworld;
        let graces = vec![grace(2, ow, 2100.0, 2000.0, true)];
        let to = [2000.0, 2000.0];
        let travel = crate::store::Travel {
            grace: 2,
            foot_m: 140.0,
            unlocks: vec![],
            after: 0,
        };
        // Far away: travel waits. Warped (a few metres off the grace, even
        // a little farther from the waypoint than it): over, the walk on
        // is led. Walked up to it: over too.
        let at = |p| {
            planned_travel(
                &graces,
                &travel,
                ow,
                to,
                Some((ow, p)),
                TravelWalk::default(),
            )
        };
        assert!(at([1000.0, 2000.0]).is_some());
        assert_eq!(at([2104.0, 2003.0]), None);
        assert_eq!(at([2100.0 + TRAVEL_ARRIVED_M - 1.0, 2000.0]), None);
        assert!(at([2100.0 + TRAVEL_ARRIVED_M + 5.0, 2000.0]).is_some());

        let ft = at([1000.0, 2000.0]);
        let mut t = on_map_target([0., 0., 80.], vec![[0., 0., 0.], [0., 0., 80.]]);
        let both = GuideSettings {
            style: GuideStyle::Both,
            ..GuideSettings::default()
        };
        let normal = drawn(&t, [0., 0., 0.], &both, true);
        let mist =
            |t: &GuideTarget| crate::line::line(t, [0.; 3], &both, &crate::line::Look::CLEAR);
        assert!(mist(&t).is_some());
        assert!(normal.len() > 1, "the way on foot: {normal:?}");
        t.fast_travel = ft.clone();
        assert!(t.travel_waits());
        assert!(mist(&t).is_some());
        assert_eq!(drawn(&t, [0.; 3], &both, true), normal);
        let off = GuideSettings {
            enabled: false,
            ..both.clone()
        };
        assert!(drawn(&t, [0., 0., 0.], &off, true).is_empty());
        t.fast_travel = ft.map(|f| FastTravel { foot_m: None, ..f });
        assert!(t.travel_waits());
        assert!(mist(&t).is_some());
        t.travel_blocked = true;
        assert!(!t.travel_waits());
        assert!(mist(&t).is_some());
        assert_eq!(drawn(&t, [0., 0., 0.], &both, true), normal);
    }

    #[test]
    fn a_short_straight_line_is_no_short_walk() {
        // Finding 27 (stage 72): the Stonesword Key in Raya Lucaria, its
        // grace's walk on 102 m. The player 67 m straight from it but
        // 105 m under it, a 416 m walk through a connection.
        let ow = MapName::Overworld;
        let to = [1948.9, 4941.7];
        let graces = vec![grace(140001, ow, 1950.0, 5040.0, true)];
        let travel = crate::store::Travel {
            grace: 140001,
            foot_m: 102.0,
            unlocks: vec![],
            after: 0,
        };
        let player = [1882.6, 4937.8];
        let at = |p, walk| planned_travel(&graces, &travel, ow, to, Some((ow, p)), walk);
        let known = |m: f32| TravelWalk {
            walk_m: Some(m),
            rise_m: Some(-105.0),
            waited: None,
            told: None,
            shut_in: false,
        };
        // The long walk keeps the travel; no way on foot keeps it too.
        assert!(at(player, known(416.0)).is_some());
        assert!(at(player, known(f32::INFINITY)).is_some());
        // A walk not longer than the grace's ends it, however far.
        assert_eq!(at(player, known(102.0)), None);
        assert_eq!(at([1500.0, 4000.0], known(90.0)), None);
        // At the grace it ends, whatever the walk.
        assert_eq!(at([1960.0, 5050.0], known(416.0)), None);
        // Not searched yet: the height counts with the straight line
        // (hypot(67, 105) = 125 m, past the grace's 98 m).
        assert!(
            at(
                player,
                TravelWalk {
                    walk_m: None,
                    ..known(0.0)
                }
            )
            .is_some()
        );
        // On the same floor that near: the walk on is led.
        let level = TravelWalk {
            walk_m: None,
            rise_m: Some(0.0),
            waited: None,
            told: None,
            shut_in: false,
        };
        assert_eq!(at(player, level), None);
        // Searched again after a travel cue: no flicker, the cue holds,
        // and so does the way on foot, until the walk is known.
        for waited in [true, false] {
            let held = TravelWalk {
                waited: Some(waited),
                ..level
            };
            assert_eq!(at(player, held).is_some(), waited);
            let held = TravelWalk {
                waited: Some(waited),
                ..known(0.0)
            };
            assert_eq!(
                at(
                    [1000.0, 3000.0],
                    TravelWalk {
                        walk_m: None,
                        ..held
                    }
                )
                .is_some(),
                waited
            );
        }
        // A known walk decides over what held before.
        let short = TravelWalk {
            waited: Some(true),
            ..known(60.0)
        };
        assert_eq!(at(player, short), None);
    }

    #[test]
    fn the_routes_travel_and_the_suggestion_meet_by_the_walk() {
        // Stage 72: the route's own travel (finding 27) and the suggestion
        // (finding 32) both decided by the walk. Its grace 1 is 300 m in a
        // line from the waypoint but 900 m on foot; grace 2 is the nearest
        // in a line, grace 3 the nearest on foot (350 m).
        let ow = MapName::Overworld;
        let graces = vec![
            grace(1, ow, 2000.0, 2300.0, true),
            grace(2, ow, 2000.0, 2100.0, true),
            grace(3, ow, 2400.0, 2000.0, true),
        ];
        let mut n = next(ow, 2000.0, 2000.0);
        n.waypoint.travel = Some(crate::store::Travel {
            grace: 1,
            foot_m: 900.0,
            unlocks: vec![],
            after: 0,
        });
        let mut p = Position::with_status(Status::Tracking, 5);
        p.map = Some(MapPoint {
            name: ow,
            x: 2000.0,
            y: 1000.0,
            live: true,
        });
        let settings = GuideSettings::default();
        let by_walk = |player: f32| TravelDistances {
            player: Some(player),
            best: Some(crate::order::GraceWalk {
                grace: 3,
                m: 350.0,
                risk_m: 0.0,
            }),
            ..TravelDistances::default()
        };
        let walked = |m: f32| TravelWalk {
            walk_m: Some(m),
            rise_m: None,
            waited: None,
            told: None,
            shut_in: false,
        };
        let asked = std::cell::Cell::new(false);
        let travel = |walk: TravelWalk, player: f32| {
            asked.set(false);
            travel_for(&n, &p, &graces, &settings, walk, |_| {
                asked.set(true);
                by_walk(player)
            })
        };
        // A walk longer than the grace's: the route's travel, and no
        // suggestion is even searched.
        let planned = travel(walked(2000.0), 2000.0).unwrap();
        assert_eq!((planned.grace, planned.foot_m), (1, Some(900.0)));
        assert!(!asked.get());
        // Not longer: the route's travel ends, and the suggestion by the
        // walk takes grace 3, not grace 2 nearest in a line.
        let suggested = travel(walked(800.0), 800.0).unwrap();
        assert!(asked.get());
        assert_eq!(
            (suggested.grace, suggested.foot_m, suggested.distance_m),
            (3, None, 350.0)
        );
        // Hardly shorter (100 m for the travel and 350 m): neither travels.
        assert_eq!(travel(walked(450.0), 450.0), None);
        assert_eq!(travel(walked(460.0), 460.0).map(|f| f.grace), Some(3));
        // Searched again: the route's travel holds while it waited, and
        // the suggestion's held walk decides once it did not.
        let held = |waited| TravelWalk {
            walk_m: None,
            rise_m: None,
            waited: Some(waited),
            told: None,
            shut_in: false,
        };
        assert_eq!(travel(held(true), 800.0).map(|f| f.grace), Some(1));
        assert_eq!(travel(held(false), 800.0).map(|f| f.grace), Some(3));
        // Both pause the walk in the game (finding 31), each with its own
        // banner.
        for (ft, says) in [
            (planned, "Travel to Grace 1, then 900 m on foot"),
            (suggested, "Travel to Grace 3, then 350 m on foot"),
        ] {
            let t = target_with_travel(&n, &p, None, Some(ft), None, &[]);
            assert!(t.travel_waits());
            let told = notice::line(&t).unwrap();
            assert!(told.starts_with(says), "{told}");
        }
    }

    /// Words beside the way (ground that hurts, a step nobody proved) leave
    /// the light as it is; a fall by script and a descent end their run.
    #[test]
    fn a_marker_a_little_over_its_floor_is_no_ledge() {
        let up = |x: f32, h: f32| unsupported([0., 0., 351.19], [x, 0., 351.19 + h]);
        assert!(!up(0., 0.09) && !up(0., -0.4), "the last bit of a way");
        assert!(up(0., 0.6) && up(0.04, -3.), "straight down is one");
        assert!(!up(4., 4.) && up(4., 5.), "a slope and a cliff");
    }

    #[test]
    fn words_beside_the_way_break_no_line_and_falls_do() {
        use NoteKind::*;
        let points = [[0., 0., 0.], [30., 0., 0.], [34., 0., 1.], [60., 0., 1.]];
        let note = |at, kind| WayNote {
            at,
            down_m: 0.,
            kind,
            hp_pct: 0,
            text: Some(format!("Mind the step. {}", crate::fall::MISS_KILLS)),
        };
        let plain = Run::split(1, &points, &[], Some(points[0]), None, None);
        for kind in [Hurts, Unproved] {
            let n = [note(points[1], kind)];
            let run = Run::split(1, &points, &n, Some(points[0]), None, None);
            assert_eq!((&run.points, &run.stop), (&plain.points, &plain.stop));
        }
        let (head, below) = ([1., 2., -221.], [1., 5., -728.]);
        let fall = [WayNote {
            down_m: 507.,
            ..note(head, Scripted)
        }];
        let way = [head, below, [5., 5., -728.]];
        let run = Run::split(0, &way, &fall, Some(head), None, None);
        assert_eq!((run.following.len(), run.stop), (1, Some(Cue::Down)));
        let descent = [note(head, Descent)];
        let run = Run::split(0, &[head], &descent, Some(head), None, None);
        assert_eq!(run.stop, Some(Cue::Hurt));
        for kind in [Drop, Jump, Scripted, Descent, Ladder, Lift, Unproved, Hurts] {
            let page = serde_json::to_string(&note(head, kind)).unwrap();
            assert!(!page.contains("deadly"), "{page}");
        }
    }

    /// Grace 3, 350 m on foot from the waypoint, for a player `walk` from it.
    fn suggested(walk: TravelDistances, far_m: f32, told: Option<Told>) -> Option<FastTravel> {
        let ow = MapName::Overworld;
        let graces = [grace(3, ow, 2300.0, 2000.0, true)];
        let from = Some((ow, [2000.0, 1700.0]));
        walk.suggest(&graces, ow, [2000.0, 2000.0], from, far_m, told)
    }

    fn walks(player: f32, m: f32) -> TravelDistances {
        TravelDistances {
            player: Some(player),
            best: Some(crate::order::GraceWalk {
                grace: 3,
                m,
                risk_m: 0.0,
            }),
            ..TravelDistances::default()
        }
    }

    #[test]
    fn a_grace_is_suggested_whenever_it_shortens_the_way() {
        // The rule of Best order: 100 m for the travel and the walk on.
        assert!(suggested(walks(449.0, 350.0), 0.0, None).is_none());
        let f = suggested(walks(451.0, 350.0), 0.0, None).unwrap();
        assert_eq!((f.grace, f.distance_m, f.pauses), (3, 350.0, false));
        // The player's own least walk holds as well.
        assert!(suggested(walks(800.0, 350.0), 800.0, None).is_none());
        assert!(suggested(walks(801.0, 350.0), 800.0, None).is_some());
        // Not by a riskier way than the walk's own.
        let mut risky = walks(451.0, 350.0);
        risky.best.as_mut().unwrap().risk_m = 200.0;
        assert!(suggested(risky, 0.0, None).is_none());
        risky.risk_m = 200.0;
        assert!(suggested(risky, 0.0, None).is_some());
        // Beside the grace in a line, but on another floor: the walks say
        // so. Without them the player counts as at the grace.
        let beside = |walk: TravelDistances| {
            let graces = [grace(3, MapName::Overworld, 2300.0, 2000.0, true)];
            let at = Some((MapName::Overworld, [2290.0, 2000.0]));
            walk.suggest(&graces, MapName::Overworld, [2000.0, 2000.0], at, 0.0, None)
        };
        assert!(beside(walks(500.0, 350.0)).is_some());
        assert!(beside(walks(355.0, 350.0)).is_none());
        let unknown = TravelDistances {
            player: None,
            no_way: true,
            ..walks(0.0, 350.0)
        };
        assert!(beside(unknown).is_none());
        // No way on foot is known: the grace that has one.
        let no_way = TravelDistances {
            player: None,
            no_way: true,
            ..walks(0.0, 350.0)
        };
        assert!(suggested(no_way, 0.0, None).is_some_and(|f| !f.pauses));
        // A map without ways: a line may cross a wall, so only for a big
        // saving (300 m in a line here).
        let line = |player| TravelDistances {
            best: None,
            ..walks(player, 0.0)
        };
        assert!(suggested(line(590.0), 0.0, None).is_none());
        assert!(suggested(line(650.0), 0.0, None).is_some());
        // With ways and none from any grace: no guess.
        let none = TravelDistances {
            no_grace: true,
            ..line(650.0)
        };
        assert!(suggested(none, 0.0, None).is_none());
    }

    #[test]
    fn a_suggestion_near_the_break_even_does_not_flicker() {
        let mut told = None;
        let mut shown = Vec::new();
        // The walk as the player stands and it is searched again, then as
        // they walk towards the stop.
        for walk in [
            448., 452., 447., 455., 430., 452., 409., 451., 445., 449., 455.,
        ] {
            let f = suggested(walks(walk, 350.0), 0.0, told);
            told = f.as_ref().map(|f| Told {
                grace: f.grace,
                planned: false,
                paused: f.pauses,
            });
            shown.push(f.is_some());
        }
        let expect = [
            false, true, true, true, true, true, false, true, true, true, true,
        ];
        assert_eq!(shown, expect);
        // The light: lit until the walk is well past 600 m, out from 600 m.
        let lit = |walk, paused| {
            let told = Some(Told {
                grace: 3,
                planned: false,
                paused,
            });
            !suggested(walks(walk, 200.0), 0.0, told).unwrap().pauses
        };
        assert!(lit(620.0, false) && lit(640.0, false) && !lit(641.0, false));
        assert!(!lit(601.0, true) && lit(600.0, true));
        // A walk from the grace over half as long never puts it out.
        assert!(!suggested(walks(1000.0, 501.0), 0.0, None).unwrap().pauses);
        assert!(suggested(walks(1000.0, 500.0), 0.0, None).unwrap().pauses);
    }

    #[test]
    fn the_old_default_distance_counts_as_untouched() {
        let far = |text: &str| {
            let (s, problems) = GuideSettings::parse(text);
            assert!(problems.is_empty(), "{problems:?}");
            s.fast_travel_m
        };
        // 0.5.6 and 0.5.7 wrote 600 into every file.
        assert_eq!(far(""), 0.0);
        assert_eq!(far("[guide]\nfast_travel_m = 600\n"), 0.0);
        assert_eq!(far("[guide]\nfast_travel_m = 900\n"), 900.0);
        // Picked after the update: a key of its own, whatever the order.
        assert_eq!(
            far("[guide]\nfast_travel_from_m = 600\nfast_travel_m = 900\n"),
            600.0
        );
        let old = "[guide]\nfast_travel_m = 900 # mine\narrow = false\n[lan]\nenabled = true\n";
        for m in [0.0, 600.0, 900.0] {
            let mut s = GuideSettings::parse(old).0;
            s.fast_travel_m = m;
            assert!(s.check().is_ok());
            let text = s.write_into(old);
            assert_eq!(far(&text), m, "{text}");
            assert!(!text.contains("fast_travel_m") && text.contains("[lan]\nenabled = true"));
        }
    }

    #[test]
    fn the_travel_weighs_the_way_over_all_maps() {
        // A stop below, its nearest grace above beside the lift down.
        let (ow, below) = (MapName::Overworld, MapName::Underground);
        let graces = [
            grace(1, below, 2010.0, 2000.0, true),
            grace(2, ow, 2100.0, 2000.0, true),
        ];
        let to = [2000.0, 2000.0];
        let offer = |best_shut, best: f32, here_cost, here| {
            let d = TravelDistances {
                best: Some(crate::order::GraceWalk {
                    grace: 2,
                    m: 150.0,
                    risk_m: best - 150.0,
                }),
                best_shut,
                here_cost: Some(here_cost),
                ..Default::default()
            };
            let f = d.suggest(&graces, below, to, Some(here), 0.0, None);
            f.map(|f| (f.grace, f.map, f.distance_m))
        };
        let away = (below, [2060.0, 2000.0]);
        let shown = Some((2, ow, 150.0));
        // Near in a line, far on foot, or no way from here at all.
        assert_eq!(offer(false, 150.0, 1700.0, away), shown);
        assert_eq!(offer(false, 150.0, f32::INFINITY, away), shown);
        // Walking on is as good.
        assert_eq!(offer(false, 150.0, 200.0, away), None);
        // The same shut door on both ways changes nothing, one on the
        // player's own way alone does.
        assert_eq!(offer(true, 5150.0, 5200.0, away), None);
        assert_eq!(offer(false, 150.0, 5010.0, away), shown);
        assert_eq!(offer(true, 5150.0, 400.0, away), None);
    }

    #[test]
    fn the_routes_own_travel_names_only_a_discovered_grace() {
        let ow = MapName::Overworld;
        let graces = vec![
            grace(2, ow, 2100.0, 2000.0, true),
            grace(3, ow, 2010.0, 2000.0, false),
        ];
        let to = [2000.0, 2000.0];
        let t = |grace| crate::store::Travel {
            grace,
            foot_m: 140.0,
            unlocks: vec![],
            after: 0,
        };
        // Planned, even when the suggestion by distance would not be made.
        let ft = planned_travel(
            &graces,
            &t(2),
            ow,
            to,
            Some((ow, [1600.0, 2000.0])),
            TravelWalk::default(),
        )
        .unwrap();
        assert_eq!(
            (ft.grace, ft.foot_m, ft.name.as_deref()),
            (2, Some(140.0), Some("Grace 2"))
        );
        // A grace not discovered is never named.
        let ft = planned_travel(&graces, &t(3), ow, to, None, TravelWalk::default()).unwrap();
        assert_eq!((ft.grace, ft.name), (3, None));
        // Already nearer than the grace, an unknown grace: none.
        assert_eq!(
            planned_travel(
                &graces,
                &t(2),
                ow,
                to,
                Some((ow, [2050.0, 2000.0])),
                TravelWalk::default()
            ),
            None
        );
        assert_eq!(
            planned_travel(&graces, &t(9), ow, to, None, TravelWalk::default()),
            None
        );
        // The waypoint on another map than the grace (the lift down beside
        // it): told from anywhere, over once the player stands at the grace.
        let below = MapName::Underground;
        let at = |here| planned_travel(&graces, &t(2), below, to, here, TravelWalk::default());
        for here in [
            None,
            Some((below, [1600.0, 2000.0])),
            Some((ow, [1600.0, 2000.0])),
        ] {
            let ft = at(here).unwrap();
            assert_eq!((ft.grace, ft.map, ft.distance_m), (2, ow, 140.0));
        }
        assert_eq!(at(Some((ow, [2101.0, 2000.0]))), None);
        // In the target: the planned one before the suggestion by distance.
        let m = WorldMapper::default();
        let p = player(&m, BlockId::from_parts(60, 42, 36, 0), [-46.5, 92.4, 81.7]);
        let at = p.map.unwrap();
        let (wx, wy) = (at.x + 400.0, at.y - 300.0);
        let graces = vec![
            grace(5, ow, wx + 50.0, wy, false),
            grace(6, ow, wx + 10.0, wy, true),
        ];
        let mut n = next(ow, wx, wy);
        n.waypoint.travel = Some(t(5));
        let target = target(
            &n,
            &p,
            Some(&m),
            &graces,
            &GuideSettings::default(),
            None,
            &[],
            TravelWalk::default(),
        );
        let ft = target.fast_travel.unwrap();
        assert_eq!((ft.grace, ft.foot_m, ft.name), (5, Some(140.0), None));
    }

    #[test]
    fn target_on_the_players_map_is_in_the_players_frame() {
        let m = WorldMapper::default();
        let frame = BlockId::from_parts(60, 42, 36, 0);
        let p = player(&m, frame, [-46.5, 92.4, 81.7]);
        let at = p.map.unwrap();
        // 300 m north and 400 m east of the player.
        let n = next(MapName::Overworld, at.x + 400.0, at.y - 300.0);
        let t = target(
            &n,
            &p,
            Some(&m),
            &[],
            &GuideSettings::default(),
            None,
            &[],
            TravelWalk::default(),
        );
        assert!(t.on_player_map);
        assert_eq!(t.frame, "m60_42_36_00");
        let l = t.local.unwrap();
        assert!((l[0] - (-46.5 + 400.0)).abs() < 0.01, "{l:?}");
        assert!((l[1] - 92.4).abs() < 0.01, "{l:?}");
        assert!((l[2] - (81.7 + 300.0)).abs() < 0.01, "{l:?}");
        assert!((t.distance_m.unwrap() - 500.0).abs() < 0.01);
        assert!((t.bearing_deg.unwrap() - 53.13).abs() < 0.01);
        assert_eq!((t.index, t.total, t.waypoint), (2, 5, 7));
        assert_eq!(t.fast_travel, None);
        assert!(t.path.is_none() && t.path_local.is_empty());
    }

    #[test]
    fn target_in_a_legacy_dungeon_frame() {
        // The player in the Stranded Graveyard's frame (m18), the waypoint
        // on the Church of Elleh's grace on the overworld map.
        let rows = vec![LegacyConv {
            src: (18, 0, 0),
            src_pos: [-1.0, -1.0, 2.0],
            dst: (60, 42, 36),
            dst_pos: [146.0, 15.0, -100.0],
        }];
        let m = WorldMapper::new(rows);
        let frame = BlockId::from_parts(18, 0, 0, 0);
        let p = player(&m, frame, [-205.27, 76.34, 191.75]);
        let grace = m
            .to_global(BlockId::from_parts(60, 42, 36, 0), [-40.7, 91.0, 79.3])
            .unwrap();
        let px = map_px(MapName::Overworld, &grace).unwrap();
        let t = target(
            &next(MapName::Overworld, px[0], px[1]),
            &p,
            Some(&m),
            &[],
            &GuideSettings::default(),
            None,
            &[],
            TravelWalk::default(),
        );
        let l = t.local.unwrap();
        // Back in the grace's frame, the local point is the grace.
        let g = m.to_global(frame, l).unwrap();
        assert!(
            (g.x - grace.x).abs() < 0.01 && (g.z - grace.z).abs() < 0.01,
            "{g:?}"
        );
        assert!((l[1] - 76.34).abs() < 0.01, "at the player's height: {l:?}");
        assert!(t.distance_m.unwrap() < 25.0);
    }

    /// In the Chapel of Anticipation, which the game's rows only lead to:
    /// the light goes along a way in there, and nowhere without one. A new
    /// character with a route on sees nothing new.
    #[test]
    fn in_a_place_apart_only_a_way_in_there_is_lit() {
        let row = |src, src_pos, dst, dst_pos| LegacyConv {
            src,
            src_pos,
            dst,
            dst_pos,
        };
        let m = WorldMapper::new(vec![
            row((10, 0, 0), [0.0; 3], (60, 34, 40), [-28.0, 80.0, 28.0]),
            row((10, 0, 0), [-514.0, 28.0, 200.0], (10, 1, 0), [0.0; 3]),
        ]);
        let start = RawSample {
            unix_ms: 1,
            player_ptr: 1,
            block: BlockId::from_parts(10, 1, 0, 0).0,
            previous_block: -1,
            havok: [-33.0, 39.0, -179.0],
            ..Default::default()
        };
        let p = Tracker::new().update(&start, &m);
        let at = p.walking().expect("placed");
        let h = p.global.unwrap().y;
        let to = |dx: f32, way: Option<Vec<MapPoint>>, heights: &[f32]| {
            target(
                &next(MapName::Overworld, at.x + dx, at.y),
                &p,
                Some(&m),
                &[],
                &GuideSettings::default(),
                way,
                heights,
                TravelWalk::default(),
            )
        };
        let t = to(900.0, None, &[]);
        assert!(!t.on_player_map && t.local.is_none() && t.fast_travel.is_none());
        assert!(t.path_local.is_empty());
        let pt = |dx: f32| MapPoint { x: at.x + dx, ..at };
        let t = to(20.0, Some(vec![pt(0.0), pt(20.0)]), &[h, h + 2.0]);
        assert!(t.on_player_map);
        assert_eq!(t.frame, "m10_01_00_00");
        // 20 m east and 2 m up, in the frame the player stands in.
        let end = t.path_local[1];
        let want = [-13.0, 41.0, -179.0];
        assert!((0..3).all(|i| (end[i] - want[i]).abs() < 0.01), "{end:?}");
    }

    #[test]
    fn nothing_to_draw_on_another_map_and_the_guide_goes_on_in_a_dungeon() {
        let m = WorldMapper::new(vec![LegacyConv {
            src: (31, 3, 0),
            src_pos: [0.0; 3],
            dst: (60, 42, 37),
            dst_pos: [0.0; 3],
        }]);
        let ow = player(&m, BlockId::from_parts(60, 42, 36, 0), [0.0, 90.0, 0.0]);
        let graces = vec![grace(9, MapName::Dlc, 4000.0, 6000.0, true)];
        let t = target(
            &next(MapName::Dlc, 4100.0, 6000.0),
            &ow,
            Some(&m),
            &graces,
            &GuideSettings::default(),
            None,
            &[],
            TravelWalk::default(),
        );
        assert!(!t.on_player_map && t.local.is_none() && t.distance_m.is_none());
        // On another map: the nearest discovered grace there.
        assert_eq!(t.fast_travel.as_ref().map(|f| f.grace), Some(9));

        // In a cave: the last point on the overworld map is kept for the
        // page, and the guide goes on from the true place inside (the
        // cave's frame is a place under the map of its grid).
        let mut t2 = Tracker::new();
        let sample = |block: BlockId, ptr| RawSample {
            unix_ms: 1,
            player_ptr: ptr,
            block: block.0,
            previous_block: -1,
            havok: [0.0, 90.0, 0.0],
            chunk: [0.0; 3],
            debug_blocks: [-1, -1],
            game: None,
        };
        t2.update(&sample(BlockId::from_parts(60, 42, 36, 0), 1), &m);
        let cave = t2.update(&sample(BlockId::from_parts(31, 3, 0, 0), 2), &m);
        assert!(cave.map.is_some_and(|p| !p.live));
        let at = cave.inside.expect("the true place inside");
        assert_eq!(cave.walking(), Some(at));
        // Without a walking path nothing is drawn in there (the way
        // would go straight through the rock); the distance stays.
        let t = target(
            &next(MapName::Overworld, at.x + 50.0, at.y),
            &cave,
            Some(&m),
            &[],
            &GuideSettings::default(),
            None,
            &[],
            TravelWalk::default(),
        );
        assert!(!t.on_player_map && t.local.is_none());
        assert!((t.distance_m.unwrap() - 50.0).abs() < 0.01);
        assert_eq!((t.inside.as_deref(), t.walk_m), (Some("m31_03"), None));
        // Along a path: in the cave's frame, at the path's heights.
        let pt = |dx: f32| MapPoint {
            name: MapName::Overworld,
            x: at.x + dx,
            y: at.y,
            live: true,
        };
        let t = target(
            &next(MapName::Overworld, at.x + 50.0, at.y),
            &cave,
            Some(&m),
            &[],
            &GuideSettings::default(),
            Some(vec![pt(0.0), pt(20.0), pt(50.0)]),
            &[90.0, 84.0, 80.0],
            TravelWalk::default(),
        );
        assert!(t.on_player_map && t.path_heights);
        assert_eq!(t.path_local.len(), 3);
        // The target says where the player is, and the way on foot from
        // there along the path.
        assert_eq!(t.inside.as_deref(), Some("m31_03"));
        assert_eq!(t.dungeon, None);
        assert!((t.walk_m.unwrap() - 50.0).abs() < 0.01);
        let end = t.path_local[2];
        assert!(
            (end[0] - 50.0).abs() < 0.01 && (end[1] - 80.0).abs() < 0.01,
            "{end:?}"
        );
        assert_eq!(t.frame, "m31_03_00_00");
        // 50 m east of the player, in the cave's frame.
        let l = t.local.unwrap();
        assert!(
            (l[0] - 50.0).abs() < 0.01 && l[2].abs() < 0.01 && (l[1] - 90.0).abs() < 0.01,
            "{l:?}"
        );
        assert!((t.distance_m.unwrap() - 50.0).abs() < 0.01);

        // A dungeon the game gives no conversion row for has no place:
        // the last point outside is all there is, and nothing is drawn.
        let none = WorldMapper::default();
        let mut t3 = Tracker::new();
        t3.update(&sample(BlockId::from_parts(60, 42, 36, 0), 1), &none);
        let lost = t3.update(&sample(BlockId::from_parts(31, 3, 0, 0), 2), &none);
        assert!(lost.inside.is_none() && lost.walking().is_none());
        let at = lost.map.unwrap();
        let t = target(
            &next(MapName::Overworld, at.x + 50.0, at.y),
            &lost,
            Some(&none),
            &[],
            &GuideSettings::default(),
            None,
            &[],
            TravelWalk::default(),
        );
        assert!(!t.on_player_map && t.local.is_none());
        assert!(
            (t.distance_m.unwrap() - 50.0).abs() < 0.01,
            "from the last point"
        );
    }

    #[test]
    fn the_legs_after_the_waypoint_are_laid_in_the_players_frame() {
        let m = WorldMapper::default();
        let p = player(&m, BlockId::from_parts(60, 42, 36, 0), [0.0, 50.0, 0.0]);
        let at = p.map.unwrap();
        let wp = |id: u32, dx: f32, dy: f32| Waypoint {
            id,
            name: String::new(),
            x: at.x + dx,
            y: at.y + dy,
            map: MapName::Overworld,
            h: None,
            dungeon: None,
            grace: None,
            note: String::new(),
            items: Vec::new(),
            death: false,
            travel: None,
            needs: String::new(),
        };
        let mut n = next(MapName::Overworld, at.x + 10.0, at.y);
        n.onward = vec![wp(8, 10.0, -30.0), wp(9, 40.0, -30.0)];
        let make = || {
            target(
                &n,
                &p,
                Some(&m),
                &[],
                &GuideSettings::default(),
                None,
                &[],
                TravelWalk::default(),
            )
        };
        let mut t = make();
        assert_eq!(t.onward.len(), 2);
        assert!(t.onward_legs.is_empty());
        // Two legs with the path's heights, the second cut short.
        let legs = vec![
            vec![
                [at.x + 10.0, at.y, 51.0],
                [at.x + 14.0, at.y - 15.0, 53.0],
                [at.x + 10.0, at.y - 30.0, 55.0],
            ],
            vec![
                [at.x + 10.0, at.y - 30.0, 55.0],
                [at.x + 25.0, at.y - 30.0, 55.5],
            ],
        ];
        lay_onward(&mut t, &p, Some(&m), &legs, true);
        assert_eq!(t.onward_legs.len(), 2);
        let first = &t.onward_legs[0];
        assert!(first.heights && first.whole);
        assert!(!t.onward_legs[1].whole);
        // The same frame as the waypoints: the first leg ends at the
        // first onward waypoint, at its own height.
        let end = first.points[2];
        let w = t.onward[0].1;
        assert!((end[0] - w[0]).abs() < 0.01 && (end[2] - w[2]).abs() < 0.01);
        assert!((end[1] - 55.0).abs() < 0.01 && (first.points[1][1] - 53.0).abs() < 0.01);
        // East is +x, north (up the map) is +z.
        assert!((first.points[1][0] - first.points[0][0] - 4.0).abs() < 0.01);
        assert!((first.points[1][2] - first.points[0][2] - 15.0).abs() < 0.01);
        // Zero is a real floor height.
        let flat = vec![vec![
            [at.x + 10.0, at.y, 0.0],
            [at.x + 10.0, at.y - 30.0, 5.0],
        ]];
        lay_onward(&mut t, &p, Some(&m), &flat, false);
        assert_eq!(t.onward_legs.len(), 1);
        assert!(t.onward_legs[0].heights && t.onward_legs[0].whole);
        assert_eq!(t.onward_legs[0].points[0][1], 0.);
        assert_eq!(t.onward_legs[0].points[1][1], 5.);
        let jump = vec![vec![[at.x, at.y, 50.], [at.x, at.y, 65.]]];
        lay_onward(&mut t, &p, Some(&m), &jump, false);
        assert!(!t.onward_legs[0].whole);
        assert_eq!(t.onward_legs[0].points.len(), 1);
        // More legs than waypoints after this one: only theirs.
        let mut one = make();
        one.onward.truncate(1);
        lay_onward(&mut one, &p, Some(&m), &legs, false);
        assert_eq!(one.onward_legs.len(), 1);
        // A waypoint on another map: nothing is laid.
        let mut far = target(
            &next(MapName::Underground, 100.0, 100.0),
            &p,
            Some(&m),
            &[],
            &GuideSettings::default(),
            None,
            &[],
            TravelWalk::default(),
        );
        lay_onward(&mut far, &p, Some(&m), &legs, false);
        assert!(far.onward_legs.is_empty());
    }

    #[test]
    fn a_path_is_converted_into_the_players_frame() {
        let m = WorldMapper::default();
        let p = player(&m, BlockId::from_parts(60, 42, 36, 0), [0.0, 50.0, 0.0]);
        let at = p.map.unwrap();
        let pt = |dx: f32, dy: f32| MapPoint {
            name: MapName::Overworld,
            x: at.x + dx,
            y: at.y + dy,
            live: true,
        };
        let path = vec![pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, -20.0)];
        let t = target(
            &next(MapName::Overworld, at.x + 10.0, at.y - 20.0),
            &p,
            Some(&m),
            &[],
            &GuideSettings::default(),
            Some(path.clone()),
            &[],
            TravelWalk::default(),
        );
        assert_eq!(t.path, Some(path.clone()));
        assert_eq!(t.path_local.len(), 3);
        assert!(!t.path_heights && (t.path_local[1][1] - 50.0).abs() < 0.01);
        // With the path's heights, each point stands at its own.
        let high = target(
            &next(MapName::Overworld, at.x + 10.0, at.y - 20.0),
            &p,
            Some(&m),
            &[],
            &GuideSettings::default(),
            Some(path.clone()),
            &[50.0, 52.5, 61.0],
            TravelWalk::default(),
        );
        assert!(high.path_heights);
        let ys: Vec<f32> = high.path_local.iter().map(|q| q[1]).collect();
        assert!(
            (ys[0] - 50.0).abs() < 0.01
                && (ys[1] - 52.5).abs() < 0.01
                && (ys[2] - 61.0).abs() < 0.01,
            "{ys:?}"
        );
        assert_eq!(high.path_local[2][0], t.path_local[2][0]);
        // Unknown heights (non-finite, or not one per point): the player's.
        for heights in [&[50.0, f32::NAN, 61.0][..], &[50.0][..]] {
            let t = target(
                &next(MapName::Overworld, at.x + 10.0, at.y - 20.0),
                &p,
                Some(&m),
                &[],
                &GuideSettings::default(),
                Some(path.clone()),
                heights,
                TravelWalk::default(),
            );
            assert!(!t.path_heights && (t.path_local[2][1] - 50.0).abs() < 0.01);
        }
        let last = t.path_local[2];
        assert!(
            (last[0] - 10.0).abs() < 0.01 && (last[2] - 20.0).abs() < 0.01,
            "{last:?}"
        );
        // Without the mapper (the game's conversions not read yet), no
        // frame position.
        let t = target(
            &next(MapName::Overworld, at.x + 10.0, at.y),
            &p,
            None,
            &[],
            &GuideSettings::default(),
            None,
            &[],
            TravelWalk::default(),
        );
        assert!(t.on_player_map && t.local.is_none());
    }

    /// A target on the player's map; an empty `path_local` stands for a
    /// walking path straight to it (for none at all, clear it).
    pub(crate) fn on_map_target(local: [f32; 3], mut path_local: Vec<[f32; 3]>) -> GuideTarget {
        if path_local.is_empty() {
            path_local.push(local);
        }
        GuideTarget {
            route: "r".into(),
            waypoint: 1,
            index: 0,
            total: 1,
            name: String::new(),
            map: MapName::Overworld,
            px: [0.0, 0.0],
            on_player_map: true,
            frame: "m60_42_36_00".into(),
            local: Some(local),
            distance_m: None,
            bearing_deg: None,
            walk_m: None,
            inside: None,
            dungeon: None,
            path: None,
            path_ends_short: false,
            no_way_in: false,
            run: (0, 0),
            stop: None,
            landings: Vec::new(),
            control_local: None,
            no_path: false,
            path_local,
            lift_exit: false,
            hand_lift: None,
            path_heights: false,
            onward: Vec::new(),
            onward_legs: Vec::new(),
            onward_rest: Vec::new(),
            path_corner: None,
            corner_passed: false,
            keys_from: None,
            fast_travel: None,
            travel_blocked: false,
            via_connection: false,
            entrance: None,
            closed: None,
            needs: None,
            gate: None,
            look: None,
            before: None,
        }
    }

    fn count(shapes: &[Shape]) -> (usize, usize, usize) {
        let mut n = (0, 0, 0);
        for s in shapes {
            match s {
                Shape::Capsule { .. } => n.0 += 1,
                Shape::Triangle { .. } => n.1 += 1,
                Shape::Line { .. } => n.2 += 1,
            }
        }
        n
    }

    #[test]
    fn dash_probes_the_path_floor_on_stairs() {
        let mut target = on_map_target([20., 20., 0.], vec![[0., 10., 0.], [20., 20., 0.]]);
        target.path_heights = true;
        let dash = shapes(&target, [0., 10., 0.], &GuideSettings::default())
            .into_iter()
            .find(|s| matches!(s, Shape::Line { .. }))
            .unwrap();
        let Shape::Line { from, to, .. } = dash else {
            unreachable!()
        };
        let mut probes = Vec::new();
        let grounded = ground_dash(from, to, true, |p| {
            probes.push(p);
            Some(p[1] + 0.125)
        });
        assert_eq!(probes, [[5., 12.5, 0.], [7., 13.5, 0.]]);
        assert_eq!(grounded, Some(([5., 12.875, 0.], [7., 13.875, 0.])));
    }

    #[test]
    fn dash_never_joins_different_floors_or_a_missing_hit() {
        let a = [13., 10. + ABOVE_FEET, 0.];
        let b = [15., 10. + ABOVE_FEET, 0.];
        for heights in [true, false] {
            for second in [None, Some(16.), Some(5.), Some(f32::NAN)] {
                let mut hits = [Some(10.), second].into_iter();
                assert_eq!(ground_dash(a, b, heights, |_| hits.next().unwrap()), None);
            }
        }
        assert_eq!(ground_dash(a, b, true, |_| Some(7.)), None);
        assert_eq!(
            ground_dash(a, b, true, |p| Some(if p[0] == 13. { 10. } else { 11.25 })),
            None
        );
        assert!(ground_dash(a, b, false, |_| Some(7.)).is_some());
    }

    #[test]
    fn chevrons_and_trail_toward_the_waypoint() {
        let all = GuideSettings::default();
        let player = [10.0, 50.0, 20.0];
        // 200 m east.
        let t = on_map_target([210.0, 50.0, 20.0], vec![]);
        let shapes = shapes(&t, player, &all);
        let (symbols, chevrons, lines) = count(&shapes);
        assert_eq!((symbols, chevrons), (0, 2));
        // 5, 9, ... 57 m ahead.
        assert_eq!(lines, 14);
        for s in &shapes {
            match *s {
                Shape::Capsule { .. } => panic!("unexpected symbol"),
                Shape::Triangle { a, b, c, .. } => {
                    // Points east, on the ground ahead, tip first.
                    assert!(a[0] > b[0] && b[0] == c[0] && (a[2] - 20.0).abs() < 1e-4);
                    assert!(b[0] > 12.0 && a[0] < 15.0);
                    assert!((b[1] - (50.0 + ABOVE_FEET)).abs() < 1e-4);
                }
                Shape::Line { from, to, .. } => {
                    assert!(to[0] > from[0] && (from[2] - 20.0).abs() < 1e-4);
                    assert!(from[0] >= 10.0 + TRAIL_START - 1e-3 && to[0] <= 10.0 + TRAIL_END);
                }
            }
        }
        // Fainter near the player and far away than in between.
        let alphas: Vec<f32> = shapes
            .iter()
            .filter_map(|s| match s {
                Shape::Line { rgba, .. } => Some(rgba[3]),
                _ => None,
            })
            .collect();
        assert!(
            alphas[0] < alphas[4] && alphas[13] < alphas[4],
            "{alphas:?}"
        );
        assert_eq!(alphas[4], 1.0);
    }

    #[test]
    fn no_shapes_without_a_walking_path_in_any_style() {
        let all = GuideSettings::default();
        let player = [10.0, 50.0, 20.0];
        let mut t = on_map_target([210.0, 50.0, 20.0], vec![]);
        t.path_local.clear();
        for style in [GuideStyle::Grace, GuideStyle::Drawn, GuideStyle::Both] {
            let settings = GuideSettings {
                style,
                ..Default::default()
            };
            for no_path in [false, true] {
                t.no_path = no_path;
                assert!(drawn(&t, player, &settings, true).is_empty());
                assert!(drawn(&t, player, &settings, false).is_empty());
            }
        }
        // No grace light, in any shape.
        assert!(crate::grace::way_points(&t, player).is_none());
        let look = crate::grace::Look::CLEAR;
        assert!(crate::grace::lights(&t, player, &all, &look).is_empty());
        assert!(crate::line::line(&t, player, &all, &crate::line::Look::CLEAR).is_none());
    }

    #[test]
    fn a_path_that_ends_short_leads_no_farther_than_it_goes() {
        let all = GuideSettings::default();
        let player = [0.0, 0.0, 0.0];
        // The walking path ends 30 m east, the waypoint is 100 m east.
        let mut t = on_map_target([100.0, 0.0, 0.0], vec![[0.0, 0.0, 0.0], [30.0, 0.0, 0.0]]);
        t.path_ends_short = true;
        let drawn = shapes(&t, player, &all);
        let (symbols, chevrons, lines) = count(&drawn);
        assert_eq!((symbols, chevrons), (0, 2));
        assert!(lines > 0);
        for s in &drawn {
            match *s {
                Shape::Line { to, .. } => assert!(to[0] <= 30.0, "{to:?}"),
                Shape::Triangle { a, .. } => assert!(a[0] <= 30.0, "{a:?}"),
                Shape::Capsule { .. } => panic!("unexpected symbol"),
            }
        }
        let (way, _) = crate::grace::way_points(&t, player).unwrap();
        assert_eq!(way.last(), Some(&[30.0, 0.0, 0.0]));
        let l = crate::line::line(&t, player, &all, &crate::line::Look::CLEAR).unwrap();
        assert!((l.curve.len() - 30.0).abs() < 1e-3, "{}", l.curve.len());
        // At the path's end and beyond it: no arrows back, nothing on.
        for x in [30.0, 45.0] {
            let here = [x, 0.0, 0.0];
            assert_eq!(count(&shapes(&t, here, &all)), (0, 0, 0), "{x}");
            assert!(crate::grace::way_points(&t, here).is_none(), "{x}");
        }
    }

    #[test]
    fn parts_follow_the_settings_and_the_trail_stops_at_the_waypoint() {
        let player = [0.0, 0.0, 0.0];
        let t = on_map_target([0.0, 0.0, 20.0], vec![]);
        let only = |arrow, trail| GuideSettings {
            arrow,
            trail,
            ..Default::default()
        };
        assert_eq!(count(&shapes(&t, player, &only(false, false))), (0, 0, 0));
        assert_eq!(count(&shapes(&t, player, &only(true, false))), (0, 2, 0));
        // 20 m north: segments at 5, 9 and 13 m (the next would end past 18 m).
        assert_eq!(count(&shapes(&t, player, &only(false, true))), (0, 0, 3));
        let off = GuideSettings {
            enabled: false,
            ..Default::default()
        };
        assert!(shapes(&t, player, &off).is_empty());
        // At the waypoint the arrows and trail end.
        let here = on_map_target([0.5, 0.0, 0.5], vec![]);
        assert_eq!(
            count(&shapes(&here, player, &GuideSettings::default())),
            (0, 0, 0)
        );
        // Not on the player's map: nothing.
        let mut away = t.clone();
        away.on_player_map = false;
        assert!(shapes(&away, player, &GuideSettings::default()).is_empty());
    }

    #[test]
    fn the_trail_follows_a_path() {
        // North 30 m, then east 100 m; the player at the start.
        let path = vec![[0.0, 0.0, 0.0], [0.0, 0.0, 30.0], [100.0, 0.0, 30.0]];
        let t = on_map_target([100.0, 0.0, 30.0], path);
        let s = shapes(&t, [0.0, 0.0, 0.0], &GuideSettings::default());
        let lines: Vec<([f32; 3], [f32; 3])> = s
            .iter()
            .filter_map(|s| match *s {
                Shape::Line { from, to, .. } => Some((from, to)),
                _ => None,
            })
            .collect();
        // The first ones go north, the later ones east along the path.
        assert!(lines[0].0[0].abs() < 1e-4 && lines[0].1[2] > lines[0].0[2]);
        let last = lines.last().unwrap();
        assert!(
            (last.0[2] - 30.0).abs() < 1e-4 && last.1[0] > last.0[0],
            "{last:?}"
        );
        // Chevrons point north at first.
        let Some(Shape::Triangle { a, b, .. }) =
            s.iter().find(|s| matches!(s, Shape::Triangle { .. }))
        else {
            panic!("no chevron");
        };
        assert!(a[2] > b[2] && a[0].abs() < 1e-4);
        // Further along, the part of the path behind the player is skipped.
        let s = shapes(&t, [0.0, 0.0, 31.0], &GuideSettings::default());
        assert!(s.iter().all(|s| match *s {
            Shape::Line { from, .. } => from[0] > 0.0,
            _ => true,
        }));
    }
}
