// Wayfarer’s Codex page: the in-game guide. Its settings (saved by the DLL
// in config.toml, live in the game without a restart) and the Site of
// Grace to fast travel to when that is shorter than walking: shown in the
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

// The target's travel suggestion, only for the waypoint the bar shows.
function barTravel(route, waypoint) {
  const t = guide.view && guide.view.target;
  if (!t || !t.fast_travel || !route || !waypoint) return null;
  return t.route === route.id && t.waypoint === waypoint.id ? t.fast_travel : null;
}

// The route's own travel ("Best order", stage 60, `foot_m` set) while it
// is still worth it (`planned_travel`):
// "travel to <grace>, then 120 m on foot", what the bar's text leads with
// (plan.js); "" otherwise. The server names only a grace discovered.
function travelLead(route, waypoint) {
  const ft = barTravel(route, waypoint);
  if (!ft || !Number.isFinite(ft.foot_m)) return "";
  return `travel to ${ft.name || "a Site of Grace"}, then ${fmtDistance(ft.foot_m)} on foot`;
}

// In the area of the enemy that carries the stop's items: what to look for
// ("Dropped by an enemy here"). No way is drawn then. "" otherwise.
function lookText(route, waypoint) {
  const t = guide.view && guide.view.target;
  return t && t.look && route && waypoint && t.route === route.id && t.waypoint === waypoint.id ? t.look : "";
}

// The suggestion as a sentence of its own: the route's travel, else
// "Fast travel to <grace> (120 m from it)".
function fastTravelText(route, waypoint) {
  const ft = barTravel(route, waypoint);
  if (!ft) return "";
  const lead = travelLead(route, waypoint);
  if (lead) return `T${lead.slice(1)}`;
  return `Fast travel to ${graceName(ft)} (${fmtDistance(ft.distance_m)} from it)`;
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
  if (t.map === shownMap && ft.map === t.map) {
    graceLayer.addLayer(L.polyline([ll(ft.x, ft.y), ll(t.px[0], t.px[1])], {
      color: "#ffc850", weight: 2, opacity: 0.85, dashArray: "4 6", interactive: false,
    }));
  }
}

const LIFT_WAIT = "Wait for the lift to stop at the exit floor.";

// `force`: also the field being edited (after a refused change).
function renderGuide(force = false) {
  const v = guide.view;
  if (!v) return;
  const s = v.settings;
  const focused = force ? null : document.activeElement;
  const set = (id, prop, value) => { if ($(id) !== focused) $(id)[prop] = value; };
  set("guide-on", "checked", s.enabled);
  set("guide-notices", "checked", s.notices !== false);
  $("guide-notices").disabled = !s.enabled;
  set("guide-arrow", "checked", s.arrow);
  set("guide-trail", "checked", s.trail);
  set("guide-color", "value", s.color);
  set("guide-ahead", "value", String(s.path_ahead_m || 0));
  $("guide-ahead").disabled = !s.enabled;
  set("guide-far", "value", s.fast_travel_m ? String(Math.round(s.fast_travel_m)) : ""); // 0: whenever it is shorter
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
  set("guide-height", "value", String(s.height_m ?? 1.2));
  $("guide-height").disabled = !s.enabled || shown === "drawn";
  const shape = GUIDE_SHAPES.includes(s.shape) ? s.shape : "flow";
  for (const x of GUIDE_SHAPES) {
    const box = $(`guide-shape-${x}`);
    if (box !== focused) box.checked = x === shape;
    box.disabled = !s.enabled || shown === "drawn";
  }
  // Older servers and builds without the renderer offer no ribbon controls.
  $("guide-ribbon").hidden = !v.ribbon_supported;
  const ribbon = v.ribbon_supported && s.enabled && shown === "grace" && shape === "flow";
  set("guide-ribbon-on", "checked", s.ground_ribbon === true);
  set("guide-ribbon-opacity", "value", String(s.ribbon_opacity || 100));
  $("guide-ribbon-on").disabled = !ribbon;
  $("guide-ribbon-opacity").disabled = !ribbon || !s.ground_ribbon;
  // The drawn guide's own switches count when it is part of the style.
  for (const id of ["guide-arrow", "guide-trail", "guide-color"]) $(id).disabled = !s.enabled || shown === "grace";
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
    if (t.closed) where = t.closed;
    if (t.look) where = `${t.look}.`;
    if (t.lift_exit) where = t.hand_lift || LIFT_WAIT;
    if (t.on_player_map && t.no_path) where = "No walking path is known from here.";
    if (t.fast_travel?.pauses && Number.isFinite(t.fast_travel.foot_m)) where = "Walking guidance resumes after fast travel.";
    if (t.fast_travel) where += ` ${fastTravelText({ id: t.route }, { id: t.waypoint })}.`;
  }
  $("guide-where").textContent = where;
  $("guide-problems").hidden = !v.problems.length;
  $("guide-problems").textContent = v.problems.join(" · ");
  drawGrace();
  // Another stop is walked to: its marks on the map and in the list too.
  if (typeof walkedToChanged === "function" && walkedToChanged()) render();
  if (typeof updateGuide === "function") updateGuide();
}

function saveGuide() {
  if (!guide.view) return;
  // Empty: 0, whenever it is shorter. Not a number: as it was.
  const box = $("guide-far");
  const far = box.validity.badInput ? NaN : Number(box.value);
  const settings = {
    enabled: $("guide-on").checked,
    notices: $("guide-notices").checked,
    arrow: $("guide-arrow").checked,
    trail: $("guide-trail").checked,
    color: $("guide-color").value,
    death_waypoint: $("guide-death").checked,
    hide_passed: $("guide-hide").checked,
    insert_best: $("guide-insert").checked,
    path_ahead_m: Number($("guide-ahead").value),
    fast_travel_m: Number.isFinite(far) ? far : guide.view.settings.fast_travel_m,
    // What was chosen, kept while the game does not offer the grace light.
    style: guide.view.grace && guide.view.grace.available
      ? GUIDE_STYLES.find((style) => $(`guide-style-${style}`).checked) || guide.view.settings.style
      : guide.view.settings.style,
    brightness: GUIDE_BRIGHT.find((b) => $(`guide-bright-${b}`).checked) || guide.view.settings.brightness || "day",
    height_m: Number($("guide-height").value),
    shape: GUIDE_SHAPES.find((x) => $(`guide-shape-${x}`).checked) || guide.view.settings.shape || "flow",
  };
  if (guide.view.ribbon_supported) {
    settings.ground_ribbon = $("guide-ribbon-on").checked;
    settings.ribbon_opacity = Number($("guide-ribbon-opacity").value);
  }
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

for (const id of ["guide-on", "guide-notices", "guide-arrow", "guide-trail", "guide-color", "guide-ahead", "guide-far", "guide-death", "guide-hide", "guide-insert",
  "guide-height", "guide-ribbon-on", "guide-ribbon-opacity",
  ...GUIDE_STYLES.map((style) => `guide-style-${style}`), ...GUIDE_BRIGHT.map((b) => `guide-bright-${b}`),
  ...GUIDE_SHAPES.map((x) => `guide-shape-${x}`)]) {
  $(id).addEventListener("change", saveGuide);
}

hooks.guide.push(reloadGuide);
hooks.open.push(reloadGuide);
hooks.shown.push(drawGrace);

// For scripted page tests.
window.codexGuide = guide;

// Use the same authenticated write queue as other changes to the route.
// Resolve the current link on the server, including when the map is panned.
let undoWall = null;
let wallAnswerTimer = 0;
const WALL_ANSWER_MS = 6000;
function wallAnswer(message, id = null) {
  undoWall = id;
  $("wall-result").textContent = message;
  $("wall-undo").hidden = !id;
  $("wall-answer").hidden = false;
  // An answer with an Undo stays; one without goes again, the bar needs no row for it.
  clearTimeout(wallAnswerTimer);
  if (!id) wallAnswerTimer = setTimeout(() => { $("wall-answer").hidden = true; }, WALL_ANSWER_MS);
}

async function showWalls(message = "") {
  $("wall-list").replaceChildren();
  $("wall-note").textContent = "Looking for walls…";
  if (!$("wall-dialog").open) $("wall-dialog").showModal();
  try {
    const closed = await api("GET", "/api/walls");
    $("wall-note").textContent = message || (closed.length ? "" : "No walls are closed.");
    for (const wall of closed.reverse()) {
      const { map, ends: [a, b] } = wall.link;
      const point = a.map((n, i) => Math.round((n + b[i]) / 2));
      const label = el("span", { textContent: MAP_TITLE[map] || map });
      label.append(el("small", { textContent: `${wall.manual ? "Marked by you" : "Found by the guide"} · ${point[0]}, ${point[1]} · ${point[2]} m up` }));
      const open = el("button", { type: "button", textContent: "Reopen" });
      open.addEventListener("click", () => changeWall(open, wall.id));
      const row = el("li");
      row.append(label, open);
      $("wall-list").append(row);
    }
  } catch (err) { $("wall-note").textContent = err.message; }
}

function changeWall(button, id) {
  button.disabled = true;
  enqueue(async () => {
    try {
      const { wall, saved } = await api("POST", "/api/walls", id ? { reopen: id } : { here: true });
      const answer = (id ? "Way reopened." : "Way closed. Looking for a way round.")
        + (saved ? "" : " This change could not be saved.");
      if (!id || id === undoWall || !$("wall-dialog").open) wallAnswer(answer, id ? null : wall.id);
      if ($("wall-dialog").open) await showWalls(answer);
    } catch (err) {
      if ($("wall-dialog").open) await showWalls(err.message);
      else wallAnswer(err.message, undoWall);
    } finally { button.disabled = false; }
  });
}

$("wall-here").addEventListener("click", (e) => changeWall(e.currentTarget));
$("wall-undo").addEventListener("click", (e) => { if (undoWall) changeWall(e.currentTarget, undoWall); });
for (const id of ["guide-walls", "wall-show"]) $(id).addEventListener("click", () => enqueue(() => showWalls()));
$("wall-done").addEventListener("click", () => $("wall-dialog").close());
