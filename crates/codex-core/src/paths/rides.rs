//! The rides the calculated network leads over and the build's own list of
//! connections (`links.json`) lacks: the sending gate that takes the player
//! out of a small dungeon once its boss is beaten, falls the game itself
//! makes harmless or brings about, warps of a quest or of a trap chest, moving
//! parts of a dungeon that carry the player, a few lifts, and the ledges a
//! lift passes on its way. The list also moves the ends of some lifts of the Realm of Shadow: the build knows a lift by
//! the middle of its platform, on a wide one that is farther from the floor
//! than an end may be from its ground.
//!
//! `rides.tsv` is written by a script from the game's events and the network.
//! It counts only on a map whose calculated network is in; the old network
//! and the path data of a player stay as they are.

use super::{Graph, Link, LinkEnd, LinkKind, MapName, Point};
use crate::ways::actions::Lift;
use crate::ways::{Gate, GateKind};

const TABLE: &str = include_str!("rides.tsv");

struct Row {
    kind: Kind,
    entity: u32,
    from: LinkEnd,
    to: LinkEnd,
    opens: Opens,
    /// What the player does there.
    words: &'static str,
    /// What is said while it is shut.
    shut: &'static str,
    source: &'static str,
    /// What only some kinds have, `name=value` with `;` between.
    more: &'static str,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    /// A connection the build lacks.
    New(LinkKind),
    /// The way from a stop of a lift the build has to a ledge it passes.
    Ledge,
    /// The floors at both ends of a lift the build has.
    Ends,
    /// A lift listed by hand that is none: the network has the ladder. Or a
    /// way down listed without its steps, where the network has them.
    Gone,
    /// Where a connection from another map comes out on this one.
    Lands,
    /// Where a connection to another map really begins on this one.
    Leaves,
    /// Words for a step the network holds, where its own do not say enough.
    Say,
}

#[derive(Clone, PartialEq, Debug)]
enum Opens {
    Always,
    /// Once all of these flags are on.
    Flags(Vec<u32>),
    /// Nobody has read what it waits for: it is pointed at, never taken.
    Unread,
}

fn row(line: &'static str) -> Option<Row> {
    let mut c = line.split('\t');
    let kind = match c.next()? {
        "portal" => Kind::New(LinkKind::Portal),
        "descent" => Kind::New(LinkKind::Descent),
        "warp" => Kind::New(LinkKind::Warp),
        "lift" => Kind::New(LinkKind::Lift),
        "spring" => Kind::New(LinkKind::Spring),
        "ride" => Kind::New(LinkKind::Ride),
        "say" => Kind::Say,
        "lands" => Kind::Lands,
        "leaves" => Kind::Leaves,
        "ledge" => Kind::Ledge,
        "ends" => Kind::Ends,
        "gone" => Kind::Gone,
        _ => return None,
    };
    c.next()?;
    let entity = c.next()?.parse().ok()?;
    let mut end = || {
        let map = MapName::parse(c.next()?)?;
        let mut n = || c.next()?.parse::<f32>().ok();
        let at: Point = [n()?, n()?, n()?];
        Some(LinkEnd { map, at })
    };
    let (from, to) = (end()?, end()?);
    let flags = c.next().unwrap_or_default();
    let unread = c.next().unwrap_or_default();
    let opens = match (flags, unread) {
        (_, "unread") => Opens::Unread,
        ("free" | "", _) => Opens::Always,
        (f, _) => Opens::Flags(
            f.split('+')
                .map(|n| n.parse().ok())
                .collect::<Option<_>>()?,
        ),
    };
    Some(Row {
        kind,
        entity,
        from,
        to,
        opens,
        words: c.next().unwrap_or_default(),
        shut: c.next().unwrap_or_default(),
        source: c.next().unwrap_or_default(),
        more: c.next().unwrap_or_default(),
    })
}

fn rows() -> impl Iterator<Item = Option<Row>> {
    TABLE.lines().filter(|l| !l.starts_with('#')).map(row)
}

impl Row {
    fn more(&self, name: &str) -> Option<&'static str> {
        (self.more.split(';'))
            .filter_map(|m| m.split_once('='))
            .find_map(|(k, v)| (k == name).then_some(v))
    }

    fn numbers<const N: usize>(&self, name: &str) -> Option<[f32; N]> {
        let v: Vec<f32> = (self.more(name)?.split(','))
            .map(|n| n.parse().ok())
            .collect::<Option<_>>()?;
        v.try_into().ok()
    }

    /// The lift's platform, its flags and its levers.
    fn lift(&self) -> Option<Lift> {
        let flag = |name| self.more(name)?.parse().ok();
        Some(Lift {
            platform: flag("platform")?,
            position: flag("position")?,
            moving: flag("moving")?,
            upper: self.numbers("upper"),
            lower: self.numbers("lower"),
            activation: None,
            plate: false,
            step_off: None,
        })
    }

    fn link(&self, kind: LinkKind) -> Link {
        let mut gate = Gate::transition(
            GateKind::Event,
            self.entity,
            self.from.at,
            format!("{} {}, {}", kind.as_str(), self.entity, self.source),
        );
        match &self.opens {
            Opens::Always => gate.free = true,
            Opens::Flags(f) => {
                gate.flags = f.clone();
                gate.every = true;
                gate.text = self.shut.into();
            }
            Opens::Unread => gate.text = self.shut.into(),
        }
        if let Some(lift) = self.lift() {
            gate.kind = GateKind::Lift;
            gate.free = false;
            gate.lift = Some(Box::new(lift));
        }
        let items: Vec<u32> = (self.more("items").unwrap_or_default().split('+'))
            .filter_map(|n| n.parse().ok())
            .collect();
        if let Some((first, also)) = items.split_first() {
            gate.kind = GateKind::Key;
            gate.free = false;
            gate.item = Some(*first);
            gate.also = also.to_vec();
            gate.text = self.shut.into();
        }
        // Where a fight carries the player on: a plan leads through it.
        if self.more("boss").is_some() {
            gate.kind = GateKind::Boss;
        }
        // It leads there no more once one of these is on.
        gate.unless = (self.more("unless").unwrap_or_default().split('+'))
            .filter_map(|n| n.parse().ok())
            .collect();
        // As the build's own springs: open, with Torrent.
        let gate = (kind != LinkKind::Spring).then_some(gate);
        let mut link = Link {
            kind,
            from: self.from,
            to: self.to,
            two_way: self.more("two_way").is_some(),
            needs: self.more("needs").map(Into::into),
            entity: self.entity,
            name: (!self.words.is_empty()).then(|| self.words.into()),
            gate,
            doubtful: self.more("doubtful").is_some(),
        };
        // The build's own links have what they ask for by now, this one not.
        if kind == LinkKind::Spring {
            super::asks::read(std::slice::from_mut(&mut link));
        }
        super::asks::whistle(&mut link);
        link
    }

    fn is_by_hand(&self, l: &Link) -> bool {
        let near = |a: LinkEnd, b: LinkEnd| a.map == b.map && super::dist3(&a.at, &b.at) < 2.;
        matches!(l.kind, LinkKind::Lift | LinkKind::Descent)
            && l.entity == 0
            && ((near(l.from, self.from) && near(l.to, self.to))
                || (near(l.from, self.to) && near(l.to, self.from)))
    }

    /// Both ends of the lift onto the floors beside its platform.
    fn move_ends(&self, links: &mut [Link]) {
        for l in links.iter_mut().filter(|l| {
            l.kind == LinkKind::Lift
                && l.entity == self.entity
                && (l.from.map, l.to.map) == (self.from.map, self.to.map)
                && !(l.gate.as_ref().and_then(|g| g.lift.as_ref()))
                    .is_some_and(|s| s.step_off.is_some())
        }) {
            let down = l.from.at[2] > l.to.at[2];
            (l.from, l.to) = if down == (self.from.at[2] > self.to.at[2]) {
                (self.from, self.to)
            } else {
                (self.to, self.from)
            };
        }
    }
}

impl Graph {
    /// Puts the rides of this map in, when its calculated network is.
    pub(crate) fn rides(&self, links: &mut Vec<Link>) {
        if self.exact_points() > 0 {
            // The network may hold only a part of the map: what it does not
            // reach yet keeps the old link.
            let at = |p: Point, r: f32, h: f32| {
                // The index gives whole cells, points farther off among them.
                self.near(p[0], p[1], r).filter(move |&n| {
                    let q = self.position(n);
                    self.exact_node(n) && super::dist2(&q, &p) <= r && (q[2] - p[2]).abs() <= h
                })
            };
            add(
                self.map,
                links,
                &|p| {
                    at(p, super::END_HOP_M, super::START_HEIGHT_M)
                        .next()
                        .is_some()
                },
                &|a, b| {
                    let near = |n: u32| super::dist3(&self.position(n), &b) < SAME_M;
                    at(a, SAME_M, SAME_M).any(|n| self.edges(n).into_iter().any(near))
                },
            );
        }
    }
}

impl Graph {
    /// Gives the steps of the calculated network named here their words.
    pub(super) fn say_steps(&mut self) {
        for r in rows().flatten() {
            if r.kind != Kind::Say || r.from.map != self.map {
                continue;
            }
            let near = |n: u32, p: Point| super::dist3(&self.position(n), &p) < SAME_M;
            let steps: Vec<(u32, u32)> = (self.near(r.from.at[0], r.from.at[1], SAME_M))
                .filter(|&a| self.exact_node(a) && near(a, r.from.at))
                .flat_map(|a| self.edges(a).map(move |b| (a, b)))
                .filter(|&(_, b)| near(b, r.to.at))
                .collect();
            self.exact_words(&steps, r.words);
        }
    }
}

/// How near a step of the network has to begin and end to be the same ride (m).
const SAME_M: f32 = 1.;

/// `on_net`: the network stands there. `walked`: it holds the ride as a step
/// of its own already, with its words.
fn add(
    map: MapName,
    links: &mut Vec<Link>,
    on_net: &dyn Fn(Point) -> bool,
    walked: &dyn Fn(Point, Point) -> bool,
) {
    let built = links.len();
    let mut ledges = Vec::new();
    for r in rows().flatten().filter(|r| match r.kind {
        Kind::Lands => r.to.map == map,
        _ => r.from.map == map,
    }) {
        match r.kind {
            Kind::Ends => r.move_ends(links),
            Kind::Gone => {
                if on_net(r.from.at) && on_net(r.to.at) {
                    links.retain(|l| !r.is_by_hand(l));
                }
            }
            // A later build may bring the ride itself.
            Kind::New(kind) => {
                let there = (links.iter().take(built))
                    .any(|l| l.kind == kind && l.entity == r.entity && r.entity > 0);
                let stands = r.more("both").is_none() || (on_net(r.from.at) && on_net(r.to.at));
                if !there && stands && !walked(r.from.at, r.to.at) {
                    links.push(r.link(kind));
                }
            }
            Kind::Ledge => ledges.push(r),
            Kind::Lands => {
                let from = |l: &Link| {
                    l.from.map == r.from.map && super::dist3(&l.from.at, &r.from.at) < SAME_M
                };
                if on_net(r.to.at) {
                    (links.iter_mut())
                        .filter(|l| l.to.map == map && from(l))
                        .for_each(|l| l.to = r.to);
                }
            }
            Kind::Leaves => {
                if on_net(r.to.at) {
                    (links.iter_mut())
                        .filter(|l| {
                            l.from.map == map
                                && l.to.map != map
                                && super::dist3(&l.from.at, &r.from.at) < SAME_M
                        })
                        .for_each(|l| l.from = r.to);
                }
            }
            Kind::Say => {}
        }
    }
    // From the stops as they are now.
    let made: Vec<Link> = (ledges.iter())
        .filter(|r| on_net(r.to.at) && !walked(r.from.at, r.to.at))
        .filter_map(|r| {
            let up = r.from.at[2] < r.to.at[2];
            super::step_off::ledge(map, r.entity, up, r.to.at, r.numbers("deck")?, links)
        })
        .collect();
    links.extend(made);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ways::WorldState;

    fn made(entity: u32) -> Link {
        let mut links = Vec::new();
        for m in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
            add(m, &mut links, &|_| true, &|_, _| false);
        }
        links.into_iter().find(|l| l.entity == entity).unwrap()
    }

    /// The lift up to the bridge stands in both cities, each with its own
    /// lever and flags.
    #[test]
    fn a_city_offers_its_own_lifts_only() {
        let ashen = made(11051531);
        let mut royal = ashen.clone();
        let gate = royal.gate.as_mut().unwrap();
        gate.flags.clear();
        gate.lift.as_mut().unwrap().platform = 11001530;
        for (flags, burnt) in [(vec![], false), (vec![300], true)] {
            let state = WorldState::read(flags, []);
            for back in [false, true] {
                assert_eq!(ashen.available(back, &state), burnt);
                assert_eq!(royal.available(back, &state), !burnt);
            }
        }
    }

    fn with(flags: &[u32]) -> WorldState {
        let mut s = WorldState::observed();
        s.flags.extend(flags);
        s
    }

    #[test]
    fn every_row_reads_and_stays_on_its_map() {
        assert!(rows().count() > 60);
        for (r, line) in rows().zip(TABLE.lines().filter(|l| !l.starts_with('#'))) {
            let r = r.unwrap_or_else(|| panic!("unreadable: {line}"));
            let across = r.kind == Kind::Lands;
            assert_eq!(r.from.map != r.to.map, across, "{line}");
            let unnamed = matches!(
                r.kind,
                Kind::Say | Kind::Lands | Kind::Leaves | Kind::New(LinkKind::Spring)
            );
            // Nor has a jump on Torrent an object of the game.
            let leap = line.split('\t').nth(1).unwrap().starts_with("torrent-");
            let unnamed = unnamed || r.kind == Kind::Gone;
            assert!(r.entity > 0 || unnamed || leap, "{line}");
            let words = [r.words, r.shut].concat().to_lowercase();
            assert!(
                !words.contains("deadly") && !words.contains("careful"),
                "{line}"
            );
        }
    }

    #[test]
    fn a_ride_the_network_walks_already_is_not_added() {
        let mut links = Vec::new();
        add(MapName::Overworld, &mut links, &|_| true, &|_, _| true);
        assert!(links.is_empty());
    }

    #[test]
    fn a_ledge_is_ridden_to_from_both_stops_of_its_lift() {
        let deck = rows().flatten().find(|r| r.kind == Kind::Ledge).unwrap();
        let mut lift = made(30171516);
        let state = lift.gate.as_mut().unwrap().lift.as_mut().unwrap();
        state.platform = deck.entity;
        let with_lift = |on: bool| {
            let mut links = vec![Link {
                entity: 1,
                ..lift.clone()
            }];
            add(deck.from.map, &mut links, &|_| on, &|_, _| false);
            let off = |l: &&Link| {
                let s = l.gate.as_ref().and_then(|g| g.lift.as_ref());
                s.is_some_and(|s| s.step_off.is_some() && s.platform == deck.entity)
            };
            links.iter().filter(off).cloned().collect::<Vec<_>>()
        };
        let made = with_lift(true);
        assert!(made.len() >= 2 && made.iter().all(|l| !l.two_way));
        assert!(with_lift(false).is_empty(), "no ground, no ledge");
    }

    #[test]
    fn a_lift_of_the_list_goes_by_its_platform() {
        let l = made(30171516);
        assert!(l.two_way);
        let mut top = with(&[30170515]);
        assert!(l.from.at[2] < l.to.at[2], "from below");
        assert!(l.available(false, &with(&[])) && !l.available(true, &with(&[])));
        assert!(l.available(true, &top) && !l.available(false, &top));
        top.flags.insert(30170517);
        assert!(!l.available(true, &top), "it moves");
    }

    #[test]
    fn the_spiral_lift_waits_for_the_turned_hall() {
        let l = made(34111520);
        // It waits at the upper stop; the list has it from below.
        assert!(l.from.at[2] < l.to.at[2]);
        assert!(!l.available(true, &with(&[34110520])));
        assert!(l.available(true, &with(&[34110520, 370])));
        assert!(!l.available(false, &with(&[34110520, 370])));
    }

    fn rides_of(entity: u32) -> Vec<Link> {
        let mut links = Vec::new();
        add(MapName::Dlc, &mut links, &|_| true, &|_, _| false);
        links.retain(|l| l.entity == entity);
        links
    }

    /// Spiked ceilings and pots: a ride each way, free, with words.
    #[test]
    fn what_goes_up_and_down_by_itself_is_ridden_both_ways() {
        for (part, rides) in [
            (40001610, 4),
            (40001600, 2),
            (40001622, 6),
            (40011500, 4),
            (40011501, 4),
            (41011602, 3),
            (42021603, 1),
            (41011600, 2),
            (41001610, 4),
        ] {
            let all = rides_of(part);
            assert_eq!(all.len(), rides, "{part}");
            for l in &all {
                assert!(l.available(false, &with(&[])) && !l.available(true, &with(&[])));
                // The top of the pot's lift and the iron block: up only.
                let up_only = [251.13, 339.1].contains(&l.to.at[2]);
                assert_eq!(
                    all.iter().any(|b| (b.from, b.to) == (l.to, l.from)),
                    !up_only,
                    "{part}"
                );
                let said = l.action(false, &with(&[])).unwrap().instruction();
                assert_eq!(Some(said.as_str()), l.name.as_deref(), "{part}");
            }
        }
    }

    #[test]
    fn a_trap_floor_leads_down_only() {
        let l = &rides_of(43001500)[0];
        assert_eq!(l.kind, LinkKind::Descent);
        assert!(l.from.at[2] > l.to.at[2]);
        assert!(l.available(false, &with(&[])) && !l.available(true, &with(&[])));
    }

    #[test]
    fn the_springs_second_ledge_is_a_spring_like_the_builds_own() {
        let l = rides_of(0).into_iter().find(|l| l.kind == LinkKind::Spring);
        let l = l.unwrap();
        assert!(l.needs.is_none() && !l.two_way);
        let mut riding = with(&[]);
        assert!(!l.available(false, &riding));
        riding.count_item(crate::paths::asks::WHISTLE, 1);
        riding.mounted = Some(true);
        assert!(l.available(false, &riding));
        assert!(l.to.at[2] - l.from.at[2] < 45.);
    }

    /// The stairs above a sealed spring of the Rauh ruins begin 30.3 m from
    /// its foot, just past what the build looks at.
    #[test]
    fn the_sealed_springs_far_ledge_asks_for_the_cairn_and_the_steed() {
        let mut springs = rides_of(0).into_iter().filter(|l| l.needs.is_some());
        let l = springs.find(|l| l.kind == LinkKind::Spring).unwrap();
        assert!((l.to.at[2] - l.from.at[2]) < 64.);
        let mut rider = with(&[]);
        rider.count_item(crate::paths::asks::WHISTLE, 1);
        assert!(!l.available(false, &rider));
        rider.flags.insert(2044460500);
        assert!(l.available(false, &rider));
        assert!(!l.available(false, &with(&[2044460500])));
    }

    #[test]
    fn a_way_from_another_map_comes_out_where_the_network_stands() {
        let r = rows().flatten().find(|r| r.kind == Kind::Lands).unwrap();
        let mut l = made(43001500);
        (l.from, l.to) = (
            r.from,
            LinkEnd {
                at: [0.; 3],
                ..r.to
            },
        );
        for (there, on, to) in [
            (true, r.to.map, r.to),
            (false, r.to.map, l.to),
            (true, r.from.map, l.to),
        ] {
            let mut links = vec![l.clone()];
            add(on, &mut links, &|_| there, &|_, _| false);
            assert_eq!(links[0].to, to);
        }
    }

    #[test]
    fn the_crater_is_left_at_the_doorway_below_and_comes_out_there() {
        let r = rows().flatten().find(|r| r.kind == Kind::Leaves).unwrap();
        let end = |map, at| LinkEnd { map, at };
        let mut l = made(43001500);
        l.from = r.from;
        l.to = end(MapName::Underground, [4550., 6958., -150.]);
        for maps in [
            [MapName::Overworld, MapName::Underground],
            [MapName::Underground, MapName::Overworld],
        ] {
            let mut links = vec![l.clone()];
            for m in maps {
                add(m, &mut links, &|_| true, &|_, _| false);
            }
            assert_eq!(links[0].from, r.to);
            assert_eq!(links[0].to, end(MapName::Underground, r.to.at));
        }
        // Without the walk down the connection stays as it was.
        let mut links = vec![l.clone()];
        add(MapName::Overworld, &mut links, &|_| false, &|_, _| false);
        assert_eq!(links[0].from, r.from);
    }

    #[test]
    fn a_way_down_without_its_steps_goes_where_the_network_has_them() {
        let bare = |r: &Row| r.kind == Kind::Gone && r.entity == 0;
        assert!(rows().flatten().filter(bare).count() >= 8);
        let r = rows().flatten().find(bare).unwrap();
        let link = r.link(LinkKind::Descent);
        for (there, left) in [(true, 0), (false, 1)] {
            let mut links = vec![link.clone()];
            add(r.from.map, &mut links, &|_| there, &|_, _| true);
            assert_eq!(links.iter().filter(|l| **l == link).count(), left);
        }
    }

    /// Every ledge has its lift in the build, and gets its ride.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn every_ledge_finds_its_lift() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        for map in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
            graphs.raw(map, &|_| {}).unwrap();
            let mut links = graphs.links().to_vec();
            add(map, &mut links, &|_| true, &|_, _| false);
            let near = |a: Point, b: Point| super::super::dist3(&a, &b) < super::super::END_HOP_M;
            for r in rows()
                .flatten()
                .filter(|r| r.from.map == map && r.kind == Kind::Ledge)
            {
                assert!(
                    links
                        .iter()
                        .any(|l| l.to == r.to && near(l.from.at, r.from.at)),
                    "{} {:?}",
                    r.entity,
                    r.to.at
                );
            }
        }
    }

    #[test]
    fn the_bell_is_rung_from_below() {
        assert!(made(2051451600).from.at[2] < 425.);
    }

    #[test]
    fn the_hidden_stop_needs_both_halves() {
        let l = made(1049531504);
        let a = l.action(false, &with(&[])).unwrap();
        assert_eq!(a.items.len(), 2);
        assert!(!l.available(false, &with(&[])));
    }

    /// A jump on Torrent is a way for who holds his whistle, and says to
    /// get on where the player stands beside him.
    #[test]
    fn a_jump_on_torrent_asks_for_his_whistle() {
        const WHISTLE: u32 = 130;
        let (mut n, mut doubtful) = (0, 0);
        for m in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
            let mut links = Vec::new();
            add(m, &mut links, &|_| true, &|_, _| false);
            for l in links.iter().filter(|l| l.kind == LinkKind::Ride) {
                n += 1;
                doubtful += usize::from(l.doubtful);
                assert_eq!(l.doubtful, l.cost_m() > crate::paths::LEAP_COST_M, "{l:?}");
                assert_eq!(l.gate.as_ref().unwrap().item, Some(WHISTLE), "{l:?}");
                let mut s = with(&[]);
                assert!(!l.available(false, &s), "{l:?}");
                s.count_item(WHISTLE, 1);
                assert!(l.available(false, &s) && !l.available(true, &s), "{l:?}");
                assert!(l.cost_m() >= crate::paths::dist3(&l.from.at, &l.to.at));
                let a = l.action(false, &s).unwrap();
                assert!(
                    a.instruction().contains("on Torrent")
                        || a.instruction().starts_with("On Torrent")
                );
                s.mounted = Some(false);
                assert_eq!(a.stance(&s), Some(crate::ways::actions::MOUNT));
                s.mounted = Some(true);
                assert_eq!(a.stance(&s), None);
            }
        }
        assert!(
            n >= 120 && doubtful >= 10 && doubtful * 3 < n,
            "{n} {doubtful}"
        );
    }

    #[test]
    fn a_trap_chest_leads_both_ways_and_says_so() {
        for chest in [30131200, 30131201] {
            let l = made(chest);
            assert_eq!(l.kind, LinkKind::Warp);
            let a = l.action(false, &with(&[])).unwrap();
            assert_eq!(a.instruction(), "Open the trap chest. It sends you on.");
        }
    }

    #[test]
    fn a_return_gate_opens_with_its_boss_and_leads_out_only() {
        for (gate, boss) in [(40001840, 40000800), (30071840, 30070800)] {
            let l = made(gate);
            assert_eq!((l.kind, l.two_way), (LinkKind::Portal, false));
            assert!(!l.available(false, &with(&[])));
            let shut = l.stop(false, &with(&[])).unwrap();
            assert_eq!(shut.says, "This sending gate is not active yet.");
            assert!(l.available(false, &with(&[boss])));
            assert!(!l.available(true, &with(&[boss])));
        }
    }

    #[test]
    fn the_chapels_gate_takes_a_key_and_the_last_fight_is_over_once_won() {
        let gate = made(1034471610);
        assert_eq!((gate.kind, gate.two_way), (LinkKind::Portal, false));
        let shut = gate.stop(false, &with(&[])).unwrap();
        assert_eq!(shut.says, "Needs an Imbued Sword Key");
        assert_eq!((shut.item, shut.item_held), (Some(8186), Some(false)));
        assert!(gate.available(false, &with(&[1034470610])));
        // In, on to the second arena, and back up after the win.
        let (lost, first, won) = (with(&[]), with(&[19000802]), with(&[19000802, 19000800]));
        let open = |id, s: &WorldState| made(id).available(false, s);
        assert!(open(19001500, &lost) && open(19001500, &first) && !open(19001500, &won));
        assert!(!open(19002812, &lost) && open(19002812, &first) && !open(19002812, &won));
        assert!(!open(19002814, &first) && open(19002814, &won));
        let on = made(19002812).stop(false, &lost).unwrap();
        assert_eq!(
            on.says,
            "Win the first fight. The game then carries you on."
        );
    }

    #[test]
    fn a_gate_that_waits_for_nothing_is_open() {
        assert!(made(12021670).available(false, &with(&[])));
    }

    #[test]
    fn a_fall_says_what_to_do_and_is_open() {
        let l = made(22002601);
        assert_eq!(l.kind, LinkKind::Descent);
        assert!(l.available(false, &with(&[])) && !l.available(true, &with(&[])));
        let a = l.action(false, &with(&[])).unwrap();
        assert_eq!(
            a.instruction(),
            "Jump off the last ledge into the pit. You land unhurt at the bottom."
        );
    }

    #[test]
    fn the_bell_asks_for_both_steps_of_the_quest() {
        let l = made(2051451600);
        assert_eq!(l.kind, LinkKind::Warp);
        assert!(!l.available(false, &with(&[9440])));
        assert!(!l.available(false, &with(&[2051450180])));
        assert!(l.available(false, &with(&[9440, 2051450180])));
    }

    #[test]
    fn a_ride_whose_condition_nobody_read_is_never_taken() {
        let mut r = rows().flatten().find(|r| r.entity == 40001840).unwrap();
        r.opens = Opens::Unread;
        assert!(
            !r.link(LinkKind::Portal)
                .available(false, &with(&[40000800]))
        );
    }

    #[test]
    fn a_lifts_ends_move_onto_its_floors_and_keep_their_order() {
        let r = rows().flatten().find(|r| r.kind == Kind::Ends).unwrap();
        for turned in [false, true] {
            let mid = |e: LinkEnd| LinkEnd {
                at: [e.at[0] + 9., e.at[1], e.at[2]],
                ..e
            };
            let (a, b) = if turned {
                (r.to, r.from)
            } else {
                (r.from, r.to)
            };
            let mut l = r.link(LinkKind::Lift);
            (l.from, l.to, l.two_way) = (mid(a), mid(b), true);
            let mut links = vec![
                l.clone(),
                Link {
                    entity: 1,
                    ..l.clone()
                },
            ];
            add(r.from.map, &mut links, &|_| true, &|_, _| false);
            assert_eq!((links[0].from, links[0].to), (a, b));
            assert_eq!((links[1].from, links[1].to), (l.from, l.to));
        }
    }

    #[test]
    fn a_ride_the_build_brings_is_not_added_twice() {
        let mut links = vec![made(40001840)];
        add(MapName::Dlc, &mut links, &|_| true, &|_, _| false);
        assert_eq!(links.iter().filter(|l| l.entity == 40001840).count(), 1);
    }

    #[test]
    fn a_hand_lift_that_is_a_ladder_goes_only_where_the_network_is() {
        let r = rows().flatten().find(|r| r.kind == Kind::Gone).unwrap();
        let hand = Link {
            entity: 0,
            two_way: true,
            ..r.link(LinkKind::Lift)
        };
        let other = Link {
            entity: 7,
            ..hand.clone()
        };
        for (there, left) in [(false, 2), (true, 1)] {
            let mut links = vec![hand.clone(), other.clone()];
            add(r.from.map, &mut links, &|_| there, &|_, _| false);
            let lifts = links
                .iter()
                .filter(|l| l.kind == LinkKind::Lift)
                .filter(|l| [hand.entity, other.entity].contains(&l.entity));
            assert_eq!(lifts.count(), left);
        }
    }
}
