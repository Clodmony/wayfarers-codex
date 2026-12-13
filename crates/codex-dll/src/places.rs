//! The places of the maps in the game: copies their rows out of the
//! game's params, builds the list and cuts the game's map symbols after
//! the item list (in the map thread), and gives their flags to the flag
//! reader, so a grace lit or a boss defeated shows on the page at once.
//!
//! Nothing here can stop the game: the build runs under `catch_unwind`
//! in the map thread, behind the version gate like the item list (no item
//! list, no places), and a failure only leaves the page without places
//! or with plain shapes instead of the game's symbols.

use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use codex_core::server::{Hub, ItemsState, PlacesData};
use codex_items::places::{GraceParam, PlaceParams, PointParam, Shown};
use codex_items::{GameParams, ItemsFile, symbols};
use eldenring::cs::{
    BonfireWarpParam, BonfireWarpSubCategoryParam, SoloParamRepository, WorldMapPointParam,
};
use eldenring::param::{BONFIRE_WARP_PARAM_ST, WORLD_MAP_POINT_PARAM_ST};
use fromsoftware_shared::FromStatic;

use crate::game::log;

/// The places' rows, copied by the frame task.
pub static PARAMS: OnceLock<PlaceParams> = OnceLock::new();
/// Every place's flags, once the list is built.
pub static FLAGS: OnceLock<Arc<Vec<u32>>> = OnceLock::new();

pub fn grace_row(id: u32, r: &BONFIRE_WARP_PARAM_ST) -> GraceParam {
    GraceParam {
        id,
        flag: r.eventflag_id(),
        icon: r.icon_id(),
        shown: Shown {
            overworld: r.disp_mask00(),
            underground: r.disp_mask01(),
            dlc: r.disp_mask02(),
        },
        block: (r.area_no(), r.grid_x_no(), r.grid_z_no()),
        pos: [r.pos_x(), r.pos_y(), r.pos_z()],
        text_id: r.text_id1(),
        region: u32::try_from(r.bonfire_sub_category_id()).unwrap_or(0),
    }
}

pub fn point_row(id: u32, r: &WORLD_MAP_POINT_PARAM_ST) -> PointParam {
    PointParam {
        id,
        flag: r.event_flag_id(),
        icon: r.icon_id(),
        shown: Shown {
            overworld: r.disp_mask00(),
            underground: r.disp_mask01(),
            dlc: r.disp_mask02(),
        },
        block: (r.area_no(), r.grid_x_no(), r.grid_z_no()),
        pos: [r.pos_x(), r.pos_y(), r.pos_z()],
        text_ids: [
            r.text_id1(),
            r.text_id2(),
            r.text_id3(),
            r.text_id4(),
            r.text_id5(),
            r.text_id6(),
            r.text_id7(),
            r.text_id8(),
        ]
        .into_iter()
        .filter(|&t| t > 0)
        .collect(),
    }
}

/// The rows from the game's memory, once it has loaded them.
pub fn snapshot() -> Option<PlaceParams> {
    let repo = unsafe { SoloParamRepository::instance() }.ok()?;
    let p = PlaceParams {
        graces: repo
            .rows::<BonfireWarpParam>()
            .map(|(id, r)| grace_row(id, r))
            .collect(),
        points: repo
            .rows::<WorldMapPointParam>()
            .map(|(id, r)| point_row(id, r))
            .collect(),
        regions: repo
            .rows::<BonfireWarpSubCategoryParam>()
            .map(|(id, r)| (id, r.text_id()))
            .collect(),
    };
    p.is_complete().then_some(p)
}

fn failed(hub: &Hub, error: String) {
    log(&format!("places failed: {error}"));
    hub.set_places(PlacesData {
        state: ItemsState::Failed,
        error: Some(error),
        ..Default::default()
    });
}

/// Builds the places (or loads those built before) and their symbols, and
/// hands them to the server and the flag reader. Called by the item build
/// once the item list is ready.
pub fn build(
    hub: &Hub,
    files: &Path,
    data_dir: &Path,
    oodle: &dyn codex_map::Decompress,
    params: &GameParams,
    items: &ItemsFile,
) {
    let started = Instant::now();
    // The frame task copies the rows with the item params.
    let Some(rows) = PARAMS.get() else {
        return failed(hub, "the game's map points could not be read".into());
    };
    hub.set_places(PlacesData {
        state: ItemsState::Building,
        ..Default::default()
    });
    let names = || crate::items::names(files, oodle, &items.lang);
    let ready = codex_items::places::ensure(data_dir, params, rows, items, &names).and_then(|r| {
        let bytes =
            std::fs::read(&r.path).map_err(|e| format!("read {}: {e}", r.path.display()))?;
        Ok((r, bytes))
    });
    let (r, bytes) = match ready {
        Ok(ok) => ok,
        Err(e) => return failed(hub, e),
    };
    let f = &r.file;
    log(&format!(
        "places ready: build {}, {} places, {} flags ({}; {:.1}s)",
        f.build,
        f.places.len(),
        f.flags().len(),
        if r.built { "built now" } else { "built before" },
        started.elapsed().as_secs_f32()
    ));
    if r.built {
        log(&format!(
            "places stats: {}",
            serde_json::to_string(&f.stats).unwrap_or_default()
        ));
    }
    let _ = FLAGS.set(Arc::new(f.flags()));
    let mut data = PlacesData {
        state: ItemsState::Ready,
        build: Some(f.build.clone()),
        count: f.places.len(),
        list: Some(Arc::new(bytes)),
        ..Default::default()
    };
    // The places are usable from here on; the symbols follow.
    hub.set_places(data.clone());
    let started = Instant::now();
    // The map's menu file and the menu pictures: a mod's first.
    let mods = crate::mods::files();
    let from_mods = [
        codex_map::icons::mods_stamp(&mods),
        mods.find(symbols::GFX_PATH)
            .map(|f| format!("gfx:{}:{}", f.size, f.mtime))
            .unwrap_or_default(),
    ]
    .concat();
    let stamp = if from_mods.is_empty() {
        f.build.clone()
    } else {
        format!("{}-{}", f.build, codex_items::hash_of(&from_mods))
    };
    let gfx = || {
        if let Some(bytes) = mods.read(symbols::GFX_PATH) {
            return bytes;
        }
        let exe = std::fs::read(files.join("eldenring.exe"))
            .map_err(|e| format!("read eldenring.exe: {e}"))?;
        let keys = codex_map::archive::find_pem_keys(&exe);
        drop(exe);
        codex_map::archive::Archive::open(files, "Data0", &keys)?.read(symbols::GFX_PATH)
    };
    let icons = || {
        let icons = codex_map::icons::MenuIcons::open(files, &mods, oodle)?;
        for note in &icons.notes {
            log(&format!("place symbols: left out: {note}"));
        }
        Ok(icons)
    };
    match symbols::ensure(data_dir, &stamp, &f.icons(), &gfx, &icons).and_then(
        |(file, missing, built)| {
            let dir = data_dir.join(symbols::DIR);
            let list = std::fs::read(dir.join(symbols::FILE)).map_err(|e| e.to_string())?;
            Ok((file, missing, built, dir, list))
        },
    ) {
        Ok((file, missing, built, dir, list)) => {
            log(&format!(
                "place symbols ready: {} of {} cut from the game's menu ({}; {:.1}s)",
                file.symbols.len(),
                f.icons().len(),
                if built { "cut now" } else { "cut before" },
                started.elapsed().as_secs_f32()
            ));
            if file.from_mods + file.fell_back > 0 {
                log(&format!(
                    "place symbols: {} from the mods' menu files, {} from the game's own (what the mods lack, or a mod's layout on the game's textures)",
                    file.from_mods, file.fell_back
                ));
            }
            if !missing.is_empty() {
                log(&format!(
                    "place symbols left as shapes: {}",
                    missing.join("; ")
                ));
            }
            data.symbols = Some(Arc::new(list));
            data.symbols_dir = Some(dir);
            hub.set_places(data);
        }
        Err(e) => log(&format!("place symbols: {e}; the page draws plain shapes")),
    }
}
