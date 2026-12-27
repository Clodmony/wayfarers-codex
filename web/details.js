// Wayfarer’s Codex page: the details of items and bosses (stage 19). The
// facts come from the game's own params, read by the DLL into
// `details.json` beside the item list and served at /api/details: weapon
// and armour numbers, spell and skill costs, what a material is for, a
// boss's health and resistances. This file loads them and builds the small
// boxes the popups of items.js and places.js show; the words are the
// game's own where it has them (`labels`), English otherwise.
//
// An item the file does not know (starting gear, things bought or
// crafted, an upgraded or infused weapon the list has not) is asked of
// /api/details/item (stage 36): the same facts, with its name, texts and
// icon, from the game's params in the DLL. `details.one` keeps the answers.
"use strict";

const details = { file: null, loading: null, one: new Map() };

// English for what the game's menus have no word for (or a file built
// without the game's menu texts).
const DETAIL_WORDS = {
  weight: "Weight", attack: "Attack Power", guard: "Guarded Damage Negation", requires: "Attributes Required",
  scaling: "Attribute Scaling", passive: "Passive Effects", effect: "Item Effect", negation: "Damage Negation",
  resistance: "Resistance", type: "Armament Type", spell_type: "Spell Type", affinity: "Attack Affinity",
  skill: "Skill", physical: "Physical", magic: "Magic", fire: "Fire", lightning: "Lightning", holy: "Holy",
  strike: "VS Strike", slash: "VS Slash", pierce: "VS Pierce", critical: "Critical", guard_boost: "Guard Boost",
  fp_cost: "FP Cost", hp_cost: "HP Cost", slots: "Slots Used", str: "Str", dex: "Dex", int: "Int", fai: "Fai",
  arc: "Arc", immunity: "Immunity", robustness: "Robustness", focus: "Focus", vitality: "Vitality", poise: "Poise",
  held: "No. Held", stored: "Stored", consumable: "Consumable", reusable: "Reusable", hp: "HP", stamina: "Stamina",
  // Never in the game's menus as single words:
  stamina_cost: "Stamina Cost", upgrade: "Upgrade", crafts: "Used to craft", made_from: "Crafted from",
  fits: "Fits", poison: "Poison", rot: "Scarlet Rot", bleed: "Blood Loss", frost: "Frostbite", sleep: "Sleep",
  madness: "Madness",
};
const ATTACK = ["physical", "magic", "fire", "lightning", "holy"];
const NEGATION = ["physical", "strike", "slash", "pierce", "magic", "fire", "lightning", "holy"];
const ATTRIBUTES = ["str", "dex", "int", "fai", "arc"];
const ARMOUR_RESIST = ["immunity", "robustness", "focus", "vitality"];
const STATUS = ["poison", "rot", "bleed", "frost", "sleep", "madness"];
// A boss "resists" a damage type from this absorption on (in percent).
const BOSS_RESISTS_FROM = 20;
// Texts are cut after this many lines (details.css: line-clamp).
const FOLD_LINES = 4;
// Lists longer than this are folded ("more").
const DETAIL_LIST_MAX = 6;

const word = (key) => (details.file && details.file.labels && details.file.labels[key]) || DETAIL_WORDS[key] || key;
const num = (v) => (Number.isInteger(v) ? String(v) : v.toFixed(1));
const fileFactsOf = (i) => (details.file && details.file.items && details.file.items[`${i.t}:${i.id}`]) || null;
// What /api/details/item said of an item (null: not asked, not yet, or
// the game has no such item).
const oneOf = (i) => { const x = i && details.one.get(`${i.t}:${i.id}`); return (x && x.v) || null; };
const factsOf = (i) => fileFactsOf(i) || ((o) => (o && o.k ? o : null))(oneOf(i));
// Whether an item is one to ask the game about: the details file is there
// (the game's data was read: the DLL answers single items from the same
// build), it does not know the item, and the item was not asked yet.
const asksGame = (i) => !!i && !!details.file && Number.isInteger(i.id) && i.t != null && !fileFactsOf(i)
  && !details.one.has(`${i.t}:${i.id}`);

// Asks the game about one item; resolves to its answer, or null. A server
// not ready (503) or not answering is asked again next time.
function fetchOne(i) {
  const k = `${i.t}:${i.id}`;
  let x = details.one.get(k);
  if (!x) {
    x = { v: null };
    x.p = fetch(`/api/details/item?t=${encodeURIComponent(i.t)}&id=${encodeURIComponent(i.id)}`, { cache: "no-store" })
      .then((res) => {
        if (res.ok) return res.json();
        if (res.status === 404) return null;
        throw new Error(`${res.status}`);
      })
      .then((v) => { x.v = v && typeof v === "object" ? v : null; return x.v; })
      .catch(() => { details.one.delete(k); return null; });
    details.one.set(k, x);
  }
  return x.p;
}
const bossFactsOf = (flags) => {
  const all = (details.file && details.file.bosses) || {};
  for (const f of flags) if (all[f]) return all[f];
  return null;
};

// Loads the details of build `build`; the popups show the game's text
// alone until they are there, and if anything fails.
async function loadDetails(build) {
  if (details.loading === build || (details.file && details.file.build === build)) return;
  details.loading = build;
  try {
    const res = await fetch(`/api/details?b=${encodeURIComponent(build)}`, { cache: "no-store" });
    if (!res.ok) throw new Error(`${res.status}`);
    const file = await res.json();
    if (details.loading !== build) return;
    details.file = file;
  } catch {
    if (details.loading === build) details.loading = null; // tried again on the next status
  }
}

function dropDetails() {
  details.file = null;
  details.loading = null;
  details.one.clear();
}

// A popup taller than the map scrolls inside itself; opening a folded text
// or list lays the popup out again, so it grows on the map, not off it.
// Phones: the popup is a sheet at the bottom of the screen instead, from
// under the map's corner controls (they stay where they are, usable) to
// the bottom, with a large close button; a tap on the map closes it too.
const SHEET_MEDIA = matchMedia("(max-width: 700px)");
const sheetHost = document.createElement("div");
sheetHost.className = "leaflet-container sheet-host";
document.body.append(sheetHost);
map.createPane("detailSheet", sheetHost);

// How far the next-waypoint bar, or the note that the player is on another
// map, reaches down into the map (0 when both are hidden).
function barDepth() {
  const top = map.getContainer().getBoundingClientRect().top;
  const depth = (id) => {
    const e = $(id);
    return !e || e.hidden ? 0 : Math.max(0, Math.round(e.getBoundingClientRect().bottom - top));
  };
  return Math.max(62, depth("where"));
}
// A small popup (a waypoint's, a spot's, a marker's) pans clear of the bar.
function clearOfBar(popup) {
  popup.options.autoPanPaddingTopLeft = [5, barDepth() + 6];
  popup.options.autoPanPaddingBottomRight = [5, 16];
  return popup;
}

function fitPopup(popup) {
  const sheet = SHEET_MEDIA.matches;
  // A popup already open keeps its place (the next opening moves it).
  if (!popup.isOpen()) popup.options.pane = sheet ? "detailSheet" : "popupPane";
  popup.options.autoPan = !sheet;
  if (sheet) {
    const vh = window.innerHeight;
    const below = (sel) => { const e = document.querySelector(sel); return e ? e.getBoundingClientRect().bottom : 0; };
    // Under the zoom, Locate, Route and Layers buttons; at least 40 % of
    // the screen for the sheet.
    const top = Math.round(Math.min(Math.max(below(".map-tools"), below(".leaflet-top.leaflet-right")) + 8, vh * 0.6));
    document.documentElement.style.setProperty("--sheet-top", `${top}px`);
    // Less the sheet's head (the close button), its bottom margin and border.
    popup.options.maxHeight = Math.max(160, vh - top - 44 - 16 - 2);
    return popup;
  }
  const size = map.getSize();
  // Under the next-waypoint bar (stage 20: it lay over the popup's top).
  const bar = barDepth();
  popup.options.maxHeight = Math.max(220, size.y - 60 - bar);
  // Clear of the map's corner controls where there is room beside them.
  const wide = size.x >= 700;
  const layers = wide && document.querySelector(".leaflet-top.leaflet-right");
  popup.options.autoPanPaddingTopLeft = [wide ? 112 : 6, bar + 6];
  popup.options.autoPanPaddingBottomRight = [layers ? layers.offsetWidth + 12 : 6, 6];
  return popup;
}
// A tall popup of a place by the map's edge (a fight of five in the north
// of the underground map, stage 24b): the map pans no further than its
// bounds, so the popup's top would lie outside the map. It is shortened
// to the room between its place and the bounds' edge; its content scrolls.
const POPUP_MIN_HEIGHT = 160;
// The popup's tip, margins and frame around its content, in pixels.
const POPUP_CHROME = 70;
function trimPopup(p) {
  const bounds = map.options.maxBounds;
  if (!p || !p.isOpen() || !bounds || SHEET_MEDIA.matches) return;
  const room = map.project(p.getLatLng()).y - map.project(bounds.getNorthWest()).y;
  const height = Math.max(POPUP_MIN_HEIGHT, Math.floor(room - barDepth() - 6 - POPUP_CHROME));
  if (height >= (p.options.maxHeight || 0)) return;
  // As Leaflet lays out a popup taller than its `maxHeight`, but without
  // its `update()`: that would stop the map's pan to the popup half-way.
  const content = p.getElement().querySelector(".leaflet-popup-content");
  p.options.maxHeight = height;
  if (!content || content.offsetHeight <= height) return;
  content.style.height = `${height}px`;
  content.classList.add("leaflet-popup-scrolled");
}
map.on("popupopen", (e) => {
  map.getContainer().classList.toggle("detail-open", !!e.popup.getElement().querySelector(".detail-body"));
  if (e.popup.getElement().querySelector(".detail-body")) trimPopup(e.popup);
});
map.on("popupclose", () => map.getContainer().classList.remove("detail-open"));
// The map's bounds change with the map shown, after the popup opened.
map.on("moveend", () => {
  const p = map._popup;
  if (p && p.isOpen() && p.getElement().querySelector(".detail-body")) trimPopup(p);
});
// The next-waypoint bar steps aside while a popup is open and comes back when
// it closes, or grows a line then: the place just looked at must not end up
// under it. Until the map is moved by hand, it glides up clear of the bar.
const LEFT_MS = 10000;
let leftPlace = null;
function clearOfHud() {
  const hud = $("hud");
  if (!leftPlace || hud.hidden || followBox.checked || SHEET_MEDIA.matches) return;
  if (Date.now() > leftPlace.until) { leftPlace = null; return; }
  const b = hud.getBoundingClientRect(), m = map.getContainer().getBoundingClientRect();
  if (!b.height) return; // still aside
  const c = map.latLngToContainerPoint(leftPlace.at), x = m.left + c.x, y = m.top + c.y;
  if (x < b.left - 12 || x > b.right + 12 || y < b.top - 12 || y > m.bottom) return;
  map.panBy([0, Math.ceil(y - b.top + 24)]);
}
map.on("popupclose", (e) => { leftPlace = { at: e.popup.getLatLng(), until: Date.now() + LEFT_MS }; });
map.on("popupopen dragstart zoomstart", () => { leftPlace = null; });
new ResizeObserver(clearOfHud).observe($("hud"));
function refitPopup() {
  const p = map._popup;
  if (!p || !p.isOpen()) return;
  const box = p.getElement().querySelector(".leaflet-popup-content");
  const top = box.scrollTop;
  fitPopup(p).update();
  box.scrollTop = top;
  trimPopup(p);
}
document.addEventListener("click", (e) => {
  if (e.target.closest && e.target.closest(".leaflet-popup .fold-more")) setTimeout(refitPopup, 0);
});
document.addEventListener("toggle", (e) => {
  if (e.target.closest && e.target.closest(".leaflet-popup")) refitPopup();
}, true);

// For a button inside a popup that opens another popup or replaces this
// one's content: after the click has run its course. Leaflet tells a click
// in a popup from a click on the map by the clicked element's ancestors;
// replaced during the click, the element has none and the map would close
// the popup just opened.
const later = (fn) => () => setTimeout(fn, 0);

// --- the boxes ------------------------------------------------------------------------

// One box of the grid: a heading and its values, `[label, value]` pairs
// side by side (`wide`: the box takes the whole row).
function statBox(title, pairs, { wide = false, cls = "" } = {}) {
  if (!pairs.length) return null;
  return el("div", { class: `stat-box${wide ? " wide" : ""} ${cls}`.trim() },
    el("div", { class: "stat-title", textContent: title }),
    el("dl", { class: "stat-pairs" }, ...pairs.flatMap(([k, v, mark]) => [
      el("dt", { textContent: k }),
      el("dd", { class: mark || "", textContent: v }),
    ])));
}

// A box holding one value (weight, poise, a cost).
function statOne(title, value, cls = "") {
  return el("div", { class: `stat-box one ${cls}`.trim() },
    el("div", { class: "stat-title", textContent: title }),
    el("div", { class: "stat-value", textContent: value }));
}

// A long text, cut after a few lines with "more" to open it.
function foldText(text, cls = "") {
  const p = el("p", { class: `fold-text ${cls}`.trim(), textContent: text });
  if (text.length < 200 && text.split("\n").length <= FOLD_LINES) return p;
  p.classList.add("folded");
  const more = el("button", { class: "link small fold-more", type: "button", textContent: "more", "aria-expanded": "false",
    onclick: () => {
      const open = p.classList.toggle("folded");
      more.textContent = open ? "more" : "less";
      more.setAttribute("aria-expanded", String(!open));
    } });
  return el("div", { class: "fold" }, p, more);
}

// A list of names, cut after `DETAIL_LIST_MAX` with "more".
function foldNames(title, names) {
  const box = el("div", { class: "stat-box wide stat-names" }, el("div", { class: "stat-title", textContent: title }));
  const text = (n) => names.slice(0, n).join(", ");
  const p = el("p", { textContent: text(DETAIL_LIST_MAX) });
  box.append(p);
  if (names.length > DETAIL_LIST_MAX) {
    const rest = names.length - DETAIL_LIST_MAX;
    const more = el("button", { class: "link small fold-more", type: "button", textContent: `and ${rest} more`, "aria-expanded": "false",
      onclick: () => {
        const open = more.getAttribute("aria-expanded") === "true";
        p.textContent = text(open ? DETAIL_LIST_MAX : names.length);
        more.textContent = open ? `and ${rest} more` : "less";
        more.setAttribute("aria-expanded", String(!open));
      } });
    box.append(more);
  }
  return box;
}

const skillOf = (id) => (details.file && details.file.skills && details.file.skills[id])
  || [...details.one.values()].map((x) => x.v && x.v.skills && x.v.skills[id]).find(Boolean) || null;

// A weapon's or Ash of War's skill: its name, cost and the game's text.
function skillBox(id, fixed) {
  const s = skillOf(id);
  if (!s) return null;
  const box = el("div", { class: "stat-box wide skill-box" },
    el("div", { class: "stat-title", textContent: word("skill") }),
    el("div", { class: "skill-name" }, s.name, fixed ? el("span", { class: "muted small", textContent: " (cannot be replaced)" }) : ""));
  const [use, light, heavy] = s.fp || [];
  if (use || light || heavy) {
    const follow = light || heavy ? ` (${light || 0} / ${heavy || 0})` : "";
    box.append(el("div", { class: "skill-cost muted small", textContent: `${word("fp_cost")} ${use || 0}${follow}` }));
  }
  if (s.text) box.append(foldText(s.text, "muted small skill-text"));
  return box;
}

const pairs = (keys, values, show = (v) => v) => keys
  .map((k, n) => [word(k), values[n]])
  .filter(([, v]) => v !== 0 && v !== "" && v != null)
  .map(([k, v]) => [k, show(v)]);

// The facts of an item as boxes; null if the game has none for it.
function factsBoxes(i, inList = false) {
  const f = factsOf(i);
  if (!f) return null;
  const out = [];
  const add = (b) => { if (b) out.push(b); };
  const line = [];
  // (The type is in the popup's head; in a list of several items, here.)
  if (f.type && inList) line.push(f.type);
  if (f.aff && f.k === "weapon") line.push(`${word("affinity")}: ${f.aff}`);
  if (f.level) line.push(`+${f.level}`);
  if (line.length) add(el("p", { class: "facts-line", textContent: line.join(" · ") }));

  switch (f.k) {
    case "weapon": {
      const atk = pairs(ATTACK, f.atk || []);
      if (f.crit != null) atk.push([word("critical"), f.crit]);
      add(statBox(word("attack"), atk));
      // A shield's reason to be: what it blocks.
      if (i.cat === "shields" && f.grd) {
        const g = pairs(ATTACK, f.grd, num);
        if (f.boost != null) g.push([word("guard_boost"), f.boost]);
        add(statBox(word("guard"), g));
      }
      add(statBox(word("scaling"), pairs(ATTRIBUTES, f.scl || [])));
      add(statBox(word("requires"), pairs(ATTRIBUTES, f.req || [])));
      add(el("div", { class: "stat-stack" },
        f.wgt != null ? statOne(word("weight"), num(f.wgt)) : "",
        f.up ? statOne(word("upgrade"), `${f.up.mat}, to +${f.up.max}`, "text") : ""));
      if (f.fx && f.fx.length) add(el("div", { class: "stat-box wide" }, el("div", { class: "stat-title", textContent: word("passive") }),
        ...f.fx.map((t) => el("p", { textContent: t }))));
      add(skillBox(f.skill, f.skill_fixed));
      break;
    }
    case "armour":
      add(statBox(word("negation"), pairs(NEGATION, f.neg || [], num), { wide: true, cls: "cols" }));
      add(statBox(word("resistance"), pairs(ARMOUR_RESIST, f.res || [])));
      add(el("div", { class: "stat-stack" },
        f.wgt != null ? statOne(word("weight"), num(f.wgt)) : "",
        f.poise != null ? statOne(word("poise"), String(f.poise)) : ""));
      break;
    case "talisman":
      if (f.wgt != null) add(statOne(word("weight"), num(f.wgt)));
      break;
    case "spell":
      if (f.fp != null) add(statOne(word("fp_cost"), String(f.fp)));
      if (f.st) add(statOne(word("stamina_cost"), String(f.st)));
      if (f.slots != null) add(statOne(word("slots"), String(f.slots)));
      add(statBox(word("requires"), pairs(ATTRIBUTES, f.req || [])));
      break;
    case "spirit":
      if (f.fp) add(statOne(word("fp_cost"), String(f.fp)));
      if (f.hp) add(statOne(word("hp_cost"), String(f.hp)));
      break;
    case "ash":
      if (f.aff) add(statOne(word("affinity"), f.aff, "text"));
      if (f.on) add(statOne(word("fits"), f.on.replace(/^Usable on /, ""), "text"));
      add(skillBox(f.skill, false));
      break;
    default: {
      if (f.consumed != null) add(statOne(word("type"), f.consumed ? word("consumable") : word("reusable"), "text use-kind"));
      if (f.fp) add(statOne(word("fp_cost"), String(f.fp)));
      if (f.hp) add(statOne(word("hp_cost"), String(f.hp)));
      if (f.held != null) add(statOne(word("held"), f.stored != null && f.stored !== f.held ? `${f.held} (${word("stored").toLowerCase()} ${f.stored})` : String(f.held)));
      if (f.note) add(el("div", { class: "stat-box wide" }, el("p", { class: "facts-note", textContent: f.note })));
      if (f.from && f.from.length) add(foldNames(word("made_from"), f.from.map(([n, c]) => (c > 1 ? `${n} ×${c}` : n))));
      if (f.crafts && f.crafts.length) add(foldNames(word("crafts"), f.crafts));
    }
  }
  if (!out.length) return null;
  return el("div", { class: `facts facts-${f.k}` }, ...out);
}

// --- bosses ---------------------------------------------------------------------------

const joinWords = (ws) => (ws.length > 1 ? `${ws.slice(0, -1).join(", ")} and ${ws[ws.length - 1]}` : ws[0] || "");
const lower = (s) => s.replace(/^VS /, "").toLowerCase();

// What a boss is weak to, resists and is immune to, in a sentence each.
function bossSummary(b) {
  const weak = [], strong = [], immune = [];
  NEGATION.forEach((k, n) => {
    if (b.neg[n] < 0) weak.push(lower(word(k)));
    else if (b.neg[n] >= BOSS_RESISTS_FROM) strong.push(lower(word(k)));
  });
  STATUS.forEach((k, n) => { if (b.res[n] == null) immune.push(lower(word(k))); });
  const out = [];
  if (weak.length) out.push(["weak", `Weak to ${joinWords(weak)}`]);
  if (strong.length) out.push(["strong", `Resists ${joinWords(strong)}`]);
  if (immune.length) out.push(["immune", `Immune to ${joinWords(immune)}`]);
  if (!weak.length && !strong.length) out.unshift(["even", "No damage type it is weak to or resists"]);
  return out;
}

// One character's facts from the game: health, the summary, and the
// numbers folded under "more".
function bossNumbers(b, note) {
  const numbers = el("div", { class: "facts facts-boss-numbers" },
    statBox(word("negation"), NEGATION.map((k, n) => [word(k), `${num(b.neg[n])}%`, b.neg[n] < 0 ? "weak" : b.neg[n] >= BOSS_RESISTS_FROM ? "strong" : ""]),
      { wide: true, cls: "cols" }),
    statBox(word("resistance"), STATUS.map((k, n) => [word(k), b.res[n] == null ? "immune" : String(b.res[n]), b.res[n] == null ? "strong" : ""]),
      { wide: true, cls: "cols" }));
  return el("div", { class: "facts facts-boss" },
    statOne(word("hp"), b.hp.toLocaleString("en-US"), "boss-hp"),
    el("ul", { class: "stat-box boss-summary" }, ...bossSummary(b).map(([cls, t]) => el("li", { class: cls, textContent: t }))),
    el("details", { class: "item-more boss-more wide" },
      el("summary", { class: "small", textContent: "more: the numbers" }),
      numbers,
      el("p", { class: "muted small", textContent:
        "Damage negation: how much less of a damage type it takes (below zero: more). Resistance: how much build-up a status needs. " + note })));
}

// The phases of a fight (stage 24b): the highest phase number of its
// health bars; 1 when all of them are there from the start.
const fightPhases = (b) => Math.max(1, ...(b.fight || []).map((m) => m.ph || 1));

// When a member of a fight is met: its phase, or that it fights beside
// the first; one without a health bar of its own says so.
function fightWhen(m, n, phases) {
  const out = [];
  if (phases > 1) out.push(`Phase ${m.ph}`);
  else if (n > 0 && !m.shares) out.push("Fought together");
  if (m.shares) out.push("shares the health bar");
  return out.join(" · ");
}

// A fight of several health bars: every phase and every member with its
// own numbers, as the game's scripts and rows have them. One on the same
// row as one before (a new name in a later phase) repeats no numbers.
function fightBoxes(b) {
  const phases = fightPhases(b);
  const bars = b.fight.filter((m) => !m.shares).length;
  const title = phases > 1 ? `The fight: ${phases} phases` : `The fight: ${b.fight.length} together`;
  const shared = b.fight.some((m) => m.shares);
  return el("div", { class: "boss-fight", "data-phases": String(phases) },
    el("h3", { class: "place-heading fight-heading", textContent: title }),
    ...b.fight.map((m, n) => el("section", { class: `fight-member${m.shares ? " shares" : ""}${m.same ? " same" : ""}`, "data-phase": String(m.ph) },
      el("p", { class: "fight-who" },
        el("strong", { class: "fight-name", textContent: m.name || "Unnamed in the game" }),
        el("span", { class: "muted small fight-when", textContent: fightWhen(m, n, phases) })),
      m.same
        ? el("p", { class: "muted small fight-same", textContent: m.hp
          ? `${word("hp")} ${m.hp.toLocaleString("en-US")} again; the numbers as before (the same character)`
          : "The game's rows have no numbers for it" })
        : bossNumbers(m, "First playthrough."))),
    el("p", { class: "muted small fight-note", textContent:
      `${bars > 1 ? `${bars} health bars shown, one after or beside the other` : "One health bar"}`
      + `${shared ? "; those who share it have the health of their own row" : ""}. From the game's event scripts and rows.` }));
}

// A boss's facts from the game. A fight of several health bars lists each.
function bossBoxes(b) {
  if (b.fight && b.fight.length > 1) return fightBoxes(b);
  return bossNumbers(b, "First playthrough; the game's scripts show one health bar for this fight.");
}

// Where a boss's text is from, after the item's name (stage 24b).
const BOSS_TEXT_FROM = { ashes: "spirit ashes of its kind", named: "named after it", mention: "tells of it" };
// What a boss's picture is of.
function bossPicNote(b) {
  switch (b.pic_of) {
    case "remembrance": return "Picture: its remembrance";
    case "ashes": return `Picture: spirit ashes of its kind${b.pic_name ? ` (${b.pic_name})` : ""}`;
    case "named": return `Picture: ${b.pic_name || "an item"}, named after it`;
    default: return "Picture: its reward (the game has no picture of the boss)";
  }
}

window.codexDetails = { details, fitPopup, refitPopup, loadDetails, dropDetails, factsOf, oneOf, asksGame, fetchOne, bossFactsOf, factsBoxes, bossBoxes, bossSummary, bossPicNote, fightPhases, BOSS_TEXT_FROM, foldText, word };
