// Wayfarer’s Codex page: the spiritsprings (stage 39). The winds that throw
// the spectral steed up a cliff, and over which a fall on the steed does
// no harm. The DLL reads them from the player's own game files with the
// walking paths (`/api/path/springs`: where each stands, the ledges above
// it that the jump reaches or a drop is safe from, whether a stone cairn
// seals it); routes take them like lifts and ladders (paths.js names the
// step).
//
// - The game's own map does not mark them, so there is no symbol of the
//   game's to cut: a small drawn swirl, paler for a sealed one.
// - Its own row in the Layers box ("Spiritsprings", on at first).
// - The popup says which way it takes you and near which place the ground
//   above lies. Spoiler-free (the Places tab's switch or the Items tab's):
//   the mark stays, as the other places' symbols do, and a place not
//   discovered yet is not named.
// - Every name is set as text, never as HTML.
//
// Uses `map`, `ll`, `hooks`, `$`, `shownMap`, `options` from app.js, `el`,
// `routeButtons` from plan.js, `fitPopup` from details.js and
// `codexPlaces` from places.js.
"use strict";

(() => {
  // The zoom from which they are drawn (as most places), and how far
  // from a ledge a place may lie to name it (map units: metres).
  const FROM_ZOOM = -3;
  const NAME_WITHIN = 250;
  const springs = { list: [], loaded: false, loading: false };

  const layer = L.layerGroup().addTo(map);
  const popup = L.popup({ minWidth: 260, maxWidth: 320, className: "place-popup spring-popup" });

  const SWIRL = `<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="11" class="spring-disc"/>
    <path class="spring-wind" d="M12 13a1.5 1.5 0 0 1 0-3a3.5 3.5 0 0 1 0 7a5.5 5.5 0 0 1 0-11"/></svg>`;

  async function load() {
    if (springs.loading) return;
    springs.loading = true;
    try {
      const res = await fetch("/api/path/springs", { cache: "no-store" });
      // Not built yet: asked again when the paths' state changes.
      springs.list = res.ok ? await res.json() : [];
      springs.loaded = res.ok;
    } catch { /* asked again with the next state */ }
    springs.loading = false;
    redraw();
  }

  // The place a ledge lies at: the nearest one of the places list, if its
  // name is shown (spoiler-free mode hides the names of places not
  // discovered yet).
  function placeNear(s, at) {
    const P = window.codexPlaces;
    if (!P || !P.places.file) return null;
    let best = null;
    let far = NAME_WITHIN;
    for (const p of P.places.byMap[s.map] || []) {
      if (p.kind === "boss" || !p.name) continue;
      const d = Math.hypot(p.x - at[0], p.y - at[1]);
      if (d < far) { far = d; best = p; }
    }
    return best && P.nameShown(best) ? best.name : null;
  }

  // "Up to and down from the ledge 49 m above, near the Ninth Mt. Gelmir Campsite".
  function wayLine(s, t) {
    const way = t.up && t.down ? "Up to and down from" : t.up ? "Up to" : "Down from";
    const name = placeNear(s, t.at);
    const high = Math.round(t.at[2] - s.at[2]);
    return `${way} the ground ${high} m above${name ? `, near ${name}` : ""}`;
  }

  function body(s) {
    const tops = s.tops || [];
    const parts = [
      el("div", { class: "detail-head" },
        el("div", { class: "detail-pic spring-pic", innerHTML: SWIRL }),
        el("div", { class: "item-title", textContent: "Spiritspring" }),
        el("p", { class: "muted detail-sub", textContent: s.sealed ? "Sealed by a stone cairn" : "A wind for the spectral steed" })),
    ];
    if (tops.length) {
      parts.push(el("ul", { class: "spring-ways" }, ...tops.map((t) => el("li", { class: "spring-way", textContent: wayLine(s, t) }))));
    } else {
      parts.push(el("p", { class: "muted spring-way", textContent: "The ground above it is not on the walking paths: routes do not take it." }));
    }
    parts.push(el("p", { class: "spring-needs", textContent: "Needs Torrent: he is thrown up by the wind, and only on him is the fall into it safe." }));
    if (s.sealed) {
      parts.push(el("p", { class: "spring-needs spring-cairn", textContent: "Sealed: break the stone cairn beside it first." }));
    }
    parts.push(routeButtons({ name: "Spiritspring", x: s.at[0], y: s.at[1], h: s.at[2], map: s.map }, "place"));
    return el("div", { class: "item-popup-body place-popup-body detail-body spring-body" }, ...parts);
  }

  function open(s) {
    const at = ll(s.at[0], s.at[1]);
    const D = window.codexDetails;
    (D && D.fitPopup ? D.fitPopup(popup) : popup).setLatLng(at).setContent(body(s)).openOn(map);
  }

  function redraw() {
    layer.clearLayers();
    if (!map.hasLayer(layer)) return;
    // Not over a dungeon's plan (dungeon.js).
    if (window.codexDungeon && window.codexDungeon.shown()) return;
    const zoom = map.getZoom();
    if (zoom < FROM_ZOOM) return;
    const size = zoom >= -1 ? 24 : 18;
    for (const s of springs.list) {
      if (s.map !== shownMap) continue;
      const icon = L.divIcon({ className: `spring${s.sealed ? " sealed" : ""}`, html: SWIRL, iconSize: [size, size] });
      const mk = L.marker(ll(s.at[0], s.at[1]), { icon, pane: "places", keyboard: false,
        title: s.sealed ? "Spiritspring (sealed)" : "Spiritspring", zIndexOffset: 20 });
      mk.on("click", () => open(s));
      mk.on("contextmenu", () => open(s));
      mk.addTo(layer);
    }
  }

  let state = null;
  hooks.path.push((view) => {
    const now = view && view.status ? view.status.state : null;
    if (now !== state || !springs.loaded) {
      state = now;
      load();
    }
  });
  hooks.open.push(load);
  hooks.shown.push(redraw);
  map.on("zoomend", redraw);
  // The Layers box takes the layer off the map and puts it back.
  layer.on("add", redraw);
  layer.on("remove", () => layer.clearLayers());
  // The names in an open popup follow the spoiler-free switches.
  for (const id of ["places-spoiler", "items-spoiler"]) {
    if ($(id)) $(id).addEventListener("change", () => { if (map.hasLayer(popup)) map.closePopup(popup); });
  }
  load();

  window.codexSprings = { springs, layer, open, wayLine, redraw, draw: redraw };
})();
