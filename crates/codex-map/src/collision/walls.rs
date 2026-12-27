//! File evidence for live walking obstructions. Large castle pieces
//! often live in the 512 m or 1 km layout covering the player's tile.
use super::{Block, Catalog, Frame, Kind, Layer, Point, drops};
use crate::Result;
use codex_core::{
    coords::{BlockId, MapName, WorldMapper},
    walls::{Backing, Evidence, Link, Sweep},
};

/// Parent layouts are centred on the square of child tiles. Keep this
/// local to MSB placements. It says nothing about the live player frame.
pub fn layouts(id: BlockId, map: MapName, mapper: &WorldMapper) -> Vec<Frame> {
    let Some(tile) = Frame::mapped(id, map, mapper) else {
        return Vec::new();
    };
    let mut frames = vec![tile];
    if id.is_grid() {
        for level in 1..=2 {
            let n = 1 << level;
            let parent = BlockId::from_parts(id.area(), id.block() / n, id.region() / n, level);
            let mut origin = tile.origin;
            let shift = |k: u8| f32::from(n - 1) * 128. - f32::from(k % n) * 256.;
            origin[0] += shift(id.block());
            origin[1] -= shift(id.region());
            frames.push(Frame {
                id: parent,
                origin,
                ..tile
            });
        }
    }
    frames
}

pub fn ray(layers: &[Block], a: Point, b: Point) -> Option<Point> {
    let dist = |p: &Point| (p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2) + (p[2] - a[2]).powi(2);
    layers
        .iter()
        .filter_map(|layer| layer.ray(a, b))
        .min_by(|p, q| dist(p).total_cmp(&dist(q)))
}

impl Catalog<'_> {
    /// No characters or ConnectCollision. Only the main placed body
    /// members, never alternate broken pieces or animation variants.
    pub fn wall_layers(
        &mut self,
        frame: Frame,
        centre: [f32; 2],
        half: f32,
        accept: impl Fn(&str) -> bool,
    ) -> Result<Vec<Block>> {
        let parts = self.parts(frame.id)?;
        let mut layers = Vec::new();
        for layer in [Layer::Low, Layer::High, Layer::AssetLow, Layer::AssetHigh] {
            if frame.id.is_grid()
                && frame.id.index() != 0
                && matches!(layer, Layer::Low | Layer::High)
            {
                continue;
            }
            let (block, report) =
                self.load_window(frame, &parts, layer, centre, half, |name, part| {
                    drops::member(layer, name, part)
                        && (part.kind != Kind::Asset || accept(&part.model))
                })?;
            // Some asset binders include unsupported alternate shapes.
            // Only decoded triangles can corroborate a live obstruction.
            if !report.errors.is_empty() {
                return Err("could not decode wall collision".into());
            }
            if block.triangles() > 0 {
                layers.push(block);
            }
        }
        Ok(layers)
    }

    pub fn wall_backing(
        &mut self,
        id: BlockId,
        link: Link,
        mapper: &WorldMapper,
        asset: impl Fn(&str) -> Backing,
    ) -> Backing {
        let [a, b] = link.ends;
        let centre = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let half = (a[0] - b[0]).hypot(a[1] - b[1]) * 0.5 + 5.;
        let mut layers = Vec::new();
        for frame in layouts(id, link.map, mapper) {
            match self.wall_layers(frame, centre, half, |model| asset(model) != Backing::Absent) {
                Ok(blocks) => layers.extend(blocks),
                Err(_) => return Backing::Absent,
            }
        }
        if Sweep::measure(link, |a, b| ray(&layers, a, b)) != Evidence::Wall {
            return Backing::Absent;
        }
        // Rebuild the small window without unclassified assets. If
        // those were necessary even for support, require player input.
        let fixed = Block::active_window(layers[0].frame, centre, half, layers, |s| {
            Some(
                !matches!(s.layer, Some(Layer::AssetLow | Layer::AssetHigh))
                    || s.member
                        .split_once("_l.hkx")
                        .or_else(|| s.member.split_once("_h.hkx"))
                        .is_some_and(|(model, _)| asset(model) == Backing::Fixed),
            )
        });
        if fixed.is_ok_and(|block| Sweep::measure(link, |a, b| block.ray(a, b)) == Evidence::Wall) {
            Backing::Fixed
        } else {
            Backing::Uncertain
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_children_agree_on_the_large_layouts_origin() {
        let mapper = WorldMapper::new(vec![]);
        let child = |x, y| {
            layouts(
                BlockId::from_parts(60, x, y, 0),
                MapName::Overworld,
                &mapper,
            )
        };
        let a = child(35, 50);
        assert_eq!(a[1].id, BlockId::from_parts(60, 17, 25, 1));
        assert_eq!(a[1].origin, [1792., 3584., 0.]);
        assert_eq!(a[1].origin, child(34, 51)[1].origin);
        assert_eq!(a[2].origin, child(32, 48)[2].origin);
    }
}
