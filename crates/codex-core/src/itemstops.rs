//! Which items a waypoint stands for (stage 71), from the item list
//! (`items.json`): a stop put on an item is done once it is picked up,
//! not once the player was near. Waypoints made since stage 71 say their
//! items' flags themselves; older ones are known by their spot and name.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;

use crate::coords::MapName;
use crate::store::Waypoint;

#[derive(Deserialize)]
struct File {
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    flag: u32,
    #[serde(default)]
    source: String,
    /// The `NpcParam` row of the enemy that carries it.
    #[serde(default)]
    npc: Option<i32>,
    /// Grows back: its picked-up state says nothing.
    #[serde(default)]
    respawns: bool,
    #[serde(default)]
    items: Vec<Item>,
    #[serde(default)]
    places: Vec<Place>,
}

#[derive(Deserialize)]
struct Item {
    #[serde(default)]
    name: String,
    #[serde(default)]
    id: u32,
    /// 1: goods (key items are).
    #[serde(default)]
    t: u32,
    /// How many.
    #[serde(default)]
    n: u32,
}

impl Entry {
    /// The name the page gives a stop put on this entry: `entryTitle` of
    /// `items.js`, the same since version 0.5.6.
    fn title(&self) -> String {
        let name = |i: &Item| match i.n {
            0 | 1 => i.name.clone(),
            n => format!("{} ×{n}", i.name),
        };
        match &self.items[..] {
            [first, _, rest @ ..] if !rest.is_empty() => {
                format!("{} and {} more", name(first), rest.len() + 1)
            }
            items => items.iter().map(name).collect::<Vec<_>>().join(", "),
        }
    }
}

#[derive(Deserialize)]
struct Place {
    #[serde(default)]
    map: Option<String>,
    #[serde(default)]
    dungeon: Option<String>,
    x: Option<f32>,
    y: Option<f32>,
    h: Option<f32>,
    /// The spot inside a small dungeon.
    #[serde(default)]
    inner: Option<[f32; 3]>,
    /// Where older item lists had it, when that was wrong.
    #[serde(default)]
    was: Option<[f32; 2]>,
}

/// An entry lying somewhere: on a map, or inside a small dungeon.
struct Spot {
    entry: usize,
    at: [f32; 3],
    map: Option<MapName>,
    dungeon: Option<String>,
}

/// The name the page gives a stop on an item it does not name
/// (spoiler-free mode).
const UNNAMED: &str = "Item";

/// Whether two spots are the same; the page rounds to a tenth.
fn same_spot(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 0.11)
}

/// Whether a waypoint without its items' flags may still stand for some:
/// before stage 71 none said so. Those put on an item have its height; a
/// click on the map has none, a grace its own flag.
pub fn may_be_item(w: &Waypoint) -> bool {
    w.items.is_empty() && w.h.is_some() && w.grace.is_none() && !w.death
}

/// The named places and bosses by spot (`places.json`): what is put on one
/// of them is no item stop, also without the item list.
#[derive(Default)]
pub struct PlaceStops {
    named: HashMap<String, Vec<[f32; 3]>>,
}

impl PlaceStops {
    pub fn read(bytes: &[u8]) -> PlaceStops {
        #[derive(Deserialize)]
        struct Places {
            places: Vec<Named>,
        }
        #[derive(Deserialize)]
        struct Named {
            #[serde(default)]
            name: String,
            x: f32,
            y: f32,
            #[serde(default)]
            h: f32,
            #[serde(default)]
            inner: Option<[f32; 3]>,
        }
        let mut out = PlaceStops::default();
        let places = serde_json::from_slice::<Places>(bytes).map_or_else(|_| vec![], |f| f.places);
        for p in places.into_iter().filter(|p| !p.name.is_empty()) {
            let spots = out.named.entry(p.name).or_default();
            spots.push([p.x, p.y, p.h]);
            spots.extend(p.inner);
        }
        out
    }

    pub fn has(&self, w: &Waypoint) -> bool {
        let at = [w.x, w.y, w.h.unwrap_or(f32::NAN)];
        self.named
            .get(&w.name)
            .is_some_and(|spots| spots.iter().any(|s| same_spot(*s, at)))
    }
}

/// The item list by place.
#[derive(Default)]
pub struct ItemStops {
    entries: Vec<Entry>,
    /// Entries near each metre of the maps.
    spots: HashMap<(i32, i32), Vec<Spot>>,
    by_flag: HashMap<u32, usize>,
    /// Where older item lists had an entry, and where it is: by its flag.
    moved: HashMap<u32, Vec<Moved>>,
}

/// A wrong spot of the older item lists and the right one.
struct Moved {
    map: Option<MapName>,
    was: [f32; 3],
    to: [f32; 3],
}

impl ItemStops {
    /// `None` when it is no item list: nothing is known then.
    pub fn read(bytes: &[u8]) -> Option<ItemStops> {
        let entries = serde_json::from_slice::<File>(bytes).ok()?.entries;
        let mut out = ItemStops::default();
        for (i, e) in entries.iter().enumerate() {
            out.by_flag.insert(e.flag, i);
            for p in &e.places {
                let map = p
                    .map
                    .as_ref()
                    .and_then(|m| serde_json::from_value(serde_json::json!(m)).ok());
                let open = p.x.zip(p.y).zip(p.h).map(|((x, y), h)| [x, y, h]);
                let inner = p.inner.filter(|_| p.dungeon.is_some());
                let was = open.zip(p.was).map(|(to, [x, y])| ([x, y, to[2]], to));
                if let Some((was, to)) = was {
                    let moved = out.moved.entry(e.flag).or_default();
                    moved.push(Moved { map, was, to });
                }
                // An older stop that names no item is still known by the
                // spot it was put on.
                let was = was.map(|(was, _)| was);
                for (at, map, dungeon) in [
                    (open, map, None),
                    (was, map, None),
                    (inner, None, p.dungeon.clone()),
                ] {
                    let Some(at) = at else { continue };
                    out.spots
                        .entry((at[0].floor() as i32, at[1].floor() as i32))
                        .or_default()
                        .push(Spot {
                            entry: i,
                            at,
                            map,
                            dungeon,
                        });
                }
            }
        }
        out.entries = entries;
        Some(out)
    }

    /// The entries lying on a spot.
    fn at(&self, map: MapName, at: [f32; 3]) -> Vec<&Entry> {
        self.at_where(map, at, |_| true)
    }

    fn at_where(&self, map: MapName, at: [f32; 3], fits: impl Fn(&Spot) -> bool) -> Vec<&Entry> {
        let (cx, cy) = (at[0].floor() as i32, at[1].floor() as i32);
        let mut found: Vec<usize> = (cx - 1..=cx + 1)
            .flat_map(|x| (cy - 1..=cy + 1).map(move |y| (x, y)))
            .filter_map(|c| self.spots.get(&c))
            .flatten()
            .filter(|s| s.map.is_none_or(|m| m == map) && same_spot(s.at, at) && fits(s))
            .map(|s| s.entry)
            .collect();
        found.sort_unstable();
        found.dedup();
        found.into_iter().map(|i| &self.entries[i]).collect()
    }

    /// The flags that say `w`'s items are picked up; none when it is no
    /// item stop (or one that grows back). Without the waypoint's own
    /// flags the name must fit too: a boss and its reward share a spot. A
    /// stop the page did not name is its item when it is the only one on
    /// the spot, in the same dungeon.
    pub fn of(&self, w: &Waypoint) -> Vec<u32> {
        let counts = |e: &&Entry| !e.respawns;
        if !w.items.is_empty() {
            let grows = |f: &u32| {
                self.by_flag
                    .get(f)
                    .is_some_and(|&i| self.entries[i].respawns)
            };
            return w.items.iter().copied().filter(|f| !grows(f)).collect();
        }
        let Some(h) = w.h.filter(|_| w.grace.is_none() && !w.death) else {
            return Vec::new();
        };
        if w.name == UNNAMED {
            let inside = |s: &Spot| s.dungeon.is_none() || s.dungeon == w.dungeon;
            return match self.at_where(w.map, [w.x, w.y, h], inside)[..] {
                [e] if !e.respawns => vec![e.flag],
                _ => Vec::new(),
            };
        }
        let here = self.at(w.map, [w.x, w.y, h]);
        let named = |e: &&Entry| {
            e.items
                .first()
                .is_some_and(|i| !i.name.is_empty() && w.name.starts_with(&i.name))
        };
        here.into_iter()
            .filter(counts)
            .filter(named)
            .map(|e| e.flag)
            .take(1)
            .collect()
    }

    /// Where the stop `w` belongs, when it was put on an item where older
    /// lists had it wrongly. A stop without its items' flags (version 0.5.6
    /// wrote none) must have the page's own name of the one item that was
    /// shown on that very spot; any other stays where the player sees it.
    pub fn moved(&self, w: &Waypoint) -> Option<[f32; 2]> {
        let at = [w.x, w.y, w.h?];
        let titled = if may_be_item(w) {
            let mut there = self.at(w.map, at);
            there.retain(|e| w.name == e.title());
            match there[..] {
                [e] => Some(e.flag),
                _ => None,
            }
        } else {
            None
        };
        (w.items.iter().chain(&titled))
            .filter_map(|f| self.moved.get(f))
            .flatten()
            .find(|m| m.map.is_none_or(|map| map == w.map) && same_spot(m.was, at))
            .map(|m| [m.to[0], m.to[1]])
    }

    /// Whether any older spot is known to be wrong.
    pub fn any_moved(&self) -> bool {
        !self.moved.is_empty()
    }

    /// The gathered pickups' state is read apart from the event flags.
    pub fn gathered(&self, flag: u32) -> bool {
        self.by_flag
            .get(&flag)
            .is_some_and(|&i| self.entries[i].source == "gathering")
    }

    /// The enemy (`NpcParam` row) that carries one of the items `flags`.
    pub fn npc(&self, flags: &[u32]) -> Option<i32> {
        flags
            .iter()
            .find_map(|f| self.entries[*self.by_flag.get(f)?].npc)
    }

    /// The flags of what lies on a spot and does not grow back.
    pub fn flags_at(&self, map: MapName, at: [f32; 3]) -> Vec<u32> {
        let here = self.at_where(map, at, |s| s.dungeon.is_none());
        let once = here.iter().filter(|e| !e.respawns);
        once.map(|e| e.flag).collect()
    }

    /// The goods lying on a spot.
    pub fn goods_at(&self, map: MapName, at: [f32; 3]) -> HashSet<u32> {
        self.at(map, at)
            .iter()
            .flat_map(|e| &e.items)
            .filter(|i| i.t == 1)
            .map(|i| i.id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Things in the 512 m blocks stood 128 m too far east and north.
    #[test]
    fn stops_follow_an_item_the_older_lists_had_wrong() {
        let list = br#"{"entries":[{"flag":1042377070,"source":"treasure",
            "items":[{"name":"Lordsworn's Greatsword","id":1,"t":2}],
            "places":[{"map":"overworld","x":3755.2,"y":6936.4,"h":105.8,"was":[3883.2,6808.4]}]}]}"#;
        let s = ItemStops::read(list).unwrap();
        let mut w: Waypoint = serde_json::from_value(serde_json::json!(
            {"name": "Lordsworn's Greatsword", "x": 3883.2, "y": 6808.4, "h": 105.8}
        ))
        .unwrap();
        // As version 0.5.6 saved it, without the item's flag.
        let to = Some([3755.2, 6936.4]);
        assert_eq!((s.moved(&w), s.of(&w)), (to, vec![1042377070]));
        // Renamed by the player, or not said to be on the item: stays.
        for (name, h) in [
            ("Lordsworn's Greatsword!", Some(105.8)),
            ("Item", Some(105.8)),
            ("Lordsworn's Greatsword", Some(100.0)),
            ("Lordsworn's Greatsword", None),
        ] {
            let other = Waypoint {
                name: name.into(),
                h,
                ..w.clone()
            };
            assert_eq!(s.moved(&other), None, "{name} {h:?}");
        }
        w.items = vec![1042377070];
        assert_eq!(s.moved(&w), Some([3755.2, 6936.4]));
        // At its true place, moved by the player, or on another map: stays.
        (w.x, w.y) = (3755.2, 6936.4);
        assert_eq!(s.moved(&w), None);
        (w.x, w.y) = (3890.0, 6808.4);
        assert_eq!(s.moved(&w), None);
        (w.x, w.map) = (3883.2, MapName::Dlc);
        assert_eq!(s.moved(&w), None);
    }

    /// A boss's rewards were shown on one spot: the name says which one a
    /// stop of version 0.5.6 is, and if it does not, the stop stays.
    #[test]
    fn a_stop_without_a_flag_moves_only_as_one_item() {
        let list = |second: &str| {
            let place = serde_json::json!([{"map": "overworld", "x": 5365.1, "y": 2487.5,
                "h": 1288.2, "was": [5493.1, 2359.5]}]);
            let item =
                |name: &str, n: u32| serde_json::json!({"name": name, "id": 1, "t": 1, "n": n});
            let list = serde_json::json!({"entries": [
                {"flag": 1, "source": "boss", "places": place, "items": [item("Helm", 1),
                    item("Armor", 1), item("Gauntlets", 1), item("Greaves", 1)]},
                {"flag": 2, "source": "boss", "places": place, "items": [item(second, 3)]},
                {"flag": 3, "source": "boss", "places": place, "items": [item("Rune", 3)]},
                {"flag": 4, "source": "boss", "places": place,
                    "items": [item("Tear", 1), item("Visage", 2)]},
            ]});
            ItemStops::read(list.to_string().as_bytes()).unwrap()
        };
        let moves = |s: &ItemStops, name: &str| {
            let w = serde_json::json!({"name": name, "x": 5493.1, "y": 2359.5, "h": 1288.2});
            s.moved(&serde_json::from_value(w).unwrap()).is_some()
        };
        let s = list("Stone");
        for name in ["Helm and 3 more", "Stone ×3", "Rune ×3", "Tear, Visage ×2"] {
            assert!(moves(&s, name), "{name}");
        }
        for name in ["Helm", "Stone", "Night's Cavalry", "", "Unknown item"] {
            assert!(!moves(&s, name), "{name}");
        }
        assert!(!moves(&list("Rune"), "Rune ×3"), "two of that name");
    }

    #[test]
    fn older_waypoints_are_known_by_spot_and_name() {
        let list = br#"{"entries":[
            {"flag":7,"source":"treasure","items":[{"name":"Rune Arc","id":190,"t":1}],
             "places":[{"map":"overworld","x":1751.02,"y":4894.88,"h":372.61}]},
            {"flag":8,"source":"boss","items":[{"name":"Memory Stone","id":10030,"t":1}],
             "places":[{"map":"overworld","x":100.0,"y":200.0,"h":5.0}]},
            {"flag":9,"source":"gathering","respawns":true,"items":[{"name":"Rowa Fruit","id":1,"t":1}],
             "places":[{"map":"overworld","x":300.0,"y":200.0,"h":5.0}]},
            {"flag":10,"source":"treasure","items":[{"name":"Uchigatana","id":1,"t":2}],
             "places":[{"dungeon":"m30_00","inner":[50.0,60.0,7.0]}]},
            {"flag":11,"source":"treasure","items":[{"name":"Chrysalids' Memento","id":2,"t":1}],
             "places":[{"map":"overworld","x":400.0,"y":200.0,"h":5.0}]},
            {"flag":12,"source":"treasure","items":[{"name":"Crimson Hood","id":3,"t":3}],
             "places":[{"map":"overworld","x":400.0,"y":200.0,"h":5.0}]}]}"#;
        let s = ItemStops::read(list).unwrap();
        let w = |name: &str, x: f32, y: f32, h: f32| -> Waypoint {
            serde_json::from_value(serde_json::json!({"name": name, "x": x, "y": y, "h": h}))
                .unwrap()
        };
        assert_eq!(s.of(&w("Rune Arc", 1751.0, 4894.9, 372.6)), vec![7]);
        assert!(s.of(&w("Rune Arc", 1752.0, 4894.9, 372.6)).is_empty());
        // The boss stands where its reward lies.
        assert_eq!(s.of(&w("Memory Stone", 100., 200., 5.)), vec![8]);
        assert!(s.of(&w("Red Wolf of Radagon", 100., 200., 5.)).is_empty());
        assert!(s.of(&w("Rowa Fruit", 300., 200., 5.)).is_empty());
        assert_eq!(s.of(&w("Uchigatana", 50., 60., 7.)), vec![10]);
        // Not named by the page: the only item on the spot.
        assert_eq!(s.of(&w("Item", 1751.0, 4894.9, 372.6)), vec![7]);
        assert!(s.of(&w("Item", 300., 200., 5.)).is_empty(), "grows back");
        assert!(s.of(&w("Item", 400., 200., 5.)).is_empty(), "two there");
        let mut inside = w("Item", 50., 60., 7.);
        assert!(s.of(&inside).is_empty(), "not said to be in there");
        inside.dungeon = Some("m30_01".into());
        assert!(s.of(&inside).is_empty(), "another dungeon");
        inside.dungeon = Some("m30_00".into());
        assert_eq!(s.of(&inside), vec![10]);
        assert!(ItemStops::read(b"{\"entries\":7}").is_none());
        // Its own flags need no list entry.
        let mut own = w("Item", 1., 1., 1.);
        own.items = vec![9, 77];
        assert_eq!(s.of(&own), vec![77]);
        assert!(
            s.goods_at(MapName::Overworld, [100., 200., 5.])
                .contains(&10030)
        );
    }
}
