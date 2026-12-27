//! Offline, directed audit of the same records the live search reads.
use codex_core::coords::MapName;
use codex_core::navigate::{LINKS_FILE, inside_dungeons, read_climbs, read_fall_ways};
use codex_core::paths::{Graph, Link, World};
use codex_core::ways::WorldState;
use serde_json::json;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::Arc;

pub fn report(dir: &str, destination: &str) -> Result<(), String> {
    let root = Path::new(dir);
    let state = super::census_state().unwrap_or_else(WorldState::observed);
    let read = |name: &str| std::fs::read(root.join(name)).map_err(|e| format!("{name}: {e}"));
    let manifest: codex_map::pathgraph::PathManifest =
        serde_json::from_slice(&read("paths.json")?).map_err(|e| e.to_string())?;
    let mut unplaced = manifest.unplaced;
    let mut links: Vec<Link> =
        serde_json::from_slice(&read(LINKS_FILE)?).map_err(|e| e.to_string())?;
    codex_core::ways::actions::deduplicate(&mut links);
    let mut graphs = Vec::new();
    let mut out = BufWriter::new(std::fs::File::create(destination).map_err(|e| e.to_string())?);
    let mut count = 0usize;
    let mut record = |row: serde_json::Value| -> Result<(), String> {
        count += 1;
        writeln!(out, "{row}").map_err(|e| e.to_string())
    };
    for map in MapName::ALL {
        let name = map.as_str();
        let stats = manifest
            .maps
            .get(name)
            .ok_or_else(|| format!("missing {name}"))?;
        unplaced.extend(stats.unplaced_actions.iter().cloned());
        unplaced.extend(stats.joins_dead.iter().cloned());
        let bytes = read(&format!("{name}.bin"))?;
        let mut graph = Graph::from_bytes(&bytes)?;
        graph.set_dungeons(inside_dungeons(Some(root), map));
        graph.set_fall_ways(&read_fall_ways(Some(root), map));
        graph.set_climbs(&read_climbs(Some(root), map));
        graph.set_leaps(&codex_core::navigate::read_leaps(Some(root), map));
        graph.bind_link_drops(&links);
        if let Some(Err(said)) = codex_core::navigate::bind_drops(&mut graph, root, &bytes) {
            eprintln!("{said}");
        }
        graphs.push(Arc::new(graph));
    }
    let world = World::new(graphs.clone(), &links);
    // The shaft barrier and the world hop can name the exact same
    // directed pair. Emit the transit with the actual markers once.
    let mut transit = std::collections::HashSet::new();
    for (i, l) in links
        .iter()
        .enumerate()
        .filter(|(_, l)| l.from.map == l.to.map)
    {
        for back in [false, true] {
            if let Some(edge) = world.link_regions(i, back) {
                transit.insert((l.from.map, l.entity, l.kind.as_str(), edge));
            }
        }
    }
    for graph in graphs {
        let map = graph.map;
        let name = map.as_str();
        let table = graph.gates();
        for &(start, end, k) in &table.nodes {
            let g = &table.gates[k as usize];
            record(
                json!({"map":name,"range":[start,end],"origin":g,"predicate":g.predicate(&state)}),
            )?;
        }
        for &(from, to, k) in &table.edges {
            let g = &table.gates[k as usize];
            if !graph.edges(from).contains(&to) {
                unplaced.push(format!(
                    "{name} {from} -> {to}: no directed edge for gate {}",
                    g.id
                ));
                continue;
            }
            if transit.contains(&(map, g.id, g.kind.as_str(), [from, to])) {
                continue;
            }
            let mut action = g.action(map, graph.position(from), graph.position(to), &state);
            action.regions = Some([from, to]);
            record(json!({"kind":g.kind,"edge":[from,to],"action":action}))?;
        }
        for way in read_fall_ways(Some(root), map) {
            if way.cut {
                unplaced.push(format!("{name} {} -> {}: lethal fall", way.from, way.to));
                continue;
            }
            if way.from as usize >= graph.node_count() || !graph.edges(way.from).contains(&way.to) {
                unplaced.push(format!(
                    "{name} {} -> {}: missing directed edge",
                    way.from, way.to
                ));
            }
        }
        for a in 0..graph.node_count() as u32 {
            for b in graph.edges(a) {
                if let Some(action) = graph.descent_action(a, b)
                    && !transit.contains(&(map, action.entity, "descent", [a, b]))
                {
                    record(json!({"kind":"descent","edge":[a,b],"action":action}))?;
                }
            }
        }
    }
    for (i, link) in links.iter().enumerate() {
        for back in [false, true] {
            if let Some(mut action) = link.action(back, &state) {
                action.regions = world.link_regions(i, back);
                record(json!({"kind":link.kind,"placed":world.is_placed(i),"action":action}))?;
            }
        }
    }
    unplaced.extend(world.unplaced_reasons);
    let actions = count;
    for reason in &unplaced {
        writeln!(out, "{}", json!({"unplaced":reason})).map_err(|e| e.to_string())?;
    }
    out.flush().map_err(|e| e.to_string())?;
    println!(
        "actions finished: {actions} records, {} placement diagnostics",
        unplaced.len()
    );
    Ok(())
}
