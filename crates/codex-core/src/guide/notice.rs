//! One local announcement: the player can travel to a Site of Grace on the
//! way to the next stop. Nothing else is told there: the light leads, and the
//! page says the rest.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{FastTravel, GuideTarget};
use crate::server::GuideFrame;

const LIMIT: usize = 60;
/// Two announcements are at least this far apart.
const APART: Duration = Duration::from_secs(10);

/// The travel worth telling: one the game allows now, and not to a stop that
/// first needs a quest, a key or a look around.
fn offered(t: &GuideTarget) -> Option<&FastTravel> {
    let waits =
        t.needs.is_some() || t.look.is_some() || t.gate.as_ref().is_some_and(|g| g.kind.locks());
    t.travel_offered().filter(|_| !waits)
}

fn distance(m: f32) -> String {
    if m < 1000. {
        format!("{} m", m.round())
    } else if m < 10000. {
        format!("{:.2} km", m / 1000.)
    } else {
        format!("{:.1} km", m / 1000.)
    }
}

fn short(text: &str) -> String {
    let mut line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.retain(|c| !c.is_control());
    if let Some((end, _)) = line.char_indices().nth(LIMIT - 1)
        && line[end..].chars().nth(1).is_some()
    {
        line.truncate(end);
        line.push('…');
    }
    line
}

fn travel_line(f: &super::FastTravel, name: &str) -> String {
    let grace = f
        .name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("a Site of Grace");
    let mut lead = format!("Travel to {grace}");
    // Round longer estimates in a suggestion to tens of metres.
    let m = f.foot_m.unwrap_or_else(|| {
        if f.distance_m < 100. {
            f.distance_m
        } else {
            (f.distance_m / 10.).round() * 10.
        }
    });
    let walk = format!(", then {} on foot", distance(m));
    if lead.chars().count() + walk.len() <= LIMIT {
        lead.push_str(&walk);
    }
    if lead.chars().count() + 6 <= LIMIT {
        lead.push_str(&format!(" · {name}"));
    }
    lead
}

fn stop_name(t: &GuideTarget) -> String {
    if t.name.trim().is_empty() {
        format!("Waypoint {}", t.index + 1)
    } else {
        t.name.clone()
    }
}

/// The announcement for this target, if there is one: names in the game's
/// language, the rest in the page's English. The guide already withholds
/// undiscovered grace names. Never look up a missing name here.
pub fn line(t: &GuideTarget) -> Option<String> {
    Some(short(&travel_line(offered(t)?, &stop_name(t))))
}

/// Whether this frame has something to tell at all.
pub fn due(frame: &GuideFrame) -> bool {
    frame.active_route.is_some()
        && frame
            .target
            .as_deref()
            .is_some_and(|t| offered(t).is_some())
}

// The banner shows its text as given: a doubled "#" was shown doubled in
// the game (stage 72 test run s72-trial).
fn encode(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A prepared announcement. It is rechecked against the live guide before
/// enqueueing, so none is left over after a switch to another stop.
pub struct Notice {
    route: Arc<str>,
    target: Arc<GuideTarget>,
    wide: Vec<u16>,
}

impl Notice {
    /// Called off the game thread.
    pub fn prepare(frame: &GuideFrame) -> Option<Self> {
        let target = frame.target.clone()?;
        Some(Self {
            route: frame.active_route.clone()?,
            wide: encode(&line(&target)?),
            target,
        })
    }

    pub fn matches(&self, frame: &GuideFrame) -> bool {
        let now = frame.target.as_deref();
        frame.active_route.as_ref() == Some(&self.route)
            && now.is_some_and(|t| {
                t.waypoint == self.target.waypoint
                    && t.name == self.target.name
                    && offered(t).is_some_and(|f| Some(f) == offered(&self.target))
            })
    }

    fn told(&self) -> Told {
        let grace = offered(&self.target).map_or(0, |f| f.grace);
        (self.route.clone(), self.target.waypoint, grace)
    }
}

/// A travel told: its route, stop and grace. Each once: the name or the
/// measured walk can arrive after the first notice.
type Told = (Arc<str>, u32, u32);

/// A full queue or a refused call leaves the announcement to be sent.
#[derive(Default)]
pub struct Delivery {
    last: Option<Instant>,
    told: HashSet<Told>,
}

impl Delivery {
    pub fn ready(&self, now: Instant, notice: &Notice) -> bool {
        (self.last).is_none_or(|last| now.duration_since(last) >= APART)
            && !self.told.contains(&notice.told())
    }

    pub fn send(
        &mut self,
        now: Instant,
        queue_len: usize,
        notice: &Notice,
        enqueue: impl FnOnce(&[u16]) -> bool,
    ) -> bool {
        if queue_len >= 8 || !self.ready(now, notice) || !enqueue(&notice.wide) {
            return false;
        }
        self.last = Some(now);
        self.told.insert(notice.told());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guide::{GuideSettings, tests::on_map_target};

    fn target() -> GuideTarget {
        let mut t = on_map_target([0.; 3], vec![]);
        t.name = "塔の鍵".into();
        t.walk_m = Some(120.3);
        t.distance_m = Some(25.);
        t
    }

    fn travel(t: &GuideTarget) -> FastTravel {
        FastTravel {
            grace: 62364901,
            map: t.map,
            x: 2113.8,
            y: 3980.9,
            name: Some("The Ravine".into()),
            distance_m: 236.,
            foot_m: None,
            pauses: true,
        }
    }

    fn offering() -> GuideTarget {
        let mut t = target();
        t.fast_travel = Some(travel(&t));
        t
    }

    fn frame(t: GuideTarget) -> GuideFrame {
        GuideFrame {
            settings: Arc::default(),
            active_route: Some(t.route.as_str().into()),
            target: Some(Arc::new(t)),
        }
    }

    fn prepare(t: GuideTarget) -> Notice {
        Notice::prepare(&frame(t)).unwrap()
    }

    /// Doors, lifts, ladders, drops, ways that end, the next stop and the
    /// end of the route: the light and the page show those.
    #[test]
    fn nothing_but_a_travel_is_told() {
        type Set = fn(&mut GuideTarget);
        let steps: [Set; 10] = [
            |_| {},
            |t| t.closed = Some("Use the lever.".into()),
            |t| t.no_path = true,
            |t| t.no_way_in = true,
            |t| t.path_ends_short = true,
            |t| t.via_connection = true,
            |t| t.lift_exit = true,
            |t| t.needs = Some("a quest".into()),
            |t| t.look = Some("Dropped by an enemy here".into()),
            |t| (t.on_player_map, t.distance_m) = (false, None),
        ];
        for (i, set) in steps.iter().enumerate() {
            let mut t = target();
            set(&mut t);
            assert_eq!(line(&t), None, "{i}");
            assert!(!due(&frame(t.clone())) && Notice::prepare(&frame(t)).is_none());
        }
        let mut done = frame(target());
        done.target = None;
        assert!(!due(&done) && Notice::prepare(&done).is_none());
    }

    #[test]
    fn a_travel_is_told_whatever_the_walk_does_but_not_to_a_stop_that_waits() {
        let mut t = offering();
        let says = "Travel to The Ravine, then 240 m on foot · 塔の鍵";
        for pauses in [true, false] {
            t.fast_travel.as_mut().unwrap().pauses = pauses;
            assert_eq!(line(&t).as_deref(), Some(says));
        }
        t.closed = Some("Use the lever.".into());
        t.path_ends_short = true;
        assert_eq!(line(&t).as_deref(), Some(says));
        // Refused by the game now: not offered.
        t.travel_blocked = true;
        assert_eq!(line(&t), None);
        t.travel_blocked = false;
        t.needs = Some("a quest".into());
        assert_eq!(line(&t), None);
        t.needs = None;
        t.look = Some("Dropped by an enemy here".into());
        assert_eq!(line(&t), None);
    }

    #[test]
    fn only_known_names_and_the_measured_walk_are_told() {
        let mut t = offering();
        t.fast_travel.as_mut().unwrap().name = None;
        t.fast_travel.as_mut().unwrap().foot_m = Some(60.);
        let says = "Travel to a Site of Grace, then 60 m on foot · 塔の鍵";
        assert_eq!(line(&t).as_deref(), Some(says));
        t.name = " ".into();
        t.fast_travel.as_mut().unwrap().name = Some("Église".into());
        let says = format!(
            "Travel to Église, then 60 m on foot · Waypoint {}",
            t.index + 1
        );
        assert_eq!(line(&t), Some(says));
    }

    #[test]
    fn a_travel_is_told_once_across_walk_searches() {
        let mut t = offering();
        t.fast_travel.as_mut().unwrap().name = None;
        let first = prepare(t.clone());
        let now = Instant::now();
        let mut d = Delivery::default();
        assert!(!d.send(now, 8, &first, |_| panic!()));
        assert!(!d.send(now, 7, &first, |_| false));
        assert!(d.send(now, 7, &first, |_| true));
        // The walk's own changes leave it as it is.
        t.via_connection = true;
        t.walk_m = Some(34.);
        assert!(first.matches(&frame(t.clone())));
        // The name and the measured walk arrive later: no second banner.
        t.fast_travel = Some(travel(&t));
        t.fast_travel.as_mut().unwrap().foot_m = Some(1116.);
        assert!(!first.matches(&frame(t.clone())));
        let later = now + Duration::from_secs(20);
        assert!(!d.send(later, 0, &prepare(t.clone()), |_| panic!()));
        // Another grace or another stop has its own, ten seconds apart.
        t.fast_travel.as_mut().unwrap().grace += 1;
        let other = prepare(t.clone());
        assert!(!d.send(now + Duration::from_millis(9999), 0, &other, |_| panic!()));
        assert!(d.send(later, 0, &other, |_| true));
        t.waypoint += 1;
        assert!(!other.matches(&frame(t.clone())));
        assert!(d.send(later + APART, 0, &prepare(t.clone()), |_| true));
        // Gone or refused before it was sent: it no longer fits.
        let last = prepare(t.clone());
        t.travel_blocked = true;
        assert!(!last.matches(&frame(t)));
    }

    #[test]
    fn one_line_has_whole_characters_no_embedded_zero_and_literal_hashes() {
        let mut t = offering();
        let grace = format!("역 #c[red]\r\n中\0Я {}", "🌙".repeat(80));
        t.fast_travel.as_mut().unwrap().name = Some(grace);
        let shown = line(&t).unwrap();
        assert_eq!(shown.chars().count(), LIMIT);
        assert!(shown.ends_with("🌙…"));
        let n = prepare(t);
        assert_eq!(n.wide.iter().filter(|&&u| u == 0).count(), 1);
        assert_eq!(n.wide.last(), Some(&0));
        let text = String::from_utf16(&n.wide).unwrap();
        assert!(text.starts_with("Travel to 역 #c[red] 中Я "), "{text}");
    }

    #[test]
    fn old_settings_default_on_and_notices_round_trip() {
        let old = "[guide]\narrow = false\n[lan]\nenabled = true\n";
        let (mut s, errors) = GuideSettings::parse(old);
        assert!(s.notices && errors.is_empty() && !s.arrow);
        s.notices = false;
        let updated = s.write_into(old);
        assert!(updated.contains("[lan]\nenabled = true"));
        assert_eq!(GuideSettings::parse(&updated), (s.clone(), vec![]));
        let mut json = serde_json::to_value(s).unwrap();
        json.as_object_mut().unwrap().remove("notices");
        assert!(
            serde_json::from_value::<GuideSettings>(json)
                .unwrap()
                .notices
        );
    }
}
