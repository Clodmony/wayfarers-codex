// Wayfarer’s Codex page: the logbook's walk record (logbook/walk.rs). The
// height where the pointer is on the trail, the ways the mod suggested as a
// layer (off at first), and "Share a walk": one file for the project, with
// what is in it shown first. Nothing is sent from here.
//
// Uses `$`, `map`, `ll`, `shownMap`, `hooks` from app.js, `api` from
// plan.js, `codexLogbook` from logbook.js.
"use strict";

window.codexWalkRecord = (() => {
  const KEY = "wayfarers-codex.suggested-ways";

  // --- the height on the trail -----------------------------------------------
  // Asked where the pointer rests: the record of a playthrough is long.
  const tip = L.tooltip({ className: "walk-tip", direction: "top", offset: [0, -8] });
  let resting = null;
  let asked = 0;
  const hideTip = () => { clearTimeout(resting); asked++; tip.remove(); };
  async function heightAt(at) {
    const mine = ++asked;
    const metres = 8 / map.getZoomScale(map.getZoom(), 0);
    const q = new URLSearchParams({ map: shownMap, x: at.lng.toFixed(1), y: (-at.lat).toFixed(1), r: metres.toFixed(1) });
    let got = null;
    try { got = (await api("GET", `/api/logbook/walk?${q}`)).point; } catch { /* an older mod */ }
    if (mine !== asked || !got) return;
    const [t, x, y, h] = got;
    tip.setLatLng(ll(x, y)).setContent(document.createTextNode(`Height ${Math.round(h)} m · ${new Date(t).toLocaleString([], { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" })}`)).addTo(map);
  }
  map.on("mousemove", (e) => {
    hideTip();
    if (!codexLogbook.layer("trail").on() || map.getZoom() < codexLogbook.JOURNEY_ZOOM) return;
    resting = setTimeout(() => heightAt(e.latlng), 180);
  });
  // Not when the map moves: it follows the player all the time.
  map.on("mouseout zoomstart", hideTip);

  // --- the suggested ways ------------------------------------------------------
  const layer = L.layerGroup();
  let on = false;
  try { on = localStorage.getItem(KEY) === "on"; } catch { /* private mode */ }
  const watchers = [];
  let ways = [];
  let reading = 0;
  function draw() {
    layer.clearLayers();
    if (!on || !codexLogbook.active()) { layer.remove(); return; }
    if (!map.hasLayer(layer)) layer.addTo(map);
    for (const { way } of ways) {
      for (const [name, line] of way.parts || []) {
        if (name !== shownMap || line.length < 2) continue;
        // Not found, or ending at something closed: red.
        L.polyline(line.map(([x, y]) => ll(x, y)), { color: way.found && !way.blocked ? "#6fb7ff" : "#ff8a7a",
          weight: 2, opacity: 0.7, dashArray: "6 5", interactive: false, renderer }).addTo(layer);
      }
    }
  }
  const renderer = L.canvas({ padding: 0.3 });
  async function load() {
    const mine = ++reading;
    if (!on || !codexLogbook.active()) { draw(); return; }
    try {
      const got = (await api("GET", "/api/logbook/ways")).ways || [];
      if (mine !== reading) return;
      ways = got;
    } catch { ways = []; }
    draw();
  }
  let later = null;
  hooks.logbook.push(() => { if (on && !later) later = setTimeout(() => { later = null; load(); }, 10000); });
  hooks.shown.push(draw);
  if (on) setTimeout(load, 0);

  // --- share a walk --------------------------------------------------------------
  const FORM = "https://github.com/Clodmony/wayfarers-codex/issues/new";
  const box = $("walk-share");
  const SHOWN = 100000; // characters of the file the dialog shows
  let local = false;
  fetch("/api/session", { cache: "no-store" }).then((r) => r.json()).then((s) => { local = !!s.local; }).catch(() => {});
  const hours = () => { const h = $("walk-share-hours").value; return h ? `?hours=${h}` : ""; };
  function say(text, bad = false) {
    const p = $("walk-share-state");
    p.textContent = text;
    p.className = bad ? "bad" : "";
    p.hidden = !text;
  }
  // What the file holds, counted from the file itself.
  function sums(v) {
    let m = 0;
    let secs = 0;
    for (const piece of Object.values(v.walk).flat()) {
      for (let i = 1; i < piece.length; i++) m += Math.hypot(piece[i][1] - piece[i - 1][1], piece[i][2] - piece[i - 1][2]);
      secs += piece[piece.length - 1][0] - piece[0][0];
    }
    const of = (k) => v.events.filter((e) => e[1] === k).length;
    const n = (c, one, many) => `${c} ${c === 1 ? one : many}`;
    return [`${(m / 1000).toFixed(1)} km walked in ${n(Math.round(secs / 60), "minute", "minutes")}`, n(of("door"), "door opened", "doors opened"),
      n(of("lift"), "lift ride", "lift rides"), n(of("pickup"), "pickup", "pickups"),
      n(v.ways.filter((w) => w.way).length, "suggested way", "suggested ways")].join(" · ");
  }
  let making = 0;
  async function make() {
    const mine = ++making;
    say("");
    $("walk-share-form").hidden = true;
    $("walk-share-save").disabled = true;
    $("walk-share-sum").textContent = "";
    $("walk-share-text").textContent = "";
    try {
      const r = await fetch(`/api/logbook/record${hours()}`, { cache: "no-store" });
      const text = await r.text();
      if (mine !== making) return;
      if (!r.ok) { say(r.status === 404 ? "Nothing was recorded in that time." : `The file could not be made (${r.status}).`, r.status !== 404); return; }
      $("walk-share-sum").textContent = sums(JSON.parse(text));
      $("walk-share-text").textContent = text.length > SHOWN ? `${text.slice(0, SHOWN)}\n… and so on, ${(text.length / 1e6).toFixed(1)} MB in all.` : text;
      $("walk-share-save").disabled = false;
    } catch (e) {
      if (mine === making) say(`The file could not be made: ${e.message}`, true);
    }
  }
  $("walk-share-hours").addEventListener("change", make);
  $("walk-share-save").addEventListener("click", async () => {
    $("walk-share-save").disabled = true;
    try {
      const { file, version } = await api("POST", `/api/logbook/record${hours()}`, {});
      say(`Saved: ${file}`);
      $("walk-share-form").href = `${FORM}?${new URLSearchParams({ template: "walk.yml", version })}`;
      $("walk-share-form").hidden = false;
      $("walk-share-form").focus();
    } catch (e) {
      say(e.message, true);
    }
    $("walk-share-save").disabled = false;
  });

  return {
    // The layers box's row (layers.js).
    row: {
      on: () => on,
      set: (v) => {
        if (v === on) return;
        on = v;
        try { localStorage.setItem(KEY, v ? "on" : "off"); } catch { /* private mode */ }
        watchers.forEach((f) => f());
        load();
      },
      watch: (fn) => watchers.push(fn),
    },
    layer,
    // Forgotten, or another character.
    clear() { ways = []; load(); },
    local: () => local,
    share() { box.showModal(); make(); },
  };
})();
