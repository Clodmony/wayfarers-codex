//! Offline only. Compare each family independently, including the unnumbered
//! asset state as a separate diagnostic. No union or inferred player filter.
use codex_core::coords::{BlockId, MapName, WorldMapper};
use codex_map::{Result, collision::*, oodle::Oodle};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    time::Instant,
};

fn json(path: &str) -> Result<serde_json::Value> {
    serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())
}

pub fn run(args: &[String]) -> Result<()> {
    if !(3..=4).contains(&args.len()) {
        return Err("collision-pilot <game folder> <rows.json> <places.json> [probes.json]".into());
    }
    let start = Instant::now();
    let game = Path::new(&args[0]);
    let rows = json(&args[1])?;
    let rows = rows
        .get("conversions")
        .or_else(|| rows.get("legacy_conv"))
        .cloned()
        .unwrap_or(rows);
    let mapper = WorldMapper::new(serde_json::from_value(rows).map_err(|e| e.to_string())?);
    let places = json(&args[2])?;
    let places = places["places"].as_array().ok_or("missing places")?;
    let probes: BTreeMap<String, Vec<Point>> = if let Some(path) = args.get(3) {
        serde_json::from_value(json(path)?).map_err(|e| e.to_string())?
    } else {
        BTreeMap::new()
    };
    let decoder = Oodle::load(game)?;
    let mut catalog = Catalog::open(game, &decoder)?;
    println!(
        "stock archive open {:.2}s, layers independent, base assets only, vertical agreement within 0.50m",
        start.elapsed().as_secs_f32()
    );
    if let Ok(dir) = std::env::var("CODEX_DROP_AUDIT") {
        let root = Path::new(&dir);
        let mut total = 0;
        let out = std::env::var("CODEX_DROP_OUTPUT").map_err(|e| e.to_string())?;
        for map in MapName::ALL {
            let read = |ext: &str| {
                std::fs::read(root.join(format!("{}.{}", map.as_str(), ext)))
                    .map_err(|e| e.to_string())
            };
            let bytes = read("bin")?;
            let data = read("regions.bin")?;
            let graph = codex_core::paths::Graph::from_bytes(&bytes)?;
            let regions =
                codex_map::regions::Regions::read(&data, &bytes, graph.node_count() as u32)
                    .ok_or("invalid graph region index")?;
            let rows = drops::survey(&mut catalog, &mapper, &graph, &regions, || {})?;
            let decisions: Vec<_> = rows.iter().map(drops::Survey::decision).collect();
            for row in &rows {
                println!(
                    "DROP {} {} {} {} {} {:?} {:?} {}",
                    map.as_str(),
                    row.nodes[0],
                    row.nodes[1],
                    row.blocks[0].name(),
                    row.blocks[1].name(),
                    row.families[0],
                    row.families[1],
                    row.decision()
                );
            }
            let cache = codex_core::paths::Graph::drop_cache(&bytes, &decisions);
            std::fs::write(
                Path::new(&out).join(format!("{}.drops.bin", map.as_str())),
                cache,
            )
            .map_err(|e| e.to_string())?;
            total += rows.len();
            println!(
                "DROP MAP {} {} cumulative {total}, {:.2}s",
                map.as_str(),
                rows.len(),
                start.elapsed().as_secs_f32()
            );
        }
        println!(
            "pilot finished {:.2}s, {total} one-way drops",
            start.elapsed().as_secs_f32()
        );
        return Ok(());
    }
    let mut errors = 0;
    let fixtures = [
        ("m60_42_36_00", "g61423600", MapName::Overworld),
        ("m60_41_39_00", "", MapName::Overworld),
        ("m60_42_38_00", "g61423800", MapName::Overworld),
        ("m34_10_00_00", "g341000", MapName::Overworld),
        ("m10_00_00_00", "g100005", MapName::Overworld),
        ("m30_06_00_00", "g300600", MapName::Overworld),
        ("m12_02_00_00", "g120203", MapName::Underground),
        ("m21_00_00_00", "g210002", MapName::Dlc),
        ("m21_01_00_00", "g210101", MapName::Dlc),
        ("m15_00_00_00", "g150007", MapName::Overworld),
    ];
    // WALK may cross a grid boundary between the fixture landmarks.
    // Inspect the observed block, never its neighbour by proximity.
    let extra = probes.keys().filter_map(|name| {
        let id = BlockId::parse(name)?;
        let map = match id.area() {
            60 => MapName::Overworld,
            61 => MapName::Dlc,
            _ => return None,
        };
        (!fixtures.iter().any(|f| f.0 == name)).then_some((name.as_str(), "", map))
    });
    for (name, grace, map) in fixtures.into_iter().chain(extra) {
        let id = BlockId::parse(name).ok_or("invalid pilot block")?;
        let frame =
            Frame::mapped(id, map, &mapper).ok_or_else(|| format!("no conversion for {name}"))?;
        let mut points = probes.get(name).cloned().unwrap_or_default();
        if !grace.is_empty() {
            let p = places
                .iter()
                .find(|p| p["id"] == grace)
                .ok_or_else(|| format!("missing {grace}"))?;
            let at = |field: &str| {
                p[field]
                    .as_f64()
                    .map(|v| v as f32)
                    .ok_or_else(|| format!("{grace} missing {field}"))
            };
            points.insert(0, [at("x")?, at("y")?, at("h")?]);
            println!("landmark {grace} {}", p["name"]);
        }
        if let Err(e) = audit(&mut catalog, frame, points) {
            println!("ERROR {name} {e}");
            errors += 1;
        }
    }
    println!(
        "pilot finished {:.2}s, {errors} blocks with read errors (see unsupported and unplaced separately)",
        start.elapsed().as_secs_f32()
    );
    if errors > 0 {
        return Err("incomplete collision audit".into());
    }
    Ok(())
}

fn audit(catalog: &mut Catalog, frame: Frame, mut points: Vec<Point>) -> Result<()> {
    let start = Instant::now();
    let id = frame.id;
    let parts = catalog.parts(id)?;
    let mut nav = Builder::new(frame);
    let mut centres = vec![];
    for (label, mesh) in catalog.nav(id)? {
        nav.reference(&label, &mesh)?;
        centres.extend((0..mesh.faces.len()).filter_map(|i| {
            let (p, area) = mesh.face_centre(i);
            (area > 0.).then(|| frame.project(p))
        }));
    }
    let nav = nav.finish();
    if centres.is_empty() {
        return Err("empty nav".into());
    }
    let collisions = parts.iter().filter(|p| p.kind == Kind::Collision).count();
    let connects = parts.iter().filter(|p| p.kind == Kind::Connect).count();
    println!(
        "{} origin {:.2?} collision {collisions} connect {connects} assets {} nav {} bounds {:.2?}",
        id.name(),
        frame.origin,
        parts.len() - collisions - connects,
        centres.len(),
        nav.bounds()
    );
    // Select a stacked column from nav itself, without consulting collision.
    let mut best = (0, centres[0]);
    for &[x, y, z] in centres.iter().step_by((centres.len() / 1000).max(1)) {
        let mut last = f32::INFINITY;
        let mut count = 0;
        for hit in stack_at(&nav, [x, y]) {
            if last - hit.height > 1. {
                count += 1;
                last = hit.height
            }
        }
        if count > best.0 {
            best = (count, [x, y, z])
        }
    }
    points.push(best.1);
    stacks("nav", &nav, &points);
    drop(nav);

    let mut errors = 0;
    let mut matched = vec![0u8; centres.len()];
    for (layer_index, layer) in [
        Layer::High,
        Layer::Low,
        Layer::Extern,
        Layer::AssetHigh,
        Layer::AssetLow,
    ]
    .into_iter()
    .enumerate()
    {
        let loaded = Instant::now();
        let result = catalog.load(frame, &parts, layer, |label, p| {
            drops::member(layer, label, p)
        });
        let (block, r) = match result {
            Ok(pair) => pair,
            Err(e) => {
                println!("  {layer:?} ERROR {e}");
                errors += 1;
                continue;
            }
        };
        errors += r.errors.len();
        let filters = block
            .sources
            .iter()
            .map(|s| s.filter)
            .collect::<BTreeSet<_>>();
        println!(
            "  {layer:?} triangles {} bytes {} bounds {:.2?} build {:.3}s filters {filters:?}",
            block.triangles(),
            block.index_bytes(),
            block.bounds(),
            loaded.elapsed().as_secs_f32()
        );
        println!("    {r:?}");
        stacks(&format!("{layer:?}"), &block, &points);
        let t = Instant::now();
        let mut near = 0;
        let mut absent = 0;
        let mut worst = 0.;
        let mut where_at = None;
        for (mask, &[x, y, z]) in matched.iter_mut().zip(&centres) {
            match support_below(&block, [x, y, z + 0.5]) {
                Some((h, _)) if z - h <= 0.5 => {
                    near += 1;
                    *mask |= 1 << layer_index
                }
                Some((h, _)) if z - h > worst => {
                    worst = z - h;
                    where_at = Some([x, y, z])
                }
                None => absent += 1,
                _ => {}
            }
        }
        let ns = t.elapsed().as_nanos() / centres.len() as u128;
        println!(
            "    support {near}/{} lower {} none {absent} worst {worst:.2} at {where_at:.2?} avg {ns}ns",
            centres.len(),
            centres.len() - near - absent
        );
        let sample = centres.len().min(1000);
        let t = Instant::now();
        for &[x, y, _] in &centres[..sample] {
            std::hint::black_box(stack_at(&block, [x, y]));
        }
        let stack_ns = t.elapsed().as_nanos() / sample as u128;
        let t = Instant::now();
        for &a in &centres[..sample] {
            let [x, y, z] = a;
            std::hint::black_box(segment_clear(&block, a, [x + 1., y, z], 0.3, 1.8));
        }
        let sweep_ns = t.elapsed().as_nanos() / sample as u128;
        println!("    {sample} centres avg stack {stack_ns}ns sweep {sweep_ns}ns");
        // Compare families independently on the same rounded graph.
        // In particular, some blocks have ground only on asset models.
        if let Ok(scope) = std::env::var("CODEX_CORRIDOR_AUDIT")
            && (scope == "all" || layer == Layer::High)
        {
            corridor_audit(catalog, frame, &parts, layer, block)?;
        }
    }
    let mut histogram = BTreeMap::new();
    for mask in matched {
        *histogram.entry(mask).or_insert(0usize) += 1
    }
    println!("    agreement masks (h=1 l=2 f=4 asset_h=8 asset_l=16): {histogram:?}");
    println!("{} done {:.3}s", id.name(), start.elapsed().as_secs_f32());
    if errors != 0 {
        return Err(format!("{errors} layer/member errors"));
    }
    Ok(())
}

fn stacks(label: &str, b: &Block, points: &[Point]) {
    for &[x, y, z] in points {
        let stack = stack_at(b, [x, y]);
        if std::env::var_os("CODEX_CONTACT_AUDIT").is_some() {
            use serde_json::json;
            let bodies: Vec<_> = stack
                .iter()
                .map(|h| {
                    let source = &b.sources[h.source as usize];
                    json!({"height":h.height,"up":h.up,"material":h.material,
                    "key":h.key,"part":source.part,"body":source.body,
                    "member":source.member,"filter":source.filter})
                })
                .collect();
            println!(
                "CONTACT {}",
                json!({"block":b.frame.id.name(),"layer":label,"point":[x,y,z],"hits":bodies})
            );
        }
        let mut hits = vec![];
        for h in stack {
            let source = &b.sources[h.source as usize];
            let entry = format!(
                "{:.2}/{:+.2}/{:?}/{}#{}",
                h.height,
                h.up,
                h.material,
                if source.part.is_empty() {
                    &source.member
                } else {
                    &source.part
                },
                h.key.map_or("-".into(), |k| k.to_string())
            );
            if !hits.contains(&entry) {
                hits.push(entry)
            }
        }
        println!("    {label} {x:.2} {y:.2} {z:.2} [{}]", hits.join(" "));
    }
}

/// Diagnostic only. Use a single collision family at a time, material
/// IDs known, and an explicit experimental profile. No active-state
/// inference or configuration is written by this experiment.
fn corridor_audit(
    catalog: &mut Catalog,
    frame: Frame,
    parts: &[Part],
    layer: Layer,
    block: Block,
) -> Result<()> {
    use codex_core::{
        corridor::{Budget, Profile, Surface},
        paths::Graph,
    };
    use codex_map::{
        pathgraph::{CELL_M, MapGraphBuilder, Placement, from_point},
        regions::{Cache, Check, Regions, Stop},
    };
    let started = Instant::now();
    let map = frame.map.ok_or("pilot needs a mapped frame")?;
    let at = Placement {
        block: frame.id,
        offset: from_point(&frame.origin),
        grid: matches!(frame.id.area(), 60 | 61),
    };
    let meshes: Vec<_> = catalog.nav(frame.id)?.into_iter().map(|(_, m)| m).collect();
    let mut builder = MapGraphBuilder::new(map, CELL_M);
    builder.add_block(&at, &meshes);
    let (graph, _, index) = builder.finish_indexed();
    let bytes = graph.to_bytes();
    let index = index.finish(&bytes);
    let graph = Graph::from_bytes(&bytes)?;
    let regions =
        Regions::read(&index, &bytes, graph.node_count() as u32).ok_or("invalid region index")?;
    let mut cache = Cache::new(regions, map, 128 * 1024 * 1024);
    let focus = graph.position(0);
    let centre = [focus[0], focus[1]];
    let cold = Instant::now();
    cache.at(0, 0, centre, 16., |_| {
        let (local, report) =
            catalog.load_window(frame, parts, layer, centre, 16., |label, p| {
                drops::member(layer, label, p)
            })?;
        if !report.errors.is_empty()
            || local.triangles()
                != block
                    .window(centre, 16.)
                    .ok_or("invalid window")?
                    .triangles()
        {
            return Err("streamed window differs from complete block".into());
        }
        Ok((at, meshes.clone(), local))
    })?;
    let cold_ms = cold.elapsed().as_millis();
    let resident = cache.resident_bytes();
    let warm = Instant::now();
    let tile = cache.at(0, 0, centre, 16., |_| Err("unexpected tile reload".into()))?;
    let warm_ns = warm.elapsed().as_nanos();
    let profile = Profile {
        radius: 0.25,
        height: 1.8,
        step: 0.3,
        min_up: 0.75,
        pitch: 0.2,
        tolerance: 0.18,
    };
    let whole = walking::Ground::new(&block, profile, |_, material, _| material.is_some());
    let ground = walking::Ground::new(tile.collision(), profile, |_, material, _| {
        material.is_some()
    });
    let budget = Budget {
        margin: 1.,
        expansions: 64,
    };
    // Repeat the non-empty runs using the route-facing window loader.
    // This also tests trimming around a moving origin rather than the
    // pilot's fixed focus. Validate the result on the untrimmed block.
    let stream_regions =
        Regions::read(&index, &bytes, graph.node_count() as u32).ok_or("invalid stream index")?;
    let mut stream = Cache::new(stream_regions, map, 128 * 1024 * 1024);
    let mut checked = 0;
    let mut replayed = 0;
    let mut sample = Vec::new();
    let mut accepted = 0;
    let mut partial = 0;
    let mut raw = 0;
    let mut repaired = 0;
    let mut supported = 0;
    let local_nodes: Vec<_> = (0..graph.node_count() as u32)
        .filter(|&n| {
            let p = graph.position(n);
            (p[0] - focus[0]).abs() < 15. && (p[1] - focus[1]).abs() < 15.
        })
        .collect();
    for s in local_nodes
        .iter()
        .copied()
        .step_by((local_nodes.len() / 128).max(1))
    {
        let Some(g) = graph.edges(s).find(|&g| graph.walk_edge(s, g)) else {
            continue;
        };
        let a = graph.position(s);
        let b = graph.position(g);
        let Ok(route) = graph.find(a, true, [b[0], b[1]], Some(b[2])) else {
            continue;
        };
        if route.nodes() != [s, g] {
            continue;
        }
        let start = Instant::now();
        let straight = profile.supported(&ground, a, b);
        supported += usize::from(ground.floor(a, profile.tolerance).is_some());
        raw += usize::from(straight);
        {
            let path = codex_map::nav_corridor::refine(
                tile.sections(),
                &graph,
                &route,
                [a, b],
                &ground,
                profile,
                budget,
            );
            if path
                .points
                .windows(2)
                .any(|w| !profile.supported(&whole, w[0], w[1]))
            {
                return Err(format!(
                    "{} emitted an unverified span {s} -> {g}",
                    frame.id.name()
                ));
            }
            accepted += usize::from(path.complete);
            partial += usize::from(!path.complete && !path.points.is_empty());
            repaired += usize::from(path.complete && !straight);
            sample.push(start.elapsed().as_micros());
            if path.points.is_empty() {
                continue;
            }
            let run = stream.check(
                Check {
                    graph: &graph,
                    run: (&route).into(),
                    endpoints: [a, b],
                    profile,
                    budget,
                    epoch: 0,
                    half: 16.,
                    max_windows: 1,
                },
                |id, centre, half| {
                    if id != at.block {
                        return Err("unexpected cross-block route in single-block audit".into());
                    }
                    let local = block
                        .window(centre, half)
                        .ok_or("cannot crop replay window")?;
                    Ok((at, meshes.clone(), local))
                },
                |_, material, _| material.is_some(),
            );
            if let Some(Stop::Missing(reason)) = run.stop {
                return Err(format!("{} replay {s} -> {g}: {reason}", frame.id.name()));
            }
            if run
                .points
                .windows(2)
                .any(|w| !profile.supported(&whole, w[0], w[1]))
            {
                return Err(format!(
                    "{} streamed an unverified span {s} -> {g}",
                    frame.id.name()
                ));
            }
            checked += 1;
            replayed += usize::from(run.stop.is_none());
        }
    }
    sample.sort_unstable();
    let pct = |p| {
        sample
            .get(sample.len() * p / 100)
            .copied()
            .unwrap_or_default()
    };
    println!(
        "CORRIDOR {} {layer:?} window_m 32 candidates {} start_support {supported} straight {raw} complete {accepted} repaired {repaired} partial {partial} resident_bytes {resident} cold_ms {cold_ms} warm_ns {warm_ns} index_bytes {} p50_us {} p95_us {} total_ms {} streamed {checked} streamed_complete {replayed}",
        frame.id.name(),
        sample.len(),
        index.len(),
        pct(50usize),
        pct(95usize),
        started.elapsed().as_millis()
    );
    Ok(())
}
