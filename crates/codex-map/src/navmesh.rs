//! The game's navmeshes: one binder per map block,
//! `/map/mAA/mAA_BB_CC_DD/mAA_BB_CC_DD.nvmhktbnd.dcx`, holding Havok
//! tagfiles ([`crate::havok`]). The `n…hkx` files are the navmeshes the
//! game's AI walks on (`o…` is a simplified copy without most user edges,
//! `q…` clearance caches), one or more per block.
//!
//! A navmesh (`hkaiNavMesh`) is a list of faces (convex polygons), their
//! edges and vertices. Vertices are in the block's own coordinate frame,
//! the frame of the block's MSB and of the player's position
//! (`codex_core::coords`). An edge leads to the face across it
//! (`oppositeFace`, `0xFFFFFFFF` at a wall or the mesh's border). "User
//! edges" are extra links between faces up to about 20 m apart (slopes,
//! ledges, drops); on about a third of them one direction carries flag
//! `0x20`, read as "not this way" (docs/navigation-research.md).
//!
//! The layouts come from each file's own type table, so they follow a
//! patch that moves a field.

use crate::Result;
use crate::havok::{Tagfile, u32_le};

/// An edge whose direction carries this flag is not used (one-way links:
/// a drop the AI may take down but not up).
pub const USER_EDGE_BLOCKED: u8 = 0x20;

/// "No face": a wall or the mesh's border.
pub const NO_FACE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub start_edge: u32,
    pub start_user_edge: u32,
    pub edges: u16,
    pub user_edges: u16,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub a: u32,
    pub b: u32,
    /// The face across the edge (low 22 bits: face index; the high bits
    /// name another mesh section, never seen set), or [`NO_FACE`].
    pub opposite_face: u32,
    /// The edge across (a user edge's twin on the face it leads to), or
    /// [`NO_FACE`] when the file does not say.
    pub opposite_edge: u32,
    pub flags: u8,
}

impl Edge {
    /// The face across, within this mesh.
    pub fn opposite(&self) -> Option<u32> {
        (self.opposite_face != NO_FACE && self.opposite_face >> 22 == 0)
            .then_some(self.opposite_face & 0x3F_FFFF)
    }
}

/// A user edge's fall (stage 61): how far below the start it lands
/// (metres, down positive), and whether the way back up is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UserFall {
    pub depth: f32,
    pub two_way: bool,
    /// Where it starts: the middle of its own two vertices.
    pub start: [f32; 3],
}

/// One navmesh, in its block's coordinate frame (x east, y up, z north).
#[derive(Clone, Debug, Default)]
pub struct NavMesh {
    pub vertices: Vec<[f32; 3]>,
    pub faces: Vec<Face>,
    pub edges: Vec<Edge>,
}

/// Largest counts accepted (the biggest overworld block has well under a
/// million of each).
const MAX_COUNT: usize = 1 << 22;

impl NavMesh {
    /// Reads the `hkaiNavMesh` of a tagfile.
    pub fn read(hkx: &[u8]) -> Result<NavMesh> {
        let t = Tagfile::parse(hkx)?;
        let nm = t.type_named("hkaiNavMesh")?;
        let obj = t
            .item_of_type(nm)
            .ok_or("tagfile holds no hkaiNavMesh")?
            .offset;
        let face_t = t.type_named("hkaiNavMesh::Face")?;
        let edge_t = t.type_named("hkaiNavMesh::Edge")?;
        let face_size = t.type_size(face_t)?;
        let edge_size = t.type_size(edge_t)?;
        let f_start = t.field_offset(face_t, "startEdgeIndex")?;
        let f_user = t.field_offset(face_t, "startUserEdgeIndex")?;
        let f_num = t.field_offset(face_t, "numEdges")?;
        let f_num_user = t.field_offset(face_t, "numUserEdges")?;
        let e_a = t.field_offset(edge_t, "a")?;
        let e_b = t.field_offset(edge_t, "b")?;
        let e_face = t.field_offset(edge_t, "oppositeFace")?;
        let e_flags = t.field_offset(edge_t, "flags")?;
        let e_edge = t.field_offset(edge_t, "oppositeEdge").ok();

        let array = |field: &str| -> Result<(usize, usize)> {
            let (at, n) = t.array(obj + t.field_offset(nm, field)?)?;
            if n > MAX_COUNT {
                return Err(format!("navmesh has {n} {field}"));
            }
            Ok((at, n))
        };
        let b = hkx;
        let i16_le = |at: usize| -> Result<u16> {
            b.get(at..at + 2)
                .map(|s| u16::from_le_bytes([s[0], s[1]]))
                .ok_or_else(|| format!("navmesh truncated at {at:#x}"))
        };
        let f32_le = |at: usize| -> Result<f32> { u32_le(b, at).map(f32::from_bits) };

        let (vat, nv) = array("vertices")?;
        let vertices = (0..nv)
            .map(|i| {
                let at = vat + 16 * i;
                Ok([f32_le(at)?, f32_le(at + 4)?, f32_le(at + 8)?])
            })
            .collect::<Result<Vec<_>>>()?;
        let (eat, ne) = array("edges")?;
        let edges = (0..ne)
            .map(|i| {
                let at = eat + edge_size * i;
                Ok(Edge {
                    a: u32_le(b, at + e_a)?,
                    b: u32_le(b, at + e_b)?,
                    opposite_face: u32_le(b, at + e_face)?,
                    opposite_edge: match e_edge {
                        Some(o) => u32_le(b, at + o)?,
                        None => NO_FACE,
                    },
                    flags: *b.get(at + e_flags).ok_or("navmesh truncated")?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let (fat, nf) = array("faces")?;
        let faces = (0..nf)
            .map(|i| {
                let at = fat + face_size * i;
                Ok(Face {
                    start_edge: u32_le(b, at + f_start)?,
                    start_user_edge: u32_le(b, at + f_user)?,
                    edges: i16_le(at + f_num)?,
                    user_edges: i16_le(at + f_num_user)?,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let mesh = NavMesh {
            vertices,
            faces,
            edges,
        };
        mesh.check()?;
        Ok(mesh)
    }

    /// Every index in range, so later code may index without checks.
    fn check(&self) -> Result<()> {
        let (nv, ne, nf) = (
            self.vertices.len() as u32,
            self.edges.len() as u64,
            self.faces.len() as u32,
        );
        for f in &self.faces {
            let ok = |start: u32, n: u16| n == 0 || start as u64 + n as u64 <= ne;
            if !ok(f.start_edge, f.edges) || !ok(f.start_user_edge, f.user_edges) {
                return Err("navmesh face edges out of range".into());
            }
        }
        for e in &self.edges {
            if e.a >= nv || e.b >= nv || e.opposite().is_some_and(|f| f >= nf) {
                return Err("navmesh edge out of range".into());
            }
        }
        if self.vertices.iter().flatten().any(|v| !v.is_finite()) {
            return Err("navmesh vertex not a number".into());
        }
        Ok(())
    }

    /// The face's boundary edges, in order.
    pub fn face_edges(&self, f: usize) -> &[Edge] {
        let face = &self.faces[f];
        if face.edges == 0 {
            return &[];
        }
        let s = face.start_edge as usize;
        &self.edges[s..s + face.edges as usize]
    }

    /// The face's user edges.
    pub fn user_edges(&self, f: usize) -> &[Edge] {
        let face = &self.faces[f];
        // Faces without user edges start them at -1.
        if face.user_edges == 0 {
            return &[];
        }
        let s = face.start_user_edge as usize;
        &self.edges[s..s + face.user_edges as usize]
    }

    /// The fall of user edge `e` of face `f` (stage 61): it starts at the
    /// middle of its own two vertices and lands at the middle of its
    /// twin's on the face across (else that face's middle); the way back
    /// is its twin, open unless flagged [`USER_EDGE_BLOCKED`] (no twin:
    /// one way).
    pub fn user_edge_fall(&self, f: usize, e: &Edge) -> Option<UserFall> {
        let o = e.opposite()? as usize;
        if o >= self.faces.len() {
            return None;
        }
        let mid = |e: &Edge| {
            let (a, b) = (self.vertices[e.a as usize], self.vertices[e.b as usize]);
            [
                (a[0] + b[0]) / 2.0,
                (a[1] + b[1]) / 2.0,
                (a[2] + b[2]) / 2.0,
            ]
        };
        let start = mid(e);
        let twin = (e.opposite_edge != NO_FACE && e.opposite_edge >> 22 == 0)
            .then(|| self.edges.get((e.opposite_edge & 0x3F_FFFF) as usize))
            .flatten()
            .filter(|t| t.opposite() == Some(f as u32));
        let land = match twin {
            Some(t) => mid(t)[1],
            None => self.face_centre(o).0[1],
        };
        Some(UserFall {
            depth: start[1] - land,
            two_way: twin.is_some_and(|t| t.flags & USER_EDGE_BLOCKED == 0),
            start,
        })
    }

    /// The mean of the face's corners and its area (horizontal, m²).
    pub fn face_centre(&self, f: usize) -> ([f32; 3], f32) {
        let edges = self.face_edges(f);
        if edges.is_empty() {
            return ([0.0; 3], 0.0);
        }
        let mut c = [0.0f32; 3];
        let mut area = 0.0;
        for e in edges {
            let (a, b) = (self.vertices[e.a as usize], self.vertices[e.b as usize]);
            for k in 0..3 {
                c[k] += a[k];
            }
            area += a[0] * b[2] - b[0] * a[2];
        }
        let n = edges.len() as f32;
        ([c[0] / n, c[1] / n, c[2] / n], area.abs() / 2.0)
    }
}

/// The navmeshes in a block's navmesh binder (already out of its DCX), by
/// file name: the block's own (`n…hkx`) and its quarters' (`q…_0` to
/// `q…_3.hkx`). A tile whose ground is too large for one mesh leaves its
/// `n` file empty and holds its ground in four quarters (stage 50c:
/// Castle Sol's tile, m60_51_57); in the other tiles the quarters are
/// empty. Empty meshes are left out; the `o` files (a coarse mesh) are
/// not read.
pub fn read_binder(bnd: &[u8]) -> Result<Vec<(String, NavMesh)>> {
    let mut out = Vec::new();
    for f in crate::binder::parse(bnd)? {
        let base = f.name.rsplit(['\\', '/']).next().unwrap_or("").to_string();
        if !(base.starts_with('n') || base.starts_with('q')) || !base.ends_with(".hkx") {
            continue;
        }
        let bytes = bnd
            .get(f.offset as usize..(f.offset + f.size) as usize)
            .ok_or_else(|| format!("{base} out of the binder's range"))?;
        let mesh = NavMesh::read(bytes).map_err(|e| format!("{base}: {e}"))?;
        if base.starts_with('q') && mesh.faces.is_empty() {
            continue;
        }
        out.push((base, mesh));
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::havok::tests::{TestType, build};

    /// A navmesh tagfile in the game's layout: `verts` (x, y, z), faces
    /// as vertex lists with their neighbours (`None`: border) and user
    /// edges (target face, flags).
    pub struct TestFace {
        pub verts: Vec<u32>,
        pub across: Vec<Option<u32>>,
        pub user: Vec<(u32, u8)>,
    }

    pub fn navmesh_hkx(verts: &[[f32; 3]], faces: &[TestFace]) -> Vec<u8> {
        let mut edges: Vec<Edge> = Vec::new();
        let mut fs: Vec<Face> = Vec::new();
        for f in faces {
            let start = edges.len() as u32;
            for (k, &a) in f.verts.iter().enumerate() {
                let b = f.verts[(k + 1) % f.verts.len()];
                edges.push(Edge {
                    a,
                    b,
                    opposite_face: f.across[k].unwrap_or(NO_FACE),
                    opposite_edge: NO_FACE,
                    flags: 4,
                });
            }
            fs.push(Face {
                start_edge: start,
                start_user_edge: 0,
                edges: f.verts.len() as u16,
                user_edges: f.user.len() as u16,
            });
        }
        for (i, f) in faces.iter().enumerate() {
            fs[i].start_user_edge = edges.len() as u32;
            for &(to, flags) in &f.user {
                edges.push(Edge {
                    a: f.verts[0],
                    b: f.verts[1],
                    opposite_face: to,
                    opposite_edge: NO_FACE,
                    flags,
                });
            }
        }
        // DATA: the navmesh object (208 bytes), then faces, edges, vertices.
        let mut data = vec![0u8; 208];
        let faces_at = data.len();
        for f in &fs {
            data.extend_from_slice(&f.start_edge.to_le_bytes());
            data.extend_from_slice(&f.start_user_edge.to_le_bytes());
            data.extend_from_slice(&f.edges.to_le_bytes());
            data.extend_from_slice(&f.user_edges.to_le_bytes());
            data.extend_from_slice(&[0; 4]);
        }
        let edges_at = data.len();
        for e in &edges {
            data.extend_from_slice(&e.a.to_le_bytes());
            data.extend_from_slice(&e.b.to_le_bytes());
            data.extend_from_slice(&e.opposite_edge.to_le_bytes());
            data.extend_from_slice(&e.opposite_face.to_le_bytes());
            data.extend_from_slice(&[e.flags, 0, 0, 0]);
        }
        let verts_at = data.len();
        for v in verts {
            for c in v {
                data.extend_from_slice(&c.to_le_bytes());
            }
            data.extend_from_slice(&1f32.to_le_bytes());
        }
        // Array slots: items 2 (faces), 3 (edges), 4 (vertices).
        data[24..32].copy_from_slice(&2u64.to_le_bytes());
        data[40..48].copy_from_slice(&3u64.to_le_bytes());
        data[56..64].copy_from_slice(&4u64.to_le_bytes());
        let types = [
            TestType {
                name: "hkReferencedObject",
                parent: 0,
                size: 24,
                fields: &[("memSizeAndFlags", 16)],
            },
            TestType {
                name: "hkaiNavMesh",
                parent: 1,
                size: 208,
                fields: &[
                    ("faces", 24),
                    ("edges", 40),
                    ("vertices", 56),
                    ("faceData", 88),
                ],
            },
            TestType {
                name: "hkaiNavMesh::Face",
                parent: 0,
                size: 16,
                fields: &[
                    ("startEdgeIndex", 0),
                    ("startUserEdgeIndex", 4),
                    ("numEdges", 8),
                    ("numUserEdges", 10),
                ],
            },
            TestType {
                name: "hkaiNavMesh::Edge",
                parent: 0,
                size: 20,
                fields: &[
                    ("a", 0),
                    ("b", 4),
                    ("oppositeEdge", 8),
                    ("oppositeFace", 12),
                    ("flags", 16),
                ],
            },
            TestType {
                name: "hkVector4",
                parent: 0,
                size: 16,
                fields: &[],
            },
        ];
        build(
            &types,
            &data,
            &[
                (2, 0, 1),
                (3, faces_at, fs.len()),
                (4, edges_at, edges.len()),
                (5, verts_at, verts.len()),
            ],
        )
    }

    /// Two squares side by side, a user edge from the first to the second
    /// and a blocked one back.
    pub fn two_squares() -> Vec<u8> {
        let verts = [
            [0.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
            [4.0, 0.0, 4.0],
            [0.0, 0.0, 4.0],
            [8.0, 1.0, 0.0],
            [8.0, 1.0, 4.0],
        ];
        navmesh_hkx(
            &verts,
            &[
                TestFace {
                    verts: vec![0, 1, 2, 3],
                    across: vec![None, Some(1), None, None],
                    user: vec![(1, 0)],
                },
                TestFace {
                    verts: vec![1, 4, 5, 2],
                    across: vec![None, None, None, Some(0)],
                    user: vec![(0, USER_EDGE_BLOCKED)],
                },
            ],
        )
    }

    #[test]
    fn reads_a_navmesh_by_its_type_table() {
        let m = NavMesh::read(&two_squares()).unwrap();
        assert_eq!((m.vertices.len(), m.faces.len(), m.edges.len()), (6, 2, 10));
        assert_eq!(m.vertices[4], [8.0, 1.0, 0.0]);
        assert_eq!(m.face_edges(0)[1].opposite(), Some(1));
        assert_eq!(m.face_edges(0)[0].opposite(), None);
        assert_eq!(m.user_edges(1)[0].flags, USER_EDGE_BLOCKED);
        let (c, area) = m.face_centre(1);
        assert_eq!(c, [6.0, 0.5, 2.0]);
        assert!((area - 16.0).abs() < 1e-3);
    }

    #[test]
    fn reads_the_n_and_q_files_of_a_binder() {
        let hkx = two_squares();
        let empty = navmesh_hkx(&[], &[]);
        let bnd = crate::binder::tests::bnd4(&[
            ("N:\\x\\navimesh\\bind6\\n60_42_36_00_423600.hkx", &hkx),
            (
                "N:\\x\\navimesh\\bind6\\o60_42_36_00_423600.hkx",
                b"not read",
            ),
            ("N:\\x\\navimesh\\bind6\\q60_42_36_00_423600_0.hkx", &empty),
        ]);
        let meshes = read_binder(&bnd).unwrap();
        assert_eq!(meshes.len(), 1);
        assert_eq!(meshes[0].0, "n60_42_36_00_423600.hkx");
        assert_eq!(meshes[0].1.faces.len(), 2);
        // A tile too large for one mesh: an empty `n`, its ground in the
        // quarters (Castle Sol's, m60_51_57).
        let bnd = crate::binder::tests::bnd4(&[
            ("N:\\x\\navimesh\\bind6\\n60_51_57_00_515700.hkx", &empty),
            ("N:\\x\\navimesh\\bind6\\q60_51_57_00_515700_0.hkx", &hkx),
            ("N:\\x\\navimesh\\bind6\\q60_51_57_00_515700_1.hkx", &hkx),
        ]);
        let meshes = read_binder(&bnd).unwrap();
        let names: Vec<&str> = meshes.iter().map(|m| m.0.as_str()).collect();
        assert_eq!(
            names,
            [
                "n60_51_57_00_515700.hkx",
                "q60_51_57_00_515700_0.hkx",
                "q60_51_57_00_515700_1.hkx"
            ]
        );
    }

    #[test]
    fn out_of_range_indices_are_refused() {
        let verts = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let bad_face = navmesh_hkx(
            &verts,
            &[TestFace {
                verts: vec![0, 1, 2],
                across: vec![Some(5), None, None],
                user: vec![],
            }],
        );
        assert!(
            NavMesh::read(&bad_face)
                .unwrap_err()
                .contains("out of range")
        );
        let bad_vertex = navmesh_hkx(
            &verts,
            &[TestFace {
                verts: vec![0, 1, 9],
                across: vec![None, None, None],
                user: vec![],
            }],
        );
        assert!(NavMesh::read(&bad_vertex).is_err());
    }

    /// The Church of Elleh block as research D read it, when its extracted
    /// binder is in `CODEX_NAVMESH_DIR` (scratch only; never in the repo).
    #[test]
    fn reads_the_elleh_block_if_given() {
        let Some(dir) = std::env::var_os("CODEX_NAVMESH_DIR") else {
            return;
        };
        let p = std::path::Path::new(&dir).join("m60/m60_42_36_00/m60_42_36_00.nvmhktbnd.dcx");
        let meshes = read_binder(&std::fs::read(p).unwrap()).unwrap();
        let m = &meshes[0].1;
        assert_eq!(
            (m.faces.len(), m.edges.len(), m.vertices.len()),
            (12687, 61124, 43597)
        );
        let user: usize = m.faces.iter().map(|f| f.user_edges as usize).sum();
        assert_eq!(user, 13892);
    }
}
