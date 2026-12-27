//! Offline comparisons of the displayed line. Keep the planner's answer
//! and the directed edge provenance together, including action boundaries.
use codex_core::{
    coords::MapName,
    navigate::inside_dungeons,
    paths::{Graph, Point},
};
use codex_map::{Result, regions::Regions};
use serde::Deserialize;
use serde_json::json;
use std::path::Path;

#[cfg(any(windows, test))]
#[path = "line_preview.rs"]
mod line_preview;
#[cfg(windows)]
#[path = "preview_stock.rs"]
pub mod stock;

fn read<T: serde::de::DeserializeOwned>(path: &str) -> Result<T> {
    serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}

#[derive(Deserialize)]
struct Request {
    map: String,
    from: Point,
    to: Point,
}

/// JSON array of {map, from, to}. One JSON line per successful graph search.
/// A line with steering corrections or missing provenance is not refinable.
pub fn walks(args: &[String]) -> Result<()> {
    let [dir, input] = args else {
        return Err("preview-walks <paths> <requests.json>".into());
    };
    let dir = Path::new(dir);
    let requests: Vec<Request> = read(input)?;
    for map in MapName::ALL {
        let name = map.as_str();
        if !requests.iter().any(|r| r.map == name) {
            continue;
        }
        let file =
            |ext: &str| std::fs::read(dir.join(format!("{name}.{ext}"))).map_err(|e| e.to_string());
        let bytes = file("bin")?;
        let index = file("regions.bin")?;
        let mut graph = Graph::from_bytes(&bytes)?;
        graph.set_dungeons(inside_dungeons(Some(dir), map));
        super::bind_actions(&mut graph, dir);
        let g = graph.open_walk();
        let regions =
            Regions::read(&index, &bytes, g.node_count() as u32).ok_or("invalid region index")?;
        for (id, r) in requests.iter().enumerate().filter(|(_, r)| r.map == name) {
            let [x, y, h] = r.to;
            let Ok(found) = g.find(r.from, true, [x, y], Some(h)) else {
                continue;
            };
            let nodes = found.nodes();
            let exact = nodes
                .iter()
                .map(|&n| g.position(n))
                .eq(found.points.iter().copied());
            let blocks: Vec<_> = nodes
                .iter()
                .map(|&n| regions.block(n).map(|b| b.name()))
                .collect();
            let gates = g.gates();
            let plain = |a, b| g.walk_edge(a, b) && g.descent_action(a, b).is_none();
            let mut locked = vec![true; found.points.len()];
            if exact {
                for (i, w) in nodes.windows(3).enumerate() {
                    let action = w
                        .iter()
                        .any(|n| gates.nodes.iter().any(|(lo, hi, _)| (*lo..*hi).contains(n)));
                    locked[i + 1] = action
                        || !w.windows(2).all(|v| plain(v[0], v[1]) && plain(v[1], v[0]))
                        || blocks[i].is_none()
                        || blocks[i] != blocks[i + 1]
                        || blocks[i + 1] != blocks[i + 2];
                }
            }
            println!(
                "{}",
                json!({"id":id,"map":name,"points":found.points,"nodes":nodes,"blocks":blocks,
                "locked":locked,"exact":exact,"length":found.length_m,"short":found.ends_short})
            );
        }
    }
    Ok(())
}
