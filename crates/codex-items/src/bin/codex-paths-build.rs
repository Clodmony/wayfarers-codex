//! Builds the walking-path graphs outside the game, for testing under
//! Wine:
//!
//!   wine codex-paths-build.exe <game folder> <data folder> [rows.json] [check] [cuts|join-cuts]
//!
//! Writes `paths/` into the data folder as the DLL does after the maps.
//! The legacy dungeons and the underground need the game's
//! `WorldMapLegacyConvParam` rows, which only the running game has: give
//! a JSON list of them (`conversions` of a `paths.json` the DLL wrote), or
//! the grid blocks alone are built. `check` then finds a few known paths
//! (research D's proof at the Church of Elleh, and the tour's graces).
//!
//!   wine codex-paths-build.exe collision-pilot <game folder> <rows.json> <places.json> [probes.json]
//!
//! Prints a stock archive collision audit. Optional probes map block names to
//! lists of [map X, map Y, height] in metres. No files are written.
//!
//!   wine codex-paths-build.exe <game folder> <out folder> dump <archive path>…
//!
//! writes those files out of the game's archives, out of their DCX, and a
//! binder's files beside it: for looking at them in a scratch folder only
//! (they are the game's files: never into the repo).
//! Windows only: it needs the game's Oodle library.
//!
//!   codex-paths-build check-links <paths folder> [places.json]
//!
//! (any platform: it reads only what a build wrote) lists the connections
//! between the maps and which found ground at both ends, finds a few
//! known paths from the surface to the underground and back with their
//! times, and with a places list checks the doors at walls and cliffs:
//! for every Site of Grace and dungeon entrance with ground well above
//! it, the path from that ground must end at the place's own height.
//!
//!   codex-paths-build check-inside <paths folder> <places.json> <items.json> [out.json]
//!
//! `INSIDE_DROPS=1` prints a DROP_ROUTE JSON line for each complete
//! destination, with directed descents on the chosen walk. This uses
//! original node IDs for joining to a survey, never smoothed coordinates.
//!
//! Compare reports from the same inputs with
//! `python3 scripts/census-diff.py before.json after.json`. Older reports
//! need a separate --strict-baseline (the same run rejecting short legs).
//!
//! (any platform) the small dungeons' census of `DEPTH=1`'s `inside`
//! phase, offline: a planned walk from each dungeon's mark on the map to
//! each of its graces, bosses and items at the place it really is; lists
//! per dungeon what no walk reaches (ending off its floor or away from
//! it), and with `out.json` writes the list. `INSIDE_PIECES=m32_07,...`
//! also lists those dungeons' pieces of graph (what the mark reaches and
//! what it does not, with the gaps to the nearest reached ground), and
//! `INSIDE_BOX=x0,y0,x1,y1` every node of theirs in that box.
//!
//!   codex-paths-build check-area <paths folder> <map> <from x,y,h> <x,y> <r> <out.csv>
//!
//! (any platform) every node within `r` metres of `x,y` on the map, and
//! whether the walk from `from` reaches it (with the connections, as the
//! census walks) and walks back to it, its piece (nodes joined by edges
//! either way) and its piece by the edges walked both ways (CSV: node, x,
//! y, h, reached, back, piece, both), for finding the gap that cuts a
//! place off in the open world.
//!
//!   codex-paths-build check-near <paths folder> <map> <x,y,h> [r] [dh]
//!
//! (any platform) the graph's nodes within `r` metres (8) of the point on
//! the map and `dh` (6) of its height, with their edges out and in (and
//! where those lead), for looking into a join.
//!
//!   codex-paths-build check-path <paths folder> <map> <x,y,h> <x,y,h> [dungeon]
//!
//! (any platform) the path the mod's path thread finds from the first
//! point to a waypoint at the second (in `dungeon`, when given): where it
//! ends, and whether it leads to a dungeon's entrance in its stead.
//!
//!   codex-paths-build check-order <paths folder> <places.json> <items.json> <dungeon id, area name or points:<name>|<name>...> [x,y,h]
//!
//! (any platform) stage 53's best order on real data: every item, grace
//! and boss of a small dungeon (`m30_02`) or a legacy dungeon's area (its
//! name, as the item list's `areas` have it), at the place it really is,
//! ordered from `x,y,h` (else the dungeon's mark on the map); prints the
//! walking length in the list's order, in a straight-line order and in
//! the best order, with the times. `points:` takes places by name from
//! anywhere on the maps. With `ORDER_LIT=<region>|<region>` the graces of
//! those regions are lit and the route's own graces light as it reaches
//! them (stage 60's travel between graces).
//! `ORDER_DUMP=<file>` writes every pair of the table (metres, how), the
//! best order and the insert of the last point, to compare two builds;
//! with `ORDER_VERIFY=1` (and `ORDER_WORLD=1`) every pair without a walk
//! is searched again across the maps (stage 62).

// check-actions <paths folder> <report.jsonl> (defaults to observed).
#[path = "codex-paths-build/actions.rs"]
mod actions;

#[path = "codex-paths-build/preview.rs"]
mod preview;
#[path = "codex-paths-build/pull.rs"]
mod pull;

#[cfg(windows)]
#[path = "codex-paths-build/collision.rs"]
mod collision;

#[cfg(windows)]
fn main() -> Result<(), String> {
    use codex_core::coords::{LegacyConv, MapName, WorldMapper};
    use codex_map::pathgraph::{PATHS_DIR, PathEvent, PathInputs, ensure_paths_from, graph_path};

    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|s| s == "preview-display") {
        return pull::display(&args[2..]);
    }
    if args.get(1).is_some_and(|s| s == "preview-pull") {
        return pull::run(&args[2..]);
    }
    if args.get(1).is_some_and(|s| s == "preview-walks") {
        return preview::walks(&args[2..]);
    }
    if args.get(1).is_some_and(|s| s == "preview-probe") {
        return preview::stock::probe(&args[2..]);
    }
    if args.get(1).is_some_and(|s| s == "preview-mist") {
        return preview::stock::run(&args[2..]);
    }
    if args.get(1).map(String::as_str) == Some("check-actions") && args.len() == 4 {
        return actions::report(&args[2], &args[3]);
    }
    if args.get(1).map(String::as_str) == Some("collision-pilot") {
        return collision::run(&args[2..]);
    }
    if args.get(1).map(String::as_str) == Some("check-links") && args.len() >= 3 {
        return check_links(&args[2], args.get(3).map(String::as_str));
    }
    if args.get(1).map(String::as_str) == Some("check-inside") && args.len() >= 5 {
        return check_inside(
            &args[2],
            &args[3],
            &args[4],
            args.get(5).map(String::as_str),
        );
    }
    if args.get(1).map(String::as_str) == Some("check-path") && args.len() >= 6 {
        return check_path(&args[2..]);
    }
    if args.get(1).map(String::as_str) == Some("check-near") && args.len() >= 5 {
        return check_near(&args[2..]);
    }
    if args.get(1).map(String::as_str) == Some("check-area") && args.len() >= 8 {
        return check_area(&args[2..]);
    }
    if args.get(1).map(String::as_str) == Some("check-order") && args.len() >= 6 {
        return check_order(&args[2..]);
    }
    if args.len() < 3 {
        return Err(
            "usage: codex-paths-build <game folder> <data folder> [rows.json] [check | plans [items.json]]".into(),
        );
    }
    let game_dir = std::path::Path::new(&args[1]);
    let data_dir = std::path::Path::new(&args[2]);
    if args.get(3).map(String::as_str) == Some("dump") {
        return dump(game_dir, data_dir, &args[4..]);
    }
    let rows: Vec<LegacyConv> = match args
        .get(3)
        .filter(|a| !["check", "cuts", "join-cuts", "assets", "plans"].contains(&a.as_str()))
    {
        Some(f) => {
            let text = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
            let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            // The manifest's `conversions`, a run's `legacy_conv`, or a plain list.
            let list = v
                .get("conversions")
                .or_else(|| v.get("legacy_conv"))
                .cloned()
                .unwrap_or(v);
            serde_json::from_value(list).map_err(|e| e.to_string())?
        }
        None => Vec::new(),
    };
    let check = args.iter().any(|a| a == "check");
    // `cuts`: write the cuts found; `join-cuts`: and join them.
    if args.iter().any(|a| a == "join-cuts") {
        codex_map::pathgraph::LOOK_INTO_CUTS.store(2, std::sync::atomic::Ordering::Relaxed);
    } else if args.iter().any(|a| a == "cuts") {
        codex_map::pathgraph::LOOK_INTO_CUTS.store(1, std::sync::atomic::Ordering::Relaxed);
    }
    println!("{} conversion rows", rows.len());
    let mapper = WorldMapper::new(rows);
    let oodle = codex_map::oodle::Oodle::load(game_dir)?;
    let mods = codex_map::mods::ModFiles::none();
    let started = std::time::Instant::now();
    let mut last = 0;
    let mut failed = None;
    // `plans`: the small dungeons' floor plans only, with the dungeons'
    // marks from an item list (`dungeons`) for their entrances.
    if let Some(at) = args.iter().position(|a| a == "plans") {
        let mut entrances = std::collections::BTreeMap::new();
        if let Some(items) = args.get(at + 1) {
            let text = std::fs::read_to_string(items).map_err(|e| format!("{items}: {e}"))?;
            let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
            for d in v["dungeons"].as_array().into_iter().flatten() {
                let f = |k: &str| d[k].as_f64().map(|v| v as f32);
                if let (Some(id), Some(x), Some(y), Some(h)) =
                    (d["id"].as_str(), f("x"), f("y"), f("h"))
                {
                    entrances.insert(id.to_string(), [x, y, h]);
                }
            }
        }
        let layouts = || {
            let files = codex_items::GameFiles::open(game_dir, &mods, &oodle)?;
            codex_items::links::read(&files, &mapper)
        };
        let mut failed = None;
        codex_map::floorplan::ensure_plans(
            game_dir,
            data_dir,
            &oodle,
            &mapper,
            &entrances,
            &mods,
            &layouts,
            &mut |ev| match ev {
                codex_map::floorplan::PlanEvent::Building(done, total) => {
                    if done == total || done % 10 == 0 {
                        println!(
                            "plans: {done}/{total} ({:.1}s)",
                            started.elapsed().as_secs_f32()
                        );
                    }
                }
                codex_map::floorplan::PlanEvent::Ready(m) => println!(
                    "plans: {}",
                    serde_json::to_string_pretty(&m).unwrap_or_default()
                ),
                codex_map::floorplan::PlanEvent::Failed(e) => failed = Some(e),
            },
        );
        return failed.map_or(Ok(()), |e| Err(format!("plans failed: {e}")));
    }
    let rows = objact_rows();
    // The passages (fog gates, doors, ladders, lifts) from the map layouts.
    let passages = || {
        let files = codex_items::GameFiles::open(game_dir, &mods, &oodle)?;
        let mut p = codex_items::links::read(&files, &mapper)?;
        // The world state's gates (stage 57): the `ObjActParam` rows the
        // running game has, from `CODEX_OBJACT` (a JSON object: row id ->
        // {failed_msg, dummy, item_type, item}); without it only the
        // scripts' gates.
        p.gates = codex_items::gates::read(&files, &mapper, &rows)?;
        p.unread = codex_items::Source::unread(&files);
        println!(
            "{} passages, {} connections and {} gates read ({} ObjAct rows)",
            p.passages.len(),
            p.links.len(),
            p.gates.len(),
            rows.len()
        );
        Ok(p)
    };
    ensure_paths_from(
        game_dir,
        data_dir,
        &oodle,
        PathInputs {
            mapper: &mapper,
            mods: &mods,
            actions: &codex_items::gates::action_inputs(&rows),
        },
        &passages,
        &mut |ev| match ev {
            PathEvent::Building(done, total) => {
                let pct = done * 10 / total.max(1);
                if pct != last || done == total {
                    println!(
                        "paths: {done}/{total} blocks ({:.1}s)",
                        started.elapsed().as_secs_f32()
                    );
                    last = pct;
                }
            }
            PathEvent::Ready(m) => {
                let mut m = m;
                m.conversions.clear();
                println!(
                    "paths: {}",
                    serde_json::to_string_pretty(&m).unwrap_or_default()
                );
            }
            PathEvent::Failed(e) => failed = Some(e),
        },
    );
    if let Some(e) = failed {
        return Err(format!("paths failed: {e}"));
    }
    // `assets`: every asset with an entity id and every region with one,
    // placed on its map (for looking into gaps: scratch only).
    if args.iter().any(|a| a == "assets") {
        use codex_items::Source;
        let files = codex_items::GameFiles::open(game_dir, &mods, &oodle)?;
        let mut out = Vec::new();
        files.each_msb(&mut |_, _, block, bytes| {
            let (Some(id), Ok(layout)) = (
                codex_items::parse_block(block),
                bytes.and_then(|b| codex_items::msb::parse(&b)),
            ) else {
                return;
            };
            // A small dungeon's block: every part (its doors and levers
            // without an entity id too) and its treasures.
            let small =
                codex_core::coords::Layer::of(id, None) == codex_core::coords::Layer::Dungeon;
            let place = |pos: [f32; 3]| {
                let g = mapper.to_global(id, pos)?;
                let map = codex_core::coords::MapName::walking(
                    codex_core::coords::Layer::of(id, Some(&g)),
                    &g,
                )?;
                let [x, y] = codex_core::coords::map_px(map, &g)?;
                Some((map, [x, y, g.y]))
            };
            // `ASSETS_ALL=1`: every part of every block (a legacy dungeon's
            // lifts and doors that no script names).
            let all = std::env::var_os("ASSETS_ALL").is_some();
            for p in layout.parts.iter().filter(|p| p.entity > 0 || small || all) {
                let at = if small {
                    place(p.pos)
                } else {
                    codex_items::links::place(id, p.pos, &mapper).map(|e| (e.map, e.at))
                };
                if let Some((map, at)) = at {
                    out.push(
                        serde_json::json!({"block": block, "name": p.name, "kind": p.kind,
                        "entity": p.entity, "npc": p.npc_param, "map": map.as_str(), "at": at}),
                    );
                }
            }
            if small {
                for t in &layout.treasures {
                    if let Some((map, at)) = layout.part(t.part).and_then(|p| place(p.pos)) {
                        out.push(
                            serde_json::json!({"block": block, "name": "treasure", "kind": -2,
                            "entity": t.lot, "map": map.as_str(), "at": at}),
                        );
                    }
                }
            }
            for r in layout.regions.iter().filter(|r| r.entity > 0) {
                let at = if small {
                    place(r.pos)
                } else {
                    codex_items::links::place(id, r.pos, &mapper).map(|e| (e.map, e.at))
                };
                if let Some((map, at)) = at {
                    out.push(
                        serde_json::json!({"block": block, "name": "region", "kind": -1,
                        "entity": r.entity, "map": map.as_str(), "at": at}),
                    );
                }
            }
        })?;
        std::fs::write(
            data_dir.join("assets.json"),
            serde_json::to_string(&out).map_err(|e| e.to_string())?,
        )
        .map_err(|e| format!("write assets: {e}"))?;
        println!("{} assets and regions with an entity id", out.len());
    }
    println!("total {:.1}s", started.elapsed().as_secs_f32());
    if !check {
        return Ok(());
    }
    // The legacy blocks placed on each map (the grid's are not listed).
    for (map, path, p) in codex_map::pathgraph::plan(&mapper, true) {
        if !p.grid {
            println!(
                "placed {} {} at ({:.0}, {:.0}, {:.0})",
                map.as_str(),
                path.rsplit('/').next().unwrap_or(&path),
                p.offset[0],
                p.offset[1],
                p.offset[2]
            );
        }
    }
    let dir = data_dir.join(PATHS_DIR);
    // (map, name, from pixel, from height, to pixel)
    let px = |gx: f32, gz: f32| [gx - (28.0 * 256.0 - 128.0), (64.0 * 256.0 + 128.0) - gz];
    let elleh = px(42.0 * 256.0 - 41.0, 36.0 * 256.0 + 79.0);
    type Check<'a> = (MapName, &'a str, [f32; 2], f32, [f32; 2]);
    let checks: Vec<Check> = vec![
        (
            MapName::Overworld,
            "Elleh to the road north (research D: 309 m)",
            elleh,
            120.0,
            px(42.0 * 256.0 + 20.0, 37.0 * 256.0 + 90.0),
        ),
        (
            MapName::Overworld,
            "Elleh into the Mistwood (research D: 426 m)",
            elleh,
            120.0,
            px(43.0 * 256.0 + 60.0, 36.0 * 256.0 - 20.0),
        ),
        // Tour graces (map pixels checked by eye), no height known.
        (
            MapName::Overworld,
            "Elleh to Stormveil",
            [3671.0, 7217.0],
            f32::NAN,
            [3303.0, 6829.0],
        ),
        (
            MapName::Overworld,
            "Elleh to east Limgrave",
            [3671.0, 7217.0],
            f32::NAN,
            [4346.0, 6932.0],
        ),
        (
            MapName::Overworld,
            "east Limgrave to 61433800",
            [4346.0, 6932.0],
            f32::NAN,
            [4079.0, 6827.0],
        ),
        (
            MapName::Overworld,
            "Elleh to Weeping Peninsula",
            [3671.0, 7217.0],
            f32::NAN,
            [4072.0, 8579.0],
        ),
        (
            MapName::Overworld,
            "Liurnia to Raya Lucaria",
            [2402.0, 5346.0],
            f32::NAN,
            [1841.0, 4818.0],
        ),
        (
            MapName::Overworld,
            "Leyndell to Mountaintops",
            [4534.0, 3737.0],
            f32::NAN,
            [6137.0, 1959.0],
        ),
        (
            MapName::Underground,
            "Siofra to Nokron",
            [5026.0, 6285.0],
            f32::NAN,
            [4588.0, 7028.0],
        ),
        (
            MapName::Underground,
            "Ainsel to Lake of Rot",
            [2262.0, 4419.0],
            f32::NAN,
            [1965.0, 5062.0],
        ),
        (
            MapName::Dlc,
            "DLC middle to Belurat",
            [4472.0, 5960.0],
            f32::NAN,
            [4283.0, 5283.0],
        ),
        (
            MapName::Dlc,
            "DLC middle to Shadow Keep",
            [4472.0, 5960.0],
            f32::NAN,
            [5374.0, 4501.0],
        ),
    ];
    let mut out = serde_json::Map::new();
    for map in MapName::ALL {
        let Ok(bytes) = std::fs::read(graph_path(&dir, map)) else {
            continue;
        };
        let t = std::time::Instant::now();
        let g = codex_core::paths::Graph::from_bytes(&bytes)?;
        println!(
            "{}: {} nodes, {} edges, {} bytes, loaded in {:.0} ms",
            map.as_str(),
            g.node_count(),
            g.edge_count(),
            bytes.len(),
            t.elapsed().as_secs_f32() * 1000.0
        );
        for (m, name, from, h, to) in &checks {
            if *m != map {
                continue;
            }
            let straight = ((to[0] - from[0]).powi(2) + (to[1] - from[1]).powi(2)).sqrt();
            let t = std::time::Instant::now();
            let r = g.find(
                [from[0], from[1], if h.is_nan() { 0.0 } else { *h }],
                !h.is_nan(),
                *to,
                None,
            );
            let ms = t.elapsed().as_secs_f32() * 1000.0;
            match r {
                Ok(f) => {
                    println!(
                        "  {name}: {:.0} m walking, {straight:.0} m straight ({:.2}x), {} points, {} expanded, {ms:.1} ms",
                        f.length_m,
                        f.length_m / straight,
                        f.points.len(),
                        f.expanded
                    );
                    out.insert(name.to_string(), serde_json::json!(f.points));
                }
                Err(e) => println!(
                    "  {name}: no path ({}), {straight:.0} m straight, {ms:.1} ms",
                    e.as_str()
                ),
            }
        }
    }
    let _ = std::fs::write(
        data_dir.join("paths-check.json"),
        serde_json::Value::Object(out).to_string(),
    );
    Ok(())
}

/// Writes archive files (out of their DCX; a binder's files beside it).
#[cfg(windows)]
fn dump(game_dir: &std::path::Path, out: &std::path::Path, paths: &[String]) -> Result<(), String> {
    use codex_map::archive::{Archive, find_pem_keys};
    use codex_map::game::decompress_dcx;
    let oodle = codex_map::oodle::Oodle::load(game_dir)?;
    let exe = std::fs::read(game_dir.join("eldenring.exe")).map_err(|e| e.to_string())?;
    let keys = find_pem_keys(&exe);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut archives = Vec::new();
    for name in ["Data0", "Data1", "Data2", "Data3", "DLC"] {
        if let Ok(a) = Archive::open(game_dir, name, &keys) {
            archives.push(a);
        }
    }
    for path in paths {
        let Some(bytes) = archives.iter_mut().find_map(|a| a.read(path).ok()) else {
            println!("{path}: not in the archives");
            continue;
        };
        let bytes = if bytes.starts_with(b"DCX") {
            decompress_dcx(&oodle, &bytes)?
        } else {
            bytes
        };
        let base = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .trim_end_matches(".dcx");
        std::fs::write(out.join(base), &bytes).map_err(|e| e.to_string())?;
        println!("{path}: {} bytes", bytes.len());
        if bytes.starts_with(b"BND4") {
            for f in codex_map::binder::parse(&bytes)? {
                let name = f.name.rsplit(['\\', '/']).next().unwrap_or("").to_string();
                let b = &bytes[f.offset as usize..(f.offset + f.size) as usize];
                std::fs::write(out.join(&name), b).map_err(|e| e.to_string())?;
                println!("  {name}: {} bytes", b.len());
            }
        }
    }
    Ok(())
}

/// The spiritsprings of a build (`springs.json`): each with the ground
/// above it and whether its connections found ground, and the counts by
/// region (the region of the nearest Site of Grace, with a places list).
/// The ground above is looked for again on the graphs as read: it must be
/// what the build wrote.
fn spring_report(
    dir: &std::path::Path,
    graphs: &[std::sync::Arc<codex_core::paths::Graph>],
    world: &codex_core::paths::World,
    links: &[codex_core::paths::Link],
    places: Option<&str>,
) -> Result<(), String> {
    use codex_core::paths::{LinkKind, SPRINGS_FILE, Spring};
    use std::collections::BTreeMap;
    let Ok(text) = std::fs::read_to_string(dir.join(SPRINGS_FILE)) else {
        println!("spiritsprings: no {SPRINGS_FILE}");
        return Ok(());
    };
    let springs: Vec<Spring> = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let graces: Vec<codex_items::places::PlaceEntry> = match places {
        Some(p) => {
            let text = std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?;
            let file: codex_items::places::PlacesFile =
                serde_json::from_str(&text).map_err(|e| e.to_string())?;
            file.places
                .into_iter()
                .filter(|p| p.kind == codex_items::places::Kind::Grace)
                .collect()
        }
        None => Vec::new(),
    };
    let near = |s: &Spring| {
        graces
            .iter()
            .filter(|g| g.map == s.map)
            .map(|g| ((g.x - s.at[0]).hypot(g.y - s.at[1]), g))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    // Placed again: the same ledges as the build's.
    let mut again = springs.clone();
    for g in graphs {
        // Read anew: the small dungeons' nodes are marked for this.
        let bytes = std::fs::read(codex_map::pathgraph::graph_path(dir, g.map))
            .map_err(|e| e.to_string())?;
        let mut g = codex_core::paths::Graph::from_bytes(&bytes)?;
        g.set_inside(codex_core::navigate::inside_ranges(Some(dir), g.map));
        g.place_springs(&mut again);
    }
    let same = again == springs;
    println!(
        "spiritsprings: {} in the layouts ({} sealed){}",
        springs.len(),
        springs.iter().filter(|s| s.sealed).count(),
        if same {
            ""
        } else {
            "  <- placed again on these graphs they differ from the build's"
        }
    );
    // region -> (springs, with ground above, with a connection placed)
    let mut regions: BTreeMap<(String, String), [usize; 3]> = BTreeMap::new();
    let mut left_out = Vec::new();
    // [up, down][the walk, the spring]: what a route between a spring's
    // foot and its nearest ledge takes.
    let mut routes = [[0usize; 2]; 2];
    for s in &springs {
        let grace = near(s);
        let region = grace
            .and_then(|g| g.1.region.clone())
            .unwrap_or_else(|| "?".into());
        let name = grace.map_or(String::new(), |(d, g)| {
            format!(
                "{d:.0} m from {}",
                g.name.as_deref().unwrap_or("a Site of Grace")
            )
        });
        // Its connections among the build's, and those with ground.
        let mine: Vec<usize> = links
            .iter()
            .enumerate()
            .filter(|(_, l)| {
                l.kind == LinkKind::Spring
                    && [l.from, l.to]
                        .iter()
                        .any(|e| e.map == s.map && e.at == s.at)
            })
            .map(|(i, _)| i)
            .collect();
        let placed = mine.iter().filter(|&&i| world.is_placed(i)).count();
        let r = regions
            .entry((s.map.as_str().to_string(), region.clone()))
            .or_default();
        r[0] += 1;
        r[1] += usize::from(!s.tops.is_empty());
        r[2] += usize::from(placed > 0);
        let tops: Vec<String> = s
            .tops
            .iter()
            .map(|t| {
                format!(
                    "{}{:+.0} m at {:.0} m",
                    match (t.up, t.down) {
                        (true, true) => "<->",
                        (true, false) => "up ",
                        _ => "dn ",
                    },
                    t.at[2] - s.at[2],
                    (t.at[0] - s.at[0]).hypot(t.at[1] - s.at[1])
                )
            })
            .collect();
        // What a route makes of it: from the foot to the nearest ledge
        // and back, on foot and through the spring.
        let graph = graphs.iter().find(|g| g.map == s.map);
        let mut used = String::new();
        if let (Some(g), Some(t)) = (graph, s.tops.first()) {
            for (way, from, to, open) in [("up", s.at, t.at, t.up), ("down", t.at, s.at, t.down)] {
                if !open {
                    continue;
                }
                let walk = g.find(from, true, [to[0], to[1]], Some(to[2])).ok();
                let spring = match &walk {
                    Some(w) => {
                        world.shortcut(s.map, from, true, [to[0], to[1]], Some(to[2]), w.length_m)
                    }
                    None => world
                        .find(s.map, from, true, s.map, [to[0], to[1]], Some(to[2]))
                        .ok(),
                };
                let took = spring
                    .as_ref()
                    .is_some_and(|r| r.via.iter().any(|v| v.kind == LinkKind::Spring));
                routes[usize::from(way == "down")][usize::from(took)] += 1;
                used.push_str(&format!(
                    "; {way}: {}, {}",
                    walk.map_or("no walk".to_string(), |w| format!(
                        "walk {:.0} m",
                        w.length_m
                    )),
                    match (&spring, took) {
                        (Some(r), true) => format!("spring {:.0} m", r.length_m),
                        (Some(_), false) => "another way".to_string(),
                        (None, _) if s.sealed => "sealed: the walk".to_string(),
                        (None, _) => "the walk".to_string(),
                    }
                ));
            }
        }
        let line = format!(
            "{:11} ({:6.1}, {:6.1}, {:6.1}) jump {:3.0} m, fall {}{}  {region}, {name}",
            s.map.as_str(),
            s.at[0],
            s.at[1],
            s.at[2],
            s.rise,
            s.fall.map_or("none".to_string(), |f| format!(
                "to {:+.0} m",
                f.top - s.at[2]
            )),
            if s.sealed { ", sealed" } else { "" },
        );
        println!(
            "  {} {line}: {}",
            if placed > 0 { "ok " } else { "NO " },
            if tops.is_empty() {
                "no ground above on the graph".to_string()
            } else {
                format!(
                    "{} ({placed} of {} placed){used}",
                    tops.join(", "),
                    mine.len()
                )
            }
        );
        if placed == 0 {
            left_out.push(line);
        }
    }
    println!(
        "routes between a spring's foot and its nearest ledge: up {} through the spring, {} on foot; down {} through the spring, {} on foot",
        routes[0][1], routes[0][0], routes[1][1], routes[1][0]
    );
    // The Sites of Grace near the Church of Elleh whose way from it
    // takes a spring, as the page's routes find it: the walk on the
    // map's own graph first, the spring where it saves the walk around.
    use codex_items::shadow::ELLEH;
    let over = codex_core::coords::MapName::Overworld;
    if let Some(g) = graphs.iter().find(|g| g.map == over) {
        let mut took = Vec::new();
        let mut asked = 0;
        for p in graces.iter().filter(|p| {
            p.map == over && (p.x - ELLEH[0]).hypot(p.y - ELLEH[1]) < 2500.0 && p.h.is_some()
        }) {
            asked += 1;
            let to = [p.x, p.y];
            let walk = g.find(ELLEH, true, to, p.h).ok();
            let route = match &walk {
                Some(w) => world.shortcut(over, ELLEH, true, to, p.h, w.length_m),
                None => world.find(over, ELLEH, true, over, to, p.h).ok(),
            };
            if let Some(r) = route.filter(|r| r.via.iter().any(|v| v.kind == LinkKind::Spring)) {
                let foot = r.via.iter().find(|v| v.kind == LinkKind::Spring).unwrap();
                took.push(format!(
                    "{} ({:.0} m; {}; the spring at ({:.0}, {:.0}))",
                    p.name.as_deref().unwrap_or("?"),
                    r.length_m,
                    walk.map_or("no walk".to_string(), |w| format!(
                        "on foot {:.0} m",
                        w.length_m
                    )),
                    foot.from.at[0].min(foot.to.at[0]),
                    if foot.from.at[2] < foot.to.at[2] {
                        foot.from.at[1]
                    } else {
                        foot.to.at[1]
                    },
                ));
            }
        }
        println!(
            "Sites of Grace within 2.5 km of the Church of Elleh whose way from it takes a spring: {} of {asked}",
            took.len()
        );
        for t in &took {
            println!("  {t}");
        }
    }
    println!("spiritsprings by region (in the layouts, with ground above, in the graph):");
    let mut sum = [0; 3];
    for ((map, region), r) in &regions {
        println!("  {map:11} {region}: {}, {}, {}", r[0], r[1], r[2]);
        for k in 0..3 {
            sum[k] += r[k];
        }
    }
    println!("  all: {}, {}, {}", sum[0], sum[1], sum[2]);
    println!("spiritsprings left out of the routes: {}", left_out.len());
    for l in &left_out {
        println!("  {l}");
    }
    Ok(())
}

/// `check-links`: the connections, known paths across the maps, and the
/// doors at walls (see the top of this file).
/// The world state the checks take (stage 57), from `CODEX_STATE`:
/// `open` or unset, historical raw baseline (never a live snapshot);
/// `fresh`, a new character's world (no flag on, no key held);
/// `flags:<id>,<id>[;items:<id>,...]`, those flags on and keys held.
/// `observed[;flags:...][;items:...]` applies live interaction rules.
/// Repeat an item id to model a stack. Append `;mounted:1` or `;mounted:0`
/// to specify a known movement mode.
fn census_state() -> Option<codex_core::ways::WorldState> {
    parse_census_state(&std::env::var("CODEX_STATE").unwrap_or_default())
}

fn parse_census_state(v: &str) -> Option<codex_core::ways::WorldState> {
    use codex_core::ways::WorldState;
    match v {
        "" | "open" => None,
        "fresh" => Some(WorldState::fresh()),
        _ => {
            let mut parts = v.split(';').peekable();
            let mut s = if parts.next_if_eq(&"observed").is_some() {
                WorldState::observed()
            } else {
                WorldState::fresh()
            };
            for part in parts {
                let (k, list) = part.split_once(':').unwrap_or((part, ""));
                let ids = list.split(',').filter_map(|x| x.trim().parse::<u32>().ok());
                match k {
                    "flags" => s.flags.extend(ids),
                    "items" => ids.for_each(|id| s.count_item(id, 1)),
                    "mounted" if s.live() => {
                        s.mounted = match list {
                            "1" => Some(true),
                            "0" => Some(false),
                            _ => None,
                        }
                    }
                    _ => {}
                }
            }
            Some(s)
        }
    }
}

/// The name of the state the checks take, for their output.
fn census_state_name() -> String {
    match std::env::var("CODEX_STATE").unwrap_or_default().as_str() {
        "" | "open" => "all open".into(),
        "fresh" => "fresh world".into(),
        v => v.to_string(),
    }
}

/// The connections the census's world state lets through (stage 57b),
/// with what the closed ones need.
fn stated_links(links: Vec<codex_core::paths::Link>) -> Vec<codex_core::paths::Link> {
    let Some(s) = census_state() else {
        return links;
    };
    let open = links
        .iter()
        .filter_map(|l| l.allowed_direction(&s))
        .collect();
    let closed: Vec<_> = links
        .iter()
        .filter(|l| !l.available(false, &s) || (l.two_way && !l.available(true, &s)))
        .collect();
    println!(
        "connections closed in the {} state: {}",
        census_state_name(),
        closed.len()
    );
    for l in &closed {
        if let Some(g) = &l.gate {
            println!("    connection {} closed: {}", l.entity, g.says());
        }
    }
    open
}

fn bind_actions(g: &mut codex_core::paths::Graph, dir: &std::path::Path) {
    use codex_core::navigate::{LINKS_FILE, read_climbs, read_fall_ways};
    let links: Vec<codex_core::paths::Link> = std::fs::read(dir.join(LINKS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    g.set_fall_ways(&read_fall_ways(Some(dir), g.map));
    g.set_climbs(&read_climbs(Some(dir), g.map));
    g.set_leaps(&codex_core::navigate::read_leaps(Some(dir), g.map));
    g.bind_link_drops(&links);
    let bytes = std::fs::read(codex_map::pathgraph::graph_path(dir, g.map)).unwrap_or_default();
    if let Some(Err(said)) = codex_core::navigate::bind_drops(g, dir, &bytes) {
        eprintln!("{said}");
    }
}

/// A graph as the census's world state leaves it.
fn stated(g: codex_core::paths::Graph) -> codex_core::paths::Graph {
    match census_state() {
        Some(s) => g.with_state(&s).unwrap_or(g),
        None => g.open_walk(),
    }
}

fn check_links(dir: &str, places: Option<&str>) -> Result<(), String> {
    use codex_core::coords::MapName;
    use codex_core::paths::{Graph, Link, World};
    use std::sync::Arc;
    use std::time::Instant;

    let dir = std::path::Path::new(dir);
    let load = |map: MapName| -> Result<Arc<Graph>, String> {
        let p = codex_map::pathgraph::graph_path(dir, map);
        let b = std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let mut g = Graph::from_bytes(&b)?;
        bind_actions(&mut g, dir);
        Ok(Arc::new(stated(g)))
    };
    let t = Instant::now();
    let over = load(MapName::Overworld)?;
    let under = load(MapName::Underground)?;
    // The Realm of Shadow's graph is there when the game has the DLC.
    let dlc = load(MapName::Dlc).ok();
    println!(
        "graphs: overworld {} nodes, underground {} nodes, dlc {} nodes, read in {:.0} ms",
        over.node_count(),
        under.node_count(),
        dlc.as_ref().map_or(0, |g| g.node_count()),
        t.elapsed().as_secs_f32() * 1000.0
    );
    let text = std::fs::read_to_string(dir.join(codex_core::navigate::LINKS_FILE))
        .map_err(|e| format!("links: {e}"))?;
    let links: Vec<Link> = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let links = stated_links(links);
    let t = Instant::now();
    let mut graphs = vec![over.clone(), under.clone()];
    graphs.extend(dlc.clone());
    let world = World::new(graphs, &links);
    println!(
        "{} connections, {} with ground at both ends, joined in {:.1} ms",
        links.len(),
        world.placed(),
        t.elapsed().as_secs_f32() * 1000.0
    );
    for (i, l) in links.iter().enumerate() {
        println!(
            "  {} {:9} {:11} ({:5.0}, {:5.0}, {:6.1}) {} {:11} ({:5.0}, {:5.0}, {:6.1})  {}{}",
            if world.is_placed(i) { "ok " } else { "NO " },
            l.kind.as_str(),
            l.from.map.as_str(),
            l.from.at[0],
            l.from.at[1],
            l.from.at[2],
            if l.two_way { "<->" } else { " ->" },
            l.to.map.as_str(),
            l.to.at[0],
            l.to.at[1],
            l.to.at[2],
            l.entity,
            l.needs
                .as_deref()
                .map(|n| format!("  needs {n}"))
                .unwrap_or_default(),
        );
    }
    // Known paths: (name, from map, pixel, height, to map, pixel, height).
    use MapName::{Dlc as D, Overworld as O, Underground as U};
    type Case<'a> = (&'a str, MapName, [f32; 3], MapName, [f32; 3]);
    let elleh = codex_items::shadow::ELLEH;
    let mut cases: Vec<Case> = vec![
        (
            "Elleh -> Siofra River Well Depths",
            O,
            elleh,
            U,
            [4588.0, 7028.0, -482.0],
        ),
        (
            "Elleh -> Siofra River Bank",
            O,
            elleh,
            U,
            [4940.0, 6928.0, -405.0],
        ),
        (
            "Elleh -> Worshippers' Woods",
            O,
            elleh,
            U,
            [5280.0, 6676.0, -398.0],
        ),
        (
            "Elleh -> Nokron, Eternal City",
            O,
            elleh,
            U,
            [4550.0, 6958.0, -150.0],
        ),
        (
            "Elleh -> Night's Sacred Ground",
            O,
            elleh,
            U,
            [4793.0, 6901.0, -252.9],
        ),
        (
            "Elleh -> Ainsel River Well Depths",
            O,
            elleh,
            U,
            [2777.0, 4640.0, 123.1],
        ),
        (
            "Elleh -> Ainsel River Main",
            O,
            elleh,
            U,
            [2710.0, 4267.0, 189.1],
        ),
        ("Elleh -> Nokstella", O, elleh, U, [2406.0, 4460.0, 107.4]),
        (
            "Elleh -> Lake of Rot Shoreside",
            O,
            elleh,
            U,
            [2068.0, 4603.0, -39.9],
        ),
        (
            "Elleh -> Grand Cloister",
            O,
            elleh,
            U,
            [1965.0, 5062.0, -60.6],
        ),
        ("Elleh -> Astel", O, elleh, U, [1600.0, 6094.0, -106.1]),
        (
            "Elleh -> Deeproot Depths",
            O,
            elleh,
            U,
            [4233.0, 3526.0, 495.5],
        ),
        (
            "Elleh -> Mohgwyn Mausoleum Entrance",
            O,
            elleh,
            U,
            [5719.0, 6745.0, -241.8],
        ),
        (
            "Elleh -> Below the Well",
            O,
            elleh,
            U,
            [5360.0, 6328.0, -352.1],
        ),
        (
            "Siofra River Bank -> Elleh",
            U,
            [4940.0, 6928.0, -405.0],
            O,
            elleh,
        ),
        (
            "Ainsel River Well Depths -> Elleh",
            U,
            [2777.0, 4640.0, 123.1],
            O,
            elleh,
        ),
        ("Astel -> Elleh", U, [1600.0, 6094.0, -106.1], O, elleh),
        (
            "Prince of Death's Throne -> Elleh",
            U,
            [4452.0, 3118.0, 547.1],
            O,
            elleh,
        ),
        (
            "Siofra River Bank -> Worshippers' Woods",
            U,
            [4940.0, 6928.0, -405.0],
            U,
            [5280.0, 6676.0, -398.0],
        ),
        (
            "Siofra River Bank -> Deeproot Depths",
            U,
            [4940.0, 6928.0, -405.0],
            U,
            [4233.0, 3526.0, 495.5],
        ),
        (
            "Grand Cloister -> Astel",
            U,
            [1965.0, 5062.0, -60.6],
            U,
            [1600.0, 6094.0, -106.1],
        ),
        // Stage 23a: the regions joined, and ways with needs weighed.
        (
            "Elleh -> Erdtree Sanctuary (not through Deeproot)",
            O,
            elleh,
            O,
            [4365.0, 3707.0, 1118.0],
        ),
        (
            "Elleh -> Consecrated Snowfield",
            O,
            elleh,
            O,
            [5406.3, 2691.7, 1321.1],
        ),
        (
            "Consecrated Snowfield -> Elleh",
            O,
            [5406.3, 2691.7, 1321.1],
            O,
            elleh,
        ),
        ("Elleh -> Ordina", O, elleh, O, [5278.6, 1955.7, 1285.9]),
        (
            "Elleh -> Mohgwyn Dynasty Mausoleum Entrance",
            O,
            elleh,
            U,
            [5719.0, 6745.0, -242.0],
        ),
        (
            "Elleh -> Cocoon of the Empyrean",
            O,
            elleh,
            U,
            [5549.0, 6791.0, -131.0],
        ),
        (
            "Elleh -> Forge of the Giants",
            O,
            elleh,
            O,
            [6762.2, 2965.1, 1969.5],
        ),
        (
            "Elleh -> Crumbling Beast Grave",
            O,
            elleh,
            O,
            [5428.0, 2833.0, 1272.0],
        ),
        ("Elleh -> Maliketh", O, elleh, O, [5536.0, 2628.0, 1185.0]),
        (
            "Elleh -> Dragonlord Placidusax",
            O,
            elleh,
            O,
            [5326.0, 2663.0, 2228.0],
        ),
        (
            "Elleh -> Haligtree Canopy",
            O,
            elleh,
            O,
            [5613.0, 1326.0, 1245.0],
        ),
        (
            "Elleh -> Elphael Inner Wall",
            O,
            elleh,
            O,
            [5585.0, 773.0, 838.0],
        ),
        ("Elleh -> Malenia", O, elleh, O, [5592.0, 882.0, 678.0]),
        (
            "Elleh -> Volcano Manor",
            O,
            elleh,
            O,
            [2229.0, 2894.0, 984.0],
        ),
        (
            "Volcano Manor -> Elleh",
            O,
            [2229.0, 2894.0, 984.0],
            O,
            elleh,
        ),
        (
            "Elleh -> Temple of Eiglay",
            O,
            elleh,
            O,
            [2243.0, 3042.0, 986.0],
        ),
        ("Elleh -> Rykard", O, elleh, O, [2282.0, 2950.0, 539.0]),
        (
            "Elleh -> Ninth Mt. Gelmir Campsite",
            O,
            elleh,
            O,
            [2294.0, 2662.0, 1011.0],
        ),
        (
            "Ninth Mt. Gelmir Campsite -> Elleh",
            O,
            [2294.0, 2662.0, 1011.0],
            O,
            elleh,
        ),
        (
            "Lake-Facing Cliffs -> Elleh",
            O,
            [2960.2, 6343.1, 337.7],
            O,
            elleh,
        ),
        (
            "Liurnia Lake Shore -> Stormhill Shack (up the broken bridge)",
            O,
            [2732.1, 6156.8, 238.2],
            O,
            [3472.8, 6767.0, 204.6],
        ),
        (
            "Stormhill Shack -> Liurnia Lake Shore",
            O,
            [3472.8, 6767.0, 204.6],
            O,
            [2732.1, 6156.8, 238.2],
        ),
    ];
    if dlc.is_some() {
        cases.extend(codex_items::shadow::CHECKS.iter().copied());
    }
    println!("paths across the maps:");
    let mut worst = 0.0f32;
    for (name, fm, from, tm, to) in &cases {
        let t = Instant::now();
        let r = world.find(*fm, *from, true, *tm, [to[0], to[1]], Some(to[2]));
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        worst = worst.max(ms);
        match r {
            Ok(r) => {
                let how: Vec<String> = r
                    .parts
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        let via = r.via.get(i).map_or(String::new(), |v| {
                            format!(
                                " -> {} at ({:.0}, {:.0}, {:.0}){}",
                                v.kind.as_str(),
                                v.from.at[0],
                                v.from.at[1],
                                v.from.at[2],
                                if v.needs.is_some() { " [needs]" } else { "" }
                            )
                        });
                        format!("{} {:.0} m{via}", p.map.as_str(), p.length_m)
                    })
                    .collect();
                println!(
                    "  {name}: {:.0} m on foot, {} expanded, {ms:.1} ms: {}",
                    r.length_m,
                    r.expanded,
                    how.join("; ")
                );
            }
            Err(e) => println!("  {name}: no path ({}), {ms:.1} ms", e.as_str()),
        }
    }
    println!("slowest search {worst:.1} ms");
    let mut graphs = vec![over.clone(), under.clone()];
    graphs.extend(dlc.clone());
    spring_report(dir, &graphs, &world, &links, places)?;
    let Some(places) = places else {
        return Ok(());
    };
    reach_report(&world, places, "the Church of Elleh", O, elleh)?;
    if dlc.is_some() {
        reach_report(
            &world,
            places,
            "the Gravesite Plain's first grace",
            D,
            codex_items::shadow::GRAVESITE_PLAIN,
        )?;
    }
    // The doors at walls: places with ground at least this far above them
    // within reach of the path's end.
    const ABOVE_M: f32 = 12.0;
    let text = std::fs::read_to_string(places).map_err(|e| format!("{places}: {e}"))?;
    let file: codex_items::places::PlacesFile =
        serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let (mut cases, mut with_ok, mut without_ok, mut foot_ok, mut no_path) = (0, 0, 0, 0, 0);
    println!(
        "doors at walls (place, its height, the ground above, where the path from above ends with and without the height, and from the foot):"
    );
    for p in &file.places {
        use codex_items::places::Kind;
        let dungeon = matches!(
            p.kind,
            Kind::Grace | Kind::Catacombs | Kind::Cave | Kind::Tunnel | Kind::Grave
        );
        let (Some(h), true) = (p.h, dungeon) else {
            continue;
        };
        let g = match p.map {
            MapName::Overworld => &over,
            MapName::Underground => &under,
            MapName::Dlc => continue,
        };
        let at = [p.x, p.y];
        // The ground at the place's own height, and the ground above it.
        let Some(foot) = g.ground_near(at, h, 40.0) else {
            continue;
        };
        let Some(top) = g.ground_near(at, h + 60.0, 40.0) else {
            continue;
        };
        if top[2] - foot[2] < ABOVE_M || (foot[2] - h).abs() > 6.0 {
            continue;
        }
        cases += 1;
        let end = |from: [f32; 3], to_h: Option<f32>| {
            g.find(from, true, at, to_h)
                .ok()
                .map(|f| (f.points.last().unwrap()[2], f.length_m))
        };
        let with = end(top, Some(h));
        let without = end(top, None);
        let from_foot = end(foot, Some(h));
        let ok = |e: Option<(f32, f32)>| e.is_some_and(|e| (e.0 - foot[2]).abs() < 4.0);
        with_ok += usize::from(ok(with));
        without_ok += usize::from(ok(without));
        foot_ok += usize::from(ok(from_foot));
        no_path += usize::from(with.is_none());
        let show = |e: Option<(f32, f32)>| match e {
            Some((h, m)) => format!("{h:.0} ({m:.0} m)"),
            None => "no path".to_string(),
        };
        println!(
            "  {} {:?} {} ({:.0}, {:.0}) h {h:.0}, ground {:.0} and {:.0} above: with {}, without {}, from the foot {}{}",
            if ok(with) { "ok " } else { "BAD" },
            p.kind,
            p.name.as_deref().unwrap_or("?"),
            p.x,
            p.y,
            foot[2],
            top[2],
            show(with),
            show(without),
            show(from_foot),
            if ok(without) {
                ""
            } else {
                "  <- the height changed it"
            },
        );
    }
    println!(
        "{cases} places with ground {ABOVE_M} m or more above them: from above the path ends at the place's height for {with_ok} with the height ({no_path} without a path), {without_ok} without it; from the foot for {foot_ok}"
    );
    Ok(())
}

/// Which Sites of Grace a walk from a grace (the Church of Elleh for the
/// Lands Between, the Gravesite Plain's first for the Realm of Shadow)
/// reaches, and from which a walk leads back to it (through the
/// connections). The graces counted are those of the start's game: the
/// base game's maps, or the DLC's.
/// A place inside a small dungeon is reached when the walk from the
/// dungeon's mark ends within this of its height (metres) and this near
/// it on the map: `scripts/depth-check.py`'s `INSIDE_AT_M`,
/// `INSIDE_NEAR_M`.
const INSIDE_AT_M: f32 = 4.0;
const INSIDE_NEAR_M: f32 = 20.0;

/// `check-inside`: see the file's comment.
fn check_inside(dir: &str, places: &str, items: &str, out: Option<&str>) -> Result<(), String> {
    use codex_core::coords::MapName;
    use codex_core::navigate::inside_dungeons;
    use codex_core::paths::{Graph, Link, World};
    use serde_json::{Value, json};
    use std::collections::BTreeMap;
    use std::sync::Arc;

    let dir_p = std::path::Path::new(dir);
    let read = |f: &str| -> Result<Value, String> {
        let t = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
        serde_json::from_str(&t).map_err(|e| format!("{f}: {e}"))
    };
    let mut graphs: BTreeMap<MapName, Arc<Graph>> = BTreeMap::new();
    // Every way open, for saying which closed way a miss is behind.
    let mut raws: BTreeMap<MapName, Arc<Graph>> = BTreeMap::new();
    let state = census_state();
    println!("world state: {}", census_state_name());
    for map in [MapName::Overworld, MapName::Underground, MapName::Dlc] {
        let p = codex_map::pathgraph::graph_path(dir_p, map);
        if let Ok(b) = std::fs::read(&p) {
            let mut g = Graph::from_bytes(&b)?;
            g.set_dungeons(inside_dungeons(Some(dir_p), map));
            bind_actions(&mut g, dir_p);
            // With the game's own map the measured steps must be on.
            println!(
                "{} the {} graph is the surveyed one",
                if g.surveyed() { "PASS" } else { "FAIL" },
                map.as_str()
            );
            if state.is_none() {
                g = g.open_walk();
            }
            let raw = Arc::new(g);
            let g = state
                .as_ref()
                .and_then(|s| raw.with_state(s))
                .map_or_else(|| raw.clone(), Arc::new);
            raws.insert(map, raw);
            graphs.insert(map, g);
        }
    }
    gate_census(&raws, state.as_ref());
    let links: Vec<Link> = std::fs::read_to_string(dir_p.join(codex_core::navigate::LINKS_FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let links = stated_links(links);
    let world = World::new(graphs.values().cloned().collect(), &links);
    for reason in &world.unplaced_reasons {
        println!("unplaced {reason}");
    }
    let places = read(places)?;
    let items = read(items)?;
    let f = |v: &Value| v.as_f64().map(|x| x as f32);
    let names: BTreeMap<String, String> = items["dungeons"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| {
            Some((
                d["id"].as_str()?.to_string(),
                d["name"].as_str()?.to_string(),
            ))
        })
        .collect();
    // Each dungeon's mark on the map (its entrance), and what lies inside.
    let mut marks: BTreeMap<String, (MapName, [f32; 3])> = BTreeMap::new();
    type Want = (String, String, [f32; 3]);
    let mut want: BTreeMap<String, Vec<Want>> = BTreeMap::new();
    for p in places["places"].as_array().into_iter().flatten() {
        let (Some(d), Some(kind)) = (p["dungeon"].as_str(), p["kind"].as_str()) else {
            continue;
        };
        let map = p["map"].as_str().and_then(MapName::parse);
        if kind != "grace" && kind != "boss" {
            if let (Some(map), Some(x), Some(y), Some(h)) =
                (map, f(&p["x"]), f(&p["y"]), f(&p["h"]))
            {
                marks.entry(d.to_string()).or_insert((map, [x, y, h]));
            }
            continue;
        }
        if let Some(i) = p["inner"].as_array().filter(|i| i.len() == 3) {
            let at = [
                f(&i[0]).unwrap_or(0.0),
                f(&i[1]).unwrap_or(0.0),
                f(&i[2]).unwrap_or(0.0),
            ];
            let name = p["name"].as_str().unwrap_or("?").to_string();
            want.entry(d.to_string())
                .or_default()
                .push((kind.to_string(), name, at));
        }
    }
    for e in items["entries"].as_array().into_iter().flatten() {
        let name = e["items"][0]["name"].as_str().unwrap_or("?").to_string();
        for q in e["places"].as_array().into_iter().flatten() {
            let (Some(d), Some(i)) = (q["dungeon"].as_str(), q["inner"].as_array()) else {
                continue;
            };
            if i.len() != 3 {
                continue;
            }
            let at = [
                f(&i[0]).unwrap_or(0.0),
                f(&i[1]).unwrap_or(0.0),
                f(&i[2]).unwrap_or(0.0),
            ];
            want.entry(d.to_string())
                .or_default()
                .push(("item".into(), name.clone(), at));
        }
    }
    let mut graph = |m: MapName| graphs.get(&m).cloned();
    let mut report = Vec::new();
    let (mut total, mut reached, mut whole, mut main) = (0, 0, 0, 0);
    let mut by_kind: BTreeMap<String, [usize; 2]> = BTreeMap::new();
    // `INSIDE_ONLY=small` or `legacy`: one of the two parts.
    let only = std::env::var("INSIDE_ONLY").unwrap_or_default();
    if only == "legacy" {
        want.clear();
    }
    for (d, list) in &want {
        let name = names.get(d).cloned().unwrap_or_else(|| d.clone());
        let Some(&(map, mark)) = marks.get(d) else {
            println!("{d} {name}: no mark on the map");
            continue;
        };
        let (mut missed, mut noted, mut strict_missed) = (Vec::new(), Vec::new(), Vec::new());
        let mut conditional = Vec::new();
        for (kind, what, at) in list {
            let (why, partial, needs, drops) =
                why_missed(&mut graph, &world, (map, mark), map, *at, Some(d));
            let why = boss_only(kind, why);
            if let Some(reason) = strict_failure(&why, partial) {
                strict_missed.push(json!({"kind":kind,"name":what,"at":at,"why":reason}));
            } else if let Some(need) = needs {
                conditional.push(json!({"kind":kind,"name":what,"at":at,"why":need}));
            }
            if !partial && !matches!(why, Walk::Missed(_)) {
                print_drops(d, kind, what, map, *at, drops);
            }
            let k = by_kind.entry(kind.clone()).or_default();
            k[1] += 1;
            total += 1;
            match why {
                Walk::Reached | Walk::OffGround(_) => {
                    k[0] += 1;
                    reached += 1;
                }
                Walk::Missed(_) => {}
            }
            match why {
                Walk::Reached => {}
                Walk::OffGround(w) => noted.push(json!({
                    "kind": kind, "name": what,
                    "at": [at[0], at[1], at[2]], "why": w,
                })),
                Walk::Missed(w) => missed.push(json!({
                    "kind": kind, "name": what,
                    "at": [at[0], at[1], at[2]], "why": w,
                })),
            }
        }
        let main_ok = !missed
            .iter()
            .any(|m| m["kind"] == "grace" || m["kind"] == "boss");
        main += usize::from(main_ok);
        whole += usize::from(missed.is_empty());
        println!(
            "{d} {name}: {} of {} reached{}",
            list.len() - missed.len(),
            list.len(),
            if main_ok {
                ""
            } else {
                " (a grace or boss missed)"
            }
        );
        if let (Some(s), Some(raw)) = (state.as_ref(), raws.get(&map)) {
            for m in missed.iter_mut().chain(&mut strict_missed) {
                let at = [
                    m["at"][0].as_f64().unwrap_or(0.0) as f32,
                    m["at"][1].as_f64().unwrap_or(0.0) as f32,
                    m["at"][2].as_f64().unwrap_or(0.0) as f32,
                ];
                if let Some(b) = raw
                    .find(mark, true, [at[0], at[1]], Some(at[2]))
                    .ok()
                    .and_then(|f| raw.blocked_on(&f, s))
                {
                    m["closed"] = json!({"gate": b.id, "kind": b.kind.as_str(), "says": b.says});
                    m["why"] = json!(format!(
                        "{}; closed: {} (gate {})",
                        m["why"].as_str().unwrap_or(""),
                        b.says,
                        b.id
                    ));
                }
            }
        }
        for m in &missed {
            println!(
                "    {:5} {} at {:.0},{:.0} h {:.0}: {}",
                m["kind"].as_str().unwrap_or(""),
                m["name"].as_str().unwrap_or(""),
                m["at"][0].as_f64().unwrap_or(0.0),
                m["at"][1].as_f64().unwrap_or(0.0),
                m["at"][2].as_f64().unwrap_or(0.0),
                m["why"].as_str().unwrap_or("")
            );
        }
        if std::env::var("INSIDE_PIECES").is_ok_and(|v| v.split(',').any(|x| x == d.as_str()))
            && let Some(g) = graphs.get(&map)
        {
            pieces_report(dir_p, g, &world, map, d, mark, list);
        }
        print_noted(&noted);
        report.push(json!({
            "id": d, "name": name, "map": map.as_str(), "mark": mark,
            "destinations": list.iter().map(|(kind,name,at)| json!({"kind":kind,"name":name,"at":at})).collect::<Vec<_>>(),
            "places": list.len(), "missed": missed, "noted": noted, "strict_missed":strict_missed, "conditional":conditional,
        }));
    }
    if only != "legacy" {
        println!(
            "{} dungeons: graces and bosses all reached in {main}, whole in {whole}; {reached} of {total} places reached",
            report.len()
        );
        for (k, [r, n]) in &by_kind {
            println!("  {k}: {r} of {n}");
        }
    }
    if only != "small" {
        report.extend(check_legacy(dir_p, &graphs, &world, &places, &items));
    }
    // The floors: what stage 50c reached, never to drop (not goals).
    for (what, floor, part) in [
        ("small dungeons", INSIDE_FLOOR_SMALL, "small"),
        ("legacy areas", INSIDE_FLOOR_LEGACY, "legacy"),
        ("open-world castles and ruins", INSIDE_FLOOR_OPEN, "open"),
    ] {
        let of = |r: &&serde_json::Value| match part {
            "legacy" => r["legacy"].as_bool() == Some(true) && r["outside"].is_null(),
            "open" => r["open"].is_string(),
            _ => r["legacy"].is_null() && r["open"].is_null(),
        };
        let rows: Vec<&serde_json::Value> = report.iter().filter(of).collect();
        if rows.is_empty() {
            continue;
        }
        let reached: usize = rows
            .iter()
            .map(|r| {
                r["places"].as_u64().unwrap_or(0) as usize
                    - r["missed"].as_array().map_or(0, Vec::len)
            })
            .sum();
        let strict: usize = rows
            .iter()
            .map(|r| {
                r["places"].as_u64().unwrap_or(0) as usize
                    - r["strict_missed"].as_array().map_or(0, Vec::len)
            })
            .sum();
        println!("STRICT {what}: {strict} complete final legs, {reached} historical");
        if state.is_some() {
            println!(
                "INFO {what} ({}): {reached} places reached (all open: floor {floor})",
                census_state_name()
            );
        } else {
            println!(
                "{} {what}: {reached} places reached, floor {floor}",
                if reached >= floor { "PASS" } else { "FAIL" }
            );
        }
    }
    // The ways listed by hand that join nothing (stage 50e): the build
    // lists them in paths.json per map.
    let dead: Vec<String> = read(&dir_p.join("paths.json").to_string_lossy())
        .ok()
        .and_then(|v| v["maps"].as_object().cloned())
        .into_iter()
        .flatten()
        .flat_map(|(map, m)| {
            m["joins_dead"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(move |j| format!("{map}: {}", j.as_str().unwrap_or("?")))
        })
        .collect();
    println!(
        "{} hand ways that join nothing: {}",
        if dead.is_empty() { "PASS" } else { "FAIL" },
        dead.len()
    );
    for d in &dead {
        println!("    {d}");
    }
    for row in &mut report {
        row["world_state"] = serde_json::json!(census_state_name());
        let mut counts = std::collections::BTreeMap::new();
        let size = row["places"].as_u64().unwrap_or_default() as usize;
        if !row["outside"].is_null() {
            counts.insert("excluded", size);
        } else {
            let misses = row["strict_missed"].as_array().unwrap();
            let conditional = row["conditional"].as_array().unwrap().len();
            counts.insert("complete", size - misses.len() - conditional);
            counts.insert("conditional", conditional);
            for miss in misses {
                *counts.entry(miss_class(miss)).or_default() += 1;
            }
        }
        row["counts"] = serde_json::json!(counts);
    }
    if let Some(out) = out {
        std::fs::write(
            out,
            serde_json::to_string_pretty(&report).unwrap_or_default(),
        )
        .map_err(|e| format!("{out}: {e}"))?;
    }
    Ok(())
}

/// The gates of the graphs (stage 57): how many, of which kind, how many
/// are closed in the census's world state, and how many say what opens
/// them (a text written by hand, a key item named, a lever's place, a
/// one-way door's side) and how many do not.
fn gate_census(
    raws: &std::collections::BTreeMap<
        codex_core::coords::MapName,
        std::sync::Arc<codex_core::paths::Graph>,
    >,
    state: Option<&codex_core::ways::WorldState>,
) {
    use codex_core::ways::GateKind;
    let fresh = codex_core::ways::WorldState::fresh();
    let state = state.unwrap_or(&fresh);
    let (mut all, mut closed, mut told, mut untold) = (0, 0, 0, 0);
    let mut kinds: std::collections::BTreeMap<&str, usize> = Default::default();
    let mut untold_list = Vec::new();
    for (map, g) in raws {
        for gate in &g.gates().gates {
            all += 1;
            *kinds.entry(gate.kind.as_str()).or_default() += 1;
            if gate.open_in(state) {
                continue;
            }
            closed += 1;
            let says = gate.hand
                || match gate.kind {
                    GateKind::OneWay => gate.front.is_some(),
                    GateKind::Key => gate.item.is_some(),
                    GateKind::Lever => gate.lever.is_some(),
                    GateKind::Seal
                    | GateKind::Descent
                    | GateKind::Door
                    | GateKind::Ladder
                    | GateKind::Lift
                    | GateKind::Wall
                    | GateKind::Scripted => true,
                    // Its boss: the page names the boss nearest to where
                    // the boss stands (else to the fog wall).
                    GateKind::Boss => true,
                    GateKind::Event | GateKind::Flood | GateKind::StateOn | GateKind::StateOff => {
                        !gate.text.is_empty()
                    }
                };
            if says {
                told += 1;
            } else {
                untold += 1;
                untold_list.push(format!(
                    "{} gate {} {}: {}",
                    map.as_str(),
                    gate.id,
                    gate.kind.as_str(),
                    gate.source
                ));
            }
        }
    }
    println!(
        "gates: {all} ({}); closed in the {} state: {closed}, saying what opens them {told}, not {untold}",
        kinds
            .iter()
            .map(|(k, n)| format!("{k} {n}"))
            .collect::<Vec<_>>()
            .join(", "),
        if census_state().is_some() {
            census_state_name()
        } else {
            "fresh world".into()
        },
    );
    for u in &untold_list {
        println!("    says nothing: {u}");
    }
}

/// The census's floors (stage 50e's numbers, from the test slot's build
/// and its items; FORMAT 16 moves Redmane's Crucible Knight onto his
/// arena's floor): places reached in the small dungeons, the legacy
/// areas, and the open world's castles and ruins (since stage 50d without
/// the small dungeons' graces, counted in their own census).
const INSIDE_FLOOR_SMALL: usize = 1687;
// After 57b, 39 all-open successes relied on unsupported link gaps
// (10.6–90.7 m) and five started 11.5 or 61.9 m above their grace.
// The world-model status.md lists all 44 under “All-open historical losses”.
// The three Church District pickups use a verified running jump in
// both water states. The failed walking chord stays excluded.
// Stormveil Stonesword Key lost its only route when protected trial-15
// (replay-15, edge-21327-21378) landed on the wrong floor, 21327 -> 21378.
// Strict only: Arteria Leaf now ends short after trial-04 (replay-04,
// edge-19093-19049) lost support on 19093 -> 19049. No scan-only cuts.
const INSIDE_FLOOR_LEGACY: usize = 3329;
const INSIDE_FLOOR_OPEN: usize = 1427;

/// The legacy dungeons' part of `check-inside` (stage 50b): every grace,
/// boss, item and gathered pickup of each area of
/// `codex_items::legacy_areas`, walked to from the area's entrances (its
/// first graces); whether the area is joined to the open world on foot;
/// and the areas the graphs do not hold.
fn check_legacy(
    dir: &std::path::Path,
    graphs: &std::collections::BTreeMap<
        codex_core::coords::MapName,
        std::sync::Arc<codex_core::paths::Graph>,
    >,
    world: &codex_core::paths::World,
    places: &serde_json::Value,
    items: &serde_json::Value,
) -> Vec<serde_json::Value> {
    use codex_core::coords::MapName;
    use codex_items::legacy_areas::{AREAS, area_of, block_of_grace};
    use serde_json::{Value, json};
    use std::collections::{BTreeMap, BTreeSet};
    let f = |v: &Value| v.as_f64().map(|x| x as f32);
    let small: BTreeSet<&str> = items["dungeons"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|d| d["id"].as_str())
        .collect();
    let names: BTreeMap<&str, &str> = items["areas"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| Some((a["id"].as_str()?, a["name"].as_str()?)))
        .collect();
    let is_area = |b: &str| !b.starts_with("m60") && !b.starts_with("m61") && !small.contains(b);
    // What lies in each area: (kind, name, map, at).
    let mut want: BTreeMap<String, Vec<Want>> = BTreeMap::new();
    let mut boss_block: BTreeMap<u64, String> = BTreeMap::new();
    for e in items["entries"].as_array().into_iter().flatten() {
        let name = e["items"][0]["name"].as_str().unwrap_or("?").to_string();
        let kind = match e["source"].as_str() {
            Some("boss") => {
                if let (Some(fl), Some(b)) = (e["flag"].as_u64(), e["places"][0]["block"].as_str())
                {
                    boss_block.insert(fl, b.to_string());
                }
                continue;
            }
            Some("gathering") => "gathered",
            _ => "item",
        };
        for q in e["places"].as_array().into_iter().flatten() {
            let (Some(b), None) = (q["block"].as_str(), q["dungeon"].as_str()) else {
                continue;
            };
            let map = q["map"].as_str().and_then(MapName::parse);
            if let (true, Some(map), Some(x), Some(y), Some(h)) =
                (is_area(b), map, f(&q["x"]), f(&q["y"]), f(&q["h"]))
            {
                want.entry(b.to_string()).or_default().push((
                    kind.into(),
                    name.clone(),
                    map,
                    [x, y, h],
                ));
            }
        }
    }
    let blocks: Vec<&str> = AREAS.iter().map(|a| a.block).collect();
    let mut graces: BTreeMap<&str, (MapName, [f32; 3], String)> = BTreeMap::new();
    for p in places["places"].as_array().into_iter().flatten() {
        let (Some(id), Some(kind), Some(map)) = (
            p["id"].as_str(),
            p["kind"].as_str(),
            p["map"].as_str().and_then(MapName::parse),
        ) else {
            continue;
        };
        let (Some(x), Some(y), Some(h)) = (f(&p["x"]), f(&p["y"]), f(&p["h"])) else {
            continue;
        };
        let name = p["name"].as_str().unwrap_or("?").to_string();
        let block = match kind {
            "grace" => {
                graces.insert(id, (map, [x, y, h], name.clone()));
                id[1..]
                    .parse()
                    .ok()
                    .and_then(|n| block_of_grace(n, &blocks))
            }
            "boss" if p["dungeon"].is_null() => p["flags"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_u64)
                .find_map(|fl| boss_block.get(&fl).cloned())
                .filter(|b| is_area(b)),
            _ => None,
        };
        if let Some(b) = block {
            want.entry(b)
                .or_default()
                .push((kind.into(), name, map, [x, y, h]));
        }
    }
    // The open world's nodes: those on the ground of no block placed by a
    // conversion row (the legacy dungeons, the small dungeons, the
    // underground).
    let manifest: Value = std::fs::read_to_string(dir.join("paths.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let ranges = |map: MapName| -> Vec<[u32; 2]> {
        manifest["maps"][map.as_str()]["legacy"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(_, r)| Some([r[0].as_u64()? as u32, r[1].as_u64()? as u32]))
            .collect()
    };
    let in_graph = |block: &str| {
        [MapName::Overworld, MapName::Underground, MapName::Dlc]
            .iter()
            .any(|m| manifest["maps"][m.as_str()]["legacy"][format!("{block}_00_00")].is_array())
    };
    let maps: Vec<MapName> = graphs.keys().copied().collect();
    let inner: Vec<Vec<bool>> = (maps.iter())
        .map(|&m| {
            let file = manifest["maps"][m.as_str()]["nodes"].as_u64();
            standing_on(&graphs[&m], file, &ranges(m))
        })
        .collect();
    let open_world = |reach: &Vec<Vec<bool>>| {
        reach.iter().enumerate().any(|(gi, v)| {
            maps.get(gi).is_some_and(|m| *m != MapName::Underground)
                && v.iter().zip(&inner[gi]).any(|(&r, &inner)| r && !inner)
        })
    };
    let mut graph = |m: MapName| graphs.get(&m).cloned();
    let mut report = Vec::new();
    let (mut whole, mut main) = (0, 0);
    let mut tally = Tally::default();
    println!("Legacy dungeons and areas (from their entrances):");
    for (block, list) in &want {
        // An area the item list names no name for: its first entrance's.
        let name = names
            .get(block.as_str())
            .copied()
            .or_else(|| {
                let e = area_of(block)?.entrances.first()?;
                graces.get(e).map(|g| g.2.as_str())
            })
            .unwrap_or("?");
        let Some(area) = area_of(block) else {
            println!("{block} {name}: {} places, no entrance listed", list.len());
            continue;
        };
        if let Some(why) = area.outside {
            println!(
                "{block} {name}: {} places, outside the census: {why}",
                list.len()
            );
            report.push(json!({"id": block, "name": name, "legacy": true,
                "places": list.len(), "outside": why}));
            continue;
        }
        let entrances: Vec<(MapName, [f32; 3], &str)> = area
            .entrances
            .iter()
            .filter_map(|e| graces.get(e).map(|g| (g.0, g.1, g.2.as_str())))
            .collect();
        if entrances.is_empty() {
            println!("{block} {name}: its entrances are not in the places");
            continue;
        }
        let Census {
            missed,
            noted,
            strict_missed,
            conditional,
        } = walk_group(&mut graph, world, list, &entrances, &mut tally, Some(block));
        // Joined to the open world: the walk from the main entrance
        // reaches its nodes, and they walk back to it.
        let (m0, e0, n0) = entrances[0];
        let joined = match (world.reach(m0, e0, false), world.reach(m0, e0, true)) {
            (Some(t), Some(b)) => match (open_world(&t), open_world(&b)) {
                (true, true) => "out and back in on foot",
                (true, false) => "out on foot only",
                (false, true) => "in on foot only",
                (false, false) => "not on foot",
            },
            _ => "no ground at the entrance",
        };
        let main_ok = !missed
            .iter()
            .any(|m| m["kind"] == "grace" || m["kind"] == "boss");
        main += usize::from(main_ok);
        whole += usize::from(missed.is_empty());
        println!(
            "{block} {name}: {} of {} reached{} (from {}; open world: {joined}{})",
            list.len() - missed.len(),
            list.len(),
            if main_ok {
                ""
            } else {
                " (a grace or boss missed)"
            },
            entrances.iter().map(|e| e.2).collect::<Vec<_>>().join(", "),
            if in_graph(block) {
                ""
            } else {
                "; no navmesh of its own"
            }
        );
        print_missed(&missed);
        if std::env::var("INSIDE_PIECES").is_ok_and(|v| v.split(',').any(|x| x == block.as_str()))
            && let Some(g) = graphs.get(&m0)
        {
            let at: Vec<(String, String, [f32; 3])> = list
                .iter()
                .filter(|w| w.2 == m0)
                .map(|w| (w.0.clone(), w.1.clone(), w.3))
                .collect();
            pieces_report(dir, g, world, m0, block, e0, &at);
        }
        print_noted(&noted);
        report.push(json!({
            "id": block, "name": name, "legacy": true, "map": m0.as_str(),
            "entrances": area.entrances, "entrance": n0, "joined": joined, "destinations": roster(list),
            "places": list.len(), "missed": missed, "noted": noted, "strict_missed":strict_missed, "conditional":conditional,
        }));
    }
    println!(
        "{} areas: graces and bosses all reached in {main}, whole in {whole}; {} of {} places reached",
        report.iter().filter(|r| r["outside"].is_null()).count(),
        tally.reached,
        tally.total
    );
    tally.print();
    if std::env::var("INSIDE_ONLY").as_deref() != Ok("legacy") {
        report.extend(check_open(&mut graph, world, places, items, &graces));
    }
    report
}

/// The census's counts: places reached and in all, by kind.
#[derive(Default)]
struct Tally {
    total: usize,
    reached: usize,
    by_kind: std::collections::BTreeMap<String, [usize; 2]>,
}

impl Tally {
    fn print(&self) {
        for (k, [r, n]) in &self.by_kind {
            println!("  {k}: {r} of {n}");
        }
    }
}

/// A place the census walks to: (kind, name, map, at).
type Want = (String, String, codex_core::coords::MapName, [f32; 3]);

fn roster(list: &[Want]) -> Vec<serde_json::Value> {
    list.iter()
        .map(|(kind, name, map, at)| {
            serde_json::json!({
                "kind":kind, "name":name, "map":map.as_str(), "at":at
            })
        })
        .collect()
}

#[derive(Default)]
struct Census {
    missed: Vec<serde_json::Value>,
    strict_missed: Vec<serde_json::Value>,
    noted: Vec<serde_json::Value>,
    conditional: Vec<serde_json::Value>,
}

/// The graces of the given ids, as the census walks from them.
fn graces_at<'g>(
    graces: &'g std::collections::BTreeMap<&str, (codex_core::coords::MapName, [f32; 3], String)>,
    ids: &[&str],
) -> Vec<(codex_core::coords::MapName, [f32; 3], &'g str)> {
    ids.iter()
        .filter_map(|e| graces.get(*e).map(|g| (g.0, g.1, g.2.as_str())))
        .collect()
}

/// The walks to a group's places from its entrances (the first that
/// reaches each): the missed and the noted, counted in `tally`.
fn walk_group(
    graph: &mut dyn FnMut(
        codex_core::coords::MapName,
    ) -> Option<std::sync::Arc<codex_core::paths::Graph>>,
    world: &codex_core::paths::World,
    list: &[Want],
    entrances: &[(codex_core::coords::MapName, [f32; 3], &str)],
    tally: &mut Tally,
    region: Option<&str>,
) -> Census {
    use serde_json::json;
    let mut census = Census::default();
    let Census {
        missed,
        strict_missed,
        noted,
        conditional,
    } = &mut census;
    for (kind, what, map, at) in list {
        // Keep the first success of each metric independently. A partial
        // result at one entrance must not hide a complete walk from another.
        let mut why = Walk::Missed("no entrance".into());
        let mut failure = Some("no entrance".to_owned());
        let mut requirement = None;
        let mut chosen = None;
        for &(m, e, _) in entrances {
            let (walk, partial, needs, drops) = why_missed(graph, world, (m, e), *map, *at, None);
            let candidate = boss_only(kind, walk);
            let reason = strict_failure(&candidate, partial);
            if matches!(why, Walk::Missed(_)) {
                why = candidate;
                failure = reason.clone();
            }
            if reason.is_none() {
                failure = None;
                requirement = needs;
                chosen = drops;
                if requirement.is_none() {
                    break;
                }
            }
        }
        if let Some(region) = region {
            print_drops(region, kind, what, *map, *at, chosen);
        }
        let k = tally.by_kind.entry(kind.clone()).or_default();
        k[1] += 1;
        tally.total += 1;
        let entry = |w: &str| {
            json!({
                "kind": kind, "name": what, "map": map.as_str(),
                "at": [at[0], at[1], at[2]], "why": w,
            })
        };
        if let Some(reason) = failure {
            strict_missed.push(entry(&reason));
        } else if let Some(need) = requirement {
            conditional.push(entry(&need));
        }
        match why {
            Walk::Reached => {
                k[0] += 1;
                tally.reached += 1;
            }
            Walk::OffGround(w) => {
                k[0] += 1;
                tally.reached += 1;
                noted.push(entry(&w));
            }
            Walk::Missed(w) => missed.push(entry(&w)),
        }
    }
    census
}

fn print_missed(missed: &[serde_json::Value]) {
    for m in missed {
        println!(
            "    {:8} {} at {:.0},{:.0} h {:.0}: {}",
            m["kind"].as_str().unwrap_or(""),
            m["name"].as_str().unwrap_or(""),
            m["at"][0].as_f64().unwrap_or(0.0),
            m["at"][1].as_f64().unwrap_or(0.0),
            m["at"][2].as_f64().unwrap_or(0.0),
            m["why"].as_str().unwrap_or("")
        );
    }
}

/// The open world's castles, forts and ruins ([`codex_items::legacy_areas::OPEN_CASTLES`],
/// every place of kind `ruins`): the land's places around their marks,
/// walked to from their graces.
fn check_open(
    graph: &mut dyn FnMut(
        codex_core::coords::MapName,
    ) -> Option<std::sync::Arc<codex_core::paths::Graph>>,
    world: &codex_core::paths::World,
    places: &serde_json::Value,
    items: &serde_json::Value,
    graces: &std::collections::BTreeMap<&str, (codex_core::coords::MapName, [f32; 3], String)>,
) -> Vec<serde_json::Value> {
    use codex_core::coords::MapName;
    use codex_items::legacy_areas::{
        CASTLE_HEIGHT_M, OPEN_CASTLES, OPEN_RUINS, RUINS_HEIGHT_M, RUINS_RADIUS_M,
    };
    use serde_json::{Value, json};
    let f = |v: &Value| v.as_f64().map(|x| x as f32);
    let land = |b: &str| b.starts_with("m60") || b.starts_with("m61");
    // The land's places: items, gathered, and bosses (by their reward's
    // place).
    let mut all: Vec<Want> = Vec::new();
    let mut boss_land = std::collections::BTreeSet::new();
    for e in items["entries"].as_array().into_iter().flatten() {
        let name = e["items"][0]["name"].as_str().unwrap_or("?").to_string();
        let kind = match e["source"].as_str() {
            Some("boss") => {
                if e["places"][0]["block"].as_str().is_some_and(land) {
                    boss_land.extend(e["flag"].as_u64());
                }
                continue;
            }
            Some("gathering") => "gathered",
            _ => "item",
        };
        for q in e["places"].as_array().into_iter().flatten() {
            let (Some(b), None) = (q["block"].as_str(), q["dungeon"].as_str()) else {
                continue;
            };
            if let (true, Some(map), Some(x), Some(y), Some(h)) = (
                land(b),
                q["map"].as_str().and_then(MapName::parse),
                f(&q["x"]),
                f(&q["y"]),
                f(&q["h"]),
            ) {
                all.push((kind.into(), name.clone(), map, [x, y, h]));
            }
        }
    }
    let mut marks: Vec<(String, String, MapName, [f32; 3])> = Vec::new();
    for p in places["places"].as_array().into_iter().flatten() {
        let (Some(id), Some(kind), Some(map), Some(x), Some(y), Some(h)) = (
            p["id"].as_str(),
            p["kind"].as_str(),
            p["map"].as_str().and_then(MapName::parse),
            f(&p["x"]),
            f(&p["y"]),
            f(&p["h"]),
        ) else {
            continue;
        };
        let name = p["name"].as_str().unwrap_or("?").to_string();
        match kind {
            // A small dungeon's grace is its census's, as its items are.
            "grace" if p["dungeon"].is_null() => {
                all.push(("grace".into(), name.clone(), map, [x, y, h]))
            }
            "boss"
                if p["dungeon"].is_null()
                    && p["flags"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_u64)
                        .any(|fl| boss_land.contains(&fl)) =>
            {
                all.push(("boss".into(), name.clone(), map, [x, y, h]))
            }
            "castle" | "ruins" => marks.push((id.to_string(), kind.to_string(), map, [x, y, h])),
            _ => {}
        }
        let _ = name;
    }
    // The castles' and ruins' marks the graphs' areas of gap rules are
    // placed at (`OpenCastle::mark`, `OpenRuin::mark`, stage 50e) are the
    // places' list's, and every one of the list is there.
    let listed: Vec<(&str, &str, MapName, [f32; 3])> = OPEN_CASTLES
        .iter()
        .map(|c| (c.place, "castle", c.map, c.mark))
        .chain(OPEN_RUINS.iter().map(|r| (r.place, "ruins", r.map, r.mark)))
        .collect();
    let same = |m: &(String, String, MapName, [f32; 3]), l: &(&str, &str, MapName, [f32; 3])| {
        m.0 == l.0
            && m.1 == l.1
            && m.2 == l.2
            && (m.3[0] - l.3[0]).hypot(m.3[1] - l.3[1]) < 1.0
            && (m.3[2] - l.3[2]).abs() < 1.0
    };
    let off: Vec<&str> = listed
        .iter()
        .filter(|l| !marks.iter().any(|m| same(m, l)))
        .map(|l| l.0)
        .chain(
            marks
                .iter()
                .filter(|m| !listed.iter().any(|l| same(m, l)))
                .map(|m| m.0.as_str()),
        )
        .collect();
    println!(
        "{}  open castles' and ruins' marks as the places' list has them ({} of {}){}",
        if off.is_empty() { "PASS" } else { "FAIL" },
        listed.len() - off.len().min(listed.len()),
        marks.len(),
        if off.is_empty() {
            String::new()
        } else {
            format!(": off {off:?}")
        }
    );
    let names: std::collections::BTreeMap<&str, &str> = places["places"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p["id"].as_str()?, p["name"].as_str()?)))
        .collect();
    let mut report = Vec::new();
    let (mut whole, mut main, mut groups) = (0, 0, 0);
    let mut tally = Tally::default();
    println!("The open world's castles, forts and ruins (from their graces):");
    for (id, kind, map, mark) in &marks {
        let name = names.get(id.as_str()).copied().unwrap_or("?");
        let (radius, height, entrances): (f32, f32, Vec<&str>) = match kind.as_str() {
            "castle" => match OPEN_CASTLES.iter().find(|c| c.place == id) {
                Some(c) => (c.radius_m, CASTLE_HEIGHT_M, c.entrances.to_vec()),
                None => {
                    println!("{id} {name}: a castle with no entrance listed");
                    continue;
                }
            },
            // A ruin: from the open world's grace nearest its mark (rows
            // of eight digits; a dungeon's are of six).
            // In a world not all open (stage 57b) the next two nearest
            // too: the nearest may be one inside a boss's arena, lit
            // only once the boss is beaten.
            _ => {
                let d = |g: &[f32; 3]| (g[0] - mark[0]).hypot(g[1] - mark[1]);
                let mut near: Vec<(&str, f32)> = graces
                    .iter()
                    .filter(|(gid, g)| g.0 == *map && gid.len() == 9)
                    .map(|(gid, g)| (*gid, d(&g.1)))
                    .collect();
                near.sort_by(|a, b| a.1.total_cmp(&b.1));
                near.truncate(if census_state().is_some() { 3 } else { 1 });
                (
                    RUINS_RADIUS_M,
                    RUINS_HEIGHT_M,
                    near.into_iter().map(|n| n.0).collect(),
                )
            }
        };
        let list: Vec<Want> = all
            .iter()
            .filter(|w| {
                w.2 == *map
                    && (w.3[0] - mark[0]).hypot(w.3[1] - mark[1]) <= radius
                    && (w.3[2] - mark[2]).abs() <= height
            })
            .cloned()
            .collect();
        if list.is_empty() {
            continue;
        }
        let to_ent = |es: &[&str]| graces_at(graces, es);
        let (mut ent, others) = if kind == "castle" {
            (to_ent(&entrances), Vec::new())
        } else {
            (
                to_ent(&entrances[..entrances.len().min(1)]),
                entrances.iter().skip(1).copied().collect(),
            )
        };
        if ent.is_empty() {
            println!("{id} {name}: its graces are not in the places");
            continue;
        }
        // The nearest grace shut in by a closed way (the world state's: a
        // grace inside a boss's arena): from the one of the nearest three
        // that reaches the most, said so.
        let mut shut_in = None;
        if !others.is_empty() {
            let Census { missed: m, .. } =
                walk_group(graph, world, &list, &ent, &mut Tally::default(), None);
            let mut best = m.len();
            if best > 0 {
                for o in &others {
                    let e = to_ent(&[o]);
                    if e.is_empty() {
                        continue;
                    }
                    let Census { missed: m2, .. } =
                        walk_group(graph, world, &list, &e, &mut Tally::default(), None);
                    if m2.len() < best {
                        best = m2.len();
                        shut_in.get_or_insert(ent[0].2);
                        ent = e;
                    }
                }
            }
        }
        groups += 1;
        let Census {
            missed,
            noted,
            strict_missed,
            conditional,
        } = walk_group(graph, world, &list, &ent, &mut tally, Some(id));
        let main_ok = !missed
            .iter()
            .any(|m| m["kind"] == "grace" || m["kind"] == "boss");
        main += usize::from(main_ok);
        whole += usize::from(missed.is_empty());
        println!(
            "{id} {name} ({kind}, {radius:.0} m): {} of {} reached{} (from {}{})",
            list.len() - missed.len(),
            list.len(),
            if main_ok {
                ""
            } else {
                " (a grace or boss missed)"
            },
            ent.iter().map(|e| e.2).collect::<Vec<_>>().join(", "),
            shut_in.map_or(String::new(), |g| format!(
                "; {g}, nearer, reaches less: shut in by a closed way"
            )),
        );
        print_missed(&missed);
        print_noted(&noted);
        report.push(json!({
            "id": id, "name": name, "open": kind, "map": map.as_str(),
            "entrances": entrances, "radius": radius, "destinations": roster(&list),
            "places": list.len(), "missed": missed, "noted": noted, "strict_missed":strict_missed, "conditional":conditional,
        }));
    }
    println!(
        "{groups} castles and ruins: graces and bosses all reached in {main}, whole in {whole}; {} of {} places reached",
        tally.reached, tally.total
    );
    tally.print();
    report
}

/// How a planned walk to a place of the census ends.
#[derive(Clone)]
enum Walk {
    /// On its floor, near it.
    Reached,
    /// A boss whose record lies off any ground (its spawn point in the
    /// air or under the arena): the walk ends on the floor at its spot.
    /// Counted as reached, and listed with why. (An item or a grace off
    /// the ground stays missed: it may lie on a ledge with no navmesh.)
    OffGround(String),
    /// Not there, and why.
    Missed(String),
}

/// How far from a record the ground under or over it is looked for, on
/// the map (metres): no node this near at its height means it lies off
/// the ground.
const OFF_GROUND_NEAR_M: f32 = 6.0;

fn miss_class(miss: &serde_json::Value) -> &'static str {
    if !miss["closed"].is_null() {
        return "blocked";
    }
    match miss["why"].as_str().unwrap_or_default() {
        "partial final leg" | "leads to the entrance" => "partial",
        "start_off_mesh" | "no entrance" | "no_graph" | "other_map" | "no path" => "unplaced",
        s if s.contains("off its floor") || s.contains("off the ground") => "off_floor",
        _ => "unreachable",
    }
}

fn strict_failure(w: &Walk, partial: bool) -> Option<String> {
    match w {
        Walk::Missed(reason) => Some(reason.clone()),
        _ if partial => Some("partial final leg".into()),
        _ => None,
    }
}

/// A record off the ground counts only for a boss.
fn boss_only(kind: &str, w: Walk) -> Walk {
    match w {
        Walk::OffGround(why) if kind != "boss" => Walk::Missed(why),
        w => w,
    }
}

fn print_noted(noted: &[serde_json::Value]) {
    for m in noted {
        println!(
            "    ({}) {}: {}",
            m["kind"].as_str().unwrap_or(""),
            m["name"].as_str().unwrap_or(""),
            m["why"].as_str().unwrap_or("")
        );
    }
}

type Drops = Vec<(codex_core::coords::MapName, u32, u32)>;

fn print_drops(
    region: &str,
    kind: &str,
    name: &str,
    map: codex_core::coords::MapName,
    at: [f32; 3],
    drops: Option<Drops>,
) {
    if let Some(edges) = drops {
        println!(
            "DROP_ROUTE {}",
            serde_json::json!({ "region":region,"kind":kind,"name":name,"map":map,"at":at,"edges":edges })
        );
    }
}

/// How a planned walk from `from` to the place `at` on `map` (inside the
/// small dungeon `dungeon`, when given) ends, as the page and the guide
/// plan it.
fn why_missed(
    graph: &mut dyn FnMut(
        codex_core::coords::MapName,
    ) -> Option<std::sync::Arc<codex_core::paths::Graph>>,
    world: &codex_core::paths::World,
    from: (codex_core::coords::MapName, [f32; 3]),
    map: codex_core::coords::MapName,
    at: [f32; 3],
    dungeon: Option<&str>,
) -> (Walk, bool, Option<String>, Option<Drops>) {
    use codex_core::navigate::{PlanPoint, plan, plan_with_runs};
    let pts = [
        PlanPoint {
            map: from.0,
            at: [from.1[0], from.1[1]],
            h: Some(from.1[2]),
            dungeon: None,
        },
        PlanPoint {
            map,
            at: [at[0], at[1]],
            h: Some(at[2]),
            dungeon,
        },
    ];
    let mut drops = None;
    let legs = if std::env::var("INSIDE_DROPS").as_deref() == Ok("1") {
        let mut runs = Vec::new();
        let legs = plan_with_runs(graph, Some(world), &pts, |m, nodes| {
            runs.push((m, nodes.to_vec()))
        });
        let mut edges = Vec::new();
        for (m, nodes) in runs {
            let g = graph(m).expect("planned walk has a graph");
            for pair in nodes.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                if (3.0..=15.5).contains(&(g.position(a)[2] - g.position(b)[2])) {
                    edges.push((m, a, b));
                }
            }
        }
        drops = Some(edges);
        legs
    } else {
        plan(graph, Some(world), &pts)
    };
    let missed = |w: String| Walk::Missed(w);
    let historical = match legs.last() {
        None => missed("no path".to_string()),
        Some(_) if !legs.iter().all(|l| l.found) => missed(
            legs.iter()
                .find_map(|l| l.reason)
                .unwrap_or("no path")
                .to_string(),
        ),
        Some(l) if l.entrance.is_some() => missed("leads to the entrance".into()),
        Some(l) if l.map != map => missed(format!("ends on {}", l.map.as_str())),
        Some(l) => {
            let end = *l.points.last().unwrap_or(&[0.0, 0.0]);
            // Historical result used a synthetic last point at the goal.
            let far = if l.ends_short {
                0.0
            } else {
                (end[0] - at[0]).hypot(end[1] - at[1])
            };
            match l.end_h {
                Some(h) if (h - at[2]).abs() > INSIDE_AT_M => {
                    let off = h - at[2];
                    let ground = graph(map)
                        .and_then(|g| g.node_near(at, OFF_GROUND_NEAR_M, INSIDE_AT_M))
                        .is_some();
                    if !ground && far <= OFF_GROUND_NEAR_M {
                        Walk::OffGround(format!(
                            "its record lies off the ground (no navmesh within {OFF_GROUND_NEAR_M:.0} m); the walk ends {off:+.0} m from it, at its spot"
                        ))
                    } else {
                        missed(format!("ends {off:+.0} m off its floor"))
                    }
                }
                None => missed("ends at no height".into()),
                _ if far > INSIDE_NEAR_M => missed(format!("ends {far:.0} m from it")),
                _ => Walk::Reached,
            }
        }
    };
    let needs = legs
        .iter()
        .filter_map(|leg| leg.then.as_ref())
        .find_map(|via| via.needs.clone());
    (
        historical,
        legs.last().is_some_and(|l| l.ends_short),
        needs,
        drops,
    )
}

/// How far a point of the calculated network may stand from the build's own
/// points and still belong to their block.
const SAME_GROUND_M: f32 = 8.0;

/// Which points stand on the ground of `ranges`, blocks of the build as
/// `paths.json` lists them. The ranges name the build's own points, the first
/// `file`. The calculated network's come after those and belong where the
/// nearest of them stands (a point it gave way to keeps its place).
fn standing_on(g: &codex_core::paths::Graph, file: Option<u64>, ranges: &[[u32; 2]]) -> Vec<bool> {
    let all = g.node_count() as u32;
    let file = file.map_or(all, |f| all.min(f as u32));
    let own = |n: u32| ranges.iter().any(|[a, b]| (*a..*b).contains(&n));
    let cell = |p: [f32; 3]| [p[0], p[1]].map(|v| (v / SAME_GROUND_M).floor() as i32);
    let mut cells: std::collections::HashMap<[i32; 2], Vec<u32>> = Default::default();
    for n in 0..file {
        cells.entry(cell(g.position(n))).or_default().push(n);
    }
    let nearest = |p: [f32; 3]| {
        let [x, y] = cell(p);
        (x - 1..=x + 1)
            .flat_map(|x| (y - 1..=y + 1).map(move |y| [x, y]))
            .filter_map(|c| cells.get(&c))
            .flatten()
            .map(|&n| {
                let q = g.position(n);
                let far = (p[0] - q[0]).hypot(p[1] - q[1]) + 3.0 * (p[2] - q[2]).abs();
                (far, n)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .filter(|&(far, _)| far <= SAME_GROUND_M)
    };
    (0..all)
        .map(|n| match n < file {
            true => own(n),
            false => nearest(g.position(n)).is_some_and(|(_, m)| own(m)),
        })
        .collect()
}

/// The points [`pieces_report`] looks at: those on the block's ground, without
/// the ones no way leads to or from once the calculated network is in.
fn block_points(g: &codex_core::paths::Graph, file: Option<u64>, range: [u32; 2]) -> Vec<u32> {
    let all = 0..g.node_count() as u32;
    let mut used = vec![g.exact_points() == 0; g.node_count()];
    for n in all.clone() {
        for m in g.edges(n) {
            used[n as usize] = true;
            used[m as usize] = true;
        }
    }
    let on = standing_on(g, file, &[range]);
    all.filter(|&n| on[n as usize] && used[n as usize])
        .collect()
}

/// `INSIDE_PIECES`: a dungeon's pieces of graph (nodes joined by edges
/// either way) on its own ground, which the walk from its mark reaches,
/// and for each piece not reached the nearest reached node (the gap a
/// way would have to cross); then each place's nearest node and piece.
fn pieces_report(
    dir: &std::path::Path,
    g: &codex_core::paths::Graph,
    world: &codex_core::paths::World,
    map: codex_core::coords::MapName,
    d: &str,
    mark: [f32; 3],
    list: &[(String, String, [f32; 3])],
) {
    let Some((range, file)) = std::fs::read_to_string(dir.join("paths.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| {
            let r = v["maps"][map.as_str()]["legacy"][format!("{d}_00_00")]
                .as_array()?
                .clone();
            let range = [r.first()?.as_u64()? as u32, r.get(1)?.as_u64()? as u32];
            Some((range, v["maps"][map.as_str()]["nodes"].as_u64()))
        })
    else {
        println!("  {d}: no node range");
        return;
    };
    let gi = [
        codex_core::coords::MapName::Overworld,
        codex_core::coords::MapName::Underground,
        codex_core::coords::MapName::Dlc,
    ]
    .iter()
    .position(|m| *m == map)
    .unwrap_or(0);
    let there = world.reach(map, mark, false);
    let back = world.reach(map, mark, true);
    let seen = |n: u32| {
        there
            .as_ref()
            .is_some_and(|t| t.get(gi).is_some_and(|v| v[n as usize]))
    };
    let seen_back = |n: u32| {
        back.as_ref()
            .is_some_and(|t| t.get(gi).is_some_and(|v| v[n as usize]))
    };
    // Pieces within the block: union-find over edges inside it.
    let own = block_points(g, file, range);
    let mut inside = vec![false; g.node_count()];
    for &n in &own {
        inside[n as usize] = true;
    }
    let mut up: Vec<u32> = (0..g.node_count() as u32).collect();
    fn root(up: &mut [u32], mut x: u32) -> u32 {
        while up[x as usize] != x {
            let p = up[x as usize];
            up[x as usize] = up[p as usize];
            x = p;
        }
        x
    }
    for &n in &own {
        for m in g.edges(n) {
            if inside[m as usize] {
                let (x, y) = (root(&mut up, n), root(&mut up, m));
                if x != y {
                    up[x as usize] = y;
                }
            }
        }
    }
    let mut pieces: std::collections::BTreeMap<u32, Vec<u32>> = Default::default();
    for &n in &own {
        let r = root(&mut up, n);
        pieces.entry(r).or_default().push(n);
    }
    let reached: Vec<u32> = own.iter().copied().filter(|&n| seen(n)).collect();
    // `INSIDE_DUMP=<file>`: every node of the range, its place, its
    // piece, and whether the walk from the mark reaches it and it walks
    // back (CSV).
    if let Ok(path) = std::env::var("INSIDE_DUMP") {
        let mut t = String::from("node,x,y,h,piece,reached,back\n");
        for &n in &own {
            let q = g.position(n);
            t += &format!(
                "{n},{:.1},{:.1},{:.1},{},{},{}\n",
                q[0],
                q[1],
                q[2],
                root(&mut up, n),
                u8::from(seen(n)),
                u8::from(seen_back(n))
            );
        }
        let _ = std::fs::write(&path, t);
    }
    println!(
        "  {d}: {} pieces, {} of {} nodes reached from the mark ({:.1}, {:.1}, {:.1})",
        pieces.len(),
        reached.len(),
        own.len(),
        mark[0],
        mark[1],
        mark[2]
    );
    let mut list_p: Vec<(&u32, &Vec<u32>)> = pieces.iter().collect();
    list_p.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    for (r, nodes) in list_p {
        let ps: Vec<[f32; 3]> = nodes.iter().map(|&n| g.position(n)).collect();
        let lo = ps.iter().fold([f32::MAX; 3], |m, p| {
            [m[0].min(p[0]), m[1].min(p[1]), m[2].min(p[2])]
        });
        let hi = ps.iter().fold([f32::MIN; 3], |m, p| {
            [m[0].max(p[0]), m[1].max(p[1]), m[2].max(p[2])]
        });
        let in_ = nodes.iter().filter(|&&n| seen(n)).count();
        let back_n = nodes.iter().filter(|&&n| seen_back(n)).count();
        // Edges leaving the range (to the land, or other blocks).
        let out_edges = nodes
            .iter()
            .flat_map(|&n| g.edges(n).map(move |m| (n, m)))
            .filter(|&(_, m)| !inside[m as usize])
            .count();
        let mut gap = String::new();
        if in_ == 0 && !reached.is_empty() {
            let best = nodes
                .iter()
                .flat_map(|&n| reached.iter().map(move |&m| (n, m)))
                .min_by(|x, y| {
                    let k = |(n, m): (u32, u32)| {
                        let (p, q) = (g.position(n), g.position(m));
                        (p[0] - q[0]).hypot(p[1] - q[1]) + 0.5 * (p[2] - q[2]).abs()
                    };
                    k(*x).total_cmp(&k(*y))
                });
            if let Some((n, m)) = best {
                let (p, q) = (g.position(n), g.position(m));
                gap = format!(
                    "; nearest reached {:.1},{:.1},{:.1} from {:.1},{:.1},{:.1} ({:.1} m across, {:+.1} m)",
                    q[0],
                    q[1],
                    q[2],
                    p[0],
                    p[1],
                    p[2],
                    (p[0] - q[0]).hypot(p[1] - q[1]),
                    q[2] - p[2]
                );
            }
        }
        println!(
            "    piece {r}: {} nodes, x {:.0}..{:.0} y {:.0}..{:.0} h {:.1}..{:.1}, reached {in_}, back {back_n}, edges out {out_edges}{gap}",
            nodes.len(),
            lo[0],
            hi[0],
            lo[1],
            hi[1],
            lo[2],
            hi[2]
        );
        // A piece reached in part: its one-way edges from the part not
        // reached into the reached (the drops that cut it), by 8 m cell.
        if in_ > 0 && in_ < nodes.len() {
            // By cell: how many edges, one edge's two ends.
            type Cut = (usize, [f32; 3], [f32; 3]);
            let mut cut: std::collections::BTreeMap<(i32, i32, i32), Cut> = Default::default();
            for &n in nodes {
                if seen(n) {
                    continue;
                }
                for m in g.edges(n) {
                    if seen(m) {
                        let (p, q) = (g.position(n), g.position(m));
                        let k = (
                            (p[0] / 8.0) as i32,
                            (p[1] / 8.0) as i32,
                            (p[2] / 8.0) as i32,
                        );
                        let e = cut.entry(k).or_insert((0, p, q));
                        e.0 += 1;
                    }
                }
            }
            let mut cut: Vec<_> = cut.into_values().collect();
            cut.sort_by_key(|c| std::cmp::Reverse(c.0));
            for (k, p, q) in cut.iter().take(12) {
                println!(
                    "      cut: {k} edges from {:.1},{:.1},{:.1} down to {:.1},{:.1},{:.1}",
                    p[0], p[1], p[2], q[0], q[1], q[2]
                );
            }
            // And where the part reached comes nearest the rest at about
            // its height (a door, a seam or a step the graph lacks).
            let mut near: Vec<(f32, [f32; 3], [f32; 3])> = Vec::new();
            for &n in nodes.iter().filter(|&&n| !seen(n)) {
                let p = g.position(n);
                let best = nodes
                    .iter()
                    .filter(|&&m| seen(m))
                    .map(|&m| g.position(m))
                    .filter(|q| (q[2] - p[2]).abs() <= 1.5)
                    .map(|q| ((q[0] - p[0]).hypot(q[1] - p[1]), q))
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((d, q)) = best {
                    near.push((d, p, q));
                }
            }
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut shown: Vec<[f32; 3]> = Vec::new();
            for (d, p, q) in near {
                if shown
                    .iter()
                    .any(|s| (s[0] - q[0]).hypot(s[1] - q[1]) < 10.0)
                {
                    continue;
                }
                shown.push(q);
                println!(
                    "      near: {d:.1} m from reached {:.1},{:.1},{:.1} to {:.1},{:.1},{:.1}",
                    q[0], q[1], q[2], p[0], p[1], p[2]
                );
                if shown.len() == 8 {
                    break;
                }
            }
        }
    }
    // `INSIDE_BOX=x0,y0,x1,y1`: every node of the range in that box,
    // with its piece and edges (for looking into a gap).
    if let Some(bx) = std::env::var("INSIDE_BOX").ok().and_then(|v| {
        let f: Vec<f32> = v.split(',').filter_map(|x| x.parse().ok()).collect();
        (f.len() == 4).then(|| [f[0], f[1], f[2], f[3]])
    }) {
        let mut ns: Vec<u32> = (own.iter().copied())
            .filter(|&n| {
                let p = g.position(n);
                p[0] >= bx[0] && p[0] <= bx[2] && p[1] >= bx[1] && p[1] <= bx[3]
            })
            .collect();
        ns.sort_by(|&x, &y| g.position(x)[2].total_cmp(&g.position(y)[2]));
        for n in ns {
            let p = g.position(n);
            let into: Vec<u32> = (own.iter().copied())
                .filter(|&m| g.edges(m).contains(&n))
                .collect();
            println!(
                "      node {n} {:.1},{:.1},{:.1} piece {}{} -> {:?} <- {:?}",
                p[0],
                p[1],
                p[2],
                root(&mut up, n),
                if seen(n) { " reached" } else { "" },
                g.edges(n),
                into
            );
        }
    }
    for (kind, what, at) in list {
        let best = own.iter().copied().min_by(|&x, &y| {
            let k = |n: u32| {
                let p = g.position(n);
                (p[0] - at[0]).hypot(p[1] - at[1]) + 3.0 * (p[2] - at[2]).abs()
            };
            k(x).total_cmp(&k(y))
        });
        if let Some(n) = best {
            let p = g.position(n);
            println!(
                "    {kind:5} {what} ({:.0},{:.0},{:.0}): node {n} piece {} at {:.1},{:.1},{:.1}{}",
                at[0],
                at[1],
                at[2],
                root(&mut up, n),
                p[0],
                p[1],
                p[2],
                if seen(n) { " reached" } else { "" }
            );
        }
    }
}

/// `check-area`: see the file's comment.
fn check_area(args: &[String]) -> Result<(), String> {
    use codex_core::coords::MapName;
    let dir = std::path::Path::new(&args[0]);
    let map = MapName::parse(&args[1]).ok_or("unknown map")?;
    let nums =
        |t: &str| -> Vec<f32> { t.split(',').filter_map(|x| x.trim().parse().ok()).collect() };
    let (from, at) = (nums(&args[2]), nums(&args[3]));
    let r: f32 = args[4]
        .parse()
        .map_err(|_| format!("{}: not a radius", args[4]))?;
    if from.len() != 3 || at.len() < 2 {
        return Err("from is x,y,h and the centre x,y".into());
    }
    let mut graphs = codex_core::navigate::Graphs::default();
    graphs.set_dir(Some(dir.to_path_buf()));
    let world = graphs.world(&|_| {}).ok_or("no graphs")?;
    let from = [from[0], from[1], from[2]];
    let gi = [MapName::Overworld, MapName::Underground, MapName::Dlc]
        .iter()
        .position(|m| *m == map)
        .unwrap_or(0);
    let there = world.reach(map, from, false).ok_or("no start node")?;
    let back = world.reach(map, from, true).ok_or("no start node")?;
    let g = graphs.get(map, &|_| {}).ok_or("no graph")?;
    // Pieces: nodes joined by edges either way (union-find over the map).
    let mut up: Vec<u32> = (0..g.node_count() as u32).collect();
    fn root(up: &mut [u32], mut x: u32) -> u32 {
        while up[x as usize] != x {
            up[x as usize] = up[up[x as usize] as usize];
            x = up[x as usize];
        }
        x
    }
    // And by the edges walked both ways only (`both`): ground a one-way
    // drop leaves is a piece of its own.
    let mut both: Vec<u32> = (0..g.node_count() as u32).collect();
    for n in 0..g.node_count() as u32 {
        for m in g.edges(n) {
            let (a, b) = (root(&mut up, n), root(&mut up, m));
            if a != b {
                up[a as usize] = b;
            }
            if g.edges(m).contains(&n) {
                let (a, b) = (root(&mut both, n), root(&mut both, m));
                if a != b {
                    both[a as usize] = b;
                }
            }
        }
    }
    let mut t = String::from("node,x,y,h,reached,back,piece,both\n");
    let mut n_in = 0;
    for n in 0..g.node_count() as u32 {
        let q = g.position(n);
        if (q[0] - at[0]).hypot(q[1] - at[1]) <= r {
            n_in += 1;
            t += &format!(
                "{n},{:.1},{:.1},{:.1},{},{},{},{}\n",
                q[0],
                q[1],
                q[2],
                u8::from(there[gi][n as usize]),
                u8::from(back[gi][n as usize]),
                root(&mut up, n),
                root(&mut both, n)
            );
        }
    }
    std::fs::write(&args[5], t).map_err(|e| format!("{}: {e}", args[5]))?;
    println!("{n_in} nodes within {r} m written to {}", args[5]);
    Ok(())
}

/// `check-near`: see the file's comment.
fn check_near(args: &[String]) -> Result<(), String> {
    use codex_core::coords::MapName;
    use codex_core::paths::Graph;
    let dir = std::path::Path::new(&args[0]);
    let map = MapName::parse(&args[1]).ok_or("unknown map")?;
    let at: Vec<f32> = args[2]
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect();
    if at.len() != 3 {
        return Err(format!("{}: not x,y,h", args[2]));
    }
    let r: f32 = args.get(3).and_then(|v| v.parse().ok()).unwrap_or(8.0);
    let dh: f32 = args.get(4).and_then(|v| v.parse().ok()).unwrap_or(6.0);
    let p = codex_map::pathgraph::graph_path(dir, map);
    let g = Graph::from_bytes(&std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?)?;
    let near = |n: u32| {
        let q = g.position(n);
        (q[0] - at[0]).hypot(q[1] - at[1]) <= r && (q[2] - at[2]).abs() <= dh
    };
    let mut into: std::collections::BTreeMap<u32, Vec<u32>> = Default::default();
    for n in 0..g.node_count() as u32 {
        for m in g.edges(n) {
            if near(m) {
                into.entry(m).or_default().push(n);
            }
        }
    }
    let show = |n: u32| {
        let q = g.position(n);
        format!("{n}@{:.1},{:.1},{:.1}", q[0], q[1], q[2])
    };
    let mut ns: Vec<u32> = (0..g.node_count() as u32).filter(|&n| near(n)).collect();
    ns.sort_by(|&a, &b| g.position(a)[2].total_cmp(&g.position(b)[2]));
    for n in ns {
        let out: Vec<String> = g.edges(n).map(show).collect();
        let inn: Vec<String> = into
            .get(&n)
            .into_iter()
            .flatten()
            .map(|&m| show(m))
            .collect();
        println!("{} -> [{}] <- [{}]", show(n), out.join(" "), inn.join(" "));
    }
    Ok(())
}

/// `check-path`: see the file's comment.
fn check_path(args: &[String]) -> Result<(), String> {
    use codex_core::coords::MapName;
    use codex_core::navigate::{Follower, Here, Target, inside_dungeons};
    use codex_core::paths::Graph;
    let dir = std::path::Path::new(&args[0]);
    let map = MapName::parse(&args[1]).ok_or("unknown map")?;
    let point = |t: &str| -> Result<[f32; 3], String> {
        let v: Vec<f32> = t.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        (v.len() == 3)
            .then(|| [v[0], v[1], v[2]])
            .ok_or(format!("{t}: not x,y,h"))
    };
    let (from, to) = (point(&args[2])?, point(&args[3])?);
    let p = codex_map::pathgraph::graph_path(dir, map);
    let mut g =
        Graph::from_bytes(&std::fs::read(&p).map_err(|e| format!("{}: {e}", p.display()))?)?;
    g.set_dungeons(inside_dungeons(Some(dir), map));
    bind_actions(&mut g, dir);
    let state = census_state();
    let raw = if state.is_some() { g } else { g.open_walk() };
    let filtered = state.as_ref().and_then(|s| raw.with_state(s));
    let g = filtered.as_ref().unwrap_or(&raw);
    println!("world state: {}", census_state_name());
    let target = Target {
        route: "check".into(),
        waypoint: 1,
        name: "check".into(),
        map,
        x: to[0],
        y: to[1],
        h: Some(to[2]),
        dungeon: args.get(4).cloned(),
    };
    // `CHECK_RAW=1`: the graph's own search, as the walk test runs it.
    if std::env::var("CHECK_RAW").is_ok() {
        match g.find(from, true, [to[0], to[1]], Some(to[2])) {
            Ok(f) => println!(
                "raw: found, {:.0} m, ends at {:?}",
                f.length_m,
                f.points.last()
            ),
            Err(e) => println!("raw: {}", e.as_str()),
        }
        return Ok(());
    }
    let here = Here {
        map,
        at: from,
        have_height: true,
    };
    // The connections (lifts, warps, the ways of regions.rs) as the game
    // joins them (stage 50c: without them a path up a lift was missed).
    let mut graphs = codex_core::navigate::Graphs::default();
    graphs.set_dir(Some(dir.to_path_buf()));
    if let Some(s) = census_state() {
        graphs.set_state(s);
    }
    let world = graphs.world(&|_| {});
    let mut info = Follower::default()
        .find(here, target, Some(g), world.as_deref(), 1)
        .clone();
    if let Some(s) = census_state() {
        codex_core::navigate::explain_closed(&mut info, &raw, &here, &s);
        if let Some(all) = graphs.world_all(&|_| {}) {
            codex_core::navigate::explain_closed_link(&mut info, &all, graphs.links(), &here, &s);
        }
    }
    if let Some(b) = info.blocked.as_ref() {
        println!(
            "closed: gate {} ({}) at {:.0},{:.0},{:.0}: {}",
            b.id,
            b.kind.as_str(),
            b.at[0],
            b.at[1],
            b.at[2],
            b.says
        );
    }
    if let Some(b) = info.shorter_closed.as_ref() {
        println!(
            "a shorter way closed: gate {} ({}): {}",
            b.id,
            b.kind.as_str(),
            b.says
        );
    }
    // A path through connections ends on its last part.
    let last = info.parts.last().map_or(&info.points, |p| &p.points);
    let end = last.last().copied().unwrap_or_default();
    let via: Vec<String> = info
        .via
        .iter()
        .map(|v| format!("{} {}", v.kind, v.dir))
        .collect();
    println!(
        "found {}, reason {:?}, {:.0} m on foot ({:.0} m straight), {} points{}, ends at {:.1},{:.1},{:.1}; ends off {:?}; entrance {:?}",
        info.found,
        info.reason,
        info.length_m,
        info.straight_m,
        info.points.len(),
        if via.is_empty() {
            String::new()
        } else {
            format!(" in {} parts via {}", info.parts.len(), via.join(", "))
        },
        end[0],
        end[1],
        end[2],
        info.ends_off_m,
        info.entrance
    );
    // `CHECK_POINTS=1`: every point of the path.
    if std::env::var("CHECK_POINTS").is_ok() {
        for p in &info.points {
            println!("  {:.1},{:.1},{:.1}", p[0], p[1], p[2]);
        }
    }
    Ok(())
}

/// `check-order`: see the file's comment.
fn check_order(args: &[String]) -> Result<(), String> {
    use codex_core::coords::MapName;
    use codex_core::navigate::{Here, inside_dungeons};
    use codex_core::order::{SOLVE_BUDGET, Stop, WarpGrace, Warps, order_with};
    use codex_core::paths::Graph;
    use serde_json::Value;
    use std::collections::HashMap;
    use std::sync::Arc;
    let dir = std::path::Path::new(&args[0]);
    let read = |p: &str| -> Result<Value, String> {
        serde_json::from_slice(&std::fs::read(p).map_err(|e| format!("{p}: {e}"))?)
            .map_err(|e| format!("{p}: {e}"))
    };
    let places = read(&args[1])?;
    let items = read(&args[2])?;
    let what = args[3].as_str();
    let f = |v: &Value| v.as_f64().map(|x| x as f32);
    let map_of = |v: &Value| {
        v.as_str()
            .and_then(MapName::parse)
            .unwrap_or(MapName::Overworld)
    };
    let mut stops: Vec<(String, Stop)> = Vec::new();
    let mut from: Option<[f32; 3]> = None;
    let small = what.len() == 6 && what.starts_with('m') && what.as_bytes()[3] == b'_';
    let empty = Vec::new();
    let list = |v: &Value, k: &str| {
        v.get(k)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    if let Some(names) = what.strip_prefix("points:") {
        // Named places anywhere on the maps (stage 60's cross-region set).
        for name in names.split('|') {
            let p = list(&places, "places")
                .into_iter()
                .find(|p| p["name"] == name && p.get("dungeon").is_none() && p.get("x").is_some())
                .ok_or(format!("no place {name}"))?;
            stops.push((
                format!("{} {name}", p["kind"].as_str().unwrap_or("?")),
                Stop {
                    map: map_of(&p["map"]),
                    x: f(&p["x"]).unwrap_or(0.0),
                    y: f(&p["y"]).unwrap_or(0.0),
                    h: f(&p["h"]),
                    dungeon: None,
                },
            ));
        }
    } else if small {
        let d = list(&items, "dungeons")
            .into_iter()
            .find(|d| d["id"] == what)
            .ok_or(format!("no dungeon {what} in the item list"))?;
        let map = map_of(&d["map"]);
        from = Some([
            f(&d["x"]).unwrap_or(0.0),
            f(&d["y"]).unwrap_or(0.0),
            f(&d["h"]).unwrap_or(0.0),
        ]);
        for e in list(&items, "entries") {
            for p in e.get("places").and_then(Value::as_array).unwrap_or(&empty) {
                if p["dungeon"] != what {
                    continue;
                }
                if let Some(inner) = p.get("inner").and_then(Value::as_array) {
                    let name = e["items"][0]["name"].as_str().unwrap_or("?").to_string();
                    stops.push((
                        format!("item {name}"),
                        Stop {
                            map,
                            x: f(&inner[0]).unwrap_or(0.0),
                            y: f(&inner[1]).unwrap_or(0.0),
                            h: f(&inner[2]),
                            dungeon: Some(what.to_string()),
                        },
                    ));
                }
            }
        }
        for p in list(&places, "places") {
            let kind = p["kind"].as_str().unwrap_or("");
            if p["dungeon"] != what || !(kind == "grace" || kind == "boss") {
                continue;
            }
            if let Some(inner) = p.get("inner").and_then(Value::as_array) {
                stops.push((
                    format!("{kind} {}", p["name"].as_str().unwrap_or("?")),
                    Stop {
                        map,
                        x: f(&inner[0]).unwrap_or(0.0),
                        y: f(&inner[1]).unwrap_or(0.0),
                        h: f(&inner[2]),
                        dungeon: Some(what.to_string()),
                    },
                ));
            }
        }
    } else {
        let blocks: Vec<String> = list(&items, "areas")
            .into_iter()
            .filter(|a| a["name"] == what)
            .filter_map(|a| a["id"].as_str().map(String::from))
            .collect();
        if blocks.is_empty() {
            return Err(format!("no area {what} in the item list"));
        }
        for e in list(&items, "entries") {
            let p = e.get("places").and_then(Value::as_array).and_then(|ps| {
                ps.iter().find(|q| {
                    q.get("dungeon").is_none()
                        && q.get("x").is_some()
                        && q["block"]
                            .as_str()
                            .is_some_and(|b| blocks.iter().any(|x| x == b))
                })
            });
            if let Some(p) = p {
                let name = e["items"][0]["name"].as_str().unwrap_or("?").to_string();
                stops.push((
                    format!("item {name}"),
                    Stop {
                        map: map_of(&p["map"]),
                        x: f(&p["x"]).unwrap_or(0.0),
                        y: f(&p["y"]).unwrap_or(0.0),
                        h: f(&p["h"]),
                        dungeon: None,
                    },
                ));
            }
        }
        for p in list(&places, "places") {
            let kind = p["kind"].as_str().unwrap_or("");
            if kind == "legacy" && p["name"] == what && from.is_none() {
                from = Some([
                    f(&p["x"]).unwrap_or(0.0),
                    f(&p["y"]).unwrap_or(0.0),
                    f(&p["h"]).unwrap_or(0.0),
                ]);
            }
            if p["region"] != what
                || !(kind == "grace" || kind == "boss")
                || p.get("dungeon").is_some()
            {
                continue;
            }
            stops.push((
                format!("{kind} {}", p["name"].as_str().unwrap_or("?")),
                Stop {
                    map: map_of(&p["map"]),
                    x: f(&p["x"]).unwrap_or(0.0),
                    y: f(&p["y"]).unwrap_or(0.0),
                    h: f(&p["h"]),
                    dungeon: None,
                },
            ));
        }
    }
    if let Some(t) = args.get(4) {
        let v: Vec<f32> = t.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if v.len() != 3 {
            return Err(format!("{t}: not x,y,h"));
        }
        from = Some([v[0], v[1], v[2]]);
    }
    if stops.is_empty() {
        return Err(format!("nothing to order in {what}"));
    }
    let map = stops[0].1.map;
    let mut graphs: HashMap<MapName, Option<Arc<Graph>>> = HashMap::new();
    let mut graph = |m: MapName| -> Option<Arc<Graph>> {
        graphs
            .entry(m)
            .or_insert_with(|| {
                let p = codex_map::pathgraph::graph_path(dir, m);
                let mut g = Graph::from_bytes(&std::fs::read(p).ok()?).ok()?;
                g.set_dungeons(inside_dungeons(Some(dir), m));
                bind_actions(&mut g, dir);
                Some(Arc::new(stated(g)))
            })
            .clone()
    };
    let here = from.map(|at| Here {
        map,
        at,
        have_height: true,
    });
    let only: Vec<Stop> = stops.iter().map(|s| s.1.clone()).collect();
    // Stage 62: ORDER_WORLD=1 joins every map at its connections, as the
    // server does (walks across the maps, from graces of other maps too).
    let world = std::env::var_os("ORDER_WORLD").map(|_| {
        let all: Vec<Arc<Graph>> = MapName::ALL.into_iter().filter_map(&mut graph).collect();
        let links: Vec<codex_core::paths::Link> =
            std::fs::read_to_string(dir.join(codex_core::navigate::LINKS_FILE))
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default();
        codex_core::paths::World::new(all, &stated_links(links))
    });
    // Stage 60: ORDER_LIT names the regions whose graces are lit; the
    // route's own graces outside them are lit once reached.
    let mut warps = Warps::default();
    if let Ok(lit) = std::env::var("ORDER_LIT") {
        let regions: Vec<&str> = lit.split('|').collect();
        for p in list(&places, "places") {
            // Stage 62: a grace inside a dungeon stands at its spot in
            // there (`inner`).
            let dungeon = p["dungeon"].as_str();
            let spot = if dungeon.is_some() { &p["inner"] } else { &p };
            let (sx, sy, sh) = if dungeon.is_some() {
                (f(&spot[0]), f(&spot[1]), f(&spot[2]))
            } else {
                (f(&p["x"]), f(&p["y"]), f(&p["h"]))
            };
            let id = p["id"]
                .as_str()
                .and_then(|i| i.strip_prefix('g')?.parse::<u32>().ok());
            let (Some(id), Some(x), Some(y)) = (id, sx, sy) else {
                continue;
            };
            if p["kind"] != "grace" {
                continue;
            }
            let lit_now = p["region"].as_str().is_some_and(|r| regions.contains(&r));
            let at = only.iter().position(|s| {
                s.dungeon.as_deref() == dungeon && (s.x - x).abs() < 0.5 && (s.y - y).abs() < 0.5
            });
            if lit_now || at.is_some() {
                warps.graces.push(WarpGrace {
                    id,
                    map: map_of(&p["map"]),
                    x,
                    y,
                    h: sh,
                    lit_at: if lit_now { None } else { at },
                });
            }
        }
        println!(
            "  lit graces: {} now, {} on the route",
            warps.graces.iter().filter(|g| g.lit_at.is_none()).count(),
            warps.graces.iter().filter(|g| g.lit_at.is_some()).count()
        );
    }
    let o = order_with(
        &mut graph,
        world.as_ref(),
        here,
        "point",
        &only,
        0,
        SOLVE_BUDGET,
        &warps,
    );
    println!(
        "{what}: {} points ({} items, {} graces, {} bosses), from {:?}",
        only.len(),
        stops.iter().filter(|s| s.0.starts_with("item")).count(),
        stops.iter().filter(|s| s.0.starts_with("grace")).count(),
        stops.iter().filter(|s| s.0.starts_with("boss")).count(),
        from
    );
    println!(
        "  table {:.0} ms ({} searches), solve {:.0} ms",
        o.table_ms, o.searches, o.solve_ms
    );
    println!(
        "  list order {:.0} m ({} legs unknown), straight-line order {:.0} m, best order {:.0} m ({} legs unknown)",
        o.given_length_m, o.given_unknown_legs, o.straight_length_m, o.length_m, o.unknown_legs
    );
    let mut how: std::collections::BTreeMap<String, usize> = Default::default();
    for s in &o.steps {
        *how.entry(format!("{:?}", s.how)).or_default() += 1;
    }
    let warped = o.steps.iter().filter(|s| s.warp.is_some()).count();
    if warped > 0 {
        println!("  legs by travel: {warped}");
    }
    println!("  legs: {how:?}; unreachable {}", o.unreachable.len());
    if std::env::var_os("ORDER_LIST").is_some() {
        for s in &o.steps {
            let via = s.warp.as_ref().map_or(String::new(), |v| {
                format!(" (travel to grace {}, {:.0} m on foot)", v.grace, v.foot_m)
            });
            println!(
                "    {:>6} {:?} {}{via}",
                s.m.map_or("-".to_string(), |m| format!("{m:.0}")),
                s.how,
                stops[s.index].0
            );
        }
    }
    // Stage 62: ORDER_DUMP=<file> writes every pair of the table (from,
    // to, metres, how), the best order and the insert of the last point
    // among the others, to compare two builds; ORDER_VERIFY=1 searches
    // the world again for every pair the table has no walk for.
    if let Some(path) = std::env::var_os("ORDER_DUMP") {
        use std::fmt::Write as _;
        let t = codex_core::order::table_with(&mut graph, world.as_ref(), here, &only, &warps);
        let mut out = String::new();
        for a in 0..t.n {
            for b in usize::from(t.has_start)..t.n {
                if a != b {
                    let _ = writeln!(out, "pair {a} {b} {:?} {:?}", t.get(a, b), t.how(a, b));
                }
            }
        }
        let mut answer = serde_json::to_value(&o).map_err(|e| e.to_string())?;
        if let Some(m) = answer.as_object_mut() {
            m.retain(|k, _| !k.ends_with("_ms") && k != "searches");
        }
        let _ = writeln!(out, "order {answer}");
        if let Some((last, rest)) = only.split_last() {
            let i = codex_core::order::insert_with(
                &mut graph,
                world.as_ref(),
                None,
                here,
                rest,
                0,
                last,
                &warps,
            );
            let _ = writeln!(
                out,
                "insert {}",
                serde_json::to_string(&i).map_err(|e| e.to_string())?
            );
        }
        if let (Some(w), Some(_)) = (world.as_ref(), std::env::var_os("ORDER_VERIFY")) {
            let (mut checked, mut found) = (0, 0);
            let sources: Vec<(MapName, [f32; 3], bool)> = here
                .iter()
                .map(|h| (h.map, h.at, h.have_height))
                .chain(
                    only.iter()
                        .map(|s| (s.map, [s.x, s.y, s.h.unwrap_or(0.0)], s.h.is_some())),
                )
                .collect();
            let k = usize::from(t.has_start);
            for (a, &(map, p, have_h)) in sources.iter().enumerate() {
                if t.row_reason[a].is_some() {
                    continue;
                }
                for b in k..t.n {
                    if a == b
                        || t.get(a, b).is_some()
                        || t.how(a, b) != codex_core::order::How::None
                    {
                        continue;
                    }
                    let s = &only[b - k];
                    checked += 1;
                    if let Ok(r) = w.find(map, p, have_h, s.map, [s.x, s.y], s.h)
                        && !r.parts.iter().any(|l| l.ends_short)
                        && r.parts
                            .last()
                            .and_then(|l| l.points.last())
                            .is_some_and(|e| {
                                s.h.is_none_or(|h| {
                                    (e[2] - h).abs() <= codex_core::navigate::OFF_FLOOR_M
                                })
                            })
                    {
                        found += 1;
                        let _ = writeln!(out, "verify-found {a} {b} {}", r.length_m);
                    }
                }
            }
            let _ = writeln!(
                out,
                "verify {checked} pairs without a walk searched again, {found} found"
            );
            println!("  verify: {checked} pairs without a walk searched again, {found} found");
        }
        std::fs::write(&path, out).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn reach_report(
    world: &codex_core::paths::World,
    places: &str,
    name: &str,
    map: codex_core::coords::MapName,
    from: [f32; 3],
) -> Result<(), String> {
    use codex_core::coords::MapName;
    let text = std::fs::read_to_string(places).map_err(|e| format!("{places}: {e}"))?;
    let file: codex_items::places::PlacesFile =
        serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let t = std::time::Instant::now();
    let (Some(there), Some(back)) = (world.reach(map, from, false), world.reach(map, from, true))
    else {
        return Err(format!("no ground at {name}"));
    };
    println!(
        "Sites of Grace from {name} and back (walked in {:.0} ms):",
        t.elapsed().as_secs_f32() * 1000.0
    );
    let mut count: std::collections::BTreeMap<(&str, &str), usize> = Default::default();
    let mut lines = Vec::new();
    for p in &file.places {
        let (codex_items::places::Kind::Grace, Some(h)) = (p.kind, p.h) else {
            continue;
        };
        if (p.map == MapName::Dlc) != (map == MapName::Dlc) {
            continue;
        }
        let state = match world.node_at(p.map, [p.x, p.y, h], 40.0) {
            None => "no ground",
            Some((g, n)) => match (there[g][n as usize], back[g][n as usize]) {
                (true, true) => "both ways",
                (true, false) => "there only",
                (false, true) => "back only",
                (false, false) => "neither",
            },
        };
        *count.entry((p.map.as_str(), state)).or_default() += 1;
        if state != "both ways" {
            lines.push(format!(
                "  {:11} {:10} {} ({:.0}, {:.0}, {:.0})",
                p.map.as_str(),
                state,
                p.name.as_deref().unwrap_or("?"),
                p.x,
                p.y,
                h
            ));
        }
    }
    for ((map, state), n) in &count {
        println!("  {map}: {state} {n}");
    }
    lines.sort();
    for l in lines {
        println!("{l}");
    }
    Ok(())
}

/// The `ObjActParam` rows from the file `CODEX_OBJACT` names.
#[cfg(windows)]
fn objact_rows() -> codex_items::gates::ObjActRows {
    let Ok(f) = std::env::var("CODEX_OBJACT") else {
        return Default::default();
    };
    let v: serde_json::Value = std::fs::read_to_string(&f)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let Some(o) = v.as_object() else {
        return Default::default();
    };
    o.iter()
        .filter_map(|(k, r)| {
            let n = |f: &str| r.get(f).and_then(|x| x.as_i64()).unwrap_or(0);
            Some((
                k.parse().ok()?,
                codex_items::gates::ObjActRow {
                    failed_msg: n("failed_msg") as i32,
                    dummy: n("dummy") as u16,
                    item_type: n("item_type") as u8,
                    item: n("item") as u32,
                },
            ))
        })
        .collect()
}

#[cfg(not(windows))]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|s| s == "preview-pull") {
        if let Err(e) = pull::run(&args[2..]) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if args.get(1).is_some_and(|s| s == "preview-walks") {
        if let Err(e) = preview::walks(&args[2..]) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("check-actions") && args.len() == 4 {
        if let Err(e) = actions::report(&args[2], &args[3]) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("check-links") && args.len() >= 3 {
        if let Err(e) = check_links(&args[2], args.get(3).map(String::as_str)) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("check-inside") && args.len() >= 5 {
        if let Err(e) = check_inside(
            &args[2],
            &args[3],
            &args[4],
            args.get(5).map(String::as_str),
        ) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("check-path") && args.len() >= 6 {
        if let Err(e) = check_path(&args[2..]) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("check-near") && args.len() >= 5 {
        if let Err(e) = check_near(&args[2..]) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("check-area") && args.len() >= 8 {
        if let Err(e) = check_area(&args[2..]) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if args.get(1).map(String::as_str) == Some("check-order") && args.len() >= 6 {
        if let Err(e) = check_order(&args[2..]) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    eprintln!(
        "codex-paths-build needs the game's Oodle library: build it for Windows and run it under Wine"
    );
    std::process::exit(2);
}

#[cfg(test)]
mod census_tests {
    use super::*;
    use codex_core::{
        coords::MapName,
        paths::{GraphBuilder, World},
    };
    use std::sync::Arc;

    #[test]
    fn observed_diagnostics_count_keys_and_keep_historical_modes() {
        use codex_core::ways::WorldState;
        assert_eq!(parse_census_state("open"), None);
        assert_eq!(parse_census_state("fresh"), Some(WorldState::fresh()));
        let fields = "flags:5,9;items:40,40,2";
        let expected = WorldState::read([5, 9], [40, 2]);
        assert_eq!(parse_census_state(fields).as_ref(), Some(&expected));
        assert_eq!(parse_census_state("observed"), Some(WorldState::observed()));
        let live = parse_census_state(&format!("observed;{fields}")).unwrap();
        assert_eq!(
            parse_census_state("observed;mounted:1").unwrap().mounted,
            Some(true)
        );
        assert_eq!(live.flags, expected.flags);
        assert_eq!(live.items, expected.items);
        assert_eq!(live.inventory.unwrap(), [(40, 2), (2, 1)].into());
    }

    #[test]
    fn a_calculated_point_belongs_to_the_ground_it_stands_on() {
        let mut b = GraphBuilder::default();
        // The build's: two of a castle, one of the land, one of a cave below.
        for p in [[0., 0., 50.], [4., 0., 50.], [40., 0., 50.], [2., 0., 20.]] {
            b.add_node(p);
        }
        // The calculated: in the castle, on the land, in the cave, far off.
        for p in [
            [2., 1., 50.5],
            [41., 1., 50.],
            [3., 1., 20.],
            [90., 0., 50.],
        ] {
            b.add_node(p);
        }
        b.add_edge(4, 5);
        let g = b.finish(MapName::Overworld);
        let castle = [[0, 2]];
        let on = standing_on(&g, Some(4), &castle);
        assert_eq!(on, [true, true, false, false, true, false, false, false]);
        let cave = standing_on(&g, Some(4), &[[3, 4]]);
        assert_eq!(cave, [false, false, false, true, false, false, true, false]);
        // A build without the count: its own numbers only.
        assert!(!standing_on(&g, None, &castle)[4]);
        assert_eq!(block_points(&g, Some(4), castle[0]), [0, 1, 4]);
    }

    #[test]
    fn strict_tries_the_next_entrance_after_a_partial_success() {
        let map = MapName::Overworld;
        let mut builder = GraphBuilder::default();
        for x in [0., 10., 19.5, 30.] {
            builder.add_node([x, 0., 0.]);
        }
        builder.add_two_way(0, 1);
        builder.add_two_way(2, 3);
        let g = Arc::new(builder.finish(map));
        let world = World::new(vec![g.clone()], &[]);
        let places = [("item".into(), "test".into(), map, [19., 0., 0.])];
        let entrances = [(map, [0.; 3], "west"), (map, [30., 0., 0.], "east")];
        for n in [1, 2] {
            let mut tally = Tally::default();
            let report = walk_group(
                &mut |_| Some(g.clone()),
                &world,
                &places,
                &entrances[..n],
                &mut tally,
                None,
            );
            assert_eq!((tally.total, tally.reached), (1, 1));
            assert!(report.missed.is_empty());
            assert_eq!(report.strict_missed.len(), 2 - n);
            if n == 1 {
                assert_eq!(miss_class(&report.strict_missed[0]), "partial");
            }
        }
    }

    #[test]
    fn boss_exception_never_converts_a_partial_walk_to_a_strict_success() {
        let off = || Walk::OffGround("off the ground".into());
        assert!(strict_failure(&boss_only("boss", off()), true).is_some());
        assert!(strict_failure(&boss_only("boss", off()), false).is_none());
        assert!(strict_failure(&boss_only("item", off()), false).is_some());
    }
}
