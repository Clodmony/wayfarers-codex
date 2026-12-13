//! Writes a made-up floor plan for the page's tests (stage 42): the
//! preview's made-up cave (`m31_07`, page-preview's `PREVIEW_PATHS`) as a
//! plans folder the DLL would write (`plans.json`, the plan, a picture per
//! floor), built by the real code from a made-up walkable floor:
//!
//!   cargo run -p codex-map --example plan-sample -- <folder>
//!
//! Floor 1 (height 60): a passage from the cave's mouth at (3640, 7248)
//! east to x 3764, 16 m wide, with a fog wall at x 3690. Floor 2 (height
//! 40): a room under the passage's east half (x 3700..3764, y
//! 7232..7268). A ramp leads down from the passage at x 3660 along its
//! south side to the room's west wall. No game data.

use std::collections::BTreeMap;

use codex_core::coords::{BlockId, MapName};
use codex_map::floorplan::{
    DungeonMesh, PLANS_FORMAT, PLANS_INDEX, PlanFace, PlanInput, PlansManifest, build_plan,
    write_plan,
};

/// A sheet of square faces from (x0, y0), nx × ny of `size` m, with the
/// heights `h(x, y)`, joined to each other; their ids, row by row.
fn sheet(
    m: &mut DungeonMesh,
    [x0, y0]: [f32; 2],
    [nx, ny]: [usize; 2],
    size: f32,
    h: impl Fn(f32, f32) -> f32,
) -> Vec<u32> {
    let first = m.faces.len() as u32;
    for j in 0..ny {
        for i in 0..nx {
            let (x, y) = (x0 + i as f32 * size, y0 + j as f32 * size);
            let pt = |x: f32, y: f32| [x, y, h(x, y)];
            m.faces.push(PlanFace {
                pts: vec![
                    pt(x, y),
                    pt(x + size, y),
                    pt(x + size, y + size),
                    pt(x, y + size),
                ],
            });
            let id = first + (j * nx + i) as u32;
            if i > 0 {
                m.adj.push((id - 1, id, size));
            }
            if j > 0 {
                m.adj.push((id - nx as u32, id, size));
            }
        }
    }
    (first..first + (nx * ny) as u32).collect()
}

fn main() {
    let out = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .expect("usage: plan-sample <folder>"),
    );
    std::fs::create_dir_all(&out).unwrap();
    let mut m = DungeonMesh::default();
    // The passage: 32 × 4 faces of 4 m.
    let passage = sheet(&mut m, [3636.0, 7240.0], [32, 4], 4.0, |_, _| 60.0);
    // The room: 16 × 9 faces, 20 m lower.
    let room = sheet(&mut m, [3700.0, 7232.0], [16, 9], 4.0, |_, _| 40.0);
    // The ramp: 10 faces along y 7256..7260, from 60 m at x 3660 to 40 m
    // at x 3700. Its first face lies under the passage's south edge (row
    // 3, column 6), its last beside the room's west wall (row 6).
    let ramp = sheet(&mut m, [3660.0, 7256.0], [10, 1], 4.0, |x, _| {
        60.0 - (x - 3660.0) * 0.5
    });
    m.adj.push((passage[3 * 32 + 6], ramp[0], 4.0));
    m.adj.push((ramp[9], room[6 * 16], 4.0));
    let input = PlanInput {
        shafts: vec![],
        marks: vec![("fog", [3690.0, 7248.0, 60.0])],
        entrance: Some([3640.0, 7248.0, 60.0]),
        // A way listed by hand (stage 47): a drop from the passage into
        // the room, through a grate.
        joins: vec![codex_map::pathgraph::Join {
            map: MapName::Overworld,
            from: [3650.0, 7246.0, 60.0],
            to: [3720.0, 7250.0, 40.0],
            two_way: false,
            kind: "drop",
            via: "through the grate",
        }],
    };
    let (plan, pictures) = build_plan(
        BlockId::from_parts(31, 7, 0, 0),
        MapName::Overworld,
        &m,
        &input,
    )
    .expect("a plan");
    let summary = write_plan(&out, &plan, &pictures, m.faces.len()).unwrap();
    let manifest = PlansManifest {
        format: PLANS_FORMAT,
        fingerprint: "sample".into(),
        dungeons: BTreeMap::from([(plan.block.clone(), summary)]),
        skipped: vec![],
        layout_error: None,
        build_seconds: 0.0,
    };
    std::fs::write(
        out.join(PLANS_INDEX),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    println!(
        "{}: {} floors, {} ways between them, bounds {:?}",
        plan.block,
        plan.floors.len(),
        plan.links.len(),
        plan.bounds
    );
}
