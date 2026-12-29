// Wayfarer’s Codex page: the whole page with a controller (stage 54), for
// Steam's overlay browser. The controller reaches the page in one of two
// ways, and both work:
//
// - the Gamepad API (`navigator.getGamepads()`), read here every few tens
//   of milliseconds while the page is shown and has the focus;
// - keys, where Steam turns the controller into them: arrows, Enter,
//   Space, Escape, Tab, PageUp and PageDown.
//
// D-pad, left stick and arrows move the focus to the nearest control that
// way. A (Enter) presses it, B (Escape) goes back one step. On the map a
// cross in the middle shows what A would open; X (Space) is "Go here"
// there, as a right-click. LB/RB switch the sidebar's tabs, LT/RT the maps,
// Start opens the logbook, View/Create toggles the split view, Y goes
// between the map and the panel. L3 follows the player, R3 puts the route
// in its best order.
//
// Nothing here shows or acts while the mouse or a finger is used.
//
// Uses `map`, `ll`, `$`, `MAPS`, `shownMap`, `followBox` from app.js;
// `plan`, `asking`, `closeAsk`, `setMode`, `toast`, `el` from plan.js;
// `logbook`, `logbookView`, `openLogbook`, `closeLogbook` from the logbook;
// `window.codexSelect`, `codexPanel`, `codexLayers`, `codexDungeon`.
"use strict";

(() => {
  const KEY = "wayfarers-codex.pad";
  const saved = (() => { try { return JSON.parse(localStorage.getItem(KEY)) || {}; } catch { return {}; } })();
  // on: the page answers a controller; glyphs: "auto", "ps" or "xbox".
  const settings = { on: true, glyphs: "auto", ...saved };
  const keep = () => { try { localStorage.setItem(KEY, JSON.stringify(settings)); } catch { /* private mode */ } };

  // (lastKeys, lastButton, sawPad: what has arrived, for the Position tab.)
  const P = { mode: "mouse", padId: "", pads: [], lastKeys: [], lastButton: -1, sawPad: false };
  const body = document.body;
  const mapBox = map.getContainer();
  const active = () => document.activeElement;

  // --- what is where ------------------------------------------------------------------

  const CONTROLS = 'button, a[href], a[role="button"], input:not([type="hidden"]), select, textarea, summary, '
    + '[tabindex]:not([tabindex="-1"]), [role="tab"]';
  const TEXT = 'textarea, input:not([type]), input[type="text"], input[type="search"], input[type="password"]';
  const MODAL = ".leaflet-popup, dialog, #select-box, #pad-picker";

  const shown = (e) => !!e && e.isConnected && !e.closest("[hidden]") && e.checkVisibility({ checkVisibilityCSS: true });
  function usable(e) {
    if (e.disabled || !shown(e) || e.closest("[inert]")) return false;
    const fold = e.closest("details:not([open])");
    if (fold && !(e.tagName === "SUMMARY" && e.parentElement === fold)) return false;
    const r = e.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  }
  const candidates = (root) => [...root.querySelectorAll(CONTROLS)].filter(usable);

  // Where a control is: a box with its label counts as the whole row, the
  // map as a spot in its middle.
  function rectOf(e) {
    if (e === mapBox) {
      const r = e.getBoundingClientRect(), x = r.left + r.width / 2, y = r.top + r.height / 2;
      return { left: x - 20, right: x + 20, top: y - 20, bottom: y + 20, width: 40, height: 40 };
    }
    if (e.matches('input[type="checkbox"], input[type="radio"]') && e.closest("label")) return e.closest("label").getBoundingClientRect();
    return e.getBoundingClientRect();
  }

  // The part of the page a control belongs to: moves stay in it while
  // they can.
  function zoneOf(e) {
    if (e === mapBox) return "map";
    if (e.closest("#pad-hints")) return "hints";
    if (e.closest("#panel .tabs")) return "rail";
    if (e.closest("#panel")) return "panel";
    // (The logbook's section links stay at its top over what scrolls.)
    if (e.closest("#lb-section-nav")) return "sections";
    if (e.closest("#logbook")) return "logbook";
    if (e.closest(".app-header")) return "header";
    return "over";
  }

  let picker = null;
  function popupEl() {
    const p = map._popup;
    const e = p && map.hasLayer(p) ? p.getElement() : null;
    return e && shown(e) ? e : null;
  }
  // What the controller is in: a list to pick from, a dialog or a popup
  // (the focus stays inside), the map, the logbook, or the page.
  function context() {
    if (picker) return { name: "picker", root: picker };
    const dialog = [...document.querySelectorAll("dialog[open]")].pop();
    if (dialog) return { name: "dialog", root: dialog };
    if (!$("select-box").hidden) return { name: "dialog", root: $("select-box") };
    const popup = popupEl();
    if (popup) return { name: "popup", root: popup };
    if (active() === mapBox) return { name: "map", root: body };
    if (logbook.mode === "full" || logbook.mode === "window") return { name: "logbook", root: body };
    return { name: "page", root: body };
  }

  // --- the focus ---------------------------------------------------------------------

  function scrollerOf(e) {
    for (let n = e && e.parentElement; n && n !== body; n = n.parentElement) {
      if (n.scrollHeight > n.clientHeight + 1 && /(auto|scroll)/.test(getComputedStyle(n).overflowY)) return n;
    }
    return null;
  }
  function onScreen(e) {
    const r = rectOf(e), s = scrollerOf(e);
    const box = s ? s.getBoundingClientRect() : { top: 0, bottom: innerHeight };
    return r.bottom > Math.max(0, box.top) && r.top < Math.min(innerHeight, box.bottom) && r.right > 0 && r.left < innerWidth;
  }

  function focusOn(e) {
    if (!e) return;
    e.focus({ preventScroll: true, focusVisible: true });
    if (e !== mapBox && zoneOf(e) !== "sections") e.scrollIntoView({ block: "nearest", inline: "nearest" });
  }

  // What had the focus, to find it again after a list was drawn anew.
  let last = null, outside = null;
  const nameOf = (e) => e.getAttribute("aria-label") || e.textContent.trim().slice(0, 60);
  const describe = (e) => ({ el: e, id: e.id, row: e.closest("[data-id]")?.dataset.id, cls: e.getAttribute("class"),
    name: nameOf(e), tag: e.tagName, rect: rectOf(e), zone: zoneOf(e) });
  document.addEventListener("focusin", (ev) => {
    const e = ev.target;
    if (!(e instanceof Element) || e === body) return;
    last = describe(e);
    if (!e.closest(MODAL)) outside = last;
    refresh();
  });

  function findAgain(d, root) {
    if (!d) return null;
    const all = candidates(root);
    if (all.includes(d.el) || (d.el === mapBox && shown(mapBox))) return d.el;
    if (d.id) {
      const e = all.find((x) => x.id === d.id);
      if (e) return e;
    }
    if (d.row) {
      const row = all.filter((x) => x.closest("[data-id]")?.dataset.id === d.row);
      if (row.length) return row.find((x) => x.getAttribute("class") === d.cls) || row.find((x) => x.matches(".wp-more")) || row[0];
    }
    const same = all.find((x) => x.tagName === d.tag && nameOf(x) === d.name && zoneOf(x) === d.zone);
    if (same) return same;
    // The nearest to where it was.
    const far = (x) => { const r = rectOf(x); return Math.hypot(r.left - d.rect.left, r.top - d.rect.top); };
    return all.filter((x) => zoneOf(x) === d.zone).sort((a, b) => far(a) - far(b))[0] || null;
  }

  const selectedTab = () => document.querySelector('#panel .tabs [aria-selected="true"]');
  function firstIn(root) {
    const wanted = root.querySelector(".ask-new, .go-here, .travel-here");
    if (wanted && usable(wanted)) return wanted;
    const all = candidates(root);
    return all.find((e) => !e.matches(".leaflet-popup-close-button")) || all[0] || null;
  }

  // The focus is somewhere sensible: not lost with what was drawn anew,
  // and inside the dialog or popup that is open.
  function ensure(force) {
    if (P.mode === "mouse" && !force) return;
    const ctx = context();
    const a = active();
    if (a && a !== body && ctx.root.contains(a) && (usable(a) || (a.matches('[tabindex="-1"]') && shown(a)))) return;
    let to;
    if (ctx.root !== body) to = (last && ctx.root.contains(last.el) && findAgain(last, ctx.root)) || firstIn(ctx.root);
    else to = findAgain(outside, body) || (logbook.mode === "full" || logbook.mode === "window" ? $("logbook-title") : selectedTab());
    // Found again where the reader is: no scroll back to it.
    if (ctx.root === body) to?.focus({ preventScroll: true, focusVisible: true });
    else focusOn(to);
  }
  // A redraw that takes the focused control away (the logbook's live
  // updates, once a second) gives it back before the next frame.
  new MutationObserver(() => {
    if (P.mode !== "mouse" && (!active() || active() === body) && last) ensure();
  }).observe(body, { childList: true, subtree: true });
  const soon = () => { setTimeout(ensure, 40); setTimeout(ensure, 400); };

  // The nearest of `list` from the box `from` towards `dir`. `inRow`: left
  // and right only to what is level with it.
  function nearest(from, list, dir, inRow) {
    const up = dir === "up" || dir === "down";
    let best = null, score = Infinity;
    for (const e of list) {
      const r = rectOf(e);
      const sx = Math.min(from.width, r.width) / 2, sy = Math.min(from.height, r.height) / 2;
      const dx = r.left + r.width / 2 - from.left - from.width / 2, dy = r.top + r.height / 2 - from.top - from.height / 2;
      let gap;
      // (A button inside a wider control, a fold's "show" in its heading,
      // is beside it too.)
      const within = (i, o) => i.left >= o.left - 1 && i.right <= o.right + 1 && i.top >= o.top - 8 && i.bottom <= o.bottom + 8;
      const nested = !up && (within(r, from) || within(from, r));
      if (dir === "right") { if ((r.left < from.right - sx && !nested) || dx <= 1) continue; gap = r.left - from.right; }
      else if (dir === "left") { if ((r.right > from.left + sx && !nested) || dx >= -1) continue; gap = from.left - r.right; }
      else if (dir === "down") { if (r.top < from.bottom - sy || dy <= 1) continue; gap = r.top - from.bottom; }
      else { if (r.bottom > from.top + sy || dy >= -1) continue; gap = from.top - r.bottom; }
      const ortho = up ? Math.max(0, r.left - from.right, from.left - r.right) : Math.max(0, r.top - from.bottom, from.top - r.bottom);
      if (!up && inRow && ortho > 12) continue;
      // Up and down take the next row; what is off to the side counts its
      // distance too. Left and right stay level.
      const s = Math.max(0, gap) + (up ? ortho * 0.6 + Math.abs(dx) * 0.02 : ortho * 4 + Math.abs(dy) * 0.2);
      if (s < score) { score = s; best = e; }
    }
    return best;
  }

  // Scrolls what `e` is in a step towards `dir`; false at its end.
  function scrollStep(e, dir) {
    if (dir !== "up" && dir !== "down") return false;
    const s = scrollerOf(e) || (e.scrollHeight > e.clientHeight + 1 ? e : null);
    if (!s) return false;
    const before = s.scrollTop;
    s.scrollTop += (dir === "down" ? 1 : -1) * Math.max(80, Math.round(s.clientHeight * 0.4));
    return s.scrollTop !== before;
  }

  // Where the focus goes from here towards `dir`, or null.
  function neighbour(a, dir, ctx = context()) {
    // (The map is no control among the others: it is gone to from the panel
    // beside it, below.)
    const all = candidates(ctx.root).filter((e) => e !== a && e !== mapBox);
    const from = rectOf(a);
    if (ctx.root !== body) return nearest(from, all, dir, true) || nearest(from, all, dir, false);
    const zone = zoneOf(a);
    const vertical = selectedTab()?.parentElement.getAttribute("aria-orientation") === "vertical";
    // Into the pane from the tabs' rail, and back.
    if (zone === "rail" && vertical && dir === "right") {
      const pane = all.filter((e) => zoneOf(e) === "panel" && e.closest(".panel-content"));
      const y = from.top;
      const level = (e) => Math.abs(rectOf(e).top - y);
      const to = pane.sort((p, q) => level(p) - level(q))[0];
      if (to) return to;
    }
    let to = nearest(from, all.filter((e) => zoneOf(e) === zone), dir, true);
    // The logbook's section links between its head and what follows: up and
    // down stop at them. (Scrolled, they lie over the text: passed by.)
    if (zone === "logbook" && (dir === "up" || dir === "down")) {
      const link = nearest(from, all.filter((e) => zoneOf(e) === "sections"), dir, true);
      const above = dir === "up" ? to : a;
      if (link && above && onScreen(above) && rectOf(above).bottom <= rectOf(link).top
        && (!to || dir === "up" || rectOf(link).top < rectOf(to).top)) to = link;
    }
    if (!to && zone === "panel" && dir === "left" && vertical) to = selectedTab();
    // Off the panel (or the logbook beside the map) towards the map.
    if (!to && a !== mapBox && shown(mapBox) && dir === towardsMap(zone, vertical)) to = mapBox;
    return to || nearest(from, all.filter((e) => zoneOf(e) !== zone), dir, false);
  }

  function towardsMap(zone, vertical) {
    if (zone === "panel") return vertical ? "right" : "up";
    if (zone === "logbook" && logbook.mode === "side") {
      return $("logbook").getBoundingClientRect().left > mapBox.getBoundingClientRect().left ? "left" : "right";
    }
    return null;
  }

  // A number field: a step up or down.
  function stepNumber(e, by) {
    try { if (by > 0) e.stepUp(); else e.stepDown(); } catch { return; }
    e.dispatchEvent(new Event("input", { bubbles: true }));
    e.dispatchEvent(new Event("change", { bubbles: true }));
  }

  // The focused control; found again first where a redraw (the logbook's
  // live updates, a list) took it away. Null when there is none.
  function held(ctx) {
    const at = () => { const a = active(); return a && a !== body && ctx.root.contains(a) && shown(a) ? a : null; };
    if (at()) return at();
    const had = !!last;
    ensure(true);
    return had ? at() : null;
  }

  function move(dir) {
    const ctx = context();
    const a = held(ctx);
    if (!a) return;
    const sideways = dir === "left" || dir === "right";
    if (sideways && a.matches('input[type="number"]')) { stepNumber(a, dir === "right" ? 1 : -1); return; }
    if (sideways && a.id === "lb-divider") {
      a.dispatchEvent(new KeyboardEvent("keydown", { key: dir === "left" ? "ArrowLeft" : "ArrowRight", bubbles: true, cancelable: true }));
      return;
    }
    // Scrolled away from it (the right stick): from what is in sight.
    if (a !== mapBox && !onScreen(a)) {
      const seen = candidates(ctx.root).filter((e) => zoneOf(e) === zoneOf(a) && onScreen(e));
      if (seen.length) { focusOn(dir === "up" ? seen[seen.length - 1] : seen[0]); return; }
      // Nothing in sight: read on from here, never back to where the focus
      // was left (a redraw can put it on a control far above).
      if (scrollStep(a, dir)) return;
    }
    const to = neighbour(a, dir, ctx);
    const s = scrollerOf(a);
    // A long stretch without controls is read, not jumped over; and the
    // end of a list is scrolled to before the focus leaves it.
    if (s && !sideways) {
      const gap = to && s.contains(to) ? Math.abs(rectOf(to).top - rectOf(a).top) : Infinity;
      if (gap > s.clientHeight * 0.75 && scrollStep(a, dir)) return;
    }
    if (to) focusOn(to);
  }

  // --- a list to pick from (a <select>, a colour) -----------------------------------

  let pickerFrom = null;
  function openPicker(from, title, labels, current, choose) {
    closePicker(false);
    pickerFrom = from;
    picker = el("div", { id: "pad-picker", role: "dialog", "aria-label": title },
      el("h2", { textContent: title }),
      el("div", { class: "pad-options" }, ...labels.map((label, i) => el("button", {
        type: "button", textContent: label, "aria-pressed": String(i === current),
        onclick: () => { closePicker(true); choose(i); },
      }))),
      el("button", { type: "button", class: "small link pad-cancel", textContent: "Cancel", onclick: () => closePicker(true) }));
    (from.closest("dialog") || body).append(picker);
    focusOn(picker.querySelectorAll(".pad-options button")[Math.max(0, current)]);
    refresh();
  }
  function closePicker(back) {
    if (!picker) return;
    picker.remove();
    picker = null;
    if (back && pickerFrom?.isConnected) focusOn(pickerFrom);
    refresh();
  }
  const labelFor = (e) => e.getAttribute("aria-label") || e.closest("label")?.textContent.trim().replace(/\s+/g, " ") || "Choose";
  function openSelect(e) {
    openPicker(e, labelFor(e), [...e.options].map((o) => o.textContent), e.selectedIndex, (i) => {
      e.selectedIndex = i;
      e.dispatchEvent(new Event("change", { bubbles: true }));
    });
  }
  const COLOURS = [["Gold", "#d8b45a"], ["Orange", "#ff8750"], ["Red", "#ff5a4d"], ["Pink", "#ff7ac0"], ["Violet", "#b88cff"],
    ["Blue", "#59a7ff"], ["Teal", "#4fe0d0"], ["Green", "#7ee06a"], ["White", "#ffffff"]];
  function openColours(e) {
    openPicker(e, labelFor(e), COLOURS.map((c) => c[0]), COLOURS.findIndex((c) => c[1] === e.value.toLowerCase()), (i) => {
      e.value = COLOURS[i][1];
      e.dispatchEvent(new Event("input", { bubbles: true }));
      e.dispatchEvent(new Event("change", { bubbles: true }));
    });
  }

  // --- the map and its cross ----------------------------------------------------------

  const cursor = el("div", { id: "pad-cursor", hidden: true, "aria-hidden": "true" },
    el("span", { class: "pad-cross" }), el("span", { class: "pad-cursor-name", hidden: true }));
  $("mapwrap").append(cursor);

  // The marker under the cross: what a click there would be meant for.
  function target() {
    const size = map.getSize(), centre = L.point(size.x / 2, size.y / 2);
    const box = mapBox.getBoundingClientRect();
    let best = null, score = Infinity;
    const hit = document.elementFromPoint(box.left + centre.x, box.top + centre.y);
    map.eachLayer((l) => {
      if (!(l instanceof L.Marker || l instanceof L.CircleMarker) || l.options.interactive === false) return;
      let at, radius;
      if (l instanceof L.Marker) {
        const e = l.getElement();
        if (!e || !shown(e)) return;
        const r = e.getBoundingClientRect();
        at = L.point(r.left + r.width / 2 - box.left, r.top + r.height / 2 - box.top);
        radius = Math.min(r.width, r.height) / 2;
      } else {
        at = map.latLngToContainerPoint(l.getLatLng());
        radius = l.options.radius || 8;
      }
      const d = at.distanceTo(centre);
      if (d - radius > 14) return;
      // Of two on one spot, the one a click would reach.
      const s = l instanceof L.Marker && l.getElement().contains(hit) ? -1 : d;
      if (s < score) { score = s; best = l; }
    });
    return best;
  }
  function targetName(t) {
    const tip = t.getTooltip && t.getTooltip();
    let text = t.options.title || "";
    if (!text && tip) {
      const c = tip.getContent();
      text = typeof c === "string" ? c : c.textContent;
    }
    if (!text && t.flag !== undefined) {
      const entry = window.codexItems?.items.file?.entries.find((e) => e.flag === t.flag);
      if (entry && window.codexItems.namesShown(entry)) text = entry.items.map((i) => i.name).join(", ");
    }
    return text.replace(/ \((drag to move it|stays on [^)]*)\)$/, "") || "A marker";
  }

  // In Select mode: the first corner of the box, its second under the cross.
  let corner = null, cornerBox = null;
  function dropCorner() {
    corner = null;
    cornerBox?.remove();
    cornerBox = null;
  }
  function takeCorner() {
    const c = map.getCenter();
    if (!corner) {
      corner = c;
      cornerBox = L.rectangle(L.latLngBounds(c, c), { color: "#ffc850", weight: 2, dashArray: "4 4", fillOpacity: 0.08,
        interactive: false, className: "select-rect" }).addTo(map);
      paintCursor();
      return;
    }
    const bounds = L.latLngBounds(corner, c);
    const a = map.latLngToContainerPoint(bounds.getNorthWest()), b = map.latLngToContainerPoint(bounds.getSouthEast());
    dropCorner();
    if (Math.abs(a.x - b.x) > 6 && Math.abs(a.y - b.y) > 6) window.codexSelect.offerIn(bounds, "the box drawn");
  }
  map.on("move", () => cornerBox?.setBounds(L.latLngBounds(corner, map.getCenter())));

  let cursorTimer = null;
  function paintCursor() {
    clearTimeout(cursorTimer);
    cursorTimer = null;
    if (corner && plan.mode !== "select") dropCorner();
    const on = P.mode !== "mouse" && active() === mapBox && !popupEl();
    cursor.hidden = !on;
    if (!on) return;
    const t = target();
    cursor.classList.toggle("on-target", !!t);
    const name = cursor.querySelector(".pad-cursor-name");
    const text = corner ? "Second corner" : t ? targetName(t) : "";
    name.textContent = text;
    name.hidden = !text;
  }
  // (Not on every frame of a pan: at most every 80 ms.)
  const cursorSoon = () => { if (!cursorTimer) cursorTimer = setTimeout(paintCursor, 80); };
  map.on("move zoomend moveend layeradd layerremove", cursorSoon);
  mapBox.addEventListener("focus", () => refresh());
  mapBox.addEventListener("blur", () => setTimeout(refresh, 0));

  function pan(dx, dy) {
    followBox.checked = false;
    map.panBy([dx, dy], { animate: false });
  }
  function zoom(by) {
    map.setZoom(map.getZoom() + by, { animate: false });
  }
  function toMap() {
    if (!shown(mapBox)) return;
    window.codexPanel.map();
    focusOn(mapBox);
  }
  let lastPanel = null;
  document.addEventListener("focusin", (ev) => { if (ev.target.closest?.("#panel")) lastPanel = describe(ev.target); });
  function toPanel() {
    window.codexPanel.open();
    focusOn(findAgain(lastPanel, $("panel")) || selectedTab());
  }

  const fireAt = (layer, type, latlng) => layer.fire(type, { latlng, containerPoint: map.latLngToContainerPoint(latlng),
    layerPoint: map.latLngToLayerPoint(latlng), originalEvent: new MouseEvent(type) });

  // The popup about to open gets the focus on this.
  let wanted = null;
  // A: what is under the cross, as a click.
  function mapPress() {
    if (plan.mode === "select") return takeCorner();
    const t = target();
    if (t) fireAt(t, "click", t.getLatLng());
    else if (plan.mode) fireAt(map, "click", map.getCenter());
    else return goHere();
    soon();
    cursorSoon();
  }
  // X: "Go here" for what is under the cross, as a right-click.
  // (In Select mode: everything in view, without a box.)
  function goHere() {
    if (plan.mode === "select") {
      dropCorner();
      $("modehint-view").click();
      return soon();
    }
    const t = target();
    const at = t ? t.getLatLng() : map.getCenter();
    wanted = ".go-here, .wp-pop-next";
    if (t && t.listens("contextmenu")) fireAt(t, "contextmenu", at);
    else fireAt(map, "contextmenu", at);
    soon();
  }
  map.on("popupopen", () => {
    if (P.mode === "mouse") return;
    setTimeout(() => {
      const p = popupEl();
      if (!p) return;
      const want = wanted && [...p.querySelectorAll(wanted)].find(usable);
      wanted = null;
      if (want || !p.contains(active())) focusOn(want || firstIn(p));
      refresh();
    }, 30);
  });
  map.on("popupclose", () => { if (P.mode !== "mouse") soon(); });

  // --- the buttons ------------------------------------------------------------------

  function press() {
    const ctx = context();
    if (ctx.name === "map") return mapPress();
    const a = held(ctx);
    if (!a) return;
    if (a.tagName === "SELECT") return openSelect(a);
    if (a.matches('input[type="color"]')) return openColours(a);
    if (a.matches('input[type="number"]') || a.id === "lb-divider") return;
    // A field: Steam's own keyboard types into it.
    if (a.matches(TEXT)) { a.click(); a.focus(); return; }
    if (typeof a.click === "function") a.click();
    else a.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    soon();
  }

  // B: one step back.
  function back() {
    if (picker) return closePicker(true);
    const ctx = context();
    const a = active();
    if (ctx.name === "dialog") {
      if (ctx.root.tagName === "DIALOG") ctx.root.close();
      else window.codexSelect.closeOffer();
    } else if (ctx.name === "popup") {
      const up = [...ctx.root.querySelectorAll(".detail-back")].find(usable);
      if (up) up.click();
      else if (asking) closeAsk();
      else map.closePopup();
    } else if (corner) {
      dropCorner();
      paintCursor();
    } else if (a?.closest?.(".wp-row")?.querySelector('.wp-more[aria-expanded="true"]')) {
      const more = a.closest(".wp-row").querySelector(".wp-more");
      more.click();
      focusOn(more);
    } else if (asking) closeAsk();
    else if (plan.mode) setMode(plan.mode, false);
    else if (!$("layers-body").hidden) {
      window.codexLayers.setOpen(false, true);
      focusOn($("layers-toggle"));
    } else if (logbook.mode === "full") {
      if (!logbookView.escape()) closeLogbook();
    } else if (logbook.mode === "window") logbookView.escape();
    else if (a && $("logbook").contains(a)) {
      if (!logbookView.escape()) toMap();
    } else if (a === mapBox) toPanel();
    else if (a?.closest?.("#panel .tabs")) {
      if (!body.classList.contains("panel-closed")) $("panel-toggle").click();
      toMap();
    } else if (a && $("panel").contains(a)) focusOn(selectedTab());
    else toMap();
    soon();
  }

  // LB/RB: the sidebar's tabs; in the logbook, its sections.
  function nextTab(by) {
    if (logbook.mode === "full" || logbook.mode === "window") return nextSection(by);
    const tabs = [...document.querySelectorAll('#panel .tabs [role="tab"]')].filter((t) => !t.hidden);
    const i = tabs.indexOf(selectedTab());
    const to = tabs[(i + by + tabs.length) % tabs.length];
    window.codexPanel.open();
    to.click();
    focusOn(to);
  }
  let section = null;
  function nextSection(by) {
    const links = [...$("lb-section-nav").querySelectorAll("a")];
    if (!links.length) return;
    const ids = links.map((l) => l.getAttribute("href").slice(1));
    const view = $("logbook").getBoundingClientRect();
    // The one the reader is in: that of the focus if in sight, else the
    // last whose top is past the view's.
    let i = ids.findIndex((id) => id === section && $(id)?.contains(active()) && onScreen(active()));
    if (i < 0) i = ids.reduce((n, id, k) => ($(id) && $(id).getBoundingClientRect().top < view.top + 90 ? k : n), -1);
    i = Math.max(0, Math.min(ids.length - 1, i + by));
    section = ids[i];
    links[i].click();
    const at = $(section);
    if (!at) return;
    let to = candidates(at).find(onScreen);
    if (!to) {
      to = at.querySelector("h3") || at;
      to.tabIndex = -1;
    }
    to.focus({ preventScroll: true, focusVisible: true });
  }
  function nextMap(by) {
    const maps = MAPS.filter((n) => !$(`maptab-${n}`).hidden);
    const to = maps[(maps.indexOf(shownMap) + by + maps.length) % maps.length];
    const onMap = active() === mapBox;
    $(`maptab-${to}`).click();
    if (onMap) focusOn(mapBox);
    soon();
  }

  // Buttons 0 to 11 (the D-pad, 12 to 15, moves).
  function button(i) {
    const ctx = context();
    const modal = ctx.root !== body;
    if (i === 0) press();
    else if (i === 1) back();
    else if (i === 2) {
      if (ctx.name === "map") goHere();
      else if (ctx.name === "popup") {
        const go = [...ctx.root.querySelectorAll(".go-here")].find(usable);
        if (go) { go.click(); soon(); }
      }
    } else if (modal) return;
    else if (i === 4 || i === 5) nextTab(i === 4 ? -1 : 1);
    else if (LOGBOOK_WINDOW) return;
    else if (i === 6 || i === 7) nextMap(i === 6 ? -1 : 1);
    else if (i === 8) {
      if (usable($("lb-split-toggle"))) $("lb-split-toggle").click();
      else toast("The split view needs a window at least 1000 px wide.");
      soon();
    } else if (i === 9) {
      $("logbook-open").click();
      soon();
    } else if (i === 10) {
      $("locate")?.click();
      toast("Following you.");
    } else if (i === 11) {
      // The route the guide follows, in its best order from here (its
      // button is there only with two or more waypoints ahead).
      if (!activeRoute()) toast("Follow a route first: its best order is found from where you are.");
      else window.codexSelect.reorder();
    }
  }

  // --- the Gamepad API ------------------------------------------------------------------

  const REPEAT_FIRST = 380, REPEAT = 120, DEAD = 0.18, STICK_ON = 0.55, STICK_OFF = 0.35, PAN_PX_S = 900;
  let downNow = new Set(), ignore = new Set(), heldDir = null, repeatAt = 0, tick = 0, yUsed = false, zoomAt = 0, restSticks = false;

  function readPads() {
    let pads = [];
    try { pads = [...(navigator.getGamepads?.() || [])].filter((p) => p && p.connected !== false); } catch { /* not allowed here */ }
    const here = new Set(pads.map(padKey));
    for (const k of rested.keys()) if (!here.has(k)) rested.delete(k);
    return pads;
  }

  // A device's sticks, each only from when it was first seen at rest: some
  // mice count as a joystick and read as held in a corner until their stick
  // is touched, which would hold down every other controller's stick too.
  const rested = new Map(); // device -> [left stick, right stick]
  const padKey = (p) => `${p.index}|${p.id}`;
  function sticks(p) {
    const ok = rested.get(padKey(p)) || [false, false];
    rested.set(padKey(p), ok);
    return [0, 1, 2, 3].map((i) => {
      const s = i >> 1;
      if (!ok[s]) ok[s] = Math.hypot(p.axes[2 * s] || 0, p.axes[2 * s + 1] || 0) <= STICK_OFF;
      return ok[s] ? p.axes[i] || 0 : 0;
    });
  }

  // Whether the page answers the controller now, and a button or a stick
  // of it is held.
  const listening = () => settings.on && document.visibilityState === "visible" && document.hasFocus();
  const busy = () => listening() && readPads().some((p) => p.buttons.some((b) => b.pressed || b.value > 0.5)
    || sticks(p).some((v) => Math.abs(v) > STICK_ON));

  // Right stick: what is read scrolls, else the map moves.
  function rightStick(x, y, dt, now) {
    if (downNow.has(3)) {
      // Y held: up and down zooms.
      if (Math.abs(y) > 0.5 && now >= zoomAt && shown(mapBox)) {
        yUsed = true;
        zoom(y < 0 ? 0.25 : -0.25);
        zoomAt = now + 100;
      }
      return;
    }
    const curve = (v) => (Math.abs(v) < DEAD ? 0 : Math.sign(v) * ((Math.abs(v) - DEAD) / (1 - DEAD)) ** 2);
    const dx = curve(x) * PAN_PX_S * dt / 1000, dy = curve(y) * PAN_PX_S * dt / 1000;
    const ctx = context();
    if (ctx.root !== body) {
      const box = [ctx.root, ...ctx.root.querySelectorAll("*")].find((e) => e.scrollHeight > e.clientHeight + 1
        && /(auto|scroll)/.test(getComputedStyle(e).overflowY));
      if (box) { box.scrollTop += dy; return; }
      if (ctx.name !== "popup") return;
    }
    if (logbook.mode === "full" || logbook.mode === "window") { $("logbook").scrollTop += dy; return; }
    if (ctx.name !== "popup" && active() !== mapBox) toMap();
    pan(dx, dy);
  }

  function poll() {
    const now = performance.now();
    const dt = Math.min(100, tick ? now - tick : 0);
    tick = now;
    const pads = readPads();
    P.pads = pads;
    const down = new Set();
    const axes = [0, 0, 0, 0];
    for (const p of pads) {
      p.buttons.forEach((b, i) => { if (b.pressed || b.value > 0.5) down.add(i); });
      sticks(p).forEach((v, i) => { if (Math.abs(v) > Math.abs(axes[i])) axes[i] = v; });
      if (p.buttons.some((b) => b.pressed)) P.padId = p.id;
    }
    if (pads.length && !pads.some((p) => p.id === P.padId)) P.padId = pads[0].id;
    for (const i of down) {
      if (!downNow.has(i)) { P.lastButton = i; P.sawPad = true; }
    }
    // A page behind the game or another window leaves the controller
    // alone; what was held when it came back does nothing.
    if (!listening()) {
      ignore = new Set(down);
      downNow = down;
      heldDir = null;
      restSticks = axes.some((v) => Math.abs(v) > DEAD);
      return;
    }
    if (restSticks) {
      if (axes.some((v) => Math.abs(v) > DEAD)) axes.fill(0);
      else restSticks = false;
    }
    ignore = new Set([...ignore].filter((i) => down.has(i)));
    const pressed = [...down].filter((i) => !downNow.has(i) && !ignore.has(i));
    const released = [...downNow].filter((i) => !down.has(i));
    downNow = down;
    const [lx, ly, rx, ry] = axes;
    if (pressed.length || Math.hypot(rx, ry) > 0.35 || Math.hypot(lx, ly) > STICK_ON) setNav("pad");

    for (const i of pressed) {
      if (i === 3) yUsed = false;
      else if (i < 12) button(i);
    }
    // Y acts when let go, unless it was held for zooming.
    if (released.includes(3) && !yUsed && P.mode === "pad" && context().root === body && !LOGBOOK_WINDOW) {
      if (active() === mapBox) toPanel();
      else toMap();
    }

    // The D-pad and the left stick: a step at once, then repeating; on the
    // map they pan.
    const dpad = down.has(12) && !ignore.has(12) ? "up" : down.has(13) && !ignore.has(13) ? "down"
      : down.has(14) && !ignore.has(14) ? "left" : down.has(15) && !ignore.has(15) ? "right" : null;
    const stick = Math.hypot(lx, ly) > (heldDir ? STICK_OFF : STICK_ON)
      ? Math.abs(lx) > Math.abs(ly) ? (lx > 0 ? "right" : "left") : (ly > 0 ? "down" : "up") : null;
    const dir = dpad || stick;
    if (dir && downNow.has(3)) {
      if (now >= zoomAt && (dir === "up" || dir === "down") && shown(mapBox)) { yUsed = true; zoom(dir === "up" ? 0.25 : -0.25); zoomAt = now + 150; }
    } else if (dir && context().name === "map") {
      const [x, y] = { up: [0, -1], down: [0, 1], left: [-1, 0], right: [1, 0] }[dir];
      // At least a step, so a tap moves too.
      const step = dir !== heldDir ? 40 : now >= repeatAt ? PAN_PX_S * 0.6 * dt / 1000 : 0;
      if (dir !== heldDir) repeatAt = now + 200;
      if (step) pan(x * step, y * step);
    } else if (dir && (dir !== heldDir || now >= repeatAt)) {
      repeatAt = now + (dir !== heldDir ? REPEAT_FIRST : REPEAT);
      move(dir);
    }
    heldDir = dir;

    if (Math.hypot(rx, ry) > DEAD) rightStick(rx, ry, dt, now);
  }

  // --- keys ----------------------------------------------------------------------------

  const ARROWS = { ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right" };
  const atEdge = (e, dir) => (dir === "up" ? e.value.slice(0, e.selectionStart).indexOf("\n") < 0
    : e.value.indexOf("\n", e.selectionEnd) < 0);

  window.addEventListener("keydown", (e) => {
    if (!settings.on || !e.isTrusted || e.ctrlKey || e.altKey || e.metaKey) return;
    if (ARROWS[e.key] || ["Enter", " ", "Escape", "Tab", "PageUp", "PageDown"].includes(e.key)) {
      P.lastKeys = [...P.lastKeys, e.key === " " ? "Space" : e.key].slice(-4);
    }
    const t = e.target instanceof Element ? e.target : body;
    const onMap = t === mapBox;
    const take = () => { e.preventDefault(); e.stopImmediatePropagation(); };
    const dir = ARROWS[e.key];
    // A key that comes while the controller is held down is the same press,
    // sent as a key too (Steam's layout for its overlay): the controller's
    // own reading acts, once.
    if ((dir || e.key === "Enter" || e.key === " " || e.key === "Escape") && busy()) {
      take();
      poll();
      return;
    }
    if (dir) {
      const sideways = dir === "left" || dir === "right";
      // A field keeps its caret, the divider its width.
      if (sideways && (t.matches(TEXT) || t.id === "lb-divider")) return;
      if (t.matches("textarea") && !sideways && !atEdge(t, dir)) return;
      setNav("keys");
      if (onMap && !popupEl() && !picker) {
        take();
        const [x, y] = { up: [0, -1], down: [0, 1], left: [-1, 0], right: [1, 0] }[dir];
        const step = e.shiftKey ? 240 : 60;
        pan(x * step, y * step);
        return;
      }
      // Along a row or column of tabs ui.js moves and selects; past its
      // end, out of it, where something is there.
      const tabs = t.closest('[role="tablist"]');
      if (tabs && !picker && (tabs.getAttribute("aria-orientation") === "vertical") !== sideways) {
        const list = [...tabs.querySelectorAll('[role="tab"]')].filter((x) => !x.hidden);
        const end = dir === "left" || dir === "up" ? list[0] : list[list.length - 1];
        const out = t === end && neighbour(t, dir);
        if (!out || tabs.contains(out)) return;
      }
      take();
      move(dir);
      return;
    }
    if (e.key === "Enter" || e.key === " ") {
      if (onMap) {
        setNav("keys");
        take();
        if (e.repeat) return;
        if (e.key === "Enter") mapPress();
        else goHere();
      } else if (P.mode === "keys") {
        if (t.tagName === "SELECT") { take(); openSelect(t); }
        else if (t.matches('input[type="color"]')) { take(); openColours(t); }
        // (Space ticks a box by itself.)
        else if (e.key === "Enter" && t.matches('input[type="checkbox"], input[type="radio"]')) { take(); t.click(); }
        soon();
      }
      return;
    }
    if (e.key === "Escape") {
      const ctx = context();
      if (ctx.name === "picker" || (ctx.name === "popup" && (P.mode !== "mouse" || ctx.root.contains(t)))) { take(); back(); }
      else if (onMap && P.mode === "keys" && !plan.mode) { take(); back(); }
      else if (P.mode !== "mouse") soon();
      return;
    }
    // On the map PageUp and PageDown zoom (in a dungeon's plan they change
    // the floor, dungeon.js).
    if ((e.key === "PageUp" || e.key === "PageDown") && onMap && !window.codexDungeon?.shown()) {
      setNav("keys");
      take();
      zoom(e.key === "PageUp" ? 0.5 : -0.5);
    }
  }, true);

  // --- which is in use -----------------------------------------------------------------

  let pointer = null;
  // While a button of the pointer is down, the hint bar stays where it is:
  // the page grows when it goes, and the release would land beside what was
  // pressed.
  let holding = false;
  addEventListener("pointerdown", (e) => { if (e.isTrusted) { holding = true; setNav("mouse"); } }, true);
  for (const type of ["pointerup", "pointercancel"]) {
    addEventListener(type, () => { if (holding) setTimeout(() => { holding = false; paintHints(); }); }, true);
  }
  addEventListener("wheel", () => setNav("mouse"), { capture: true, passive: true });
  addEventListener("pointermove", (e) => {
    const was = pointer;
    pointer = [e.screenX, e.screenY];
    if (was && Math.hypot(e.screenX - was[0], e.screenY - was[1]) > 3 && !busy()) setNav("mouse");
  }, true);

  let watch = null;
  function setNav(mode) {
    if (P.mode === mode) return;
    P.mode = mode;
    body.classList.toggle("nav-pad", mode === "pad");
    body.classList.toggle("nav-keys", mode === "keys");
    body.classList.toggle("navving", mode !== "mouse");
    clearInterval(watch);
    watch = mode === "mouse" ? null : setInterval(() => { ensure(); refresh(); }, 250);
    if (mode === "mouse") { closePicker(false); dropCorner(); }
    refresh();
  }

  // --- the hints -------------------------------------------------------------------------

  const GLYPHS = {
    ps: { a: "✕", b: "○", x: "□", y: "△", lb: "L1", rb: "R1", lt: "L2", rt: "R2", start: "Options", select: "Create" },
    xbox: { a: "A", b: "B", x: "X", y: "Y", lb: "LB", rb: "RB", lt: "LT", rt: "RT", start: "Menu", select: "View" },
  };
  const FAMILY_NAME = { ps: "PlayStation", xbox: "Xbox" };
  const family = () => (settings.glyphs !== "auto" ? settings.glyphs
    : /054c|dualsense|dualshock|playstation|sony/i.test(P.padId) ? "ps" : "xbox");

  // [keys, what they do] for where the controller is.
  function hintsFor() {
    const ctx = context();
    const a = active();
    const value = a?.matches?.('input[type="number"], #lb-divider');
    const g = GLYPHS[family()];
    const pad = P.mode === "pad";
    const full = logbook.mode === "full" || logbook.mode === "window";
    const k = pad ? { move: ["D-pad"], a: [g.a], b: [g.b] } : { move: ["←↑↓→"], a: ["Enter"], b: ["Esc"] };
    const best = activeRoute() ? [[["R3"], "Best order"]] : [];
    if (ctx.name === "map") {
      const open = plan.mode === "select" ? (corner ? "Take the box" : "First corner") : plan.mode ? "Add here" : "Open";
      const there = plan.mode === "select" ? "Everything in view" : "Go here";
      return pad ? [[k.a, open], [[g.x], there], [["Right stick"], "Pan"], [[`Hold ${g.y} + stick`], "Zoom"], [[g.y], "Panel"],
        [[g.lt, g.rt], "Map"], [["L3"], "Follow me"], ...best, [k.b, "Back"]]
        : [[k.move, "Pan"], [k.a, open], [["Space"], there], [["PgUp", "PgDn"], "Zoom"], [k.b, plan.mode ? "Done" : "Panel"]];
    }
    const list = [[k.move, "Move"], [k.a, "Select"]];
    if (value) list.push([pad ? ["◀", "▶"] : ["←", "→"], "Change"]);
    if (ctx.name === "popup") {
      if (pad && ctx.root.querySelector(".go-here")) list.push([[g.x], "Go here"]);
      list.push([k.b, "Close"]);
    } else if (ctx.name === "dialog" || ctx.name === "picker") list.push([k.b, "Close"]);
    else {
      list.push([k.b, full ? "Back to map" : "Back"]);
      if (pad) {
        list.push([[g.lb, g.rb], full ? "Sections" : "Tabs"]);
        if (full) list.push([["Right stick"], "Scroll"]);
        if (!LOGBOOK_WINDOW) {
          if (!full) list.push([[g.lt, g.rt], "Map"], [[g.y], "Map view"], [["L3"], "Follow me"], ...best);
          list.push([[g.start], "Logbook"]);
          if (shown($("lb-split-toggle"))) list.push([[g.select], "Split view"]);
        }
      }
    }
    return list;
  }

  const bar = el("div", { id: "pad-hints", hidden: true, role: "note", "aria-label": "Controller buttons" });
  body.append(bar);
  let drawn = "";
  function paintHints() {
    const on = P.mode !== "mouse";
    if (!on) { bar.hidden = !holding || bar.hidden; drawn = ""; return; }
    bar.hidden = false;
    const list = hintsFor();
    const key = JSON.stringify([list, P.mode, family()]);
    if (key === drawn) return;
    drawn = key;
    const had = bar.contains(active());
    const items = list.map(([keys, what]) => el("span", { class: "pad-hint" },
      ...keys.map((k) => el("kbd", { textContent: k })), el("span", { textContent: what })));
    if (P.mode === "pad") {
      items.push(el("button", { type: "button", class: "pad-glyphs", textContent: `${FAMILY_NAME[family()]} buttons`,
        title: "Switch between PlayStation and Xbox button names",
        onclick: () => { settings.glyphs = family() === "ps" ? "xbox" : "ps"; keep(); refresh(); } }));
    }
    bar.replaceChildren(...items);
    if (had) focusOn(bar.querySelector("button"));
  }

  // A button by its number, as this controller names it.
  function buttonName(i) {
    const g = GLYPHS[family()];
    return [g.a, g.b, g.x, g.y, g.lb, g.rb, g.lt, g.rt, g.select, g.start, "L3", "R3",
      "D-pad up", "D-pad down", "D-pad left", "D-pad right", "Home", "Touchpad"][i] || (i < 0 ? "none" : String(i));
  }

  // The Position tab: what this browser sees of the controller.
  const box = $("pad-on");
  box.checked = settings.on;
  box.addEventListener("change", () => {
    settings.on = box.checked;
    keep();
    if (!settings.on) setNav("mouse");
  });
  function paintState() {
    if ($("pane-position").hidden) return;
    const seen = readPads().map((p) => `${p.id}${p.mapping === "standard" ? "" : " (not the standard layout)"}`);
    const keys = P.lastKeys.length > 0;
    const verdict = P.sawPad && keys ? "It arrives both as a gamepad and as keys. A press acts once."
      : P.sawPad ? "The controller reaches the page as a gamepad: nothing to set up."
        : keys ? "Keys arrive (from Steam's layout for the controller, or a keyboard): they work the page."
          : "Nothing has arrived yet. If the controller only moves a mouse pointer, it is not reaching the page as either.";
    for (const [id, text] of [["pad-seen", seen.join("; ") || "none"], ["pad-button", buttonName(P.lastButton)],
      ["pad-keys", P.lastKeys.join(", ") || "none"], ["pad-focus", document.hasFocus() ? "yes" : "no"],
      ["pad-state", verdict]]) {
      if ($(id).textContent !== text) $(id).textContent = text;
    }
  }
  setInterval(paintState, 300);

  function refresh() {
    paintHints();
    cursorSoon();
  }

  setInterval(poll, 30);

  // `?controller` in the address opens on the readout, for trying a
  // controller that may not work the page yet (Steam's overlay).
  if (!LOGBOOK_WINDOW && options.has("controller")) {
    showTab("position");
    // Again while the lines above it are filled in, until the player acts.
    const show = new ResizeObserver(() => $("pad-title").scrollIntoView({ block: "start" }));
    show.observe($("pane-position"));
    const done = () => show.disconnect();
    for (const e of ["wheel", "pointerdown", "keydown"]) addEventListener(e, done, { once: true, passive: true });
    setTimeout(done, 4000);
  }

  // For the page test.
  window.codexPad = { state: P, settings, move, press, back, neighbour, candidates, context, target, zoneOf, rectOf, poll };
})();
