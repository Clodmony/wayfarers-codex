// Layers on the map (top right): what the map shows, in one place. Items,
// places and the quest NPCs switch the tabs' own "Show … on the map" boxes
// (so both stay in step); markers and the route are layers of plan.js and paths.js, the
// spiritsprings one of springs.js, the explored map's shade of explored.js (on at first). "Show all" and "Hide
// all" switch them together; the categories and kinds chosen in the Items
// and Places tabs stay as they are. The box folds to a small "Layers"
// button (folded at first; the choice is
// remembered in this browser).

(() => {
  const KEY = "wayfarers-codex.layers";
  const saved = (() => { try { return JSON.parse(localStorage.getItem(KEY)) || {}; } catch { return {}; } })();
  const save = () => { try { localStorage.setItem(KEY, JSON.stringify(saved)); } catch { /* private mode */ } };

  // A layer: its label, whether it is on, and how to switch it.
  const fromBox = (id) => ({
    on: () => $(id).checked,
    set: (v) => { const b = $(id); if (b.checked !== v) { b.checked = v; b.dispatchEvent(new Event("change")); } },
    watch: (fn) => $(id).addEventListener("change", fn),
  });
  const fromGroups = (name, groups) => {
    const apply = (v) => groups.forEach((g) => { if (v) { if (!map.hasLayer(g)) g.addTo(map); } else g.remove(); });
    if (saved[name] === false) apply(false);
    return {
      on: () => saved[name] !== false,
      set: (v) => { saved[name] = v; save(); apply(v); },
      watch: () => {},
    };
  };
  const layers = [
    { id: "items", label: "Items", ...fromBox("items-show") },
    { id: "places", label: "Places", ...fromBox("places-show") },
    { id: "npcs", label: "Quest NPCs", ...fromBox("quests-show") },
    { id: "springs", label: "Spiritsprings", ...fromGroups("springs", [codexSprings.layer]) },
    { id: "markers", label: "Markers", ...fromGroups("markers", [markerLayer]) },
    { id: "route", label: "Route", ...fromGroups("route", [routeLayer, legsLayer]) },
    { id: "explored", label: "Explored", ...fromGroups("explored", [exploredLayer]) },
    { id: "partners", label: "Partners", ...fromGroups("partners", [coopLayer]) },
    { id: "partner-routes", label: "Partners’ routes", ...fromGroups("partner-routes", [coopRouteLayer]) },
    { id: "partner-trails", label: "Partners’ trails", ...fromGroups("partner-trails", [coopTrailLayer]) },
    // The logbook's (stage 33b): saved with the character on the PC.
    { id: "trail", label: "Your trail", ...codexLogbook.layer("trail") },
    { id: "ways", label: "Suggested ways", ...codexWalkRecord.row },
    { id: "journey", label: "Journey", ...codexLogbook.layer("journey") },
  ];

  const Control = L.Control.extend({
    options: { position: "topright" },
    onAdd() {
      const box = L.DomUtil.create("div", "layers-box leaflet-bar");
      box.id = "layers";
      box.setAttribute("role", "group");
      box.setAttribute("aria-label", "What the map shows");
      box.innerHTML = `<button id="layers-toggle" class="layers-toggle" type="button" aria-controls="layers-body" aria-expanded="true">
          <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path d="M12 3 2 8l10 5 10-5Z" fill="currentColor"/>
          <path d="m2 12 10 5 10-5M2 16l10 5 10-5" fill="none" stroke="currentColor" stroke-width="2"/></svg>
          <span>Layers</span><span class="layers-chev" aria-hidden="true"></span></button>
        <div id="layers-body" class="layers-body"><div class="layers-all">
          <button id="layers-all" type="button">Show all</button>
          <button id="layers-none" type="button">Hide all</button>
        </div>` + layers.map((l) => `<label class="layers-row"><input type="checkbox" id="layers-${l.id}"> ${l.label}</label>`).join("") + "</div>";
      L.DomEvent.disableClickPropagation(box);
      L.DomEvent.disableScrollPropagation(box);
      return box;
    },
  });
  new Control().addTo(map);

  $("layers-body").append($("map-extras"));
  $("map-extras").hidden = false;
  const sync = () => layers.forEach((l) => { $(`layers-${l.id}`).checked = l.on(); });
  layers.forEach((l) => {
    $(`layers-${l.id}`).addEventListener("change", (e) => { l.set(e.target.checked); sync(); });
    l.watch(sync);
  });
  function switchAll(visible) {
    for (const layer of layers) layer.set(visible);
    for (const id of ["paths-on","grid"]) fromBox(id).set(visible);
    sync();
  }
  $("layers-all").addEventListener("click", () => switchAll(true));
  $("layers-none").addEventListener("click", () => switchAll(false));
  sync();
  // The logbook's rows only once there is a logbook.
  for (const id of ["trail", "ways", "journey"]) $(`layers-${id}`).closest("label").hidden = !codexLogbook.active();

  // Folded or open: the player's choice once made (any window size), else
  // folded on every screen size.
  const FOLD_KEY = "wayfarers-codex.layers-box";
  const remembered = (() => { try { return localStorage.getItem(FOLD_KEY); } catch { return null; } })();
  const setOpen = (open, keep) => {
    $("layers").classList.toggle("folded", !open);
    $("layers-toggle").setAttribute("aria-expanded", String(open));
    $("layers-body").hidden = !open;
    if (keep) { try { localStorage.setItem(FOLD_KEY, open ? "open" : "folded"); } catch { /* private mode */ } }

  };
  $("layers-toggle").addEventListener("click", () => setOpen($("layers-toggle").getAttribute("aria-expanded") !== "true", true));
  setOpen(remembered === "open", false);
  window.codexLayers = { setOpen };
})();

// Keep the navigation controls clear of the route guidance at the bottom.
map.zoomControl.setPosition("bottomright");
function updateScale() {
  const pixels = map.getZoomScale(map.getZoom(), 0);
  const step = [5,10,20,25,50,100,200,250,500,1000,2000,5000,10000].filter(n => n * pixels <= 98).pop() || 5;
  $("scale").textContent = step < 1000 ? step + " m" : step / 1000 + " km";
  $("scale").style.width = Math.round(step * pixels) + "px";
}
map.on("zoomend", updateScale);
updateScale();
map.on("click popupopen", () => window.codexLayers.setOpen(false, false));
document.addEventListener("keydown", e => {
  if (e.key === "Escape" && !e.defaultPrevented && !$("layers-body").hidden) {
    window.codexLayers.setOpen(false, true);
    $("layers-toggle").focus();
  }
});

// Locate me (under the zoom buttons): back to the player's map, centred on
// them, following again; zoomed in a little if the map is far out.
(() => {
  const Locate = L.Control.extend({
    options: { position: "bottomright" },
    onAdd() {
      const bar = L.DomUtil.create("div", "leaflet-bar locate-box");
      bar.innerHTML = `<button id="locate" type="button" aria-label="Show where I am">
        <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><circle cx="12" cy="12" r="4" fill="currentColor"/>
        <circle cx="12" cy="12" r="8" fill="none" stroke="currentColor" stroke-width="2"/>
        <path d="M12 1v4M12 19v4M1 12h4M19 12h4" stroke="currentColor" stroke-width="2"/></svg></button>`;
      L.DomEvent.disableClickPropagation(bar);
      return bar;
    },
  });
  new Locate().addTo(map);
  $("locate").addEventListener("click", () => {
    backToPlayer();
    if (lastPoint && map.getZoom() < -2) map.setView(ll(lastPoint.x, lastPoint.y), -1);
  });
})();

// Quick route (under Locate me): click it, then click the map where you
// want to go; each click is a waypoint at once (a quick route is made if
// none is followed). Done, Esc or the hint's Done end it.
(() => {
  const Quick = L.Control.extend({
    options: { position: "bottomright" },
    onAdd() {
      const bar = L.DomUtil.create("div", "leaflet-bar quick-route-box");
      bar.innerHTML = `<button id="quick-route" aria-label="Toggle waypoint placement" type="button" aria-pressed="false">
        <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><circle cx="5" cy="19" r="2.5" fill="currentColor"/>
        <circle cx="19" cy="5" r="2.5" fill="currentColor"/><path d="M7 17C11 13 9 9 13 9s4-2 4-2" fill="none"
        stroke="currentColor" stroke-width="2" stroke-dasharray="3 2"/></svg><span id="quick-route-text">Route</span></button>`;
      L.DomEvent.disableClickPropagation(bar);
      return bar;
    },
  });
  new Quick().addTo(map);
  $("quick-route").addEventListener("click", () => setMode("wp"));
})();
