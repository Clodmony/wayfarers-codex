// Wayfarer’s Codex page: routes, waypoints, live progress and personal
// markers. Everything is stored by the DLL (files on the gaming PC); this
// script shows it and sends changes. Progress is ticked off by the DLL from
// the live position, so it counts with no page open, and every open page
// (PC, phone) reloads when the server announces a change.
//
// A route can mix maps: each map shows its own waypoints and the route line
// between consecutive waypoints on it; waypoints and markers added by
// clicking go on the map shown.
//
// Uses `map`, `ll`, `hooks`, `$`, `followBox`, `shownMap`, `pickMap` and
// `MAP_TITLE` from app.js.
"use strict";

const plan = {
  data: { routes: [], markers: [], active: null, problems: [], radius_default_m: 30 },
  mode: null, // null, "wp" or "marker"
  dragging: false,
  player: null, // last player map point {name, x, y, live}
  queue: Promise.resolve(),
  // How long a request may take before the queue goes on (ms).
  apiMs: 15000,
  // The best order of so many stops: 500 take 40 s on a free computer, and
  // several times that beside the game.
  orderMs: (stops) => 60000 + 500 * stops,
  // The guide bar of a walked route: the route walked while this page
  // looked, the one whose bar is gone (dismissed, or its time was up),
  // and the timer that takes it away.
  justWalked: null,
  barGone: null,
  barTimer: null,
  barFor: null,
};
// How long "route complete" stays when walked routes go from sight.
const DONE_BAR_MS = 6000;

// --- server calls ----------------------------------------------------------------

async function api(method, path, body, ms = plan.apiMs) {
  const init = { method, cache: "no-store", signal: AbortSignal.timeout(ms) };
  if (body !== undefined) {
    init.headers = { "Content-Type": "application/json" };
    init.body = JSON.stringify(body);
  }
  let res, json = null;
  try {
    res = await fetch(path, init);
    try { json = await res.json(); } catch (e) { if (e.name === "TimeoutError") throw e; /* empty body */ }
  } catch (e) {
    if (e.name !== "TimeoutError") throw e;
    const err = new Error("The server did not answer in time.");
    err.timeout = true;
    throw err;
  }
  if (!res.ok) {
    const err = new Error((json && json.error) || `${res.status} ${res.statusText}`);
    err.status = res.status;
    throw err;
  }
  return json;
}

// Runs server changes one after another, so each sees the previous result.
function enqueue(job) {
  plan.queue = plan.queue.then(job).catch((e) => {
    toast(e.message);
    // The lost request may have been done: show what the server has.
    if (e.timeout) return fetchData().catch(() => {});
  });
  return plan.queue;
}

const reload = () => enqueue(fetchData);

async function fetchData() {
  const before = plan.data.active;
  plan.data = await api("GET", "/api/data");
  // The route followed until now was walked to its end.
  if (!plan.data.active && before && plan.data.finished === before) plan.justWalked = before;
  render();
}

function toast(text, ms = 5000) {
  const el = $("toast");
  el.textContent = text;
  el.hidden = false;
  clearTimeout(toast.timer);
  toast.timer = setTimeout(() => { el.hidden = true; }, ms);
}

const activeRoute = () => plan.data.routes.find((r) => r.id === plan.data.active) || null;

// Sends a changed copy of route `r` with the rev it was based on; the
// saved route replaces it. A conflict (another device changed it) reloads
// instead and gives null. `byHand`: the player moved a waypoint, so the one
// that comes first by it is walked to first, as after "Make next".
async function putRoute(r, copy, byHand = false) {
  try {
    const saved = await api("PUT", `/api/routes/${r.id}`, {
      rev: r.rev, name: copy.name, radius_m: copy.radius_m, waypoints: copy.waypoints, by_hand: byHand,
    });
    plan.data.routes = plan.data.routes.map((x) => (x.id === saved.id ? saved : x));
    render();
    return saved;
  } catch (e) {
    toast(e.status === 409 ? "The route changed on another device; reloaded it." : e.message);
    await fetchData();
    return null;
  }
}

// Changes the active route: `mutate` edits a copy.
function editRoute(mutate, byHand = false) {
  return enqueue(async () => {
    const r = activeRoute();
    if (!r) return;
    const copy = structuredClone(r);
    mutate(copy);
    await putRoute(r, copy, byHand);
  });
}

// A quick route ("Quick route", "Quick route 2", ...): made when a waypoint
// is added with no route chosen, no name asked. "Keep as…" names it.
const QUICK = /^Quick route( \d+)?$/;
const isQuick = (r) => !!r && QUICK.test(r.name);

async function newRoute(base) {
  const names = new Set(plan.data.routes.map((r) => r.name));
  let name = base;
  for (let n = 2; names.has(name); n++) name = `${base} ${n}`;
  const r = await api("POST", "/api/routes", { name });
  await api("POST", "/api/active", { route: r.id });
  await fetchData();
  return activeRoute();
}

const round1 = (v) => Math.round(v * 10) / 10;

// A waypoint from what was clicked: a place, a boss, an item or a spot on
// the map (`{name, x, y, map}`, and `h` when its height is known). Every
// waypoint "Go here" and "Add to route" make comes from here. With a
// height the walking path ends on the waypoint's own floor: the door at
// the foot of a wall, not the top of the wall.
function waypointFrom(src) {
  const wp = { id: 0, name: (src.name || "").slice(0, 80), x: round1(src.x), y: round1(src.y), map: src.map || shownMap };
  if (typeof src.h === "number" && Number.isFinite(src.h)) wp.h = round1(src.h);
  // What lies in a small dungeon (`m31_03`) is reached only in there,
  // and a Site of Grace also by lighting it (its flag).
  if (typeof src.dungeon === "string" && /^m\d\d_\d\d$/.test(src.dungeon)) wp.dungeon = src.dungeon;
  if (Number.isInteger(src.grace) && src.grace > 0) wp.grace = src.grace;
  // What was put on an item is reached by picking it up (its flags).
  if (Array.isArray(src.items) && src.items.length) wp.items = src.items;
  // Its items wait on a quest (stage 72): said on the page and in the game.
  const need = questNeed(wp);
  if (need) wp.needs = need.needs;
  return wp;
}

// --- stops that wait on a quest (stage 72) -------------------------------------

// What the stop `w` waits on (quests.js `stopNeeds`): null for nothing,
// undefined while the quests or the flags are not known.
function questNeed(w) {
  const Q = window.codexQuests;
  return Q && Q.stopNeeds ? Q.stopNeeds(w) : undefined;
}
// Whether it waits: from the quests, else from what the page last wrote.
function waitsOnQuest(w) {
  if (w.death) return false;
  const need = questNeed(w);
  return need === undefined ? !!w.needs : !!need;
}

// What blocks its item now (gates.js): null for nothing known.
function stopGate(w) {
  return window.codexGates ? window.codexGates.stopGate(w) : null;
}
// Whether it goes last in an order: it waits on a quest or is locked. What
// an enemy drops, or what is there at night, is worth the walk.
function waitsLast(w) {
  return waitsOnQuest(w) || !!stopGate(w)?.lock;
}
// "2 wait on a quest", "1 is locked", or both.
function lastWhy(list) {
  const q = list.filter((w) => waitsOnQuest(w)).length;
  const l = list.length - q;
  return [q && `${q} wait${q === 1 ? "s" : ""} on a quest`, l && `${l} ${l === 1 ? "is" : "are"} locked`]
    .filter(Boolean).join(" and ");
}

// The route followed keeps `needs` on its stops in step with the quest
// flags, so that the game's banner (which cannot read the quests) says
// it: written when a stop starts to wait, cleared when its step is
// reached. Every open page works out the same, so they agree.
let needsWriting = null;
function syncNeeds() {
  const r = activeRoute();
  if (!r) return;
  // Not known (yet): what was written stays.
  const want = (w) => {
    const need = w.death ? null : questNeed(w);
    return need === undefined ? w.needs || "" : need ? need.needs : "";
  };
  const diff = r.waypoints.filter((w) => want(w) !== (w.needs || ""));
  if (!diff.length) return;
  const key = `${r.id}:${r.rev}:${diff.map((w) => `${w.id}=${want(w)}`).join()}`;
  if (needsWriting === key) return;
  needsWriting = key;
  // Quietly: two pages writing the same at once is no conflict to report.
  enqueue(async () => {
    const now = activeRoute();
    if (!now || now.id !== r.id) return;
    const copy = structuredClone(now);
    for (const w of copy.waypoints) {
      const n = want(w);
      if (n) w.needs = n;
      else delete w.needs;
    }
    try {
      const saved = await api("PUT", `/api/routes/${now.id}`, {
        rev: now.rev, name: copy.name, radius_m: copy.radius_m, waypoints: copy.waypoints,
      });
      plan.data.routes = plan.data.routes.map((x) => (x.id === saved.id ? saved : x));
    } catch {
      await fetchData();
      return;
    }
    render();
  }).then(() => { if (needsWriting === key) needsWriting = null; });
}
// Called by quests.js when the flags or the quests change.
function questStopsChanged() {
  syncNeeds();
  if (plan.dragging || !activeRoute()) return; // redrawn on drag end
  if (typingInPanel()) plan.panelStale = true; // once the field is left
  else renderPanel();
}

// "Make the quest my route": the quest tracker's steps still ahead, each
// where "Go here" would lead, as the route followed now. The route made
// for that questline before (its `quest`, the line's id) is used again:
// its waypoints still ahead become the steps ahead now, those reached
// (and the place of the last death) stay. Otherwise a new route, named after the quest.
function questAsRoute(need) {
  const Q = window.codexQuests;
  const spots = Q && Q.stepsAhead ? Q.stepsAhead(need.line) : [];
  if (!spots.length) {
    toast(`No step of ${need.quest} ahead has a place on the map.`);
    return;
  }
  const was = activeRoute();
  enqueue(async () => {
    const mine = plan.data.routes.find((x) => x.quest === need.line.id);
    let r;
    if (mine) {
      if (plan.data.active !== mine.id) await api("POST", "/api/active", { route: mine.id });
      await fetchData();
      r = activeRoute();
    } else {
      const names = new Set(plan.data.routes.map((x) => x.name));
      let name = need.quest.slice(0, 80);
      for (let n = 2; names.has(name); n++) name = `${need.quest.slice(0, 74)} ${n}`;
      const made = await api("POST", "/api/routes", { name, quest: need.line.id });
      await api("POST", "/api/active", { route: made.id });
      await fetchData();
      r = activeRoute();
    }
    if (!r) return;
    const copy = structuredClone(r);
    // The place of the last death stays, as do the waypoints reached.
    copy.waypoints = [...r.waypoints.filter((w) => w.death || doneOf(r, w)), ...spots.map((s) => waypointFrom(s))];
    const saved = await putRoute(r, copy);
    if (!saved) return;
    const kept = was && was.id !== saved.id ? `; “${was.name}” is kept with its stop` : "";
    toast(mine ? `Following “${saved.name}” again, with the steps ahead now${kept}.` : `Following “${saved.name}” now${kept}.`);
  });
}

// The line under a stop that waits on a quest: what it waits on, then
// "Make the quest my route" (not when out of reach) and "Skip this stop".
function questRow(r, w, need, which) {
  const box = el("div", { class: `wp-quest${need && need.lost ? " lost" : ""}` });
  box.append(el("span", { class: "wp-quest-text",
    textContent: need ? need.text : `Needs ${w.needs}` }));
  const buttons = el("span", { class: "wp-quest-buttons" });
  if (need && !need.lost) {
    buttons.append(el("button", { class: "small wp-quest-route", type: "button", textContent: "Make the quest my route",
      "aria-label": `Make ${need.quest} your route`, onclick: () => questAsRoute(need) }));
  }
  buttons.append(el("button", { class: "small wp-quest-skip", type: "button", textContent: "Skip this stop",
    "aria-label": `Skip ${which}`, onclick: () => progress({ action: "skip", waypoint: w.id }) }));
  box.append(buttons);
  return box;
}

// The line under a stop something blocks: what opens it, or how to get it
// (gates.js `line`: not where the tag says it all).
function gateRow(w, g, which) {
  const box = el("div", { class: `wp-quest wp-block wp-block-${g.kind}`, "data-gate": g.gate },
    el("span", { class: "wp-quest-text", textContent: g.text }));
  if (g.lock) {
    box.append(el("span", { class: "wp-quest-buttons" },
      el("button", { class: "small wp-quest-skip", type: "button", textContent: "Skip this stop",
        "aria-label": `Skip ${which}`, onclick: () => progress({ action: "skip", waypoint: w.id }) })));
  }
  return box;
}

// Adds the waypoint `wp` ({name, x, y, map}) to the route followed (a
// quick route if there is none): at the end, or with `now` right before
// the next waypoint, which it then is ("Go here"). A route walked to its
// end is not just added to: the player is asked first (askContinue).
function addToRoute(src, opts = {}) {
  const point = waypointFrom(src);
  return enqueue(async () => {
    const walked = walkedRoute();
    if (walked) return askContinue(walked, point, opts);
    closeAsk();
    await putWaypoint(activeRoute() || await newRoute("Quick route"), point, opts);
  });
}

async function putWaypoint(r, point, { now = false, quiet = false } = {}) {
  const copy = structuredClone(r);
  let at = now && r.next !== null && r.next !== undefined ? r.next : copy.waypoints.length;
  // Stage 53: a single new waypoint goes where it adds the least walking
  // (unless the route setting says at the end, or it is "Go here").
  // Stage 72: a stop that waits on a quest goes last (its stops stay
  // last), any other before those.
  const waits = !now && waitsLast(point);
  const best = now || waits ? null : await bestSlot(r, point);
  if (best && best.at !== null) at = best.at;
  if (!now && !waits) at = Math.min(at, questTail(r));
  copy.waypoints.splice(at, 0, point);
  let saved = await putRoute(r, copy);
  if (!saved) return;
  // Stage 62: the legs it changes that travel, marked as "Best order"
  // marks them (the new waypoint has its id now).
  if (best?.at != null && (best.travel_in || best.travel_on || best.travel_later.length)) {
    const marked = structuredClone(saved);
    const ws = marked.waypoints;
    const mark = (w, via, before) => {
      if (!w || !via) return;
      w.travel = { grace: via.grace, foot_m: Math.round(via.foot_m), after: before ? before.id : 0 };
      if (via.unlocks?.length) w.travel.unlocks = via.unlocks.map((i) => ws[best.positions[i]].id);
    };
    mark(ws[at], best.travel_in, ws[at - 1]);
    mark(ws[at + 1], best.travel_on, ws[at]);
    for (const [dest, via] of best.travel_later) {
      mark(ws[dest], via, ws[dest - 1]);
    }
    saved = (await putRoute(saved, marked)) || saved;
  }
  if (best) {
    const text = slotText(saved, at, point, best);
    // Map clicks (quiet) say where only when it is not the end, and why
    // it is the end once per reason.
    const why = best.reason && !plan.slotSaid.has(best.reason);
    if (text && (!quiet || best.moved || why)) {
      if (best.reason) plan.slotSaid.add(best.reason);
      toast(text);
      return;
    }
  }
  if (now) {
    const next = await api("POST", `/api/routes/${r.id}/progress`, { action: "set_next", waypoint: saved.waypoints[at].id });
    plan.data.routes = plan.data.routes.map((x) => (x.id === next.id ? next : x));
    render();
  }
  if (!quiet) {
    const what = point.name ? `“${point.name}”` : "This spot";
    toast(now ? `${what} is the next waypoint.` : `Added ${what} to the route.`);
  }
}

// Where a single new waypoint goes (stage 53): the server's cheapest
// insertion among the waypoints still ahead, with the player's position
// (or, without it, before the first of them) counted as a slot. Null when
// the setting puts new waypoints at the end, or nothing is ahead.
// `{ at, moved, reason, added_m, at_end_m }`: `at` an index into the
// route's waypoints, null to put it at the end.
plan.slotSaid = new Set();
// Where the stops still ahead that wait on a quest or are locked begin at the end of
// route `r` (stage 72): its length when none is there.
function questTail(r) {
  let at = r.waypoints.length;
  while (at > 0 && (doneOf(r, r.waypoints[at - 1]) || waitsLast(r.waypoints[at - 1]))) at--;
  // Done ones just before them are not part of the tail.
  while (at < r.waypoints.length && doneOf(r, r.waypoints[at])) at++;
  return at;
}

async function bestSlot(r, point) {
  const s = typeof guide === "object" && guide.view ? guide.view.settings : null;
  if (s && s.insert_best === false) return null;
  // The stops waiting on a quest at the end (stage 72) stay there.
  const tail = questTail(r);
  const ahead = r.waypoints.map((w, i) => ({ w, i })).filter(({ w, i }) => !doneOf(r, w) && i < tail);
  if (!ahead.length) return null;
  const stop = (p) => {
    const o = { map: mapOf(p), x: p.x, y: p.y };
    if (typeof p.h === "number") o.h = p.h;
    if (p.dungeon) o.dungeon = p.dungeon;
    if (Number.isInteger(p.grace) && p.grace > 0) o.grace = p.grace;
    return o;
  };
  let ans;
  try {
    ans = await api("POST", "/api/path/order", {
      from: plan.player && plan.player.live ? "player" : null,
      points: ahead.map(({ w }) => stop(w)),
      keep_first: ahead[0].w.death ? 1 : 0,
      insert: stop(point),
      // The Route setting "Use travel between Sites of Grace" (select.js):
      // on unless switched off.
      travel: localStorage.getItem("wayfarers-codex.travel") !== "0",
    }, plan.orderMs(ahead.length));
  } catch (e) {
    return { at: null, moved: false, reason: e.status === 400 ? "too_many" : "no_graph" };
  }
  if (ans.at === null || ans.at === undefined) return { at: null, moved: false, reason: ans.reason || "no_graph" };
  const at = ans.at < ahead.length ? ahead[ans.at].i : tail;
  return { at, moved: at < tail, reason: null, added_m: ans.added_m, at_end_m: ans.at_end_m,
    // The API indexes unfinished stops before insertion. Each later
    // destination moves one position to the right in the saved route.
    positions: [...ahead.map(({ i }) => i < at ? i : i + 1), at],
    travel_later: (ans.travel_later || []).map(([i, via]) => [ahead[i].i + 1, via]),
    travel_in: ans.travel_in || null, travel_on: ans.travel_on || null };
}

// "Added “X” as waypoint 4 of 9, between “A” and “B”", or why it went to
// the end.
function slotText(r, at, point, best) {
  const what = point.name ? `“${point.name}”` : "this spot";
  if (best.reason) {
    const why = { no_graph: "the walking paths are not built for its map", unreachable: "no walk to it is known",
      too_many: "the route is too long to work it out" }[best.reason] || "the walking distances are not known";
    return `Added ${what} at the end: ${why}.`;
  }
  const i = at;
  if (i < 0 || i >= r.waypoints.length) return "";
  const name = (k) => `“${wpTitle(r, k)}”`;
  const prev = r.waypoints.slice(0, i).map((w, k) => k).filter((k) => !doneOf(r, r.waypoints[k])).at(-1);
  const next = i + 1 < r.waypoints.length ? i + 1 : null;
  const no = `waypoint ${wpNo(r, i)} of ${wpCount(r)}`;
  const Cap = what[0].toUpperCase() + what.slice(1);
  if (next === null) return `Added ${what} as ${no}, at the end: the least ${best.travel_in ? "walking and travel" : "walking"} there.`;
  const after = prev !== undefined ? name(prev) : plan.player && plan.player.live ? "where you are" : null;
  return after ? `Added ${what} as ${no}, between ${after} and ${name(next)}.`
    : `${Cap} is ${no}, before ${name(next)}.`;
}

// --- new route, or go on with a walked one ---------------------------------------------

// Where in the route the stop is that is walked to now: the guide's
// target. That is the route's next one, or a later one beside the player
// the guide takes first, as long as the stop it was taken before
// (`before`) is still the route's next. The route's order stays.
function walkedTo(r) {
  if (!r || r.next === null || r.next === undefined) return null;
  const t = typeof guide === "object" && guide.view && guide.view.target;
  if (!t || !t.before || t.route !== r.id || r.waypoints[r.next]?.id !== t.before) return r.next;
  const at = r.waypoints.findIndex((w) => w.id === t.waypoint);
  return at >= 0 && !doneOf(r, r.waypoints[at]) ? at : r.next;
}

// Whether that is another stop than the one drawn as the next.
function walkedToChanged() {
  const r = activeRoute();
  const at = walkedTo(r);
  const now = at === null ? "" : `${r.id}/${r.waypoints[at].id}`;
  const changed = now !== plan.walkedTo;
  plan.walkedTo = now;
  return changed;
}

// Walked to its end: it has waypoints and none is left.
const isWalked = (r) => !!r && r.waypoints.length > 0 && (r.next === null || r.next === undefined);

// The walked route a new waypoint would extend: the one followed, or,
// with none followed, the one walked last (the server remembers it until
// another is chosen).
function walkedRoute() {
  const r = activeRoute() || plan.data.routes.find((x) => x.id === plan.data.finished);
  return isWalked(r) ? r : null;
}

// The question open: the route, the waypoint and how it was to be added.
let asking = null;

function askBox(name, cls) {
  const choose = (choice) => () => answerAsk(choice);
  return el("div", { class: `route-ask ${cls}`, role: "group", "aria-label": "New route or continue" },
    el("p", { textContent: `“${name}” is walked to its end.` }),
    el("div", { class: "row buttons" },
      el("button", { type: "button", class: "ask-new", textContent: "New route", onclick: choose("new") }),
      el("button", { type: "button", class: "ask-continue", textContent: "Continue this route", onclick: choose("continue") }),
      el("button", { type: "button", class: "small link ask-cancel", textContent: "Cancel", onclick: choose(null) })));
}

// Asks in the Route tab and at the spot on the map (where the popup that
// asked for the waypoint was).
function askContinue(route, point, opts) {
  closeAsk();
  asking = { id: route.id, point, opts, popup: null };
  const panel = $("route-ask");
  panel.replaceChildren(askBox(route.name, "ask-panel"));
  panel.hidden = false;
  if (onShown(point)) {
    const popup = clearOfBar(L.popup({ className: "ask-popup", offset: [0, -4], minWidth: 220 }))
      .setLatLng(ll(point.x, point.y)).setContent(askBox(route.name, "pop ask-map"));
    asking.popup = popup;
    popup.openOn(map);
  }
  // The keyboard goes to the question.
  const first = asking.popup?.getElement()?.querySelector(".ask-new") || panel.querySelector(".ask-new");
  first.focus();
}

function closeAsk() {
  const a = asking;
  if (!a) return;
  asking = null;
  $("route-ask").hidden = true;
  $("route-ask").replaceChildren();
  if (a.popup) map.closePopup(a.popup);
}

function answerAsk(choice) {
  const a = asking;
  closeAsk();
  if (!a || !choice) return;
  enqueue(async () => {
    let r;
    if (choice === "new") r = await newRoute("Quick route");
    else {
      await api("POST", "/api/active", { route: a.id });
      await fetchData();
      r = activeRoute();
    }
    if (r) await putWaypoint(r, a.point, a.opts);
  });
}

map.on("popupclose", (e) => { if (asking && e.popup === asking.popup) closeAsk(); });

// "Go here" and "Add to route" for a popup (an item, a place, a spot):
// `cls` prefixes the buttons' own classes. A point that already is a
// waypoint of the route followed also gets "Waypoint 2 of your route" and
// the waypoint's own buttons, and Go here makes that waypoint the next one
// instead of adding it again.
function routeButtons(wp, cls = "spot") {
  const at = waypointAt(wp);
  const go = () => {
    map.closePopup();
    if (at) {
      progress({ action: "set_next", waypoint: at.w.id });
      toast(`${at.w.name ? `“${at.w.name}”` : "This spot"} is the next waypoint.`);
    } else addToRoute(wp, { now: true });
  };
  const add = () => { map.closePopup(); addToRoute(wp); };
  const buttons = el("div", { class: "row buttons route-buttons" },
    el("button", { class: `go-here ${cls}-go`, textContent: "Go here", onclick: go }),
    el("button", { class: `${cls}-add`, textContent: "Add to route", onclick: add }));
  if (!at) return buttons;
  return el("div", { class: "wp-here" },
    el("p", { class: "wp-here-line", textContent: `${at.w.death ? "The place you died, on" : `Waypoint ${wpNo(at.r, at.i)} of`} your route${at.i === walkedTo(at.r) ? ": the next one" : ""}` }),
    ...waypointActions(at.r, at.i, false),
    buttons);
}

// The waypoint of the route followed at the point `p` (`{ x, y, map }`):
// the one "Go here" or "Add to route" put there (the next one if there are
// several), or null.
function waypointAt(p) {
  const r = activeRoute();
  if (!r || p.x == null || p.y == null) return null;
  const pm = p.map || shownMap;
  const here = r.waypoints.map((w, i) => ({ w, i }))
    .filter(({ w }) => !isHidden(r, w) && mapOf(w) === pm && Math.abs(w.x - p.x) <= 0.5 && Math.abs(w.y - p.y) <= 0.5);
  if (!here.length) return null;
  const pick = here.find(({ i }) => i === walkedTo(r)) || here[0];
  return { r, ...pick };
}

// A waypoint's buttons in a popup: make it next (`withNext`), earlier,
// later, remove, show it in the list. Each closes the popup.
function waypointActions(r, i, withNext = true) {
  const w = r.waypoints[i];
  const id = w.id;
  const [first, last] = [shownWaypoints(r)[0], shownWaypoints(r).at(-1)];
  const act = (f) => () => { map.closePopup(); f(); };
  const move = (by) => moveWaypoint(r, id, by);
  return [
    el("div", { class: "row buttons wp-actions" },
      el("button", { class: "small wp-pop-next", textContent: "Make next", hidden: !withNext || i === walkedTo(r),
        onclick: act(() => progress({ action: "set_next", waypoint: id })) }),
      el("button", { class: "small wp-pop-up", textContent: "↑ Earlier", disabled: w === first, onclick: act(() => move(-1)) }),
      el("button", { class: "small wp-pop-down", textContent: "↓ Later", disabled: w === last, onclick: act(() => move(1)) })),
    el("div", { class: "row buttons wp-actions" },
      el("button", { class: "small danger wp-pop-del", textContent: "Remove",
        onclick: act(() => editRoute((c) => { c.waypoints = c.waypoints.filter((v) => v.id !== id); })) }),
      el("button", { class: "small link wp-pop-list", textContent: "In the list", onclick: act(() => focusWaypoint(id)) })),
  ];
}

// What lies under a waypoint (a place, a dungeon, an item: places.js and
// items.js add a finder each, `(w) => open function or null`): clicking
// the waypoint opens that thing's popup, with the waypoint's buttons in it.
const waypointFinders = [];

function progress(action) {
  return enqueue(async () => {
    const r = activeRoute();
    if (!r) return;
    const saved = await api("POST", `/api/routes/${r.id}/progress`, action);
    plan.data.routes = plan.data.routes.map((x) => (x.id === saved.id ? saved : x));
    render();
  });
}

function setActive(id) {
  return enqueue(async () => {
    await api("POST", "/api/active", { route: id });
    await fetchData();
  });
}

// --- helpers -------------------------------------------------------------------------

function el(tag, props = {}, ...children) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === "class") e.className = v;
    else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (k in e) e[k] = v;
    else e.setAttribute(k, v);
  }
  for (const c of children) e.append(c);
  return e;
}

const wpLabel = (w, i) => w.name || `Waypoint ${i + 1}`;
// The server says which passed waypoints are out of sight (`hidden`).
const isHidden = (r, w) => !!r.hidden && r.hidden.includes(w.id);
const shownWaypoints = (r) => r.waypoints.filter((w) => !isHidden(r, w));
// Numbers count the player's own waypoints: the place of the last death
// has a sign instead of one.
const wpNo = (r, i) => r.waypoints.slice(0, i + 1).filter((w) => !w.death).length;
const wpCount = (r) => r.waypoints.filter((w) => !w.death).length;
const wpTitle = (r, i) => wpLabel(r.waypoints[i], wpNo(r, i) - 1);
const DEATH_ICON = '<svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true"><path fill="currentColor" d="M12 2c3.4 5 7 8.4 7 12.6a7 7 0 1 1-14 0C5 10.4 8.6 7 12 2Zm0 8.5-2.6 4.3 2.6 3.7 2.6-3.7Z" fill-rule="evenodd"/></svg>';

// One earlier or later among the waypoints in sight.
function moveWaypoint(r, id, by) {
  const shown = shownWaypoints(r).map((w) => w.id);
  const other = shown[shown.indexOf(id) + by];
  if (other === undefined) return;
  editRoute((c) => {
    const k = c.waypoints.findIndex((v) => v.id === id);
    if (k < 0) return;
    const [x] = c.waypoints.splice(k, 1);
    const o = c.waypoints.findIndex((v) => v.id === other);
    c.waypoints.splice(o + (by > 0 ? 1 : 0), 0, x);
  }, true);
}
const mapOf = (p) => p.map || "overworld";
const onShown = (p) => mapOf(p) === shownMap;
const MAP_SHORT = { overworld: "OW", underground: "UG", dlc: "DLC" };
const doneOf = (r, w) => r.progress.find((d) => d.waypoint === w.id);

function distance(a, b) {
  return Math.hypot(a.x - b.x, a.y - b.y);
}

function fmtDistance(m) {
  return m < 1000 ? `${Math.round(m)} m` : `${(m / 1000).toFixed(m < 10000 ? 2 : 1)} km`;
}

const COMPASS = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
// Bearing in degrees from north, clockwise (map y points south).
const bearing = (from, to) => (Math.atan2(to.x - from.x, from.y - to.y) * 180) / Math.PI;
const compass = (deg) => COMPASS[Math.round((((deg % 360) + 360) % 360) / 45) % 8];

// Map point under a Leaflet event.
const pointOf = (e) => ({ x: Math.round(e.latlng.lng * 10) / 10, y: Math.round(-e.latlng.lat * 10) / 10 });

// --- map layers ----------------------------------------------------------------------

const routeLayer = L.layerGroup().addTo(map);
const markerLayer = L.layerGroup().addTo(map);
// The route: a light dashed line on a dark casing, apart from the gold trail.
const routeCasing = L.polyline([], { color: "#15130f", weight: 6, opacity: 0.55, interactive: false });
const routeLine = L.polyline([], {
  color: "#ff854c", weight: 4, opacity: 1, dashArray: "10 7", interactive: false,
});
// Without a walking path the page shows only where the waypoint lies: a
// faint dashed line as the crow flies, never styled like a path, with a
// tooltip that says so (paths.js draws it too).
const CROW = { color: "#f6f0e0", weight: 1.5, opacity: 0.5, dashArray: "3 9", className: "crow-line" };
const CROW_TITLE = "As the crow flies: the straight line to the waypoint, not a way to walk.";
const NO_PATH = "no walking path: find your own way";
// The path only leads near a stop no way onto whose floor is known
// (`no_way_in`, finding 23): its end is no place to go to.
const NO_WAY_IN = "no way in is known";
const NO_WAY_IN_TITLE = "No way onto the waypoint's floor is known from here: the path only leads to the nearest ground beside, over or under it.";
const NO_WAY_IN_DOOR = "No way in is known from here: the way goes through a door that opens only from its other side, and no way round to that side is known.";
// What hangs over its ground (scarabs, hands under a ledge), by map and place:
// the path ends on the ground below it.
const HANGS = {
  overworld: [[1925.6, 3755], [1918.7, 3796.2], [1934.1, 3804.3], [1940.4, 3845.5],
    [5953.3, 2864.9], [6276.7, 2631.1], [6383.5, 2774.5], [2090, 5241.5],
    [5210.7, 2467.5], [6237.9, 2438.5], [6493.5, 2099.1], [6377.9, 2060]],
  dlc: [[5328.3, 5374], [5227.6, 4317.1], [5804.8, 5032.6]],
};
const HANGS_SAYS = "It hangs overhead. Shoot it down.";
const hangs = (at, w) => !w.noWayIn && !w.short
  && (HANGS[mapOf(at)] || []).some(([x, y]) => Math.hypot(at.x - x, at.y - y) < 1);
const guideLine = L.polyline([], CROW).bindTooltip(CROW_TITLE, { sticky: true });

function waypointIcon(r, w, i) {
  const d = doneOf(r, w);
  const state = d ? d.state : i === walkedTo(r) ? "next" : "pending";
  const size = state === "next" ? 34 : 29;
  return L.divIcon({
    className: `wp wp-${state}${w.death ? " wp-death" : ""}`,
    html: `<span>${w.death ? DEATH_ICON : wpNo(r, i)}</span>`, // a number or a sign, never the player's text
    iconSize: [size, size],
    iconAnchor: [size / 2, size / 2],
  });
}

// What a waypoint stays on, or "" for one picked on the map (free).
function fixedWaypoint(w) {
  if (w.death) return "the place you died";
  if (w.grace) return "its Site of Grace";
  if (w.dungeon) return "its place in a dungeon";
  if (w.h !== undefined && w.h !== null) return "the place it was put on";
  return "";
}

function drawRoute() {
  routeLayer.clearLayers();
  const r = activeRoute();
  if (!r) { updateGuide(); return; }
  // The line between consecutive waypoints that are both on this map.
  const pieces = [];
  let piece = [];
  for (const w of shownWaypoints(r)) {
    if (onShown(w)) piece.push(ll(w.x, w.y));
    else { if (piece.length > 1) pieces.push(piece); piece = []; }
  }
  if (piece.length > 1) pieces.push(piece);
  routeCasing.setLatLngs(pieces);
  routeLine.setLatLngs(pieces);
  routeLayer.addLayer(routeCasing);
  routeLayer.addLayer(routeLine);
  routeLayer.addLayer(guideLine);
  r.waypoints.forEach((w, i) => {
    if (!onShown(w) || isHidden(r, w)) return;
    // A waypoint picked on the map can be dragged to another spot at any
    // time; one put on an item, a boss, a place or a grace (it has its
    // height, grace or dungeon) stays where that is (stage 40).
    const fixed = fixedWaypoint(w);
    const m = L.marker(ll(w.x, w.y), {
      icon: waypointIcon(r, w, i),
      draggable: !fixed,
      keyboard: false,
      title: fixed ? `${wpTitle(r, i)} (stays on ${fixed})` : `${wpTitle(r, i)} (drag to move it)`,
      zIndexOffset: i === walkedTo(r) ? 2000 : 1500,
    });
    m.on("dragstart", () => { plan.dragging = true; });
    m.on("dragend", () => {
      // A drop is no click on the map (no waypoint added, no popup).
      plan.dropAt = Date.now();
      plan.dragging = false;
      const p = m.getLatLng();
      const x = Math.round(p.lng * 10) / 10, y = Math.round(-p.lat * 10) / 10;
      editRoute((c) => {
        const t = c.waypoints.find((v) => v.id === w.id);
        if (t && !fixedWaypoint(t)) { t.x = x; t.y = y; }
      });
    });
    m.on("click", () => waypointPopup(w.id));
    m.on("contextmenu", () => waypointPopup(w.id));
    routeLayer.addLayer(m);
  });
  updateGuide();
  if (window.codexWalk) window.codexWalk.drawLegs();
}

const PIN_COLORS = ["gold", "red", "blue", "green", "purple", "white"];

function drawMarkers() {
  markerLayer.clearLayers();
  for (const mk of plan.data.markers) {
    if (!onShown(mk)) continue;
    const m = L.marker(ll(mk.x, mk.y), {
      // The pin's point is 11 px below the centre of its rotated square.
      icon: L.divIcon({ className: `pin pin-${mk.color}`, iconSize: [16, 16], iconAnchor: [8, 19] }),
      draggable: plan.mode === "marker",
      keyboard: false,
    });
    // Text nodes, never HTML: labels are the player's own text.
    m.bindTooltip(el("span", { textContent: mk.label || "Marker" }), {
      permanent: true, direction: "right", offset: [6, -11], className: "pin-label",
    });
    m.on("click", () => openMarkerEditor(mk, m));
    m.on("dragstart", () => { plan.dragging = true; });
    m.on("dragend", () => {
      plan.dragging = false;
      const p = m.getLatLng();
      saveMarker({ ...mk, x: Math.round(p.lng * 10) / 10, y: Math.round(-p.lat * 10) / 10 });
    });
    markerLayer.addLayer(m);
  }
  updateLabelZoom();
}

// Marker labels only from a zoom where they do not cover the whole map.
function updateLabelZoom() {
  map.getContainer().classList.toggle("labels-off", map.getZoom() < -2);
}
map.on("zoomend", updateLabelZoom);

function saveMarker(mk) {
  return enqueue(async () => {
    await api("PUT", `/api/markers/${mk.id}`, {
      label: mk.label, x: mk.x, y: mk.y, map: mapOf(mk), color: mk.color, note: mk.note || "",
    });
    await fetchData();
  });
}

function deleteMarker(id) {
  return enqueue(async () => {
    await api("DELETE", `/api/markers/${id}`);
    map.closePopup();
    await fetchData();
  });
}

function openMarkerEditor(mk, layer) {
  const label = el("input", { value: mk.label, maxLength: 80, "aria-label": "Label", class: "pop-label" });
  const color = el("select", { "aria-label": "Colour", class: "pop-color" },
    ...PIN_COLORS.map((c) => el("option", { value: c, textContent: c, selected: c === mk.color })));
  const note = el("textarea", { value: mk.note || "", maxLength: 1000, rows: 3, placeholder: "Note", class: "pop-note" });
  const save = () => {
    saveMarker({ ...mk, label: label.value, color: color.value, note: note.value });
    map.closePopup();
  };
  label.addEventListener("keydown", (e) => { if (e.key === "Enter") save(); });
  const form = el("div", { class: "pop" },
    label, color, note,
    el("div", { class: "row buttons" },
      el("button", { textContent: "Save", class: "pop-save", onclick: save }),
      el("button", { textContent: "Delete", class: "danger pop-delete", onclick: () => deleteMarker(mk.id) })));
  clearOfBar(L.popup({ offset: [0, -4], minWidth: 200 })).setLatLng(layer ? layer.getLatLng() : ll(mk.x, mk.y))
    .setContent(form).openOn(map);
  setTimeout(() => { label.focus(); label.select(); }, 0);
}

// --- adding by clicking the map --------------------------------------------------------

// Switches adding waypoints or markers on (`on` true), off (false) or over
// (undefined).
function setMode(mode, on) {
  const want = on === undefined ? plan.mode !== mode : on;
  if (!want && plan.mode !== mode) return;
  plan.mode = want ? mode : null;
  for (const [id, m] of [["mode-wp", "wp"], ["mode-marker", "marker"], ["quick-route", "wp"], ["mode-select", "select"]]) {
    if ($(id)) $(id).setAttribute("aria-pressed", String(plan.mode === m));
  }
  if ($("quick-route")) $("quick-route-text").textContent = plan.mode === "wp" ? "Done" : "Route";
  $("mode-wp").textContent = plan.mode === "wp" ? "Done adding waypoints" : "Add waypoint";
  $("mode-select").textContent = plan.mode === "select" ? "Done selecting" : "Select many";
  map.getContainer().classList.toggle("adding", plan.mode !== null);
  // Select mode (stage 53, select.js): a box drawn on the map, not a pan.
  map.getContainer().classList.toggle("selecting", plan.mode === "select");
  if (plan.mode === "select") map.dragging.disable(); else map.dragging.enable();
  const hint = $("modehint");
  hint.hidden = plan.mode === null;
  $("modehint-view").hidden = plan.mode !== "select";
  const on2 = `on the ${MAP_TITLE[shownMap]} map`;
  $("modehint-text").textContent = plan.mode === "wp"
    ? `Click the map to add a waypoint (${on2}) · drag to move · click a waypoint to change it`
    : plan.mode === "select"
      ? "Draw a box on the map around what to add (what the layers show), or take everything in view"
      : `Click the map to add a marker (${on2}) · drag to move`;
  drawRoute();
  drawMarkers();
}
$("modehint-done").addEventListener("click", () => { if (plan.mode) setMode(plan.mode, false); });

// A waypoint's popup: make it next, move it, remove it. A waypoint on a
// place, a dungeon or an item opens that thing's popup instead, with the
// same buttons in it (routeButtons).
function waypointPopup(id) {
  const r = activeRoute();
  const i = r ? r.waypoints.findIndex((v) => v.id === id) : -1;
  if (i < 0) return;
  const w = r.waypoints[i];
  for (const find of waypointFinders) {
    let open = null;
    try { open = find(w); } catch { /* a layer still loading */ }
    if (open) { open(); return; }
  }
  const body = el("div", { class: "pop wp-pop" },
    el("div", { class: "item-title", textContent: w.death ? wpTitle(r, i) : `${wpNo(r, i)}. ${wpTitle(r, i)}` }),
    el("p", { class: "muted small", textContent: w.death
      ? `${r.name} · where you died; it goes once you are there`
      : `${r.name} · waypoint ${wpNo(r, i)} of ${wpCount(r)}` }),
    ...waypointActions(r, i));
  clearOfBar(L.popup({ offset: [0, -8], className: "wp-popup" })).setLatLng(ll(w.x, w.y)).setContent(body).openOn(map);
}

// Right-click (long-press on a phone) on the map: this spot as a waypoint
// or a marker.
map.on("contextmenu", (e) => {
  const p = pointOf(e);
  const body = el("div", { class: "pop spot-pop" },
    el("div", { class: "item-title", textContent: "This spot" }),
    el("p", { class: "muted small", textContent: `${MAP_TITLE[shownMap]} map` }),
    routeButtons({ name: "", x: p.x, y: p.y, map: shownMap }, "spot"),
    el("button", { class: "small link spot-marker", textContent: "Add a marker here",
      onclick: () => { map.closePopup(); addMarkerAt(p); } }));
  clearOfBar(L.popup({ className: "spot-popup" })).setLatLng(e.latlng).setContent(body).openOn(map);
});

function addMarkerAt(p) {
  enqueue(async () => {
    const mk = await api("POST", "/api/markers", {
      label: `Marker ${plan.data.markers.length + 1}`, x: p.x, y: p.y, map: shownMap, color: "gold",
    });
    await fetchData();
    openMarkerEditor(mk, null);
  });
}

map.on("click", (e) => {
  // The click that ends a waypoint's drag adds nothing.
  if (plan.dragging || Date.now() - (plan.dropAt || 0) < 400) return;
  if (plan.mode === "wp") {
    const p = pointOf(e);
    addToRoute({ name: "", x: p.x, y: p.y, map: shownMap }, { quiet: true });
  } else if (plan.mode === "marker") {
    const p = pointOf(e);
    enqueue(async () => {
      const mk = await api("POST", "/api/markers", {
        label: `Marker ${plan.data.markers.length + 1}`, x: p.x, y: p.y, map: shownMap, color: "gold",
      });
      await fetchData();
      openMarkerEditor(mk, null);
    });
  }
});

document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return;
  if (asking) { closeAsk(); e.preventDefault(); }
  else if (plan.mode) { setMode(plan.mode, false); e.preventDefault(); }
});

// --- panel -----------------------------------------------------------------------------

const TABS = ["route", "markers", "items", "places", "quests", "guide", "position", "devices"];
function showTab(name) {
  window.codexPanel?.open();
  for (const t of TABS) {
    $(`tab-${t}`).setAttribute("aria-selected", String(t === name));
    $(`pane-${t}`).hidden = t !== name;
  }
  if (plan.mode === "marker" && name !== "markers") setMode("marker", false);
}
for (const t of TABS) $(`tab-${t}`).addEventListener("click", () => showTab(t));

// While the player types in a field of the panel, a reload (another device,
// a waypoint ticked off) must not replace that field: the panel is redrawn
// once the field loses focus. The map redraws straight away.
function typingInPanel() {
  const a = document.activeElement;
  return !!a && $("panel").contains(a) && (a.tagName === "TEXTAREA"
    || (a.tagName === "INPUT" && ["text", "number", "search", ""].includes(a.getAttribute("type") || "")));
}
$("panel").addEventListener("focusout", () => setTimeout(() => {
  if (plan.panelStale && !typingInPanel()) render();
}, 0));

function render() {
  // Before anything is put off: a changed route ends what was said of it.
  window.codexSelect?.watchRoute();
  if (plan.dragging) return; // redrawn on drag end
  // The question goes when its route is no longer the walked one (walked
  // again or deleted on another device, another chosen).
  if (asking && walkedRoute()?.id !== asking.id) closeAsk();
  plan.panelStale = typingInPanel();
  if (!plan.panelStale) renderPanel();
  syncNeeds();
  drawRoute();
  drawMarkers();
  const probs = $("problems");
  probs.hidden = !plan.data.problems.length;
  probs.replaceChildren(el("strong", { textContent: "Data files with problems:" }),
    ...plan.data.problems.map((p) => el("div", { textContent: p })));
  setNotice("data", plan.data.folder_error ? [
    "Your routes and markers cannot be saved",
    `The mod's data folder (wayfarers_codex, next to wayfarers_codex.dll) cannot be written: ${plan.data.folder_error}`,
    "The game keeps running and the live position works, but changes are lost when the game closes, " +
      "and the map cannot be built there. Put the mod's folder into a folder you own, " +
      "not under Program Files or a protected folder, and start the game again.",
  ] : null);
}

function renderPanel() {
  const d = plan.data;
  const r = activeRoute();
  const sel = $("route-select");
  const routes = [...d.routes].sort((a, b) => a.name.localeCompare(b.name));
  sel.replaceChildren(
    el("option", { value: "", textContent: routes.length ? "Select a route" : "No routes yet" }),
    ...routes.map((x) => el("option", { value: x.id,
      textContent: isWalked(x) && x.hidden?.length ? `${x.name} · walked` : x.name })));
  sel.value = r ? r.id : "";
  $("route-options").hidden = !r;
  $("route-kind").textContent = r ? "Active route" : "Routes";
  $("route-progress").hidden = $("route-meter").hidden = !r || !r.waypoints.length;
  $("route-reset").hidden = !r || !r.progress.length;
  const last = !r && walkedRoute();
  $("route-walked").hidden = !last;
  if (last) $("route-walked-name").textContent = `You walked “${last.name}” to its end.`;
  $("route-export").hidden = !r;
  $("route-delete").hidden = !r;
  $("route-body").hidden = !r;
  $("route-none").hidden = !!r;
  $("route-keep").hidden = !isQuick(r);
  if (!isQuick(r)) $("route-keep-form").hidden = true;
  if (r) {
    $("route-export").href = `/api/routes/${r.id}/export`;
    $("route-name").value = r.name;
    $("route-radius").value = r.radius_m;
    const own = new Set(r.waypoints.filter((w) => !w.death).map((w) => w.id));
    const done = (state) => r.progress.filter((x) => x.state === state && own.has(x.waypoint)).length;
    const [reached, skipped, total] = [done("reached"), done("skipped"), own.size];
    const shown = shownWaypoints(r);
    $("wp-count").textContent = total;
    $("fit-route").disabled = !shown.length;
    $("route-meter").max = total || 1;
    $("route-meter").value = reached;
    $("route-progress").textContent = total
      ? `${reached} of ${total} reached${skipped ? ` · ${skipped} skipped` : ""}`
      : "";
    $("route-reset").hidden = !r.progress.length;
    $("route-reset").textContent = isWalked(r) ? "Walk again" : "Reset";
    $("wp-empty").hidden = shown.length > 0;
    $("wp-empty").textContent = r.waypoints.length
      ? "Walked to its end: “Walk again” brings its waypoints back."
      : "Add your first waypoint to start planning.";
    const held = rowBox.contains(document.activeElement) ? document.activeElement : null;
    $("waypoints").replaceChildren(...r.waypoints.map((w, i) => waypointRow(r, w, i))
      .filter((_, i) => !isHidden(r, r.waypoints[i])));
    // The travel hint moves over to the new row, an open offer with it.
    const at = walkedTo(r);
    drawRowHint(r, at, at === null ? null : travelHint(r, r.waypoints[at]));
    if (held?.isConnected) held.focus({ preventScroll: true });
    updateRanges(r, plan.player);
  }
  if (window.codexSelect) window.codexSelect.renderBest();
  $("markers-empty").hidden = d.markers.length > 0;
  $("markers").replaceChildren(...d.markers.map(markerRow));
}

function waypointRow(r, w, i) {
  const d = doneOf(r, w);
  const state = d ? d.state : i === walkedTo(r) ? "next" : "pending";
  const shown = shownWaypoints(r);
  const move = (by) => moveWaypoint(r, w.id, by);
  // What the row's labels call it.
  const which = w.death ? "where you died" : `waypoint ${wpNo(r, i)}`;
  const name = el("input", {
    value: w.name, placeholder: w.death ? "Where you died" : `Waypoint ${wpNo(r, i)}`, maxLength: 80, class: "wp-name",
    "aria-label": `Name of ${which}`,
  });
  name.addEventListener("change", () => editRoute((c) => {
    const t = c.waypoints.find((v) => v.id === w.id);
    if (t) t.name = name.value;
  }));
  name.addEventListener("keydown", (e) => { if (e.key === "Enter") name.blur(); });
  const stateTitle = { reached: "Reached – click to undo", skipped: "Skipped – click to tick off",
    next: "Next – click to tick off", pending: "Pending – click to tick off" }[state];
  const mark = el("button", {
    class: `wp-state wp-${state}`, "aria-label": `${stateTitle} (${which})`,
    onclick: () => progress({ action: "toggle", waypoint: w.id }),
  });
  if (w.death) mark.innerHTML = DEATH_ICON;
  else mark.textContent = String(wpNo(r, i));
  const travel = d ? null : travelRow(r, i);
  // Waits on a quest (stage 72): marked, with what to do about it.
  const need = d || w.death ? null : questNeed(w);
  const quest = need || (need === undefined && !d && w.needs) ? questRow(r, w, need, which) : null;
  // Else what blocks its item (gates.js): the first gate still closed.
  const gate = d || quest ? null : stopGate(w);
  return el("li", { class: `wp-row wp-row-${state}${w.death ? " wp-row-death" : ""}${quest ? " wp-row-quest" : ""}`, "data-id": w.id },
    el("span", { class: "wp-grip", "aria-hidden": "true" }),
    mark,
    el("div", { class: "wp-info" }, name, el("div", { class: "wp-sub" },
      el("span", { class: "wp-distance" }),
      ...mapTag(r.waypoints, w),
      ...(state === "pending" ? [] : [el("span", { class: "wp-tag", textContent: state })]),
      ...(window.codexCoop?.reachedBy(r, w) || []).map((p) => {
        const tag = el("span", { class: "wp-tag wp-tag-partner", title: `${p.name} has reached it`, textContent: `✓ ${p.name}` });
        tag.style.color = p.colour;
        return tag;
      }),
      ...(quest ? [el("span", { class: "wp-tag wp-tag-quest", textContent: need && need.lost ? "out of reach" : "needs quest" })] : []),
      ...(gate ? [el("span", { class: `wp-tag wp-tag-gate${gate.lock ? " wp-tag-lock" : ""}`, title: gate.text, textContent: gate.tag })] : []))),
    el("button", { class: "wp-focus", "aria-label": `Show ${which} on the map`,
      onclick: () => { window.codexPanel.map(); flyTo(w); } }),
    el("button", { class: "wp-more", "aria-expanded": "false", "aria-label": `Edit ${which}`,
      onclick: e => {
        const button = e.currentTarget;
        button.setAttribute("aria-expanded", String(button.nextElementSibling.hidden));
        button.nextElementSibling.hidden = !button.nextElementSibling.hidden;
      }}),
    el("span", { class: "wp-tools", hidden: true },
      el("button", { class: "small wp-make-next", textContent: "Make next",
        "aria-label": `Make ${which} the next`, hidden: state === "next",
        onclick: () => progress({ action: "set_next", waypoint: w.id }) }),
      el("button", { class: "small wp-up", textContent: "↑ Up", disabled: w === shown[0],
        "aria-label": `Move ${which} up`, onclick: () => move(-1) }),
      el("button", { class: "small wp-down", textContent: "↓ Down", disabled: w === shown.at(-1),
        "aria-label": `Move ${which} down`, onclick: () => move(1) }),
      el("button", { class: "small danger wp-del", textContent: "Remove",
        "aria-label": `Delete ${which}`,
        onclick: () => editRoute((c) => { c.waypoints = c.waypoints.filter((v) => v.id !== w.id); }) })),
    ...(travel ? [travel] : []),
    ...(quest ? [quest] : gate && gate.line ? [gateRow(w, gate, which)] : []));
}

// The leg to a waypoint "Best order" reaches by travel (stage 60): "Travel
// to <grace>, then 120 m on foot" under its row; a click offers the
// grace travel from the page (stage 55, travel.js) when the grace is lit.
function travelRow(r, i) {
  const W = window.codexWalk;
  const leg = W && W.travelLeg(r, i);
  if (!leg) return null;
  const box = el("div", { class: "wp-travel" });
  const T = window.codexTravel;
  if (!leg.place || !T) {
    box.append(W.travelText(leg));
    return box;
  }
  const text = el("button", { type: "button", class: "link wp-travel-leg", textContent: W.travelText(leg),
    title: "Travel to this Site of Grace from the page" });
  travelOffer(text, box, () => leg);
  box.append(text);
  return box;
}

// Makes `button` open and close the travel offer (travel.js) for the grace
// `grace()` gives ({ place, lit, name }) at the end of `into`. The offer
// also goes when another one opens or the travel starts. Gives back what
// closes it.
function travelOffer(button, into, grace) {
  let offer = null;
  const open = (is) => button.setAttribute("aria-expanded", String(is));
  const ended = (focused) => {
    // The focus in what goes moves to what opened it.
    if (focused) button.focus({ preventScroll: true });
    offer = null;
    open(false);
  };
  open(false);
  button.addEventListener("click", () => {
    const T = window.codexTravel; // (loaded after this file)
    if (offer) return T.close(offer);
    const g = grace();
    if (!g) return;
    offer = T.row(g.place, g.lit, g.name || "this Site of Grace", ended);
    if (!offer) {
      toast(!g.lit ? "Travel is possible once the Site of Grace is lit in the game."
        : "Travel from the page is switched off or not available (Places tab).");
      return;
    }
    open(true);
    into.append(offer);
  });
  return () => { if (offer) window.codexTravel.close(offer); };
}

// --- the travel hint as a button (finding 44) ----------------------------------------

// The travel the guide suggests to the stop walked to: { key (stop and
// grace), text, lead (the route's own travel), place, lit, name, can (a
// click can offer it) }, or null.
function travelHint(r, next) {
  const ft = typeof barTravel === "function" ? barTravel(r, next) : null;
  if (!ft) return null;
  const W = window.codexWalk, T = window.codexTravel;
  const g = W ? W.graceOf(ft.grace) : { place: null, name: null, lit: false };
  const lead = !!travelLead(r, next);
  return {
    key: `${r.id}/${next.id}/${ft.grace}`, lead, place: g.place, lit: g.lit, name: g.name || ft.name,
    text: lead ? `Travel to ${ft.name || "a Site of Grace"}` : fastTravelText(r, next),
    can: !!(g.place && g.lit && T && T.ready()),
  };
}

// A hint's button, one node for good: the bar is drawn with every position
// and the list with every change, and an open offer and the focus stay.
// `set` gives it the hint now; another stop or grace closes the offer.
function hintButton(cls, into) {
  let now = null;
  const button = el("button", { type: "button", class: cls, title: "Travel to this Site of Grace from the page" });
  const close = travelOffer(button, into, () => now);
  return { button, set(h) {
    if (now && (!h || h.key !== now.key)) close();
    now = h;
    if (h && button.textContent !== h.text) button.textContent = h.text;
  } };
}
const barHint = hintButton("hud-travel", $("hud-offer"));
const rowBox = el("div", { class: "wp-travel wp-hint" });
const rowHint = hintButton("link wp-travel-hint", rowBox);
rowBox.append(rowHint.button);

// The hint in the bar: a button where it can be clicked, else the text
// (none for the route's own travel, which the bar's text says).
function drawBarHint(h) {
  const box = $("hud-ft");
  const can = !!h && h.can;
  barHint.set(can ? h : null);
  if (can) {
    if (barHint.button.parentNode !== box) box.replaceChildren(barHint.button);
  } else box.textContent = h && !h.lead ? h.text : "";
  box.hidden = !box.textContent;
}

// The same button in the next stop's row, unless "Best order" gave that
// row a travel of its own. The list is not drawn anew for it.
function drawRowHint(r, at, h) {
  const own = h && window.codexWalk && window.codexWalk.travelLeg(r, at);
  const id = h && h.can && !own ? String(r.waypoints[at].id) : null;
  const row = id && [...$("waypoints").children].find((e) => e.dataset.id === id);
  rowHint.set(row ? h : null);
  if (!row) { rowBox.remove(); return; }
  if (rowBox.parentNode === row) return;
  const held = rowBox.contains(document.activeElement) ? document.activeElement : null;
  row.querySelector(".wp-tools").after(rowBox);
  held?.focus({ preventScroll: true });
}

// Drag a waypoint's grip to move it in the route (stage 40): pointer
// events, so a mouse, a pen and a finger all work; the grip alone starts
// it, so the list still scrolls under a finger elsewhere. A line shows
// where it lands; on drop the route is saved in the new order, as Up and
// Down do (which stay in the row's menu for the keyboard).
(() => {
  const list = $("waypoints");
  let drag = null; // { id, row, pointer, startY, k, to, moved, line, scroller, raf }
  const others = () => [...list.children].filter((e) => e.classList.contains("wp-row") && e !== drag.row);
  function place(y) {
    const rows = others();
    let to = rows.length;
    for (let j = 0; j < rows.length; j++) {
      const b = rows[j].getBoundingClientRect();
      if (y < b.top + b.height / 2) { to = j; break; }
    }
    drag.to = to;
    const lb = list.getBoundingClientRect();
    const at = to < rows.length ? rows[to].getBoundingClientRect().top : rows.length ? rows[rows.length - 1].getBoundingClientRect().bottom : lb.top;
    drag.line.style.top = `${Math.round(at - lb.top - 1)}px`;
    drag.line.hidden = to === drag.k;
    drag.row.style.transform = `translateY(${Math.round(y - drag.startY)}px)`;
  }
  // Near the panel's top or bottom edge the list scrolls along.
  function edgeScroll() {
    if (!drag) return;
    const s = drag.scroller.getBoundingClientRect();
    const by = drag.y < s.top + 48 ? -8 : drag.y > s.bottom - 48 ? 8 : 0;
    if (by && drag.moved) {
      const before = drag.scroller.scrollTop;
      drag.scroller.scrollTop += by;
      drag.startY -= drag.scroller.scrollTop - before;
      place(drag.y);
    }
    drag.raf = requestAnimationFrame(edgeScroll);
  }
  function end(save) {
    if (!drag) return;
    const d = drag;
    drag = null;
    cancelAnimationFrame(d.raf);
    d.line.remove();
    d.row.classList.remove("dragging");
    d.row.style.transform = "";
    list.classList.remove("reordering");
    plan.dragging = false;
    if (save && d.moved && d.to !== d.k) {
      // Rows are only the waypoints in sight: the one it lands before
      // says where.
      const before = [...list.children].filter((e) => e.classList.contains("wp-row") && e !== d.row)[d.to]?.dataset.id;
      editRoute((c) => {
        const k = c.waypoints.findIndex((v) => String(v.id) === d.id);
        if (k < 0) return;
        const [x] = c.waypoints.splice(k, 1);
        const at = c.waypoints.findIndex((v) => String(v.id) === before);
        c.waypoints.splice(at < 0 ? c.waypoints.length : at, 0, x);
      }, true);
    } else render();
  }
  list.addEventListener("pointerdown", (e) => {
    const grip = e.target.closest(".wp-grip");
    if (!grip || drag || (e.pointerType === "mouse" && e.button !== 0)) return;
    const row = grip.closest(".wp-row");
    const id = row.dataset.id;
    const k = [...list.children].filter((x) => x.classList.contains("wp-row")).indexOf(row);
    e.preventDefault();
    grip.setPointerCapture(e.pointerId);
    const line = el("li", { class: "wp-drop-line", "aria-hidden": "true", hidden: true });
    list.append(line);
    drag = { id, row, pointer: e.pointerId, startY: e.clientY, y: e.clientY, k, to: k, moved: false, line,
      scroller: $("panel-content") };
    plan.dragging = true;
    drag.raf = requestAnimationFrame(edgeScroll);
  });
  list.addEventListener("pointermove", (e) => {
    if (!drag || e.pointerId !== drag.pointer) return;
    drag.y = e.clientY;
    if (!drag.moved && Math.abs(e.clientY - drag.startY) < 4) return;
    if (!drag.moved) { drag.moved = true; drag.row.classList.add("dragging"); list.classList.add("reordering"); }
    place(e.clientY);
  });
  list.addEventListener("pointerup", (e) => { if (drag && e.pointerId === drag.pointer) end(true); });
  list.addEventListener("pointercancel", (e) => { if (drag && e.pointerId === drag.pointer) end(false); });
  list.addEventListener("lostpointercapture", (e) => { if (drag && e.pointerId === drag.pointer) end(true); });
  document.addEventListener("keydown", (e) => { if (e.key === "Escape" && drag) { e.preventDefault(); end(false); } });
})();

// Straight-line range is meaningful only with a live fix on the same map.
function updateRanges(r, player) {
  if (!r || $("pane-route").hidden || document.body.classList.contains("panel-closed")) return;
  const byId = new Map(r.waypoints.map((w) => [String(w.id), w]));
  for (const row of $("waypoints").children) {
    const w = byId.get(row.dataset.id);
    if (!w) continue;
    const node = row.querySelector(".wp-distance");
    const label = player?.live && !player.inside && mapOf(w) === player.name
      ? fmtDistance(distance(player,w)) + " " + compass(bearing(player,w))
      : MAP_TITLE[mapOf(w)] || mapOf(w);
    if (node.textContent !== label) node.textContent = label;
    // The next waypoint's leg through a closed way (stage 57): what opens
    // it, under the row.
    let gate = row.querySelector(".wp-gate");
    const g = r.waypoints[walkedTo(r)] === w && player && window.codexWalk
      ? window.codexWalk.guide(w, player) : null;
    if (g && g.found && (g.blocked || g.shorterClosed)) {
      if (!gate) {
        gate = el("div", { class: "wp-gate" });
        row.append(gate);
      }
      window.codexWalk.gateLine(gate, g);
    } else if (gate) gate.remove();
  }
}

$("fit-route").addEventListener("click", () => {
  const r = activeRoute();
  if (!r?.waypoints.length) return;
  window.codexPanel.map();
  followBox.checked = false;
  const all = shownWaypoints(r);
  if (!all.length) return;
  if (!all.some(onShown)) pickMap(mapOf(r.waypoints[walkedTo(r)] || all[0]));
  const points = all.filter(onShown);
  map.invalidateSize({pan:false});
  map.fitBounds(points.map(w => ll(w.x,w.y)), {paddingTopLeft:[48,80], paddingBottomRight:[68,108],maxZoom:1});
  if (points.length < all.length) toast("Showing waypoints on this map only.");
});

// A small tag naming the map of a waypoint or marker, when a list mixes
// maps or it is not on the overworld.
function mapTag(all, p) {
  const mixed = all.some((q) => mapOf(q) !== mapOf(all[0]));
  if (!mixed && mapOf(p) === "overworld") return [];
  return [el("span", { class: "wp-map", textContent: MAP_SHORT[mapOf(p)] || mapOf(p),
    title: `On the ${MAP_TITLE[mapOf(p)] || mapOf(p)} map` })];
}

function markerRow(mk) {
  return el("li", { class: "marker-row", "data-id": mk.id },
    el("span", { class: `pin pin-${mk.color}`, "aria-hidden": "true" }),
    el("button", { class: "link", textContent: mk.label || "Marker",
      onclick: () => { flyTo(mk); openMarkerEditor(mk, null); } }),
    ...mapTag(plan.data.markers, mk),
    el("button", { class: "small danger", textContent: "✕", "aria-label": `Delete marker ${mk.label}`,
      onclick: () => deleteMarker(mk.id) }));
}

function flyTo(p) {
  followBox.checked = false;
  if (!onShown(p)) pickMap(mapOf(p));
  map.setView(ll(p.x, p.y), Math.max(map.getZoom(), -1));
}

function focusWaypoint(id) {
  showTab("route");
  const row = document.querySelector(`.wp-row[data-id="${id}"]`);
  if (row) {
    row.scrollIntoView({ block: "nearest" });
    row.classList.add("flash");
    setTimeout(() => row.classList.remove("flash"), 900);
  }
}

// Route list and its buttons.
$("route-select").addEventListener("change", (e) => setActive(e.target.value || null));
// New: a route named "Route N", ready for waypoints (click the map).
$("route-new").addEventListener("click", () => enqueue(async () => {
  const names = new Set(plan.data.routes.map((r) => r.name));
  let n = plan.data.routes.length + 1;
  while (names.has(`Route ${n}`)) n++;
  await newRoute(`Route ${n}`);
  showTab("route");
  setMode("wp", true);
  $("route-settings").open = true;
  $("route-name").focus();
  $("route-name").select();
}));
// "Keep as…": a quick route gets a name of its own.
$("route-keep-open").addEventListener("click", () => {
  $("route-keep-form").hidden = false;
  $("route-keep-name").value = "";
  $("route-keep-name").focus();
});
const keepRoute = () => {
  const name = $("route-keep-name").value.trim();
  if (!name) { $("route-keep-name").focus(); return; }
  $("route-keep-form").hidden = true;
  editRoute((c) => { c.name = name; }).then(() => toast(`Kept as “${name}”.`));
};
$("route-keep-save").addEventListener("click", keepRoute);
$("route-keep-name").addEventListener("keydown", (e) => { if (e.key === "Enter") keepRoute(); });
$("route-name").addEventListener("change", (e) => editRoute((c) => { c.name = e.target.value; }));
$("route-name").addEventListener("keydown", (e) => { if (e.key === "Enter") e.target.blur(); });
$("route-radius").addEventListener("change", (e) => {
  const v = Number(e.target.value);
  if (Number.isFinite(v)) editRoute((c) => { c.radius_m = v; });
});
$("route-reset").addEventListener("click", () => progress({ action: "reset" }));
// "Walk again" for a walked route that is no longer followed.
$("route-walked-again").addEventListener("click", () => enqueue(async () => {
  const r = walkedRoute();
  if (!r) return;
  await api("POST", `/api/routes/${r.id}/progress`, { action: "reset" });
  await fetchData();
}));
$("hud-close").addEventListener("click", () => { plan.barGone = plan.barFor; updateGuide(); });
$("mode-wp").addEventListener("click", () => setMode("wp"));
$("mode-marker").addEventListener("click", () => setMode("marker"));

// Delete asks twice: the first press arms the button for a few seconds.
$("route-delete").addEventListener("click", (e) => {
  const b = e.currentTarget;
  const label = b.querySelector("span");
  if (!b.classList.contains("armed")) {
    b.classList.add("armed");
    label.textContent = "Really delete?";
    clearTimeout(b.timer);
    b.timer = setTimeout(() => { b.classList.remove("armed"); label.textContent = "Delete"; }, 4000);
    return;
  }
  b.classList.remove("armed");
  label.textContent = "Delete";
  const r = activeRoute();
  if (r) enqueue(async () => { await api("DELETE", `/api/routes/${r.id}`); await fetchData(); });
});

// Import: the server checks the file; the imported route becomes active.
$("route-import").addEventListener("click", () => $("route-file").click());
$("route-file").addEventListener("change", (e) => {
  const file = e.target.files && e.target.files[0];
  e.target.value = "";
  if (!file) return;
  enqueue(async () => {
    let parsed;
    try {
      parsed = JSON.parse(await file.text());
    } catch {
      throw new Error(`${file.name} is not a route file (not JSON)`);
    }
    const r = await api("POST", "/api/routes", parsed);
    await api("POST", "/api/active", { route: r.id });
    await fetchData();
    toast(`Imported “${r.name}” with ${r.waypoints.length} waypoints.`);
  });
});

// --- live progress -------------------------------------------------------------------

// Places the game's own map shows nobody in, though they are no dungeons.
const APART_NAME = {
  m10_01: "the Chapel of Anticipation",
  m12_08: "the Hallowhorn Grounds",
  m12_09: "the Hallowhorn Grounds",
  m19_00: "the last fight",
};

// A small dungeon's name by its id (`m30_02`): the item list's, else its
// mark's on the map.
function dungeonName(id) {
  if (APART_NAME[id]) return APART_NAME[id];
  const I = window.codexItems;
  const dg = I && I.items && I.items.dungeonById ? I.items.dungeonById.get(id) : null;
  if (dg && dg.d.name && dg.d.name !== id) return dg.d.name;
  const P = window.codexPlaces;
  const mark = P && P.dungeonPlace ? P.dungeonPlace(id) : null;
  return mark && mark.name ? mark.name : "a dungeon";
}

// The walked route the bar speaks of, if it has one to speak of: the one
// followed, or the one walked while this page looked. `goes`: walked
// routes go from sight, so its bar does after a moment too.
function doneRoute() {
  const active = activeRoute();
  if (active) {
    plan.justWalked = null;
    return isWalked(active) ? { route: active, goes: !!active.hidden?.length } : null;
  }
  const r = walkedRoute();
  return r && r.id === plan.justWalked ? { route: r, goes: true } : null;
}

// The bar for a walked route: shown until dismissed, or for a moment when
// walked routes go from sight; a new next waypoint brings the bar anew.
function doneBar() {
  const done = doneRoute();
  const id = done ? done.route.id : null;
  if (id !== plan.barFor) {
    clearTimeout(plan.barTimer);
    plan.barTimer = null;
    plan.barFor = id;
    plan.barGone = null;
  }
  if (done && done.goes && !plan.barTimer) {
    plan.barTimer = setTimeout(() => { plan.barGone = id; updateGuide(); }, DONE_BAR_MS);
  }
  return done && plan.barGone !== id ? done.route : null;
}

function updateGuide() {
  const r = activeRoute();
  const hud = $("hud");
  const done = doneBar();
  $("hud-close").hidden = !done;
  const at = walkedTo(r);
  const next = at !== null ? r.waypoints[at] : null;
  const p = plan.player;
  updateRanges(r, p);
  $("hud-range").hidden = true;
  $("hud-gate").hidden = true;
  $("hud-walls").hidden = !next;
  if (!next) $("wall-answer").hidden = true;
  $("hud-kicker").textContent = !next ? "Journey"
    : next.death ? "Back to where you died" : `Next waypoint · ${wpNo(r, at)}/${wpCount(r)}`;
  // The route's own travel still waits: the bar's text leads with it.
  const lead = typeof travelLead === "function" ? travelLead(r, next) : "";
  // "Fast travel to <grace> (120 m from it)" from the guide (guide.js).
  const hint = travelHint(r, next);
  drawBarHint(hint);
  drawRowHint(r, at, hint);
  if (!next && !done) {
    hud.hidden = true;
    guideLine.setLatLngs([]);
    if (window.codexWalk) window.codexWalk.draw();
    return;
  }
  hud.hidden = false;
  if (!next) {
    $("hud-text").textContent = `${done.name}: route complete`;
    $("hud").title = "";
    $("hud-arrow").classList.remove("away");
    $("hud-arrow").classList.add("done");
    $("hud-arrow").style.transform = "";
    guideLine.setLatLngs([]);
    if (window.codexWalk) window.codexWalk.draw();
    return;
  }
  const label = next.death ? wpTitle(r, at) : `${wpNo(r, at)}/${wpCount(r)} ${wpTitle(r, at)}`;
  // The bar's heading gives "Next waypoint · 2/4" (stage 40): its text
  // starts with the waypoint's name.
  const name = wpTitle(r, at);
  const arrow = $("hud-arrow");
  arrow.classList.remove("done", "away");
  // On another map than the player's (or than the shown one, with no
  // player): its map's name, no distance across maps.
  const elsewhere = p ? mapOf(next) !== p.name : !onShown(next);
  // The walking path (paths.js): its length left, or why there is none.
  const w = p && window.codexWalk ? window.codexWalk.guide(next, p) : null;
  // A closed way on it (stage 57): what opens it, on a line of its own.
  if (window.codexWalk && !lead) window.codexWalk.gateLine($("hud-gate"), w);
  // Before the warp the walk from here does not count: no notes of it
  // (drops, closed ways, its length), only the travel and the walk after.
  if (lead) {
    $("hud-text").textContent = `${name} · ${lead}` + (p && !p.live ? " (from last known position)" : "");
    $("hud").title = "";
    if (!p || elsewhere) {
      arrow.classList.add(elsewhere ? "away" : "done");
      arrow.style.transform = "";
    } else {
      const deg = bearing(p, next);
      $("hud-range").hidden = false;
      $("hud-range").textContent = `${fmtDistance(distance(p, next))} ${compass(deg)}`;
      arrow.style.transform = `rotate(${deg.toFixed(0)}deg)`;
    }
    guideLine.setLatLngs(p && p.name === shownMap && !(w && w.found) ? [ll(p.x, p.y), ll(next.x, next.y)] : []);
    if (window.codexWalk) window.codexWalk.draw();
    return;
  }
  // Where the enemy is that drops it: no way, only that and the direction.
  const look = typeof lookText === "function" ? lookText(r, next) : "";
  if (look && p && !elsewhere && !p.inside) {
    const deg = bearing(p, next);
    $("hud-text").textContent = `${name} · ${look}` + (p.live ? "" : " (from last known position)");
    $("hud").title = "";
    $("hud-range").hidden = false;
    $("hud-range").textContent = `${fmtDistance(distance(p, next))} ${compass(deg)}`;
    arrow.style.transform = `rotate(${deg.toFixed(0)}deg)`;
    guideLine.setLatLngs([]);
    if (window.codexWalk) window.codexWalk.draw();
    return;
  }
  // Through connections between the maps (a lift, a sending gate, a way
  // down): what to take and how far it is after it; the arrow points to
  // the first connection.
  if (w && w.found && w.via.length) {
    const [x, y] = (w.aboard ? w.via[0].to : w.via[0].from).at;
    const at = { x, y };
    $("hud-text").textContent = `${p.inside ? `In ${dungeonName(p.inside)} · ` : ""}${name} · ${window.codexWalk.crossText(w)}`
      + (elsewhere ? ` · ${MAP_TITLE[mapOf(next)] || mapOf(next)}` : "")
      + (p.live ? "" : " (from last known position)");
    $("hud").title = "";
    arrow.style.transform = `rotate(${bearing(p, at).toFixed(0)}deg)`;
    guideLine.setLatLngs([]);
    window.codexWalk.draw();
    return;
  }
  // On another map, with a closed way or a staged descent before
  // the first connection. Only point to the end of the walk.
  if (p && elsewhere && w && w.found && (w.blocked || w.descent)) {
    $("hud-text").textContent = `${p.inside ? `In ${dungeonName(p.inside)} · ` : ""}${name}`
      + (w.off ? "" : ` · ${fmtDistance(w.rest)} on foot${window.codexWalk.toClosed(w)}`)
      + (w.descent && !w.off ? window.codexWalk.noteText(w.notes) : "")
      + ` · ${MAP_TITLE[mapOf(next)] || mapOf(next)}` + (p.live ? "" : " (from last known position)");
    $("hud").title = "";
    const [x, y] = w.blocked?.at || w.notes.at(-1).at;
    arrow.style.transform = `rotate(${bearing(p, { x, y }).toFixed(0)}deg)`;
    guideLine.setLatLngs([]);
    window.codexWalk.draw();
    return;
  }
  if (!p || elsewhere) {
    $("hud-text").textContent = `${name}${elsewhere ? ` · ${MAP_TITLE[mapOf(next)] || mapOf(next)}` : ""}`;
    arrow.classList.add(elsewhere ? "away" : "done");
    arrow.style.transform = "";
    guideLine.setLatLngs([]);
    if (window.codexWalk) window.codexWalk.draw();
    return;
  }
  const dist = distance(p, next);
  const deg = bearing(p, next);
  // Inside a small dungeon: where, and how far on foot ("In Stormfoot
  // Catacombs: 120 m to 1/3 Boss on foot"); a straight distance through
  // the rock says nothing.
  if (p.inside) {
    const where = `In ${dungeonName(p.inside)}`;
    let t = `${where} · ${name}`;
    // The walking path ends short of the waypoint: from there on, none.
    const none = w && w.noWayIn ? NO_WAY_IN : NO_PATH;
    const then = w && w.short ? `, then ${none}` : "";
    if (w && w.short && w.short.past) t += ` · ${none}`;
    else if (w && w.found && !w.off && w.entrance) {
      t = `${where}: ${fmtDistance(w.rest)} on foot to the entrance of ${w.entrance.name || dungeonName(w.entrance.dungeon)}, the rest is inside${then}`;
    } else if (w && w.found && !w.off) {
      t = w.descent ? `${where} · ${label} · ${fmtDistance(w.rest)} to the descent`
        : `${where}: ${fmtDistance(w.rest)} to ${label} on foot`;
      // The waypoint is outside: how far the way out is.
      if (w.out) t += ` · ${fmtDistance(w.out.rest)} to the way out`;
      t += window.codexWalk.noteText(w.notes) + then;
    }
    else if (w && w.found === false) t += ` · ${NO_PATH}`;
    else if (w && w.building !== undefined) t += ` · ${w.building}`;
    $("hud-text").textContent = t;
    $("hud").title = w && w.found === false ? (window.codexWalk.REASON_TEXT[w.reason] || "") : w && w.noWayIn ? NO_WAY_IN_TITLE : "";
    arrow.style.transform = `rotate(${deg.toFixed(0)}deg)`;
    guideLine.setLatLngs([]);
    if (window.codexWalk) window.codexWalk.draw();
    return;
  }
  let walkText = "";
  let walkTitle = "";
  // The walking path ends short of the waypoint (`short`): it is said
  // after the way on foot, and alone once the player is past its end.
  // No way onto its floor known (finding 23): that is what is said.
  const none = w && w.noWayIn ? NO_WAY_IN : NO_PATH;
  const then = w && w.short ? `, then ${none}` : "";
  if (w && w.short && w.short.past) {
    walkText = ` · ${none}`;
    if (w.noWayIn) walkTitle = NO_WAY_IN_TITLE;
  } else if (w && w.found && !w.off && w.entrance) {
    // Inside a small dungeon no way reaches from out here (stage 50): the
    // path leads to its entrance, the rest is inside.
    const e = w.entrance;
    walkText = ` · ${fmtDistance(w.rest)} on foot to the entrance of ${e.name || dungeonName(e.dungeon)}, the rest is inside${then}`;
    walkTitle = window.codexWalk.entranceText(e);
  } else if (w && w.found && !w.off && w.blocked && w.noWayIn) {
    // The path ends at the back of a door that opens from its other side
    // (finding 23): nothing to do there, no way in is known.
    walkText = ` · ${fmtDistance(w.rest)} on foot, then ${NO_WAY_IN}`;
    walkTitle = NO_WAY_IN_DOOR;
  } else if (w && w.found && !w.off && w.blocked?.kind === "wall") {
    // A hidden wall still stands on the way (stage 67): the path leads to
    // it. In spoiler-free mode neither text says that there is one.
    walkText = ` · ${fmtDistance(w.rest)} on foot`;
    walkTitle = window.codexWalk.closedSays(w.blocked);
  } else if (w && w.found && !w.off && w.blocked) {
    // The way is closed in the player's world (stage 57): the path leads
    // to the closed door or gate, the line under says what opens it.
    walkText = ` · ${fmtDistance(w.rest)} on foot to a closed way`;
    walkTitle = "The way to the waypoint is closed in your world: the path leads to the closed door or gate.";
  } else if (w && w.found && !w.off) {
    walkText = ` · ${fmtDistance(w.rest)} ${w.descent ? "to the descent" : "on foot"}`;
    // The waypoint's own floor is not reached (no way known): the path
    // ends on the ground over or under it.
    if (hangs(next, w)) walkText += ` · ${HANGS_SAYS}`;
    else if (Math.abs(w.endsOff) > 0) {
      walkText += ` (ends ${Math.round(Math.abs(w.endsOff))} m ${w.endsOff > 0 ? "above" : "below"} it)`;
      walkTitle = "No walking path is known to the waypoint's own floor from here: the path ends on the ground over or under it.";
    } else if (w.noWayIn) walkTitle = NO_WAY_IN_TITLE;
    // Ladders, lifts and drops that hurt on the way (stage 61).
    walkText += window.codexWalk.noteText(w.notes);
    const drop = (w.notes || []).find((n) => n.kind === "drop" || n.kind === "jump");
    if (drop) walkTitle = (walkTitle ? walkTitle + " " : "") + window.codexWalk.noteTitle(drop) + ".";
    walkText += then;
  } else if (w && w.found === false) {
    walkText = ` · ${NO_PATH}`;
    walkTitle = window.codexWalk.REASON_TEXT[w.reason] || "";
  } else if (w && w.building !== undefined) walkText = ` · ${w.building}`;
  $("hud-text").textContent = name + walkText + (p.live ? "" : " (from last known position)");
  $("hud-range").hidden = false;
  $("hud-range").textContent = fmtDistance(dist) + " " + compass(deg);
  $("hud").title = walkTitle;
  arrow.style.transform = `rotate(${deg.toFixed(0)}deg)`;
  // The line as the crow flies, unless the walking path is drawn instead
  // (paths.js draws what a path that ends short leaves over).
  const walking = w && w.found;
  guideLine.setLatLngs(p.name === shownMap && !walking ? [ll(p.x, p.y), ll(next.x, next.y)] : []);
  if (window.codexWalk) window.codexWalk.draw();
}

hooks.position.push((p, last) => {
  // Inside a small dungeon (a cave, a catacomb) the paths go on from
  // where the player really is, under the map; `inside` is its id
  // (`m30_02`). The dot on the map stays at the last place outside.
  const inside = p.inside && p.status === "tracking" && !(p.map && p.map.live) ? p.inside : null;
  plan.player = inside
    ? { name: inside.name, x: inside.x, y: inside.y, live: true, inside: String(p.block || "").slice(0, 6),
      h: p.global ? p.global.y : undefined }
    : last
      ? { name: last.name, x: last.x, y: last.y, live: !!(p.map && p.map.live && p.status === "tracking"),
        h: p.map?.live && p.status === "tracking" ? p.global?.y : undefined, block: p.block }
      : null;
  updateGuide();
});
hooks.shown.push(() => {
  drawRoute();
  drawMarkers();
  // Redraws the add-mode hint for the map now shown.
  if (plan.mode) setMode(plan.mode, true);
});
hooks.data.push(reload);
hooks.open.push(reload);

// For scripted page tests.
window.codexPlan = plan;
plan.addToRoute = addToRoute;
plan.bestSlot = bestSlot;
