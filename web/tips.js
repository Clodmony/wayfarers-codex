// Wayfarer’s Codex page: hover help. When the mouse rests on a control for
// a second (or keyboard focus does), a small box says what it does. One
// list of texts, `TIPS`, below: a CSS selector and its text (or a function
// of the element, for controls whose meaning changes). A control the list
// does not name shows its `title` the same way (marker names, counts), and
// never the browser's own title box as well. For a mouse and the
// keyboard; on phones and tablets (a finger) only the map's own controls
// (`PRESS` below) show it, on a long press, which then does not click.
//
// The box sits under the control (above it near the bottom of the window),
// never over it, and inside the window; it goes on leaving, a click, a
// scroll and Escape.
"use strict";

(() => {
  const pressed = (on, off) => (e) => (e.getAttribute("aria-pressed") === "true" ? on : off);
  const TIPS = [
    // Header
    ["#maptab-overworld", "Show the Lands Between"],
    ["#maptab-underground", "Show the underground: Siofra, Ainsel, Nokron, Deeproot, the Lake of Rot, Mohgwyn"],
    ["#maptab-dlc", "Show the Realm of Shadow"],
    ["#paths-on", "Draw the walking path to the next waypoint"],
    ["#grid", "Show the game's map blocks as a grid, with their names"],
    ["#follow", "Keep the map centred on you as you move"],
    ["#keep-awake", "Keep this phone or tablet from going to sleep while the page is open"],
    ["#clock", "The time of day: a click changes between 12 and 24 hours"],
    ["#panel-toggle", "Collapse this panel"],
    ["#logbook-open", (e) => (e.getAttribute("aria-expanded") === "true" ? "Back to the map"
      : "Your logbook: the character, the totals, the fights and everything that happened, on one page")],
    ["#layers-toggle", (e) => (e.getAttribute("aria-expanded") === "true" ? "Fold the layers box away"
      : "What the map shows: items, places, markers, the route, the explored map")],
    ["#where-show", "Back to your own map, centred on you"],
    ["#notice-close", "Hide this message"],
    // Map controls
    [".leaflet-control-zoom-in", "Zoom in"],
    [".leaflet-control-zoom-out", "Zoom out"],
    ["#locate", "Show where you are: your map, centred on you, following again"],
    ["#quick-route", pressed("Stop adding waypoints (Esc)", "Add waypoints: each click on the map is one, a quick route if you follow none")],
    ["#modehint-done", "Stop adding (Esc)"],
    ["#layers-all", "Show everything the map draws: items, places, markers, the route, the explored map and the journey"],
    ["#layers-none", "Hide everything the map draws: items, places, markers, the route, the explored map and the journey"],
    ["#layers-items", "Items on the map (the Items tab picks the categories)"],
    ["#layers-places", "Places on the map (the Places tab picks the kinds)"],
    ["#layers-markers", "Your markers on the map"],
    ["#layers-route", "The route followed: its line, waypoints and walking paths"],
    ["#layers-explored", "Darker where this character has not been yet"],
    ["#layers-trail", "Your trail: where this character walked and rode (from the logbook), and on as you go"],
    ["#layers-journey", "Small markers where things happened (deaths, bosses, graces…), only zoomed in; the Logbook picks the kinds"],
    // Explorer tabs
    ["#tab-route", "Plan routes and follow one"],
    ["#tab-markers", "Your own markers on the map"],
    ["#tab-items", "The items: categories, search, what you picked up"],
    ["#tab-places", "Sites of Grace, dungeons, bosses and landmarks"],
    ["#tab-guide", "The way to the next waypoint, shown inside the game"],
    ["#tab-position", "Where the game says you are; the explored map"],
    ["#tab-devices", "Phones and tablets on your home network"],
    // Route
    ["#route-select", "The route you follow"],
    ["#mode-wp", pressed("Stop adding waypoints (Esc)", "Click the map to add waypoints at the end of the route")],
    ["#route-new", "Start a new route with a name, then click the map for its waypoints"],
    ["#route-import", "Load a route file"],
    ["#route-export", "Save this route as a file, to keep or share"],
    ["#route-delete", "Delete this route (press twice)"],
    ["#route-keep-open", "Give this quick route a name of its own"],
    ["#route-keep-save", "Keep the route under this name"],
    ["#route-name", "The route's name"],
    ["#route-radius", "How close you must come for a waypoint to count as reached"],
    ["#route-reset", "Count every waypoint as not reached again"],
    ["#route-walked-again", "Follow it again from its first waypoint"],
    ["#hud-close", "Dismiss this bar"],
    [".ask-new", "Start a new quick route with this waypoint"],
    [".ask-continue", "Add this waypoint to the walked route and follow it on"],
    [".ask-cancel", "Add nothing"],
    ["#guide-death", "After a death, the next waypoint is where your runes lie"],
    ["#guide-hide", "Passed waypoints and finished routes go from the map and the list"],
    ["#route-legs", "Draw the walking paths between all the waypoints"],
    [".wp-state", (e) => (e.classList.contains("wp-reached") ? "Reached: click to undo"
      : e.classList.contains("wp-skipped") ? "Skipped: click to tick it off" : "Click to tick it off by hand")],
    [".wp-name", "This waypoint's name"],
    [".wp-make-next", "Make this the next waypoint"],
    [".wp-focus", "Show it on the map"],
    [".wp-grip", "Drag to move it in the route (Up and Down are in its menu too)"],
    [".wp-more", "Waypoint options"],
    ["#fit-route", "Frame every waypoint on this map and pause following"],
    ["#route-best", "Put the waypoints still ahead in the order that walks the least (the reached ones and the place of your last death stay first)"],
    ["#route-best-undo", "Bring back the order before Best order"],
    ["#mode-select", "Draw a box on the map to add everything in it to a route, in its best order"],
    ["#modehint-view", "Add everything the map shows in view to a route, in its best order"],
    ["#items-add-shown", "Add every item the list shows (its filters and search) and the map has in view to a route, in its best order"],
    ["#area-add-all", "Add everything still to do in the area you are in to a route, in its best order"],
    [".add-all", "Add everything here that is still to do to a route, in its best order"],
    [".wp-up", "Move it one earlier in the route"],
    [".wp-down", "Move it one later in the route"],
    [".wp-del", "Remove it from the route"],
    // Popups
    [".go-here", "Make this the next waypoint, now"],
    [".route-buttons button:not(.go-here)", () => (typeof guide === "object" && guide.view?.settings?.insert_best === false
      ? "Add this as the route's last waypoint" : "Add this to the route where it adds the least walking")],
    [".wp-pop-next", "Make this the next waypoint"],
    [".wp-pop-up", "Move it one earlier in the route"],
    [".wp-pop-down", "Move it one later in the route"],
    [".wp-pop-del", "Remove it from the route"],
    [".wp-pop-list", "Show it in the Route tab's list"],
    [".spot-marker", "Put one of your markers here"],
    // Details in the popups (stage 19)
    [".place-section > .fold-more", "Show the whole list"],
    [".fold-more", (e) => (e.getAttribute("aria-expanded") === "true" ? "Fold it again" : "Show all of it")],
    [".detail-back", "Back to the list this was opened from"],
    [".place-row", "Open this place: what the game says about it"],
    [".entry-row", "Open the item's details: its picture, the game's text and numbers"],
    [".boss-link", "Open the boss this is the reward of"],
    [".dungeon-place", "Open the place: its bosses and Sites of Grace"],
    [".place-in-link", "Open the dungeon it is in"],
    [".boss-more > summary", "The boss's numbers: how much of each damage type it takes, its status resistances"],
    [".item-popup .item-more > summary", "This item's numbers and the game's description"],
    [".pop-save", "Save the marker"],
    [".pop-delete", "Delete the marker"],
    // Markers
    ["#mode-marker", pressed("Stop adding markers (Esc)", "Click the map to put a marker")],
    [".marker-row .link", "Show this marker on the map"],
    [".marker-row .danger", "Delete this marker"],
    // Items
    ["#items-show", "Items on the map"],
    ["#items-spoiler", "Hide the names of what you have not picked up yet"],
    ["#items-search", "Search all maps by item, boss, NPC or place name"],
    ["#items-hide-found", "Take the items you picked up off the map (they are faded otherwise)"],
    ["#items-regrow", "Also show the plants and materials that grow back after a rest (never counted)"],
    ["#items-srcs-all", "Show every source, or none"],
    ["#items-cats-all", "Show every category on the map"],
    ["#items-cats-none", "Take every category off the map"],
    // Places
    ["#places-show", "Places on the map"],
    ["#places-hide-found", "Take graces lit, bosses defeated and places found off the map"],
    ["#places-spoiler", "Hide the names of places you have not found yet"],
    ["#places-search", "Search all maps by place or boss name"],
    ["#places-all", "Show every kind of place on the map"],
    ["#places-none", "Take every kind of place off the map"],
    // Quests (a reward's own chip shows its title: its items, who gives
    // it, whether it is picked up)
    ["#quests-show", "Quest NPCs on the map, where each stands now"],
    ["#quests-spoiler", "Only NPCs you have met, the steps up to the next one, and the rewards of the steps you reached"],
    ["#quests-search", "Find a questline by its NPC's name"],
    [".quest-rewards-more", "Open the questline: every reward, by step and outcome"],
    // Guide
    ["#guide-on", "Show the way to the next waypoint inside the game, on your screen only"],
    ["#guide-ahead", "How far ahead the guide shows the path in the game"],
    ["#guide-style-drawn", "Arrows and a trail in your colour"],
    ["#guide-style-grace", "A golden line of the game's own light along the way"],
    ["#guide-style-both", "The drawn guide with the golden line"],
    ["#guide-ribbon-on", "Add a ribbon under Flow with Grace light alone"],
    ["#guide-ribbon-opacity", "How much of the ground shows through the ribbon"],
    ["#guide-shape-line", "The grace light as a line on the ground"],
    ["#guide-shape-rays", "The grace light as rays into the sky, seen from further away"],
    ["#guide-shape-flow", "The grace light as light that runs along the way, like a grace's guidance"],
    ["#guide-bright-day", "Clear by day, subtle at night"],
    ["#guide-bright-clear", "A strong band, day and night"],
    ["#guide-bright-subtle", "Pools of gold, day and night"],
    ["#guide-arrow", "Arrows on the ground ahead of you"],
    ["#guide-trail", "A trail of dashes toward the waypoint"],
    ["#guide-color", "The drawn guide's colour"],
    ["#guide-far", "Empty: fast travel is suggested whenever it is shorter. A distance: only for longer walks"],
    // Position
    ["#explored-record", "Record where this character goes, for the explored map"],
    ["#explored-forget", "Forget where this character has been (press twice)"],
    // Logbook (stage 33b)
    ["#logbook-close", (e) => (e.textContent === "Close panel" ? "Close the logbook beside the map" : "Back to the map (Esc)")],
    ["#lb-split-toggle", pressed("Close the logbook beside the map", "The logbook beside the map (split view)")],
    ["#lb-full", "The whole logbook over the map"],
    ["#lb-swap", "Put the panel on the other side of the map"],
    ["#lb-window", "The logbook in a window of its own, for a second screen"],
    ["#lb-divider", "Drag, or use the arrow keys, to resize the logbook panel"],
    ["#lb-customize", (e) => (e.getAttribute("aria-expanded") === "true" ? "Close the section choices"
      : "Choose which sections and figures this page shows (kept in this browser)")],
    ["#lb-settings-jump", "Recording, the map's switches and forgetting"],
    ["#lb-reset-layout", "Show every section and figure again"],
    ["#lb-recording", "Whether the journey of this character is written down now"],
    ["#lb-explored", "How much of each map this character has seen (the explored map)"],
    ["#lb-stat-play_seconds", "Play time: the game's own clock when it can be read, else the time in the world"],
    ["#lb-stat-deaths", "Every death of this character since the logbook began"],
    ["#lb-stat-bosses_defeated", "Counted from your save, so it includes what you did before the logbook began"],
    ["#lb-walked", "On foot, without warps, load screens and falls"],
    ["#lb-ridden", "On Torrent, without warps, load screens and falls"],
    [".lb-item-chip", "Open the item's details"],
    ["#lb-region-sort", "Sort the regions by time, deaths or items"],
    [".lb-boss-name", "Show where you defeated it on the map"],
    ["#lb-heat-canvas", "Brighter where you died more often; click a spot to see it on the map"],
    ["[id^='lb-heat-']", "Show the deaths on this map"],
    ["#lb-kinds-all", "Show every kind of event in the timeline"],
    ["#lb-kinds-none", "Show no kind; then pick the ones you want"],
    [".lb-kind-chip", "Show or hide this kind of event in the timeline"],
    [".lb-map-link", "Show it on its map; Return to logbook comes back here"],
    ["#lb-more", "Show older events"],
    [".lb-chart svg", "Point at the chart for its values"],
    [".lb-values > summary", "The chart's values as a table"],
    ["#lb-record", "Write down what happens, the trail and the totals for this character (kept on this PC)"],
    ["#lb-trail", "Draw your trail on the map: where you walked and rode, and on as you go"],
    ["#lb-journey", "Small markers on the map where things happened, only when zoomed in"],
    ["[id^='lb-jk-']", "Which kinds of journey markers the map shows"],
    ["#lb-forget-trail", "Forget the walked trail of this character (asks first)"],
    ["#lb-forget-journey", "Forget the events of this character's journey (asks first)"],
    ["#lb-forget-all", "Forget this character's whole logbook: the recorded totals start again (asks first)"],
    [".lb-pop-open", "Back to this event in the logbook"],
    ["#lb-item-back", "Back to the logbook (Esc)"],
    // Devices
    ["#lan-on", "Let phones and tablets on your home network open the map"],
    ["#lan-new-code", "Make a new pairing code"],
    ["#devices-remove-all", "Remove every paired device"],
  ];

  const DELAY = 900;
  // Only for a mouse: a finger's taps (phones, tablets) show nothing.
  let touch = false;
  const box = document.createElement("div");
  box.id = "tip";
  box.setAttribute("role", "tooltip");
  box.hidden = true;
  document.body.append(box);

  // The control a tip belongs to, from the element under the pointer: the
  // nearest one the list names (a label counts for its input), else one
  // with a title.
  function find(start) {
    for (let e = start; e && e !== document.body; e = e.parentElement) {
      if (e.id === "tip") return null;
      for (const [sel, text] of TIPS) {
        if (e.matches(sel) || (e.tagName === "LABEL" && e.control && e.control.matches(sel))) {
          return { el: e, text: typeof text === "function" ? text(e.tagName === "LABEL" && e.control && !e.matches(sel) ? e.control : e) : text };
        }
      }
      if (e.getAttribute("title") || e.dataset.tipTitle) return { el: e, text: e.getAttribute("title") || e.dataset.tipTitle };
    }
    return null;
  }

  let timer = null;
  let shown = null; // the control whose tip is shown or waited for
  // The browser's own title box would show too: the title is set aside
  // while the pointer is on the control, and put back after.
  function quiet(e) {
    const t = e.getAttribute("title");
    if (t) { e.dataset.tipTitle = t; e.removeAttribute("title"); }
  }
  function restore(e) {
    if (e && e.dataset.tipTitle !== undefined) {
      if (!e.getAttribute("title")) e.setAttribute("title", e.dataset.tipTitle);
      delete e.dataset.tipTitle;
    }
  }

  function hide() {
    clearTimeout(timer);
    timer = null;
    box.hidden = true;
    if (shown) {
      shown.removeAttribute("aria-describedby");
      restore(shown);
    }
    shown = null;
  }

  function place(target) {
    const r = target.getBoundingClientRect();
    const w = box.offsetWidth, h = box.offsetHeight;
    const vw = document.documentElement.clientWidth, vh = document.documentElement.clientHeight;
    let top = r.bottom + 8;
    if (top + h > vh - 4) top = r.top - h - 8; // no room below: above it
    if (top < 4) top = Math.min(vh - h - 4, r.bottom + 8);
    let left = r.left + r.width / 2 - w / 2;
    left = Math.max(4, Math.min(vw - w - 4, left));
    box.style.left = `${Math.round(left)}px`;
    box.style.top = `${Math.round(top)}px`;
  }

  function arm(found) {
    if (shown === found.el) return;
    hide();
    shown = found.el;
    quiet(found.el);
    timer = setTimeout(() => {
      timer = null;
      if (!shown || !shown.isConnected) { hide(); return; }
      // The text now: it may have changed while waiting.
      const now = find(shown);
      const text = now && now.el === shown ? now.text : found.text;
      if (!text) return;
      box.textContent = text; // text only, never HTML
      box.hidden = false;
      place(shown);
      shown.setAttribute("aria-describedby", "tip");
    }, DELAY);
  }

  document.addEventListener("pointerdown", (ev) => { touch = ev.pointerType !== "mouse"; }, true);
  document.addEventListener("pointerover", (ev) => {
    if (ev.pointerType !== "mouse") return;
    touch = false;
    const found = find(ev.target);
    if (!found) { hide(); return; }
    arm(found);
  });
  document.addEventListener("pointerout", (ev) => {
    if (shown && !shown.contains(ev.relatedTarget)) hide();
  });
  // (A long press's own tip stays when the finger lifts: see below.)
  const hideUnlessPressed = (ev) => { if (!(press && press.shown && press.el.contains(ev.target))) hide(); };
  document.addEventListener("mousedown", hideUnlessPressed, true);
  document.addEventListener("click", hideUnlessPressed, true);
  document.addEventListener("wheel", hide, { capture: true, passive: true });
  document.addEventListener("scroll", hide, true);
  document.addEventListener("keydown", (ev) => { if (ev.key === "Escape") hide(); });
  // Keyboard focus: the same box after the same wait.
  document.addEventListener("focusin", (ev) => {
    if (touch || !ev.target.matches || !ev.target.matches(":focus-visible")) return;
    const found = find(ev.target);
    if (found) arm(found);
  });
  document.addEventListener("focusout", hide);
  // The map moving (the player followed) takes only the tips over the map
  // along: one in the logbook or the panel stays.
  map.on("movestart zoomstart", () => { if (shown && $("mapwrap").contains(shown)) hide(); });

  // A finger: a long press on one of the map's controls shows its text
  // (until the next touch or a few seconds), and the press does not click.
  const PRESS = "#layers-toggle, #locate, #quick-route, .leaflet-control-zoom-in, .leaflet-control-zoom-out, #panel-toggle, #logbook-open";
  const LONG = 550;
  let press = null; // { el, x, y, timer, shown }
  let pressHide = null;
  document.addEventListener("pointerdown", (ev) => {
    if (ev.pointerType === "mouse") return;
    const target = ev.target.closest && ev.target.closest(PRESS);
    if (press) clearTimeout(press.timer);
    press = null;
    if (!target) return;
    press = { el: target, x: ev.clientX, y: ev.clientY, shown: false };
    press.timer = setTimeout(() => {
      const found = find(target);
      if (!found || !found.text || !target.isConnected) return;
      hide();
      box.textContent = found.text;
      box.hidden = false;
      place(target);
      press.shown = true;
      clearTimeout(pressHide);
      pressHide = setTimeout(() => { if (!shown) box.hidden = true; }, 3500);
    }, LONG);
  }, true);
  const cancel = (ev) => {
    if (!press || press.shown) return;
    if (ev.type === "pointermove" && Math.hypot(ev.clientX - press.x, ev.clientY - press.y) < 10) return;
    clearTimeout(press.timer);
    press = null;
  };
  document.addEventListener("pointermove", cancel, true);
  document.addEventListener("pointercancel", cancel, true);
  document.addEventListener("pointerup", (ev) => { if (press && !press.shown) cancel(ev); }, true);
  // The click that ends a long press does nothing else; neither does the
  // browser's own menu for it.
  document.addEventListener("click", (ev) => {
    if (press && press.shown && press.el.contains(ev.target)) { ev.preventDefault(); ev.stopImmediatePropagation(); }
    press = null;
  }, true);
  document.addEventListener("contextmenu", (ev) => {
    if (ev.target.closest && ev.target.closest(PRESS)) ev.preventDefault();
  }, true);

  // For the page test.
  window.codexTips = { TIPS, DELAY, PRESS, LONG, find };
})();
