//! The page, embedded so the DLL is a single file.

use crate::server::{Asset, Assets};

const JS: &str = "text/javascript; charset=utf-8";
const CSS: &str = "text/css; charset=utf-8";

pub const PAGE: Assets = &[
    Asset {
        path: "/ui.js",
        content_type: JS,
        body: include_str!("../../../web/ui.js"),
    },
    Asset {
        path: "/layers.js",
        content_type: JS,
        body: include_str!("../../../web/layers.js"),
    },
    Asset {
        path: "/tips.js",
        content_type: JS,
        body: include_str!("../../../web/tips.js"),
    },
    Asset {
        path: "/explored.js",
        content_type: JS,
        body: include_str!("../../../web/explored.js"),
    },
    Asset {
        path: "/coop.js",
        content_type: JS,
        body: include_str!("../../../web/coop.js"),
    },
    Asset {
        path: "/logbook.js",
        content_type: JS,
        body: include_str!("../../../web/logbook.js"),
    },
    Asset {
        path: "/logbook-view.js",
        content_type: JS,
        body: include_str!("../../../web/logbook-view.js"),
    },
    Asset {
        path: "/logbook.css",
        content_type: CSS,
        body: include_str!("../../../web/logbook.css"),
    },
    Asset {
        path: "/",
        content_type: "text/html; charset=utf-8",
        body: include_str!("../../../web/index.html"),
    },
    Asset {
        path: "/app.js",
        content_type: JS,
        body: include_str!("../../../web/app.js"),
    },
    Asset {
        path: "/plan.js",
        content_type: JS,
        body: include_str!("../../../web/plan.js"),
    },
    Asset {
        path: "/paths.js",
        content_type: JS,
        body: include_str!("../../../web/paths.js"),
    },
    Asset {
        path: "/dungeon.js",
        content_type: JS,
        body: include_str!("../../../web/dungeon.js"),
    },
    Asset {
        path: "/guide.js",
        content_type: JS,
        body: include_str!("../../../web/guide.js"),
    },
    Asset {
        path: "/details.js",
        content_type: JS,
        body: include_str!("../../../web/details.js"),
    },
    Asset {
        path: "/details.css",
        content_type: CSS,
        body: include_str!("../../../web/details.css"),
    },
    Asset {
        path: "/items.js",
        content_type: JS,
        body: include_str!("../../../web/items.js"),
    },
    Asset {
        path: "/merchants.js",
        content_type: JS,
        body: include_str!("../../../web/merchants.js"),
    },
    Asset {
        path: "/merchants.css",
        content_type: CSS,
        body: include_str!("../../../web/merchants.css"),
    },
    Asset {
        path: "/places.js",
        content_type: JS,
        body: include_str!("../../../web/places.js"),
    },
    Asset {
        path: "/select.js",
        content_type: JS,
        body: include_str!("../../../web/select.js"),
    },
    Asset {
        path: "/travel.js",
        content_type: JS,
        body: include_str!("../../../web/travel.js"),
    },
    Asset {
        path: "/springs.js",
        content_type: JS,
        body: include_str!("../../../web/springs.js"),
    },
    Asset {
        path: "/pad.js",
        content_type: JS,
        body: include_str!("../../../web/pad.js"),
    },
    Asset {
        path: "/pad.css",
        content_type: CSS,
        body: include_str!("../../../web/pad.css"),
    },
    Asset {
        path: "/report.js",
        content_type: JS,
        body: include_str!("../../../web/report.js"),
    },
    Asset {
        path: "/walk.js",
        content_type: JS,
        body: include_str!("../../../web/walk.js"),
    },
    Asset {
        path: "/update.js",
        content_type: JS,
        body: include_str!("../../../web/update.js"),
    },
    Asset {
        path: "/awake.js",
        content_type: JS,
        body: include_str!("../../../web/awake.js"),
    },
    Asset {
        path: "/places.css",
        content_type: CSS,
        body: include_str!("../../../web/places.css"),
    },
    Asset {
        path: "/quests.js",
        content_type: JS,
        body: include_str!("../../../web/quests.js"),
    },
    Asset {
        path: "/gates.js",
        content_type: JS,
        body: include_str!("../../../web/gates.js"),
    },
    Asset {
        path: "/quests.css",
        content_type: CSS,
        body: include_str!("../../../web/quests.css"),
    },
    Asset {
        path: "/devices.js",
        content_type: JS,
        body: include_str!("../../../web/devices.js"),
    },
    Asset {
        path: "/pair.html",
        content_type: "text/html; charset=utf-8",
        body: include_str!("../../../web/pair.html"),
    },
    Asset {
        path: "/pair.js",
        content_type: JS,
        body: include_str!("../../../web/pair.js"),
    },
    Asset {
        path: "/style.css",
        content_type: CSS,
        body: include_str!("../../../web/style.css"),
    },
    Asset {
        path: "/vendor/leaflet.js",
        content_type: JS,
        body: include_str!("../../../web/vendor/leaflet/leaflet.js"),
    },
    Asset {
        path: "/vendor/leaflet.css",
        content_type: CSS,
        body: include_str!("../../../web/vendor/leaflet/leaflet.css"),
    },
];
