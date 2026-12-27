//! Evidence for one-way navmesh descents. Keep each collision family
//! independent. At a block boundary merge the two profiles in map
//! coordinates before looking for a single clear fall column.
use super::{Block, Catalog, Frame, Kind, Layer, Part, Point, segment_clear, support_below};
use crate::{Result, regions::Regions};
use codex_core::{
    coords::{BlockId, WorldMapper},
    paths::{DROP_BLOCKED, DROP_PENDING, DROP_SUPPORTED, DROP_TRIAL, Graph},
};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Evidence {
    #[default]
    Blocked,
    Opening,
    Supported,
}

#[derive(Clone, Copy)]
struct Sample {
    top: Option<f32>,
    bottom: Option<f32>,
    open: bool,
}

impl Sample {
    fn merge(&mut self, other: Self) {
        let highest = |a: Option<f32>, b| a.into_iter().chain(b).max_by(f32::total_cmp);
        self.top = highest(self.top, other.top);
        self.bottom = highest(self.bottom, other.bottom);
        self.open &= other.open;
    }
}

fn profile(ground: &Block, assets: &Block, from: Point, to: Point) -> Vec<Sample> {
    let [x, y, z] = from;
    let [u, v, w] = to;
    let n = (((u - x).hypot(v - y) / 0.20).ceil() as usize).clamp(2, 256);
    let support = |x, y, h: f32| {
        [ground, assets]
            .into_iter()
            .filter_map(|b| support_below(b, [x, y, h + 0.4]).map(|s| s.0))
            .max_by(f32::total_cmp)
    };
    // Allow a small step at the feet. Test the horizontal approaches
    // and the vertical column separately, never the diagonal chord.
    let clear = |a, b| {
        segment_clear(ground, a, b, 0.30, 1.80)
            && (assets.triangles() == 0 || segment_clear(assets, a, b, 0.30, 1.80))
    };
    let start = [x, y, z + 0.35];
    let end = [u, v, w + 0.35];
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let p = [x + t * (u - x), y + t * (v - y), start[2]];
            let q = [p[0], p[1], end[2]];
            Sample {
                top: support(p[0], p[1], z),
                bottom: support(p[0], p[1], w),
                open: clear(p, q) && clear(start, p) && clear(q, end),
            }
        })
        .collect()
}

fn evidence(samples: &[Sample], z: f32, w: f32) -> Evidence {
    let near = |a: Option<f32>, b: f32| a.is_some_and(|h| (h - b).abs() <= 0.45);
    let mut result = Evidence::Blocked;
    for (i, s) in samples.iter().enumerate() {
        if !s.open {
            continue;
        }
        result = Evidence::Opening;
        // A short overhang lets the body clear the upper lip. The
        // landing must support the whole walk out of the column.
        if near(samples[0].top, z)
            && samples[..i.saturating_sub(3)]
                .iter()
                .all(|s| near(s.top, z))
            && samples[i..].iter().all(|s| near(s.bottom, w))
        {
            return Evidence::Supported;
        }
    }
    result
}

pub fn member(layer: Layer, label: &str, p: &Part) -> bool {
    match p.kind {
        Kind::Asset => {
            label
                == format!(
                    "{}_{}.hkx",
                    p.model,
                    if layer == Layer::AssetHigh { 'h' } else { 'l' }
                )
        }
        Kind::Collision => true,
        Kind::Connect => false,
    }
}

#[derive(Clone, Debug)]
pub struct Survey {
    pub nodes: [u32; 2],
    pub blocks: [BlockId; 2],
    pub families: [Evidence; 2],
}
impl Survey {
    pub fn decision(&self) -> u8 {
        match self.families {
            [Evidence::Blocked, Evidence::Blocked] => DROP_BLOCKED,
            [Evidence::Supported, Evidence::Supported] => DROP_SUPPORTED,
            _ if self.blocks == [BlockId::from_parts(10, 0, 0, 0); 2] => DROP_TRIAL,
            _ => DROP_PENDING,
        }
    }
}

/// Stream each block exactly once per family. Only the sparse boundary
/// samples survive while another block is being decoded.
pub fn survey(
    catalog: &mut Catalog,
    mapper: &WorldMapper,
    graph: &Graph,
    regions: &Regions<'_>,
    progress: impl FnMut(),
) -> Result<Vec<Survey>> {
    survey_links(catalog, mapper, graph, regions, &[], |_, _| {}, progress)
}

/// Check only links across breaks in the field mesh. A normal stair
/// or bend can have a blocked chord between two cell centres.
pub(crate) fn survey_links(
    catalog: &mut Catalog,
    mapper: &WorldMapper,
    graph: &Graph,
    regions: &Regions<'_>,
    links: &[(u32, u32)],
    mut wall: impl FnMut(u32, u32),
    mut progress: impl FnMut(),
) -> Result<Vec<Survey>> {
    let mut groups: BTreeMap<i32, Vec<usize>> = BTreeMap::new();
    let mut steps = HashMap::<i32, Vec<(u32, u32)>>::new();
    for &(a, b) in links {
        if (graph.position(a)[2] - graph.position(b)[2]).abs() > 2.5 {
            continue;
        }
        let (Some(from), Some(to)) = (regions.block(a), regions.block(b)) else {
            continue;
        };
        if from.is_grid() && to.is_grid() {
            groups.entry(from.0).or_default();
            steps.entry(from.0).or_default().push((a, b));
            if from != to {
                groups.entry(to.0).or_default();
                steps.entry(to.0).or_default().push((a, b));
            }
        }
    }
    let mut rows = Vec::new();
    for (a, b) in graph.drop_candidates() {
        let blocks = [
            regions.block(a).ok_or("missing source block")?,
            regions.block(b).ok_or("missing landing block")?,
        ];
        groups.entry(blocks[0].0).or_default().push(rows.len());
        if blocks[0] != blocks[1] {
            groups.entry(blocks[1].0).or_default().push(rows.len());
        }
        rows.push(Survey {
            nodes: [a, b],
            blocks,
            families: Default::default(),
        });
    }
    let mut seams = HashMap::<(usize, usize), Vec<Sample>>::new();
    for (k, edges) in groups {
        let id = BlockId(k);
        let frame = Frame::mapped(id, graph.map, mapper)
            .ok_or_else(|| format!("missing drop conversion {}", id.name()))?;
        let parts = catalog.parts(id)?;
        for (f, (terrain, props)) in [
            (Layer::Low, Layer::AssetLow),
            (Layer::High, Layer::AssetHigh),
        ]
        .into_iter()
        .enumerate()
        {
            let (ground, report) =
                catalog.load(frame, &parts, terrain, |l, p| member(terrain, l, p))?;
            let (assets, other) = catalog.load(frame, &parts, props, |l, p| member(props, l, p))?;
            if ground.triangles() == 0 || !report.errors.is_empty() || !other.errors.is_empty() {
                return Err(format!(
                    "incomplete drop collision {} {terrain:?}",
                    id.name()
                ));
            }
            // Some walls exist only in the low family. Look for a
            // torso obstruction extending above a jump, not a low rail
            // or the floor of a slope. Keep the edge at a cost.
            for &(a, b) in steps.get(&k).into_iter().flatten() {
                let [p, q] = [a, b].map(|n| graph.position(n));
                let blocked = |block: &Block| {
                    let hit = |h| {
                        !segment_clear(
                            block,
                            [p[0], p[1], p[2] + h],
                            [q[0], q[1], q[2] + h],
                            0.18,
                            0.7,
                        )
                    };
                    block.triangles() != 0
                        && block.contains([p[0], p[1]], 0.18)
                        && block.contains([q[0], q[1]], 0.18)
                        && hit(0.75)
                        && hit(1.50)
                };
                if blocked(&ground) || blocked(&assets) {
                    wall(a, b);
                }
            }
            for &i in &edges {
                let row = &mut rows[i];
                let [a, b] = row.nodes.map(|n| graph.position(n));
                let mut samples = profile(&ground, &assets, a, b);
                if row.blocks[0] != row.blocks[1] {
                    let Some(other) = seams.remove(&(i, f)) else {
                        seams.insert((i, f), samples);
                        continue;
                    };
                    for (s, o) in samples.iter_mut().zip(other) {
                        s.merge(o);
                    }
                }
                row.families[f] = evidence(&samples, a[2], b[2]);
            }
        }
        progress();
    }
    if !seams.is_empty() {
        return Err("unpaired drop samples".into());
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seam_requires_clearance_from_both_blocks_and_support_on_the_same_column() {
        let top = Sample {
            top: Some(20.),
            bottom: None,
            open: false,
        };
        let air = Sample {
            top: None,
            bottom: None,
            open: true,
        };
        let ground = Sample {
            bottom: Some(10.),
            ..air
        };
        let mut p = [top, top, air, air, air];
        assert_eq!(evidence(&p, 20., 10.), Evidence::Opening);
        for s in &mut p[2..] {
            s.merge(ground);
        }
        assert_eq!(evidence(&p, 20., 10.), Evidence::Supported);
        for s in &mut p[2..] {
            s.merge(Sample { open: false, ..air });
        }
        assert_eq!(evidence(&p, 20., 10.), Evidence::Blocked);
    }
}
