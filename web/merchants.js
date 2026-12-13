// Wayfarer’s Codex page: merchants and the areas' item lists (stage 24a).
// Both come with the item list (`/api/items/list`, format 9 on):
//
// - `merchants` and `shops`: who sells, where each stands and what a shop
//   holds (the game's own shop rows: item, price, how many, the flag set
//   when it is sold out, the flag that must be set before it is offered).
//   They are a kind of the items layer, not of the places layer: they are
//   in the item list, their wares are items with the items' icons and
//   details, and their flags travel with the items' picked-up flags.
//   A merchant has a marker at each place it can stand; its popup lists
//   its shops (the Twin Maiden Husks: one per bell bearing) and each ware
//   opens the item's details.
// - `areas`: the blocks with a layout of their own (legacy dungeons, the
//   underground's regions, the divine towers). Their items are markers on
//   the map as before; here they are also counted per area on the Items
//   tab and listed by category in the area's popup and in the legacy
//   dungeon's popup of the places layer.
// - Spoiler-free mode: a merchant's name and wares are shown once the
//   save tells the player dealt with it (one of its wares is sold out, or
//   its bell bearing was handed in); a ware offered later, and a shop
//   whose bell bearing is not handed in, stay hidden until then.
// - Every name is set as text, never as HTML.
//
// Uses the globals of app.js, plan.js, details.js and items.js.
"use strict";

(() => {
  const AREA_NEAR = 700; // world units: an unmarked block beside a legacy dungeon's mark
  const SEARCH_MAX_MERCHANTS = 30;
  const OPEN_ROWS = 8; // a category with more rows starts folded
  const M = {
    file: null, // the item list this index is of
    byMap: {}, // map -> [{ m, x, y, h, map }]
    shops: new Map(), // shop id -> shop
    areas: [], // [{ name, ids, map, x, y, h, rows: [{ e, x, y, h, map }] }]
  };
  if (options.get("merchants") === "0") items.settings.merchants = false;
  const on = () => items.settings.merchants !== false;
  const flagSet = (f) => f != null && items.picked.has(f);

  function ensure() {
    const f = items.file;
    if (M.file === f) return !!f;
    M.file = f;
    M.byMap = Object.fromEntries(MAPS.map((m) => [m, []]));
    M.shops = new Map(((f && f.shops) || []).map((s) => [s.id, s]));
    M.areas = [];
    if (!f) return false;
    for (const m of f.merchants || []) {
      for (const p of m.places) {
        if (p.map && M.byMap[p.map] && p.x != null) M.byMap[p.map].push({ m, x: p.x, y: p.y, h: p.h, map: p.map });
      }
    }
    // Areas of the same name (a keep in three blocks) are one.
    const byName = new Map();
    const byBlock = new Map();
    for (const a of f.areas || []) {
      if (!byName.has(a.name)) byName.set(a.name, { name: a.name, ids: new Set(), rows: [], map: null });
      byName.get(a.name).ids.add(a.id);
      byBlock.set(a.id, byName.get(a.name));
    }
    for (const e of f.entries) {
      const p = e.places.find((q) => !q.dungeon && q.x != null && q.map && byBlock.has(q.block));
      if (p) byBlock.get(p.block).rows.push({ e, x: p.x, y: p.y, h: p.h, map: p.map });
    }
    for (const a of byName.values()) {
      if (!a.rows.length) continue;
      a.map = a.rows[0].map;
      a.x = a.rows.reduce((s, r) => s + r.x, 0) / a.rows.length;
      a.y = a.rows.reduce((s, r) => s + r.y, 0) / a.rows.length;
      M.areas.push(a);
    }
    return true;
  }

  // --- areas ------------------------------------------------------------------------

  // The block a legacy dungeon's mark is of (`p100000`: `m10_00`).
  const blockOf = (p) => (/^p\d{6}$/.test(p.id) ? `m${p.id.slice(1, 3)}_${p.id.slice(3, 5)}` : null);
  const legacyPlaces = () => {
    const P = window.codexPlaces;
    return P && P.places.file ? P.places.file.places.filter((p) => p.kind === "legacy" && !p.dungeon) : [];
  };
  // The legacy dungeon's mark of an area, if the places have one.
  const placeOf = (a) => legacyPlaces().find((p) => a.ids.has(blockOf(p))) || null;

  // The areas a legacy dungeon's mark stands for: its own block's, and
  // the blocks of the same dungeon beside it that have no mark of their
  // own (the Shadow Keep's storehouse).
  function areasOf(p) {
    if (!ensure()) return [];
    const block = blockOf(p);
    if (!block) return [];
    const marked = new Set(legacyPlaces().map(blockOf));
    const own = M.areas.filter((a) => a.ids.has(block));
    const near = M.areas.filter((a) => !own.includes(a) && a.map === p.map
      && [...a.ids].every((id) => id.slice(0, 3) === block.slice(0, 3) && !marked.has(id))
      && Math.hypot(a.x - p.x, a.y - p.y) <= AREA_NEAR);
    return [...own, ...near];
  }

  // An area's entries as the Items tab filters them (or the search).
  function areaCounts(a) {
    const rows = a.rows.filter((r) => (items.query ? matches(r.e) : passes(r.e)));
    const I = window.codexItems;
    return { ...I.counts(rows.map((r) => r.e)), rows };
  }

  // The items of areas, by category: a heading with the count, then one
  // folding list per category; each row opens the item's details.
  // `found` (a search result) is listed whatever the filters say.
  function areaParts(areas, back, found) {
    const parts = [];
    for (const a of areas) {
      const c = areaCounts(a);
      const hit = found && a.rows.find((r) => r.e === found);
      if (hit && !c.rows.includes(hit)) c.rows.unshift(hit);
      if (!c.rows.length) continue;
      const box = el("div", { class: "place-section area-items", "data-area": [...a.ids].join(" ") },
        el("h3", { class: "place-heading area-heading", textContent:
          `${areas.length > 1 ? `${a.name}: items` : "Items"} (${c.picked} of ${c.total} picked up`
          + `${c.more ? `, ${c.more} gathered` : ""})` }));
      const cats = new Map();
      for (const r of c.rows) {
        const cat = r.e.items[0].cat;
        if (!cats.has(cat)) cats.set(cat, []);
        cats.get(cat).push(r);
      }
      const order = items.file.categories.filter((k) => cats.has(k));
      for (const cat of [...order, ...[...cats.keys()].filter((k) => !order.includes(k))]) {
        const rows = cats.get(cat);
        const n = window.codexItems.counts(rows.map((r) => r.e));
        box.append(el("details", { class: `area-cat${n.total && n.picked === n.total ? " done" : ""}`, "data-cat": cat,
          open: rows.length <= OPEN_ROWS || rows.some((r) => r.e === found) },
        el("summary", {}, catMark(cat, 18),
          el("span", { class: "area-cat-title", textContent: CAT_TITLE[cat] || cat }),
          el("span", { class: "count", textContent: window.codexItems.countText(n) })),
        el("ul", { class: "item-names with-icons place-rows area-rows" },
          ...rows.map((r) => entryRow(r.e, () => showEntry(r.e, r, back), r.e === found)))));
      }
      parts.push(box);
    }
    return parts;
  }

  // An area's items as the filters show them, as places to add (stage 53).
  function areaCandidates(a) {
    return areaCounts(a).rows.map((r) => window.codexItems.candidateOf(r.e, r));
  }

  // An area's popup: at its legacy dungeon's mark, else amid its items.
  function openArea(a, found) {
    const p = placeOf(a);
    const P = window.codexPlaces;
    const at = p || a;
    const back = { label: a.name, go: () => openArea(a, found) };
    const c = areaCounts(a);
    const parts = [
      popupHead(p && P ? P.symbolEl(p) : null, a.name, p && P ? P.kindLine(p) : "Area"),
      el("p", { class: "dungeon-count area-count", textContent: `${c.total} items, ${c.picked} picked up`
        + (c.more ? `, ${c.more} gathered` : "") }),
      ...areaParts([a], back, found),
    ];
    if (p && P) {
      parts.push(el("button", { class: "link small dungeon-place", type: "button", textContent: "Bosses and graces of this place",
        onclick: later(() => P.goTo(p)) }));
    }
    parts.push(routeButtons({ name: a.name, x: at.x, y: at.y, h: at.h, map: a.map }, "dungeon"));
    // Stage 53: its items (and the legacy dungeon's graces and bosses).
    const S = window.codexSelect;
    const all = S && S.button(a.name, [...areaCandidates(a), ...(p && P && P.insideCandidates ? P.insideCandidates(p) : [])]);
    if (all) parts.push(el("p", { class: "add-all-row" }, all));
    fitPopup(itemPopup).setLatLng(ll(at.x, at.y))
      .setContent(el("div", { class: "item-popup-body detail-body area-popup-body" }, ...parts)).openOn(map);
  }

  function goToArea(a) {
    const at = placeOf(a) || a;
    followBox.checked = false;
    if (a.map !== shownMap) pickMap(a.map);
    map.setView(ll(at.x, at.y), Math.max(map.getZoom(), 0), { animate: false });
    openArea(a);
  }

  // --- merchants --------------------------------------------------------------------

  const locked = (s) => s.unlock != null && !flagSet(s.unlock);
  const shopsOf = (m) => m.sells.map((s) => ({ s, shop: M.shops.get(s.shop) })).filter((x) => x.shop);
  // The save tells the player dealt with it: something is sold out, or a
  // bell bearing of its shops was handed in.
  // (A stock behind a bell bearing not handed in is another merchant's:
  // what is sold out there was bought from that one.)
  const met = (m) => shopsOf(m).some(({ s, shop }) => flagSet(s.unlock)
    || (s.unlock == null && shop.wares.some((w) => flagSet(w.stock))));
  const shown = (m) => !items.settings.spoiler || met(m);
  const nameOf = (m) => (shown(m) ? m.name || "Merchant" : "Unknown merchant");
  const waiting = (w) => w.rel != null && !flagSet(w.rel);
  // The wares of a shop that may be named.
  const waresShown = (m, s, shop) => (!items.settings.spoiler ? shop.wares
    : !shown(m) || locked(s) ? [] : shop.wares.filter((w) => !waiting(w)));

  const number = (n) => n.toLocaleString("en-US");
  function priceText(w) {
    const parts = [];
    if (w.runes) parts.push(`${number(w.runes)} runes`);
    for (const p of w.pay || []) parts.push(`${p.n > 1 ? `${p.n} × ` : ""}${p.name}`);
    return parts.join(" + ") || "Free";
  }

  // The nearest named place, for telling ten Nomadic Merchants apart.
  function nearName(at) {
    const P = window.codexPlaces;
    if (!P || !P.places.file || !P.nameShown) return null;
    let best = null, d = 350;
    for (const p of P.places.byMap[at.map] || []) {
      if (p.kind === "boss" || !p.name || !P.nameShown(p)) continue;
      const q = Math.hypot(p.x - at.x, p.y - at.y);
      if (q < d) { d = q; best = p; }
    }
    return best ? best.name : null;
  }

  function wareRow(m, s, w, onOpen, flash) {
    const out = flagSet(w.stock);
    const li = el("li", { class: `ware${out ? " picked" : ""}${flash ? " flash" : ""}`, "data-row": String(w.row) });
    const row = el("button", { class: "link entry-row ware-row", type: "button", onclick: later(onOpen) });
    const icon = iconEl(w.ic, 24, "list-icon");
    if (icon) row.append(icon);
    row.append(el("span", { class: "ware-text" },
      el("span", { class: "entry-row-name", textContent: `${out ? "✓ " : ""}${itemLabel(w)}` }),
      el("span", { class: "muted small ware-price", textContent:
        `${priceText(w)}${w.q != null ? ` · ${w.q} in stock` : ""}${waiting(w) && items.known ? " · later" : ""}` })));
    li.append(row);
    return li;
  }

  // One ware in full: the item's details, what it costs and its state.
  function showWare(m, s, w, at, back) {
    const title = english()
      ? el("span", {}, el("a", { href: wikiUrl(w.name), target: "_blank", rel: "noopener noreferrer", class: "item-wiki",
        textContent: w.name, title: "Open the item's page on the Elden Ring wiki (eldenring.wiki.gg)" }), itemLabel(w).slice(w.name.length))
      : itemLabel(w);
    const parts = [backButton(back), popupHead(iconEl(w.ic, 96, "popup-icon"), title, CAT_TITLE[w.cat] || w.cat, "item-cat")];
    const type = factsOf(w) && factsOf(w).type;
    if (type) parts[1].append(el("p", { class: "muted detail-sub item-type", textContent: type }));
    parts.push(el("p", { class: "muted item-source ware-source", textContent:
      `Sold by ${nameOf(m)}${s.title ? ` (${s.title})` : ""}` }));
    parts.push(el("p", { class: "ware-cost", textContent:
      `${priceText(w)}${w.n > 1 ? ` for ${w.n}` : ""} · ${w.q != null ? `${w.q} for sale` : "any number for sale"}` }));
    const d = itemDetail(w);
    parts.push(el("div", { class: "item-one" }, ...(d.info ? [d.info] : []), ...d.rest));
    if (!items.known) parts.push(el("p", { class: "muted", textContent: "State not read yet (load a character)." }));
    else {
      if (w.stock != null) {
        parts.push(flagSet(w.stock) ? el("p", { class: "item-state ware-state ok", textContent: "✓ Sold out" })
          : el("p", { class: "item-state ware-state", textContent: "Not sold out" }));
      }
      if (locked(s)) {
        parts.push(el("p", { class: "muted small ware-locked", textContent:
          `Offered once ${s.bell ? s.bell.name : "its bell bearing"} is handed in.` }));
      } else if (waiting(w)) {
        parts.push(el("p", { class: "muted small ware-later", textContent: "Not offered yet: the game adds it to the stock later." }));
      }
    }
    // The same item lying in the world.
    const lying = items.file.entries.filter((e) => e.items.some((i) => i.t === w.t && i.id === w.id));
    if (lying.length) {
      parts.push(el("p", { class: "muted small ware-also", textContent:
        `Also found in the world: ${lying.length} ${lying.length === 1 ? "place" : "places"}, ${lying.filter(isPicked).length} picked up.` }));
    }
    fitPopup(itemPopup).setLatLng(ll(at.x, at.y))
      .setContent(el("div", { class: "item-popup-body detail-body ware-body" }, ...parts)).openOn(map);
  }

  // The bag on a merchant's marker and popup.
  const bag = (px) => {
    const s = el("span", { class: "merchant-bag", role: "img", style: `width:${px}px;height:${px}px` });
    s.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 3h6l-1.4 3.2c3.3 1.5 5.4 4.9 5.4 8.5 0 3.6-2.6 6.3-7 6.3s-7-2.7-7-6.3c0-3.6 2.1-7 5.4-8.5z"/>'
      + '<path class="tie" d="M8.5 6.7h7"/></svg>';
    return s;
  };

  // A merchant's popup at `at` (one of its places); `found` is a ware a
  // search led to.
  function open(m, at, found) {
    ensure();
    const here = { label: nameOf(m), go: () => open(m, at, found) };
    const parts = [popupHead(bag(72), nameOf(m), "Merchant", "merchant-kind")];
    if (!shown(m)) {
      parts.push(el("p", { class: "muted small merchant-hidden", textContent:
        "Name and wares hidden: spoiler-free mode (shown once you bought something out here)" }));
    }
    const near = nearName(at);
    if (near) parts.push(el("p", { class: "muted merchant-near", textContent: `Near ${near}` }));
    const spots = m.places.filter((p) => p.x != null).length;
    if (spots > 1) {
      parts.push(el("p", { class: "muted small merchant-places", textContent:
        `Shown in ${spots} places: the game puts this character in one of them, depending on the state of the world.` }));
    }
    const all = shopsOf(m);
    for (const { s, shop } of all) {
      const wares = waresShown(m, s, shop);
      const hiddenTitle = items.settings.spoiler && (!shown(m) || locked(s));
      const out = shop.wares.filter((w) => flagSet(w.stock)).length;
      const limited = shop.wares.filter((w) => w.stock != null).length;
      const state = !items.known ? "" : s.unlock == null ? "" : locked(s) ? "not handed in" : "✓ handed in";
      const heading = hiddenTitle ? (s.title ? "A bell bearing's stock" : "Stock") : s.title || (all.length > 1 ? "Own stock" : "Stock");
      const sec = el("details", { class: `shop${s.unlock != null && locked(s) ? " locked" : ""}`, "data-shop": String(s.shop),
        open: all.length === 1 || (!s.title && all.length <= 3) || shop.wares.includes(found) },
      el("summary", {},
        s.bell && !hiddenTitle ? iconEl(s.bell.ic, 20, "list-icon") || "" : "",
        el("span", { class: "shop-title", textContent: heading }),
        state ? el("span", { class: `muted small shop-state${locked(s) ? "" : " ok"}`, textContent: state }) : "",
        items.known && out ? el("span", { class: "muted small shop-out", textContent: `${out} of ${limited} sold out` }) : "",
        el("span", { class: "count", title: "wares", textContent: String(shop.wares.length) })));
      if (wares.length) {
        sec.append(el("ul", { class: "item-names with-icons place-rows shop-wares" },
          ...wares.map((w) => wareRow(m, s, w, () => showWare(m, s, w, at, here), w === found))));
      }
      const rest = shop.wares.length - wares.length;
      if (rest) {
        sec.append(el("p", { class: "muted small shop-hidden", textContent:
          `${rest} ${rest === 1 ? "ware" : "wares"} hidden: spoiler-free mode` }));
      }
      parts.push(sec);
    }
    parts.push(routeButtons({ name: nameOf(m), x: at.x, y: at.y, h: at.h, map: at.map }, "merchant"));
    fitPopup(itemPopup).setLatLng(ll(at.x, at.y))
      .setContent(el("div", { class: "item-popup-body detail-body merchant-body", "data-merchant": m.id }, ...parts)).openOn(map);
  }

  function goTo(r, found) {
    followBox.checked = false;
    if (r.map !== shownMap) pickMap(r.map);
    map.setView(ll(r.x, r.y), Math.max(map.getZoom(), 1), { animate: false });
    open(r.m, r, found);
  }

  // The search: merchants by name, and wares by item name ("who sells
  // it"); in spoiler-free mode only what is shown.
  function search(q) {
    const out = [];
    if (!ensure() || !q) return out;
    for (const name of MAPS) {
      const seen = new Set();
      for (const r of M.byMap[name]) {
        if (seen.has(r.m)) continue; // its first place on this map
        seen.add(r.m);
        if (shown(r.m) && r.m.name && r.m.name.toLowerCase().includes(q)) out.push({ r });
        for (const { s, shop } of shopsOf(r.m)) {
          for (const w of waresShown(r.m, s, shop)) {
            if (w.name.toLowerCase().includes(q)) out.push({ r, s, w });
          }
        }
      }
    }
    return out;
  }

  function resultRow(x) {
    const { r, s, w } = x;
    const near = nearName(r);
    const where = `${MAP_TITLE[r.map]}${near ? ` · near ${near}` : ""}`;
    const done = w ? flagSet(w.stock) : false;
    const icon = (w && iconEl(w.ic, 32, "result-icon")) || Object.assign(bag(32), { className: "merchant-bag result-icon" });
    return el("li", { class: `result merchant-result${done ? " picked" : ""}`, "data-merchant": r.m.id, ...(w ? { "data-row": String(w.row) } : {}) },
      el("button", { class: "result-go", onclick: () => goTo(r, w), title: "Show the merchant on the map" },
        icon,
        el("span", { class: "result-text" },
          el("span", { class: "result-name", textContent: w ? `${itemLabel(w)} · ${priceText(w)}` : nameOf(r.m) }),
          el("span", { class: "muted small result-where", textContent:
            w ? `Sold by ${nameOf(r.m)}${s.title ? ` (${s.title})` : ""} · ${where}` : `Merchant · ${where}` })),
        el("span", { class: `result-state${done ? " ok" : ""}`, textContent: done ? "✓" : "", title: done ? "Sold out" : "" })));
  }

  // The rows the Items tab's search adds after the items.
  function searchRows(q) {
    const found = search(q);
    if (!found.length) return { rows: [], n: 0 };
    return { n: found.length, rows: [el("li", { class: "result-divider merchants-divider", textContent: `Merchants and their wares (${found.length})` }),
      ...found.slice(0, SEARCH_MAX_MERCHANTS).map(resultRow)] };
  }

  // The markers, on the items layer (items.js clears it before).
  function draw() {
    if (!ensure() || !items.settings.show || !on()) return;
    const bounds = map.getBounds().pad(0.2);
    const q = items.query;
    for (const r of M.byMap[shownMap] || []) {
      if (!bounds.contains(ll(r.x, r.y))) continue;
      if (q && !(shown(r.m) && ((r.m.name || "").toLowerCase().includes(q)
        || shopsOf(r.m).some(({ s, shop }) => waresShown(r.m, s, shop).some((w) => w.name.toLowerCase().includes(q)))))) continue;
      const icon = L.divIcon({ className: `item-merchant${shown(r.m) ? "" : " unknown"}`, html: "", iconSize: [28, 28] });
      const mk = L.marker(ll(r.x, r.y), { icon, pane: "items", keyboard: false, title: nameOf(r.m), bubblingMouseEvents: false });
      mk.merchant = r.m.id;
      mk.on("add", () => mk.getElement().replaceChildren(bag(20)));
      mk.on("click", () => open(r.m, r));
      mk.on("contextmenu", () => open(r.m, r));
      mk.addTo(itemLayer);
    }
  }

  // The Items tab: the areas and the merchants of the map shown.
  function panel() {
    const ready = ensure();
    const areas = ready ? M.areas.filter((a) => a.map === shownMap).map((a) => ({ a, c: areaCounts(a) })).filter((x) => x.c.rows.length) : [];
    areas.sort((x, y) => x.a.name.localeCompare(y.a.name));
    $("items-areas").replaceChildren(...areas.map(({ a, c }) => el("li", { class: c.total && c.picked === c.total ? "done" : "", "data-area": [...a.ids].join(" ") },
      el("button", { class: "link", textContent: a.name, onclick: () => goToArea(a) }),
      el("span", { class: "count", textContent: window.codexItems.countText(c) }))));
    $("items-areas-title").hidden = !areas.length;
    const here = ready ? M.byMap[shownMap] || [] : [];
    const first = [];
    for (const r of here) if (!first.some((x) => x.m === r.m)) first.push(r);
    $("items-merchants-title").hidden = !first.length;
    $("items-merchants-box").hidden = !first.length;
    $("items-merchants-show").checked = on();
    $("items-merchants").replaceChildren(...first.map((r) => {
      const wares = shopsOf(r.m).reduce((n, x) => n + x.shop.wares.length, 0);
      const near = nearName(r);
      return el("li", { "data-merchant": r.m.id, class: shown(r.m) ? "" : "unknown" },
        el("button", { class: "link", onclick: () => goTo(r) },
          el("span", { textContent: nameOf(r.m) }), near ? el("span", { class: "muted small merchant-where", textContent: ` · ${near}` }) : ""),
        el("span", { class: "count", title: "wares", textContent: String(wares) }));
    }));
  }

  $("items-merchants-show").addEventListener("change", (e) => {
    items.settings.merchants = e.target.checked;
    saveSettings();
    redraw();
  });

  // A waypoint on a merchant opens it.
  waypointFinders.unshift((w) => {
    if (!ensure() || !on()) return null;
    const r = (M.byMap[mapOf(w)] || []).find((q) => Math.abs(q.x - w.x) <= 0.5 && Math.abs(q.y - w.y) <= 0.5);
    return r ? () => open(r.m, r) : null;
  });

  window.codexMerchants = { M, ensure, draw, panel, search, searchRows, open, goTo, areasOf, areaParts, openArea, goToArea, met, shown, showWare,
    areaCandidates };
  redraw();
})();
