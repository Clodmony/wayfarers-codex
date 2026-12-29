// The co-op partners (codex-core/src/coop.rs): each one who is in the
// session and has the mod, on the map in a colour of their own, and the
// switch that shares the player's own data with them. The server sends
// everybody at once whenever something changes; the names are theirs, so
// they are only ever set as text.

const coopLayer = L.layerGroup().addTo(map);
const coopRouteLayer = L.layerGroup().addTo(map);
const coopTrailLayer = L.layerGroup().addTo(map);

const codexCoop = (() => {
  // Told apart from the player's orange, the route and each other.
  const COLOURS = ["#4fc3f7", "#c792ea", "#7ee08a", "#f78fb3", "#ffe066", "#5eead4"];
  const colour = (key) => COLOURS[(key - 1) % COLOURS.length];
  const nameOf = (p) => p.name || "Partner";
  const dots = new Map(); // key → circle marker
  const arrows = new Map(); // key → where they look
  // key → { route, way, trail, routeRev, trailRev }: fetched when a rev moves.
  const more = new Map();
  let view = { ready: false, share: false, partners: [] };

  // A partner's route and trail are only asked for when they changed, one
  // request at a time for each, and at most every two seconds.
  async function fetchMore(p) {
    const had = more.get(p.key) || { routeRev: 0, trailRev: 0 };
    more.set(p.key, had);
    if (had.busy || (had.routeRev === p.route_rev && had.trailRev === p.trail_rev)) return;
    had.busy = true;
    try {
      const m = await api("GET", `/api/coop/more?key=${p.key}`);
      Object.assign(had, m, { routeRev: p.route_rev, trailRev: p.trail_rev });
      drawMore();
      list();
    } catch { /* gone meanwhile, or asked again with the next change */ }
    await new Promise((r) => setTimeout(r, 2000));
    had.busy = false;
    const now = view.partners.find((q) => q.key === p.key);
    if (now) fetchMore(now);
  }

  function drawMore() {
    coopRouteLayer.clearLayers();
    coopTrailLayer.clearLayers();
    for (const p of view.partners) {
      const m = more.get(p.key);
      if (!m) continue;
      const color = colour(p.key);
      const line = (points, style) => L.polyline(points.map(([x, y]) => ll(x, y)), { color, interactive: false, ...style });
      for (const piece of (m.trail && m.trail[shownMap]) || []) {
        coopTrailLayer.addLayer(line(piece, { weight: 2, opacity: 0.55, className: "partner-trail" }));
      }
      if (m.way && m.way.map === shownMap) coopRouteLayer.addLayer(line(m.way.points, { weight: 4, opacity: 0.85, className: "partner-way" }));
      // The route both follow is on the map already, as the player's own.
      if (!m.route || (m.route.together && p.together?.route && p.together.route === plan.data.active)) continue;
      const { file, next } = m.route;
      const reached = new Set((file.progress || []).map((d) => d.waypoint));
      const on = file.waypoints.filter((w) => w.map === shownMap);
      if (on.length > 1) coopRouteLayer.addLayer(line(on.map((w) => [w.x, w.y]), { weight: 2, opacity: 0.6, dashArray: "2 7", className: "partner-route" }));
      for (const w of on) {
        const dot = L.circleMarker(ll(w.x, w.y), {
          radius: w.id === next ? 8 : 5, weight: 2, color, fillColor: "#15130f",
          fillOpacity: reached.has(w.id) ? 0.2 : 0.9, opacity: reached.has(w.id) ? 0.4 : 1, className: "partner-stop",
        });
        const tip = document.createElement("span");
        tip.textContent = `${nameOf(p)}: ${w.name || "Waypoint"}${reached.has(w.id) ? " (reached)" : w.id === next ? " (next)" : ""}`;
        dot.bindTooltip(tip);
        coopRouteLayer.addLayer(dot);
      }
    }
  }

  const copyRoute = (p, route) => enqueue(async () => {
    const r = await api("POST", "/api/routes", { ...route.file, progress: [] });
    await fetchData();
    toast(`“${r.name}” of ${nameOf(p)} is now among your routes.`);
  });

  // --- one route together ---

  const ask = (body) => api("POST", "/api/coop/together", body);

  // "Golden Seed", or how many when there are more.
  function told(p, n) {
    const all = n.added + n.removed + n.edited + n.moved;
    const what = (k) => (all === 1 ? (n.first ? `“${n.first}”` : "a waypoint") : `${k} waypoint${k === 1 ? "" : "s"}`);
    const did = [n.added && `added ${what(n.added)}`, n.removed && `removed ${what(n.removed)}`,
      n.edited && `changed ${what(n.edited)}`, n.moved && (n.moved > 1 ? "changed the order" : `moved ${what(1)}`)].filter(Boolean);
    return `${nameOf(p)} ${did.join(", ") || "changed the route"}`;
  }

  function undoButton(p, n) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "small coop-undo";
    b.textContent = "Undo";
    b.addEventListener("click", async () => {
      b.disabled = true;
      try {
        changed(await ask({ key: p.key, undo: n.id }));
        toast("Taken back, for both of you.");
      } catch (e) { toast(e.message); }
    });
    return b;
  }

  // The partners' changes this page has told: key → JSON of the last note.
  // What was there when the page opened is not news.
  const heard = new Map();
  let opened = false;
  function tellNotes(partners) {
    for (const p of partners) {
      const n = (p.together?.notes || []).at(-1);
      const now = n ? JSON.stringify(n) : "";
      const news = opened && n && !n.undone && heard.get(p.key) !== now;
      heard.set(p.key, now);
      if (!news) continue;
      toast(told(p, n), 8000);
      $("toast").append(" ", undoButton(p, n));
    }
    opened = true;
  }

  function togetherRow(p) {
    const t = p.together || {};
    const box = document.createElement("div");
    box.className = "coop-together";
    const label = document.createElement("label");
    label.className = "switch";
    const on = document.createElement("input");
    on.type = "checkbox";
    on.checked = !!t.on;
    on.addEventListener("change", async () => {
      try { changed(await ask({ key: p.key, on: on.checked })); } catch (e) { toast(e.message); on.checked = !on.checked; }
    });
    label.append(on, " Follow one route together");
    const says = document.createElement("p");
    says.className = "muted small";
    says.textContent = t.on && t.theirs ? "Both of you add, move and remove waypoints. Each is guided their own way."
      : t.on ? `Waiting until ${nameOf(p)} switches this on too.`
        : t.theirs ? `${nameOf(p)} wants to follow one route with you.`
          : "Starts with the route of whoever switches it on first. Your own routes stay as they are.";
    box.append(label, says);
    const n = t.on && (t.notes || []).at(-1);
    if (n) {
      const line = document.createElement("p");
      line.className = "small coop-note";
      line.textContent = `${told(p, n)}${n.undone ? " (taken back)" : ""} `;
      if (!n.undone) line.append(undoButton(p, n));
      box.append(line);
    }
    return box;
  }

  // Who has reached waypoint `w` of route `r` already, for its row.
  const reachedBy = (r, w) => view.partners
    .filter((p) => p.together?.route === r.id && p.together.reached.includes(w.id))
    .map((p) => ({ name: nameOf(p), colour: colour(p.key) }));

  const facts = (p) => {
    const a = p.about || {};
    return [a.level != null && `level ${a.level}`, a.health != null && `${a.health} % health`].filter(Boolean).join(", ");
  };

  const where = (p) => {
    if (p.newer) return "has a newer version of the mod: update yours to see them";
    if (p.quiet) return "not heard from for a moment";
    if (!p.place) return "no position yet";
    return MAP_TITLE[p.place.map] + (p.place.live ? "" : ", in a place the map does not show");
  };

  // The way a partner looks: a tip on the rim of their dot.
  function drawArrow(p, at) {
    let arrow = arrows.get(p.key);
    if (!at || !p.place.live || p.quiet || p.place.heading == null) {
      if (arrow) coopLayer.removeLayer(arrow);
      arrows.delete(p.key);
      return;
    }
    if (!arrow) {
      const tip = document.createElement("div");
      tip.className = "partner-arrow-tip";
      tip.style.color = colour(p.key);
      arrow = L.marker(at, { icon: L.divIcon({ className: "partner-arrow", html: tip, iconSize: [0, 0] }), pane: "player", interactive: false, keyboard: false });
      arrows.set(p.key, arrow);
      coopLayer.addLayer(arrow);
    }
    arrow.setLatLng(at);
    arrow.options.icon.options.html.style.transform = `rotate(${p.place.heading}deg)`;
  }

  function draw() {
    for (const [key, arrow] of arrows) {
      if (!view.partners.some((p) => p.key === key)) { coopLayer.removeLayer(arrow); arrows.delete(key); }
    }
    for (const [key, dot] of dots) {
      if (!view.partners.some((p) => p.key === key)) { coopLayer.removeLayer(dot); dots.delete(key); }
    }
    for (const p of view.partners) {
      let dot = dots.get(p.key);
      drawArrow(p, p.place && p.place.map === shownMap ? ll(p.place.x, p.place.y) : null);
      if (!p.place || p.place.map !== shownMap) { if (dot) coopLayer.removeLayer(dot); continue; }
      const at = ll(p.place.x, p.place.y);
      if (!dot) {
        dot = L.circleMarker(at, { radius: 8, weight: 3, className: "partner-dot", pane: "player", interactive: false });
        dot.bindTooltip(document.createElement("span"), {
          permanent: true, direction: "top", offset: [0, -9], className: "partner-name", interactive: false,
        });
        dots.set(p.key, dot);
      }
      const live = p.place.live && !p.quiet;
      dot.setLatLng(at);
      dot.setStyle({ color: "#fff", fillColor: colour(p.key), fillOpacity: live ? 1 : 0.35, dashArray: live ? null : "3 3" });
      if (!coopLayer.hasLayer(dot)) coopLayer.addLayer(dot);
      const label = document.createElement("span");
      label.textContent = nameOf(p);
      label.style.color = colour(p.key);
      dot.setTooltipContent(label);
    }
  }

  function list() {
    $("coop-share").checked = view.share;
    $("coop-share").disabled = !view.ready;
    $("coop-state").textContent = !view.ready ? "Partners can't be reached in this game."
      : !view.share ? "Off: you share nothing, and see nobody."
        : view.partners.length ? "" : "Nobody with the mod is in your session.";
    $("coop-state").hidden = !$("coop-state").textContent;
    $("coop-list").replaceChildren(...view.partners.map((p) => {
      const li = document.createElement("li");
      const dot = document.createElement("span");
      dot.className = "partner-key";
      dot.style.background = colour(p.key);
      const text = document.createElement("span");
      const name = document.createElement("b");
      name.textContent = nameOf(p);
      text.append(name, ` ${[facts(p), where(p)].filter(Boolean).join(" · ")}`);
      const route = more.get(p.key)?.route;
      if (route) {
        const r = document.createElement("span");
        r.className = "coop-route muted";
        const done = (route.file.progress || []).length;
        r.textContent = `Route: ${route.file.name}, ${done} of ${route.file.waypoints.length} reached`;
        text.append(r);
      }
      li.append(dot, text);
      if (p.place) {
        const show = document.createElement("button");
        show.type = "button";
        show.className = "coop-show";
        show.textContent = "Show on map";
        show.addEventListener("click", () => {
          const { place } = view.partners.find((q) => q.key === p.key) || p;
          if (!place) return;
          userPicked = true;
          if (shownMap !== place.map) showMap(place.map);
          followBox.checked = false;
          map.setView(ll(place.x, place.y), Math.max(map.getZoom(), -1));
        });
        li.append(show);
      }
      if (route) {
        const copy = document.createElement("button");
        copy.type = "button";
        copy.className = "coop-copy";
        copy.textContent = "Copy to my routes";
        copy.addEventListener("click", () => copyRoute(p, route));
        li.append(copy);
      }
      if (!p.newer) li.append(togetherRow(p));
      return li;
    }));
  }

  let listed = "";
  let ticked = "[]";
  function changed(v) {
    view = v;
    let gone = false;
    for (const key of [...more.keys()]) if (!v.partners.some((p) => p.key === key)) { more.delete(key); gone = true; }
    if (gone) drawMore();
    draw();
    v.partners.forEach(fetchMore);
    // Several times a second a partner only moves: the list stays, and
    // with it a button about to be pressed.
    const ticks = JSON.stringify(v.partners.map((p) => [p.key, p.name, p.together?.route, p.together?.reached]));
    if (ticks !== ticked) { ticked = ticks; render(); drawMore(); }
    tellNotes(v.partners);
    const now = JSON.stringify([v.ready, v.share, v.partners.map((p) => [p.key, p.name, p.about, p.newer, p.quiet, p.together, p.place && [p.place.map, p.place.live]])]);
    if (now !== listed) list();
    listed = now;
  }
  hooks.coop.push(changed);
  hooks.shown.push(() => { draw(); drawMore(); });
  $("coop-share").addEventListener("change", async (e) => {
    try {
      changed(await api("PUT", "/api/coop", { share: e.target.checked }));
    } catch (err) {
      toast(`Not saved: ${err.message}`);
      list();
    }
  });
  list();
  return { get view() { return view; }, dots, colour, more, reachedBy };
})();
window.codexCoop = codexCoop;
