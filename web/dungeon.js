// Wayfarer’s Codex page: the floor plans of the small dungeons (stage 42).
//
// The game has no map of its caves, catacombs, tunnels, hero's graves,
// gaols and forges. The mod draws one of each from its walkable floor (the
// navmesh) when it builds the walking paths (codex-map's floorplan.rs):
// per floor a picture, the ways between the floors, the doors and fog
// walls, and a coarse height grid that says which floor a spot is on
// (`/api/dungeons`, `/dungeons/<id>.json`, `/dungeons/<id>_<floor>.png`).
//
// A dungeon lies on its map's pixel grid, under the land over it: its
// plan is drawn on the same Leaflet map, over a plain background that
// hides the land. When the player is inside a dungeon with a plan, the
// page shows it (and the dot where the player really is); the floor
// follows the player's height unless one is picked by hand; leaving the
// dungeon goes back to the land map. A dungeon's plan can also be opened
// from outside it (its popups' "Map of this dungeon"). While a plan is
// shown, items.js and places.js draw only what lies in it, on the floor
// shown, at its real spots (`shown()`, `here()`); paths.js draws the path
// on other floors faint.
//
// Uses `map`, `ll`, `hooks`, `$`, `shownMap`, `showMap`, `latest`,
// `followBox`, `trail`, `trailPastLine`, `setTrailShown`, `trailShown`
// from app.js and `dungeonName` from plan.js.
"use strict";

(() => {
  // The look around a plan (the floors' own colours are in their
  // pictures: floorplan.rs, `LOOK`).
  const LOOK = { background: "#101114" };
  // Which floor a spot is on (floorplan.rs, `Plan::floor_at`): the floor
  // whose ground lies nearest under it, from this far under its feet to
  // this far over them, in cells of `GRID_M`.
  const GRID_M = 2, ON_BELOW_M = 4, ON_ABOVE_M = 2;
  const ROMAN = (i) => String(i + 1);

  const dg = {
    status: null, // `/api/dungeons`
    plans: new Map(), // id → plan (or a promise of it)
    // The plan shown: { id, plan, floor, auto (the floor follows the
    // player), byPlayer (opened because the player went in), view (the
    // land's view to go back to) }.
    shown: null,
    // A plan closed by hand while inside it: not opened again until the
    // player has left that dungeon.
    closedInside: null,
  };

  // The plain background over the land, and the floor's picture over it,
  // each in its own pane: over the tiles and the explored shade, under the
  // paths.
  map.createPane("dungeonBack").style.zIndex = 252;
  map.createPane("dungeon").style.zIndex = 255;
  map.createPane("dungeonMarks").style.zIndex = 598; // over items and places, under waypoints
  const FAR = 1e5;
  const backdrop = L.rectangle(L.latLngBounds(ll(-FAR, -FAR), ll(FAR, FAR)), {
    pane: "dungeonBack", interactive: false, stroke: false, fillColor: LOOK.background, fillOpacity: 1, className: "dungeon-backdrop",
  });
  let picture = null;
  const marks = L.layerGroup();

  // --- the plans ------------------------------------------------------------------

  let polling = null;
  async function refresh() {
    clearTimeout(polling);
    let s = null;
    try {
      s = await (await fetch("/api/dungeons", { cache: "no-store" })).json();
    } catch { /* try again */ }
    if (s) {
      if (dg.status && dg.status.build !== s.build) dg.plans.clear();
      dg.status = s;
    }
    // Until the plans are there (they are built after the walking paths).
    if (!s || s.state === "off" || s.state === "building") polling = setTimeout(refresh, s && s.state === "building" ? 3000 : 6000);
    else if (latest) onPosition(latest);
  }

  const has = (id) => !!(dg.status && dg.status.state === "ready" && dg.status.dungeons && dg.status.dungeons[id]);

  // The plan of a dungeon (fetched once per build).
  function planOf(id) {
    if (!has(id)) return Promise.resolve(null);
    if (!dg.plans.has(id)) {
      const build = dg.status.build;
      const p = fetch(`/dungeons/${id}.json?v=${encodeURIComponent(build)}`)
        .then((r) => (r.ok ? r.json() : null))
        .then((plan) => {
          if (!plan) return null;
          // Two bytes a cell, little-endian (floorplan.rs, `FloorGrid`).
          for (const f of plan.floors) {
            const raw = atob(f.grid.cells);
            const cells = new Uint16Array(raw.length >> 1);
            for (let i = 0; i < cells.length; i++) cells[i] = raw.charCodeAt(2 * i) | (raw.charCodeAt(2 * i + 1) << 8);
            f.grid.cells = cells;
          }
          plan.build = build;
          return plan;
        })
        .catch(() => null);
      dg.plans.set(id, p);
    }
    return dg.plans.get(id);
  }

  function groundAt(g, x, y) {
    const cx = Math.floor((x - g.x) / GRID_M), cy = Math.floor((y - g.y) / GRID_M);
    if (cx < 0 || cy < 0 || cx >= g.w || cy >= g.h) return null;
    const v = g.cells[cy * g.w + cx];
    return v ? g.base + v - 1 : null;
  }

  // The floor a spot (pixel x, y, height h) stands on, or null: the spot's
  // own cell first, on every floor; only where no floor has ground there
  // its neighbours (a spot at a wall's foot).
  function floorAt(plan, x, y, h) {
    const pick = (cells) => {
      let best = null;
      plan.floors.forEach((f, i) => {
        for (const [dx, dy] of cells) {
          const g = groundAt(f.grid, x + dx * GRID_M, y + dy * GRID_M);
          if (g === null) continue;
          const d = h - g;
          if (d >= -ON_ABOVE_M && d <= ON_BELOW_M && (!best || Math.abs(d) < best.d)) best = { i, d: Math.abs(d) };
        }
      });
      return best ? best.i : null;
    };
    const own = pick([[0, 0]]);
    return own !== null ? own : pick([[-1, 0], [1, 0], [0, -1], [0, 1]]);
  }

  // The floor to show a thing on (floorplan.rs, `Plan::floor_near`): the one
  // it stands on, else the one with ground near it (within two cells)
  // nearest in height, else the one whose heights lie nearest.
  function floorOf(plan, x, y, h) {
    const on = floorAt(plan, x, y, h);
    if (on !== null) return on;
    if (!Number.isFinite(h)) return 0;
    let best = null;
    plan.floors.forEach((f, i) => {
      for (let dy = -2; dy <= 2; dy++) {
        for (let dx = -2; dx <= 2; dx++) {
          const g = groundAt(f.grid, x + dx * GRID_M, y + dy * GRID_M);
          if (g === null) continue;
          const d = Math.abs(h - g) + Math.hypot(dx, dy) * GRID_M / 2;
          if (!best || d < best.d) best = { i, d };
        }
      }
    });
    if (best) return best.i;
    let near = { i: 0, d: Infinity };
    plan.floors.forEach((f, i) => {
      const d = Math.max(f.low - h, h - f.high, 0);
      if (d < near.d) near = { i, d };
    });
    return near.i;
  }

  // --- showing a plan ---------------------------------------------------------------

  const bar = $("dungeon-bar");

  async function open(id, { byPlayer = false, floor = null } = {}) {
    const plan = await planOf(id);
    if (!plan) return false;
    const before = dg.shown;
    if (before && before.id === id) {
      if (byPlayer) before.byPlayer = true;
      if (floor !== null) setFloor(floor, false);
      return true;
    }
    const view = before ? before.view : { center: map.getCenter(), zoom: map.getZoom(), map: shownMap };
    if (plan.map !== shownMap && typeof showMap === "function") showMap(plan.map);
    dg.shown = { id, plan, floor: 0, auto: true, byPlayer, view };
    if (!before) {
      $("map").classList.add("dungeon-open");
      backdrop.addTo(map);
      marks.addTo(map);
      setTrailShown(trailShown);
    }
    const at = playerAt();
    const f = floor !== null ? floor
      : at ? at.floor
        : plan.entrance ? plan.entrance.floor : 0;
    dg.shown.auto = floor === null;
    const b = plan.bounds;
    if (!(byPlayer && followBox.checked && at)) {
      map.fitBounds(L.latLngBounds(ll(b[0], b[3]), ll(b[2], b[1])), { maxZoom: 3, animate: false, padding: [24, 24] });
    } else {
      map.setView(ll(at.x, at.y), Math.max(map.getZoom(), 1.5), { animate: false });
    }
    setFloor(f, dg.shown.auto);
    return true;
  }

  function close() {
    const s = dg.shown;
    if (!s) return;
    dg.shown = null;
    $("map").classList.remove("dungeon-open");
    backdrop.remove();
    marks.clearLayers();
    marks.remove();
    if (picture) { picture.remove(); picture = null; }
    setTrailShown(trailShown);
    bar.hidden = true;
    if (s.view && s.view.map === shownMap && !(followBox.checked && lastPoint)) {
      map.setView(s.view.center, s.view.zoom, { animate: false });
    } else if (s.view) {
      map.setZoom(s.view.zoom, { animate: false });
    }
    redrawOthers();
    if (typeof drawPlayer === "function") drawPlayer();
  }

  function setFloor(i, auto) {
    const s = dg.shown;
    if (!s) return;
    const n = s.plan.floors.length;
    i = Math.max(0, Math.min(n - 1, i));
    const changed = i !== s.floor || !picture;
    s.floor = i;
    s.auto = auto;
    if (changed) {
      const f = s.plan.floors[i];
      const b = s.plan.bounds;
      const url = `/dungeons/${f.image}?v=${encodeURIComponent(s.plan.build)}`;
      const bounds = L.latLngBounds(ll(b[0], b[1] + s.plan.height * s.plan.res), ll(b[0] + s.plan.width * s.plan.res, b[1]));
      if (picture) picture.setUrl(url).setBounds(bounds);
      else picture = L.imageOverlay(url, bounds, { pane: "dungeon", interactive: false, className: "dungeon-floor" }).addTo(map);
      drawMarks();
      redrawOthers();
    }
    drawBar();
    if (typeof drawPlayer === "function") drawPlayer();
  }

  // Items, places and the path, for the floor shown (or the land again).
  function redrawOthers() {
    if (window.codexItems && window.codexItems.redraw) window.codexItems.redraw(false);
    if (window.codexPlaces && window.codexPlaces.redraw) window.codexPlaces.redraw(false);
    if (window.codexSprings && window.codexSprings.draw) window.codexSprings.draw();
    if (window.codexWalk && window.codexWalk.draw) window.codexWalk.draw();
  }

  // The bar over the map: the dungeon's name, its floors, the way back.
  function drawBar() {
    const s = dg.shown;
    if (!s) { bar.hidden = true; return; }
    const n = s.plan.floors.length;
    $("dungeon-name").textContent = typeof dungeonName === "function" ? dungeonName(s.id) : s.id;
    const floors = $("dungeon-floors");
    floors.hidden = n < 2;
    const at = playerAt();
    // Drawn on every position the game sends: the buttons stay the same ones,
    // for a click counts only when the button pressed is still there when it
    // is let go.
    const list = $("dungeon-floor-list");
    while (list.children.length > n) list.lastChild.remove();
    while (list.children.length < n) {
      const i = list.children.length;
      const b = document.createElement("button");
      b.type = "button";
      b.addEventListener("click", () => setFloor(i, playerAt()?.floor === i));
      list.append(b);
    }
    s.plan.floors.forEach((f, i) => {
      const here = !!at && at.floor === i;
      const b = list.children[i];
      b.className = `dungeon-floor-btn${here ? " here" : ""}`;
      if (b.textContent !== String(ROMAN(i))) b.textContent = ROMAN(i);
      b.setAttribute("aria-pressed", String(i === s.floor));
      b.title = `Floor ${i + 1} of ${n} (ground ${Math.round(f.low)} to ${Math.round(f.high)} m)${here ? " · you are here" : ""}`;
    });
    const follow = $("dungeon-follow");
    follow.hidden = !at || s.auto || n < 2;
    $("dungeon-floor-label").textContent = n < 2 ? "" : `Floor ${s.floor + 1} of ${n}`;
    bar.hidden = false;
  }

  // The ways between floors, doors, fog walls and the way in, on the floor
  // shown.
  const LINK_TEXT = { stairs: "Way", drop: "Drop", lift: "Lift", ladder: "Ladder", warp: "Warp" };
  // Plans built by any version keep the mark the guide stops by; it is no direction.
  const said = (via) => via.replace(/\s*A miss is deadly\.$/, "");
  const MARK_TEXT = { door: "Door", fog: "Fog wall", seal: "Seal", imp: "Imp statue (a Stonesword Key opens its seal)", lift: "Lift", ladder: "Ladder", way: "Way" };
  function drawMarks() {
    marks.clearLayers();
    const s = dg.shown;
    if (!s) return;
    const plan = s.plan;
    for (const l of plan.links) {
      if (l.from !== s.floor) continue;
      const up = l.dh > 0;
      const kind = ["drop", "lift", "ladder", "warp"].includes(l.kind) ? l.kind : up ? "up" : "down";
      const icon = L.divIcon({
        className: `dungeon-mark dungeon-link dungeon-${kind}`,
        html: `<span class="dm-sign"></span><span class="dm-to">${l.to + 1}</span>`,
        iconSize: [34, 22], iconAnchor: [11, 11],
      });
      const what = l.kind === "stairs" ? `Way ${up ? "up" : "down"}` : LINK_TEXT[l.kind] || "Way";
      const mk = L.marker(ll(l.at[0], l.at[1]), { icon, pane: "dungeonMarks", keyboard: false,
        title: `${what} to floor ${l.to + 1}${l.via ? `: ${said(l.via)}` : ""}${l.kind === "drop" ? " (one way)" : ""}` });
      mk.on("click", () => setFloor(l.to, false));
      mk.addTo(marks);
    }
    for (const m of plan.marks || []) {
      if (m.floor !== s.floor) continue;
      const icon = L.divIcon({ className: `dungeon-mark dungeon-thing dungeon-${m.kind}`, html: "", iconSize: [18, 18] });
      L.marker(ll(m.at[0], m.at[1]), { icon, pane: "dungeonMarks", keyboard: false, interactive: true,
        title: `${MARK_TEXT[m.kind] || m.kind}${m.via ? `: ${said(m.via)}` : ""}` }).addTo(marks);
    }
    const e = plan.entrance;
    if (e && e.floor === s.floor) {
      const icon = L.divIcon({ className: "dungeon-mark dungeon-entrance", html: "", iconSize: [22, 22] });
      const mk = L.marker(ll(e.at[0], e.at[1]), { icon, pane: "dungeonMarks", keyboard: false, title: "The way in (and out)" });
      mk.on("click", close);
      mk.addTo(marks);
    }
  }

  // --- the player ---------------------------------------------------------------------

  // Where the player is in the plan shown, with their floor: null when
  // they are not in it.
  function playerAt() {
    const s = dg.shown;
    const p = latest;
    if (!s || !p || !p.inside || p.status !== "tracking" || (p.map && p.map.live)) return null;
    if (String(p.block || "").slice(0, 6) !== s.id || !p.global) return null;
    const x = p.inside.x, y = p.inside.y, h = p.global.y;
    return { x, y, h, floor: floorOf(s.plan, x, y, h) };
  }

  // The player's dot while a plan is shown: where they are in it, pale on
  // another floor than theirs; none when they are not in it.
  function dot() {
    const at = playerAt();
    if (!dg.shown) return undefined;
    if (!at) return null;
    return { x: at.x, y: at.y, live: at.floor === dg.shown.floor };
  }

  function onPosition(p) {
    const inside = p.inside && p.status === "tracking" && !(p.map && p.map.live)
      ? String(p.block || "").slice(0, 6) : null;
    if (dg.closedInside && dg.closedInside !== inside) dg.closedInside = null;
    const s = dg.shown;
    if (s && s.byPlayer && s.id !== inside) {
      // Out of the dungeon (or into another one): back to the land.
      close();
    }
    if (inside && has(inside) && dg.closedInside !== inside && (!dg.shown || dg.shown.byPlayer || dg.shown.id === inside)) {
      if (!dg.shown || dg.shown.id !== inside) {
        open(inside, { byPlayer: true });
        return;
      }
      dg.shown.byPlayer = true;
    }
    const now = dg.shown;
    if (!now) return;
    const at = playerAt();
    if (at && now.auto && at.floor !== now.floor) setFloor(at.floor, true);
    else drawBar();
  }

  // Stage 53: everything in the dungeon shown, in its best order.
  $("dungeon-add-all").addEventListener("click", () => {
    const s = dg.shown;
    const all = s && window.codexItems && window.codexItems.dungeonAll ? window.codexItems.dungeonAll(s.id) : null;
    if (all && window.codexSelect) window.codexSelect.offerAll(all.title, all.candidates, all.title);
  });
  $("dungeon-close").addEventListener("click", () => {
    if (dg.shown && playerAt()) dg.closedInside = dg.shown.id;
    close();
  });
  $("dungeon-follow").addEventListener("click", () => {
    const at = playerAt();
    if (at) setFloor(at.floor, true);
  });
  // Keys: PageUp and PageDown go a floor up and down.
  document.addEventListener("keydown", (e) => {
    if (!dg.shown || e.target.closest("input, textarea, select")) return;
    if (e.key === "PageUp") { setFloor(dg.shown.floor - 1, false); e.preventDefault(); }
    if (e.key === "PageDown") { setFloor(dg.shown.floor + 1, false); e.preventDefault(); }
  });

  hooks.position.push((p) => onPosition(p));
  hooks.open.push(refresh);
  // Another map's tab: the plan goes (and, the player inside, stays
  // closed until they leave the dungeon, as with "Land map").
  hooks.shown.push(() => {
    if (!dg.shown || dg.shown.plan.map === shownMap) return;
    if (playerAt()) dg.closedInside = dg.shown.id;
    close();
  });

  // --- for the other scripts ------------------------------------------------------------

  const api = {
    dg,
    has,
    open: (id, o) => open(id, o || {}),
    close,
    setFloor: (i) => setFloor(i, false),
    floorAt,
    floorOf,
    dot,
    playerAt,
    // The plan shown: { id, floor, plan }, or null.
    shown: () => (dg.shown ? { id: dg.shown.id, floor: dg.shown.floor, plan: dg.shown.plan } : null),
    // Whether a spot (x, y, h) is on the floor shown.
    here: (x, y, h) => !!dg.shown && floorOf(dg.shown.plan, x, y, h) === dg.shown.floor,
    // The points of a line (`[x, y, h]`) in runs on the floor shown and
    // on the others (lat/lngs), for the walking path.
    split(points) {
      const s = dg.shown;
      const here = [], other = [];
      if (!s) return { here: [points.map((q) => ll(q[0], q[1]))], other };
      let run = null, on = null, last = null;
      for (const q of points) {
        let f = Number.isFinite(q[2]) ? floorAt(s.plan, q[0], q[1], q[2]) : null;
        if (f === null) f = last;
        const isHere = f === s.floor;
        const point = ll(q[0], q[1]);
        if (run && isHere === on) run.push(point);
        else {
          const prev = run && run[run.length - 1];
          run = prev ? [prev, point] : [point];
          on = isHere;
          (isHere ? here : other).push(run);
        }
        last = f;
      }
      return { here, other };
    },
    // A button for a popup: "Map of this dungeon".
    button(id, after) {
      if (!has(id)) return null;
      const b = document.createElement("button");
      b.type = "button";
      b.className = "link small dungeon-open-link";
      b.textContent = "Map of this dungeon";
      b.addEventListener("click", () => {
        map.closePopup();
        followBox.checked = false;
        open(id, {}).then(() => after && after());
      });
      return b;
    },
  };
  window.codexDungeon = api;
})();
