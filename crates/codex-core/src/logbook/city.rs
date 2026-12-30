//! Leyndell's name in what is recorded already.
//!
//! The capital's two states lie on one spot. Up to 0.5.9 the nearest grace
//! named the region, whichever state it was of, so that entries from the
//! Royal Capital can carry the Ashen Capital's name. They are put right
//! once it is certain: on the first playthrough, while the capital has not
//! burned, nobody can have been in the Ashen Capital. The timeline as it
//! was is kept beside the new one.

use super::*;

/// The timeline as it was before names were put right.
pub(super) const OLD_EVENTS: &str = "events.before-leyndell.jsonl";

/// So long the readings must agree (a character's own flags and numbers
/// can come a moment after the switch).
const SURE_MS: u64 = 10_000;

/// Whether the names were looked at since the switch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Check {
    #[default]
    Open,
    /// Not burned, first playthrough: since when.
    Since(u64),
    Done,
}

impl Book {
    /// Puts the names right, once it is certain; true when any was wrong.
    pub(super) fn city_step(&mut self, r: &Reading, cat: &Catalog, log: &mut Vec<String>) -> bool {
        if self.city == Check::Done {
            return false;
        }
        let first = (r.live).is_some_and(|l| l.level.is_some() && l.ng_cycle == Some(0));
        let whole = (self.flags.as_ref())
            .is_some_and(|f| !f.is_empty() && f.binary_search(&ASH_FLAG).is_err());
        let settled = self.last_t.is_some() && self.flags_wait.is_none() && self.held.is_empty();
        let (true, Some((ash, royal))) = (first && whole && settled, cat.leyndells()) else {
            self.city = Check::Open;
            return false;
        };
        let t = r.position.unix_ms;
        match self.city {
            Check::Since(s) if t.saturating_sub(s) >= SURE_MS => {}
            Check::Since(_) => return false,
            _ => {
                self.city = Check::Since(t);
                return false;
            }
        }
        self.city = Check::Done;
        match self.name_city(ash, royal, cat) {
            Ok(0) => false,
            Ok(n) => {
                log.push(format!("logbook: {n} entries of {ash} are {royal}'s now"));
                true
            }
            Err(e) => {
                log.push(format!("logbook: the names of {ash} stay: {e}"));
                false
            }
        }
    }

    fn name_city(&mut self, ash: &str, royal: &str, cat: &Catalog) -> std::io::Result<usize> {
        let fix = |e: &mut Event| {
            let mut any = false;
            let from = e.from.as_mut().map(|s| &mut s.region);
            for region in [Some(&mut e.region), from].into_iter().flatten() {
                if region.as_deref() == Some(ash) {
                    *region = Some(royal.into());
                    any = true;
                }
            }
            // The grace a travel landed at was the nearest one as well.
            if e.kind == "travel"
                && e.id.as_deref().and_then(catalog::ash_grace) == Some(true)
                && let (Some(m), Some(x), Some(y)) = (e.map, e.x, e.y)
                && let Some(g) = cat.grace_near(m, x, y, GRACE_LANDING_M, false)
            {
                e.what = g.name.clone();
                e.id = Some(g.id.clone());
                any = true;
            }
            any
        };
        let mut n = 0;
        let mut events = self.events.clone();
        for e in &mut events {
            n += usize::from(fix(e));
        }
        if n > 0
            && let Some(dir) = &self.dir
        {
            let path = dir.join("events.jsonl");
            let old = std::fs::read(&path)?;
            // Only the lines that change are written anew.
            let mut new = Vec::with_capacity(old.len());
            for line in old.split_inclusive(|&b| b == b'\n') {
                let e = serde_json::from_slice::<Event>(line).ok();
                match e.and_then(|mut e| fix(&mut e).then_some(e)) {
                    Some(e) => {
                        new.extend(serde_json::to_vec(&e)?);
                        new.push(b'\n');
                    }
                    None => new.extend_from_slice(line),
                }
            }
            let kept = dir.join(OLD_EVENTS);
            let io = |e| std::io::Error::other(format!("{e}"));
            if !kept.exists() {
                crate::store::write_atomic(&kept, &old).map_err(io)?;
            }
            crate::store::write_atomic(&path, &new).map_err(io)?;
        }
        self.events = events;
        if let Some(c) = self.totals.regions.remove(ash) {
            let r = self.totals.regions.entry(royal.into()).or_default();
            r.seen_ms += c.seen_ms;
            r.deaths += c.deaths;
            r.kills += c.kills;
            n += 1;
        }
        for k in self.totals.kill_params.values_mut() {
            if let Some(c) = k.regions.remove(ash) {
                *k.regions.entry(royal.into()).or_insert(0) += c;
                n += 1;
            }
        }
        self.dirty |= n > 0;
        Ok(n)
    }
}
