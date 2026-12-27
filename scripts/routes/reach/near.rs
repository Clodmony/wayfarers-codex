// near.rs : goes behind spread.rs in a copy of the source; reach.rs asks it
/// Metres from the nearest of `sources` to every point; shut steps are no way.
impl World {
    pub(crate) fn route_near(&self, ground: &Ground, closed: Option<&Closed>, sources: &[(usize, u32)], ends: &[Option<(usize, u32)>]) -> Vec<(f32, u32)> {
        let id = |n: (usize, u32)| ground.offset[n.0] + n.1 as usize;
        let mut at = vec![(f32::INFINITY, 0f32, u32::MAX); ground.total];
        let mut open = BinaryHeap::new();
        let key = |cost: f32, i: usize| u64::from(!cost.to_bits()) << 32 | i as u64;
        for (k, &s) in sources.iter().enumerate() { at[id(s)] = (0., 0., k as u32); open.push(key(0., id(s))); }
        while let Some(top) = open.pop() {
            let (d, i) = (f32::from_bits(!((top >> 32) as u32)), top as u32 as usize);
            let (cost, metres, from) = at[i];
            if d > cost { continue; }
            let gi = ground.offset.partition_point(|&o| o <= i) - 1; let o = ground.offset[gi]; let a = (i - o) as u32;
            let gated = closed.filter(|c| c.from[gi][a as usize]);
            for step in ground.steps(i) {
                let j = (step.to & !(SHUT | TOLD)) as usize;
                if step.risk >= OBSTRUCTION_COST_M || gated.is_some_and(|c| c.edges[gi].contains_key(&(a, (j - o) as u32))) { continue; }
                let c = d + step.len + step.risk;
                if c < at[j].0 { at[j] = (c, metres + step.len, from); open.push(key(c, j)); }
            }
            if ground.hops[i / 64] & (1 << (i % 64)) != 0 { for &k in self.from_node.get(&(gi, a)).into_iter().flatten() {
                if closed.is_some_and(|c| c.hops[k].is_some()) { continue; }
                let h = &self.hops[k]; let j = id(h.b); let c = d + h.cost;
                if c < at[j].0 { at[j] = (c, metres, from); open.push(key(c, j)); }
            } }
        }
        ends.iter().map(|e| e.map_or((f32::INFINITY, u32::MAX), |e| { let x = at[id(e)]; (if x.0.is_finite() { x.1 } else { f32::INFINITY }, x.2) })).collect()
    }
}
