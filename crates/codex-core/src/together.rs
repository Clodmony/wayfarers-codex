//! One route followed and edited by two co-op partners.
//!
//! Each side keeps its own copy: an ordinary route of the store beside
//! the player's own ones, and here, for each waypoint, who changed it
//! last. A change is a [`Stamp`]: a counter that is always past every one
//! seen, and the side that made it. The higher stamp wins on both sides,
//! so the copies come out the same in whatever order the edits arrive,
//! and may be compared and merged after a lost link. What a waypoint is
//! and where it stands in the order are stamped apart: one player may
//! rename it while the other moves it. A removed one leaves its stamp, so
//! that an old copy does not bring it back.
//!
//! The page edits the route as any other: [`Together::absorb`] finds out
//! what was changed. Only the waypoints are shared. What is reached, the
//! marks for travelling and the place of a death stay each player's own.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::store::{MAX_WAYPOINTS, NewRoute, RouteFile, Store, Waypoint, write_atomic};

/// Counter and side of a change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Stamp(pub u64, pub u32);

/// No honest counter comes near it.
const STAMP_MAX: u64 = 1 << 50;
/// Waypoints kept, with the removed ones.
const STOPS_MAX: usize = 20_000;
/// Bytes of waypoints in one message, well under the link's limit.
const PART_BYTES: usize = 128 * 1024;
const FORMAT: &str = "wayfarers-codex-together";
const VERSION: u32 = 1;
/// Edits that arrive this close together are one note on the page.
const ONE_NOTE_MS: u64 = 3_000;
const NOTES_MAX: usize = 20;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    /// The stamp it was made with; its name on both sides.
    pub id: Stamp,
    /// None: removed.
    #[serde(default)]
    pub w: Option<Waypoint>,
    pub at: Stamp,
    /// Its place in the order: the stops go by this, then by id.
    pub pos: f64,
    pub moved: Stamp,
}

impl Stop {
    fn order(&self) -> (f64, Stamp) {
        (self.pos, self.id)
    }

    /// As foreign data must be to be taken in.
    fn sound(mut self) -> Option<Stop> {
        let stamps = [self.id, self.at, self.moved];
        if !self.pos.is_finite() || self.pos.abs() > 1e12 {
            return None;
        }
        if stamps.iter().any(|s| s.0 == 0 || s.0 > STAMP_MAX) {
            return None;
        }
        if let Some(w) = &self.w {
            self.w = Some(shared(&Store::clean_waypoint(w)?));
        }
        Some(self)
    }
}

/// What of a waypoint is the same for both players.
fn shared(w: &Waypoint) -> Waypoint {
    Waypoint {
        id: 0,
        death: false,
        travel: None,
        needs: String::new(),
        ..w.clone()
    }
}

/// A stop as it was before the partner's change, and the change's stamps:
/// undone only while nobody changed it since.
#[derive(Clone, Debug)]
struct Before {
    was: Option<Stop>,
    at: Stamp,
    moved: Stamp,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Together {
    side: u32,
    clock: u64,
    stops: Vec<Stop>,
    /// The route's waypoint ids on this side: exactly those it holds.
    ids: BTreeMap<u32, Stamp>,
    /// The highest waypoint id given here.
    highest: u32,
}

impl Together {
    fn new(side: u32) -> Self {
        Together {
            side,
            ..Together::default()
        }
    }

    fn tick(&mut self) -> Stamp {
        self.clock += 1;
        Stamp(self.clock, self.side)
    }

    fn find(&self, id: Stamp) -> Option<usize> {
        self.stops.binary_search_by_key(&id, |s| s.id).ok()
    }

    /// The stops not removed, in order.
    fn live(&self) -> Vec<&Stop> {
        let mut all: Vec<_> = self.stops.iter().filter(|s| s.w.is_some()).collect();
        all.sort_by(|a, b| {
            let (a, b) = (a.order(), b.order());
            a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))
        });
        all
    }

    fn make(&mut self, w: Waypoint) -> Stamp {
        let id = self.tick();
        // The highest stamp there is, mostly; not after a clock set back.
        let i = self.stops.partition_point(|s| s.id < id);
        let stop = Stop {
            id,
            w: Some(w),
            at: id,
            pos: f64::NAN,
            moved: id,
        };
        self.stops.insert(i, stop);
        id
    }

    fn set(&mut self, id: Stamp, w: Option<Waypoint>) {
        let at = self.tick();
        if let Some(i) = self.find(id) {
            (self.stops[i].w, self.stops[i].at) = (w, at);
        }
    }

    /// Waypoints put at the end, by the player who begins.
    fn begin(&mut self, waypoints: &[Waypoint]) {
        let mut order: Vec<Stamp> = self.live().iter().map(|s| s.id).collect();
        for w in waypoints {
            order.push(self.make(shared(w)));
        }
        self.put_in_order(&order);
    }

    /// Takes in what the player did to the route since it was laid.
    fn absorb(&mut self, file: &RouteFile) -> bool {
        let before = self.clock;
        let mut order = Vec::new();
        let mut held = BTreeMap::new();
        for w in file.waypoints.iter().filter(|w| !w.death) {
            let now = shared(w);
            let known = self.ids.get(&w.id).and_then(|id| self.find(*id));
            let id = match known {
                Some(i) => {
                    let (id, was) = (self.stops[i].id, self.stops[i].w.clone());
                    // An id given anew after its waypoint was removed.
                    let other = was.as_ref().is_some_and(|o| {
                        o.name != now.name && (o.x, o.y, o.map) != (now.x, now.y, now.map)
                    });
                    if other {
                        self.set(id, None);
                        self.make(now)
                    } else {
                        if was.as_ref() != Some(&now) {
                            self.set(id, Some(now));
                        }
                        id
                    }
                }
                None => self.make(now),
            };
            held.insert(w.id, id);
            order.push(id);
            self.highest = self.highest.max(w.id);
        }
        for (local, id) in std::mem::take(&mut self.ids) {
            if !held.contains_key(&local) {
                self.set(id, None);
            }
        }
        self.ids = held;
        self.put_in_order(&order);
        self.clock != before
    }

    /// Gives the stops of `order` places so that they go in it, moving as
    /// few as can be.
    fn put_in_order(&mut self, order: &[Stamp]) {
        let at: Vec<usize> = order.iter().filter_map(|id| self.find(*id)).collect();
        let places: Vec<(f64, Stamp)> = at.iter().map(|&i| self.stops[i].order()).collect();
        let keep = longest_rising(&places);
        if keep.len() == at.len() {
            return;
        }
        let mut new: Vec<Option<f64>> = vec![None; at.len()];
        let mut from = 0usize;
        // Each run of stops without a place, between two that keep theirs.
        for end in keep.iter().copied().chain([at.len()]) {
            let (lo, hi) = (from.checked_sub(1), (end < at.len()).then_some(end));
            let (lo, hi) = (lo.map(|i| places[i].0), hi.map(|i| places[i].0));
            let n = (end - from) as f64;
            // At an open end each side has a stretch of its own: what both
            // add at once does not come out mixed.
            let own = 1.0 + f64::from(self.side % 997);
            let (lo, hi) = match (lo, hi) {
                (Some(lo), Some(hi)) => (lo, hi),
                (None, Some(hi)) => (hi - own - 1.0, hi - own),
                (lo, None) => (lo.unwrap_or(0.0) + own, lo.unwrap_or(0.0) + own + 1.0),
            };
            let step = (hi - lo) / (n + 1.0);
            for (k, i) in (from..end).enumerate() {
                new[i] = Some(lo + step * (k as f64 + 1.0));
            }
            from = end + 1;
        }
        let mut last = f64::NEG_INFINITY;
        let fits = (0..at.len()).all(|i| {
            let pos = new[i].unwrap_or(places[i].0);
            let ok = pos.is_finite() && pos.abs() < 1e11 && pos - last > 1e-6;
            let kept_pair = new[i].is_none() && pos >= last;
            last = pos;
            ok || kept_pair
        });
        if !fits {
            // No room between two of them: all anew.
            new = (0..at.len()).map(|i| Some(i as f64)).collect();
        }
        for (&i, pos) in at.iter().zip(new) {
            if let Some(pos) = pos {
                let moved = self.tick();
                (self.stops[i].pos, self.stops[i].moved) = (pos, moved);
            }
        }
    }

    /// Takes in the partner's stops; what changed, as it was before.
    fn merge(&mut self, stops: Vec<Stop>) -> Vec<Before> {
        let mut changed = Vec::new();
        for s in stops.into_iter().filter_map(Stop::sound) {
            let seen = s.id.0.max(s.at.0).max(s.moved.0);
            let (at, moved) = (s.at, s.moved);
            let was = match self.stops.binary_search_by_key(&s.id, |o| o.id) {
                Err(_) if self.stops.len() >= STOPS_MAX => continue,
                Err(i) => {
                    let removed = s.w.is_none();
                    self.stops.insert(i, s);
                    self.clock = self.clock.max(seen);
                    if removed {
                        continue;
                    }
                    None
                }
                Ok(i) => {
                    let mine = &mut self.stops[i];
                    let was = mine.clone();
                    if s.at > mine.at {
                        (mine.w, mine.at) = (s.w, s.at);
                    }
                    if s.moved > mine.moved {
                        (mine.pos, mine.moved) = (s.pos, s.moved);
                    }
                    let same = *mine == was;
                    self.clock = self.clock.max(seen);
                    if same {
                        continue;
                    }
                    Some(was)
                }
            };
            changed.push(Before { was, at, moved });
        }
        changed
    }

    /// Puts the stops back as they were, where nobody changed them since.
    fn undo(&mut self, changes: &BTreeMap<Stamp, Before>) {
        for (&id, b) in changes {
            let Some(i) = self.find(id) else {
                continue;
            };
            if self.stops[i].at == b.at {
                let was = b.was.as_ref().and_then(|s| s.w.clone());
                if was != self.stops[i].w {
                    self.set(id, was);
                }
            }
            let Some(was) = b.was.as_ref().filter(|w| w.pos != self.stops[i].pos) else {
                continue;
            };
            if self.stops[i].moved == b.moved {
                let moved = self.tick();
                (self.stops[i].pos, self.stops[i].moved) = (was.pos, moved);
            }
        }
    }

    /// Writes the stops into the route. What is the player's own in it
    /// stays: their marks, and the place of a death after the waypoint it
    /// stood behind.
    fn lay(&mut self, file: &mut RouteFile) -> bool {
        let own: BTreeMap<u32, Waypoint> =
            (file.waypoints.iter()).map(|w| (w.id, w.clone())).collect();
        let mut after: BTreeMap<u32, Vec<Waypoint>> = BTreeMap::new();
        let mut last = 0;
        let locals: BTreeMap<Stamp, u32> = self.ids.iter().map(|(l, s)| (*s, *l)).collect();
        let still: BTreeSet<u32> = (self.live().iter())
            .filter_map(|s| locals.get(&s.id).copied())
            .collect();
        for w in &file.waypoints {
            if w.death {
                after.entry(last).or_default().push(w.clone());
                self.highest = self.highest.max(w.id);
            } else if still.contains(&w.id) {
                last = w.id;
            }
        }
        let deaths: usize = after.values().map(Vec::len).sum();
        let mut waypoints = after.remove(&0).unwrap_or_default();
        let (mut ids, mut highest) = (BTreeMap::new(), self.highest);
        for s in self.live().into_iter().take(MAX_WAYPOINTS - deaths) {
            let local = locals.get(&s.id).copied().unwrap_or_else(|| {
                highest += 1;
                highest
            });
            let mut w = s.w.clone().unwrap_or_else(|| unreachable!("a live stop"));
            w.id = local;
            if let Some(o) = own.get(&local) {
                (w.travel, w.needs) = (o.travel.clone(), o.needs.clone());
            }
            ids.insert(local, s.id);
            waypoints.push(w);
            waypoints.extend(after.remove(&local).unwrap_or_default());
        }
        (self.ids, self.highest) = (ids, highest);
        let changed = waypoints != file.waypoints;
        file.waypoints = waypoints;
        changed
    }

    /// A number over all stamps: the same on both sides once both have
    /// everything.
    pub fn sum(&self) -> u64 {
        let mut h = Sha256::new();
        for s in &self.stops {
            for t in [s.id, s.at, s.moved] {
                h.update(t.0.to_le_bytes());
                h.update(t.1.to_le_bytes());
            }
        }
        let d = h.finalize();
        // Whole in a JSON number everywhere.
        d.iter().take(6).fold(0, |n, b| n << 8 | u64::from(*b))
    }
}

/// The indices of a longest rising run, not of neighbours only. NaN
/// (a stop without a place yet) is in none.
fn longest_rising(places: &[(f64, Stamp)]) -> Vec<usize> {
    let mut ends: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; places.len()];
    for (i, p) in places.iter().enumerate().filter(|(_, p)| !p.0.is_nan()) {
        let k = ends.partition_point(|&e| places[e] < *p);
        before[i] = k.checked_sub(1).map(|k| ends[k]);
        if k == ends.len() {
            ends.push(i);
        } else {
            ends[k] = i;
        }
    }
    let mut out = Vec::new();
    let mut at = ends.last().copied();
    while let Some(i) = at {
        out.push(i);
        at = before[i];
    }
    out.reverse();
    out
}

/// A partner's change, told on the page with an Undo.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Note {
    pub id: u32,
    pub added: u32,
    pub removed: u32,
    pub edited: u32,
    pub moved: u32,
    /// The name of the first waypoint in it.
    pub first: String,
    pub undone: bool,
}

/// The shared route as the page shows it, with the partner.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shown {
    pub on: bool,
    pub theirs: bool,
    /// The route's id among the player's routes.
    pub route: Option<String>,
    /// The waypoints (this side's ids) the partner has reached.
    pub reached: Vec<u32>,
    pub notes: Vec<Note>,
}

/// What is kept of the shared route with one partner.
#[derive(Default, Serialize, Deserialize)]
struct Kept {
    format: String,
    version: u32,
    on: bool,
    #[serde(default)]
    route: Option<String>,
    /// The route followed when it was switched on: the shared one takes
    /// its place, and no other's.
    #[serde(default)]
    over: Option<String>,
    doc: Together,
}

/// The shared route with one partner, and its file.
pub struct Pair {
    path: PathBuf,
    kept: Kept,
    /// Made by a newer mod: neither read nor written.
    held: bool,
    seen_rev: Option<u64>,
    notes: Vec<(Note, u64, BTreeMap<Stamp, Before>)>,
    next_note: u32,
    undo: Vec<u32>,
}

impl Pair {
    /// The pair with the partner `who`. Their Steam id is in no file, nor
    /// in a file's name: only a hash with a number of this folder's own.
    pub fn open(dir: &Path, who: u64) -> Option<Pair> {
        let salt = match std::fs::read(dir.join("salt")) {
            Ok(s) if s.len() == 16 => s,
            _ => {
                let new = crate::lan::random::<16>()?;
                std::fs::create_dir_all(dir).ok()?;
                write_atomic(&dir.join("salt"), &new).ok()?;
                new.to_vec()
            }
        };
        let mut h = Sha256::new();
        h.update(&salt);
        h.update(who.to_le_bytes());
        let name: String = (h.finalize().iter().take(8))
            .map(|b| format!("{b:02x}"))
            .collect();
        let path = dir.join(format!("{name}.json"));
        let text = std::fs::read(&path).ok();
        let read = text.as_ref().map(|t| serde_json::from_slice::<Kept>(t));
        let (kept, held) = match read {
            Some(Ok(k)) if k.format == FORMAT && k.version <= VERSION => (k, false),
            // A newer one, or damaged: left as it is.
            Some(_) => (Kept::default(), true),
            None => {
                let side = u32::from_le_bytes(crate::lan::random::<4>()?).max(1);
                let new = Kept {
                    format: FORMAT.into(),
                    version: VERSION,
                    doc: Together::new(side),
                    ..Kept::default()
                };
                (new, false)
            }
        };
        Some(Pair {
            path,
            kept,
            held,
            seen_rev: None,
            notes: Vec::new(),
            next_note: 0,
            undo: Vec::new(),
        })
    }

    fn save(&self) {
        if !self.held
            && let Ok(bytes) = serde_json::to_vec(&self.kept)
        {
            // Tried again with the next change.
            let _ = write_atomic(&self.path, &bytes);
        }
    }

    pub fn on(&self) -> bool {
        self.kept.on
    }

    pub fn route(&self) -> Option<&str> {
        self.kept.route.as_deref().filter(|_| self.kept.on)
    }

    pub fn sum(&self) -> u64 {
        self.kept.doc.sum()
    }

    /// The player's switch. The one who switches on first brings what is
    /// still to do of the route followed; the other joins it.
    pub fn switch(&mut self, on: bool, theirs: bool, store: &Store) -> Result<(), String> {
        if self.held {
            return Err("the shared route's file is damaged or from a newer version".into());
        }
        if self.kept.on == on {
            return Ok(());
        }
        self.kept.on = on;
        if on {
            let active = store.active_id().map(String::from);
            if !theirs && self.kept.doc.live().is_empty() {
                let file = active.as_deref().and_then(|id| store.route_file(id));
                let todo: Vec<Waypoint> = file.map_or(Vec::new(), |(_, f)| {
                    let done: BTreeSet<u32> = f.progress.iter().map(|d| d.waypoint).collect();
                    (f.waypoints.iter())
                        .filter(|w| !w.death && !done.contains(&w.id))
                        .cloned()
                        .collect()
                });
                self.kept.doc.begin(&todo);
            }
            self.kept.over = active;
            self.seen_rev = None;
        }
        self.save();
        Ok(())
    }

    pub fn ask_undo(&mut self, note: u32) -> bool {
        let known = (self.notes.iter()).any(|(n, _, _)| n.id == note && !n.undone);
        if known {
            self.undo.push(note);
        }
        known
    }

    /// Brings the route and the partner's stops together, with both
    /// switched on. True when the store's data changed.
    pub fn sync(&mut self, store: &mut Store, name: &str, came: Vec<Stop>, now_ms: u64) -> bool {
        let mut fresh = false;
        let id = match self.kept.route.clone() {
            Some(id) => id,
            None => {
                let who = if name.is_empty() { "a partner" } else { name };
                let new = NewRoute::named(&format!("Together with {who}"));
                let Ok(route) = store.create_route(&new) else {
                    return false;
                };
                if store.active_id() == self.kept.over.as_deref() {
                    let _ = store.set_active(Some(&route.id));
                }
                fresh = true;
                self.kept.route = Some(route.id.clone());
                route.id
            }
        };
        let Some((rev, mut file)) = store.route_file(&id) else {
            // The player deleted it: no more together, and the partner
            // keeps theirs.
            (self.kept.on, self.kept.route) = (false, None);
            self.kept.doc.ids.clear();
            self.save();
            return true;
        };
        let touched = self.seen_rev != Some(rev);
        if !fresh && !touched && came.is_empty() && self.undo.is_empty() {
            return false;
        }
        let mut dirty = !fresh && touched && self.kept.doc.absorb(&file);
        let stops = self.kept.doc.stops.clone();
        let changes = self.kept.doc.merge(came);
        dirty |= fresh || stops != self.kept.doc.stops;
        if !changes.is_empty() {
            self.note(changes, now_ms);
        }
        for note in std::mem::take(&mut self.undo) {
            if let Some((n, _, changes)) = self.notes.iter_mut().find(|n| n.0.id == note) {
                n.undone = true;
                self.kept.doc.undo(changes);
                dirty = true;
            }
        }
        let mut changed = fresh;
        let ids = self.kept.doc.ids.clone();
        if self.kept.doc.lay(&mut file) {
            if store.put_waypoints(&id, file.waypoints).is_err() {
                // Not written: as if it had not been laid, tried again.
                self.kept.doc.ids = ids;
                self.seen_rev = None;
                return changed;
            }
            changed = true;
        }
        self.seen_rev = store.route_file(&id).map(|(rev, _)| rev);
        if dirty {
            self.save();
        }
        changed
    }

    fn note(&mut self, changes: Vec<Before>, now_ms: u64) {
        let doc = &self.kept.doc;
        let near = (self.notes.last())
            .is_some_and(|(n, ms, _)| !n.undone && now_ms.saturating_sub(*ms) < ONE_NOTE_MS);
        if !near {
            self.next_note += 1;
            let note = Note {
                id: self.next_note,
                ..Note::default()
            };
            self.notes.push((note, now_ms, BTreeMap::new()));
            if self.notes.len() > NOTES_MAX {
                self.notes.remove(0);
            }
        }
        let Some((note, ms, all)) = self.notes.last_mut() else {
            return;
        };
        *ms = now_ms;
        for b in changes {
            // Found by its stamps: a stop new to this side has no `was`.
            let id = b.was.as_ref().map(|w| w.id);
            let id = id.or_else(|| {
                (doc.stops
                    .iter()
                    .find(|s| s.at == b.at && s.moved == b.moved))
                .map(|s| s.id)
            });
            let Some(id) = id else { continue };
            match all.get_mut(&id) {
                Some(first) => {
                    (first.at, first.moved) = (b.at.max(first.at), b.moved.max(first.moved))
                }
                None => {
                    all.insert(id, b);
                }
            }
        }
        *note = Note {
            id: note.id,
            ..Note::default()
        };
        for (id, b) in all.iter() {
            let now = doc.find(*id).map(|i| &doc.stops[i]);
            let was = b.was.as_ref();
            let (now_w, was_w) = (
                now.and_then(|s| s.w.as_ref()),
                was.and_then(|s| s.w.as_ref()),
            );
            let count = match (was_w, now_w) {
                (None, Some(_)) => &mut note.added,
                (Some(_), None) => &mut note.removed,
                (Some(a), Some(b)) if a != b => &mut note.edited,
                (Some(_), Some(_)) => &mut note.moved,
                (None, None) => continue,
            };
            *count += 1;
            if note.first.is_empty() {
                note.first = now_w.or(was_w).map(|w| w.name.clone()).unwrap_or_default();
            }
        }
    }

    /// The stops the partner does not have as they are here, in parts
    /// that fit a message. `told`: what they have, kept up to date.
    pub fn news(&self, told: &mut BTreeMap<Stamp, (Stamp, Stamp)>) -> Vec<Vec<Stop>> {
        let mut parts: Vec<Vec<Stop>> = Vec::new();
        let mut room = 0;
        for s in &self.kept.doc.stops {
            let now = (s.at, s.moved);
            let had = told.get(&s.id).copied().unwrap_or_default();
            if had.0 >= now.0 && had.1 >= now.1 {
                continue;
            }
            told.insert(s.id, now);
            let bytes = serde_json::to_vec(s).map_or(0, |b| b.len() + 1);
            if bytes > room || parts.is_empty() {
                parts.push(Vec::new());
                room = PART_BYTES;
            }
            room = room.saturating_sub(bytes);
            if let Some(p) = parts.last_mut() {
                p.push(s.clone());
            }
        }
        parts
    }

    /// The stops this player has reached.
    pub fn reached(&self, store: &Store) -> Vec<Stamp> {
        let file = self.route().and_then(|id| store.route_file(id));
        let ids = &self.kept.doc.ids;
        file.map_or(Vec::new(), |(_, f)| {
            (f.progress.iter())
                .filter(|d| d.state == crate::store::DoneState::Reached)
                .filter_map(|d| ids.get(&d.waypoint).copied())
                .collect()
        })
    }

    pub fn shown(&self, theirs: bool, reached: &[Stamp]) -> Shown {
        let reached: BTreeSet<Stamp> = reached.iter().copied().collect();
        Shown {
            on: self.kept.on,
            theirs,
            route: self.route().map(String::from),
            reached: (self.kept.doc.ids.iter())
                .filter(|(_, s)| reached.contains(s))
                .map(|(l, _)| *l)
                .collect(),
            notes: self.notes.iter().map(|n| n.0.clone()).collect(),
        }
    }
}

#[cfg(test)]
mod tests;
