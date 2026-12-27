//! Compare display geometry on fixed offline walks and a local face
//! export. No changes to graph costs, searches, path files or live code.
use codex_core::pull::{Mesh, P, Plan, Poly, ordinary};
use codex_core::{
    coords::{BlockId, MapName},
    navigate::inside_dungeons,
    paths::Graph,
};
use codex_map::Result;
use serde::Deserialize;
use std::{collections::HashMap, io::BufRead, path::Path, time::Instant};
fn dist(a: P, b: P) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}
#[derive(Deserialize)]
struct Tile {
    tile: String,
    faces: Option<Vec<Poly>>,
}

#[derive(Deserialize)]
struct Walk {
    id: usize,
    map: String,
    points: Vec<P>,
    nodes: Vec<u32>,
    blocks: Vec<String>,
}

pub(super) fn run(args: &[String]) -> Result<()> {
    let mut trials = if let [_, _, _, path] = args {
        Some(std::fs::File::create(path).map_err(|e| e.to_string())?)
    } else {
        None
    };
    let [dir, input, surface, ..] = args else {
        return Err("preview-pull <paths> <walks.json> <faces.jsonl> [variants.jsonl]".into());
    };
    let walks: Vec<Walk> =
        serde_json::from_slice(&std::fs::read(input).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let mut stock = HashMap::new();
    for line in
        std::io::BufReader::new(std::fs::File::open(surface).map_err(|e| e.to_string())?).lines()
    {
        let row: Tile =
            serde_json::from_str(&line.map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        if let Some(faces) = row.faces {
            stock.insert(row.tile, faces);
        }
    }
    let dir = Path::new(dir);
    for map in MapName::ALL {
        if !walks.iter().any(|w| w.map == map.as_str()) {
            continue;
        }
        let data =
            std::fs::read(codex_map::pathgraph::graph_path(dir, map)).map_err(|e| e.to_string())?;
        let mut graph = Graph::from_bytes(&data)?;
        graph.set_dungeons(inside_dungeons(Some(dir), map));
        super::bind_actions(&mut graph, dir);
        let graph = graph.open_walk();
        for w in walks.iter().filter(|w| w.map == map.as_str()) {
            let mut tiles = Vec::new();
            for name in &w.blocks {
                let tile = BlockId::parse(name).ok_or("invalid tile")?;
                if !tiles.iter().any(|&(t, _)| tile == t) {
                    tiles.push((tile, stock.get(name).ok_or("missing tile")?.as_slice()));
                }
            }
            let now = Instant::now();
            let mesh = Mesh::build(&tiles, |a, b| ordinary(&graph, a, b));
            let build = now.elapsed().as_micros();
            let now = Instant::now();
            let plan = Plan::new(
                &graph,
                &w.points
                    .iter()
                    .map(|p| p.map(|x| x as f32))
                    .collect::<Vec<_>>(),
            );
            let pieces = plan.solve(&mesh);
            let solve = now.elapsed().as_micros();
            let (cheap, bad) = plan.cheap(&mesh);
            if let Some(out) = trials.as_mut() {
                variants(&plan, w, &mesh, out)?;
            }
            println!(
                "{}",
                serde_json::json!({"id":w.id,"actions":plan.locked,"pieces":pieces,"cheap":cheap,"bad":bad,
                "welds":mesh.welds,"triangles":mesh.size(),"build":build,"solve":solve})
            );
        }
    }
    Ok(())
}

fn variants(plan: &Plan, walk: &Walk, mesh: &Mesh, out: &mut std::fs::File) -> Result<()> {
    use std::io::Write;
    // Keep the same stop, actions, ordered suffix and world generation.
    // A lateral approach is extra, not a replacement for an action pin.
    for skip in 0..=10.min(walk.nodes.len() - 1) {
        let Some(i) = plan.nodes.iter().position(|n| *n == Some(walk.nodes[skip])) else {
            continue;
        };
        if i + 1 >= plan.points.len() {
            continue;
        }
        for side in [-1., 0., 1.] {
            if skip == 0 && side == 0. {
                continue;
            }
            let mut test = Plan {
                points: plan.points[i..].to_vec(),
                nodes: plan.nodes[i..].to_vec(),
                locked: plan.locked[i..].to_vec(),
            };
            let (p, q) = (test.points[0], test.points[1]);
            let mut supported = true;
            if side != 0. {
                let scale = side * 3. / dist(p, q).max(1e-9);
                let start = [
                    p[0] - (q[1] - p[1]) * scale,
                    p[1] + (q[0] - p[0]) * scale,
                    p[2],
                ];
                let at = mesh.locate(start, None, 1.5);
                supported = at.is_some();
                test.points.insert(0, at.map_or(start, |s| s.p));
                test.nodes.insert(0, None);
                test.locked.insert(0, false);
            }
            let pieces = test.solve(mesh);
            let mut line = vec![test.points[0]];
            for v in pieces {
                line.extend_from_slice(&v.points[1..]);
            }
            writeln!(out,"{}",serde_json::json!({"id":walk.id,"skip":skip,"first":i,"side":side,"supported":supported,"line":line})).map_err(|e|e.to_string())?;
        }
    }
    Ok(())
}

/// Run the shipping scene reader, and repeat actual graph searches from
/// the first ten nodes and their lateral offsets to the same destination.
#[cfg(windows)]
pub(super) fn display(args: &[String]) -> Result<()> {
    use codex_core::coords::WorldMapper;
    use codex_map::{
        collision::Catalog,
        mist::{Cache, Reader},
        mods::ModFiles,
        oodle::Oodle,
    };
    use std::io::Write;
    let [game, conv, dir, input, variants] = args else {
        return Err("preview-display <game> <conversions> <paths> <walks> <variants>".into());
    };
    let load = |p: &str| std::fs::read(p).map_err(|e| e.to_string());
    let mapper = WorldMapper::new(serde_json::from_slice(&load(conv)?).map_err(|e| e.to_string())?);
    let walks: Vec<Walk> = serde_json::from_slice(&load(input)?).map_err(|e| e.to_string())?;
    let dir = Path::new(dir);
    let game = Path::new(game);
    let oodle = Oodle::load(game)?;
    let mods = ModFiles::none();
    let mut reader = Reader {
        catalog: Catalog::open(game, &oodle)?,
        mapper: &mapper,
        mods: &mods,
        paths: dir,
    };
    let mut cache = Cache::default();
    let mut out = std::fs::File::create(variants).map_err(|e| e.to_string())?;
    for map in MapName::ALL {
        if !walks.iter().any(|w| w.map == map.as_str()) {
            continue;
        }
        let mut g = Graph::from_bytes(
            &std::fs::read(codex_map::pathgraph::graph_path(dir, map))
                .map_err(|e| e.to_string())?,
        )?;
        g.set_dungeons(inside_dungeons(Some(dir), map));
        super::bind_actions(&mut g, dir);
        let g = g.open_walk();
        for w in walks.iter().filter(|w| w.map == map.as_str()) {
            let points: Vec<_> = w.points.iter().map(|p| p.map(|x| x as f32)).collect();
            let plan = Plan::new(&g, &points);
            let now = Instant::now();
            let patch = cache
                .prepare(&mut reader, &g, &plan)
                .ok_or("no display data")?;
            let build = now.elapsed().as_micros();
            let now = Instant::now();
            let pieces = patch.solve(&plan, None);
            let solve = now.elapsed().as_micros();
            let (cheap, bad) = plan.cheap(&patch.mesh);
            let triangles = patch.mesh.size();
            let faces_only = plan.solve(&patch.mesh);
            let end = *points.last().ok_or("empty walk")?;
            for (i, edge) in w.points.windows(2).take(11).enumerate() {
                for side in [-1., 0., 1.] {
                    if i == 0 && side == 0. {
                        continue;
                    }
                    let (p, q) = (edge[0], edge[1]);
                    let scale = side * 3. / dist(p, q).max(1e-9);
                    let from = [
                        p[0] - (q[1] - p[1]) * scale,
                        p[1] + (q[0] - p[0]) * scale,
                        p[2],
                    ];
                    let from = patch.mesh.locate(from, None, 1.5).map_or(from, |s| s.p);
                    let found =
                        g.find(from.map(|x| x as f32), true, [end[0], end[1]], Some(end[2]));
                    let mut result = serde_json::json!({"id":w.id,"first":i,"side":side});
                    if let Ok(f) = found {
                        let test = Plan::new(&g, &f.points);
                        let line = |v: Vec<codex_core::pull::Piece>| {
                            v.into_iter()
                                .enumerate()
                                .flat_map(|(i, p)| p.points.into_iter().skip(usize::from(i != 0)))
                                .collect::<Vec<_>>()
                        };
                        result["original"] = serde_json::json!(f.points);
                        result["warm"] =
                            serde_json::json!(line(patch.solve(&test, Some((&plan, &pieces)))));
                        result["cold"] = serde_json::json!(line(patch.solve(&test, None)));
                    }
                    writeln!(out, "{result}").map_err(|e| e.to_string())?;
                }
            }
            println!(
                "{}",
                serde_json::json!({"id":w.id,"actions":plan.locked,"pieces":pieces,"cheap":cheap,"bad":bad,"facesOnly":faces_only,"triangles":triangles,"build":build,"solve":solve,"cache":cache.resident_bytes()})
            );
            eprintln!(
                "walk {} finished: {triangles} triangles, {build} + {solve} us, {} bytes",
                w.id,
                cache.resident_bytes()
            );
        }
    }
    eprintln!("Display comparisons finished: {} walks", walks.len());
    Ok(())
}
