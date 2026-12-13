// Wayfarer’s Codex page: many places at once, in their best order (stage 53).
//
// "Add all" wherever places are shown together: a dungeon's or a legacy
// dungeon's popup (its items, graces and bosses), the Items tab (what the
// filters or the search show in the map's view) and a box drawn on the map
// in Select mode (what the layers show inside it; "Everything in view" does
// the same without a pointer). What is done already (items picked up,
// graces lit, bosses defeated) is left out unless asked for. A short
// summary comes first ("23 items, 2 Sites of Grace, 1 boss"): to a new
// route or to the one followed, with a limit of ORDER_MAX.
//
// The order is the server's (`POST /api/path/order`, codex-core's
// order.rs): walking distances over the same graphs as the guide, from
// the player (or, when adding to a route, from its last waypoint still
// ahead), an open tour, those no walk reaches last. "Best order" in the
// route panel does the same to the waypoints still ahead (the place of the
// last death stays first), once undoable.
//
// Uses `map`, `ll`, `$`, `shownMap`, `MAP_TITLE` from app.js; `plan`, `api`,
// `enqueue`, `toast`, `el`, `activeRoute`, `newRoute`, `putRoute`,
// `fetchData`, `waypointFrom`, `doneOf`, `isWalked`, `wpTitle`,
// `fmtDistance`, `setMode`, `mapOf` from plan.js.
"use strict";

(() => {
  // As the server's MAX_ORDER_POINTS.
  const ORDER_MAX = 150;
  const WORDS = {
    item: ["item", "items"], grace: ["Site of Grace", "Sites of Grace"], boss: ["boss", "bosses"], place: ["place", "places"],
  };
  const count = (n, kind) => `${n} ${WORDS[kind][n === 1 ? 0 : 1]}`;

  // --- what is offered ------------------------------------------------------------

  // A candidate: { kind, name, x, y, h, map, dungeon, grace, done, key }.
  // The same spot or the same thing once.
  function unique(list) {
    const seen = new Set();
    return list.filter((c) => {
      const k = c.key || `${c.map}:${c.x.toFixed(1)},${c.y.toFixed(1)}`;
      if (seen.has(k)) return false;
      seen.add(k);
      return true;
    });
  }

  // Already a waypoint of the route still ahead: not added again.
  function onRoute(r, c) {
    return !!r && r.waypoints.some((w) => !doneOf(r, w) && mapOf(w) === c.map
      && Math.abs(w.x - c.x) <= 0.5 && Math.abs(w.y - c.y) <= 0.5);
  }

  const summaryText = (list) => {
    const n = { item: 0, grace: 0, boss: 0, place: 0 };
    for (const c of list) n[c.kind] = (n[c.kind] || 0) + 1;
    const parts = Object.keys(WORDS).filter((k) => n[k]).map((k) => count(n[k], k));
    return parts.length ? parts.join(", ") : "nothing";
  };

  // --- the summary ------------------------------------------------------------------

  let offer = null; // { title, all, include, from }
  const box = $("select-box");

  function closeOffer() {
    offer = null;
    box.hidden = true;
    box.replaceChildren();
  }

  // Offers `candidates` (title: where they are, "Stormveil Castle"): the
  // summary, then to a new route (named `routeName`, a quick route by
  // default) or the current one.
  function offerAll(title, candidates, routeName = "Quick route") {
    if (plan.mode === "select") setMode("select", false);
    map.closePopup();
    offer = { title, all: unique(candidates), include: false, routeName };
    drawOffer();
    const first = box.querySelector("button:not([disabled])") || box.querySelector("input");
    if (first) first.focus();
  }

  function chosen() {
    if (!offer) return [];
    return offer.all.filter((c) => offer.include || !c.done);
  }

  function drawOffer() {
    const all = offer.all;
    const done = all.filter((c) => c.done).length;
    const list = chosen();
    const r = activeRoute();
    const toCurrent = r && !isWalked(r) ? r : null;
    const fresh = toCurrent ? list.filter((c) => !onRoute(toCurrent, c)) : list;
    const tooMany = list.length > ORDER_MAX;
    const lines = [];
    lines.push(el("h2", { id: "select-title", class: "select-title", textContent: `Add all: ${offer.title}` }));
    lines.push(el("p", { class: "select-summary", textContent: list.length
      ? `${summaryText(list)}${done && !offer.include ? ` (${done} done left out)` : ""}`
      : all.length ? `Nothing left to do here: ${done} done.` : "Nothing here." }));
    if (done) {
      const cb = el("input", { type: "checkbox", id: "select-include", checked: offer.include,
        onchange: (e) => { offer.include = e.target.checked; drawOffer(); box.querySelector("#select-include").focus(); } });
      lines.push(el("label", { class: "switch select-include" }, cb, " Include what is done (picked up, lit, defeated)"));
    }
    if (tooMany) {
      lines.push(el("p", { class: "bad select-limit", textContent:
        `That is ${list.length} places: the best order is worked out for ${ORDER_MAX} at most. ` +
        "Zoom in, draw a smaller box or narrow the filters." }));
    }
    const can = list.length > 0 && !tooMany;
    const buttons = [
      el("button", { type: "button", class: "select-new", textContent: "Add to a new route", disabled: !can,
        onclick: () => run("new") }),
    ];
    if (toCurrent) {
      buttons.push(el("button", { type: "button", class: "select-current", disabled: !can || !fresh.length,
        textContent: `Add to “${toCurrent.name}”`, title: fresh.length < list.length
          ? `${list.length - fresh.length} of them are waypoints of it already` : "" }));
      buttons.at(-1).addEventListener("click", () => run("current"));
    }
    buttons.push(el("button", { type: "button", class: "small link select-cancel", textContent: "Cancel", onclick: closeOffer }));
    lines.push(el("p", { class: "muted small select-how", textContent: "They go in the order that walks the least, "
      + "from where you are (or after the route's last waypoint)." }));
    lines.push(el("div", { class: "row buttons" }, ...buttons));
    box.replaceChildren(...lines);
    box.hidden = false;
  }

  box.addEventListener("keydown", (e) => {
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeOffer(); }
  });

  // --- ordering --------------------------------------------------------------------

  // A waypoint or candidate as the server takes it.
  const stopOf = (p) => {
    const s = { map: mapOf(p), x: p.x, y: p.y };
    if (typeof p.h === "number") s.h = p.h;
    if (p.dungeon) s.dungeon = p.dungeon;
    return s;
  };
  const playerLive = () => !!(plan.player && plan.player.live);

  // The server's best order of `points` (waypoints or candidates) from
  // `from` ("player", a point, null); null when it cannot say.
  async function bestOrder(points, from, keepFirst = 0) {
    try {
      return await api("POST", "/api/path/order", { from, points: points.map(stopOf), keep_first: keepFirst });
    } catch {
      return null;
    }
  }

  // "1.9 km on foot instead of 3.4 km in the list's order".
  function lengthText(o, what) {
    const now = fmtDistance(o.length_m);
    const was = fmtDistance(o.given_length_m);
    const unknown = o.unknown_legs ? ` (${o.unknown_legs} without a known walk)` : "";
    return o.length_m + 1 < o.given_length_m ? `${now} on foot instead of ${was} ${what}${unknown}`
      : `${now} on foot${unknown}`;
  }

  function lastText(o) {
    const n = o.unreachable.length;
    if (!n) return "";
    // Behind a way closed in the player's world (stage 57): what opens it.
    const closed = o.unreachable.filter((u) => u.reason === "closed" && u.closed);
    const says = [...new Set(closed.map((u) => u.closed.says))];
    if (closed.length === n) return ` ${n} went last: the way is closed (${says.join("; ")}).`;
    const why = o.unreachable.some((u) => u.reason === "no_graph") ? "the walking paths are not built there"
      : "no walk to them is known";
    return ` ${n} went last: ${why}${closed.length ? `; ${closed.length} behind a closed way (${says.join("; ")})` : ""}.`;
  }

  function showLegs() {
    const W = window.codexWalk;
    if (!W || W.walk.legsOn) return;
    const legs = $("route-legs");
    legs.checked = true;
    legs.dispatchEvent(new Event("change"));
  }

  function run(mode) {
    const list = chosen();
    if (!list.length || list.length > ORDER_MAX) return;
    const routeName = offer.routeName;
    closeOffer();
    enqueue(async () => {
      let r = mode === "current" ? activeRoute() : null;
      const add = r ? list.filter((c) => !onRoute(r, c)) : list;
      if (!add.length) return;
      // From the route's last waypoint still ahead, else from the player.
      const ahead = r ? r.waypoints.filter((w) => !doneOf(r, w)) : [];
      const from = ahead.length ? stopOf(ahead.at(-1)) : playerLive() ? "player" : null;
      const o = await bestOrder(add, from);
      const ordered = o ? o.order.map((i) => add[i]) : add;
      if (!r) r = await newRoute(routeName.slice(0, 80) || "Quick route");
      if (!r) return;
      const copy = structuredClone(r);
      copy.waypoints.push(...ordered.map((c) => waypointFrom(c)));
      const saved = await putRoute(r, copy);
      if (!saved) return;
      showLegs();
      const n = ordered.length;
      toast(o
        ? `Added ${n} waypoint${n === 1 ? "" : "s"} in their best order: ${lengthText(o, "in the list's order")}.${lastText(o)}`
        : `Added ${n} waypoint${n === 1 ? "" : "s"} in the list's order: the walking distances are not known (the paths are not built).`);
    });
  }

  // --- Best order of a route, and undo ----------------------------------------

  plan.undoOrder = null; // { route, ids, text }

  function reorder() {
    enqueue(async () => {
      const r = activeRoute();
      if (!r) return;
      const ahead = r.waypoints.filter((w) => !doneOf(r, w));
      const death = ahead.filter((w) => w.death);
      const rest = ahead.filter((w) => !w.death);
      if (rest.length < 2) { toast("Two or more waypoints still ahead are needed to find a better order."); return; }
      if (ahead.length > ORDER_MAX) {
        toast(`The best order is worked out for ${ORDER_MAX} waypoints at most; this route has ${ahead.length} ahead.`);
        return;
      }
      const reached = r.waypoints.filter((w) => doneOf(r, w));
      const from = playerLive() ? "player" : reached.length ? stopOf(reached.at(-1)) : null;
      const points = [...death, ...rest];
      const o = await bestOrder(points, from, death.length);
      if (!o) { toast("The best order needs the walking paths: they are not built yet."); return; }
      const ids = r.waypoints.map((w) => w.id);
      const copy = structuredClone(r);
      const byId = new Map(copy.waypoints.map((w) => [w.id, w]));
      copy.waypoints = [...reached.map((w) => byId.get(w.id)), ...o.order.map((i) => byId.get(points[i].id))];
      const same = copy.waypoints.every((w, i) => w.id === r.waypoints[i].id);
      if (same) {
        toast(`This is the best order found already: ${fmtDistance(o.length_m)} on foot.`);
        return;
      }
      const saved = await putRoute(r, copy);
      if (!saved) return;
      plan.undoOrder = { route: r.id, ids };
      showLegs();
      renderBest();
      toast(`Best order: ${lengthText(o, "")}.${lastText(o)}`.replace(" .", "."));
    });
  }

  function undo() {
    const u = plan.undoOrder;
    plan.undoOrder = null;
    renderBest();
    if (!u) return;
    enqueue(async () => {
      const r = activeRoute();
      if (!r || r.id !== u.route) return;
      const at = new Map(u.ids.map((id, i) => [id, i]));
      const copy = structuredClone(r);
      // As before; waypoints added since go after the others.
      copy.waypoints.sort((a, b) => (at.has(a.id) ? at.get(a.id) : 1e9) - (at.has(b.id) ? at.get(b.id) : 1e9));
      if (await putRoute(r, copy)) toast("The order before is back.");
    });
  }

  // The panel's buttons: Best order with two or more waypoints ahead, Undo
  // for the route just reordered.
  function renderBest() {
    const r = activeRoute();
    const ahead = r ? r.waypoints.filter((w) => !doneOf(r, w) && !w.death).length : 0;
    $("route-best").hidden = !r || ahead < 2;
    const u = plan.undoOrder;
    $("route-best-undo").hidden = !(r && u && u.route === r.id);
  }

  $("route-best").addEventListener("click", reorder);
  $("route-best-undo").addEventListener("click", undo);

  // --- Select mode: a box on the map ------------------------------------------

  let drag = null; // { start, rect, pointer }
  const container = map.getContainer();

  function inBounds(bounds) {
    const I = window.codexItems, P = window.codexPlaces;
    return [...(I && I.candidatesIn ? I.candidatesIn(bounds) : []), ...(P && P.candidatesIn ? P.candidatesIn(bounds) : [])];
  }

  function offerIn(bounds, title) {
    offerAll(title, inBounds(bounds));
  }

  container.addEventListener("pointerdown", (e) => {
    if (plan.mode !== "select" || drag || (e.pointerType === "mouse" && e.button !== 0)) return;
    if (e.target.closest(".leaflet-control, .leaflet-popup, #modehint, #select-box, #hud")) return;
    e.preventDefault();
    e.stopPropagation();
    const start = map.mouseEventToLatLng(e);
    const rect = L.rectangle(L.latLngBounds(start, start), { color: "#ffc850", weight: 2, dashArray: "4 4", fillOpacity: 0.08,
      interactive: false, className: "select-rect" }).addTo(map);
    drag = { start, rect, pointer: e.pointerId };
    container.setPointerCapture(e.pointerId);
  }, true);
  container.addEventListener("pointermove", (e) => {
    if (!drag || e.pointerId !== drag.pointer) return;
    drag.rect.setBounds(L.latLngBounds(drag.start, map.mouseEventToLatLng(e)));
  }, true);
  const endDrag = (e, take) => {
    if (!drag || e.pointerId !== drag.pointer) return;
    const d = drag;
    drag = null;
    const bounds = d.rect.getBounds();
    d.rect.remove();
    // A click (no box): nothing.
    const a = map.latLngToContainerPoint(bounds.getNorthWest()), b = map.latLngToContainerPoint(bounds.getSouthEast());
    if (take && Math.abs(a.x - b.x) > 6 && Math.abs(a.y - b.y) > 6) offerIn(bounds, "the box drawn");
  };
  container.addEventListener("pointerup", (e) => endDrag(e, true), true);
  container.addEventListener("pointercancel", (e) => endDrag(e, false), true);

  $("mode-select").addEventListener("click", () => setMode("select"));
  $("modehint-view").addEventListener("click", () => offerIn(map.getBounds(), "everything in view"));

  // The Items tab: what the filters or the search show in the view.
  function shownInView() {
    const I = window.codexItems;
    return I && I.candidatesIn ? I.candidatesIn(map.getBounds()) : [];
  }
  function renderShown() {
    const b = $("items-add-shown");
    if (!b || $("pane-items").hidden) return;
    const list = shownInView();
    const left = list.filter((c) => !c.done).length;
    b.hidden = !list.length;
    b.textContent = `Add all ${left || list.length} shown to a route`;
  }
  $("items-add-shown").addEventListener("click", () => {
    const I = window.codexItems;
    const q = I && I.items.query;
    offerAll(q ? `“${q}” in view` : "the items shown in view", shownInView());
  });
  map.on("moveend zoomend", renderShown);
  hooks.shown.push(() => setTimeout(renderShown, 0));
  hooks.picked.push(() => setTimeout(renderShown, 0));
  new MutationObserver(renderShown).observe($("pane-items"), { attributes: true, attributeFilter: ["hidden"] });

  // A button for a popup: "Add all N here to a route" (N: what is still to
  // do, or everything when all is done).
  function button(title, candidates) {
    const list = unique(candidates);
    if (!list.length) return null;
    const left = list.filter((c) => !c.done).length;
    return el("button", { type: "button", class: "small add-all", textContent: `Add all ${left || list.length} here to a route`,
      onclick: () => setTimeout(() => offerAll(title, list, title), 0) });
  }

  window.codexSelect = { offerAll, offerIn, closeOffer, button, reorder, undo, renderBest, renderShown, inBounds, ORDER_MAX,
    get offer() { return offer; } };
  renderBest();
})();
