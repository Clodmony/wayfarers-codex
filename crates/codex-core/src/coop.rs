//! The link between co-op partners: each player's mod sends its own
//! player's data to the others in the session, and the page shows them on
//! layers of their own. How bytes travel is the [`Carrier`]'s business
//! (the game's own Steam functions in the DLL, a pair of queues in the
//! tests).
//!
//! Everything that comes in is foreign: it is read with limits, numbers
//! must be finite and in range, names are cut and cleaned, and nothing is
//! kept on disk but the route both follow together, once both switched
//! that on ([`crate::together`]). Nothing is sent to anyone who is not a friend in the
//! session (an invader is in it too), nor when that cannot be told.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::coords::MapName;
use crate::store::{RouteFile, Store};
use crate::together::{Pair, Shown, Stamp, Stop};

/// Raised when an older mod could no longer read what is sent.
pub const PROTOCOL: u32 = 1;
/// The largest message taken in or sent, in bytes.
/// A route of a thousand waypoints fits; Steam takes 512 KB.
pub const MESSAGE_MAX: usize = 400 * 1024;
/// Messages read from one partner in a second; the rest is dropped.
pub const MESSAGES_A_SECOND: u32 = 60;
/// Partners held at once (Seamless Co-op allows large sessions).
pub const PARTNERS_MAX: usize = 16;
/// Milliseconds between two positions sent.
pub const PLACE_EVERY_MS: u64 = 250;
/// Milliseconds between two greetings to a partner who has not answered.
pub const HELLO_EVERY_MS: u64 = 5_000;
/// A partner not heard from for this long is no longer drawn as live.
pub const QUIET_MS: u64 = 10_000;
/// The longest name kept, in characters (the game's own limit is 16).
pub const NAME_MAX: usize = 32;
/// Milliseconds between two looks at the slower things: the character,
/// the route, the way there, the trail.
pub const SLOW_EVERY_MS: u64 = 1_000;
/// Trail points in one message, and kept of one partner.
pub const TRAIL_PART: usize = 2_000;
pub const TRAIL_MAX: usize = 200_000;
/// Milliseconds between two comparisons of the shared route.
const SUM_EVERY_MS: u64 = 10_000;
/// Points of a laid way taken in.
const WAY_MAX: usize = 20_000;
/// Pixels a map point may lie on: every map's image is smaller.
const PIXEL_MAX: f32 = 20_000.0;

/// Someone in the session, as the carrier sees them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Peer {
    /// What the carrier addresses them by. Never logged, nor given to
    /// the page.
    pub id: u64,
    /// Surely a partner: not an invader, and not merely unknown.
    pub friend: bool,
}

pub trait Carrier {
    /// The others in the session, without the player.
    fn peers(&mut self) -> Vec<Peer>;
    /// `sure`: must arrive, and in order. Otherwise it may be lost.
    fn send(&mut self, to: u64, bytes: &[u8], sure: bool);
    /// What came in since the last call, with its sender.
    fn receive(&mut self) -> Vec<(u64, Vec<u8>)>;
}

/// Where a player is, on the map's image.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub map: MapName,
    pub x: f32,
    pub y: f32,
    /// False: the last place on a map, the player is in a dungeon.
    pub live: bool,
    /// Where they look, in degrees from north, when it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<f32>,
}

impl Place {
    fn sound(&self) -> bool {
        let on = |v: f32| v.is_finite() && (0.0..=PIXEL_MAX).contains(&v);
        on(self.x)
            && on(self.y)
            && self
                .heading
                .is_none_or(|h| h.is_finite() && h.abs() <= 360.0)
    }
}

fn on_map(p: &[f32; 2]) -> bool {
    p.iter()
        .all(|v| v.is_finite() && (0.0..=PIXEL_MAX).contains(v))
}

/// The character, as far as a partner may care.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct About {
    #[serde(default)]
    pub level: Option<u32>,
    /// Health now, in hundredths of the full one.
    #[serde(default)]
    pub health: Option<u8>,
}

/// The route followed, and the way laid to its next waypoint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Followed {
    pub file: RouteFile,
    /// The waypoint gone to now.
    #[serde(default)]
    pub next: Option<u32>,
    /// It is the one shared with the partner told of it.
    #[serde(default)]
    pub together: bool,
    /// Its id on this side; not told.
    #[serde(skip)]
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Way {
    pub map: MapName,
    pub points: Vec<[f32; 2]>,
}

/// A trail in pieces: between two the partner was moved, not walking.
pub type Pieces = Vec<Vec<[f32; 2]>>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
enum Message {
    /// First, and again until the other side answers. `answer`: the
    /// sender has heard the receiver.
    Hello {
        protocol: u32,
        version: String,
        name: String,
        answer: bool,
    },
    Place {
        /// Counts up, so a late one never moves the partner back.
        n: u64,
        #[serde(default)]
        place: Option<Place>,
    },
    About {
        about: About,
    },
    /// The whole route on every change; none: no route is followed.
    Route {
        #[serde(default)]
        route: Option<serde_json::Value>,
    },
    Way {
        #[serde(default)]
        way: Option<Way>,
    },
    /// More of the trail. A first piece that begins where the last one
    /// ended goes on with it.
    Trail {
        map: MapName,
        /// The first part: what was sent before is void.
        first: bool,
        pieces: Pieces,
    },
    /// Whether the player wants one route together with this partner.
    Together {
        on: bool,
    },
    /// Stops of the shared route, as they are now.
    Stops {
        stops: Vec<Stop>,
    },
    /// The stops of it the player has reached.
    Reached {
        stops: Vec<Stamp>,
    },
    /// The shared route's sum: another one here means something was lost.
    Sum {
        sum: u64,
    },
    /// The player stopped sharing.
    Bye,
    /// Of a later version of the mod: passed over.
    #[serde(other)]
    Unknown,
}

/// A partner as the page draws them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Partner {
    /// Counts up from 1 within the game's run; says nothing of who it is.
    pub key: u32,
    pub name: String,
    pub version: String,
    /// They have a newer mod whose data this one cannot read.
    pub newer: bool,
    pub place: Option<Place>,
    /// Nothing was heard for a while.
    pub quiet: bool,
    #[serde(default)]
    pub about: About,
    /// Count up when the route (or its way) and the trail change: the
    /// page then asks for them ([`Link::more`]).
    #[serde(default)]
    pub route_rev: u32,
    #[serde(default)]
    pub trail_rev: u32,
    /// The route followed together.
    #[serde(default)]
    pub together: Shown,
}

/// The larger things of a partner, asked for one at a time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct More {
    pub route: Option<Followed>,
    pub way: Option<Way>,
    pub trail: BTreeMap<MapName, Pieces>,
}

struct Known {
    shown: Partner,
    greeted_ms: Option<u64>,
    heard_ms: u64,
    /// They have heard us.
    answered: bool,
    /// They said hello in a protocol this mod reads.
    speaks: bool,
    last_place: u64,
    second: u64,
    in_second: u32,
    more: More,
    trail_points: usize,
    told: Told,
    /// The shared route, from its file; None until the partner speaks.
    pair: Option<Pair>,
    theirs: bool,
    stops: Vec<Stop>,
    reached: Vec<Stamp>,
    /// Their sum, not compared yet.
    sum: Option<u64>,
}

/// What a partner was told last of the slower things.
#[derive(Default)]
struct Told {
    about: Option<About>,
    route: Option<Option<Followed>>,
    way: Option<Option<Way>>,
    /// The time of the last trail point sent, on each map.
    trail: BTreeMap<MapName, u64>,
    trail_begun: bool,
    together: Option<bool>,
    stops: BTreeMap<Stamp, (Stamp, Stamp)>,
    reached: Vec<Stamp>,
    sum_ms: u64,
}

/// Trail points as the logbook keeps them: time (ms), x, y.
pub type Walked = Vec<Vec<(u64, f32, f32)>>;

/// What the player shares of themselves this moment.
#[derive(Clone, Default)]
pub struct Own<'a> {
    pub name: String,
    pub place: Option<Place>,
    pub about: About,
    pub route: Option<Followed>,
    pub way: Option<Way>,
    /// The trail on a map from a time on (that point too).
    pub trail: Option<&'a dyn Fn(MapName, u64) -> Walked>,
}

pub struct Link {
    version: String,
    known: BTreeMap<u64, Known>,
    /// Keys given out: who leaves and returns keeps theirs (and with it
    /// their colour).
    keys: BTreeMap<u64, u32>,
    sent_place: Option<(u64, Option<Place>)>,
    n: u64,
    sharing: bool,
    slow_ms: Option<u64>,
    /// The page preview's partners have this.
    pub pretended: Option<More>,
}

impl Default for Link {
    fn default() -> Self {
        Link::new(crate::profile::VERSION)
    }
}

impl Link {
    pub fn new(version: &str) -> Self {
        Link {
            version: version.into(),
            known: BTreeMap::new(),
            keys: BTreeMap::new(),
            sent_place: None,
            n: 0,
            sharing: false,
            slow_ms: None,
            pretended: None,
        }
    }

    /// Whether anybody listens: only then is the rest of [`Own`] needed.
    pub fn heard(&self) -> bool {
        self.known.values().any(|k| k.speaks)
    }

    /// Whether [`Link::step`] at `now_ms` looks at the slower things.
    pub fn slow_due(&self, now_ms: u64) -> bool {
        self.heard() && (self.slow_ms).is_none_or(|t| now_ms.saturating_sub(t) >= SLOW_EVERY_MS)
    }

    /// The larger things of the partner `key`.
    pub fn more(&self, key: u32) -> Option<&More> {
        (self.known.values())
            .find(|k| k.shown.key == key)
            .map(|k| &k.more)
            .or(self.pretended.as_ref())
    }

    /// One step, a few times a second. Returns whether the partners as
    /// the page shows them changed.
    pub fn step(&mut self, c: &mut dyn Carrier, own: &Own<'_>, share: bool, now_ms: u64) -> bool {
        let before = self.partners();
        let friends: Vec<u64> = (c.peers().into_iter())
            .filter(|p| p.friend)
            .map(|p| p.id)
            .take(PARTNERS_MAX)
            .collect();
        // Read even when nothing is shared, so that nothing piles up.
        let came = c.receive();
        if self.sharing && !share {
            for id in &friends {
                send(c, *id, &Message::Bye, true);
            }
        }
        self.sharing = share;
        if !share {
            self.known.clear();
            self.sent_place = None;
            return before != self.partners();
        }
        self.known.retain(|id, _| friends.contains(id));
        for &id in &friends {
            self.meet(id, now_ms);
        }
        for (id, bytes) in came {
            self.take(id, &bytes, now_ms);
        }
        self.greet(c, own, now_ms);
        self.tell_place(c, own, now_ms);
        if self.slow_due(now_ms) {
            self.slow_ms = Some(now_ms);
            for (id, k) in self.known.iter_mut().filter(|(_, k)| k.speaks) {
                let shared = k.pair.as_ref().and_then(Pair::route);
                k.told.tell(c, *id, own, shared);
            }
        }
        for k in self.known.values_mut() {
            k.shown.quiet = now_ms.saturating_sub(k.heard_ms) > QUIET_MS;
        }
        before != self.partners()
    }

    /// The routes followed together, after each [`Link::step`]: the
    /// player's edits go out, the partners' come into the store. True when
    /// the store's data changed.
    pub fn together(&mut self, c: &mut dyn Carrier, store: &mut Store, now_ms: u64) -> bool {
        let mut changed = false;
        for (&id, k) in self.known.iter_mut().filter(|(_, k)| k.speaks) {
            if k.pair.is_none() {
                k.pair = Pair::open(&store.dir().join("coop"), id);
            }
            let Some(pair) = k.pair.as_mut() else {
                continue;
            };
            if pair.on() && k.theirs {
                let came = std::mem::take(&mut k.stops);
                changed |= pair.sync(store, &k.shown.name, came, now_ms);
            }
            // After the look at the store: the route deleted switches off.
            if k.told.together != Some(pair.on()) {
                k.told.together = Some(pair.on());
                send(c, id, &Message::Together { on: pair.on() }, true);
            }
            if pair.on() && k.theirs {
                let sum = pair.sum();
                if k.sum.take().is_some_and(|theirs| theirs != sum)
                    && pair.news(&mut k.told.stops.clone()).is_empty()
                {
                    k.told.stops.clear();
                }
                for stops in pair.news(&mut k.told.stops) {
                    send(c, id, &Message::Stops { stops }, true);
                }
                let reached = pair.reached(store);
                if k.told.reached != reached {
                    k.told.reached = reached.clone();
                    send(c, id, &Message::Reached { stops: reached }, true);
                }
                if now_ms.saturating_sub(k.told.sum_ms) >= SUM_EVERY_MS {
                    k.told.sum_ms = now_ms;
                    send(c, id, &Message::Sum { sum }, true);
                }
            }
            k.shown.together = pair.shown(k.theirs, &k.reached);
        }
        changed
    }

    /// The switch for one route together with the partner `key`.
    pub fn switch_together(&mut self, key: u32, on: bool, store: &Store) -> Result<(), String> {
        let k = (self.known.values_mut()).find(|k| k.speaks && k.shown.key == key);
        let (pair, theirs) = k
            .and_then(|k| Some((k.pair.as_mut()?, k.theirs)))
            .ok_or("this partner is not in the session")?;
        pair.switch(on, theirs, store)
    }

    /// Takes back a change of the partner `key` with the next step.
    pub fn undo(&mut self, key: u32, note: u32) -> bool {
        (self.known.values_mut())
            .find(|k| k.shown.key == key)
            .and_then(|k| k.pair.as_mut())
            .is_some_and(|p| p.ask_undo(note))
    }

    /// The partners who have our mod, in the order they were met.
    pub fn partners(&self) -> Vec<Partner> {
        let mut all: Vec<_> = (self.known.values())
            .filter(|k| k.speaks || k.shown.newer)
            .map(|k| k.shown.clone())
            .collect();
        all.sort_by_key(|p| p.key);
        all
    }

    fn meet(&mut self, id: u64, now_ms: u64) {
        let next = self.keys.len() as u32 + 1;
        let key = *self.keys.entry(id).or_insert(next);
        self.known.entry(id).or_insert_with(|| Known {
            shown: Partner {
                key,
                name: String::new(),
                version: String::new(),
                newer: false,
                place: None,
                quiet: false,
                about: About::default(),
                route_rev: 0,
                trail_rev: 0,
                together: Shown::default(),
            },
            greeted_ms: None,
            heard_ms: now_ms,
            answered: false,
            speaks: false,
            last_place: 0,
            second: 0,
            in_second: 0,
            more: More::default(),
            trail_points: 0,
            told: Told::default(),
            pair: None,
            theirs: false,
            stops: Vec::new(),
            reached: Vec::new(),
            sum: None,
        });
    }

    fn take(&mut self, id: u64, bytes: &[u8], now_ms: u64) {
        // Not a friend in the session: not read.
        let Some(k) = self.known.get_mut(&id) else {
            return;
        };
        if k.second != now_ms / 1000 {
            (k.second, k.in_second) = (now_ms / 1000, 0);
        }
        k.in_second += 1;
        if k.in_second > MESSAGES_A_SECOND || bytes.len() > MESSAGE_MAX {
            return;
        }
        let Ok(message) = serde_json::from_slice::<Message>(bytes) else {
            return;
        };
        k.heard_ms = now_ms;
        match message {
            Message::Hello {
                protocol,
                version,
                name,
                answer,
            } => {
                k.shown.name = clean(&name);
                k.shown.version = clean(&version);
                k.shown.newer = protocol > PROTOCOL;
                k.speaks = protocol == PROTOCOL;
                k.answered = answer;
                if !answer {
                    // They have not heard us yet, or started anew.
                    (k.greeted_ms, k.last_place) = (None, 0);
                    (k.told, self.slow_ms) = (Told::default(), None);
                    (k.theirs, k.reached) = (false, Vec::new());
                    self.sent_place = None;
                }
            }
            Message::Place { n, place } if k.speaks && n > k.last_place => {
                if place.is_none_or(|p| p.sound()) {
                    (k.last_place, k.shown.place) = (n, place);
                }
            }
            Message::About { about } if k.speaks => {
                k.shown.about = About {
                    level: about.level.filter(|l| (1..=9_999).contains(l)),
                    health: about.health.filter(|h| *h <= 100),
                };
            }
            Message::Route { route } if k.speaks => {
                // Checked as an imported file is; a bad one is no route.
                k.more.route = route.and_then(|v| {
                    let next = v.get("next").and_then(|n| n.as_u64());
                    let file = Store::parse_route_file(&v.get("file")?.to_string()).ok()?;
                    let next = next.and_then(|n| u32::try_from(n).ok());
                    let next = next.filter(|n| file.waypoints.iter().any(|w| w.id == *n));
                    let together = v.get("together").and_then(|t| t.as_bool());
                    Some(Followed {
                        file,
                        next,
                        together: together.unwrap_or(false),
                        id: String::new(),
                    })
                });
                k.shown.route_rev += 1;
            }
            Message::Way { way } if k.speaks => {
                k.more.way =
                    way.filter(|w| w.points.len() <= WAY_MAX && w.points.iter().all(on_map));
                k.shown.route_rev += 1;
            }
            Message::Trail { map, first, pieces } if k.speaks => {
                if first {
                    (k.more.trail, k.trail_points) = (BTreeMap::new(), 0);
                }
                let points: usize = pieces.iter().map(Vec::len).sum();
                let sound = pieces.iter().flatten().all(on_map);
                if sound && k.trail_points + points <= TRAIL_MAX {
                    k.trail_points += points;
                    let all = k.more.trail.entry(map).or_default();
                    for piece in pieces.into_iter().filter(|p| !p.is_empty()) {
                        match all.last_mut().filter(|l| l.last() == piece.first()) {
                            Some(last) => last.extend(&piece[1..]),
                            None => all.push(piece),
                        }
                    }
                }
                k.shown.trail_rev += 1;
            }
            Message::Together { on } if k.speaks => {
                if on && !k.theirs {
                    // They may have nothing of it yet.
                    (k.told.stops, k.told.reached) = (BTreeMap::new(), Vec::new());
                }
                k.theirs = on;
            }
            // Only once both want it.
            Message::Stops { stops }
                if k.speaks && k.theirs && k.pair.as_ref().is_some_and(Pair::on) =>
            {
                for s in &stops {
                    k.told.stops.insert(s.id, (s.at, s.moved));
                }
                k.stops.extend(stops);
            }
            Message::Reached { stops } if k.speaks => k.reached = stops,
            Message::Sum { sum } if k.speaks => k.sum = Some(sum),
            Message::Bye => {
                (k.theirs, k.stops, k.reached) = (false, Vec::new(), Vec::new());
                (k.speaks, k.answered, k.shown.place) = (false, false, None);
                (k.more, k.trail_points, k.told) = (More::default(), 0, Told::default());
            }
            _ => {}
        }
    }

    fn greet(&mut self, c: &mut dyn Carrier, own: &Own<'_>, now_ms: u64) {
        for (id, k) in &mut self.known {
            let due = k
                .greeted_ms
                .is_none_or(|t| !k.answered && now_ms.saturating_sub(t) >= HELLO_EVERY_MS);
            if due {
                k.greeted_ms = Some(now_ms);
                let hello = Message::Hello {
                    protocol: PROTOCOL,
                    version: self.version.clone(),
                    name: clean(&own.name),
                    answer: k.speaks,
                };
                send(c, *id, &hello, true);
            }
        }
    }

    fn tell_place(&mut self, c: &mut dyn Carrier, own: &Own<'_>, now_ms: u64) {
        // Standing still is told now and then too: it says "still here".
        let due = self.sent_place.as_ref().is_none_or(|(t, p)| {
            let ago = now_ms.saturating_sub(*t);
            ago >= QUIET_MS / 3 || (*p != own.place && ago >= PLACE_EVERY_MS)
        });
        if !due || !self.known.values().any(|k| k.speaks) {
            return;
        }
        self.n += 1;
        self.sent_place = Some((now_ms, own.place));
        let place = Message::Place {
            n: self.n,
            place: own.place,
        };
        for (id, _) in self.known.iter().filter(|(_, k)| k.speaks) {
            send(c, *id, &place, false);
        }
    }
}

impl Told {
    /// Tells `to` what changed since they were told last.
    fn tell(&mut self, c: &mut dyn Carrier, to: u64, own: &Own<'_>, shared: Option<&str>) {
        if self.about != Some(own.about) {
            self.about = Some(own.about);
            send(c, to, &Message::About { about: own.about }, true);
        }
        let mut followed = own.route.clone();
        if let Some(r) = &mut followed {
            r.together = shared == Some(r.id.as_str());
        }
        if self.route.as_ref() != Some(&followed) {
            let route = (followed.as_ref()).and_then(|r| serde_json::to_value(r).ok());
            self.route = Some(followed);
            send(c, to, &Message::Route { route }, true);
        }
        if self.way.as_ref() != Some(&own.way) {
            self.way = Some(own.way.clone());
            let way = own.way.clone();
            send(c, to, &Message::Way { way }, true);
        }
        let Some(trail) = own.trail else {
            return;
        };
        for map in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
            let from = self.trail.get(&map).copied();
            let (mut pieces, mut room, mut last) = (Pieces::new(), TRAIL_PART, from);
            for piece in trail(map, from.unwrap_or(0)) {
                let part: Vec<_> = piece.into_iter().take(room).collect();
                room -= part.len();
                last = part.last().map(|p| p.0).or(last);
                pieces.push(part.into_iter().map(|(_, x, y)| [x, y]).collect());
                if room == 0 {
                    break;
                }
            }
            // The last point sent comes again, so that the next goes on.
            if last != from {
                self.trail.extend(last.map(|t| (map, t)));
                let first = !std::mem::replace(&mut self.trail_begun, true);
                send(c, to, &Message::Trail { map, first, pieces }, true);
            }
        }
    }
}

fn send(c: &mut dyn Carrier, to: u64, message: &Message, sure: bool) {
    if let Ok(bytes) = serde_json::to_vec(message)
        && bytes.len() <= MESSAGE_MAX
    {
        c.send(to, &bytes, sure);
    }
}

/// A text from outside, fit to be shown: one line, no control or
/// direction characters, not too long.
fn clean(text: &str) -> String {
    let odd = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    let kept: String = text.chars().filter(|&c| !odd(c)).take(NAME_MAX).collect();
    kept.trim().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    type Mail = Rc<RefCell<Vec<(u64, u64, Vec<u8>, bool)>>>;

    /// One end of a pretended session: (to, from, bytes, sure).
    struct End {
        me: u64,
        peers: Vec<Peer>,
        mail: Mail,
    }

    impl Carrier for End {
        fn peers(&mut self) -> Vec<Peer> {
            self.peers.clone()
        }
        fn send(&mut self, to: u64, bytes: &[u8], sure: bool) {
            self.mail
                .borrow_mut()
                .push((to, self.me, bytes.into(), sure));
        }
        fn receive(&mut self) -> Vec<(u64, Vec<u8>)> {
            let mut mail = self.mail.borrow_mut();
            let (mine, rest) = mail.drain(..).partition(|m| m.0 == self.me);
            *mail = rest;
            let mine: Vec<(u64, u64, Vec<u8>, bool)> = mine;
            mine.into_iter().map(|m| (m.1, m.2)).collect()
        }
    }

    const A: u64 = 7_001;
    const B: u64 = 7_002;

    fn pair() -> (End, End) {
        let mail = Mail::default();
        let end = |me, other| End {
            me,
            peers: vec![Peer {
                id: other,
                friend: true,
            }],
            mail: mail.clone(),
        };
        (end(A, B), end(B, A))
    }

    fn own(name: &str, x: f32) -> Own<'static> {
        Own {
            name: name.into(),
            place: Some(Place {
                map: MapName::default(),
                x,
                y: 50.0,
                live: true,
                heading: Some(90.0),
            }),
            ..Own::default()
        }
    }

    /// Both ends, four steps a second, from `from` for `ms`.
    fn run(
        a: (&mut Link, &mut End, &Own<'_>),
        b: (&mut Link, &mut End, &Own<'_>),
        from: u64,
        ms: u64,
    ) {
        for t in (from..from + ms).step_by(250) {
            a.0.step(a.1, a.2, true, t);
            b.0.step(b.1, b.2, true, t);
        }
    }

    #[test]
    fn two_partners_see_each_other() {
        let (mut ea, mut eb) = pair();
        let (mut a, mut b) = (Link::new("0.5.9"), Link::new("0.5.9"));
        run(
            (&mut a, &mut ea, &own("Ada", 10.0)),
            (&mut b, &mut eb, &own("Bo", 20.0)),
            0,
            2_000,
        );
        let (seen, back) = (&a.partners()[0], &b.partners()[0]);
        assert_eq!((seen.name.as_str(), seen.place.unwrap().x), ("Bo", 20.0));
        assert_eq!((back.name.as_str(), back.place.unwrap().x), ("Ada", 10.0));
        // Who it is never reaches the page.
        assert!(!serde_json::to_string(seen).unwrap().contains("7002"));
        // Once greeted, only places go on.
        ea.mail.borrow_mut().clear();
        run(
            (&mut a, &mut ea, &own("Ada", 11.0)),
            (&mut b, &mut eb, &own("Bo", 20.0)),
            2_000,
            20_000,
        );
        assert_eq!(b.partners()[0].place.unwrap().x, 11.0);
        assert!(!a.partners()[0].quiet && !b.partners()[0].quiet);
    }

    #[test]
    fn an_invader_gets_nothing_and_is_not_read() {
        let (mut ea, mut eb) = pair();
        ea.peers[0].friend = false;
        let (mut a, mut b) = (Link::new("0.5.9"), Link::new("0.5.9"));
        for t in (0..20_000).step_by(250) {
            a.step(&mut ea, &own("Ada", 10.0), true, t);
            assert!(ea.mail.borrow().iter().all(|m| m.1 != A));
            b.step(&mut eb, &own("Bo", 20.0), true, t);
        }
        assert!(a.partners().is_empty() && b.partners().is_empty());
    }

    #[test]
    fn switched_off_nothing_is_sent_and_the_partner_goes() {
        let (mut ea, mut eb) = pair();
        let (mut a, mut b) = (Link::new("0.5.9"), Link::new("0.5.9"));
        let (oa, ob) = (own("Ada", 10.0), own("Bo", 20.0));
        run((&mut a, &mut ea, &oa), (&mut b, &mut eb, &ob), 0, 2_000);
        assert!(a.step(&mut ea, &oa, false, 2_000));
        assert!(a.partners().is_empty());
        b.step(&mut eb, &ob, true, 2_000);
        assert!(b.partners().is_empty());
        ea.mail.borrow_mut().clear();
        a.step(&mut ea, &oa, false, 9_000);
        assert!(ea.mail.borrow().is_empty());
        // On again: both are back, with the key they had.
        run(
            (&mut a, &mut ea, &oa),
            (&mut b, &mut eb, &ob),
            10_000,
            7_000,
        );
        assert_eq!((a.partners()[0].key, b.partners()[0].key), (1, 1));
        assert!(a.partners()[0].place.is_some() && b.partners()[0].place.is_some());
    }

    #[test]
    fn who_starts_the_game_anew_is_met_anew() {
        let (mut ea, mut eb) = pair();
        let (mut a, mut b) = (Link::new("0.5.9"), Link::new("0.5.9"));
        let (oa, ob) = (own("Ada", 10.0), own("Bo", 20.0));
        run((&mut a, &mut ea, &oa), (&mut b, &mut eb, &ob), 0, 30_000);
        let mut b = Link::new("0.5.9");
        run(
            (&mut a, &mut ea, &oa),
            (&mut b, &mut eb, &own("Bo", 33.0)),
            30_000,
            2_000,
        );
        assert_eq!(a.partners()[0].place.unwrap().x, 33.0);
        assert_eq!(b.partners()[0].place.unwrap().x, 10.0);
    }

    #[test]
    fn silence_is_shown_and_leaving_removes() {
        let (mut ea, mut eb) = pair();
        let (mut a, mut b) = (Link::new("0.5.9"), Link::new("0.5.9"));
        let (oa, ob) = (own("Ada", 10.0), own("Bo", 20.0));
        run((&mut a, &mut ea, &oa), (&mut b, &mut eb, &ob), 0, 2_000);
        assert!(a.step(&mut ea, &oa, true, 2_000 + QUIET_MS + 1_000));
        assert!(a.partners()[0].quiet);
        ea.peers.clear();
        assert!(a.step(&mut ea, &oa, true, 14_000));
        assert!(a.partners().is_empty());
    }

    #[test]
    fn foreign_bytes_do_no_harm() {
        let (mut ea, mut eb) = pair();
        let (mut a, mut b) = (Link::new("0.5.9"), Link::new("0.5.9"));
        let (oa, ob) = (own("Ada", 10.0), own("Bo", 20.0));
        run((&mut a, &mut ea, &oa), (&mut b, &mut eb, &ob), 0, 2_000);
        let good = a.partners();
        let map = serde_json::to_string(&MapName::default()).unwrap();
        let bad = [
            "".into(),
            "{".into(),
            "[1,2]".into(),
            r#"{"is":"dance","n":1}"#.into(),
            format!(r#"{{"is":"place","n":999,"place":{{"map":{map},"x":-5,"y":1,"live":true}}}}"#),
            format!(
                r#"{{"is":"place","n":999,"place":{{"map":{map},"x":1e30,"y":1,"live":true}}}}"#
            ),
            r#"{"is":"place","n":999,"place":{"map":"moon","x":1,"y":1,"live":true}}"#.into(),
            // Late: older than what is shown.
            format!(r#"{{"is":"place","n":1,"place":{{"map":{map},"x":1,"y":1,"live":true}}}}"#),
            " ".repeat(MESSAGE_MAX + 1),
        ];
        for text in &bad {
            eb.send(A, text.as_bytes(), true);
        }
        a.step(&mut ea, &oa, true, 5_000);
        assert_eq!(a.partners(), good);
        // A flood: only so many are read in a second.
        for n in 0..1_000u64 {
            let text = format!(r#"{{"is":"place","n":{},"place":null}}"#, 5_000 + n);
            eb.send(A, text.as_bytes(), false);
        }
        a.step(&mut ea, &oa, true, 6_000);
        assert_eq!(a.known[&B].last_place, 5_000 + MESSAGES_A_SECOND as u64 - 1);
    }

    #[test]
    fn names_are_cleaned_and_a_newer_mod_is_told() {
        assert_eq!(clean("  Bo\n\u{202e}<b>\u{0}  "), "Bo<b>");
        assert_eq!(clean(&"x".repeat(500)).len(), NAME_MAX);
        let (mut ea, mut eb) = pair();
        let mut a = Link::new("0.5.9");
        a.step(&mut ea, &own("Ada", 10.0), true, 0);
        let hello =
            r#"{"is":"hello","protocol":9,"version":"2.0.0","name":"Bo","answer":true,"more":[1]}"#;
        eb.send(A, hello.as_bytes(), true);
        ea.mail.borrow_mut().retain(|m| m.0 == A);
        assert!(a.step(&mut ea, &own("Ada", 10.0), true, 250));
        assert!(a.partners()[0].newer);
        // No places to someone who speaks another language.
        a.step(&mut ea, &own("Ada", 12.0), true, 4_000);
        assert!(
            ea.mail
                .borrow()
                .iter()
                .all(|m| !m.2.starts_with(br#"{"is":"place"#))
        );
    }

    fn route(n: u32) -> Followed {
        let points: Vec<_> = (1..=n)
            .map(|i| serde_json::json!({"id": i, "name": format!("Stop {i}"), "x": 100.0 + i as f32, "y": 50.0}))
            .collect();
        let file = serde_json::json!({"format": crate::store::ROUTE_FORMAT, "version": 1,
            "name": "Together", "waypoints": points});
        Followed {
            file: Store::parse_route_file(&file.to_string()).unwrap(),
            next: Some(2),
            together: false,
            id: "mine".into(),
        }
    }

    #[test]
    fn character_route_and_way_arrive_and_change() {
        let (mut ea, mut eb) = pair();
        let (mut a, mut b) = (Link::new("0.5.9"), Link::new("0.5.9"));
        let mut oa = own("Ada", 10.0);
        oa.about = About {
            level: Some(120),
            health: Some(40),
        };
        // The longest route there may be fits one message.
        oa.route = Some(route(crate::store::MAX_WAYPOINTS as u32));
        oa.way = Some(Way {
            map: MapName::Overworld,
            points: vec![[1.0, 2.0], [3.0, 4.0]],
        });
        let ob = own("Bo", 20.0);
        run((&mut a, &mut ea, &oa), (&mut b, &mut eb, &ob), 0, 4_000);
        let seen = b.partners().remove(0);
        assert_eq!(seen.about, oa.about);
        let more = b.more(seen.key).unwrap();
        let mut told = oa.route.clone().unwrap();
        told.id.clear();
        assert_eq!((&more.route, &more.way), (&Some(told), &oa.way));
        // Nothing changed: nothing of it is sent again.
        run((&mut a, &mut ea, &oa), (&mut b, &mut eb, &ob), 4_000, 8_000);
        assert_eq!(b.partners()[0].route_rev, seen.route_rev);
        (oa.route, oa.way) = (None, None);
        run(
            (&mut a, &mut ea, &oa),
            (&mut b, &mut eb, &ob),
            12_000,
            3_000,
        );
        let more = b.more(seen.key).unwrap();
        assert!(more.route.is_none() && more.way.is_none());
        assert!(b.partners()[0].route_rev > seen.route_rev);
    }

    #[test]
    fn the_trail_comes_in_parts_and_goes_on() {
        let (mut ea, mut eb) = pair();
        let (mut a, mut b) = (Link::new("0.5.9"), Link::new("0.5.9"));
        let walked = RefCell::new(vec![
            (0..5_000u64)
                .map(|t| (t + 1, t as f32, 7.0))
                .collect::<Vec<_>>(),
            vec![(9_000, 1.0, 1.0), (9_001, 2.0, 1.0)],
        ]);
        let trail = |map: MapName, from: u64| -> Walked {
            if map != MapName::Overworld {
                return Walked::new();
            }
            (walked.borrow().iter())
                .map(|p| p.iter().filter(|q| q.0 >= from).copied().collect())
                .filter(|p: &Vec<_>| !p.is_empty())
                .collect()
        };
        let mut oa = own("Ada", 10.0);
        oa.trail = Some(&trail);
        let ob = own("Bo", 20.0);
        let same = |b: &Link| {
            let got = &b.more(1).unwrap().trail[&MapName::Overworld];
            let want: Pieces = (walked.borrow().iter())
                .map(|p| p.iter().map(|q| [q.1, q.2]).collect())
                .collect();
            assert_eq!(got, &want);
        };
        run((&mut a, &mut ea, &oa), (&mut b, &mut eb, &ob), 0, 8_000);
        same(&b);
        let rev = b.partners()[0].trail_rev;
        run((&mut a, &mut ea, &oa), (&mut b, &mut eb, &ob), 8_000, 5_000);
        assert_eq!(b.partners()[0].trail_rev, rev, "nothing new, nothing sent");
        walked.borrow_mut()[1].push((9_500, 3.0, 1.0));
        walked.borrow_mut().push(vec![(9_900, 50.0, 60.0)]);
        run(
            (&mut a, &mut ea, &oa),
            (&mut b, &mut eb, &ob),
            13_000,
            3_000,
        );
        same(&b);
        // Bo's game starts anew: the whole trail once more, not twice.
        let mut b = Link::new("0.5.9");
        run(
            (&mut a, &mut ea, &oa),
            (&mut b, &mut eb, &ob),
            20_000,
            8_000,
        );
        same(&b);
    }

    #[test]
    fn a_bad_route_or_trail_is_not_shown() {
        let (mut ea, mut eb) = pair();
        let (mut a, mut b) = (Link::new("0.5.9"), Link::new("0.5.9"));
        let (oa, ob) = (own("Ada", 10.0), own("Bo", 20.0));
        run((&mut a, &mut ea, &oa), (&mut b, &mut eb, &ob), 0, 2_000);
        for text in [
            r#"{"is":"route","route":{"file":{"format":"else"}}}"#,
            r#"{"is":"route","route":7}"#,
            r#"{"is":"way","way":{"map":"overworld","points":[[1,1e20]]}}"#,
            r#"{"is":"trail","map":"overworld","first":true,"pieces":[[[1,-9]]]}"#,
            r#"{"is":"about","about":{"level":4000000,"health":250}}"#,
        ] {
            eb.send(A, text.as_bytes(), true);
        }
        a.step(&mut ea, &oa, true, 3_000);
        let more = a.more(1).unwrap();
        assert!(more.route.is_none() && more.way.is_none());
        assert!(more.trail.values().all(|p| p.is_empty()));
        assert_eq!(a.partners()[0].about, About::default());
        // Too much of it: the rest is left out.
        let part = format!(
            r#"{{"is":"trail","map":"overworld","first":false,"pieces":[[{}]]}}"#,
            vec!["[1,1]"; 30_000].join(",")
        );
        for _ in 0..20 {
            eb.send(A, part.as_bytes(), true);
        }
        a.step(&mut ea, &oa, true, 4_000);
        assert!(a.known[&B].trail_points <= TRAIL_MAX);
    }

    /// Both links with their stores, `ms` long; the mail from A to B is
    /// lost while `lost`.
    fn walk(
        ends: &mut (End, End),
        links: &mut (Link, Link),
        stores: &mut (Store, Store),
        now: &mut u64,
        ms: u64,
        lost: bool,
    ) {
        let end = *now + ms;
        while *now < end {
            links.0.step(&mut ends.0, &own("Ada", 1.0), true, *now);
            links.0.together(&mut ends.0, &mut stores.0, *now);
            if lost {
                ends.0.mail.borrow_mut().retain(|m| m.0 != B);
            }
            links.1.step(&mut ends.1, &own("Bo", 2.0), true, *now);
            links.1.together(&mut ends.1, &mut stores.1, *now);
            *now += 125;
        }
    }

    #[test]
    fn one_route_is_followed_together_once_both_want_it() {
        let dir = std::env::temp_dir().join(format!("codex-coop-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let open = |n: &str| {
            std::fs::create_dir_all(dir.join(n)).unwrap();
            Store::open(&dir.join(n))
        };
        let mut stores = (open("a"), open("b"));
        let mut new = crate::store::NewRoute::named("Mine");
        new.waypoints = route(3).file.waypoints;
        let mine = stores.0.create_route(&new).unwrap().id;
        stores.0.set_active(Some(&mine)).unwrap();
        let mut ends = pair();
        let mut links = (Link::new("0.5.9"), Link::new("0.5.9"));
        let mut now = 0;
        walk(&mut ends, &mut links, &mut stores, &mut now, 2_000, false);
        links.0.switch_together(1, true, &stores.0).unwrap();
        walk(&mut ends, &mut links, &mut stores, &mut now, 2_000, false);
        // One alone: nothing of it at the other, who is told.
        let seen = links.1.partners().remove(0).together;
        assert!(seen.theirs && !seen.on && seen.route.is_none());
        assert_eq!(stores.1.view().routes.len(), 0);
        links.1.switch_together(1, true, &stores.1).unwrap();
        walk(&mut ends, &mut links, &mut stores, &mut now, 2_000, false);
        let ids = |l: &(Link, Link)| {
            let of = |l: &Link| l.partners().remove(0).together.route.unwrap();
            (of(&l.0), of(&l.1))
        };
        let (a, b) = ids(&links);
        assert_eq!(
            (a.as_str(), b.as_str()),
            ("together-with-bo", "together-with-ada")
        );
        let count = |s: &Store, id: &str| s.route_file(id).unwrap().1.waypoints.len();
        assert_eq!((count(&stores.0, &a), count(&stores.1, &b)), (3, 3));
        // An edit is lost on its way: the sums differ, and it is made up.
        let mut waypoints = stores.0.route_file(&a).unwrap().1.waypoints;
        waypoints.pop();
        stores.0.put_waypoints(&a, waypoints).unwrap();
        walk(&mut ends, &mut links, &mut stores, &mut now, 500, true);
        assert_eq!((count(&stores.0, &a), count(&stores.1, &b)), (2, 3));
        walk(&mut ends, &mut links, &mut stores, &mut now, 25_000, false);
        assert_eq!((count(&stores.0, &a), count(&stores.1, &b)), (2, 2));
        // Reached is told; the note can be undone from the other side.
        let first = stores.1.route_file(&b).unwrap().1.waypoints[0].id;
        assert!(stores.1.reach_next(&b, first, 9));
        let note = links.1.partners().remove(0).together.notes.pop().unwrap();
        assert!(links.1.undo(1, note.id));
        walk(&mut ends, &mut links, &mut stores, &mut now, 2_000, false);
        assert_eq!((count(&stores.0, &a), count(&stores.1, &b)), (3, 3));
        assert_eq!(links.0.partners()[0].together.reached.len(), 1);
        // Off on one side: the other's edits stay with them.
        links.1.switch_together(1, false, &stores.1).unwrap();
        walk(&mut ends, &mut links, &mut stores, &mut now, 1_000, false);
        stores.0.put_waypoints(&a, Vec::new()).unwrap();
        walk(&mut ends, &mut links, &mut stores, &mut now, 12_000, false);
        assert_eq!((count(&stores.0, &a), count(&stores.1, &b)), (0, 3));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
