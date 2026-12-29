//! What a mod's own collision file changes of an object's shape.
use super::{Catalog, Member, Point, join};
use crate::{Result, binder, game::decompress_dcx};
use std::collections::BTreeMap;

/// Edge of the cells a shape is told by in metres. A castle's wall is one
/// object: one box around it would hold its whole yard.
const CELL_M: f32 = 8.;
/// So many cells at most, larger ones for an object with more.
const CELLS: usize = 512;

/// An object's shape beside the game's own.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// The same file, or nothing to bump into before and after.
    Same,
    /// Another one: boxes that hold every face of both, in the object's own
    /// metres.
    Within(Vec<[Point; 2]>),
    /// Another one that cannot be measured.
    Unknown,
}

/// The faces of every shape in an object's binder.
fn faces(binder: &[u8]) -> Result<Vec<[Point; 3]>> {
    let mut all = Vec::new();
    for f in binder::parse(binder)? {
        if !f.name.to_ascii_lowercase().ends_with(".hkx") {
            continue;
        }
        let end = f.offset.checked_add(f.size).ok_or("asset size overflow")?;
        let data = binder
            .get(f.offset as usize..end as usize)
            .ok_or("asset member outside binder")?;
        let m = Member::read(data, None)?;
        if !m.unsupported.is_empty() {
            return Err(format!("{}: {:?}", f.name, m.unsupported));
        }
        all.extend(m.faces());
    }
    Ok(all)
}

fn around(face: &[Point; 3]) -> [Point; 2] {
    face.map(|p| [p, p]).into_iter().reduce(join).unwrap()
}

/// The faces by the cells they lie in, a box for each cell.
fn boxes(faces: &[[Point; 3]]) -> Vec<[Point; 2]> {
    let Some(all) = faces.iter().map(around).reduce(join) else {
        return Vec::new();
    };
    let long = |[lo, hi]: [Point; 2]| (0..3).map(|i| hi[i] - lo[i]).fold(0., f32::max);
    if long(all) <= CELL_M {
        return vec![all];
    }
    let mut cell = CELL_M.max(long(all) / 256.);
    loop {
        let mut out: BTreeMap<[i32; 3], [Point; 2]> = BTreeMap::new();
        // Faces larger than a cell are halved at their longest side.
        let mut left = faces.to_vec();
        while out.len() <= CELLS
            && let Some(face) = left.pop()
        {
            let size = around(&face);
            if long(size) > cell {
                let side = |i: usize| {
                    let (a, b) = (face[i], face[(i + 1) % 3]);
                    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>()
                };
                let i = (0..3).max_by(|&a, &b| side(a).total_cmp(&side(b))).unwrap();
                let [a, b, c] = [face[i], face[(i + 1) % 3], face[(i + 2) % 3]];
                let mid = std::array::from_fn(|k| (a[k] + b[k]) * 0.5);
                left.extend([[a, mid, c], [mid, b, c]]);
                continue;
            }
            let key =
                std::array::from_fn(|k| ((size[0][k] + size[1][k]) * 0.5 / cell).floor() as i32);
            out.entry(key)
                .and_modify(|b| *b = join(*b, size))
                .or_insert(size);
        }
        if out.len() <= CELLS {
            return out.into_values().collect();
        }
        cell *= 2.;
    }
}

impl Catalog<'_> {
    /// Compares a mod's files of one object (the fine and the coarse one,
    /// packed as they lie in its folder) with the game's own at the same
    /// paths. What it keeps as it is does not count.
    pub fn changed_shape(&mut self, files: &[(&str, Vec<u8>)]) -> Shape {
        let mut all = Vec::new();
        for (path, new) in files {
            match self.changed_faces(path, new) {
                Ok(faces) => all.extend(faces),
                Err(_) => return Shape::Unknown,
            }
        }
        match boxes(&all) {
            b if b.is_empty() => Shape::Same,
            b => Shape::Within(b),
        }
    }

    /// The faces of a changed file, the game's and the mod's.
    fn changed_faces(&mut self, path: &str, new: &[u8]) -> Result<Vec<[Point; 3]>> {
        let new = decompress_dcx(self.decoder, new)?;
        let mut all = Vec::new();
        if self.has(path) {
            let stock = self.read(path)?;
            if stock == new {
                return Ok(all);
            }
            all = faces(&stock)?;
        }
        all.extend(faces(&new)?);
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A yard 100 m wide: a wall on its west side and one on its south side.
    #[test]
    fn a_large_object_is_told_by_its_faces_and_not_by_the_yard_between_them() {
        let wall = |a: [f32; 2], b: [f32; 2]| {
            let at = |p: [f32; 2], y| [p[0], y, p[1]];
            [
                [at(a, 0.), at(b, 0.), at(b, 6.)],
                [at(a, 0.), at(b, 6.), at(a, 6.)],
            ]
        };
        let faces = [wall([0., 0.], [0., 100.]), wall([0., 0.], [100., 0.])].concat();
        let all = boxes(&faces);
        assert!((20..200).contains(&all.len()), "{}", all.len());
        let holds = |x: f32, z: f32| {
            let p = [x, 3., z];
            (all.iter()).any(|[lo, hi]| (0..3).all(|i| lo[i] <= p[i] && p[i] <= hi[i]))
        };
        for k in 0..=100 {
            assert!(holds(0., k as f32) && holds(k as f32, 0.), "{k}");
        }
        assert!(!holds(50., 50.) && !holds(12., 12.));
    }

    #[test]
    fn a_small_object_is_one_box_and_a_huge_one_a_limited_number() {
        let face = |s: f32| [[0., 0., 0.], [s, 0., 0.], [0., s, s]];
        assert_eq!(boxes(&[face(3.)]), [[[0.; 3], [3.; 3]]]);
        assert!(boxes(&[]).is_empty());
        let huge = boxes(&[face(3000.)]);
        assert!((50..=CELLS).contains(&huge.len()), "{}", huge.len());
    }
}
