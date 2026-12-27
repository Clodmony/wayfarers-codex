// Wayfarer’s Codex page: the places layer (stage 14b). The places
// (`/api/places/list`) are built by the DLL from the player's own game
// files: Sites of Grace, dungeons, landmarks and the other marks of the
// game's world map, and the bosses. Each is drawn with the game's own map
// symbol, cut from the player's game files (`/places/symbol/<id>.png`,
// listed by `/api/places/symbols`); a place whose symbol was not found
// gets a plain shape.
//
// - Discovered or not comes live with the items' picked-up flags (the
//   event stream's `picked`): a grace's flag is set when it is lit, a map
//   mark's when the game shows it on its own map, a boss's when its reward
//   was given. Places not discovered yet are drawn grey.
// - Kinds can be shown and hidden, with counts (discovered / all) for the
//   map in view; discovered places can be hidden.
// - Zoomed out, only the larger kinds are drawn, as the game's map does.
// - Spoiler-free (this tab's switch, or the Items tab's): places not
//   discovered keep their symbol and lose their name; the search finds
//   only names that are shown.
// - Every name is set as text, never as HTML.
//
// Uses `map`, `ll`, `hooks`, `$`, `shownMap`, `pickMap`, `MAPS`,
// `MAP_TITLE`, `options`, `followBox` from app.js and `el`, `editRoute`,
// `activeRoute`, `enqueue`, `api`, `fetchData`, `toast`, `showTab`,
// `routeButtons` from plan.js.
"use strict";

(() => {
  // Kinds in the order of the list: title, the zoom from which the kind is
  // drawn, and the colour of its plain shape.
  const KINDS = {
    grace: { title: "Sites of Grace", one: "Site of Grace", from: -3, color: "#f0d878" },
    boss: { title: "Bosses", one: "Boss", from: -3, color: "#d0644e" },
    legacy: { title: "Legacy dungeons", one: "Legacy dungeon", from: -9, color: "#e8e0cc" },
    catacombs: { title: "Catacombs", one: "Catacombs", from: -3, color: "#9fb4c9" },
    cave: { title: "Caves", one: "Cave", from: -3, color: "#9fb4c9" },
    tunnel: { title: "Tunnels", one: "Tunnel", from: -3, color: "#9fb4c9" },
    grave: { title: "Hero's graves", one: "Hero's grave", from: -3, color: "#9fb4c9" },
    gaol: { title: "Gaols", one: "Gaol", from: -3, color: "#9fb4c9" },
    forge: { title: "Forges", one: "Forge", from: -3, color: "#9fb4c9" },
    evergaol: { title: "Evergaols", one: "Evergaol", from: -3, color: "#b9a3d6" },
    divine_tower: { title: "Divine towers", one: "Divine tower", from: -9, color: "#e8e0cc" },
    colosseum: { title: "Colosseums", one: "Colosseum", from: -3, color: "#e8e0cc" },
    castle: { title: "Castles and forts", one: "Castle or fort", from: -9, color: "#e8e0cc" },
    church: { title: "Churches", one: "Church", from: -2.5, color: "#d8c9a0" },
    ruins: { title: "Ruins", one: "Ruins", from: -2.5, color: "#d8c9a0" },
    village: { title: "Towns and villages", one: "Town or village", from: -3, color: "#d8c9a0" },
    shack: { title: "Shacks", one: "Shack", from: -2, color: "#d8c9a0" },
    tower: { title: "Rises and towers", one: "Rise or tower", from: -2.5, color: "#d8c9a0" },
    erdtree: { title: "Minor Erdtrees", one: "Minor Erdtree", from: -3, color: "#e0c66a" },
    passage: { title: "Lifts, wells, gates and bridges", one: "Passage", from: -2.5, color: "#7fd1c7" },
    cross: { title: "Miquella's Crosses", one: "Miquella's Cross", from: -2.5, color: "#e0c66a" },
    statue: { title: "Statues that point to a catacomb", one: "Statue that points to a catacomb", from: -2, color: "#7fa6e0" },
    landmark: { title: "Other landmarks", one: "Landmark", from: -2.5, color: "#d8c9a0" },
  };
  // What "discovered" is called per kind: [done, not yet].
  const STATE = {
    grace: ["Lit", "Not lit yet"],
    boss: ["Defeated", "Not defeated yet"],
  };
  const DEFAULT_STATE = ["Discovered", "Not discovered yet"];
  const SEARCH_MAX = 40;
  // Rows of a list in a popup before "Show all".
  const SHORT_LIST = 5;
  const STORE_KEY = "wayfarers-codex-places";

  const places = {
    status: { state: "off" },
    file: null,
    loading: null,
    symbols: new Map(), // symbol id → { w, h, ax, ay }
    symbolsBuild: null,
    found: new Set(), // the flags that are set
    known: false, // flags read from the game
    byMap: {},
    settings: Object.assign(
      { show: true, hideFound: false, spoiler: false, kinds: {} },
      (() => { try { return JSON.parse(localStorage.getItem(STORE_KEY)) || {}; } catch { return {}; } })(),
    ),
    query: "",
  };
  const save = () => {
    try { localStorage.setItem(STORE_KEY, JSON.stringify(places.settings)); } catch { /* private mode */ }
  };
  if (options.get("places") === "1") places.settings.show = true;
  if (options.get("places") === "0") places.settings.show = false;
  if (options.get("spoiler") === "1") places.settings.spoiler = true;

  const kindOn = (k) => places.settings.kinds[k] !== false;
  const isFound = (p) => p.flags.some((f) => places.found.has(f));
  // Spoiler-free: this tab's switch or the Items tab's.
  const spoilerFree = () => places.settings.spoiler || !!($("items-spoiler") && $("items-spoiler").checked);
  const nameShown = (p) => !spoilerFree() || isFound(p);
  const kindOf = (p) => KINDS[p.kind] || KINDS.landmark;
  const title = (p) => (nameShown(p) && p.name) || kindOf(p).one;
  const stateWords = (p) => STATE[p.kind] || DEFAULT_STATE;

  // --- the list -----------------------------------------------------------------

  function index(file) {
    places.byMap = Object.fromEntries(MAPS.map((m) => [m, []]));
    for (const p of file.places) {
      if (places.byMap[p.map]) places.byMap[p.map].push(p);
    }
  }

  async function loadList(build) {
    if (places.loading === build) return;
    places.loading = build;
    try {
      const res = await fetch("/api/places/list", { cache: "no-store" });
      if (!res.ok) throw new Error(`${res.status}`);
      const file = await res.json();
      index(file);
      places.file = file;
      updateGuide(); // the travel hint finds its grace now
      // The Items panel names the place near each merchant from this list.
      if (window.codexItems) window.codexItems.renderItemsPanel();
    } catch {
      places.loading = null; // tried again on the next status
    }
    redraw();
  }

  async function loadSymbols(build) {
    if (places.symbolsBuild === build) return;
    try {
      const res = await fetch("/api/places/symbols", { cache: "no-store" });
      if (!res.ok) throw new Error(`${res.status}`);
      const file = await res.json();
      places.symbols = new Map(file.symbols.map((s) => [s.icon, s]));
      places.symbolsBuild = build;
    } catch { /* plain shapes until the next status */ }
    redraw();
  }

  let pollTimer = null;
  let polls = 0;

  function onStatus(st) {
    places.status = st;
    if (st.state === "ready" && st.build) {
      if (!places.file || places.file.build !== st.build) loadList(st.build);
      if (st.symbols) loadSymbols(st.build);
    }
    // No event tells of the places: ask again while they are being built,
    // and for a while after for the symbols.
    const waiting = st.state === "off" || st.state === "building" || st.state === "waiting"
      || (st.state === "ready" && !st.symbols && polls < 40);
    clearTimeout(pollTimer);
    if (waiting) {
      polls++;
      pollTimer = setTimeout(fetchPlaces, st.state === "off" ? 5000 : 1500);
    }
    renderPanel();
  }

  async function fetchPlaces() {
    try {
      const st = await fetch("/api/places", { cache: "no-store" }).then((r) => r.json());
      onStatus(st);
    } catch {
      clearTimeout(pollTimer);
      pollTimer = setTimeout(fetchPlaces, 5000);
    }
  }

  async function fetchFound() {
    try {
      const picked = await fetch("/api/items/picked", { cache: "no-store" }).then((r) => r.json());
      if (picked.known) onPicked({ all: picked.flags });
    } catch { /* the event stream brings it */ }
  }

  function onPicked(msg) {
    if (msg.all) places.found = new Set(msg.all);
    for (const f of msg.add || []) places.found.add(f);
    for (const f of msg.remove || []) places.found.delete(f);
    places.known = true;
    redraw();
  }

  // --- the map layer --------------------------------------------------------------

  // Over the items' canvas (590), which would take every click on the
  // places under it; under waypoints and markers (600).
  map.createPane("places").style.zIndex = 595;
  const layer = L.layerGroup().addTo(map);
  const popup = L.popup({ minWidth: 300, maxWidth: 340, className: "place-popup" });

  // How large the symbols are drawn at a zoom (1: as on the game's map).
  const symbolScale = (zoom) => Math.max(0.32, Math.min(0.8, 0.56 + 0.08 * zoom));

  const matches = (p) => !places.query || (nameShown(p) && !!p.name && p.name.toLowerCase().includes(places.query));
  const visible = (p) => kindOn(p.kind) && !(places.settings.hideFound && places.known && isFound(p)) && matches(p);

  function iconFor(p, zoom) {
    const s = places.symbols.get(p.icon);
    const grey = places.known && !isFound(p);
    const cls = `place place-${p.kind}${grey ? " undiscovered" : ""}`;
    if (s && places.status.build) {
      const k = symbolScale(zoom);
      const img = el("img", { src: `/places/symbol/${p.icon}.png?v=${places.status.build}`, alt: "", draggable: false });
      const w = Math.round(s.w * k), h = Math.round(s.h * k);
      img.width = w;
      img.height = h;
      return L.divIcon({ className: `${cls} place-symbol`, html: img, iconSize: [w, h], iconAnchor: [s.ax * k, s.ay * k] });
    }
    const size = zoom >= 0 ? 20 : 14;
    const shape = el("span", { class: "place-shape-mark" });
    shape.style.background = kindOf(p).color;
    return L.divIcon({ className: `${cls} place-shape`, html: shape, iconSize: [size, size] });
  }

  // As in items.js: moving within the area last drawn draws nothing again.
  let drawnView = null;
  const stillDrawn = () => !!drawnView && drawnView.map === shownMap && drawnView.zoom === map.getZoom()
    && drawnView.bounds.contains(map.getBounds());

  function redraw(panel = true) {
    layer.clearLayers();
    drawnView = null;
    if (panel) renderPanel();
    if (!places.file || !places.settings.show) return;
    const zoom = map.getZoom();
    const bounds = map.getBounds().pad(0.15);
    drawnView = { map: shownMap, zoom, bounds };
    // A dungeon's plan shown (dungeon.js): its graces and bosses where
    // they are in it, on the floor shown, and nothing of the land.
    const D = window.codexDungeon && window.codexDungeon.shown();
    if (D) {
      for (const p of all()) {
        if (p.dungeon !== D.id || !p.inner || !visible(p) || !window.codexDungeon.here(...p.inner)) continue;
        const mk = L.marker(ll(p.inner[0], p.inner[1]), { icon: iconFor(p, Math.max(zoom, 0)), pane: "places", keyboard: false, title: title(p),
          zIndexOffset: p.kind === "grace" ? 50 : p.kind === "boss" ? 100 : 0 });
        mk.on("click", () => open(p));
        mk.on("contextmenu", () => open(p));
        mk.addTo(layer);
      }
      return;
    }
    for (const p of places.byMap[shownMap] || []) {
      // A search shows its finds at any zoom.
      if (!visible(p) || (!places.query && zoom < kindOf(p).from)) continue;
      const at = ll(p.x, p.y);
      if (!bounds.contains(at)) continue;
      const mk = L.marker(at, { icon: iconFor(p, zoom), pane: "places", keyboard: false, title: title(p),
        zIndexOffset: p.kind === "grace" ? 50 : p.kind === "boss" ? 100 : 0 });
      mk.on("click", () => open(p));
      mk.on("contextmenu", () => open(p));
      mk.addTo(layer);
    }
  }

  // --- many at once (stage 53: select.js) ----------------------------------------

  // A place as a place to add: a grace or boss inside a small dungeon at
  // its spot in there. Done: a grace lit, a boss defeated (other places
  // are never done).
  function candidateOf(p) {
    const kind = p.kind === "grace" || p.kind === "boss" ? p.kind : "place";
    const at = p.inner ? { x: p.inner[0], y: p.inner[1], h: p.inner[2], dungeon: p.dungeon } : { x: p.x, y: p.y, h: p.h };
    const c = { kind, name: title(p), ...at, map: p.map, done: kind !== "place" && places.known && isFound(p), key: `place:${p.id}` };
    if (p.kind === "grace" && p.flags && p.flags[0]) c.grace = p.flags[0];
    return c;
  }

  // The graces and bosses of a dungeon (a small one's, a legacy one's).
  function insideCandidates(p) {
    return [...inside(p, "boss"), ...inside(p, "grace")].map(candidateOf);
  }

  // A small dungeon's bosses and graces by its id (with or without a mark
  // of the dungeon itself).
  function dungeonInside(id) {
    return [...all().filter((q) => q.dungeon === id && q.kind === "boss"),
      ...all().filter((q) => q.dungeon === id && q.kind === "grace")].map(candidateOf);
  }

  // The game's name for the area around a spot ("Siofra River"): that of
  // the nearest Site of Grace. Areas lie over each other, so a height
  // counts double. Graces inside small dungeons name none. A castle or a
  // city is a block of its own (`block`, "m11_00"), told by its own graces
  // alone: Leyndell stands twice at one place, before and after the fire.
  const blockOf = (p) => (/^g\d{6}$/.test(p.id || "") ? `m${p.id.slice(1, 3)}_${p.id.slice(3, 5)}` : "");
  function areaAt(name, x, y, h, block) {
    let graces = (places.byMap[name] || []).filter((p) => p.kind === "grace" && p.region && !p.dungeon);
    const own = String(block || "").slice(0, 6);
    if (own && !/^m6[01]/.test(own)) {
      const inside = graces.filter((p) => blockOf(p) === own);
      if (inside.length) graces = inside;
    }
    let best = null, least = Infinity;
    for (const p of graces) {
      const up = typeof h === "number" && typeof p.h === "number" ? 2 * (h - p.h) : 0;
      const d = Math.hypot(x - p.x, y - p.y, up);
      // Seen from outside, the city as it stands before the fire: its graces
      // come first, those after it are the same to a few centimetres.
      if (d < least - 1) [best, least] = [p.region, d];
    }
    return best;
  }

  // The bosses and graces of an area, those of its small dungeons left out.
  function areaInside(name, area) {
    const here = (kind) => (places.byMap[name] || []).filter((p) => p.kind === kind && !p.dungeon
      && (p.region || areaAt(name, p.x, p.y, p.h)) === area);
    return [...here("boss"), ...here("grace")].map(candidateOf);
  }

  // What the places layer shows inside `bounds` on the map shown (on a
  // dungeon's plan: its graces and bosses on the floor shown).
  function candidatesIn(bounds) {
    if (!places.file || !places.settings.show) return [];
    const D = window.codexDungeon && window.codexDungeon.shown();
    if (D) {
      return all().filter((p) => p.dungeon === D.id && p.inner && visible(p) && window.codexDungeon.here(...p.inner)
        && bounds.contains(ll(p.inner[0], p.inner[1]))).map(candidateOf);
    }
    const zoom = map.getZoom();
    return (places.byMap[shownMap] || []).filter((p) => visible(p) && (places.query || zoom >= kindOf(p).from)
      && bounds.contains(ll(p.x, p.y))).map(candidateOf);
  }

  // --- popup ---------------------------------------------------------------------------

  function stateLine(p) {
    if (!p.flags.length) return null;
    if (!places.known) return el("p", { class: "muted", textContent: "State not read yet (load a character)." });
    const [done, not] = stateWords(p);
    return isFound(p)
      ? el("p", { class: "item-state place-state ok", textContent: `✓ ${done}` })
      : el("p", { class: "item-state place-state", textContent: not });
  }

  const all = () => (places.file ? places.file.places : []);
  // The mark of a small dungeon on the map, and the boss a reward is of.
  const dungeonPlace = (id) => all().find((q) => q.dungeon === id && q.kind !== "boss" && q.kind !== "grace") || null;
  const bossOf = (flag) => all().find((q) => q.kind === "boss" && q.flags.includes(flag)) || null;
  const kindLine = (p) => [kindOf(p).one, p.region].filter(Boolean).join(" · ");

  // The place's symbol, large (null without the game's symbol).
  function symbolEl(p) {
    if (!places.symbols.has(p.icon) || !places.status.build) return null;
    return el("img", { class: "place-big-symbol", src: `/places/symbol/${p.icon}.png?v=${places.status.build}`, alt: "" });
  }

  // What belongs to a dungeon: the bosses and graces of a small dungeon
  // carry its id; a legacy dungeon is a region of its own.
  function inside(p, kind) {
    if (p.kind === "boss" || p.kind === "grace") return [];
    if (p.dungeon) return all().filter((q) => q.kind === kind && q.dungeon === p.dungeon);
    if (p.kind === "legacy" && p.name) return all().filter((q) => q.kind === kind && q.region === p.name);
    return [];
  }

  // A list under a heading with its count, cut after `SHORT_LIST` rows.
  function section(cls, heading, rows) {
    const list = el("ul", { class: `item-names with-icons place-rows ${cls}` }, ...rows.slice(0, SHORT_LIST));
    const box = el("div", { class: `place-section ${cls}-section` }, el("h3", { class: "place-heading", textContent: heading }), list);
    if (rows.length > SHORT_LIST) {
      const more = el("button", { class: "link small fold-more", type: "button", textContent: `Show all ${rows.length}`,
        onclick: () => { list.append(...rows.slice(SHORT_LIST)); list.classList.add("all"); more.remove(); } });
      box.append(more);
    }
    return box;
  }

  // A row for another place (a dungeon's boss or grace): opens its popup.
  function placeRow(q, back) {
    const done = places.known && isFound(q);
    const s = places.symbols.has(q.icon) && places.status.build
      ? el("img", { class: "place-kind-symbol", src: `/places/symbol/${q.icon}.png?v=${places.status.build}`, alt: "" })
      : el("span", { class: "place-kind-symbol place-shape-mark", style: `background:${kindOf(q).color}` });
    return el("li", { class: done ? "picked" : "" },
      el("button", { class: "link entry-row place-row", type: "button", onclick: later(() => open(q, back)) }, s,
        el("span", { class: "entry-row-name", textContent: `${done ? "✓ " : ""}${nameShown(q) && q.name ? q.name : `Unknown ${kindOf(q).one.toLowerCase()}`}` })));
  }

  // A boss's page on the wiki: its name without the kind in brackets
  // ("Crystalian (Staff)"). The wiki redirects most other names itself
  // ("Flying Dragon Agheel" to its dragons' page); BOSS_WIKI holds the
  // names it has no page or redirect for (stage 24b: all 136 names of the
  // game's bosses were checked against the wiki's page titles once).
  const BOSS_WIKI = { "Fia's Champion": "Fia's Champions" };
  function wikiTitle(name) {
    const plain = name.replace(/ \(.*\)$/, "");
    return BOSS_WIKI[plain] || plain;
  }

  // A boss: its picture, the game's numbers and text, its rewards.
  function bossParts(p, back) {
    const parts = [];
    const I = window.codexItems;
    const D = window.codexDetails;
    const rewards = I ? p.flags.map((f) => I.items.byFlag && I.items.byFlag.get(f)).filter(Boolean) : [];
    if (!nameShown(p)) {
      parts.push(el("p", { class: "muted small", textContent: "Its picture, numbers and text are hidden: spoiler-free mode" }));
    } else {
      const b = bossFactsOf(p.flags);
      if (b) {
        parts.push(bossBoxes(b));
        // The game's text that tells of it: of a listed item (the list
        // has its text) or, of an item no pickup gives, in the details.
        const listed = b.about && I && I.items.file && I.items.file.texts && I.items.file.texts[b.about];
        const caption = (listed && listed.caption) || b.text;
        if (caption) {
          const reward = rewards.flatMap((e) => e.items).find((i) => `${i.t}:${i.id}` === b.about);
          const from = b.from || (reward && reward.name);
          const how = D.BOSS_TEXT_FROM[b.how];
          parts.push(el("div", { class: "boss-about", "data-how": b.how || "" },
            el("h3", { class: "place-heading", textContent: from ? `From the game: ${from}${how ? ` (${how})` : ""}` : "From the game" }),
            foldText(caption, "item-caption muted small")));
        }
      }
    }
    if (rewards.length) {
      const here = { label: title(p), go: () => open(p, back) };
      parts.push(section("boss-rewards", `Rewards (${rewards.filter(I.isPicked).length} of ${rewards.length})`,
        rewards.map((e) => I.entryRow(e, () => I.showEntry(e, p, here)))));
    }
    if (nameShown(p) && p.name && I && I.english()) {
      parts.push(el("p", { class: "small boss-wiki" }, el("a", { href: I.wikiUrl(wikiTitle(p.name)), target: "_blank",
        rel: "noopener noreferrer", textContent: "More on the wiki", title: "Open the boss's page on the Elden Ring wiki (eldenring.wiki.gg)" })));
    }
    return parts;
  }

  // A dungeon: its items (as the Items tab filters them), bosses, graces.
  function dungeonParts(p, back) {
    const parts = [];
    const here = { label: title(p), go: () => open(p, back) };
    const I = window.codexItems;
    // A legacy dungeon's items, by category (stage 24a: merchants.js).
    const A = window.codexMerchants;
    if (A && p.kind === "legacy" && !p.dungeon) parts.push(...A.areaParts(A.areasOf(p), here));
    const dg = I && p.dungeon && I.items.dungeonById ? I.items.dungeonById.get(p.dungeon) : null;
    if (dg) {
      const c = I.dungeonCounts(dg);
      if (c.n) {
        parts.push(section("place-items", `Items (${c.picked} of ${c.total} picked up${c.more ? `, ${c.more} gathered` : ""})`,
          c.entries.map((e) => I.entryRow(e, () => I.showEntry(e, p, here)))));
      }
    }
    const bosses = inside(p, "boss");
    if (bosses.length) {
      parts.push(section("place-bosses", `Bosses (${bosses.filter(isFound).length} of ${bosses.length} defeated)`,
        bosses.map((q) => placeRow(q, here))));
    }
    const graces = inside(p, "grace");
    if (graces.length) {
      parts.push(section("place-graces", `Sites of Grace (${graces.filter(isFound).length} of ${graces.length} lit)`,
        graces.map((q) => placeRow(q, here))));
    }
    // Stage 53: all of it, in its best order.
    const S = window.codexSelect;
    if (S && p.kind !== "grace") {
      const things = [...(dg ? I.dungeonCandidates(dg) : []),
        ...(A && p.kind === "legacy" && !p.dungeon ? A.areasOf(p).flatMap(A.areaCandidates) : []),
        ...insideCandidates(p)];
      const b = S.button(title(p), things);
      if (b) parts.push(el("p", { class: "add-all-row" }, b));
    }
    return parts;
  }

  // `back`: `{ label, go }`, the popup this one was opened from.
  function open(p, back) {
    const shown = nameShown(p);
    const boss = p.kind === "boss" ? bossFactsOf(p.flags) : null;
    const picture = p.kind === "boss"
      ? (shown && boss && boss.pic ? iconEl(boss.pic, 96, "popup-icon boss-pic") : null)
      : symbolEl(p);
    const parts = [];
    if (back) parts.push(el("button", { class: "link small detail-back", type: "button", textContent: `‹ ${back.label}`, onclick: later(back.go) }));
    const head = popupHead(picture, title(p), kindLine(p), "place-kind");
    head.querySelector(".item-title").classList.add("place-title");
    parts.push(head);
    if (picture && p.kind === "boss") {
      parts.push(el("p", { class: "muted small boss-pic-note", textContent: window.codexDetails.bossPicNote(boss) }));
    }
    if (!shown && p.name) parts.push(el("p", { class: "muted small", textContent: "Name hidden: spoiler-free mode" }));
    // On the dungeon's plan the marker stands where the place is in it.
    const D = window.codexDungeon && window.codexDungeon.shown();
    const onPlan = !!(D && p.inner && p.dungeon === D.id);
    if (p.in) {
      const d = p.dungeon && dungeonPlace(p.dungeon);
      const line = el("p", { class: "muted place-in", textContent: onPlan ? `In ${shown ? p.in : "a dungeon"}`
        : shown ? `In ${p.in} (shown at its entrance)` : "In a dungeon (shown at its entrance)" });
      if (d && shown && !back) line.append(" ", el("button", { class: "link small place-in-link", type: "button", textContent: "Open it", onclick: later(() => open(d)) }));
      parts.push(line);
    } else if (p.kind === "grace" && p.dungeon) {
      const d = dungeonPlace(p.dungeon);
      if (d && !back) {
        parts.push(el("p", { class: "muted place-in" }, `In ${nameShown(d) && d.name ? d.name : "a dungeon"} `,
          el("button", { class: "link small place-in-link", type: "button", textContent: "Open it", onclick: later(() => open(d)) })));
      }
    }
    const st = stateLine(p);
    if (st) parts.push(st);
    parts.push(...(p.kind === "boss" ? bossParts(p, back) : dungeonParts(p, back)));
    // A grace or a boss in a small dungeon: the way leads through the
    // entrance to where it is in there.
    if (p.inner && !onPlan) parts.push(el("p", { class: "muted small go-inside", textContent: "“Go here” leads through the entrance to it." }));
    const to = p.inner ? { x: p.inner[0], y: p.inner[1], h: p.inner[2], dungeon: p.dungeon } : { x: p.x, y: p.y, h: p.h };
    // A Site of Grace: the waypoint is also reached by lighting it.
    if (p.kind === "grace" && p.flags && p.flags[0]) to.grace = p.flags[0];
    parts.push(routeButtons({ name: title(p), ...to, map: p.map }, "place"));
    // A lit grace: travel there in the game (travel.js).
    const travel = p.kind === "grace" && window.codexTravel
      && window.codexTravel.row(p, places.known && places.found.has(p.flags[0]), shown && p.name ? p.name : "this grace");
    if (travel) parts.push(travel);
    // A small dungeon (its mark, a grace or boss in it): its plan.
    const plan = p.dungeon && !onPlan && window.codexDungeon && window.codexDungeon.button(p.dungeon);
    if (plan) parts.push(el("p", { class: "dungeon-open-row" }, plan));
    const at = onPlan ? p.inner : [p.x, p.y];
    fitPopup(popup).setLatLng(ll(at[0], at[1])).setContent(el("div", { class: "item-popup-body place-popup-body detail-body" }, ...parts)).openOn(map);
  }

  function goTo(p) {
    followBox.checked = false;
    if (p.map !== shownMap) pickMap(p.map);
    // At once: a popup opened during a zoom's animation is placed for
    // the zoom before it, and the map's pan to it is lost (stage 24b: a
    // tall popup then lay half outside the map).
    map.setView(ll(p.x, p.y), Math.max(map.getZoom(), 0), { animate: false });
    open(p);
  }

  // For the Items tab's search, which looks through items and places: the
  // places whose name holds `query` (lower case), on all maps and of any
  // kind, shown or not; spoiler-free mode finds only discovered ones.
  function search(query) {
    const out = [];
    if (!places.file || !query) return out;
    for (const m of MAPS) {
      for (const p of places.byMap[m] || []) {
        if (!nameShown(p) || !p.name) continue;
        // A boss is found by the names of its fight too ("Hoarah Loux").
        const also = p.kind === "boss" && !p.name.toLowerCase().includes(query)
          ? ((bossFactsOf(p.flags) || {}).fight || []).map((m) => m.name).find((n) => n && n.toLowerCase().includes(query))
          : null;
        if (!also && !p.name.toLowerCase().includes(query)) continue;
        const s = places.symbols.has(p.icon) && places.status.build;
        const symbol = s ? el("img", { class: "place-kind-symbol", src: `/places/symbol/${p.icon}.png?v=${places.status.build}`, alt: "" })
          : el("span", { class: "place-kind-symbol place-shape-mark" });
        if (!s) symbol.style.background = kindOf(p).color;
        out.push({ id: p.id, name: also ? `${p.name} (${also})` : p.name, where: `${MAP_TITLE[p.map]}${p.in ? ` · ${p.in}` : ""} · ${kindOf(p).one}`,
          found: places.known && isFound(p), symbol, go: () => goTo(p) });
      }
    }
    return out;
  }

  // --- panel ---------------------------------------------------------------------------

  function counts(list) {
    let found = 0;
    for (const p of list) if (isFound(p)) found++;
    return { total: list.length, found };
  }
  const countText = (c) => (places.known ? `${c.found} / ${c.total}` : `${c.total}`);

  function kindSymbol(kind, list) {
    const p = list.find((q) => places.symbols.has(q.icon));
    if (p && places.status.build) {
      return el("img", { class: "place-kind-symbol", src: `/places/symbol/${p.icon}.png?v=${places.status.build}`, alt: "" });
    }
    const s = el("span", { class: "place-kind-symbol place-shape-mark" });
    s.style.background = KINDS[kind].color;
    return s;
  }

  function renderPanel() {
    const st = places.status;
    const state = $("places-state");
    const ready = !!places.file;
    state.className = "muted";
    if (st.state === "failed") { state.textContent = `The places could not be built: ${st.error || "unknown error"}`; state.className = "bad"; }
    else if (!ready) state.textContent = st.state === "building" ? "Reading the places from your game files…" : "The places are read from your game files once the game has loaded (after the item list).";
    else {
      state.textContent = `${places.file.places.length} places from your game files`
        + (st.symbols ? "" : " · the game's map symbols are not cut (yet): plain shapes")
        + (places.known ? "" : " · discovered state not read yet (load a character)");
    }
    $("places-body").hidden = !ready;
    if (!ready) return;
    const here = places.byMap[shownMap] || [];
    $("places-maps").replaceChildren(...MAPS.filter((m) => (places.byMap[m] || []).length).map((m) => el("li", { class: m === shownMap ? "here" : "" },
      el("button", { class: "link", textContent: MAP_TITLE[m], onclick: () => pickMap(m) }),
      el("span", { class: "count", textContent: countText(counts(places.byMap[m])) }))));
    $("places-kinds").replaceChildren(...Object.keys(KINDS).map((k) => {
      const list = here.filter((p) => p.kind === k);
      if (!list.length) return null;
      const box = el("input", { type: "checkbox", id: `places-kind-${k}` });
      box.checked = kindOn(k);
      box.addEventListener("change", () => { places.settings.kinds[k] = box.checked; save(); redraw(); });
      return el("li", { "data-kind": k },
        el("label", {}, box, kindSymbol(k, list), el("span", { textContent: KINDS[k].title })),
        el("span", { class: "count", "data-kind": k, textContent: countText(counts(list)) }));
    }).filter(Boolean));
    const results = [];
    if (places.query) {
      for (const m of MAPS) for (const p of places.byMap[m] || []) if (kindOn(p.kind) && matches(p)) results.push(p);
    }
    $("places-results").replaceChildren(...results.slice(0, SEARCH_MAX).map((p) => el("li", { class: places.known && isFound(p) ? "found" : "" },
      el("button", { class: "link", textContent: p.name, title: "Show on the map", onclick: () => goTo(p) }),
      el("span", { class: "count", textContent: `${kindOf(p).one} · ${MAP_TITLE[p.map]}` }))));
    const note = $("places-results-note");
    note.hidden = !places.query;
    note.textContent = results.length > SEARCH_MAX ? `${results.length} found, the first ${SEARCH_MAX} shown`
      : results.length ? `${results.length} found`
        : spoilerFree() ? "None found (spoiler-free mode finds only places discovered)" : "None found";
  }

  $("places-show").checked = places.settings.show;
  $("places-show").addEventListener("change", (e) => { places.settings.show = e.target.checked; save(); redraw(); });
  $("places-hide-found").checked = places.settings.hideFound;
  $("places-hide-found").addEventListener("change", (e) => { places.settings.hideFound = e.target.checked; save(); redraw(); });
  $("places-spoiler").checked = places.settings.spoiler;
  $("places-spoiler").addEventListener("change", (e) => {
    places.settings.spoiler = e.target.checked;
    save();
    map.closePopup();
    redraw();
  });
  if ($("items-spoiler")) $("items-spoiler").addEventListener("change", () => { map.closePopup(); redraw(); });
  $("places-search").addEventListener("input", (e) => {
    places.query = e.target.value.trim().toLowerCase();
    redraw();
  });
  const setAll = (on) => {
    for (const k of Object.keys(KINDS)) places.settings.kinds[k] = on;
    save();
    redraw();
  };
  $("places-all").addEventListener("click", () => setAll(true));
  $("places-none").addEventListener("click", () => setAll(false));

  map.on("zoomend moveend", () => { if (places.file && places.settings.show && !stillDrawn()) redraw(false); });
  hooks.shown.push(redraw);
  hooks.items.push(() => { polls = 0; fetchPlaces(); });
  hooks.picked.push(onPicked);
  hooks.open.push(() => { polls = 0; fetchPlaces(); fetchFound(); });
  if (options.get("tab") === "places") showTab("places");
  fetchPlaces();
  fetchFound();

  // For the page test.
  // A waypoint on a place (its Go here or Add to route) opens the place;
  // before the dungeons and items (items.js, loaded first).
  waypointFinders.unshift((w) => {
    if (!places.file) return null;
    const here = (places.byMap[mapOf(w)] || []).filter((p) => Math.abs(p.x - w.x) <= 0.5 && Math.abs(p.y - w.y) <= 0.5);
    const p = here.find((q) => title(q) === w.name) || here[0];
    return p ? () => open(p) : null;
  });

  window.codexPlaces = { places, layer, redraw, KINDS, goTo, open, search, dungeonPlace, dungeonInside, areaAt, areaInside, bossOf, symbolEl, kindLine, nameShown, spoilerFree, wikiTitle,
    candidateOf, candidatesIn, insideCandidates };
})();
