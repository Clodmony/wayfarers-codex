// Wayfarer’s Codex page: what blocks an item (the item gates).
//
// The item list carries reviewed gates (`gates`) and, per entry, the ids of
// those before it, the first to pass first. Which are closed now is the
// server's word, read from the game (`/api/items/gates`, the event
// `gates`): the page only shows it, and the game's banner says the same.
// Not read yet: nothing is said. An item with no gate known says nothing
// either; that does not mean it is free.
//
// - A route stop shows the first gate still closed (plan.js). Only a lock
//   moves it last in "Best order"; an enemy's drop is worth the walk.
// - An item's details name every closed gate, areas far ahead included.
//
// `stopFlags` also tells the quests' marks (quests.js) a stop's items.
//
// Uses `items`, `isPicked` from items.js; `plan`, `questStopsChanged` from
// plan.js; `hooks` from app.js; `codexDetails` from details.js.
"use strict";

(() => {
  const gates = { known: false, closed: new Set(), met: new Set(), route: null, stops: {} };
  const TAGS = { lock: "locked", door: "way in", drop: "enemy drop", boss: "boss reward", night: "at night" };

  let byId = null, byFlag = null, of = null;
  function index() {
    if (of === items.file) return;
    of = items.file;
    byId = new Map(((of && of.gates) || []).map((g) => [g.id, g]));
    byFlag = new Map(((of && of.entries) || []).map((e) => [e.flag, e]));
  }

  // The flags of a stop's items. A stop from before stops carried them
  // gets them from the server, which finds them by its spot and name
  // (codex-core's itemstops.rs), as for the banner. Undefined: the server
  // has not said (yet) for this route.
  function stopFlags(w) {
    if (w.items && w.items.length) return w.items;
    if (!gates.known || (gates.route && gates.route !== plan.data.active)) return undefined;
    return gates.stops[w.id] || [];
  }
  // The entries a stop stands for.
  const entriesOf = (w) => (stopFlags(w) || []).map((f) => byFlag.get(f)).filter((e) => !e || !e.respawns);

  const closedOf = (e) => (e.gates || []).map((id) => byId.get(id)).filter((g) => g && gates.closed.has(g.id));
  // Names of people and bosses once met; before that not in spoiler-free
  // mode (as the quests' marks).
  const spoilerFree = () => (window.codexQuests ? window.codexQuests.spoilerFree() : items.settings.spoiler);
  const named = (g, plain, name) => (g[name] && (gates.met.has(g.id) || !spoilerFree()) ? g[name] : g[plain]);

  // What the stop `w` waits on, or null: `{ gate, kind, lock, tag, text,
  // line }`. `line`: the text tells more than the tag and stands under it.
  // One item with nothing before it makes the stop worth the walk, and one
  // that is not locked goes before one that is.
  function stopGate(w) {
    if (!gates.known || !items.known || !items.file || w.death) return null;
    index();
    let mine = null;
    for (const e of entriesOf(w)) {
      if (e && isPicked(e)) continue;
      const g = e && closedOf(e).find((x) => !x.far && TAGS[x.kind]);
      if (!g) return null;
      if (!mine || (mine.kind === "lock" && g.kind !== "lock")) mine = g;
    }
    return mine && { gate: mine.id, kind: mine.kind, lock: mine.kind === "lock", tag: TAGS[mine.kind],
      text: named(mine, "says", "says_named"), line: !mine.tag_only };
  }

  // For an item's details: a sentence per gate closed now.
  function entryGates(e) {
    if (!gates.known || !items.file || !items.known || isPicked(e)) return [];
    index();
    return closedOf(e).filter((g) => TAGS[g.kind]).map((g) => ({ gate: g.id, text: named(g, "how", "how_named") }));
  }

  // The same as lines, kept in step while the details are open.
  function gateLines(e) {
    const box = el("div", { class: "item-gates" });
    box.gatesOf = e;
    fill(box);
    return box;
  }
  function fill(box) {
    const lines = entryGates(box.gatesOf);
    const now = JSON.stringify(lines);
    if (box.dataset.now === now) return false;
    box.dataset.now = now;
    box.hidden = !lines.length;
    box.replaceChildren(...lines.map((g) => el("p", { class: "item-gate", "data-gate": g.gate, textContent: g.text })));
    return true;
  }
  function changed() {
    questStopsChanged();
    const boxes = [...document.querySelectorAll(".item-gates")].filter(fill);
    if (boxes.length) window.codexDetails?.refitPopup();
  }

  const refresh = () => { if (gates.known) changed(); };
  function onGates(st) {
    gates.known = !!st.known;
    gates.closed = new Set(st.closed || []);
    gates.met = new Set(st.met || []);
    gates.route = st.route || null;
    gates.stops = st.stops || {};
    changed();
  }
  hooks.gates.push(onGates);
  hooks.picked.push(refresh);

  window.codexGates = { gates, stopFlags, stopGate, entryGates, gateLines, refresh };
})();
