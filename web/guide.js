// Wayfarer’s Codex page: the in-game guide. Its settings (saved by the DLL
// in config.toml, live in the game without a restart) and the Site of
// Grace to fast travel to when the next waypoint is far: shown in the
// next-waypoint bar (plan.js) and as a grace mark on the map.
//
// Uses `$`, `hooks`, `map`, `ll`, `shownMap` and `MAP_TITLE` from app.js and
// `api`, `enqueue`, `toast`, `fmtDistance` from plan.js.
"use strict";

const guide = {
  view: null, // GET /api/guide
};

const GUIDE_STYLES = ["drawn", "grace", "both"];
// How bright the grace light is; a server from before the choice sends
// none, which is the default.
const GUIDE_BRIGHT = ["day", "clear", "subtle"];
// What the grace light is drawn as; a server from before the choice
// sends none: it shows rays.
const GUIDE_SHAPES = ["flow", "line", "rays"];

const graceLayer = L.layerGroup().addTo(map);

async function fetchGuide() {
  guide.view = await api("GET", "/api/guide");
  renderGuide();
}

const reloadGuide = () => enqueue(fetchGuide);

// The grace's name in the game's text, or its number until the names are
// read.
function graceName(ft) {
  return ft.name || `Site of Grace ${ft.grace}`;
}

// The suggestion for the bar: "Fast travel to <grace> (120 m from it)",
// only for the waypoint the bar shows.
function fastTravelText(route, waypoint) {
  const t = guide.view && guide.view.target;
  if (!t || !t.fast_travel || !route || !waypoint) return "";
  if (t.route !== route.id || t.waypoint !== waypoint.id) return "";
  return `Fast travel to ${graceName(t.fast_travel)} (${fmtDistance(t.fast_travel.distance_m)} from it)`;
}

function drawGrace() {
  graceLayer.clearLayers();
  const t = guide.view && guide.view.target;
  const ft = t && t.fast_travel;
  if (!ft || ft.map !== shownMap) return;
  const m = L.marker(ll(ft.x, ft.y), {
    icon: L.divIcon({ className: "grace-mark", html: "<span></span>", iconSize: [22, 22], iconAnchor: [11, 11] }),
    keyboard: false,
    // Not clickable: the grace's own symbol under it (places.js) takes the
    // click and opens its popup.
    interactive: false,
  });
  graceLayer.addLayer(m);
  if (t.map === shownMap) {
    graceLayer.addLayer(L.polyline([ll(ft.x, ft.y), ll(t.px[0], t.px[1])], {
      color: "#ffc850", weight: 2, opacity: 0.85, dashArray: "4 6", interactive: false,
    }));
  }
}

// `force`: also the field being edited (after a refused change).
function renderGuide(force = false) {
  const v = guide.view;
  if (!v) return;
  const s = v.settings;
  const focused = force ? null : document.activeElement;
  const set = (id, prop, value) => { if ($(id) !== focused) $(id)[prop] = value; };
  set("guide-on", "checked", s.enabled);
  set("guide-pillar", "checked", s.pillar);
  set("guide-arrow", "checked", s.arrow);
  set("guide-trail", "checked", s.trail);
  set("guide-color", "value", s.color);
  set("guide-far", "value", Math.round(s.fast_travel_m));
  set("guide-death", "checked", s.death_waypoint);
  set("guide-hide", "checked", s.hide_passed);
  set("guide-insert", "checked", s.insert_best !== false);
  // The style: the grace light only where the game has it; otherwise the
  // drawn guide is what the game shows, whatever was chosen, and the note
  // says why.
  const grace = v.grace || { available: false, reason: null };
  const shown = grace.available ? s.style : "drawn";
  for (const style of GUIDE_STYLES) {
    const box = $(`guide-style-${style}`);
    if (box !== focused) box.checked = style === shown;
    box.disabled = !s.enabled || (style !== "drawn" && !grace.available);
  }
  $("guide-style-note").hidden = grace.available;
  $("guide-style-note").textContent = grace.available ? ""
    : `The grace light is not available: ${grace.reason || "the game does not offer it"}. The drawn guide is shown.`;
  // The grace light's brightness counts when the game shows the grace
  // light.
  const bright = GUIDE_BRIGHT.includes(s.brightness) ? s.brightness : "day";
  for (const b of GUIDE_BRIGHT) {
    const box = $(`guide-bright-${b}`);
    if (box !== focused) box.checked = b === bright;
    box.disabled = !s.enabled || shown === "drawn";
  }
  const shape = GUIDE_SHAPES.includes(s.shape) ? s.shape : "flow";
  for (const x of GUIDE_SHAPES) {
    const box = $(`guide-shape-${x}`);
    if (box !== focused) box.checked = x === shape;
    box.disabled = !s.enabled || shown === "drawn";
  }
  // The drawn guide's own switches count when it is part of the style;
  // the pillar and its colour also with the grace light alone, which
  // leaves the pillar to mark a waypoint no walking path leads to.
  for (const id of ["guide-arrow", "guide-trail"]) $(id).disabled = !s.enabled || shown === "grace";
  for (const id of ["guide-pillar", "guide-color"]) $(id).disabled = !s.enabled;
  $("guide-graces").textContent = v.graces.known
    ? `${v.graces.discovered} of ${v.graces.known} Sites of Grace discovered (read from the game).`
    : "Sites of Grace: known once the game is loaded.";
  const t = v.target;
  let where = "No next waypoint: pick a route to follow.";
  if (t) {
    const here = typeof plan === "object" && plan.player && plan.player.name === t.map;
    where = t.on_player_map
      ? `Showing the way to ${t.index + 1}/${t.total} ${t.name || `waypoint ${t.index + 1}`} in the game.`
      : here
        ? "In a dungeon with no walking path known from where you are, or in a loading screen: the game shows the way once there is one."
        : `The next waypoint is on the ${MAP_TITLE[t.map] || t.map} map: the game shows the way once you are there.`;
    if (t.fast_travel) where += ` ${fastTravelText({ id: t.route }, { id: t.waypoint })}.`;
  }
  $("guide-where").textContent = where;
  $("guide-problems").hidden = !v.problems.length;
  $("guide-problems").textContent = v.problems.join(" · ");
  drawGrace();
  if (typeof updateGuide === "function") updateGuide();
}

function saveGuide() {
  if (!guide.view) return;
  const far = Number($("guide-far").value);
  const settings = {
    enabled: $("guide-on").checked,
    pillar: $("guide-pillar").checked,
    arrow: $("guide-arrow").checked,
    trail: $("guide-trail").checked,
    color: $("guide-color").value,
    death_waypoint: $("guide-death").checked,
    hide_passed: $("guide-hide").checked,
    insert_best: $("guide-insert").checked,
    fast_travel_m: Number.isFinite(far) ? far : guide.view.settings.fast_travel_m,
    // What was chosen, kept while the game does not offer the grace light.
    style: guide.view.grace && guide.view.grace.available
      ? GUIDE_STYLES.find((style) => $(`guide-style-${style}`).checked) || guide.view.settings.style
      : guide.view.settings.style,
    brightness: GUIDE_BRIGHT.find((b) => $(`guide-bright-${b}`).checked) || guide.view.settings.brightness || "day",
    shape: GUIDE_SHAPES.find((x) => $(`guide-shape-${x}`).checked) || guide.view.settings.shape || "flow",
  };
  enqueue(async () => {
    try {
      guide.view = await api("PUT", "/api/guide", settings);
      renderGuide();
    } catch (e) {
      renderGuide(true);
      throw e;
    }
  });
}

for (const id of ["guide-on", "guide-pillar", "guide-arrow", "guide-trail", "guide-color", "guide-far", "guide-death", "guide-hide", "guide-insert",
  ...GUIDE_STYLES.map((style) => `guide-style-${style}`), ...GUIDE_BRIGHT.map((b) => `guide-bright-${b}`),
  ...GUIDE_SHAPES.map((x) => `guide-shape-${x}`)]) {
  $(id).addEventListener("change", saveGuide);
}

hooks.guide.push(reloadGuide);
hooks.open.push(reloadGuide);
hooks.shown.push(drawGrace);

// For scripted page tests.
window.codexGuide = guide;
