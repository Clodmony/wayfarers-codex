//! Pull whole sight lines, then distribute the residual turn through
//! the room along them. All work is on a copy of a finished walking run.
use super::*;

pub(super) struct Band<'a> {
    pub ground: &'a Mesh,
    pub plan: &'a [P],
}

impl Band<'_> {
    pub(super) fn inside(&self, p: P) -> bool {
        const LIMIT: f64 = 9.75;
        self.plan.windows(2).any(|e| {
            // Most segments of a long run are far away from this probe.
            (0..2).all(|i| {
                p[i] >= e[0][i].min(e[1][i]) - LIMIT && p[i] <= e[0][i].max(e[1][i]) + LIMIT
            }) && dist(nearest(e[0], e[1], p), p) <= LIMIT
        })
    }

    // Distance to a closed set is 1-Lipschitz. A quarter metre of slack
    // between probes bounds every part of the segment to ten metres.
    fn link(&self, a: Site, b: Site, margin: f64) -> bool {
        // Reject a blocked sight line before sampling its entire length.
        if !self.ground.visible(a, b) {
            return false;
        }
        let n = (dist(a.p, b.p) * 2.).ceil().max(1.) as usize;
        (0..=n).all(|i| {
            let p = mix(a.p, b.p, i as f64 / n as f64);
            self.inside(p) && (margin == 0. || self.ground.closest(p).0 >= margin)
        })
    }

    fn pull(&self, input: &[Site], clearance: f64) -> Vec<Site> {
        let mut i = input.len() - 1;
        let mut out = vec![input[i]];
        while i > 0 {
            let a = input[i];
            let mut j = i - 1;
            let room = self.ground.closest(a.p).0.min(clearance);
            for (k, &b) in input[..j].iter().enumerate() {
                let margin = room.min(self.ground.closest(b.p).0);
                if dist(a.p, b.p) > 0.02
                    && self.link(b, a, margin)
                    && self.ground.same_side(&input[k..=i])
                {
                    j = k;
                    break;
                }
            }
            out.push(input[j]);
            i = j;
        }
        out.reverse();
        out
    }

    fn split(&self, input: &[Site]) -> Vec<Site> {
        let mut out = vec![input[0]];
        for e in input.windows(2) {
            let (a, b) = (e[0], e[1]);
            let n = (dist(a.p, b.p) / 1.15).ceil() as usize;
            if n > 1 {
                let mut k = 1;
                self.ground.trace(a, b, |p, face, q| {
                    while k < n && k as f64 <= project(a.p, b.p, q) * n as f64 {
                        let at = mix(a.p, b.p, k as f64 / n as f64);
                        if dist(p, q) > 1e-7 {
                            out.push(Site {
                                p: nearest(p, q, at),
                                face,
                            })
                        }
                        k += 1;
                    }
                });
            }
            out.push(b);
        }
        out
    }

    // Round in the space that's left after fitting. Try the longest
    // trim first. Both tangent contacts and the arc must be supported.
    fn round(&self, line: &[Site]) -> Vec<Site> {
        let mut out = vec![line[0]];
        for w in line.windows(3) {
            let (a, v, b) = (w[0], w[1], w[2]);
            let u = dist(a.p, v.p);
            let t = dist(v.p, b.p);
            let cos = ((a.p[0] - v.p[0]) * (b.p[0] - v.p[0])
                + (a.p[1] - v.p[1]) * (b.p[1] - v.p[1]))
                / (u * t);
            let mut rounded = false;
            if cos > -0.90 && u.min(t) > 0.35 {
                for scale in [0.46, 0.32, 0.22] {
                    let d = u.min(t) * scale;
                    let left = mix(v.p, a.p, d / u);
                    let right = mix(v.p, b.p, d / t);
                    let Some(curve) = (0..=4)
                        .map(|k| {
                            let j = k as f64 / 4.;
                            let p = mix(mix(left, v.p, j), mix(v.p, right, j), j);
                            self.ground.locate(p, None, 0.75)
                        })
                        .collect::<Option<Vec<_>>>()
                    else {
                        continue;
                    };
                    let floor = self.ground.closest(v.p).0.min(0.48);
                    if curve
                        .iter()
                        .all(|q| self.ground.closest(q.p).0 + 0.075 >= floor)
                        && self.link(*out.last().unwrap(), curve[0], 0.)
                        && curve.windows(2).all(|e| self.link(e[0], e[1], 0.))
                        && self.link(curve[4], b, 0.)
                        && self
                            .ground
                            .same_side(&[a, v, b, curve[4], curve[3], curve[2], curve[1], curve[0]])
                    {
                        out.extend(curve);
                        rounded = true;
                        break;
                    }
                }
            }
            if !rounded {
                out.push(v)
            }
        }
        out.push(*line.last().unwrap());
        out
    }

    fn fit(&self, line: &mut [Site], rounds: usize) {
        for r in 0..rounds {
            for i in (1..line.len() - 1).rev() {
                let (a, p, b) = (line[i - 1], line[i], line[i + 1]);
                let mid = mix(a.p, b.p, 0.5);
                let mut aim = mix(p.p, mid, 0.84);
                if r + 8 < rounds {
                    let (room, wall) = self.ground.closest(aim);
                    // Use the side we're already on. Taper the push on
                    // later passes to avoid bouncing in a narrow passage.
                    let d = dist(wall, p.p);
                    if room < 1.08 && d > 1e-6 {
                        let push = (1.08 - room) * if r + 12 >= rounds { 0.32 } else { 0.66 };
                        for (j, x) in aim[..2].iter_mut().enumerate() {
                            *x += push * (p.p[j] - wall[j]) / d
                        }
                    }
                }
                let mut clearance = None;
                for scale in [1., 0.5, 0.25, 0.125] {
                    let q = mix(p.p, aim, scale);
                    if dist(p.p, q) < 0.001 {
                        break;
                    }
                    let before = *clearance.get_or_insert_with(|| self.ground.closest(p.p).0);
                    if let Some(s) = self.ground.locate(q, None, 1.)
                        && self.ground.closest(s.p).0 + 0.002
                            >= before.min(if r + 8 >= rounds { 0.60 } else { 0.86 })
                        && self.link(a, s, 0.)
                        && self.link(s, b, 0.)
                        && self.ground.same_side(&[a, p, b, s])
                    {
                        line[i] = s;
                        break;
                    }
                }
            }
        }
    }

    pub fn refine(&self, seed: &[Site]) -> Option<Vec<Site>> {
        let mut line = self.split(&self.pull(seed, 0.55));
        self.fit(&mut line, 20);
        line = self.split(&self.pull(&line, 0.94));
        self.fit(&mut line, 24);
        self.finish(&line)
    }

    // Keep the short retry near the original bend. Use just the final
    // relaxation passes, without the early push away from nearby walls
    // that can make a short approach turn back or clip scenery.
    pub fn local(&self, seed: &[Site]) -> Option<Vec<Site>> {
        let mut line = self.split(&self.pull(seed, 0.55));
        self.fit(&mut line, 4);
        self.finish(&self.pull(&line, 0.94))
    }

    fn finish(&self, line: &[Site]) -> Option<Vec<Site>> {
        let line = self.round(line);
        line.windows(2)
            .all(|e| self.link(e[0], e[1], 0.))
            .then_some(line)
    }
}

pub(super) fn inset(ground: &Mesh, p: Site) -> Site {
    let (d, q) = ground.closest(p.p);
    let mut best = p;
    let mut room = d;
    if d > 0. && d < 1. {
        for t in [1., 0.75, 0.5, 0.25] {
            let mut goal = mix(q, p.p, 1. + t * (1. - d) / d);
            goal[2] = p.p[2];
            if let Some(s) = ground.locate(goal, None, 1.)
                && ground.visible(p, s)
                && ground.closest(s.p).0 > room
            {
                best = s;
                room = ground.closest(s.p).0;
            }
        }
    }
    best
}
