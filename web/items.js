// Wayfarer’s Codex page: the items layer. The item list (`/api/items/list`)
// is built by the DLL from the player's own game files; the flags of the
// items picked up come live over the event stream (`picked`).
//
// - Markers are drawn on a canvas, only those in view: the item's own
//   icon (cut from the player's game files into `/icons/items-*.png`, see
//   `/icons/items.json`) in a small frame in its category's colour. Until
//   the icon set is there, or if it could not be built, each is a dot in
//   that colour. At low zoom the ones close together are one cluster
//   with their count and the icons of its most common categories.
// - Items in caves, catacombs and other small dungeons are counted at the
//   dungeon's entrance ("7 items, 3 picked up").
// - Each entry has a source: a treasure, an enemy's one-time drop, a boss's
//   reward, an NPC's gift or a map fragment. Bosses' and fragments'
//   markers have a ring.
// - Filters by category (in groups that fold; the hidden ones are saved
//   by the server in `config.toml`, so every device shows the same) and
//   by source; picked-up items are faded, or hidden with one switch.
// - Search by item, boss or NPC name over all maps and categories: the
//   results are a list with icons that jumps to the item. Places whose
//   name matches (places.js) are listed after the items.
// - The popup shows the icon, the game's own description (in the game's
//   language), where the item comes from and whether it is picked up.
// - Quest rewards whose place the game files do not tell have no marker:
//   they are listed in the panel, under the map whose events give them
//   (or none), and count like the rest.
// - Gathered and mined pickups (stage 43: plants, gloveworts, ore veins,
//   loose stones): source `gathering`. The game keeps no event flag for
//   them; the DLL reads their state from the game's map geometry instead
//   (stage 45) and says so (`gathered` in the items' status). Then the
//   limited ones (no `respawns`) are ticked and counted like any pickup.
//   Without it (an older DLL, or the game's structures not found) they
//   are never ticked and stay out of every "picked / total" count (shown
//   beside it as "n gathered"). Nodes that grow back after a rest
//   (`respawns`) show only with their switch on and are never counted:
//   the game puts them back at every rest, so their state is no progress.
// - Spoiler-free mode (off by default): markers of items not picked up yet
//   are all alike (no icon) and their names (items, bosses, NPCs) and
//   descriptions are hidden; the markers and counts stay.
// - Merchants, their wares and the areas' item lists (legacy dungeons):
//   merchants.js, drawn on this layer and listed on this tab.
// - Every name is set as text, never as HTML.
//
// Uses `map`, `ll`, `hooks`, `$`, `shownMap`, `pickMap`, `MAPS`,
// `MAP_TITLE`, `options` from app.js and `el`, `editRoute`, `activeRoute`,
// `enqueue`, `api`, `fetchData`, `toast`, `showTab`, `followBox` from
// plan.js.
"use strict";

const KIND_TITLE = {
  chest: "In a chest", corpse: "On a corpse", ground: "On the ground", enemy: "Dropped by an enemy (once)",
  reward: "Given by an event", gathered: "Gathered or mined",
};
const SOURCE_TITLE = {
  treasure: "Treasures", enemy: "Enemy drops", boss: "Boss rewards", npc: "NPC gifts", map_fragment: "Map fragments",
  gathering: "Gathered and mined",
};
const SOURCES = Object.keys(SOURCE_TITLE);
// The ring around a boss's or a map fragment's marker.
const RING_COLOR = { boss: "#e0c66a", map_fragment: "#7fd1c7" };
// Categories of the list (`categories`, grouped by `groups`); lists built
// before stage 14a have the twelve older ones.
const CAT_TITLE = {
  weapons: "Weapons", shields: "Shields", ammunition: "Arrows and bolts", armour: "Armour", talismans: "Talismans",
  sorceries: "Sorceries", incantations: "Incantations", ashes_of_war: "Ashes of War", spirit_ashes: "Spirit Ashes",
  key_items: "Keys and quest items", great_runes: "Great runes and remembrances", cookbooks: "Cookbooks",
  bell_bearings: "Bell bearings", maps: "Map fragments", notes: "Notes, letters and paintings",
  tools: "Whetblades, scrolls and tools",
  character_upgrades: "Flask and character upgrades", crystal_tears: "Crystal tears",
  smithing_stones: "Smithing stones", somber_stones: "Somber smithing stones", gloveworts: "Gloveworts",
  containers: "Pots and bottles",
  crafting_materials: "Crafting materials", consumables: "Consumables", multiplayer: "Multiplayer items",
  runes: "Runes", other: "Other",
  spells: "Sorceries and incantations", upgrade_materials: "Upgrade materials",
};
const CAT_COLOR = {
  weapons: "#d0644e", shields: "#b9785f", ammunition: "#9a6a5c", armour: "#b08a5a", talismans: "#e0c66a",
  sorceries: "#7fa6e0", incantations: "#e0b07f", ashes_of_war: "#c98fd6", spirit_ashes: "#7fd1c7",
  key_items: "#f2ead8", great_runes: "#f0d36b", cookbooks: "#c9b28a", bell_bearings: "#d9d2c0", maps: "#7fd1c7",
  notes: "#b8b09c", tools: "#cfc0a0",
  character_upgrades: "#f0b45a", crystal_tears: "#8fd0e8", smithing_stones: "#9fc56d", somber_stones: "#6f8fb5",
  gloveworts: "#b79fd8", containers: "#c58f6d",
  crafting_materials: "#6c9a54", consumables: "#d89a5a", multiplayer: "#c0c0c0", runes: "#d8b45a", other: "#a39a88",
  spells: "#7fa6e0", upgrade_materials: "#9fc56d",
};
const GROUP_TITLE = {
  equipment: "Equipment", magic: "Magic and spirits", key: "Keys and progress", upgrades: "Upgrades",
  materials: "Materials and consumables",
};
// The marker of an item whose name is hidden (spoiler-free mode).
const HIDDEN_COLOR = "#cfc6b4";
// Below this zoom, markers close together are drawn as one cluster.
const CLUSTER_BELOW = -0.5;
// Size of a cluster's cell on the screen (px).
const CLUSTER_PX = 44;
const SEARCH_MAX = 60;
const PLACES_MAX = 20;
// A marker's side on the screen (px) by zoom, and a dot's radius.
const markerSize = (zoom) => (zoom >= 1 ? 34 : zoom >= 0 ? 30 : 26);
// Clusters show their categories' icons from this zoom on; further out
// they are too close together for more than the count.
const CLUSTER_ICONS_FROM = -1.75;
const CLUSTER_ICONS_PX = 76;
const STORE_KEY = "wayfarers-codex-items";

const items = {
  status: { state: "off" },
  file: null, // the item list, once loaded
  loading: null, // build id being loaded
  picked: new Set(),
  known: false, // picked flags read from the game
  // Per map: markers [{ e, x, y }] (one per place) and dungeons
  // [{ d, entries }].
  markers: {},
  dungeons: {},
  // Each entry's map (its first place's, or its dungeon's) and dungeon.
  home: new Map(),
  // Entries without a place (no marker), by map; `none` for no map.
  noplace: {},
  // Kept in this browser. `folded`: the category groups folded.
  settings: Object.assign(
    { show: true, found: "fade", spoiler: false, srcs: {}, folded: {}, regrow: false },
    (() => { try { return JSON.parse(localStorage.getItem(STORE_KEY)) || {}; } catch { return {}; } })(),
  ),
  // The categories hidden on the map: saved by the server (config.toml),
  // the same on every device. `null` until chosen: the list's bulk
  // categories (`hidden_at_first`) are hidden then.
  hidden: null,
  settingsRev: null,
  // The icon set: `/icons/items.json` and its sheets, once loaded.
  icons: null, // { build, cols, index: Map(icon id -> n), sheets: [{ cell, img, url }] }
  iconsLoading: null,
  query: "",
};
const saveSettings = () => {
  try { localStorage.setItem(STORE_KEY, JSON.stringify(items.settings)); } catch { /* private mode */ }
};
if (options.get("items") === "1") items.settings.show = true;
if (options.get("spoiler") === "1") items.settings.spoiler = true;

if (!items.settings.srcs) items.settings.srcs = {};
if (!items.settings.folded) items.settings.folded = {};
// Before stage 14a picked-up items could also be shown unfaded.
if (items.settings.found !== "hide") items.settings.found = "fade";
delete items.settings.cats;

const hiddenCats = () => new Set(items.hidden || (items.file && items.file.hidden_at_first) || []);
const catOn = (c) => !hiddenCats().has(c);
const srcOn = (s) => items.settings.srcs[s] !== false;
// Lists of format 1 have no source: their kind tells.
const srcOf = (e) => e.source || (e.kind === "enemy" ? "enemy" : "treasure");
// Gathered pickups count only once the DLL reads their state (stage 45).
const isPicked = (e) => tracked(e) && items.picked.has(e.flag);
// Names are shown unless spoiler-free mode hides those not picked up.
const namesShown = (e) => !items.settings.spoiler || isPicked(e);
// Worked out once per list (index), as the panel counts every entry.
const entryCats = (e) => e.cats || (e.cats = [...new Set(e.items.map((i) => i.cat))]);
const passesCats = (e) => entryCats(e).some(catOn);
// Gathered and mined pickups (stage 43): the game sets no event flag for
// them. The limited ones are ticked and counted once the DLL reads their
// state from the game (stage 45, `gathered`); the nodes that grow back
// after a rest never are, and show only when asked for.
const gatheredRead = () => !!(items.status && items.status.gathered);
const tracked = (e) => srcOf(e) !== "gathering" || (!e.respawns && gatheredRead());
const regrowOn = (e) => !e.respawns || items.settings.regrow;
// Shown by the category and source filters.
const passes = (e) => passesCats(e) && srcOn(srcOf(e)) && regrowOn(e);
// "picked / total" of the counted entries, and the gathered ones beside.
const countText = (c) => (c.total || !c.more ? `${c.picked} / ${c.total}` : "")
  + (c.more ? `${c.total ? " · " : ""}${c.more} gathered` : "");
// The category groups of the list (one group for a list without them).
const groupsOf = (file) => (file.groups && file.groups.length ? file.groups
  : [{ id: "all", categories: file.categories }]);

// --- icons --------------------------------------------------------------------

// The icon to show for an item: its index in the sheets, or -1 (no icon
// set, or the game's files do not have this one).
function iconIndex(iconId) {
  if (!items.icons || !iconId) return -1;
  const n = items.icons.index.get(iconId);
  return n == null ? -1 : n;
}

// Every size icons are drawn at (iconEl's callers).
const ICON_SIZES = [20, 24, 32, 40, 96];

// The sheet to draw icons of `px` from: the smallest that is large enough
// for the screen's pixels.
function sheetFor(px) {
  const want = px * (window.devicePixelRatio || 1);
  const sheets = items.icons.sheets;
  return sheets.find((s) => s.cell >= want) || sheets[sheets.length - 1];
}

// An element showing icon `iconId` at `px`, or null without the icon.
function iconEl(iconId, px, cls = "") {
  const n = iconIndex(iconId);
  // Not on the sheets (an item the list does not name, stage 36): the
  // game's icon by itself, cut when first asked for; nothing if it fails.
  if (n < 0 && items.icons && Number.isInteger(iconId) && iconId > 0 && !items.icons.missing.has(iconId)) {
    const img = el("img", { class: `item-icon single ${cls}`.trim(), "data-icon": String(iconId), alt: "", width: px, height: px,
      src: `/api/icon?id=${iconId}`, style: `width:${px}px;height:${px}px` });
    // Not asked again for this icon set.
    img.addEventListener("error", () => { items.icons.missing.add(iconId); img.remove(); });
    return img;
  }
  if (n < 0) return null;
  const sheet = sheetFor(px);
  const { cols } = items.icons;
  const rows = Math.ceil(items.icons.index.size / cols);
  return el("span", { class: `item-icon ${cls}`.trim(), "data-icon": String(iconId), role: "img", style:
    `width:${px}px;height:${px}px;background-image:url("${sheet.url}");`
    + `background-size:${cols * px}px ${rows * px}px;`
    + `background-position:-${(n % cols) * px}px -${Math.floor(n / cols) * px}px` });
}

// A category's picture for lists: the icon of its most common item, or
// its colour (also in spoiler-free mode: an icon is an item's).
function catMark(cat, px = 20) {
  const id = !items.settings.spoiler && items.file && (items.file.category_icons || {})[cat];
  return (id && iconEl(id, px, "cat-icon"))
    || el("span", { class: "swatch", style: `background:${CAT_COLOR[cat] || CAT_COLOR.other}` });
}

// Loads the icon set of build `build` (its manifest and sheets); the
// markers stay dots until every sheet is there, and if anything fails.
async function loadIcons(build) {
  if (items.iconsLoading === build || (items.icons && items.icons.build === build)) return;
  items.iconsLoading = build;
  try {
    const res = await fetch(`/icons/items.json?b=${encodeURIComponent(build)}`, { cache: "no-store" });
    if (!res.ok) throw new Error(`${res.status}`);
    const m = await res.json();
    if (!Array.isArray(m.ids) || !Array.isArray(m.sheets) || !m.sheets.length || !(m.cols > 0)) throw new Error("manifest");
    // Only the sheets this screen draws from (a phone's dense pixels need
    // only the largest), so a first visit fetches less.
    const bySize = [...m.sheets].sort((a, b) => a.cell - b.cell);
    const pick = (px) => bySize.find((s) => s.cell >= px * (window.devicePixelRatio || 1)) || bySize[bySize.length - 1];
    const needed = new Set(ICON_SIZES.map(pick));
    const sheets = await Promise.all(bySize.filter((s) => needed.has(s)).map((s) => new Promise((resolve, reject) => {
      const img = new Image();
      const url = `/icons/${encodeURIComponent(s.file)}?b=${encodeURIComponent(build)}`;
      img.onload = () => resolve({ cell: s.cell, img, url });
      img.onerror = () => reject(new Error(s.file));
      img.src = url;
    })));
    if (items.iconsLoading !== build) return;
    sheets.sort((a, b) => a.cell - b.cell);
    items.icons = { build, cols: m.cols, index: new Map(m.ids.map((id, n) => [id, n])), sheets,
      missing: new Set(Array.isArray(m.missing) ? m.missing : []) };
  } catch {
    if (items.iconsLoading === build) items.iconsLoading = null; // tried again on the next status
    return;
  }
  map.closePopup(itemPopup);
  redraw();
}
const english = () => items.file && items.file.lang === "engus";
// No marker: no place with a position or a dungeon.
const hasPosition = (e) => e.places.some((p) => p.x != null || p.dungeon);

// The wiki page of an item (English names only). MediaWiki titles cannot
// hold square brackets: the wiki has "Smithing Stone [1]" at
// "Smithing_Stone_1".
function wikiUrl(name) {
  const title = name.replace(/\[(\d+)\]/g, "$1").replace(/ /g, "_");
  return `https://eldenring.wiki.gg/wiki/${encodeURIComponent(title).replace(/%2F/g, "/")}`;
}

function itemLabel(i) {
  let s = i.name;
  if (i.n > 1) s += ` ×${i.n}`;
  if (i.p != null) s += ` (${i.p}% chance)`;
  return s;
}

function entryTitle(e) {
  if (!namesShown(e)) return "Unknown item";
  const names = e.items.map((i) => (i.n > 1 ? `${i.name} ×${i.n}` : i.name));
  return names.length > 2 ? `${names[0]} and ${names.length - 1} more` : names.join(", ");
}

// Where the item comes from, with the boss's or NPC's name unless hidden.
function sourceLine(e) {
  const who = namesShown(e) ? e.who : null;
  switch (srcOf(e)) {
    case "boss": return who ? `Reward for defeating ${who}` : "Reward for defeating a boss";
    case "npc":
      if (!hasPosition(e)) return who ? `Given by ${who} (place not known)` : "Quest reward (the game files do not tell where)";
      return who ? `Given by ${who}` : "Given by an NPC (or left where one was)";
    case "enemy": return who ? `Dropped once by ${who}` : KIND_TITLE.enemy;
    case "map_fragment": return "Map fragment";
    case "gathering": return e.respawns ? "Gathered (grows back after a rest)" : "Gathered or mined (once)";
    default: return KIND_TITLE[e.kind] || e.kind;
  }
}

// --- the list ---------------------------------------------------------------------

function index(file) {
  items.markers = Object.fromEntries(MAPS.map((m) => [m, []]));
  items.dungeons = Object.fromEntries(MAPS.map((m) => [m, []]));
  items.home = new Map();
  items.byMap = {};
  items.byFlag = new Map(file.entries.map((e) => [e.flag, e]));
  items.dungeonById = new Map();
  items.noplace = Object.fromEntries([...MAPS, "none"].map((m) => [m, []]));
  const dungeons = new Map(file.dungeons.map((d) => [d.id, { d, entries: [] }]));
  const loose = []; // dungeons without an entrance
  for (const e of file.entries) {
    let home = null, dungeon = null;
    for (const p of e.places) {
      if (p.dungeon) {
        const dg = dungeons.get(p.dungeon);
        if (!dungeon && dg) {
          dungeon = dg;
          dg.entries.push(e);
        }
        home = home || (dg && dg.d.map) || null;
      } else if (p.map && items.markers[p.map] && p.x != null) {
        items.markers[p.map].push({ e, x: p.x, y: p.y, h: p.h, block: p.block });
        home = home || p.map;
      }
    }
    if (!hasPosition(e)) {
      const p = e.places.find((q) => q.map && items.noplace[q.map]);
      home = p ? p.map : null;
      items.noplace[home || "none"].push(e);
    }
    items.home.set(e.flag, { map: home, dungeon });
    if (home) (items.byMap[home] || (items.byMap[home] = [])).push(e);
    entryCats(e);
  }
  for (const dg of dungeons.values()) {
    items.dungeonById.set(dg.d.id, dg);
    if (!dg.entries.length) continue;
    if (dg.d.map && items.dungeons[dg.d.map]) items.dungeons[dg.d.map].push(dg);
    else loose.push(dg);
  }
  items.loose = loose;
}

async function loadList(build) {
  if (items.loading === build) return;
  items.loading = build;
  try {
    const res = await fetch("/api/items/list", { cache: "no-store" });
    if (!res.ok) throw new Error(`${res.status}`);
    const file = await res.json();
    index(file);
    items.file = file;
  } catch {
    items.loading = null; // tried again on the next status
  }
  redraw();
  if (window.codexGates) window.codexGates.refresh();
}

function onStatus(st) {
  const gatheredBefore = gatheredRead();
  items.status = st;
  // The gathered pickups' state came (or went): every count changes.
  if (gatheredRead() !== gatheredBefore) redraw();
  if (st.state === "ready" && st.build && (!items.file || items.file.build !== st.build)) loadList(st.build);
  if (st.icons) loadIcons(st.icons);
  else if (items.icons || items.iconsLoading) {
    // The icon set is gone (the list is being rebuilt): dots again.
    items.icons = null;
    items.iconsLoading = null;
    redraw();
  }
  // The details (stage 19): the popups show them once they are there.
  if (st.details) loadDetails(st.details);
  else dropDetails();
  if (st.settings_rev != null && st.settings_rev !== items.settingsRev) fetchSettings(st.settings_rev);
  renderItemsPanel();
}

function onPicked(msg) {
  if (msg.all) items.picked = new Set(msg.all);
  for (const f of msg.add || []) items.picked.add(f);
  for (const f of msg.remove || []) items.picked.delete(f);
  items.known = true;
  redraw();
}

// The categories hidden on the map, as the server saved them.
async function fetchSettings(rev) {
  items.settingsRev = rev;
  try {
    const s = await fetch("/api/items/settings", { cache: "no-store" }).then((r) => r.json());
    items.hidden = Array.isArray(s.hidden) ? s.hidden : null;
    items.followMods = s.follow_mods !== false;
  } catch {
    items.settingsRev = null;
    return;
  }
  redraw();
}

// Hides or shows categories and saves the choice with the server.
function setHidden(change) {
  const hidden = hiddenCats();
  change(hidden);
  // In the list's order, and only categories the list has.
  items.hidden = (items.file ? items.file.categories : [...hidden]).filter((c) => hidden.has(c));
  redraw();
  api("PUT", "/api/items/settings", { hidden: items.hidden })
    .catch((e) => toast(`The item filters could not be saved: ${e.message}`));
}

// Follow mods or read the game's own files only (stage 22): saved with
// the server, used when the game starts next.
function setFollowMods(on) {
  items.followMods = on;
  const body = { follow_mods: on };
  if (items.hidden) body.hidden = items.hidden;
  api("PUT", "/api/items/settings", body)
    .then(() => toast("Saved. It is used the next time the game starts."))
    .catch((e) => toast(`The setting could not be saved: ${e.message}`));
  redraw();
}

async function fetchItems() {
  try {
    const [st, picked] = await Promise.all([
      fetch("/api/items", { cache: "no-store" }).then((r) => r.json()),
      fetch("/api/items/picked", { cache: "no-store" }).then((r) => r.json()),
    ]);
    if (picked.known) onPicked({ all: picked.flags });
    onStatus(st);
  } catch { /* the event stream brings it */ }
}

// --- the map layer ------------------------------------------------------------------

map.createPane("items").style.zIndex = 590; // under waypoints and markers (600)
const itemRenderer = L.canvas({ pane: "items", padding: 0.2 });
const itemLayer = L.layerGroup().addTo(map);
const itemPopup = L.popup({ minWidth: 300, maxWidth: 340, className: "item-popup" });

// A marker's look: what the canvas draws and what the page test reads.
function markerStyle(e) {
  const picked = isPicked(e);
  const shown = namesShown(e);
  const color = shown ? CAT_COLOR[e.items[0].cat] || CAT_COLOR.other : HIDDEN_COLOR;
  // Spoiler-free mode: no ring and no icon until it is picked up.
  const ring = shown && RING_COLOR[srcOf(e)];
  const faded = picked && items.settings.found === "fade";
  const icon = shown ? iconIndex(e.items[0].ic) : -1;
  const size = markerSize(map.getZoom());
  return {
    renderer: itemRenderer, pane: "items",
    // A click on an item is the item's, not the map's (no waypoint added
    // under it while adding waypoints, no spot popup on a right-click).
    bubblingMouseEvents: false,
    // With an icon the marker is a frame of `size` px; without, a dot.
    radius: icon >= 0 ? size / 2 + (ring ? 2 : 0) : (map.getZoom() >= 1 ? 6 : 5) + (ring ? 1.5 : 0),
    weight: ring ? 3 : 1.5, color: ring || "#15130f",
    fillColor: picked && icon < 0 ? "#8a8272" : color,
    fillOpacity: faded ? 0.35 : 0.95,
    opacity: faded ? 0.4 : 1,
    icon, iconId: icon >= 0 ? e.items[0].ic : 0, size,
    // The frame of an item whose icon is not shown says "?" in
    // spoiler-free mode once icons are there, so it is no bare dot
    // among pictures.
    unknown: !shown && !!items.icons,
  };
}

function roundRect(ctx, x, y, w, h, r) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

// A marker on the canvas: the item's icon in a frame of its category's
// colour (a ring around it for boss rewards and map fragments), a "?" in
// a plain frame when the icon is hidden, or the dot of before.
const ItemMarker = L.CircleMarker.extend({
  _updatePath() {
    const o = this.options;
    if (o.icon < 0 && !o.unknown) {
      this._renderer._updateCircle(this);
      return;
    }
    const r = this._renderer;
    if (!r._drawing || this._empty()) return;
    const ctx = r._ctx;
    const s = o.unknown ? o.size - 6 : o.size;
    const x = Math.round(this._point.x - s / 2), y = Math.round(this._point.y - s / 2);
    ctx.save();
    ctx.globalAlpha = o.fillOpacity < 0.5 ? 0.4 : 1;
    if (o.color !== "#15130f") {
      roundRect(ctx, x - 2.5, y - 2.5, s + 5, s + 5, 7);
      ctx.strokeStyle = o.color;
      ctx.lineWidth = 2.5;
      ctx.stroke();
    }
    roundRect(ctx, x, y, s, s, 5);
    ctx.fillStyle = "rgba(16, 23, 27, 0.9)";
    ctx.fill();
    if (o.icon >= 0) {
      const sheet = sheetFor(s);
      const { cols } = items.icons;
      ctx.imageSmoothingQuality = "high";
      ctx.drawImage(sheet.img, (o.icon % cols) * sheet.cell, Math.floor(o.icon / cols) * sheet.cell,
        sheet.cell, sheet.cell, x + 1, y + 1, s - 2, s - 2);
    } else {
      ctx.fillStyle = o.fillColor;
      ctx.font = `600 ${Math.round(s * 0.6)}px system-ui, sans-serif`;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("?", x + s / 2, y + s / 2 + 1);
    }
    roundRect(ctx, x + 0.75, y + 0.75, s - 1.5, s - 1.5, 4.5);
    ctx.strokeStyle = o.fillColor;
    ctx.lineWidth = 1.5;
    ctx.stroke();
    ctx.restore();
  },
});

// On the map: what the filters show, or, while searching, what matches
// (in any category); picked-up items not when they are hidden.
const visible = (e) => (items.query ? matches(e) : passes(e))
  && !(isPicked(e) && items.settings.found === "hide");

// The map, zoom and area the markers were last drawn for (with a margin
// around the view): moving within it draws nothing again, so following
// the player does not rebuild every marker at each step.
let drawnView = null;
const stillDrawn = () => !!drawnView && drawnView.map === shownMap && drawnView.zoom === map.getZoom()
  && drawnView.bounds.contains(map.getBounds());

function redraw(panel = true) {
  itemLayer.clearLayers();
  drawnView = null;
  if (panel) renderItemsPanel();
  if (!items.file || !items.settings.show) return;
  const zoom = map.getZoom();
  const bounds = map.getBounds().pad(0.2);
  drawnView = { map: shownMap, zoom, bounds };
  // A dungeon's plan shown (dungeon.js): its items at their real spots,
  // on the floor shown, and nothing of the land.
  const D = window.codexDungeon && window.codexDungeon.shown();
  if (D) {
    addMarkers(insideMarkers(D.id).filter((m) => visible(m.e) && window.codexDungeon.here(m.x, m.y, m.h)));
    return;
  }
  const inView = (x, y) => bounds.contains(ll(x, y));
  const shown = (items.markers[shownMap] || []).filter((m) => visible(m.e) && inView(m.x, m.y));
  const dungeons = (items.dungeons[shownMap] || []).filter((dg) => dg.d.x != null && inView(dg.d.x, dg.d.y));
  if (zoom < CLUSTER_BELOW) {
    // Zoomed out: what lies close together is one cluster; a dungeon's
    // items count at its entrance.
    // Clusters with icons are wider: fewer, larger cells for them.
    const withIcons = items.icons && !items.settings.spoiler && zoom >= CLUSTER_ICONS_FROM;
    const cell = (withIcons ? CLUSTER_ICONS_PX : CLUSTER_PX) / Math.pow(2, zoom);
    const cells = new Map();
    const put = (m) => {
      const key = `${Math.floor(m.x / cell)}_${Math.floor(m.y / cell)}`;
      if (!cells.has(key)) cells.set(key, []);
      cells.get(key).push(m);
    };
    shown.forEach(put);
    for (const dg of dungeons) {
      for (const e of dg.entries) if (visible(e)) put({ e, x: dg.d.x, y: dg.d.y, h: dg.d.h, dg });
    }
    for (const group of cells.values()) {
      const dg = group[0].dg;
      if (dg && group.every((m) => m.dg === dg)) addDungeon(dg);
      else if (group.length === 1) addMarker(group[0]);
      else addCluster(group);
    }
  } else {
    addMarkers(shown);
    for (const dg of dungeons) addDungeon(dg);
  }
  // The merchants (merchants.js), over the items.
  if (window.codexMerchants) window.codexMerchants.draw();
}

// A small dungeon's items where they lie inside it (`inner`), one marker
// per spot; those without a spot inside only count at its entrance.
function insideMarkers(id) {
  const dg = items.dungeonById && items.dungeonById.get(id);
  if (!dg) return [];
  const out = [];
  for (const e of dg.entries) {
    for (const p of e.places) {
      if (p.dungeon === id && p.inner) out.push({ e, x: p.inner[0], y: p.inner[1], h: p.inner[2], map: dg.d.map, inner: true });
    }
  }
  return out;
}

// The markers of one spot side by side, up to four in a row: a chest with
// two pickups, all an NPC gives. On top of each other only the last would
// be seen.
function addMarkers(list) {
  const step = (markerSize(map.getZoom()) + 5) / Math.pow(2, map.getZoom());
  const taken = new Map();
  for (const m of list) {
    const spot = `${Math.round(m.x)}_${Math.round(m.y)}`;
    const k = taken.get(spot) || 0;
    taken.set(spot, k + 1);
    addMarker(m, (k % 4) * step, Math.floor(k / 4) * step);
  }
}

function addMarker(m, dx = 0, dy = 0) {
  const mk = new ItemMarker(ll(m.x + dx, m.y + dy), markerStyle(m.e));
  mk.flag = m.e.flag;
  mk.on("click", () => openEntry(m.e, m));
  mk.on("contextmenu", () => openEntry(m.e, m));
  mk.addTo(itemLayer);
}

// The icons of a cluster's most common categories (up to two), unless
// names are hidden or the map is zoomed far out.
function clusterIcons(group) {
  if (!items.icons || items.settings.spoiler || map.getZoom() < CLUSTER_ICONS_FROM) return [];
  const n = new Map();
  for (const m of group) {
    const c = m.e.items[0].cat;
    n.set(c, (n.get(c) || 0) + 1);
  }
  return [...n.entries()].sort((a, b) => b[1] - a[1]).slice(0, 2)
    .map(([c]) => iconEl((items.file.category_icons || {})[c], 20, "cluster-icon")).filter(Boolean);
}

function addCluster(group) {
  const x = group.reduce((s, m) => s + m.x, 0) / group.length;
  const y = group.reduce((s, m) => s + m.y, 0) / group.length;
  const left = group.filter((m) => !isPicked(m.e) && tracked(m.e)).length;
  const pictures = clusterIcons(group);
  const icon = L.divIcon({
    className: `item-cluster${left || !group.some((m) => tracked(m.e)) ? "" : " done"}${pictures.length ? " with-icons" : ""}`,
    html: "", iconSize: pictures.length ? [34 + 22 * pictures.length, 26] : [28, 28],
  });
  const c = counts(group.map((m) => m.e));
  const mk = L.marker(ll(x, y), { icon, pane: "items", keyboard: false,
    title: `${group.length} items, ${c.picked} picked up` + (c.more ? ` (${c.more} gathered, not counted)` : "") });
  mk.on("add", () => {
    mk.getElement().replaceChildren(el("span", { class: "cluster-count", textContent: String(group.length) }), ...pictures);
  });
  mk.on("click", () => map.setView(ll(x, y), Math.min(map.getZoom() + 2, CLUSTER_BELOW + 0.5)));
  mk.addTo(itemLayer);
}

// A dungeon's entries as the filters show them (`entries`, `n`), and the
// counted ones (`total`, `picked`) and gathered ones (`more`).
function dungeonCounts(dg) {
  const es = dg.entries.filter((e) => (items.query ? matches(e) : passes(e)));
  const c = counts(es);
  return { ...c, n: es.length, entries: es };
}

function addDungeon(dg) {
  const c = dungeonCounts(dg);
  if (!c.n) return;
  const done = c.total > 0 && c.picked === c.total;
  const icon = L.divIcon({ className: `item-dungeon${done ? " done" : ""}`, html: "", iconSize: [null, null] });
  const mk = L.marker(ll(dg.d.x, dg.d.y), { icon, pane: "items", keyboard: false,
    title: `${dg.d.name}: ${c.total} items, ${c.picked} picked up` + (c.more ? `, ${c.more} gathered (not counted)` : "") });
  mk.on("add", () => { mk.getElement().textContent = c.total ? `${c.picked}/${c.total}` : `${c.more}`; });
  mk.on("click", () => openDungeon(dg));
  mk.on("contextmenu", () => openDungeon(dg));
  mk.addTo(itemLayer);
}

// --- many at once (stage 53: select.js) ------------------------------------------------

// An entry as a place to add (`m`: where it is drawn; in a small dungeon
// the spot inside it when known, else its entrance).
// What says that a waypoint on the entry is done: its flag, but not of
// what grows back.
const stopItems = (e) => (e.respawns ? [] : [e.flag]);

function candidateOf(e, m) {
  const home = items.home.get(e.flag) || {};
  const dg = home.dungeon && home.dungeon.d;
  const inner = dg && (m.inner ? { inner: [m.x, m.y, m.h] } : e.places.find((q) => q.dungeon === dg.id && q.inner));
  const at = inner ? { x: inner.inner[0], y: inner.inner[1], h: inner.inner[2], map: dg.map, dungeon: dg.id }
    : { x: m.x, y: m.y, h: m.h, map: m.map || shownMap };
  return { kind: "item", name: namesShown(e) ? entryTitle(e) : "Item", ...at, done: isPicked(e), items: stopItems(e), key: `item:${e.flag}` };
}

// A small dungeon's items as the filters show them (its list), at their
// spots inside.
function dungeonCandidates(dg) {
  const at = { x: dg.d.x, y: dg.d.y, h: dg.d.h, map: dg.d.map };
  return dungeonCounts(dg).entries.map((e) => candidateOf(e, at));
}

// Everything to add for the dungeon `id` (its items as the filters show
// them, its graces and bosses inside): `{ title, candidates }`, or null.
function dungeonAll(id) {
  const dg = Object.values(items.dungeons).flat().find((x) => x.d.id === id);
  const place = window.codexPlaces && window.codexPlaces.dungeonPlace && window.codexPlaces.dungeonPlace(id);
  if (!dg && !place) return null;
  const P = window.codexPlaces;
  return { title: dg ? dg.d.name : place.name, candidates: [...(dg ? dungeonCandidates(dg) : []),
    ...(P && P.dungeonInside ? P.dungeonInside(id) : [])] };
}

// Everything to add for the game's area `area` on the map `name` (its items
// as the filters show them, its graces and bosses). Its small dungeons are
// places of their own.
function areaAll(name, area) {
  const P = window.codexPlaces;
  const own = (items.markers[name] || []).filter((m) => (items.query ? matches(m.e) : passes(m.e))
    && P.areaAt(name, m.x, m.y, m.h, m.block) === area).map((m) => candidateOf(m.e, { ...m, map: name }));
  return { title: area, candidates: [...own, ...P.areaInside(name, area)] };
}

// What the items layer shows inside `bounds` on the map shown: markers,
// and the items of a dungeon whose entrance lies inside (or, on a
// dungeon's plan, its items on the floor shown).
function candidatesIn(bounds) {
  if (!items.file || !items.settings.show) return [];
  const D = window.codexDungeon && window.codexDungeon.shown();
  if (D) {
    return insideMarkers(D.id).filter((m) => visible(m.e) && window.codexDungeon.here(m.x, m.y, m.h)
      && bounds.contains(ll(m.x, m.y))).map((m) => candidateOf(m.e, m));
  }
  const out = (items.markers[shownMap] || []).filter((m) => visible(m.e) && bounds.contains(ll(m.x, m.y)))
    .map((m) => candidateOf(m.e, { ...m, map: shownMap }));
  for (const dg of items.dungeons[shownMap] || []) {
    if (dg.d.x == null || !bounds.contains(ll(dg.d.x, dg.d.y))) continue;
    out.push(...dungeonCandidates(dg));
  }
  return out;
}

// --- popups -----------------------------------------------------------------------------

function pickedLine(e) {
  if (e.respawns) return el("p", { class: "muted", textContent: "Grows back after a rest: not counted." });
  if (!tracked(e)) {
    return el("p", { class: "muted", textContent: "Picked-up state not read yet (the game keeps it with the map, "
      + "not as a flag): not counted." });
  }
  if (!items.known) return el("p", { class: "muted", textContent: "Picked-up state not read yet (load a character)." });
  return isPicked(e)
    ? el("p", { class: "item-state ok", textContent: "✓ Picked up" })
    : el("p", { class: "item-state", textContent: "Not picked up yet" });
}

// What the game says about an item (`texts` of the list), if anything.
// An item the list does not know: what the game said of it (stage 36).
const textOf = (i) => (items.file && items.file.texts && items.file.texts[`${i.t}:${i.id}`])
  || ((o) => (o && (o.info || o.caption) ? { info: o.info, caption: o.caption } : null))(window.codexDetails.oneOf(i));

function itemName(i) {
  if (!english()) return el("span", { class: "item-name", textContent: itemLabel(i) });
  return el("span", { class: "item-name" },
    el("a", { href: wikiUrl(i.name), target: "_blank", rel: "noopener noreferrer",
      textContent: i.name, title: "Open the item's page on the Elden Ring wiki (eldenring.wiki.gg)" }),
    itemLabel(i).slice(i.name.length));
}

// What the popup shows of one item under its name: the game's one-line
// summary, its facts from the game's params (stage 19: details.js) and
// the game's description, folded when long.
function itemDetail(i, inList = false) {
  const t = textOf(i);
  const rest = [];
  const facts = factsBoxes(i, inList);
  if (facts) rest.push(facts);
  if (t && t.caption) rest.push(foldText(t.caption, "item-caption muted small"));
  const info = t && t.info ? el("p", { class: "item-info", textContent: t.info }) : null;
  // Not in the details file: the game is asked, and the popup shows its
  // answer when it comes (stage 36).
  const D = window.codexDetails;
  if (!facts && D.asksGame(i)) {
    const wait = el("p", { class: "muted small facts-asking", textContent: "Asking the game about this item…" });
    D.fetchOne(i).then((v) => {
      if (!wait.isConnected) return;
      const body = wait.closest(".detail-body");
      const d = v ? itemDetail(i, inList) : { info: null, rest: [] };
      const fold = wait.closest("details.item-more");
      wait.replaceWith(...(d.info && !info ? [d.info] : []), ...d.rest);
      // A fold with nothing in it goes.
      if (fold && fold.children.length <= 1) fold.remove();
      // The weapon's or spell's type beside the category, as the list's.
      const head = !inList && body && body.querySelector(".detail-head");
      const f = factsOf(i);
      if (head && f && f.type && !head.querySelector(".item-type")) head.append(el("p", { class: "muted detail-sub item-type", textContent: f.type }));
      D.refitPopup();
    });
    rest.push(wait);
  }
  return { info, rest };
}

// The items of an entry. One item: its facts and text in full. Several:
// each with its icon and summary, the rest folded under "Details".
function itemList(e) {
  if (!namesShown(e)) {
    return el("p", { class: "muted spoiler-note", textContent: `${e.items.length > 1 ? `${e.items.length} items` : "An item"} (name hidden: spoiler-free mode)` });
  }
  if (e.items.length === 1) {
    const d = itemDetail(e.items[0]);
    return el("div", { class: "item-one" }, ...(d.info ? [d.info] : []), ...d.rest);
  }
  return el("ul", { class: "item-names with-icons" }, ...e.items.map((i) => {
    const body = el("div", { class: "item-text" }, itemName(i),
      el("span", { class: "muted small item-cat", textContent: CAT_TITLE[i.cat] || i.cat }));
    const { info, rest } = itemDetail(i, true);
    if (info) body.append(info);
    if (rest.length) body.append(el("details", { class: "item-more" }, el("summary", { class: "small", textContent: "Details" }), ...rest));
    const li = el("li", {});
    const icon = iconEl(i.ic, 40, "popup-icon");
    if (icon) li.append(icon);
    li.append(body);
    return li;
  }));
}

// The head of a popup: the picture large, the title, a line under it.
function popupHead(picture, title, sub, subCls = "") {
  const head = el("div", { class: "detail-head" });
  if (picture) head.append(el("div", { class: "detail-pic" }, picture));
  head.append(el("div", { class: "item-title" }, title));
  if (sub) head.append(el("p", { class: `muted detail-sub ${subCls}`.trim(), textContent: sub }));
  return head;
}

// `back`: `{ label, go }`, the list the popup was opened from.
function backButton(back) {
  return el("button", { class: "link small detail-back", type: "button", textContent: `‹ ${back.label}`, onclick: later(back.go) });
}

function entryBody(e, m, back) {
  const home = items.home.get(e.flag) || {};
  const shown = namesShown(e);
  const one = e.items.length === 1 ? e.items[0] : null;
  const title = shown && one && english()
    ? el("span", {}, el("a", { href: wikiUrl(one.name), target: "_blank", rel: "noopener noreferrer", class: "item-wiki",
      textContent: one.name, title: "Open the item's page on the Elden Ring wiki (eldenring.wiki.gg)" }), itemLabel(one).slice(one.name.length))
    : entryTitle(e);
  const parts = [];
  if (back) parts.push(backButton(back));
  parts.push(popupHead(shown && one ? iconEl(one.ic, 96, "popup-icon") : null, title,
    shown && one ? CAT_TITLE[one.cat] || one.cat : null, "item-cat"));
  // The weapon's or spell's type, in the game's words, beside the category.
  const type = shown && one && factsOf(one) && factsOf(one).type;
  if (type) parts[parts.length - 1].append(el("p", { class: "muted detail-sub item-type", textContent: type }));
  const source = el("p", { class: "muted item-source", textContent: sourceLine(e) });
  // A boss's reward leads to the boss.
  const boss = srcOf(e) === "boss" && shown && window.codexPlaces && window.codexPlaces.bossOf && window.codexPlaces.bossOf(e.flag);
  if (boss) {
    source.append(" ", el("button", { class: "link small boss-link", type: "button", textContent: "About the boss",
      onclick: later(() => window.codexPlaces.goTo(boss)) }));
  }
  parts.push(source, itemList(e), pickedLine(e));
  // What blocks it now (gates.js), areas far ahead included.
  if (window.codexGates) parts.push(window.codexGates.gateLines(e));
  if (home.dungeon) parts.push(el("p", { class: "muted", textContent: `In ${home.dungeon.d.name}` }));
  const onMaps = e.places.filter((p) => p.map || p.dungeon).length;
  if (onMaps > 1) {
    parts.push(el("p", { class: "muted small", textContent:
      `Shown in ${onMaps} places: the game puts it in one of them, depending on the state of the world. ` +
      "Picking it up in one marks all of them." }));
  }
  if (m) {
    // In a small dungeon (the popup stands at its entrance): the way
    // leads to where the item lies in there.
    // On a dungeon's plan (`m.inner`) the marker is at that spot.
    const dg = home.dungeon && home.dungeon.d;
    const at = dg && m.inner ? { inner: [m.x, m.y, m.h] }
      : dg && m.x === dg.x && m.y === dg.y ? e.places.find((q) => q.dungeon === dg.id && q.inner) : null;
    const to = at ? { x: at.inner[0], y: at.inner[1], h: at.inner[2], map: dg.map, dungeon: dg.id } : { x: m.x, y: m.y, h: m.h, map: m.map || shownMap };
    if (at && !m.inner) parts.push(el("p", { class: "muted small go-inside", textContent: "“Go here” leads through the entrance to it." }));
    parts.push(routeButtons({ name: shown ? entryTitle(e) : "Item", ...to, items: stopItems(e) }, "item"));
    const plan = dg && !m.inner && window.codexDungeon && window.codexDungeon.button(dg.id);
    if (plan) parts.push(el("p", { class: "dungeon-open-row" }, plan));
  }
  return el("div", { class: "item-popup-body detail-body" }, ...parts);
}

function openEntry(e, m) {
  fitPopup(itemPopup).setLatLng(ll(m.x, m.y)).setContent(entryBody(e, m)).openOn(map);
}

// The entry's full details in the item popup at `at` (`{ x, y, map }`),
// with a way back to the list it was opened from (a dungeon's, a
// boss's).
function showEntry(e, at, back) {
  fitPopup(itemPopup).setLatLng(ll(at.x, at.y)).setContent(entryBody(e, at, back)).openOn(map);
}

// One item that is no entry of the list (an equipped one, stage 36):
// `i` as the list's items (`t`, `id`, `name`, `ic`, `cat`; the name and
// icon may be missing: the game is asked), its details in the item popup
// at `at` (`{ x, y }`), with a way back.
function itemBody(i, back) {
  const parts = [];
  if (back) parts.push(backButton(back));
  const name = el("span", { class: "item-name", textContent: i.name || "An item" });
  parts.push(popupHead(iconEl(i.ic, 96, "popup-icon"), name, CAT_TITLE[i.cat] || null, "item-cat"));
  const f = factsOf(i);
  if (f && f.type) parts[parts.length - 1].append(el("p", { class: "muted detail-sub item-type", textContent: f.type }));
  const d = itemDetail(i);
  parts.push(el("div", { class: "item-one" }, ...(d.info ? [d.info] : []), ...d.rest));
  const body = el("div", { class: "item-popup-body detail-body single-item" }, ...parts);
  // The game's name and icon, when the page had none.
  if (!i.name || !i.ic) {
    window.codexDetails.fetchOne(i).then((v) => {
      if (!v || !body.isConnected) return;
      if (!i.name && v.name) name.textContent = v.name;
      const pic = !i.ic && v.icon && iconEl(v.icon, 96, "popup-icon");
      if (pic) body.querySelector(".detail-head").prepend(el("div", { class: "detail-pic" }, pic));
      window.codexDetails.refitPopup();
    });
  }
  return body;
}

function showItem(i, at, back) {
  fitPopup(itemPopup).setLatLng(ll(at.x, at.y)).setContent(itemBody(i, back)).openOn(map);
}

// One row of a list of entries (a dungeon's items, a boss's rewards): the
// icon, the names, picked up or not; a click opens the entry's details.
function entryRow(e, onOpen, flash) {
  const shown = namesShown(e);
  const li = el("li", { class: `${isPicked(e) ? "picked" : ""}${flash ? " flash" : ""}`.trim() });
  const row = el("button", { class: "link entry-row", type: "button", onclick: later(onOpen) });
  const icon = shown && iconEl(e.items[0].ic, 24, "list-icon");
  if (icon) row.append(icon);
  row.append(el("span", { class: "entry-row-name", textContent:
    `${isPicked(e) ? "✓ " : ""}${shown ? e.items.map(itemLabel).join(", ") : "Unknown item"}`
    + (shown && e.who && srcOf(e) !== "enemy" ? ` (${e.who})` : "") }));
  li.append(row);
  return li;
}

// A dungeon's popup: its items with their icons, each opening its full
// details; `found` (a search result) is listed whatever the filters say,
// and marked.
function openDungeon(dg, found) {
  const c = dungeonCounts(dg);
  if (found && !c.entries.includes(found)) c.entries.unshift(found);
  const at = { x: dg.d.x, y: dg.d.y, h: dg.d.h, map: dg.d.map };
  const back = { label: dg.d.name, go: () => openDungeon(dg, found) };
  const rows = c.entries.map((e) => entryRow(e, () => showEntry(e, at, back), e === found));
  const place = window.codexPlaces && window.codexPlaces.dungeonPlace && window.codexPlaces.dungeonPlace(dg.d.id);
  const parts = [
    popupHead(place ? window.codexPlaces.symbolEl(place) : null, dg.d.name, place ? window.codexPlaces.kindLine(place) : null),
    el("p", { class: "dungeon-count", textContent: `${c.total} items, ${c.picked} picked up`
      + (c.more ? `, ${c.more} gathered (not counted)` : "") }),
    el("ul", { class: "item-names dungeon-list with-icons" }, ...rows),
  ];
  if (place) {
    parts.push(el("button", { class: "link small dungeon-place", type: "button", textContent: "Bosses and graces of this place",
      onclick: later(() => window.codexPlaces.goTo(place)) }));
  }
  const plan = window.codexDungeon && window.codexDungeon.button(dg.d.id);
  if (plan) parts.push(el("p", { class: "dungeon-open-row" }, plan));
  parts.push(routeButtons({ name: dg.d.name, x: dg.d.x, y: dg.d.y, h: dg.d.h, map: shownMap }, "dungeon"));
  // Stage 53: its items, graces and bosses, in their best order.
  const S = window.codexSelect;
  const all = S && S.button(dg.d.name, [...dungeonCandidates(dg),
    ...(window.codexPlaces && window.codexPlaces.dungeonInside ? window.codexPlaces.dungeonInside(dg.d.id) : [])]);
  if (all) parts.push(el("p", { class: "add-all-row" }, all));
  fitPopup(itemPopup).setLatLng(ll(dg.d.x, dg.d.y)).setContent(el("div", { class: "item-popup-body detail-body" }, ...parts)).openOn(map);
}

// --- search -------------------------------------------------------------------------------

// Item, boss and NPC names matching the search; in spoiler-free mode only
// names already shown.
function matches(e) {
  const q = items.query;
  if (!q) return true;
  return namesShown(e) && (e.items.some((i) => i.name.toLowerCase().includes(q))
    || (!!e.who && e.who.toLowerCase().includes(q)));
}

// Every entry matching the search, on any map and in any category (the
// filters do not hide a result): `{ e, map, x, y, dungeon, noplace }`.
function searchResults() {
  const out = [];
  if (!items.file || !items.query) return out;
  for (const name of MAPS) {
    for (const m of items.markers[name]) {
      if (matches(m.e)) out.push({ ...m, map: name });
    }
  }
  for (const name of MAPS) {
    for (const dg of items.dungeons[name]) {
      for (const e of dg.entries) {
        if (matches(e)) out.push({ e, x: dg.d.x, y: dg.d.y, map: name, dungeon: dg });
      }
    }
  }
  for (const name of [...MAPS, "none"]) {
    for (const e of items.noplace[name] || []) {
      if (matches(e)) out.push({ e, map: name === "none" ? null : name, noplace: true });
    }
  }
  // Not picked up first, as that is what is looked for.
  return out.sort((a, b) => isPicked(a.e) - isPicked(b.e));
}

// One search result: icon, name, then map, category and state.
function resultRow(r) {
  const e = r.e;
  const where = r.noplace ? `${r.map ? MAP_TITLE[r.map] : "No map"} · place not known`
    : `${MAP_TITLE[r.map]}${r.dungeon ? ` · ${r.dungeon.d.name}` : ""}`;
  const cat = CAT_TITLE[e.items[0].cat] || e.items[0].cat;
  const icon = (namesShown(e) && iconEl(e.items[0].ic, 32, "result-icon"))
    || el("span", { class: "result-icon none", style: `border-color:${CAT_COLOR[e.items[0].cat] || CAT_COLOR.other}` });
  return el("li", { class: `result${isPicked(e) ? " picked" : ""}`, "data-flag": String(e.flag) },
    el("button", { class: "result-go", onclick: () => goTo(r),
      title: r.noplace ? "Show it in the list of quest rewards" : "Show it on the map" },
    icon,
    el("span", { class: "result-text" },
      el("span", { class: "result-name", textContent: `${entryTitle(e)}${e.who ? ` (${e.who})` : ""}` }),
      el("span", { class: "muted small result-where", textContent: `${where} · ${cat}` })),
    el("span", { class: `result-state${isPicked(e) ? " ok" : ""}`, textContent: !items.known ? "" : isPicked(e) ? "✓" : "",
      title: isPicked(e) ? "Picked up" : "" })));
}

// A place among the search results (from places.js): its map symbol,
// name, then map and kind; a click shows it on the map.
function placeRow(r) {
  r.symbol.classList.add("result-icon", "result-symbol");
  return el("li", { class: `result place-result${r.found ? " picked" : ""}`, "data-place": r.id },
    el("button", { class: "result-go", onclick: r.go, title: "Show this place on the map" },
      r.symbol,
      el("span", { class: "result-text" },
        el("span", { class: "result-name", textContent: r.name }),
        el("span", { class: "muted small result-where", textContent: r.where })),
      el("span", { class: `result-state${r.found ? " ok" : ""}`, textContent: r.found ? "✓" : "", title: r.found ? "Discovered" : "" })));
}

function goTo(r) {
  if (r.noplace) {
    // No marker: show it in the list of quest rewards.
    if (r.map && r.map !== shownMap) pickMap(r.map);
    else renderItemsPanel(true);
    const li = document.querySelector(`#items-noplace li[data-flag="${r.e.flag}"]`);
    if (li) {
      li.scrollIntoView({ block: "nearest" });
      li.classList.add("flash");
      setTimeout(() => li.classList.remove("flash"), 1500);
    }
    return;
  }
  followBox.checked = false;
  if (r.map !== shownMap) pickMap(r.map);
  map.setView(ll(r.x, r.y), Math.max(map.getZoom(), 1), { animate: false });
  if (r.dungeon && !r.e) openDungeon(r.dungeon);
  else if (r.dungeon) openDungeon(r.dungeon, r.e);
  else openEntry(r.e, r);
}

// --- panel ----------------------------------------------------------------------------------

function counts(entries) {
  const out = { total: 0, picked: 0, more: 0 };
  for (const e of entries) {
    if (!tracked(e)) { out.more++; continue; }
    out.total++;
    if (isPicked(e)) out.picked++;
  }
  return out;
}

// Entries whose home is map `name` (on the map or in its dungeons).
const entriesOf = (name) => (items.file && items.byMap[name]) || [];

// The panel is built only while it can be seen: a phone otherwise spends
// its first minute rebuilding it for every update the game sends. It is
// built when the Items tab or the panel opens.
const paneHidden = () => $("pane-items").hidden || document.body.classList.contains("panel-closed");
{
  const catchUp = new MutationObserver(() => { if (items.panelStale && !paneHidden()) renderItemsPanel(); });
  catchUp.observe($("pane-items"), { attributes: true, attributeFilter: ["hidden"] });
  catchUp.observe(document.body, { attributes: true, attributeFilter: ["class"] });
}

function renderItemsPanel(force = false) {
  const st = items.status;
  const state = $("items-state");
  const ready = !!items.file;
  state.className = "muted";
  if (st.state === "building") state.textContent = `Building the item list from your game files… ${st.total ? Math.round((100 * st.done) / st.total) : 0}%`;
  else if (st.state === "waiting") state.textContent = "The item list is built once the game has loaded (after the maps).";
  else if (st.state === "failed") { state.textContent = `The item list could not be built: ${st.error || "unknown error"}`; state.className = "bad"; }
  else if (st.state === "unsupported") { state.textContent = "Items need a supported game version (see the notice)."; state.className = "bad"; }
  else if (!ready) state.textContent = st.state === "ready" ? "Loading the item list…" : "No item list yet.";
  else state.textContent = `${items.file.entries.length} items from your game files` + (items.known ? "" : " · picked-up state not read yet (load a character)");
  $("pane-items").classList.toggle("no-icons", !items.icons);
  $("items-body").hidden = !ready;
  if (!ready) return;
  items.panelStale = paneHidden() && !force;
  if (items.panelStale) return;
  // Where this list's names and files come from (stage 22).
  $("items-mods").checked = items.followMods !== false;
  const from = st.texts === "game" ? "Names and texts: from the running game." : "Names and texts: from the game's text files.";
  $("items-mods-note").textContent = from + (st.mod_folders
    ? ` Mod folders loaded: ${st.mod_folders}` + (st.mod_files ? ` (${st.mod_files} map or script files of theirs are read).` : ".")
    : " No mod folders loaded.");

  // Per map, and the quest rewards tied to none.
  const unmapped = items.noplace.none || [];
  $("items-maps").replaceChildren(...MAPS.filter((n) => entriesOf(n).length).map((n) => {
    const c = counts(entriesOf(n).filter(passes));
    return el("li", { class: n === shownMap ? "here" : "" },
      el("button", { class: "link", textContent: MAP_TITLE[n], onclick: () => pickMap(n) }),
      el("span", { class: "count", textContent: countText(c) }));
  }), ...(unmapped.length ? [(() => {
    const c = counts(unmapped.filter(passes));
    return el("li", { "data-map": "none" }, el("span", { textContent: "Quest rewards on no map" }),
      el("span", { class: "count", textContent: `${c.picked} / ${c.total}` }));
  })()] : []));
  // Per source on the map shown (with the category filter), with its filter.
  const here = entriesOf(shownMap);
  $("items-srcs").replaceChildren(...SOURCES.filter((src) => src !== "map_fragment" || here.some((e) => srcOf(e) === src))
    .map((src) => {
      const c = counts(here.filter((e) => srcOf(e) === src && passesCats(e) && regrowOn(e)));
      const box = el("input", { type: "checkbox", checked: srcOn(src), "data-src": src,
        onchange: (ev) => { items.settings.srcs[src] = ev.target.checked; saveSettings(); redraw(); } });
      const swatch = RING_COLOR[src] ? `border:2px solid ${RING_COLOR[src]};background:transparent` : "background:#8a8272";
      return el("li", {},
        el("label", {}, box, el("span", { class: "swatch", style: swatch }), SOURCE_TITLE[src]),
        el("span", { class: "count", "data-src": src, textContent: countText(c) }));
    }));
  // Per category on the map shown (with the source filter), with its
  // filter, in groups that fold.
  const hidden = hiddenCats();
  // Every category's and group's count in one pass over the map's entries.
  const catCount = new Map();
  const groupCount = new Map();
  const groupsOfCat = new Map();
  for (const g of groupsOf(items.file)) for (const c of g.categories) (groupsOfCat.get(c) || groupsOfCat.set(c, []).get(c)).push(g.id);
  const add = (m, k, picked, counted) => {
    const c = m.get(k) || m.set(k, { total: 0, picked: 0, more: 0 }).get(k);
    if (!counted) c.more++;
    else c.total++;
    if (picked) c.picked++;
  };
  for (const e of here) {
    if (!srcOn(srcOf(e)) || !regrowOn(e)) continue;
    const picked = isPicked(e);
    const counted = tracked(e);
    const gs = new Set();
    for (const c of entryCats(e)) {
      add(catCount, c, picked, counted);
      for (const g of groupsOfCat.get(c) || []) gs.add(g);
    }
    for (const g of gs) add(groupCount, g, picked, counted);
  }
  const none = { total: 0, picked: 0, more: 0 };
  $("items-cats").replaceChildren(...groupsOf(items.file).map((g) => {
    const gc = groupCount.get(g.id) || none;
    const off = g.categories.filter((c) => hidden.has(c)).length;
    const rows = g.categories.map((cat) => {
      const c = catCount.get(cat) || none;
      const box = el("input", { type: "checkbox", checked: !hidden.has(cat), "data-cat": cat, id: `items-cat-${cat}`,
        onchange: (ev) => setHidden((h) => (ev.target.checked ? h.delete(cat) : h.add(cat))) });
      return el("li", { class: c.total || c.more ? "" : "empty", "data-cat": cat },
        el("label", {}, box, catMark(cat), el("span", { class: "cat-title", textContent: CAT_TITLE[cat] || cat })),
        el("span", { class: "count", "data-cat": cat, title: "picked up / on this map", textContent: countText(c) }));
    });
    const all = el("button", { class: "small link", textContent: off ? "show" : "hide", "data-group-toggle": g.id,
      title: off ? "Show every category of this group" : "Hide every category of this group",
      onclick: (ev) => {
        ev.preventDefault();
        setHidden((h) => g.categories.forEach((c) => (off ? h.delete(c) : h.add(c))));
      } });
    return el("details", { class: "items-group", "data-group": g.id, open: !items.settings.folded[g.id],
      ontoggle: (ev) => {
        if (ev.target.open === !items.settings.folded[g.id]) return;
        items.settings.folded[g.id] = !ev.target.open;
        saveSettings();
      } },
    el("summary", {},
      el("span", { class: "group-title", textContent: GROUP_TITLE[g.id] || "Categories" }),
      off ? el("span", { class: "muted small group-off", textContent: off === g.categories.length ? "hidden" : `${off} hidden` }) : "",
      all,
      el("span", { class: "count", "data-group": g.id, textContent: countText(gc) })),
    el("ul", { class: "items-list counts cats" }, ...rows));
  }));
  // Dungeons of the map shown.
  const dgs = (items.dungeons[shownMap] || []).map((dg) => ({ dg, c: dungeonCounts(dg) })).filter((x) => x.c.n);
  $("items-dungeons").replaceChildren(...dgs.map(({ dg, c }) => el("li", { class: c.total && c.picked === c.total ? "done" : "" },
    el("button", { class: "link", textContent: dg.d.name, onclick: () => goTo({ map: shownMap, x: dg.d.x, y: dg.d.y, dungeon: dg }) }),
    el("span", { class: "count", textContent: countText(c) }))));
  $("items-dungeons-title").hidden = !dgs.length;
  const loose = (items.loose || []).filter((dg) => dungeonCounts(dg).n);
  $("items-loose").hidden = !loose.length;
  // The areas' counts and the merchants (merchants.js).
  if (window.codexMerchants) window.codexMerchants.panel();
  $("items-loose").textContent = loose.length
    ? `No entrance found in the game files for: ${loose.map((dg) => `${dg.d.name} (${dungeonCounts(dg).picked}/${dungeonCounts(dg).total})`).join(", ")}.`
    : "";
  // Quest rewards without a place: this map's, then those on no map.
  const gone = (e) => isPicked(e) && items.settings.found === "hide";
  const np = [...(items.noplace[shownMap] || []).map((e) => [e, MAP_TITLE[shownMap]]),
    ...unmapped.map((e) => [e, "no map"])].filter(([e]) => passes(e) && !gone(e));
  $("items-noplace").replaceChildren(...np.map(([e, where]) => el("li", { class: isPicked(e) ? "picked" : "", "data-flag": String(e.flag) },
    el("span", { textContent: `${isPicked(e) ? "✓ " : ""}${namesShown(e) ? e.items.map(itemLabel).join(", ") : "Unknown item"}`
      + (namesShown(e) && e.who ? ` (${e.who})` : "") }),
    el("span", { class: "count", textContent: where }))));
  $("items-noplace-title").hidden = !np.length;
  $("items-noplace-note").hidden = !np.length;
  // Search results.
  // The search also looks through the places (stage 14b), if there are any.
  const results = searchResults();
  const found = items.query && window.codexPlaces && window.codexPlaces.search ? window.codexPlaces.search(items.query) : [];
  const rows = results.slice(0, SEARCH_MAX).map(resultRow);
  if (found.length) {
    rows.push(el("li", { class: "result-divider", textContent: `Places (${found.length})` }),
      ...found.slice(0, PLACES_MAX).map(placeRow));
  }
  // And through the merchants and their wares (stage 24a).
  const sold = items.query && window.codexMerchants ? window.codexMerchants.searchRows(items.query) : { rows: [], n: 0 };
  rows.push(...sold.rows);
  $("items-results").replaceChildren(...rows);
  $("items-results").hidden = !rows.length;
  $("items-results-note").hidden = !items.query;
  const n = [`${results.length}${found.length || sold.n ? " items" : ""}`, found.length ? `${found.length} places` : "",
    sold.n ? `${sold.n} at merchants` : ""].filter(Boolean).join(", ").replace(/, ([^,]*)$/, " and $1");
  $("items-results-note").textContent = !items.query ? ""
    : results.length > SEARCH_MAX ? `${n} found on all maps, the first ${SEARCH_MAX} items shown`
      : results.length || found.length || sold.n ? `${n} found on all maps`
        : items.settings.spoiler ? "None found (spoiler-free mode finds only items picked up)" : "None found";
}

$("items-mods").addEventListener("change", (e) => setFollowMods(e.target.checked));
$("items-show").checked = items.settings.show;
$("items-show").addEventListener("change", (e) => { items.settings.show = e.target.checked; saveSettings(); redraw(); });
$("items-spoiler").checked = items.settings.spoiler;
$("items-spoiler").addEventListener("change", (e) => {
  items.settings.spoiler = e.target.checked;
  saveSettings();
  map.closePopup();
  redraw();
});
$("items-regrow").checked = items.settings.regrow;
$("items-regrow").addEventListener("change", (e) => { items.settings.regrow = e.target.checked; saveSettings(); redraw(); });
$("items-hide-found").checked = items.settings.found === "hide";
$("items-hide-found").addEventListener("change", (e) => {
  items.settings.found = e.target.checked ? "hide" : "fade";
  saveSettings();
  redraw();
});
$("items-search").addEventListener("input", (e) => {
  items.query = e.target.value.trim().toLowerCase();
  redraw();
});
$("items-cats-all").addEventListener("click", () => setHidden((h) => h.clear()));
$("items-cats-none").addEventListener("click", () => setHidden((h) => {
  for (const c of (items.file || { categories: [] }).categories) h.add(c);
}));
$("items-srcs-all").addEventListener("click", () => {
  const all = SOURCES.every(srcOn);
  for (const s of SOURCES) items.settings.srcs[s] = !all;
  saveSettings();
  redraw();
});

// Moving the map changes only which markers are drawn.
map.on("zoomend moveend", () => { if (items.file && items.settings.show && !stillDrawn()) redraw(false); });
hooks.shown.push(redraw);
hooks.items.push(onStatus);
hooks.picked.push(onPicked);
hooks.open.push(fetchItems);
if (options.get("items") === "1") showTab("items");
fetchItems();

// For the page test.
// A waypoint on a dungeon's entrance or an item (their Go here or Add to
// route) opens its popup; places come first (places.js).
waypointFinders.push((w) => {
  if (!items.file) return null;
  const at = (q) => Math.abs(q.x - w.x) <= 0.5 && Math.abs(q.y - w.y) <= 0.5;
  const dg = (items.dungeons[mapOf(w)] || []).find((g) => at(g.d));
  if (dg) return () => openDungeon(dg);
  const m = (items.markers[mapOf(w)] || []).find(at);
  return m ? () => openEntry(m.e, { ...m, map: mapOf(w) }) : null;
});

window.codexItems = { items, itemLayer, redraw, ItemMarker, renderItemsPanel, isPicked, namesShown, tracked, counts, countText, dungeonCounts, entryRow, showEntry, showItem, itemBody, iconEl, popupHead, textOf, wikiUrl, english,
  candidateOf, candidatesIn, dungeonCandidates, dungeonAll, areaAll };
