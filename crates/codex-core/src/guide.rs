//! The in-game guide: where the next waypoint is from the player, in the
//! player's own coordinate frame, so the DLL can draw the way there in the
//! game world each frame; which discovered Site of Grace to fast travel to
//! when the waypoint is far; and the guide's settings (`[guide]` in
//! `config.toml`).
//!
//! The target is worked out beside the game (the progress thread, on every
//! new position) and kept in the hub behind its own small lock; the game
//! thread only `try_lock`s it and never waits.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::config;
use crate::coords::{BlockId, MapName, WorldMapper, px_to_global};
use crate::store::{NextWaypoint, RouteOptions, write_atomic};
use crate::tracker::{MapPoint, Position, Status};

/// The guide's colour when none is set: the gold of the game's grace light.
pub const DEFAULT_COLOR: &str = "#ffc850";
pub const DEFAULT_FAST_TRAVEL_M: f32 = 600.0;
pub const MIN_FAST_TRAVEL_M: f32 = 100.0;
pub const MAX_FAST_TRAVEL_M: f32 = 5000.0;
/// A grace is suggested when the walk from it is at most this part of the
/// walk from where the player is.
pub const MUCH_CLOSER: f32 = 0.5;

const NEW_CONFIG: &str = "# Wayfarer’s Codex settings.\n";

/// How the guide looks in the game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GuideStyle {
    /// Pillar, arrows and trail, drawn with the game's debug renderer.
    Drawn,
    /// The grace light: the game's own golden light along the way, and
    /// nothing drawn. The default since 0.4.1 (the owner's choice); a game
    /// without the grace light shows the drawn guide instead.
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
    /// A pillar of light at the waypoint.
    pub pillar: bool,
    /// Chevrons on the ground a few metres ahead, pointing the way.
    pub arrow: bool,
    /// Short segments on the ground toward the waypoint.
    pub trail: bool,
    /// `#rrggbb`.
    pub color: String,
    /// From this far (metres) a closer discovered grace is suggested.
    pub fast_travel_m: f32,
    /// Drawn guide, grace light or both. (Until 0.3.0 the hidden
    /// `mist_trail` switch: on reads as both.)
    #[serde(default)]
    pub style: GuideStyle,
    /// How bright the grace light is (since 0.3.2; a config without it
    /// reads as brighter by day).
    #[serde(default)]
    pub brightness: GraceBrightness,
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

impl Default for GuideSettings {
    fn default() -> Self {
        GuideSettings {
            enabled: true,
            pillar: true,
            arrow: true,
            trail: true,
            color: DEFAULT_COLOR.into(),
            fast_travel_m: DEFAULT_FAST_TRAVEL_M,
            style: GuideStyle::Grace,
            brightness: GraceBrightness::Day,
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

    /// Checks a change from the page.
    pub fn check(&self) -> Result<(), String> {
        if !valid_color(&self.color) {
            return Err("the guide's colour must be #rrggbb".into());
        }
        if !self.fast_travel_m.is_finite()
            || !(MIN_FAST_TRAVEL_M..=MAX_FAST_TRAVEL_M).contains(&self.fast_travel_m)
        {
            return Err(format!(
                "the fast travel distance must be {MIN_FAST_TRAVEL_M} to {MAX_FAST_TRAVEL_M} m"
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
        for (key, value, line) in config::values(text, "guide") {
            let flag = |v: &str| match v {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            };
            let bad = |what: &str| format!("config.toml line {line}: [guide] {key} must be {what}");
            match key.as_str() {
                "enabled" | "pillar" | "arrow" | "trail" | "mist_trail" | "death_waypoint"
                | "hide_passed" | "insert_best" => match flag(&value) {
                    Some(on) => match key.as_str() {
                        "enabled" => s.enabled = on,
                        "pillar" => s.pillar = on,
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
                "shape" => match config::unquote(&value).and_then(GraceShape::parse) {
                    Some(v) => s.shape = v,
                    None => problems.push(bad("\"line\" or \"rays\"")),
                },
                "fast_travel_m" => match value.parse::<f32>() {
                    Ok(m) if (MIN_FAST_TRAVEL_M..=MAX_FAST_TRAVEL_M).contains(&m) => {
                        s.fast_travel_m = m
                    }
                    _ => problems.push(bad(&format!(
                        "a number from {MIN_FAST_TRAVEL_M} to {MAX_FAST_TRAVEL_M}"
                    ))),
                },
                _ => {}
            }
        }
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
    /// (but the old `mist_trail`, which the style replaces).
    pub fn write_into(&self, text: &str) -> String {
        let mut t = config::remove(text, "guide", "mist_trail");
        for (key, value) in [
            ("enabled", self.enabled.to_string()),
            ("pillar", self.pillar.to_string()),
            ("arrow", self.arrow.to_string()),
            ("trail", self.trail.to_string()),
            ("color", format!("\"{}\"", self.color)),
            ("fast_travel_m", format!("{}", self.fast_travel_m)),
            ("style", format!("\"{}\"", self.style.as_str())),
            ("brightness", format!("\"{}\"", self.brightness.as_str())),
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
    /// From the grace to the waypoint, straight.
    pub distance_m: f32,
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
    /// then no way is drawn, only the pillar at the waypoint.
    pub path: Option<Vec<MapPoint>>,
    /// The walking path ends short of the waypoint: the way drawn ends
    /// where it does, and nothing leads on from there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub path_ends_short: bool,
    /// The path search has answered and knows no walking path to it
    /// (not set while it has not answered yet).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_path: bool,
    /// The path's points in the player's frame (empty without a path).
    /// Their height is the path's when `path_heights`, else the player's.
    pub path_local: Vec<[f32; 3]>,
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
/// `legs` are on the waypoint's map (pixel x, pixel y, height; 0 when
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
    let (Some(mapper), Some(player), true) = (mapper, position.global, target.local.is_some())
    else {
        return;
    };
    let frame = BlockId::parse(&position.frame).unwrap_or(BlockId::NONE);
    for (i, leg) in legs.iter().enumerate().take(target.onward.len()) {
        let heights = !leg.is_empty() && leg.iter().all(|p| p[2] != 0.0);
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
            whole: !(cut && i + 1 == legs.len()),
        });
    }
}

/// The discovered grace to fast travel to before walking to `to` on `map`,
/// if the walk from where the player is (`from`, on the same map; `None`
/// on another map or in a dungeon) is longer than `far_m` and the walk
/// from the grace at most half of it.
pub fn fast_travel(
    graces: &[Grace],
    map: MapName,
    to: [f32; 2],
    from: Option<[f32; 2]>,
    far_m: f32,
) -> Option<FastTravel> {
    let walk = from.map_or(f32::INFINITY, |p| dist(p, to));
    if walk <= far_m {
        return None;
    }
    let (g, d) = graces
        .iter()
        .filter(|g| g.discovered && g.map == map)
        .map(|g| (g, dist([g.x, g.y], to)))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    (d <= walk * MUCH_CLOSER).then(|| FastTravel {
        grace: g.id,
        name: g.name.clone(),
        map,
        x: g.x,
        y: g.y,
        distance_m: d,
    })
}

/// The guide target for the next waypoint, seen from `position`; `None`
/// without one. `path` is a walking path to it on its map, if known, and
/// `heights` the height of each of its points (global metres; empty or
/// zeros when unknown).
pub fn target(
    next: &NextWaypoint,
    position: &Position,
    mapper: Option<&WorldMapper>,
    graces: &[Grace],
    settings: &GuideSettings,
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
    // In there only along a walking path: a pillar or a line straight
    // through the rock leads nowhere.
    let inside = position.inside.is_some() && position.map.is_none_or(|m| !m.live);
    let on_player_map = point.is_some_and(|m| m.live)
        && position.status == Status::Tracking
        && (!inside || path.as_ref().is_some_and(|p| p.len() > 1));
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
        .is_some_and(|p| p.len() == heights.len() && heights.iter().all(|h| *h != 0.0));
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
        no_path: false,
        path_local,
        path_heights,
        onward,
        onward_legs: Vec::new(),
        path_corner: None,
        corner_passed: false,
        keys_from: None,
        fast_travel: fast_travel(graces, w.map, px, from, settings.fast_travel_m),
        via_connection: false,
        entrance: None,
        closed: None,
    }
}

// --- what the game draws -------------------------------------------------------------

/// Pillar: from this far below the player's height up to `PILLAR_UP`.
pub const PILLAR_DOWN: f32 = 60.0;
pub const PILLAR_UP: f32 = 400.0;
/// The pillar's radius grows with distance so it stays a few pixels wide
/// from afar: distance / this, within the limits.
pub const PILLAR_WIDTH_PER_M: f32 = 120.0;
pub const PILLAR_MIN_RADIUS: f32 = 1.0;
pub const PILLAR_MAX_RADIUS: f32 = 15.0;
/// Chevrons: this far ahead of the player, metres apart, this big.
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
/// Shapes this close to the waypoint are left out (the pillar shows it).
pub const NEAR_WAYPOINT: f32 = 2.0;
/// Drawn a little above the player's feet, so the ground hides less of it.
pub const ABOVE_FEET: f32 = 0.25;
/// The pillar at a closed door or gate the guide leads to (stage 57).
pub const CLOSED_RGBA: [f32; 4] = [0.95, 0.62, 0.15, 0.6];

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

/// A polyline on the ground (x, z), walked from its start.
struct Walk {
    points: Vec<[f32; 2]>,
}

impl Walk {
    fn len(&self) -> f32 {
        self.points.windows(2).map(|w| dist(w[0], w[1])).sum()
    }

    /// The point `s` metres along, and the direction there.
    fn at(&self, mut s: f32) -> Option<([f32; 2], [f32; 2])> {
        for w in self.points.windows(2) {
            let l = dist(w[0], w[1]);
            if l <= f32::EPSILON {
                continue;
            }
            let d = [(w[1][0] - w[0][0]) / l, (w[1][1] - w[0][1]) / l];
            if s <= l {
                return Some(([w[0][0] + d[0] * s, w[0][1] + d[1] * s], d));
            }
            s -= l;
        }
        None
    }
}

/// The walking way from the player toward the waypoint at `goal`: along
/// the path from the point nearest the player; `None` without one
/// ([`GuideTarget::path_ahead`]). Never straight across ground no walking
/// path covers.
fn walk_to(target: &GuideTarget, here: [f32; 2], goal: [f32; 2]) -> Option<Walk> {
    let path: Vec<[f32; 2]> = target.path_local.iter().map(|p| [p[0], p[2]]).collect();
    let from = target.path_ahead(&path, here, goal)?;
    let mut points = vec![here];
    points.extend_from_slice(&path[from..]);
    if !target.path_ends_short && points.last() != Some(&goal) {
        points.push(goal);
    }
    Some(Walk { points })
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

    if settings.pillar {
        let radius = (to_goal / PILLAR_WIDTH_PER_M).clamp(PILLAR_MIN_RADIUS, PILLAR_MAX_RADIUS);
        out.push(Shape::Capsule {
            bottom: [t[0], player[1] - PILLAR_DOWN, t[2]],
            top: [t[0], player[1] + PILLAR_UP, t[2]],
            radius,
            // At a closed door or gate (stage 57): amber, whatever the
            // guide's colour.
            rgba: match target.closed {
                Some(_) => CLOSED_RGBA,
                None => rgba(0.55),
            },
        });
    }

    // Without a walking way the pillar alone marks the place: no arrows,
    // no trail.
    let Some(walk) = walk_to(target, here, goal) else {
        return out;
    };
    let length = walk.len();

    if settings.arrow && to_goal > NEAR_WAYPOINT && length > NEAR_WAYPOINT {
        for ahead in CHEVRON_AHEAD {
            let Some((p, d)) = walk.at(ahead.min(length - NEAR_WAYPOINT).max(0.0)) else {
                continue;
            };
            let side = [-d[1], d[0]];
            let tip = [p[0] + d[0] * CHEVRON_LENGTH, p[1] + d[1] * CHEVRON_LENGTH];
            let corner = |sign: f32| {
                [
                    p[0] + side[0] * CHEVRON_HALF_WIDTH * sign,
                    y,
                    p[1] + side[1] * CHEVRON_HALF_WIDTH * sign,
                ]
            };
            out.push(Shape::Triangle {
                a: [tip[0], y, tip[1]],
                b: corner(1.0),
                c: corner(-1.0),
                rgba: rgba(0.9),
            });
        }
    }

    if settings.trail {
        let mut s = TRAIL_START;
        while s < TRAIL_END && s + TRAIL_SEGMENT < length - NEAR_WAYPOINT {
            if let (Some((a, _)), Some((b, _))) = (walk.at(s), walk.at(s + TRAIL_SEGMENT)) {
                let near = ((s - TRAIL_START) / (TRAIL_FADE_IN - TRAIL_START)).clamp(0.25, 1.0);
                let far = ((TRAIL_END - s) / TRAIL_FADE_OUT).clamp(0.0, 1.0);
                out.push(Shape::Line {
                    from: [a[0], y, a[1]],
                    to: [b[0], y, b[1]],
                    half_width: TRAIL_HALF_WIDTH,
                    rgba: rgba(near.min(far).max(0.15)),
                });
            }
            s += TRAIL_STEP;
        }
    }
    out
}

/// What the drawn guide shows in this frame under the settings' style:
/// all of [`shapes`] where the drawn guide is part of it (or stands in,
/// without the grace light: `grace_available` false). With the grace light
/// alone, only where that light cannot lead to the waypoint (no walking
/// path, or one that ends short of it): then the pillar marks the place.
pub fn drawn(
    target: &GuideTarget,
    player: [f32; 3],
    settings: &GuideSettings,
    grace_available: bool,
) -> Vec<Shape> {
    let mut out = shapes(target, player, settings);
    if !settings.style.shows(grace_available).0 {
        let lost = target.no_path || target.path_ends_short;
        out.retain(|s| lost && matches!(s, Shape::Capsule { .. }));
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::coords::{LegacyConv, map_px};
    use crate::store::Waypoint;
    use crate::tracker::{RawSample, Tracker};

    fn grace(id: u32, map: MapName, x: f32, y: f32, discovered: bool) -> Grace {
        Grace {
            id,
            map,
            x,
            y,
            name: Some(format!("Grace {id}")),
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
                death: false,
            },
            onward: Vec::new(),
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
    fn settings_read_and_write_config_toml() {
        let (s, problems) = GuideSettings::parse("");
        assert_eq!(s, GuideSettings::default());
        assert!(problems.is_empty());
        let text = "[lan]\nenabled = true\n\n[guide]\nenabled = false\ncolor = \"#00FFaa\" # mint\nfast_travel_m = 900\npillar = maybe\nfast_travel_m = 5\n";
        let (s, problems) = GuideSettings::parse(text);
        assert!(!s.enabled && s.arrow && s.pillar);
        assert_eq!(s.color, "#00ffaa");
        assert_eq!(s.fast_travel_m, 900.0);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("line 8") && problems[0].contains("pillar"));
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
    fn target_on_the_players_map_is_in_the_players_frame() {
        let m = WorldMapper::default();
        let frame = BlockId::from_parts(60, 42, 36, 0);
        let p = player(&m, frame, [-46.5, 92.4, 81.7]);
        let at = p.map.unwrap();
        // 300 m north and 400 m east of the player.
        let n = next(MapName::Overworld, at.x + 400.0, at.y - 300.0);
        let t = target(&n, &p, Some(&m), &[], &GuideSettings::default(), None, &[]);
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
            death: false,
        };
        let mut n = next(MapName::Overworld, at.x + 10.0, at.y);
        n.onward = vec![wp(8, 10.0, -30.0), wp(9, 40.0, -30.0)];
        let make = || target(&n, &p, Some(&m), &[], &GuideSettings::default(), None, &[]);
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
        // Unknown heights: the player's.
        let flat = vec![vec![
            [at.x + 10.0, at.y, 0.0],
            [at.x + 10.0, at.y - 30.0, 55.0],
        ]];
        lay_onward(&mut t, &p, Some(&m), &flat, false);
        assert_eq!(t.onward_legs.len(), 1);
        assert!(!t.onward_legs[0].heights && t.onward_legs[0].whole);
        assert!(
            t.onward_legs[0]
                .points
                .iter()
                .all(|q| (q[1] - 50.0).abs() < 0.01)
        );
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
        // Unknown heights (zeros, or not one per point): the player's.
        for heights in [&[50.0, 0.0, 61.0][..], &[50.0][..]] {
            let t = target(
                &next(MapName::Overworld, at.x + 10.0, at.y - 20.0),
                &p,
                Some(&m),
                &[],
                &GuideSettings::default(),
                Some(path.clone()),
                heights,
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
            no_path: false,
            path_local,
            path_heights: false,
            onward: Vec::new(),
            onward_legs: Vec::new(),
            path_corner: None,
            corner_passed: false,
            keys_from: None,
            fast_travel: None,
            via_connection: false,
            entrance: None,
            closed: None,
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
    fn pillar_chevrons_and_trail_toward_the_waypoint() {
        let all = GuideSettings::default();
        let player = [10.0, 50.0, 20.0];
        // 200 m east.
        let t = on_map_target([210.0, 50.0, 20.0], vec![]);
        let shapes = shapes(&t, player, &all);
        let (pillars, chevrons, lines) = count(&shapes);
        assert_eq!((pillars, chevrons), (1, 2));
        // 5, 9, ... 57 m ahead.
        assert_eq!(lines, 14);
        for s in &shapes {
            match *s {
                Shape::Capsule {
                    bottom,
                    top,
                    radius,
                    rgba,
                } => {
                    assert_eq!((bottom[0], bottom[2]), (210.0, 20.0));
                    assert_eq!((bottom[1], top[1]), (50.0 - PILLAR_DOWN, 50.0 + PILLAR_UP));
                    assert!((radius - 200.0 / 120.0).abs() < 1e-4, "{radius}");
                    assert_eq!(&rgba[..3], &all.rgb());
                }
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
    fn without_a_walking_path_only_the_pillar_marks_the_waypoint() {
        let all = GuideSettings::default();
        let player = [10.0, 50.0, 20.0];
        let mut t = on_map_target([210.0, 50.0, 20.0], vec![]);
        t.path_local.clear();
        let drawn = shapes(&t, player, &all);
        assert_eq!(count(&drawn), (1, 0, 0));
        let Shape::Capsule { bottom, .. } = drawn[0] else {
            panic!("{drawn:?}");
        };
        assert_eq!((bottom[0], bottom[2]), (210.0, 20.0));
        // No grace light, in any shape.
        assert!(crate::grace::way_points(&t, player).is_none());
        let look = crate::grace::Look::CLEAR;
        assert!(crate::grace::lights(&t, player, &all, &look).is_empty());
        assert!(crate::line::line(&t, player, &all, &crate::line::Look::CLEAR).is_none());
        // With the pillar off: nothing at all.
        let off = GuideSettings {
            pillar: false,
            ..all
        };
        assert!(shapes(&t, player, &off).is_empty());
    }

    #[test]
    fn with_the_grace_light_alone_the_pillar_stands_where_no_path_leads() {
        let grace = GuideSettings::default();
        assert_eq!(grace.style, GuideStyle::Grace);
        let player = [10.0, 50.0, 20.0];
        // A walking path: the light leads, nothing is drawn.
        let mut t = on_map_target([210.0, 50.0, 20.0], vec![]);
        assert!(drawn(&t, player, &grace, true).is_empty());
        // Not answered yet: nothing either (no flash of the pillar).
        t.path_local.clear();
        assert!(drawn(&t, player, &grace, true).is_empty());
        // No walking path: the pillar, at the waypoint, and only it.
        t.no_path = true;
        assert_eq!(count(&drawn(&t, player, &grace, true)), (1, 0, 0));
        // One that ends short: the same, past its end.
        let mut s = on_map_target([100.0, 50.0, 20.0], vec![[30.0, 50.0, 20.0]]);
        s.path_ends_short = true;
        assert_eq!(count(&drawn(&s, player, &grace, true)), (1, 0, 0));
        // The pillar switched off: nothing.
        let off = GuideSettings {
            pillar: false,
            ..grace.clone()
        };
        assert!(drawn(&t, player, &off, true).is_empty());
        // The drawn guide, or no grace light in the game: all of it.
        let w = on_map_target([210.0, 50.0, 20.0], vec![]);
        assert_eq!(drawn(&w, player, &grace, false), shapes(&w, player, &grace));
    }

    #[test]
    fn a_path_that_ends_short_leads_no_farther_than_it_goes() {
        let all = GuideSettings::default();
        let player = [0.0, 0.0, 0.0];
        // The walking path ends 30 m east, the waypoint is 100 m east.
        let mut t = on_map_target([100.0, 0.0, 0.0], vec![[0.0, 0.0, 0.0], [30.0, 0.0, 0.0]]);
        t.path_ends_short = true;
        let drawn = shapes(&t, player, &all);
        let (pillars, chevrons, lines) = count(&drawn);
        assert_eq!((pillars, chevrons), (1, 2));
        assert!(lines > 0);
        for s in &drawn {
            match *s {
                Shape::Line { to, .. } => assert!(to[0] <= 30.0, "{to:?}"),
                Shape::Triangle { a, .. } => assert!(a[0] <= 30.0, "{a:?}"),
                Shape::Capsule { bottom, .. } => assert_eq!(bottom[0], 100.0),
            }
        }
        let (way, _) = crate::grace::way_points(&t, player).unwrap();
        assert_eq!(way.last(), Some(&[30.0, 0.0, 0.0]));
        let l = crate::line::line(&t, player, &all, &crate::line::Look::CLEAR).unwrap();
        assert!((l.curve.len() - 30.0).abs() < 1e-3, "{}", l.curve.len());
        // At the path's end and beyond it: no arrows back, nothing on.
        for x in [30.0, 45.0] {
            let here = [x, 0.0, 0.0];
            assert_eq!(count(&shapes(&t, here, &all)), (1, 0, 0), "{x}");
            assert!(crate::grace::way_points(&t, here).is_none(), "{x}");
        }
    }

    #[test]
    fn parts_follow_the_settings_and_the_trail_stops_at_the_waypoint() {
        let player = [0.0, 0.0, 0.0];
        let t = on_map_target([0.0, 0.0, 20.0], vec![]);
        let only = |pillar, arrow, trail| GuideSettings {
            pillar,
            arrow,
            trail,
            ..Default::default()
        };
        assert_eq!(
            count(&shapes(&t, player, &only(true, false, false))),
            (1, 0, 0)
        );
        assert_eq!(
            count(&shapes(&t, player, &only(false, true, false))),
            (0, 2, 0)
        );
        // 20 m north: segments at 5, 9 and 13 m (the next would end past 18 m).
        assert_eq!(
            count(&shapes(&t, player, &only(false, false, true))),
            (0, 0, 3)
        );
        let off = GuideSettings {
            enabled: false,
            ..Default::default()
        };
        assert!(shapes(&t, player, &off).is_empty());
        // At the waypoint: the pillar only.
        let here = on_map_target([0.5, 0.0, 0.5], vec![]);
        assert_eq!(
            count(&shapes(&here, player, &GuideSettings::default())),
            (1, 0, 0)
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
        let s = shapes(
            &t,
            [0.0, 0.0, 0.0],
            &GuideSettings {
                pillar: false,
                ..Default::default()
            },
        );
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
