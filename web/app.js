// Wayfarer’s Codex page: the world maps built from the player's own game
// files (overworld, underground, Realm of Shadow), with the live position
// on them. Routes and markers are in plan.js, the items in items.js; they
// hook into this file through `hooks`.
//
// Map space is the level 0 map image: one pixel per metre, x east, y south,
// the same on every map. Its 256 px tile grid is the m60 block grid (the
// DLC's m61 grid uses the same numbers): column c is block x origin+c, row
// r is block z origin-r. The DLL sends the player's map and pixel.
//
// The page shows the map the player is on and switches with them (down the
// Siofra lift, into the DLC). Picking another map's tab stops that until
// the player goes back to their own (its tab, the hint's Show button or
// Follow).
"use strict";

const TILE = 256;
const TRAIL_MAX = 2000;
const $ = (id) => document.getElementById(id);
const followBox = $("follow");
// The logbook in a window of its own (stage 52, for a second screen): the
// page at this address shows nothing else, and loads no map.
const LOGBOOK_WINDOW = location.hash === "#logbook-window";
if (LOGBOOK_WINDOW) {
  document.body.classList.add("lb-window");
  document.title = "Logbook — Wayfarer’s Codex";
}
// Other scripts register here: position(p, lastPoint) per update, data()
// when routes or markers changed on the server, open() on (re)connect,
// lan() when the LAN state changed (this PC only), shown() when another map
// is shown, path(view) when the walking path or its graphs changed,
// items(status) when the item list's status changed, picked(msg) with the
// picked-up items' flags ({all} or {add, remove}), guide() when the in-game
// guide's settings or suggestion changed, explored(msg) with the explored
// map ({all} or {add}), logbook(overview) when the logbook changed.
const hooks = { position: [], data: [], open: [], lan: [], shown: [], path: [], items: [], picked: [], gates: [], guide: [], explored: [], logbook: [], coop: [] };

// The maps, in tab order, and their names on the page.
const MAPS = ["overworld", "underground", "dlc"];
const MAP_TITLE = { overworld: "Overworld", underground: "Underground", dlc: "Realm of Shadow" };
// Where a map opens when the player is not on it: the middle of its art.
const MAP_HOME = { overworld: [5248, 5248], underground: [3700, 5000], dlc: [5400, 4900] };
let shownMap = "overworld";
// The player picked another map's tab: stay there until they go back.
let userPicked = false;
const gridBox = $("grid");

// Leaflet's CRS.Simple maps latLng(-y, x) to pixel (x, y) at zoom 0.
const ll = (x, y) => L.latLng(-y, x);
const map = L.map("map", {
  crs: L.CRS.Simple,
  minZoom: -6,
  maxZoom: 3,
  zoomSnap: 0.25,
  zoomDelta: 0.5,
  wheelPxPerZoomLevel: 90,
  attributionControl: false,
});
map.setView(ll(5248, 5248), -3);

// Each map's status from /api/map, and its tile layer once built.
let mapsInfo = {};
const tileLayers = {};
// Each map's last view, to come back to it.
const views = {};
const mapInfo = () => mapsInfo[shownMap] || { state: "off", origin_tile: [28, 64] };
let latest = null;
let lastPoint = null;
let centred = false;
let updates = 0;

// The player's dot has its own pane above waypoints and markers (600),
// below tooltips (650) and popups (700), so it is never hidden.
map.createPane("player").style.zIndex = 640;
const marker = L.circleMarker(ll(0, 0), {
  radius: 9, weight: 3, className: "player-dot", color: "#fff", fillColor: "#ff6835", fillOpacity: 1,
  interactive: false, pane: "player",
});
const trail = L.polyline([[]], {
  color: "#d8b45a", opacity: 0.75, weight: 3, interactive: false,
}).addTo(map);
// The trail in pieces, each on one map: { map, pts }.
const segments = [];
// The trail's past on the map shown: the logbook's walked trail
// (logbook.js), drawn once per change on a canvas (a playthrough is long);
// the live trail above goes on from it. The logbook's `trail` setting
// switches both; without a logbook the live trail shows as before.
const trailPastLine = L.polyline([], {
  color: "#d8b45a", opacity: 0.6, weight: 3, interactive: false, renderer: L.canvas({ padding: 0.3 }),
}).addTo(map);
const trailPast = {}; // map → [[latLng…]…]
let trailShown = true;
function setTrailPast(name, pieces) {
  trailPast[name] = pieces.map((p) => p.map(([, x, y]) => ll(x, y)));
  if (name === shownMap) trailPastLine.setLatLngs(trailPast[name]);
}
function setTrailShown(on) {
  trailShown = on;
  // Not over a small dungeon's plan: its close() calls this again.
  const drawn = on && !$("map").classList.contains("dungeon-open");
  for (const l of [trail, trailPastLine]) { if (!drawn) l.remove(); else if (!map.hasLayer(l)) l.addTo(map); }
}
// Forgotten: the past and this page's own live trail.
function clearTrail() {
  for (const k of Object.keys(trailPast)) delete trailPast[k];
  segments.length = 0;
  trailPastLine.setLatLngs([]);
  drawTrail();
}

// --- the time of day -----------------------------------------------------------
// Top right: a full-screen page in Steam's overlay covers the clock of the
// desktop. 12 or 24 hours as the browser's language has it; a click changes
// it, for the logbook's times too, and this browser remembers it.

const CLOCK_KEY = "wayfarers-codex.clock";
let clock24 = (() => {
  let kept = null;
  try { kept = localStorage.getItem(CLOCK_KEY); } catch { /* private mode */ }
  return kept ? kept === "24" : !new Intl.DateTimeFormat([], { hour: "numeric" }).resolvedOptions().hour12;
})();
const clockText = (t) => new Date(t).toLocaleTimeString(clock24 ? "en-GB" : "en-US",
  { hour: clock24 ? "2-digit" : "numeric", minute: "2-digit" });

function drawClock() {
  const now = clockText(Date.now());
  const box = $("clock");
  if (box.textContent === now) return;
  box.textContent = now;
  box.setAttribute("aria-label", `${now}, change to ${clock24 ? 12 : 24} hours`);
}
$("clock").addEventListener("click", () => {
  clock24 = !clock24;
  try { localStorage.setItem(CLOCK_KEY, clock24 ? "24" : "12"); } catch { /* private mode */ }
  drawClock();
  logbookView.all(true);
});
drawClock();
setInterval(drawClock, 1000);
document.addEventListener("visibilitychange", drawClock);

// --- m60 block grid overlay -------------------------------------------------

const Grid = L.GridLayer.extend({
  createTile(coords) {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = TILE;
    const g = canvas.getContext("2d");
    const scale = Math.pow(2, coords.z); // screen px per map px
    const cell = TILE * scale;
    if (cell < 12) return canvas;
    const span = TILE / scale; // map px covered by this tile
    const x0 = coords.x * span, y0 = coords.y * span;
    g.strokeStyle = "rgba(240, 230, 210, 0.45)";
    g.lineWidth = 1;
    const first = (v) => Math.ceil(v / TILE) * TILE;
    for (let x = first(x0); x < x0 + span; x += TILE) {
      const sx = Math.round((x - x0) * scale) + 0.5;
      g.beginPath(); g.moveTo(sx, 0); g.lineTo(sx, TILE); g.stroke();
    }
    for (let y = first(y0); y < y0 + span; y += TILE) {
      const sy = Math.round((y - y0) * scale) + 0.5;
      g.beginPath(); g.moveTo(0, sy); g.lineTo(TILE, sy); g.stroke();
    }
    if (cell >= 90) {
      g.font = "11px system-ui, sans-serif";
      g.fillStyle = "rgba(255, 250, 235, 0.9)";
      g.shadowColor = "rgba(0, 0, 0, 0.9)";
      g.shadowBlur = 3;
      const [ox, oz] = mapInfo().origin_tile;
      const area = shownMap === "dlc" ? "m61" : "m60";
      for (let x = first(x0); x < x0 + span; x += TILE) {
        for (let y = first(y0); y < y0 + span; y += TILE) {
          const bx = ox + x / TILE, bz = oz - y / TILE;
          const name = `${area}_${String(bx).padStart(2, "0")}_${String(bz).padStart(2, "0")}`;
          g.fillText(name, (x - x0) * scale + 4, (y - y0) * scale + 14);
        }
      }
    }
    return canvas;
  },
});
const grid = new Grid({ tileSize: TILE, minZoom: -6, maxZoom: 3, pane: "overlayPane" });
gridBox.addEventListener("change", () => {
  if (gridBox.checked) grid.addTo(map); else grid.remove();
});

// Page options in the address: ?grid=1 shows the block grid, ?zoom=N sets
// the zoom used when the map first centres on the player; ?x=…&y=… (map
// pixels, with ?map=… for another map) opens there instead, not following.
const options = new URLSearchParams(location.search);
const startZoom = Number(options.get("zoom") ?? -0.5);
if (options.get("grid") === "1") { gridBox.checked = true; grid.addTo(map); }


// --- map tiles ----------------------------------------------------------------

// --- notices: unsupported game version, map build failure, profiles ----------

// Messages by topic ("game", "data", "map", "paths", "profiles"), shown together in one box over the map.
const notices = {};
let noticeHidden = "";
function setNotice(topic, lines) {
  if (lines) notices[topic] = lines; else delete notices[topic];
  const box = $("notice"), text = $("notice-text");
  text.textContent = "";
  for (const t of ["game", "data", "map", "paths", "profiles"]) {
    (notices[t] || []).forEach((line, i) => {
      const p = document.createElement("p");
      p.textContent = line; // text only, never HTML
      if (i === 0) p.className = "notice-title";
      text.appendChild(p);
    });
  }
  const key = JSON.stringify(notices);
  box.hidden = !Object.keys(notices).length || key === noticeHidden;
}
$("notice-close").addEventListener("click", () => {
  noticeHidden = JSON.stringify(notices);
  $("notice").hidden = true;
});

// Mods put back into our me3 profiles on this start (/api/profiles): an
// unpacked zip had replaced the profiles. me3 read the profile before the
// mod ran, so they load from the next start.
async function showProfiles() {
  let p = null;
  try {
    p = await (await fetch("/api/profiles", { cache: "no-store" })).json();
  } catch { /* keep null */ }
  const restored = (p && Array.isArray(p.restored)) ? p.restored : [];
  const problems = (p && Array.isArray(p.problems)) ? p.problems : [];
  setNotice("profiles", restored.length ? [
    "Your other mods were put back into the profile",
    ...restored.map((r) => `The update had replaced ${r.profile} and with it the mods you added: ${r.entries.join(", ")}. They are back in the profile now.`),
    ...problems,
    "Restart the game to load them.",
  ] : problems.length ? ["A mod profile could not be checked", ...problems] : null);
}
hooks.open.push(showProfiles);

// The game version check (/api/game), shown when the position cannot be read.
let gameChecked = false;
async function showUnsupported() {
  if (gameChecked) return;
  gameChecked = true;
  let g = null;
  try {
    g = await (await fetch("/api/game", { cache: "no-store" })).json();
  } catch { /* keep null */ }
  const supported = g ? g.supported_versions.join(", ") : "–";
  if (g && !g.supported) {
    setNotice("game", [
      "Unsupported game version",
      `This game is version ${g.found} (eldenring.exe). This release of Wayfarer’s Codex supports ${supported}.`,
      "The mod has switched itself off for this session, so the game runs as without it. " +
        "Routes and markers still work, but there is no live position. " +
        "Look for a Wayfarer’s Codex release made for this game version.",
    ]);
  } else {
    setNotice("game", [
      "The player's position cannot be read",
      `The game (version ${g ? g.found : "unknown"}) did not show the mod where the player is. ` +
        "The game keeps running; routes and markers still work. " +
        "If this stays after restarting the game, the game version is probably not supported.",
    ]);
  }
}

// Each map's build state: the header line, its tab, and a notice for
// failures (each map can fail on its own).
function showMapState() {
  const el = $("mapstate");
  const building = MAPS.find((n) => mapsInfo[n] && mapsInfo[n].state === "building");
  const shown = mapsInfo[shownMap];
  if (building) {
    const s = mapsInfo[building];
    const pct = s.total ? Math.floor((100 * s.done) / s.total) : 0;
    el.textContent = building === "overworld"
      ? `building the map from your game files… ${pct}%`
      : `building the ${MAP_TITLE[building]} map… ${pct}%`;
    el.className = "mapstate";
  } else if (shown && shown.state === "failed") {
    el.textContent = `map unavailable: ${shown.error || "unknown error"}`;
    el.className = "mapstate bad";
  } else {
    el.textContent = "";
  }
  for (const n of MAPS) {
    const s = mapsInfo[n] || { state: "off" };
    const tab = $(`maptab-${n}`);
    // The DLC's map for a player without the DLC: no tab, no error.
    tab.hidden = s.state === "absent";
    const badge = tab.querySelector(".badge");
    badge.textContent = s.state === "building" && s.total ? ` ${Math.floor((100 * s.done) / s.total)}%`
      : s.state === "failed" ? " ⚠" : "";
    tab.title = s.state === "failed" ? `This map could not be built: ${s.error || "unknown error"}` : "";
  }
  const failed = MAPS.filter((n) => mapsInfo[n] && mapsInfo[n].state === "failed");
  setNotice("map", failed.length ? [
    failed.includes("overworld")
      ? "The map could not be built from your game files"
      : `The ${MAP_TITLE[failed[0]]} map could not be built from your game files`,
    ...failed.map((n) => `${MAP_TITLE[n]}: ${mapsInfo[n].error || "unknown error"}`),
    "Routes, markers and the live position still work, without the map picture (tick Block grid in the Layers box for the block grid). " +
      "A game update or damaged game files can cause this: verify the game files in Steam and restart the game.",
  ] : null);
}

function tileLayer(name) {
  const s = mapsInfo[name];
  if (!s || s.state !== "ready") return null;
  let t = tileLayers[name];
  if (!t || t.build !== s.build) {
    if (t) t.remove();
    const size = s.image_px;
    const prefix = name === "overworld" ? "/map" : `/map/${name}`;
    t = L.tileLayer(`${prefix}/{z}/{x}_{y}.jpg?v=${s.build}`, {
      tileSize: s.tile_px,
      minZoom: -6,
      maxZoom: 3,
      minNativeZoom: s.min_zoom,
      maxNativeZoom: 0,
      noWrap: true,
      bounds: L.latLngBounds(ll(0, size), ll(size, 0)),
      keepBuffer: 4,
    });
    t.build = s.build;
    tileLayers[name] = t;
  }
  return t;
}

// Puts the shown map's tiles on the page.
function placeTiles() {
  if (LOGBOOK_WINDOW) return;
  for (const [n, t] of Object.entries(tileLayers)) if (n !== shownMap && map.hasLayer(t)) t.remove();
  const t = tileLayer(shownMap);
  if (t && !map.hasLayer(t)) {
    t.addTo(map);
    t.bringToBack();
  }
  const s = mapInfo();
  if (s.state === "ready") {
    const size = s.image_px;
    map.setMaxBounds(L.latLngBounds(ll(0, size), ll(size, 0)).pad(0.25));
  }
}

async function refreshMap() {
  let s;
  try {
    s = await (await fetch("/api/map", { cache: "no-store" })).json();
  } catch {
    setTimeout(refreshMap, 2000);
    return;
  }
  mapsInfo = s.maps || { overworld: s };
  showMapState();
  placeTiles();
  if (["off", "building"].includes(mapInfo().state) && !gridBox.checked) {
    // Without the map, the block grid gives the dot some context.
    gridBox.checked = true;
    grid.addTo(map);
  }
  if (MAPS.some((n) => !mapsInfo[n] || ["off", "building"].includes(mapsInfo[n].state))) {
    setTimeout(refreshMap, 1000);
  }
}

// --- which map is shown ----------------------------------------------------------

// Shows map `name`; the view of the map left is kept for coming back.
function showMap(name) {
  if (!MAPS.includes(name)) return;
  if (name !== shownMap) {
    views[shownMap] = { center: map.getCenter(), zoom: map.getZoom() };
    shownMap = name;
    placeTiles();
    const v = views[name];
    if (v) map.setView(v.center, v.zoom, { animate: false });
    else if (lastPoint && lastPoint.name === name) map.setView(ll(lastPoint.x, lastPoint.y), Math.max(map.getZoom(), -2), { animate: false });
    else map.setView(ll(...MAP_HOME[name]), -3, { animate: false });
    grid.redraw();
    showMapState();
  }
  for (const n of MAPS) $(`maptab-${n}`).setAttribute("aria-selected", String(n === shownMap));
  drawPlayer();
  drawTrail();
  updateWhere();
  hooks.shown.forEach((f) => f());
}

// The player's map, or null before the first position.
const playerMap = () => (lastPoint ? lastPoint.name : null);

// A map picked by the player (a tab, a waypoint on another map): the page
// stops following the player's map unless it is theirs.
function pickMap(name) {
  userPicked = name !== (playerMap() || "overworld");
  showMap(name);
}

// Back to the player's own map, following it again.
function backToPlayer() {
  userPicked = false;
  followBox.checked = true;
  if (playerMap()) showMap(playerMap());
  if (lastPoint) map.panTo(ll(lastPoint.x, lastPoint.y));
}

for (const n of MAPS) $(`maptab-${n}`).addEventListener("click", () => pickMap(n));
$("where-show").addEventListener("click", backToPlayer);

// On another map's tab: where the player is, and one click back.
function updateWhere() {
  const away = lastPoint && lastPoint.name !== shownMap;
  $("where").hidden = !away;
  if (away) {
    $("where-text").textContent = `You are on the ${MAP_TITLE[lastPoint.name]} map` +
      (latest && latest.map && latest.map.live ? "" : " (last known position)");
  }
  for (const n of MAPS) $(`maptab-${n}`).classList.toggle("here", !!lastPoint && lastPoint.name === n);
}

// --- position -----------------------------------------------------------------

const STATUS_TEXT = {
  starting: ["waiting for the game", "pill-wait"],
  no_player: ["title or loading screen", "pill-wait"],
  tracking: ["tracking", "pill-ok"],
  unmapped: ["area not on a map", "pill-wait"],
  unsupported: ["unsupported game version", "pill-bad"],
};
const LAYER_TEXT = {
  dungeon: "in a dungeon",
};

// Shown in sentence case ("Tracking", "Waiting for the game"; stage 40).
function setStatus(text, cls) {
  const el = $("status");
  el.textContent = text.charAt(0).toUpperCase() + text.slice(1);
  el.className = "pill " + cls;
}

const fmt = (v) => v.map((n) => n.toFixed(1)).join(", ");

function onPosition(p) {
  latest = p;
  updates++;
  let [text, cls] = STATUS_TEXT[p.status] || [p.status, "pill-wait"];
  if (p.status === "tracking" && LAYER_TEXT[p.layer]) [text, cls] = [LAYER_TEXT[p.layer], "pill-wait"];
  // The game moved its coordinates (a cutscene, a teleport): the position
  // is found anew by itself within a second.
  if (p.status === "unmapped" && p.settling) [text, cls] = ["finding your position…", "pill-wait"];
  setStatus(text, cls);
  if (p.status === "unsupported") showUnsupported();
  const inWorld = p.status === "tracking" || p.status === "unmapped";
  $("block").textContent = p.block;
  $("frame").textContent = p.frame + (p.frame_uncertain ? " (uncertain)" : "");
  $("local").textContent = inWorld ? fmt(p.local) : "–";
  $("layer").textContent = p.global ? p.layer : "–";
  $("global").textContent = p.global ? fmt([p.global.x, p.global.y, p.global.z]) : "–";
  $("mappx").textContent = p.map ? fmt([p.map.x, p.map.y]) + (p.map.live ? "" : " (last known)") : "–";
  $("mapname").textContent = p.map ? MAP_TITLE[p.map.name] || p.map.name : "–";

  if (p.map) lastPoint = p.map;
  // Follow the player onto their map, unless they picked another one.
  if (lastPoint && !userPicked && lastPoint.name !== shownMap) showMap(lastPoint.name);
  for (const f of hooks.position) f(p, lastPoint);
  updateWhere();
  if (!lastPoint) return;
  const live = p.map && p.map.live && p.status === "tracking";
  drawPlayer();
  if (live) addTrail(lastPoint);
  // In a dungeon's plan (dungeon.js): where the player is in it.
  const inPlan = window.codexDungeon ? window.codexDungeon.dot() : undefined;
  const followAt = inPlan || lastPoint;
  if (followBox.checked && (inPlan || (inPlan === undefined && lastPoint.name === shownMap))) {
    const at = ll(followAt.x, followAt.y);
    if (!centred) {
      map.setView(at, Number.isFinite(startZoom) ? startZoom : -1, { animate: false });
      centred = true;
    } else {
      map.panTo(at, { animate: false });
    }
  }
}

// The dot, only on the map it belongs to; while a dungeon's plan is shown
// (dungeon.js), where the player is in it (pale on another floor than
// the one shown), or none when they are not in it.
function drawPlayer() {
  const inPlan = window.codexDungeon ? window.codexDungeon.dot() : undefined;
  if (inPlan !== undefined) {
    if (!inPlan) {
      marker.remove();
      return;
    }
    marker.setLatLng(ll(inPlan.x, inPlan.y));
    marker.setStyle(inPlan.live
      ? { fillColor: "#ff6835", fillOpacity: 1, color: "#fff", dashArray: null }
      : { fillColor: "#ff6835", fillOpacity: 0.35, color: "#fff", dashArray: "3 3" });
    if (!map.hasLayer(marker)) marker.addTo(map);
    return;
  }
  if (!lastPoint || lastPoint.name !== shownMap) {
    marker.remove();
    return;
  }
  const live = latest && latest.map && latest.map.live && latest.status === "tracking";
  marker.setLatLng(ll(lastPoint.x, lastPoint.y));
  // Last known position (dungeon, loading): pale and dashed.
  marker.setStyle(live
    ? { fillColor: "#ff6835", fillOpacity: 1, color: "#fff", dashArray: null }
    : { fillColor: "#f2ead8", fillOpacity: 0.6, color: "#15130f", dashArray: "3 3" });
  if (!map.hasLayer(marker)) marker.addTo(map);
}

function addTrail(pt) {
  let seg = segments[segments.length - 1];
  const last = seg && seg.pts[seg.pts.length - 1];
  const d = last && seg.map === pt.name ? Math.hypot(last.x - pt.x, last.y - pt.y) : Infinity;
  if (d < 0.5) return;
  // Break the trail on jumps (fast travel, self-test hops) and map changes.
  if (d > 50) { seg = { map: pt.name, pts: [] }; segments.push(seg); }
  seg.pts.push({ x: pt.x, y: pt.y });
  let n = segments.reduce((a, s) => a + s.pts.length, 0);
  while (n > TRAIL_MAX) {
    segments[0].pts.shift();
    if (!segments[0].pts.length && segments.length > 1) segments.shift();
    n--;
  }
  drawTrail();
}

function drawTrail() {
  if (trailPastLine.shownMap !== shownMap) { trailPastLine.shownMap = shownMap; trailPastLine.setLatLngs(trailPast[shownMap] || []); }
  trail.setLatLngs(segments.filter((s) => s.map === shownMap).map((s) => s.pts.map((q) => ll(q.x, q.y))));
}

map.on("dragstart", () => { followBox.checked = false; });
followBox.addEventListener("change", () => {
  if (followBox.checked) backToPlayer();
});

setInterval(() => {
  $("rate").textContent = String(updates);
  updates = 0;
}, 1000);

// --- live connection ------------------------------------------------------------

// The running mod's version (/api/session), under the name and in the
// Devices tab. The first one heard is the one this page came from: another
// one later means the mod was updated while the page stayed open.
let pageVersion = null;
function showVersion(v) {
  if (!v) return;
  pageVersion ??= v;
  $("version").textContent = `Version ${v}`;
  $("devices-version").textContent = `Wayfarer’s Codex ${v}`;
  $("updated").hidden = v === pageVersion;
}
$("updated-reload").addEventListener("click", () => location.reload());

// Does this browser still have access? A phone or tablet that was removed
// on the PC goes back to the pairing screen (the server shows it at "/").
// For a paired device this also renews its cookie.
async function checkAccess() {
  try {
    const s = await (await fetch("/api/session", { cache: "no-store" })).json();
    if (!s.access) location.replace("/");
    showVersion(s.version);
    if (s.access) window.codexUpdate?.launch(s.version);
    return true;
  } catch {
    return false; // no answer: game closed or LAN access off
  }
}

// The server ends a device's stream with `bye` when the device was removed
// or LAN access was switched off on the PC.
function onBye(reason) {
  if (reason === "removed") {
    location.replace("/");
    return;
  }
  setStatus("LAN access off", "pill-bad");
  const c = $("cutoff");
  c.textContent = "LAN access was switched off on the PC. This page comes back when it is switched on again.";
  c.hidden = false;
  const retry = () => setTimeout(async () => {
    if (await checkAccess()) location.reload();
    else retry();
  }, 3000);
  retry();
}

// The server sends something at least every 15 s. A connection that dies
// without a goodbye (a phone out of range) is not always noticed by the
// browser: after this long without any message the page connects again.
const stream = { silentMs: 40000, checkMs: 5000, es: null, heard: 0 };
window.codexStream = stream; // for the page test

function connect() {
  const es = new EventSource("/events");
  stream.es = es;
  stream.heard = Date.now();
  const on = (name, f) => es.addEventListener(name, (e) => { stream.heard = Date.now(); f(e); });
  const watch = () => {
    if (stream.es !== es) return; // ended (bye) or replaced
    if (Date.now() - stream.heard > stream.silentMs) {
      es.close();
      setStatus("disconnected (game closed?) – retrying", "pill-bad");
      setTimeout(connect, 2000);
      return;
    }
    setTimeout(watch, stream.checkMs);
  };
  setTimeout(watch, stream.checkMs);
  on("position", (e) => onPosition(JSON.parse(e.data)));
  on("data", () => hooks.data.forEach((f) => f()));
  on("path", (e) => {
    const v = JSON.parse(e.data);
    hooks.path.forEach((f) => f(v));
  });
  on("lan", () => hooks.lan.forEach((f) => f()));
  on("items", (e) => hooks.items.forEach((f) => f(JSON.parse(e.data))));
  on("picked", (e) => hooks.picked.forEach((f) => f(JSON.parse(e.data))));
  on("gates", (e) => hooks.gates.forEach((f) => f(JSON.parse(e.data))));
  on("guide", () => hooks.guide.forEach((f) => f()));
  on("explored", (e) => hooks.explored.forEach((f) => f(JSON.parse(e.data))));
  on("logbook", (e) => {
    let v = null;
    try { v = JSON.parse(e.data); } catch { /* read it anew */ }
    hooks.logbook.forEach((f) => f(v));
  });
  on("coop", (e) => hooks.coop.forEach((f) => f(JSON.parse(e.data))));
  on("bye", (e) => {
    es.close();
    stream.es = null;
    let reason = "";
    try { reason = JSON.parse(e.data).reason; } catch { /* keep "" */ }
    onBye(reason);
  });
  on("ping", () => {});
  es.onopen = () => {
    stream.heard = Date.now();
    // The game may have restarted with a newer mod.
    checkAccess();
    refreshMap();
    hooks.open.forEach((f) => f());
  };
  es.onerror = () => {
    setStatus("disconnected (game closed?) – retrying", "pill-bad");
    // Refused (403) streams are not retried by the browser: look why.
    if (es.readyState === EventSource.CLOSED) {
      stream.es = null;
      checkAccess().finally(() => setTimeout(connect, 2000));
    }
  };
}

// ?x=…&y=… (and ?map=…): open there.
const startAt = ["x", "y"].map((k) => Number(options.get(k) ?? NaN));
if (startAt.every(Number.isFinite)) {
  followBox.checked = false;
  centred = true;
  const name = options.get("map");
  if (MAPS.includes(name) && name !== shownMap) {
    userPicked = true;
    showMap(name);
  }
  map.setView(ll(startAt[0], startAt[1]), Number.isFinite(startZoom) ? startZoom : -1, { animate: false });
}

checkAccess();
// The stream opens once every script has run: its first messages (the whole
// explored map, the items' status) and its `open` come only once, and a
// hook added after them would miss them.
document.addEventListener("DOMContentLoaded", connect);
