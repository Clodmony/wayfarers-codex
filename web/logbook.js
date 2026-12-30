// Wayfarer’s Codex page: the logbook (stage 33b), its data and behaviour.
// Everything about the player and the run on one page, opened from the
// header's Logbook button (or the address `#logbook`); its drawing is
// logbook-view.js, which shows only what `lbModel` below makes ready, so
// a new look is that file and logbook.css. Here: reading the server's
// logbook (docs/logbook-api.md): `/api/logbook` (the overview, also pushed
// on the event stream as `logbook`), its events (paged, newest first, all
// kept) and the trail per map; the settings and "forget"; the timeline's
// filter and the journey markers' kinds (kept in the browser); on the
// map, the walked trail and the journey markers (small, only zoomed in),
// switched in the layers box too; opening and closing the view, and a
// click on an event that shows its place on the map.
//
// Only what the player did is recorded, so spoiler-free mode has nothing
// to hide here. Text from the server is always set as text.
//
// Uses `map`, `$`, `hooks`, `ll`, `shownMap`, `pickMap`, `followBox`,
// `mapsInfo`, `MAPS`, `MAP_TITLE` from app.js, `api`, `enqueue`, `toast`,
// `el` from plan.js and `items` from items.js.
"use strict";

const logbook = {
  state: "loading", // loading, ok, none (no logbook from the server), error
  overview: null,
  events: [], // every event known, newest first
  more: true, // the server has older events than `events`
  complete: false, // `events` reaches back to the start
  trail: {}, // map → { pieces, last }
  open: false,
  shown: 50, // timeline rows shown
  heatMap: "overworld",
};

// The kinds of event, in the order of the filters: a label, the line of
// the timeline and a small drawing (identity is never colour alone).
const LB_KINDS = {
  death: { label: "Deaths", color: "#ff8f80", svg: '<path d="M3 3l6 6M9 3 3 9" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>' },
  boss: { label: "Bosses", color: "#e5bb8d", svg: '<path d="M1.5 9.5h9l-.8-6-2.2 2.4L6 2 4.5 5.9 2.3 3.5z" fill="currentColor"/>' },
  grace: { label: "Graces lit", color: "#f4d27c", svg: '<path d="M6 .8 7.3 4.7 11.2 6 7.3 7.3 6 11.2 4.7 7.3.8 6l3.9-1.3z" fill="currentColor"/>' },
  pickup: { label: "Picked up", color: "#9bd8d1", svg: '<circle cx="6" cy="6" r="3" fill="currentColor"/>' },
  dungeon: { label: "Dungeons", color: "#c0aef0", svg: '<path d="M2.5 11V6a3.5 3.5 0 0 1 7 0v5z" fill="currentColor"/>' },
  level: { label: "Level ups", color: "#a7d8b2", svg: '<path d="M6 1.5 10.5 10h-9z" fill="currentColor"/>' },
  quest: { label: "Quest steps", color: "#eeaacb", svg: '<path d="M6 1 11 6 6 11 1 6z" fill="currentColor"/>' },
  travel: { label: "Fast travel", color: "#94c6f2", svg: '<path d="M2 10 9.5 2.5M5 2h5v5" stroke="currentColor" stroke-width="1.8" fill="none" stroke-linecap="round"/>' },
  map: { label: "Map changes", color: "#c3cdd0", svg: '<path d="M4 1.5v9M1.8 3.7 4 1.5l2.2 2.2M8 10.5v-9M5.8 8.3 8 10.5l2.2-2.2" stroke="currentColor" stroke-width="1.5" fill="none"/>' },
  waypoint: { label: "Waypoints", color: "#7fd1c7", svg: '<path d="M3 11.5V1.5h6.5L8 4l1.5 2.5H3" stroke="currentColor" stroke-width="1.4" fill="currentColor" fill-opacity=".5"/>' },
  route: { label: "Routes made", color: "#dccba9", svg: '<path d="M1.5 10.5C5 9.5 3.5 3 10.5 1.5" stroke="currentColor" stroke-width="1.8" fill="none" stroke-dasharray="2.2 1.6"/>' },
  door: { label: "Doors opened", color: "#d9a066", svg: '<path d="M3 11V1.5h6V11M1.5 11h9M7 6.3h.6" stroke="currentColor" stroke-width="1.4" fill="none" stroke-linecap="round"/>' },
  lift: { label: "Lift rides", color: "#b8c4ff", svg: '<path d="M2 11V1M10 11V1M4 6h4M4.6 3.4 6 2l1.4 1.4M4.6 8.6 6 10l1.4-1.4" stroke="currentColor" stroke-width="1.3" fill="none" stroke-linecap="round"/>' },
};
const LB_KIND_LIST = Object.keys(LB_KINDS);
// Journey markers shown on the map at first: not the pickups (the items
// layer shows them), routes and map changes (they would clutter).
const JOURNEY_FIRST = ["death", "boss", "grace", "dungeon", "level", "quest", "door", "lift"];
// Markers only from this zoom on (2 m a pixel).
const JOURNEY_ZOOM = -1;
const ATTRS = ["vigor", "mind", "endurance", "strength", "dexterity", "intelligence", "faith", "arcane"];

const lbStore = {
  get(key, fallback) { try { const v = JSON.parse(localStorage.getItem(key)); return v ?? fallback; } catch { return fallback; } },
  set(key, v) { try { localStorage.setItem(key, JSON.stringify(v)); } catch { /* private mode */ } },
};
const lbFilter = new Set(lbStore.get("wayfarers-codex.logbook-kinds", LB_KIND_LIST).filter((k) => LB_KINDS[k]));
// All kinds kept by a version before doors and lifts: still all.
if (lbFilter.size === LB_KIND_LIST.length - 2 && !lbFilter.has("door") && !lbFilter.has("lift")) ["door", "lift"].forEach((k) => lbFilter.add(k));
const journeyKinds = new Set(lbStore.get("wayfarers-codex.journey-kinds", JOURNEY_FIRST).filter((k) => LB_KINDS[k]));

// --- formats ---------------------------------------------------------------------------

const DASH = "—";
const lbNum = (v) => (v == null ? DASH : Math.round(v).toLocaleString("en-GB"));
function lbHours(s) {
  if (s == null) return DASH;
  return `${Math.floor(s / 3600)}h ${String(Math.floor((s % 3600) / 60)).padStart(2, "0")}m`;
}
const lbKm = (m) => (m == null ? DASH : `${(m / 1000).toFixed(1)} km`);
const lbPct = (v) => (v == null ? DASH : `${v.toFixed(1)}%`);
const lbDay = (t) => new Date(t).toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long", year: "numeric" });
const lbDate = (t) => new Date(t).toLocaleDateString("en-GB", { day: "numeric", month: "short" });
const lbClock = clockText;
const lbWhen = (t) => `${lbDate(t)}, ${lbClock(t)}`;
function lbGlyph(kind, cls = "lb-glyph") {
  const k = LB_KINDS[kind] || LB_KINDS.map;
  const s = document.createElement("span");
  s.className = `${cls} lb-k-${kind}`;
  s.style.color = k.color;
  s.setAttribute("aria-hidden", "true");
  s.innerHTML = `<svg viewBox="0 0 12 12" width="12" height="12">${k.svg}</svg>`; // constants only
  return s;
}

// An event's title, in a line (text only).
function lbText(e) {
  const what = e.what || "";
  switch (e.kind) {
    case "death": return e.by ? `Died to ${e.by}` : "Died";
    case "pickup": return `Picked up ${what || "an item"}`;
    case "boss": return `Defeated ${what || "a boss"}`;
    case "grace": return `Lit ${what || "a Site of Grace"}`;
    case "waypoint": return `Reached ${what || "a waypoint"}`;
    case "route": return `Made the route ${e.route || what}`.trim();
    case "map": return `Entered the ${MAP_TITLE[e.map] || what || "another"} map`;
    case "dungeon": return `Entered ${what || "a dungeon"}`;
    // The event's own place is where they landed, `what` the grace there.
    case "travel": return `Fast travel to ${e.to || what || e.region || "another place"}`;
    case "level": return e.level != null ? `Reached level ${e.level}` : "Levelled up";
    case "door": return `Opened ${what || "a door"}`;
    case "lift": return `Rode a lift${what ? ` ${what}` : ""}`;
    // `what` is the step's text (an older shape had it in `step`).
    case "quest": return what || (typeof e.step === "string" ? e.step : "") || "A quest step";
    default: return what || (LB_KINDS[e.kind] || {}).label || e.kind;
  }
}
// The line under it: the kind, the region, and what the kind adds.
function lbDetail(e) {
  const bits = [(LB_KINDS[e.kind] || {}).label || e.kind, e.region || "Region unknown"];
  if (e.kind === "death" && !e.by) bits.push("Cause unknown");
  if (e.kind === "travel") {
    const from = e.from && typeof e.from === "object" ? e.from.region || MAP_TITLE[e.from.map] : e.from;
    bits.push(`From ${from || "an unknown place"}`);
  }
  if (e.kind === "quest") bits.push(`${e.quest || "Quest unknown"}${typeof e.step === "number" ? ` · Step ${e.step}` : ""}`);
  if ((e.kind === "route" || e.kind === "waypoint") && e.route) bits.push(e.route);
  return bits.join(" · ");
}
const hasPoint = (e) => !!e.map && Number.isFinite(e.x) && Number.isFinite(e.y);
const lbKey = (e) => `${e.t}|${e.kind}|${e.id ?? ""}|${e.what ?? ""}`;

// An equipped item: its lot type and id (what its details are asked
// with), its name (the server's, else the item list's, else `Item #id`)
// and its icon id and list item when the item list knows it. A weapon's
// id carries its upgrade (+1) and affinity (+100): the list is asked for
// the id, then without them.
const EQUIP_LOT = { right: 2, left: 2, arrows: 2, bolts: 2, armour: 3, talismans: 4 };
function equipItem(id, slot) {
  const c = logbook.overview && logbook.overview.character;
  const t = EQUIP_LOT[slot];
  let known = null;
  const f = typeof items === "object" && items.file;
  if (f && f.entries) {
    if (!equipItem.index || equipItem.index.file !== f) {
      const m = new Map();
      for (const e of f.entries) for (const i of e.items) if (!m.has(`${i.t}:${i.id}`)) m.set(`${i.t}:${i.id}`, i);
      for (const s of f.shops || []) for (const w of s.wares || []) if (!m.has(`${w.t}:${w.id}`)) m.set(`${w.t}:${w.id}`, w);
      equipItem.index = { file: f, m };
    }
    for (const k of t === 2 ? [id, id - (id % 100), id - (id % 10000)] : [id]) {
      known = equipItem.index.m.get(`${t}:${k}`);
      if (known) break;
    }
  }
  const given = c && c.equipment_names && c.equipment_names[String(id)];
  const up = t === 2 && id % 100 ? ` +${id % 100}` : "";
  const name = given || (known ? `${known.name}${known.id !== id ? up : ""}` : `Item #${id}`);
  const icons = c && c.equipment_icons;
  const ic = (icons && icons[String(id)]) || (known && known.ic) || 0;
  return { t, id, name, ic, cat: known ? known.cat : null, known };
}

// --- the model: what the view shows, ready to draw --------------------------------------------
//
// The view (logbook-view.js) draws only from these, so a new look is a
// new view file and stylesheet; the numbers, their words and their order
// stay here (and the page test checks them here). Words and formats
// follow the approved design: a dash for
// what is not read yet (never a zero), times in this device's time zone.

const lbModel = {
  ready: () => lbActive(),
  // Why there is nothing to show, or null: { kind, title, text }.
  empty() {
    if (lbModel.ready()) return null;
    if (logbook.state === "ok" && logbook.overview && !logbook.overview.character) {
      return { kind: "nochar", title: "No character loaded", text: "Load a character in the game to see their logbook here.",
        note: "Each character has their own record, trail and settings." };
    }
    if (logbook.state === "loading") return { kind: "loading", title: "Loading this character's logbook…", text: "" };
    if (logbook.state === "none") {
      return { kind: "none", title: "No logbook from the game", text: "The game has not sent a logbook. It is written while you play with this version of the mod, per character." };
    }
    return { kind: "error", title: "The logbook could not be read", text: `${logbook.error || "No answer"}. It comes back when the game answers again.` };
  },
  // The quiet line under the title.
  note() {
    const ov = logbook.overview;
    const ready = lbModel.ready();
    const rec = ready && !!settings().record;
    return {
      pill: ready ? (rec ? "Recording" : "Recording paused") : "Waiting for a character",
      on: rec,
      since: ready ? `Since ${ov.since_unix_ms == null ? "unknown" : lbDate(ov.since_unix_ms)}` : "Your previous characters stay on this PC",
      live: logbook.disconnected ? "Disconnected · showing last received values" : "Live character · Save totals + recorded journey · Local times",
      problem: ov && ov.problem ? "The logbook could not read or write one of its files; what is shown may be incomplete." : "",
    };
  },
  hero() {
    const c = logbook.overview.character;
    const ng = c.ng_cycle;
    return {
      name: c.name || "Unnamed Tarnished",
      journey: ng == null ? "Journey unknown" : `Journey ${ng + 1} · ${ng ? `NG+${ng}` : "First journey"}`,
      level: lbNum(c.level),
      runes: lbNum(c.runes_held),
    };
  },
  // The six key totals, the distances and the explored share per map.
  totals() {
    const t = logbook.overview.totals || {};
    return {
      stats: [
        { id: "play_seconds", label: "Play time", value: lbHours(t.play_seconds) },
        { id: "deaths", label: "Deaths recorded", value: lbNum(t.deaths) },
        { id: "bosses_defeated", label: "Bosses defeated", value: lbNum(t.bosses_defeated) },
        { id: "graces_lit", label: "Graces lit", value: lbNum(t.graces_lit) },
        { id: "items_picked", label: "Items picked up", value: lbNum(t.items_picked) },
        { id: "quests_done", label: "Quests completed", value: lbNum(t.quests_done) },
      ],
      walked: lbKm(t.walked_m),
      ridden: lbKm(t.ridden_m),
      explored: MAPS.filter((m) => !(mapsInfo[m] && mapsInfo[m].state === "absent")).map((m) => {
        const v = (t.explored_pct || {})[m];
        return { map: m, title: MAP_TITLE[m], pct: v == null ? null : Math.min(100, Math.max(0, v)), text: lbPct(v) };
      }),
    };
  },
  attributes() {
    const a = logbook.overview.character.attributes;
    if (!a) return null; // not read yet
    return ATTRS.map((k) => ({ key: k, name: k[0].toUpperCase() + k.slice(1), value: lbNum(a[k]) }));
  },
  // The equipment in groups (arrows and bolts when the server gives
  // them); a group is null when not read yet, empty when nothing is
  // equipped. Each item: its lot type and id (for its details), name,
  // icon id when known.
  equipment() {
    const c = logbook.overview.character;
    const eq = c.equipment;
    const groups = [["right", "Right hand"], ["left", "Left hand"], ["arrows", "Arrows"], ["bolts", "Bolts"], ["armour", "Armour"], ["talismans", "Talismans"]];
    return groups.filter(([k]) => !["arrows", "bolts"].includes(k) || (eq && eq[k])).map(([k, label]) => {
      const ids = eq ? eq[k] : null;
      return { slot: k, label, items: ids == null ? null : ids.filter((v) => v != null).map((id) => equipItem(id, k)) };
    });
  },
  // The character card (stage 52): the same items by their place on a
  // figure, or null when not read yet. Armour: head, chest, arms, legs
  // (by the server's places; a record from before them, by the armour
  // ids' own places). Each hand: its weapons in slot order, the one held
  // marked; bare hands are a place of their own, when they are all there
  // is or are what is held. Talismans: four places.
  figure() {
    const eq = logbook.overview.character.equipment;
    if (!eq) return null;
    const item = (id, slot, held) => (id == null ? null : { ...equipItem(id, slot), held: !!held });
    const piece = (i) => (eq.armour_slots ? eq.armour_slots[i] : eq.armour.find((id) => Math.floor(id / 100) % 10 === i)) ?? null;
    const hand = (slot, label, heldId) => {
      const ids = eq[slot];
      const at = heldId == null ? -1 : ids.indexOf(heldId);
      const tiles = ids.map((id, n) => ({ item: item(id, slot, n === at), held: n === at }));
      const bare = heldId != null && at < 0;
      if (bare || !tiles.length) tiles.push({ item: null, held: bare });
      return { slot, label, tiles };
    };
    return {
      right: hand("right", "Right hand", eq.held_right),
      left: hand("left", "Left hand", eq.held_left),
      armour: [["head", "Head", "No helm"], ["chest", "Chest", "No chest armour"], ["arms", "Arms", "No gauntlets"], ["legs", "Legs", "No greaves"]]
        .map(([slot, label, empty], i) => ({ slot, label, empty, item: item(piece(i), "armour") })),
      talismans: [0, 1, 2, 3].map((i) => item(eq.talismans[i] ?? null, "talismans")),
    };
  },
  // `metric`: play_seconds, deaths or items_picked; the most first.
  regions(metric = "play_seconds") {
    const rows = (logbook.overview.regions || []).slice().sort((p, q) => (q[metric] ?? -1) - (p[metric] ?? -1));
    return rows.map((r) => ({ name: r.region || "Region unknown", time: lbHours(r.play_seconds), deaths: lbNum(r.deaths),
      kills: lbNum(r.kills), bosses: lbNum(r.bosses_defeated), graces: lbNum(r.graces_lit), items: lbNum(r.items_picked) }));
  },
  // Normal enemies defeated (stage 35): the total, the kinds (`sort`:
  // count, the most first, or name), whether counting is on. A kind with
  // no name (neither the game's nor the mod's table) is "Unknown enemy"
  // with its model (c4300). Critters (harmless animals, stage 37) apart:
  // their total, kinds and whether they are counted.
  kills(sort = "count") {
    const t = logbook.overview.totals || {};
    const all = (logbook.overview.kills || []).filter((k) => k && k.count > 0);
    const list = all.filter((k) => !k.critter);
    const critters = all.filter((k) => k.critter);
    const name = (k) => k.name || "Unknown enemy";
    const model = (k) => (k.npc_name_id == null && k.model ? k.model : "");
    list.sort(sort === "name" ? (p, q) => name(p).localeCompare(name(q)) || model(p).localeCompare(model(q)) || q.count - p.count
      : (p, q) => q.count - p.count || name(p).localeCompare(name(q)) || model(p).localeCompare(model(q)));
    const order = sort === "name" ? (p, q) => name(p).localeCompare(name(q)) || q.count - p.count
      : (p, q) => q.count - p.count || name(p).localeCompare(name(q));
    critters.sort(order);
    const most = Math.max(1, ...list.map((k) => k.count));
    const key = (k) => k.npc_name_id != null ? `n${k.npc_name_id}` : `${k.critter ? "c" : "e"}|${name(k)}|${model(k)}|${(k.npc_param_ids || []).join(",")}`;
    const regions = (k) => Object.entries(k.regions || {}).sort((p, q) => q[1] - p[1] || p[0].localeCompare(q[0])).map(([r, n]) => `${r} ${lbNum(n)}`).join(" · ");
    const s = settings();
    return {
      total: lbNum(t.kills),
      on: !!s.kills,
      kinds: list.length,
      rows: list.map((k) => ({ key: key(k), name: name(k), model: model(k), count: lbNum(k.count), share: k.count / most, regions: regions(k) })),
      critters: {
        // An older mod without the setting counts them.
        total: lbNum(t.critters ?? critters.reduce((n, k) => n + k.count, 0)),
        on: !!s.kills && s.critters !== false,
        rows: critters.map((k) => ({ key: key(k), name: name(k), count: lbNum(k.count), regions: regions(k) })),
      },
    };
  },
  // In the server's order (recorded, newest first; then those defeated
  // before recording).
  bosses() {
    return (logbook.overview.bosses || []).map((b) => {
      const before = b.tries == null && b.deaths_to_it == null && b.defeated_unix_ms == null;
      const won = b.defeated_unix_ms != null;
      return {
        id: b.boss, name: b.name || b.boss, state: before ? "before" : won ? "won" : "open",
        tries: lbNum(b.tries), triesWord: b.tries === 1 ? "try" : "tries",
        status: before ? "Defeated before recording" : won ? `Defeated ${lbDate(b.defeated_unix_ms)}` : "Not yet defeated",
        deaths: before ? "Attempts unavailable" : `${lbNum(b.deaths_to_it)} ${b.deaths_to_it === 1 ? "death" : "deaths"}`,
        event: logbook.events.find((e) => e.kind === "boss" && (e.id === b.boss || e.what === b.name) && hasPoint(e)) || null,
      };
    });
  },
  // The two series on true calendar time.
  series() {
    const se = logbook.overview.series || {};
    return { level: (se.level || []).filter((p) => p && p[1] != null), deaths: (se.deaths_per_hour || []).filter((p) => p && p[1] != null),
      since: logbook.overview.since_unix_ms == null ? "at an unknown time" : `${lbDate(logbook.overview.since_unix_ms)} · ${lbClock(logbook.overview.since_unix_ms)}` };
  },
  // Recorded deaths by region, the most first.
  deathsByRegion() {
    const rows = (logbook.overview.regions || []).slice().sort((p, q) => (q.deaths ?? -1) - (p.deaths ?? -1));
    const most = Math.max(1, ...rows.map((r) => r.deaths ?? 0));
    return rows.map((r) => ({ name: r.region || "Region unknown", value: lbNum(r.deaths), share: r.deaths == null ? 0 : r.deaths / most }));
  },
  // The deaths with a place, and how many per map.
  deaths() {
    const list = logbook.events.filter((e) => e.kind === "death" && hasPoint(e));
    const per = {};
    for (const d of list) per[d.map] = (per[d.map] || 0) + 1;
    return { list, per };
  },
  // The timeline: the kinds (with counts), the rows of the kinds picked
  // (as many as are shown), whether older ones can be shown.
  timeline() {
    const counts = {};
    for (const e of logbook.events) counts[e.kind] = (counts[e.kind] || 0) + 1;
    const list = logbook.events.filter((e) => lbFilter.has(e.kind));
    const rows = list.slice(0, logbook.shown).map((e) => ({ event: e, key: lbKey(e), kind: e.kind, day: lbDay(e.t), title: lbText(e),
      detail: lbDetail(e), clock: lbClock(e.t), iso: new Date(e.t).toISOString(), onMap: hasPoint(e) }));
    return {
      counts,
      kinds: LB_KIND_LIST.map((k) => ({ kind: k, label: LB_KINDS[k].label, count: counts[k] || 0, on: lbFilter.has(k) })),
      rows,
      shown: `${rows.length} ${rows.length === 1 ? "event" : "events"} shown · Local times`,
      more: list.length > logbook.shown || (!logbook.complete && logbook.more),
      empty: list.length ? null : !logbook.events.length
        ? (logbook.complete || !logbook.more ? { title: "Your story starts here", text: "Deaths, discoveries and milestones appear as you play.", reset: false }
          : { title: "Reading the journey…", text: "", reset: false })
        : { title: "No events match these filters", text: "Choose another kind, or show all events.", reset: true },
    };
  },
  journey() {
    return { kinds: LB_KIND_LIST.map((k) => ({ kind: k, label: LB_KINDS[k].label, on: journeyKinds.has(k) })) };
  },
  characterName() {
    const c = logbook.overview && logbook.overview.character;
    return c ? c.name || "this character" : "this character";
  },
};

// The view registers its drawing here (logbook-view.js): all() the whole
// view, events() what the events change, timeline(), settings(),
// focus(event) to show one event's row, resize(), mode(mode) when the way
// it is read changed, shows(section) whether the panel beside the map has it.
// note() the quiet line (connection, recording), escape() true when it
// closed something of its own.
const logbookView = { all() {}, events() {}, timeline() {}, settings() {}, focus() {}, resize() {}, note() {}, escape: () => false, mode() {}, shows: () => false };

// Timeline filter and journey kinds, kept in this browser.
function setFilter(kinds) {
  lbFilter.clear();
  kinds.forEach((k) => lbFilter.add(k));
  lbStore.set("wayfarers-codex.logbook-kinds", kinds);
  logbook.shown = 50;
  logbookView.timeline();
}
function toggleFilter(kind) {
  const s = new Set(lbFilter);
  if (s.has(kind)) s.delete(kind); else s.add(kind);
  setFilter([...s]);
}
function setJourneyKinds(kinds) {
  journeyKinds.clear();
  kinds.forEach((k) => journeyKinds.add(k));
  lbStore.set("wayfarers-codex.journey-kinds", kinds);
  logbookView.settings();
  drawJourney();
}
function toggleJourneyKind(kind, on) {
  if (on) journeyKinds.add(kind); else journeyKinds.delete(kind);
  lbStore.set("wayfarers-codex.journey-kinds", [...journeyKinds]);
  drawJourney();
}
function showMore() { logbook.shown += 50; logbookView.timeline(); }

// --- server --------------------------------------------------------------------------------

async function lbGet(path) {
  const res = await fetch(path, { cache: "no-store" });
  if (res.status === 404) { const e = new Error("no logbook"); e.status = 404; throw e; }
  if (!res.ok) throw new Error(`${res.status} ${res.statusText}`);
  return res.json();
}

async function loadOverview() {
  try {
    setOverview(await lbGet("/api/logbook"));
  } catch (e) {
    logbook.state = e.status === 404 ? "none" : "error";
    logbook.error = e.message;
    logbookView.all();
    syncLayersRows();
  }
}

function setOverview(ov) {
  const before = logbook.overview;
  logbook.overview = ov;
  logbook.state = "ok";
  const tot = (o) => (o && o.totals ? [o.totals.deaths, o.totals.items_picked, o.totals.bosses_defeated, o.totals.graces_lit] : null);
  const key = before && before.character ? before.character.key : null;
  const now = ov && ov.character ? ov.character.key : null;
  // Another character, or counts went down (forgotten): read all again.
  const reset = !before || key !== now || (tot(before) || []).some((v, i) => v != null && (tot(ov)[i] ?? 0) < v);
  if (reset) { logbook.events = []; logbook.more = true; logbook.complete = false; logbook.trail = {}; }
  // The same character's next overview is a live update.
  logbookView.all(!!before && !reset);
  syncLayersRows();
  // Asked only when the count or the newest time differ from what the
  // page has (an overview without them: always, as before).
  const have = logbook.events;
  const known = !reset && ov.events_count !== undefined && have.length === ov.events_count
    && (have.length ? have[0].t : null) === (ov.events_newest ?? null);
  if (!known) enqueueEvents(reset ? "all" : "new");
  loadTrail();
}

// Events: all of them once (paged), then the new ones on each change.
let lbEventsBusy = null;
function enqueueEvents(how) {
  lbEventsBusy = (lbEventsBusy || Promise.resolve()).then(() => (how === "all" ? loadAllEvents() : loadNewEvents())).catch((e) => {
    if (e.status !== 404) console.warn("logbook events:", e.message);
  });
  return lbEventsBusy;
}
// A late answer for another character is dropped.
const lbCharKey = () => (logbook.overview && logbook.overview.character ? logbook.overview.character.key : null);
async function loadAllEvents() {
  const key = lbCharKey();
  const list = [];
  let from = null;
  for (let page = 0; page < 200; page++) {
    const q = `/api/logbook/events?limit=500${from != null ? `&from=${from}` : ""}`;
    const r = await lbGet(q);
    const evs = r.events || [];
    list.push(...evs);
    if (!r.more || !evs.length) { logbook.more = false; break; }
    from = evs[evs.length - 1].t;
  }
  if (key !== lbCharKey()) return;
  logbook.events = list;
  logbook.complete = !logbook.more;
  eventsChanged();
}
async function loadNewEvents() {
  if (!logbook.events.length) return loadAllEvents();
  const key = lbCharKey();
  const known = new Set(logbook.events.slice(0, 500).map(lbKey));
  const newest = logbook.events[0].t;
  const fresh = [];
  let from = null;
  for (let page = 0; page < 20; page++) {
    const r = await lbGet(`/api/logbook/events?limit=200${from != null ? `&from=${from}` : ""}`);
    const evs = r.events || [];
    let reached = false;
    for (const e of evs) {
      if (e.t < newest) { reached = true; break; }
      if (!known.has(lbKey(e))) fresh.push(e);
    }
    if (reached || !r.more || !evs.length) break;
    from = evs[evs.length - 1].t;
  }
  if (!fresh.length || key !== lbCharKey()) return;
  logbook.events = fresh.concat(logbook.events);
  eventsChanged();
}
function eventsChanged() {
  logbookView.events();
  drawJourney();
}

// The trail of the shown map: all of it once, then what was added.
let lbTrailAt = 0;
let lbTrailTimer = null;
const lbTrailBusy = {};
async function loadTrail(force) {
  if (!lbActive()) { drawTrailLayer(); return; }
  const name = shownMap;
  const have = logbook.trail[name];
  // At most every 10 s while new points come.
  if (have && !force && Date.now() - lbTrailAt < 10000) {
    clearTimeout(lbTrailTimer);
    lbTrailTimer = setTimeout(() => loadTrail(true), 10000 - (Date.now() - lbTrailAt));
    return;
  }
  // One read at a time per map; a call meanwhile reads again after it.
  if (lbTrailBusy[name]) { lbTrailBusy[name].again = true; return; }
  lbTrailBusy[name] = { again: false };
  lbTrailAt = Date.now();
  // A trail forgotten or another character's meanwhile is another object:
  // an answer for the old one is dropped.
  const mine = logbook.trail;
  try {
    const q = `/api/logbook/trail?map=${encodeURIComponent(name)}${have && have.last != null ? `&since=${have.last}` : ""}`;
    const r = await lbGet(q);
    if (mine === logbook.trail) {
      const t = logbook.trail[name] || { pieces: [], last: null };
      for (const piece of r.pieces || []) {
        if (!piece.length) continue;
        // The first new point continues the last piece when it is close.
        const lastPiece = t.pieces[t.pieces.length - 1];
        const end = lastPiece && lastPiece[lastPiece.length - 1];
        const [t0, x0, y0] = piece[0];
        if (end && t0 - end[0] < 60000 && Math.hypot(x0 - end[1], y0 - end[2]) < 50) lastPiece.push(...piece);
        else t.pieces.push(piece.slice());
        t.last = Math.max(t.last ?? 0, piece[piece.length - 1][0]);
      }
      logbook.trail[name] = t;
    }
  } catch (e) {
    if (e.status !== 404) console.warn("logbook trail:", e.message);
  }
  const again = lbTrailBusy[name].again;
  delete lbTrailBusy[name];
  drawTrailLayer();
  if (again) loadTrail(true);
}

const settings = () => (logbook.overview && logbook.overview.settings) || { record: false, trail: false, journey: false, kills: false, critters: false, walk: false };
// A logbook with a character: the map's switches and the actions work.
const lbActive = () => logbook.state === "ok" && !!logbook.overview && !!logbook.overview.character;

function setSetting(name, value) {
  if (!logbook.overview) return;
  const s = { ...settings(), [name]: value };
  logbook.overview.settings = s;
  logbookView.settings();
  syncLayersRows();
  drawTrailLayer();
  drawJourney();
  if (name === "trail" && value) loadTrail(true);
  enqueue(async () => {
    let r;
    try { r = await api("POST", "/api/logbook/settings", s); } catch (e) { await loadOverview(); throw e; }
    if (r && typeof r === "object") {
      const back = r.settings || r;
      if (["record", "trail", "journey"].every((k) => typeof back[k] === "boolean")) {
        logbook.overview.settings = { record: back.record, trail: back.trail, journey: back.journey,
          kills: typeof back.kills === "boolean" ? back.kills : s.kills,
          critters: typeof back.critters === "boolean" ? back.critters : s.critters,
          walk: typeof back.walk === "boolean" ? back.walk : s.walk };
      }
    }
    logbookView.settings();
    syncLayersRows();
    drawTrailLayer();
    drawJourney();
  });
}

function forget(what) {
  enqueue(async () => {
    const r = await api("POST", "/api/logbook/forget", { what });
    if (what !== "journey") { logbook.trail = {}; clearTrail(); drawTrailLayer(); window.codexWalkRecord?.clear(); }
    if (what !== "trail") { logbook.events = []; logbook.more = true; logbook.complete = false; eventsChanged(); }
    toast({ trail: "Forgot the walked trail of this character.", journey: "Forgot the journey of this character.",
      all: "Forgot this character's whole logbook." }[what]);
    // The answer is the overview (stage 33a); else read it.
    if (r && typeof r === "object" && r.format) setOverview(r); else await loadOverview();
  });
}

// --- the map: the walked trail and the journey markers ------------------------------------

map.createPane("journey").style.zIndex = 590; // under waypoints and markers (600)
const journeyLayer = L.layerGroup();

// The walked trail is the page's own trail line (app.js): its past comes
// from here, the trail setting switches it (no logbook: shown as before).
function drawTrailLayer() {
  setTrailShown(!lbActive() || !!settings().trail);
  for (const [name, t] of Object.entries(logbook.trail)) {
    if (t.drawn !== t.pieces.length + ":" + t.last) { t.drawn = t.pieces.length + ":" + t.last; setTrailPast(name, t.pieces); }
  }
}

const journeyIcons = {};
function journeyIcon(kind) {
  if (!journeyIcons[kind]) {
    const k = LB_KINDS[kind] || LB_KINDS.map;
    journeyIcons[kind] = L.divIcon({ className: "journey-marker", iconSize: [16, 16], iconAnchor: [8, 8],
      html: `<span class="jm lb-k-${kind}" style="color:${k.color}"><svg viewBox="0 0 12 12" width="10" height="10">${k.svg}</svg></span>` });
  }
  return journeyIcons[kind];
}

// Only the markers in view (and a little around), at most 1500.
function drawJourney() {
  journeyLayer.clearLayers();
  const on = lbActive() && settings().journey && map.getZoom() >= JOURNEY_ZOOM;
  if (!on) { journeyLayer.remove(); return; }
  if (!map.hasLayer(journeyLayer)) journeyLayer.addTo(map);
  const b = map.getBounds().pad(0.3);
  let n = 0;
  for (const e of logbook.events) {
    if (n >= 1500) break;
    if (!journeyKinds.has(e.kind) || e.map !== shownMap || !hasPoint(e)) continue;
    const at = ll(e.x, e.y);
    if (!b.contains(at)) continue;
    const m = L.marker(at, { icon: journeyIcon(e.kind), pane: "journey", keyboard: false, title: lbText(e) });
    m.on("click", () => eventPopup(e, false));
    journeyLayer.addLayer(m);
    n++;
  }
}
map.on("zoomend moveend", () => drawJourney());

// An event's popup on the map: from the logbook it leads back there (to
// the same row), from a journey marker into it.
function eventPopup(e, fromLogbook) {
  const body = el("div", { class: "lb-pop" },
    el("span", { class: "eyebrow", textContent: fromLogbook ? "FROM YOUR LOGBOOK" : "YOUR JOURNEY" }),
    el("div", { class: "lb-pop-head" }, lbGlyph(e.kind), el("strong", { textContent: lbText(e) })),
    el("div", { class: "muted small", textContent: lbDetail(e) }),
    el("div", { class: "muted small", textContent: `${lbWhen(e.t)} · ${MAP_TITLE[e.map] || e.map}` }),
    el("button", { class: "small lb-pop-open", textContent: fromLogbook ? "← Return to logbook" : "Show in the logbook",
      onclick: () => { map.closePopup(); openLogbook(e); } }));
  L.popup({ offset: [0, -6], className: "lb-popup" }).setLatLng(ll(e.x, e.y)).setContent(body).openOn(map);
}

// A ring that fades at an event shown from the logbook.
let lbRing = null;
function showOnMap(e) {
  // The logbook's own window has no map.
  if (LOGBOOK_WINDOW || !hasPoint(e)) return;
  closeLogbook();
  followBox.checked = false;
  if (shownMap !== e.map) pickMap(e.map);
  map.setView(ll(e.x, e.y), Math.max(map.getZoom(), 0), { animate: false });
  if (lbRing) lbRing.remove();
  lbRing = L.circleMarker(ll(e.x, e.y), { radius: 18, color: "#f4d27c", weight: 3, fill: false, interactive: false, className: "lb-ring", pane: "journey" }).addTo(map);
  clearTimeout(showOnMap.timer);
  showOnMap.timer = setTimeout(() => { if (lbRing) lbRing.remove(); lbRing = null; }, 6000);
  // A spot of the heat map is no event: a ring only.
  if (!e.spot) eventPopup(e, true);
  logbook.lastShown = e;
}

// The layers box's two rows (layers.js): on, set and watch.
const lbWatchers = [];
function lbLayer(name) {
  return {
    on: () => lbActive() && !!settings()[name],
    set: (v) => { if (lbActive() && settings()[name] !== v) setSetting(name, v); },
    watch: (fn) => lbWatchers.push(fn),
  };
}
function syncLayersRows() {
  for (const id of ["trail", "ways", "journey"]) {
    const box = $(`layers-${id}`);
    if (box) box.closest("label").hidden = !lbActive();
  }
  lbWatchers.forEach((f) => f());
}

// --- the view ---------------------------------------------------------------------------------

const lbView = $("logbook");

// Three ways to read it (stage 52): the full view over the map, a panel
// beside the map (split view), and a window of its own (app.js's
// LOGBOOK_WINDOW). `logbook.open` while one of them is up.
const SPLIT_KEY = "wayfarers-codex.split";
// The panel's width: at first, at least; and what the map keeps.
const SPLIT = { first: 420, min: 300, map: 320, step: 20 };
const split = { on: false, side: "right", width: SPLIT.first, ...lbStore.get(SPLIT_KEY, {}) };
const saveSplit = () => lbStore.set(SPLIT_KEY, split);
// Narrower windows (phones) have no room beside the map.
const splitRoom = matchMedia("(min-width: 1000px)");
const lbDivider = $("lb-divider");
const lbScroll = {}; // where each way was read to
logbook.mode = null; // "full", "side" or "window"
// What shows while the full view is not up.
const lbRestMode = () => (LOGBOOK_WINDOW ? "window" : split.on && splitRoom.matches ? "side" : null);

function setLbMode(mode) {
  const before = logbook.mode;
  if (before === mode) return;
  if (before) lbScroll[before] = lbView.scrollTop;
  logbook.mode = mode;
  logbook.open = !!mode;
  // Closed, the rows an event opened from the map asked for go.
  if (!mode) logbook.shown = 50;
  lbView.hidden = !mode;
  lbView.dataset.mode = mode || "";
  document.body.classList.toggle("lb-viewing", mode === "full");
  document.body.classList.toggle("lb-split", mode === "side");
  $("logbook-open").setAttribute("aria-expanded", String(mode === "full"));
  $("logbook-close").textContent = mode === "side" ? "Close panel" : "Back to map";
  layoutSplit();
  logbookView.mode(mode);
  if (mode) {
    logbookView.all();
    // Where the reader was: the scroll, filters and rows shown stay.
    lbView.scrollTop = lbScroll[mode] || 0;
  }
  map.invalidateSize({ pan: false });
}

// The panel's side and width, within what the window leaves (the map's
// own panel keeps its room).
const splitMax = () => Math.max(SPLIT.min, lbView.parentElement.clientWidth - $("panel").offsetWidth - lbDivider.offsetWidth - SPLIT.map);
const splitClamp = (w) => Math.round(Math.min(splitMax(), Math.max(SPLIT.min, w)));
function layoutSplit() {
  const on = logbook.mode === "side";
  lbDivider.hidden = !on;
  document.body.classList.toggle("lb-split-left", split.side === "left");
  $("lb-split-toggle").setAttribute("aria-pressed", String(split.on));
  if (!on) { lbView.style.width = ""; return; }
  const w = splitClamp(split.width);
  lbView.style.width = `${w}px`;
  lbDivider.setAttribute("aria-valuemin", SPLIT.min);
  lbDivider.setAttribute("aria-valuemax", splitMax());
  lbDivider.setAttribute("aria-valuenow", w);
  lbDivider.setAttribute("aria-valuetext", `${w} pixels`);
}
function setSplitWidth(w) {
  split.width = splitClamp(w);
  layoutSplit();
}
// Switching it on from the full view shows the panel; off, it goes.
function setSplit(on) {
  split.on = on;
  saveSplit();
  if (logbook.mode === "full" && on) closeLogbook();
  else if (logbook.mode !== "full") setLbMode(lbRestMode());
  layoutSplit();
}

function openLogbook(focusEvent) {
  // A window of its own has only itself; the panel shows an event where
  // it lists the journey.
  const here = logbook.mode === "window" || (logbook.mode === "side" && focusEvent && logbookView.shows("timeline"));
  if (!here && logbook.mode !== "full") {
    setLbMode("full");
    if (location.hash !== "#logbook") history.pushState(null, "", "#logbook");
    if (!focusEvent) ($("logbook-title") || $("logbook-close")).focus({ preventScroll: true });
  }
  if (focusEvent) {
    // Shows that event in the timeline (all kinds of it, enough rows).
    if (!lbFilter.has(focusEvent.kind)) { lbFilter.add(focusEvent.kind); lbStore.set("wayfarers-codex.logbook-kinds", [...lbFilter]); }
    const list = logbook.events.filter((e) => lbFilter.has(e.kind));
    const i = list.findIndex((e) => lbKey(e) === lbKey(focusEvent));
    if (i >= logbook.shown) logbook.shown = i + 20;
    logbookView.timeline();
    logbookView.focus(focusEvent);
  }
}
// Leaves the full view (the panel beside the map stays, or comes back).
function closeLogbook() {
  if (logbook.mode !== "full") return;
  const hadFocus = lbView.contains(document.activeElement) || document.activeElement === document.body;
  setLbMode(lbRestMode());
  if (location.hash === "#logbook") history.replaceState(null, "", location.pathname + location.search);
  if (hadFocus) $("logbook-open").focus({ preventScroll: true });
}
function openLogbookWindow() {
  const address = `${location.pathname}#logbook-window`;
  const w = window.open(address, "wayfarers-codex-logbook", "popup,width=560,height=900");
  if (w) w.focus();
  else toast(`The browser kept the window from opening. Its address: ${location.origin}${address}`);
}
$("logbook-open").addEventListener("click", () => (logbook.mode === "full" ? closeLogbook() : openLogbook()));
$("logbook-close").addEventListener("click", () => {
  if (logbook.mode !== "side") return closeLogbook();
  setSplit(false);
  $("lb-split-toggle").focus({ preventScroll: true });
});
$("lb-split-toggle").addEventListener("click", () => setSplit(logbook.mode === "full" ? true : !split.on));
$("lb-full").addEventListener("click", () => openLogbook());
$("lb-window").addEventListener("click", openLogbookWindow);
$("lb-swap").addEventListener("click", () => {
  split.side = split.side === "right" ? "left" : "right";
  saveSplit();
  layoutSplit();
});
// The divider: dragged, or moved with the keys (towards the map widens).
lbDivider.addEventListener("pointerdown", (e) => {
  if (e.button) return;
  e.preventDefault();
  lbDivider.focus({ preventScroll: true });
  lbDivider.setPointerCapture(e.pointerId);
  const from = e.clientX, width = lbView.getBoundingClientRect().width;
  const move = (ev) => setSplitWidth(width + (split.side === "right" ? from - ev.clientX : ev.clientX - from));
  lbDivider.addEventListener("pointermove", move);
  lbDivider.addEventListener("lostpointercapture", () => { lbDivider.removeEventListener("pointermove", move); saveSplit(); }, { once: true });
});
lbDivider.addEventListener("keydown", (e) => {
  const wider = split.side === "right" ? "ArrowLeft" : "ArrowRight";
  const step = SPLIT.step * (e.shiftKey ? 4 : 1);
  const now = lbView.getBoundingClientRect().width;
  const to = e.key === "Home" ? SPLIT.min : e.key === "End" ? splitMax()
    : e.key === wider ? now + step : ["ArrowLeft", "ArrowRight"].includes(e.key) ? now - step : null;
  if (to == null) return;
  e.preventDefault();
  setSplitWidth(to);
  saveSplit();
});
lbDivider.addEventListener("dblclick", () => { setSplitWidth(SPLIT.first); saveSplit(); });
// The window or the map's panel changed size: the panel fits again.
const lbRoom = new ResizeObserver(() => { if (logbook.mode === "side") layoutSplit(); });
lbRoom.observe(lbView.parentElement);
lbRoom.observe($("panel"));
splitRoom.addEventListener("change", () => { if (logbook.mode !== "full") setLbMode(lbRestMode()); });
// Once the view is there to draw (logbook-view.js).
function lbStart() {
  setLbMode(lbRestMode());
  layoutSplit();
  if (!LOGBOOK_WINDOW && location.hash === "#logbook") openLogbook();
}

window.addEventListener("hashchange", () => {
  // The logbook's own window is another page: typed here, it is loaded.
  if ((location.hash === "#logbook-window") !== LOGBOOK_WINDOW) location.reload();
  else if (location.hash === "#logbook") openLogbook();
  else closeLogbook();
});
window.addEventListener("popstate", () => { if (location.hash !== "#logbook") closeLogbook(); });
// Escape: a dialog closes itself, the Sections editor first, then the full
// view. Beside the map only what is typed in the panel is its own.
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || !logbook.open || e.defaultPrevented || lbView.querySelector("dialog[open]")) return;
  const full = logbook.mode === "full";
  if (!full && !lbView.contains(e.target)) return;
  if (!logbookView.escape()) {
    if (!full) return;
    closeLogbook();
  }
  // Handled: the map's layers box and panel leave this Escape alone.
  e.preventDefault();
});
// The map's own controls close the full view.
for (const n of MAPS) $(`maptab-${n}`).addEventListener("click", closeLogbook);
$("panel-toggle").addEventListener("click", closeLogbook);

// --- live --------------------------------------------------------------------------------------------

// The event stream's `logbook`: the overview (at most once a second).
hooks.logbook.push((ov) => {
  if (ov && typeof ov === "object" && ov.format) setOverview(ov);
  else loadOverview();
});
hooks.open.push(() => loadOverview());
// The connection: a lost stream says the values are the last received.
new MutationObserver(() => {
  const off = $("status").classList.contains("pill-bad");
  if (off !== !!logbook.disconnected) { logbook.disconnected = off; logbookView.note(); }
}).observe($("status"), { attributes: true, attributeFilter: ["class"] });
hooks.shown.push(() => { drawTrailLayer(); drawJourney(); if (!logbook.trail[shownMap]) loadTrail(true); });
// A new item list: the equipment's names.
hooks.items.push(() => { if (logbook.open) setTimeout(() => logbookView.all(), 500); });
let lbResize = null;
new ResizeObserver(() => { clearTimeout(lbResize); lbResize = setTimeout(() => { if (logbook.open) logbookView.resize(); }, 200); }).observe(lbView);

// The stream may have opened before this script ran: read it now too.
loadOverview();

// For the page test.
window.codexLogbook = { logbook, active: lbActive, model: lbModel, LB_KINDS, lbFilter, journeyKinds, journeyLayer, layer: lbLayer, open: openLogbook, close: closeLogbook, split, setSplit, showOnMap, JOURNEY_ZOOM, equipItem };
