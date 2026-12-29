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
// order.rs): the metres of the way the guide walks now, from
// the player (or, when adding to a route, from its last waypoint still
// ahead), an open tour, those no walk reaches last. "Best order" in the
// route panel does the same to the waypoints still ahead (the place of the
// last death stays first), once undoable. After the waypoints changed, the
// same question is asked unasked, and a line says when it would be shorter.
// Stops that wait on a quest (stage 72, plan.js `waitsOnQuest`) stay in
// the route but go last, in their own order, marked "needs quest"; so do
// those behind a lock (gates.js), marked "locked".
//
// Uses `map`, `ll`, `$`, `shownMap`, `MAP_TITLE` from app.js; `plan`, `api`,
// `enqueue`, `toast`, `el`, `activeRoute`, `newRoute`, `putRoute`,
// `fetchData`, `waypointFrom`, `doneOf`, `isWalked`, `wpTitle`,
// `fmtDistance`, `setMode`, `mapOf`, `distance`, `NO_WAY_IN` from plan.js.
"use strict";

(() => {
  // As the server's MAX_ORDER_POINTS.
  const ORDER_MAX = 500;
  // Unasked (askShorter) only for a route this long: a longer one takes
  // more of the computer than a line of text is worth.
  const SHORTER_MAX = 150;
  // From this many on the wait is said.
  const SAY_WAIT = 100;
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

  const sameSpot = (w, c) => mapOf(w) === c.map && (w.dungeon || "") === (c.dungeon || "")
    && Math.abs(w.x - c.x) <= 0.5 && Math.abs(w.y - c.y) <= 0.5
    && (typeof w.h !== "number" || typeof c.h !== "number" || Math.abs(w.h - c.h) <= 1);

  // Already a waypoint of the route still ahead: not added again. Items
  // are told apart by their flags: two may lie on one spot, and one may
  // have several. Waypoints from before they carried flags go by spot and
  // name.
  // `index`: the route's waypoints ahead worked out once (`routeIndex`),
  // for a list of places, not anew for each.
  function routeIndex(r) {
    const ahead = r.waypoints.filter((w) => !doneOf(r, w));
    return { covered: new Set(ahead.flatMap((w) => w.items || [])), bare: ahead.filter((w) => !(w.items || []).length) };
  }
  function onRoute(r, c, index) {
    if (!r) return false;
    const { covered, bare } = index || routeIndex(r);
    const flags = c.items || [];
    if (!flags.length) return bare.some((w) => sameSpot(w, c));
    return flags.every((f) => covered.has(f))
      || bare.some((w) => w.name === (c.name || "").slice(0, 80) && sameSpot(w, c));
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
  // `area`: all of an area of the game, which can hold more than one route.
  function offerAll(title, candidates, routeName = "Quick route", area = false) {
    if (plan.mode === "select") setMode("select", false);
    map.closePopup();
    offer = { title, all: unique(candidates), include: false, routeName, area };
    drawOffer();
    const first = box.querySelector("button:not([disabled])") || box.querySelector("input");
    if (first) first.focus();
  }

  // Metres from the player as the crow flies; another map is farther.
  function farFromPlayer(c) {
    const at = plan.player;
    if (!at || at.name !== c.map) return Infinity;
    return Math.hypot(c.x - at.x, c.y - at.y, typeof c.h === "number" && typeof at.h === "number" ? c.h - at.h : 0);
  }

  function chosen() {
    if (!offer) return [];
    const list = offer.all.filter((c) => offer.include || !c.done);
    if (!offer.nearest || list.length <= ORDER_MAX) return list;
    const by = new Map(list.map((c) => [c, farFromPlayer(c)]));
    return list.sort((a, b) => by.get(a) - by.get(b) || 0).slice(0, ORDER_MAX);
  }

  function drawOffer() {
    const all = offer.all;
    const done = all.filter((c) => c.done).length;
    const list = chosen();
    const r = activeRoute();
    const toCurrent = r && !isWalked(r) ? r : null;
    const index = toCurrent && routeIndex(toCurrent);
    const fresh = toCurrent ? list.filter((c) => !onRoute(toCurrent, c, index)) : list;
    const tooMany = list.length > ORDER_MAX;
    const lines = [];
    lines.push(el("h2", { id: "select-title", class: "select-title", textContent: `Add all: ${offer.title}` }));
    lines.push(el("p", { class: "select-summary", textContent: list.length
      ? `${summaryText(list)}${done && !offer.include ? ` (${done} done left out)` : ""}${
        offer.nearest && list.length === ORDER_MAX ? ", the nearest to you" : ""}`
      : all.length ? `Nothing left to do here: ${done} done.` : "Nothing here." }));
    if (done) {
      const cb = el("input", { type: "checkbox", id: "select-include", checked: offer.include,
        onchange: (e) => { offer.include = e.target.checked; drawOffer(); box.querySelector("#select-include").focus(); } });
      lines.push(el("label", { class: "switch select-include" }, cb, " Include what is done (picked up, lit, defeated)"));
    }
    if (tooMany) {
      lines.push(el("p", { class: "bad select-limit", textContent:
        `That is ${list.length} places: the best order is worked out for ${ORDER_MAX} at most. ` +
        (offer.area ? "Take the nearest, or narrow the filters in the Items tab." : "Zoom in, draw a smaller box or narrow the filters.") }));
      if (offer.area && playerLive()) {
        lines.push(el("p", { class: "row" }, el("button", { type: "button", class: "small select-nearest",
          textContent: `Take the ${ORDER_MAX} nearest to you`,
          onclick: () => { offer.nearest = true; drawOffer(); box.querySelector(".select-new").focus(); } })));
      }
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
    if (Number.isInteger(p.grace) && p.grace > 0) s.grace = p.grace;
    return s;
  };
  // "Use travel between Sites of Grace" (Route settings, stage 60): on
  // unless switched off; a page without the key reads it as on.
  const TRAVEL_KEY = "wayfarers-codex.travel";
  const travelOn = () => localStorage.getItem(TRAVEL_KEY) !== "0";
  const travelBox = $("route-travel");
  if (travelBox) {
    travelBox.checked = travelOn();
    travelBox.addEventListener("change", () => localStorage.setItem(TRAVEL_KEY, travelBox.checked ? "1" : "0"));
  }
  const playerLive = () => !!(plan.player && plan.player.live);

  // The server's best order of `points` (waypoints or candidates) from
  // `from` ("player", a point, null); null when it cannot say.
  async function bestOrder(points, from, keepFirst = 0, tries = 1) {
    for (;;) {
      try {
        return await api("POST", "/api/path/order", { from, points: points.map(stopOf), keep_first: keepFirst, travel: travelOn() }, plan.orderMs(points.length));
      } catch (e) {
        // The world changed while it was worked out (a door opened): again.
        if (e.status !== 409 || --tries < 1) return null;
        await new Promise((done) => setTimeout(done, 1000));
      }
    }
  }

  // The same, asked for by the player: the wait for many stops is said.
  function askedOrder(points, from, keepFirst) {
    if (points.length >= SAY_WAIT) toast(`Working out the best order of ${points.length} stops…`, plan.orderMs(points.length));
    return bestOrder(points, from, keepFirst, 3);
  }

  // How many legs of the answer travel to a grace (stage 60).
  const travelsOf = (o) => (o.steps || []).filter((x) => x.warp).length;

  // "1.9 km on foot instead of 3.4 km in the list's order"; with travel
  // the lengths count each travel as `travel_m` (100 m), so they are not
  // all on foot: "1.9 km, 2 travels each counted as 100 m, instead of…".
  function lengthText(o, what) {
    const now = fmtDistance(o.length_m);
    const was = fmtDistance(o.given_length_m);
    const unknown = o.unknown_legs ? ` (${o.unknown_legs} without a known walk)` : "";
    // Travel saved this much against the best order on foot alone (only
    // when both know the same legs).
    const saved = Number.isFinite(o.walk_only_m) && o.walk_only_unknown === o.unknown_legs
      ? o.walk_only_m - o.length_m : 0;
    const travel = saved >= 1 ? `; travel saves ${fmtDistance(saved)}` : "";
    return o.length_m + 1 < o.given_length_m ? `${now}${howText(o)}${travelsOf(o) ? "," : ""} instead of ${was} ${what}${unknown}${travel}`
      : `${now}${howText(o)}${unknown}${travel}`;
  }

  // " on foot", or ", 2 travels each counted as 100 m".
  function howText(o) {
    const n = travelsOf(o);
    if (!n) return " on foot";
    const each = Number.isFinite(o.travel_m) ? fmtDistance(o.travel_m) : "100 m";
    return n === 1 ? `, 1 travel counted as ${each}` : `, ${n} travels each counted as ${each}`;
  }

  // Marks the waypoints the answer reaches by travel (stage 60), in
  // `waypoints` (the route's copy, in the new order): `stopAt(index)` is
  // the waypoint of the request's point `index`. A mark is for the leg
  // from the waypoint before it (`after`); the others lose theirs.
  // True if a mark changed.
  function markTravel(waypoints, o, stopAt) {
    let changed = false;
    for (const st of o.steps || []) {
      const w = stopAt(st.index);
      if (!w) continue;
      const at = waypoints.indexOf(w);
      const travel = st.warp ? { grace: st.warp.grace, foot_m: Math.round(st.warp.foot_m), after: at > 0 ? waypoints[at - 1].id : 0 } : null;
      if (st.warp?.unlocks?.length) travel.unlocks = st.warp.unlocks.map((i) => stopAt(i).id);
      if (JSON.stringify(w.travel || null) === JSON.stringify(travel)) continue;
      changed = true;
      if (travel) w.travel = travel;
      else delete w.travel;
    }
    return changed;
  }

  // Legs the guide has no whole way for: a lift has to be called or a door
  // opened first (`unchecked`), or its line ends on the way (`no_way_in`),
  // told in the guide's own words (NO_WAY_IN).
  function uncheckedText(o) {
    const count = (is) => (o.steps || []).filter(is).length;
    const say = (n, one, more) => !n ? "" : ` ${n === 1 ? `1 leg ${one}` : `${n} legs ${more}`}: length not checked.`;
    return say(count((x) => x.unchecked && !x.no_way_in), "needs a lift or a door first", "need a lift or a door first")
      + say(count((x) => x.no_way_in), `ends near its stop, ${NO_WAY_IN}`, `end near their stops, ${NO_WAY_IN}`);
  }

  // What Best order did can take several sentences: it stays long enough to
  // be read (about 20 letters a second).
  const toastOrder = (text) => toast(text, Math.max(5000, text.length * 50));

  function lastText(o) {
    const n = o.unreachable.length;
    if (!n) return uncheckedText(o);
    // Behind a way closed in the player's world (stage 57): what opens it.
    const closed = o.unreachable.filter((u) => u.reason === "closed" && u.closed);
    const says = [...new Set(closed.map((u) => window.codexWalk?.closedSays(u.closed) ?? u.closed.says))];
    if (closed.length === n) return `${uncheckedText(o)} ${n} went last: the way is closed (${says.join("; ")}).`;
    const why = o.unreachable.some((u) => u.reason === "no_graph") ? "the walking paths are not built there"
      : "no walk to them is known";
    return `${uncheckedText(o)} ${n} went last: ${why}${closed.length ? `; ${closed.length} behind a closed way (${says.join("; ")})` : ""}.`;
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
      const index = r && routeIndex(r);
      const all = r ? list.filter((c) => !onRoute(r, c, index)) : list;
      if (!all.length) return;
      // Those waiting on a quest or locked go last (stage 72), unordered.
      const points = all.map((c) => waypointFrom(c));
      const add = all.filter((_, k) => !waitsLast(points[k]));
      const gated = points.filter((w) => waitsLast(w));
      // From the route's last waypoint still ahead (before its stops that
      // wait on a quest), else from the player.
      const ahead = r ? r.waypoints.filter((w, i) => !doneOf(r, w) && i < questTail(r)) : [];
      const from = ahead.length ? stopOf(ahead.at(-1)) : playerLive() ? "player" : null;
      const o = add.length ? await askedOrder(add, from) : null;
      const ordered = o ? o.order.map((i) => add[i]) : add;
      if (!r) r = await newRoute(routeName.slice(0, 80) || "Quick route");
      if (!r) return;
      const copy = structuredClone(r);
      const before = new Set(r.waypoints.map((w) => w.id));
      const tail = questTail(r);
      copy.waypoints.splice(tail, 0, ...ordered.map((c) => waypointFrom(c)));
      copy.waypoints.push(...gated);
      let saved = await putRoute(r, copy);
      if (!saved) return;
      // The travel legs (stage 60): the new waypoints have their ids now.
      if (o && travelsOf(o)) {
        const marked = structuredClone(saved);
        const added = marked.waypoints.filter((w) => !before.has(w.id));
        if (markTravel(marked.waypoints, o, (i) => added[o.order.indexOf(i)])) saved = (await putRoute(saved, marked)) || saved;
      }
      showLegs();
      const n = ordered.length + gated.length;
      const marks = [gated.some(waitsOnQuest) && "“needs quest”", gated.some((w) => !waitsOnQuest(w)) && "“locked”"].filter(Boolean);
      const last = gated.length ? ` ${lastWhy(gated)}: last, marked ${marks.join(" or ")}.` : "";
      toastOrder((o
        ? `Added ${n} waypoint${n === 1 ? "" : "s"} in their best order: ${lengthText(o, "in the list's order")}.${lastText(o)}`
        : !add.length ? `Added ${n} waypoint${n === 1 ? "" : "s"}.`
          : `Added ${n} waypoint${n === 1 ? "" : "s"} in the list's order: the walking distances are not known (the paths are not built).`) + last);
    });
  }

  // --- Best order of a route, and undo ----------------------------------------

  plan.undoOrder = null; // { route, ids, text }

  // What "Best order" asks about route `r`: the waypoints still ahead, the
  // place of the last death first (and kept there), from the player or else
  // the last one done. `rest`: how many of them can change places.
  // Stops that wait on a quest or are locked are left out and go last.
  function orderQuestion(r) {
    const ahead = r.waypoints.filter((w) => !doneOf(r, w));
    const death = ahead.filter((w) => w.death);
    const gated = ahead.filter((w) => !w.death && waitsLast(w));
    const rest = ahead.filter((w) => !w.death && !gated.includes(w));
    const reached = r.waypoints.filter((w) => doneOf(r, w));
    const from = playerLive() ? "player" : reached.length ? stopOf(reached.at(-1)) : null;
    return { reached, rest: rest.length, points: [...death, ...rest], gated, from, keepFirst: death.length };
  }

  function reorder() {
    forgetShorter();
    enqueue(async () => {
      // Again: an edit queued before this one may have set a check going.
      forgetShorter();
      const r = activeRoute();
      if (!r) return;
      const { reached, rest, points, gated, from, keepFirst } = orderQuestion(r);
      const ids = r.waypoints.map((w) => w.id);
      const copy = structuredClone(r);
      const byId = new Map(copy.waypoints.map((w) => [w.id, w]));
      const waiting = gated.map((w) => byId.get(w.id));
      const lastWords = gated.length ? ` ${lastWhy(gated)}: last.` : "";
      if (rest < 2) {
        // Nothing to order, but the stops waiting on a quest still go last.
        copy.waypoints = [...reached.map((w) => byId.get(w.id)), ...points.map((w) => byId.get(w.id)), ...waiting];
        if (gated.length && !copy.waypoints.every((w, i) => w.id === ids[i])) {
          const saved = await putOrder(r, copy);
          if (!saved) return;
          plan.undoOrder = { route: r.id, ids };
          renderBest();
          toast(`Best order:${lastWords}`);
          return;
        }
        toast("Two or more waypoints still ahead are needed to find a better order.");
        return;
      }
      if (points.length > ORDER_MAX) {
        toast(`The best order is worked out for ${ORDER_MAX} waypoints at most; this route has ${points.length} ahead.`);
        return;
      }
      const o = await askedOrder(points, from, keepFirst);
      if (!o) { toast("The best order needs the walking paths: they are not built yet."); return; }
      copy.waypoints = [...reached.map((w) => byId.get(w.id)), ...o.order.map((i) => byId.get(points[i].id)), ...waiting];
      const same = copy.waypoints.every((w, i) => w.id === r.waypoints[i].id);
      // Which legs travel to a grace (stage 60); with travel switched off
      // none, and old marks go.
      const marks = markTravel(copy.waypoints, o, (i) => byId.get(points[i].id));
      if (same && !marks) {
        toast(`This is the best order found already: ${fmtDistance(o.length_m)}${howText(o)}.`);
        return;
      }
      const saved = await putOrder(r, copy);
      if (!saved) return;
      if (same) {
        toast(`This is the best order found already: ${fmtDistance(o.length_m)}${howText(o)}.`);
        return;
      }
      plan.undoOrder = { route: r.id, ids };
      showLegs();
      renderBest();
      toastOrder(`Best order: ${lengthText(o, "")}.${lastText(o)}`.replace(" .", ".") + lastWords);
    });
  }

  function undo() {
    const u = plan.undoOrder;
    plan.undoOrder = null;
    renderBest();
    forgetShorter();
    if (!u) return;
    enqueue(async () => {
      forgetShorter();
      const r = activeRoute();
      if (!r || r.id !== u.route) return;
      const at = new Map(u.ids.map((id, i) => [id, i]));
      const copy = structuredClone(r);
      // As before; waypoints added since go after the others.
      copy.waypoints.sort((a, b) => (at.has(a.id) ? at.get(a.id) : 1e9) - (at.has(b.id) ? at.get(b.id) : 1e9));
      if (await putOrder(r, copy)) toast("The order before is back.");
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

  // --- a shorter order, said ----------------------------------------------------

  // Less than this is not worth a line.
  const SHORTER_MIN_M = 50;
  // The route stays as it is this long before the question is asked.
  const SHORTER_WAIT_MS = 800;
  let seen = null; // the route followed, as last looked at
  let ownOrder = null; // the ids in the order "Best order" or "Undo" is saving
  let waiting = null; // the timer of the next question
  let wanted = 0; // counts up when an answer on its way is wanted no more

  function forgetShorter() {
    clearTimeout(waiting);
    wanted++;
    $("route-shorter").hidden = true;
  }

  const idsOf = (waypoints) => waypoints.map((w) => w.id).join();
  const placesOf = (waypoints) => JSON.stringify(waypoints.map((w) => [w.id, stopOf(w)]));

  // Saves an order of the player's asking: nothing to check after it.
  async function putOrder(r, copy) {
    ownOrder = idsOf(copy.waypoints);
    try {
      return await putRoute(r, copy);
    } finally {
      ownOrder = null;
    }
  }

  // Called by render() (plan.js), so it sees every change, this page's and
  // others'. Only waypoints added, removed or moved lead to a question;
  // names, the radius, travel marks and progress do not.
  function watchRoute() {
    const r = activeRoute();
    const was = seen;
    seen = r && { id: r.id, waypoints: r.waypoints, places: placesOf(r.waypoints), done: JSON.stringify(r.progress) };
    if (!was || !seen || was.id !== seen.id) { forgetShorter(); return; }
    if (was.places === seen.places) {
      if (was.done !== seen.done) forgetShorter();
      return;
    }
    forgetShorter();
    if (ownOrder === idsOf(r.waypoints)) return;
    // The server takes the place of the last death out once the player is
    // there: that is a waypoint reached, not an edit.
    const passed = (w) => w.death && playerLive() && plan.player.name === mapOf(w)
      && distance(plan.player, w) <= r.radius_m + 30;
    if (placesOf(was.waypoints.filter((w) => !passed(w))) === seen.places) return;
    waiting = setTimeout(askShorter, SHORTER_WAIT_MS);
  }

  // Not through `enqueue`: a long route's order takes seconds, and the
  // player's next edit must not wait for it.
  async function askShorter() {
    const r = activeRoute();
    if (!r) return;
    const { rest, points, from, keepFirst } = orderQuestion(r);
    if (rest < 2 || points.length > SHORTER_MAX) return;
    const mine = wanted;
    const o = await bestOrder(points, from, keepFirst);
    // Only with as many legs unknown do the two lengths compare.
    if (mine !== wanted || !o || o.unknown_legs !== o.given_unknown_legs) return;
    const saves = o.given_length_m - o.length_m;
    if (!(saves >= SHORTER_MIN_M)) return;
    const line = $("route-shorter");
    line.textContent = `A shorter order is available: saves ${fmtDistance(saves)}.`;
    line.hidden = false;
  }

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

  // --- the area the player is in ------------------------------------------------------

  // The game's area around the player ("Siofra River"), or the small
  // dungeon they are in, while their own map is shown and no plan (whose
  // bar has the same button).
  function areaHere() {
    const at = plan.player, P = window.codexPlaces, I = window.codexItems;
    if (!playerLive() || at.name !== shownMap || !P || !I || !P.areaAt || !items.file) return null;
    if (window.codexDungeon && window.codexDungeon.shown()) return null;
    if (at.inside && I.dungeonAll(at.inside)) return { dungeon: at.inside, title: I.dungeonAll(at.inside).title };
    const area = P.areaAt(at.name, at.x, at.y, at.h, at.block);
    return area && { area, map: at.name, title: area };
  }

  function drawArea() {
    const here = areaHere();
    $("area-bar").hidden = !here;
    if (here && $("area-name").textContent !== here.title) $("area-name").textContent = here.title;
  }
  $("area-add-all").addEventListener("click", () => {
    const here = areaHere();
    if (!here) return;
    const I = window.codexItems;
    const all = here.dungeon ? I.dungeonAll(here.dungeon) : I.areaAll(here.map, here.area);
    offerAll(all.title, all.candidates, all.title, true);
  });
  hooks.position.push(drawArea);
  hooks.shown.push(() => setTimeout(drawArea, 0));

  // A button for a popup: "Add all N here to a route" (N: what is still to
  // do, or everything when all is done).
  function button(title, candidates) {
    const list = unique(candidates);
    if (!list.length) return null;
    const left = list.filter((c) => !c.done).length;
    return el("button", { type: "button", class: "small add-all", textContent: `Add all ${left || list.length} here to a route`,
      onclick: () => setTimeout(() => offerAll(title, list, title), 0) });
  }

  window.codexSelect = { askedOrder, offerAll, offerIn, closeOffer, button, reorder, undo, renderBest, watchRoute, renderShown, inBounds, onRoute, areaHere, drawArea, ORDER_MAX,
    get offer() { return offer; } };
  renderBest();
})();
