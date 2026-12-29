// Wayfarer’s Codex page: walking paths over the game's navmeshes.
//
// The server sends the path from the player to the active route's next
// waypoint (`path` events, /api/path), found again when the player leaves
// it (15 m off, or 7 m off and not coming back) or the waypoint changes. This script draws the part still ahead of the
// player and tells plan.js how far that is; with no walking path (not
// reachable on foot, no ground known there) there is only the line as the
// crow flies and the bar says so. A path that ends short of its waypoint
// (`ends_short`) is drawn as far as it goes, the rest as the crow flies.
// "Path" in the header switches it off.
//
// A path may lead through connections between the maps (a well's lift, a
// sending gate, a coffin, a way down): it then comes in parts, one per
// stretch on foot, each on its map, with the connections between them
// (`parts`, `via`). Each part is drawn on its own map, the connections
// are marked on both, and the bar names the first one ahead.
//
// In the Route tab, "Walking paths between waypoints" draws the paths
// between consecutive waypoints of the route (/api/path/plan), on each
// map its part, with their length.
//
// Uses `map`, `ll`, `hooks`, `$`, `shownMap`, `setNotice` from app.js and
// `activeRoute`, `mapOf`, `fmtDistance`, `routeLine`, `routeCasing`, `updateGuide`,
// `CROW`, `CROW_TITLE`, `NO_PATH`, `NO_WAY_IN` from plan.js.
"use strict";

const walk = {
  view: null, // the last /api/path: { status, path }
  on: localStorage.getItem("wayfarers-codex.paths") !== "0",
  // On unless the player switched it off.
  legsOn: localStorage.getItem("wayfarers-codex.legs") !== "0",
  legsKey: "", // what the drawn legs were asked for
  legs: [], // [{ map, found, reason, points, length_m, then }]
  hops: [], // travel legs (stage 62): [{ from: {map, x, y}, to: {map, x, y, h} }]
  legsSeq: 0,
};

const pathBox = $("paths-on");
const legsBox = $("route-legs");
pathBox.checked = walk.on;
legsBox.checked = walk.legsOn;

// The path: an orange line on a dark casing, above the route line.
map.createPane("walk").style.zIndex = 450;
// The connections' marks lie above the places' symbols (a well's lift
// stands right at its place's symbol).
map.createPane("via").style.zIndex = 597;
const pathCasing = L.polyline([], { color: "#15130f", weight: 7, opacity: 0.6, interactive: false, pane: "walk" });
const pathLine = L.polyline([], { color: "#ff8147", weight: 4, opacity: 0.95, interactive: false, pane: "walk" });
// The parts of the path after a connection, and the connections' marks.
const partsLayer = L.layerGroup().addTo(map);
// Legs between waypoints (route planning): thinner, light green.
const legsLayer = L.layerGroup().addTo(map);

// What the player does at a connection, and what it is called.
const VIA_NAME = {
  lift: "the lift", portal: "the sending gate", coffin: "the stone coffin", descent: "the way",
  spring: "the spiritspring", ride: "the jump on Torrent", unmapped: "an unmapped stretch",
};
// A dungeon without a path of its own is called by its name ("the
// Hidden Path to the Haligtree"); a warp's name says how it is taken
// ("rest at the Forge of the Giants and talk to Melina"), so the place
// is only "where the game carries you on".
function viaName(v) {
  if (v.kind === "lift" && v.name) return v.name;
  if (v.kind === "dungeon") return v.name || "the dungeon";
  if (v.kind === "warp") return "where the game carries you on";
  if (v.kind === "descent" && v.name) return v.name;
  if (v.kind === "unmapped" && v.name) return v.name;
  return VIA_NAME[v.kind] || "the way";
}
function viaDo(v) {
  if (v.kind === "dungeon") return "go through it";
  if (v.kind === "warp") return v.name || "let the game carry you on";
  if (v.kind === "ride") return v.name || "jump on Torrent";
  if (v.kind === "descent" && v.name) return `take it ${v.dir === "up" ? "up" : "down"}`;
  if (v.kind === "lift") {
    // A ledge in the shaft: the lift is left while it moves.
    const off = v.step_off ? ` and ${v.step_off.toLowerCase()} at the ledge` : "";
    return `${v.name ? `ride ${v.name}` : "take the lift"} ${v.dir === "up" ? "up" : "down"}${off}`;
  }
  if (v.kind === "portal") return "take the sending gate";
  if (v.kind === "coffin") return "lie down in the stone coffin";
  if (v.kind === "spring") return v.dir === "up" ? "ride the spiritspring up" : "drop into the spiritspring";
  if (v.kind === "unmapped") return "go on to where the line continues";
  return v.dir === "up" ? "go up" : "go down";
}
// "Lift down to the Underground (needs …)": a mark's tooltip.
function viaTitle(v) {
  const there = v.from.map === v.to.map ? "" : `to the ${MAP_TITLE[v.to.map] || v.to.map}`;
  const to = !there ? "" : v.kind === "warp" ? ` (${there})` : ` ${there}`;
  const cap = (t) => t.charAt(0).toUpperCase() + t.slice(1);
  const what = v.kind === "lift" ? `${v.name ? cap(v.name) : "Lift"} ${v.dir === "up" ? "up" : "down"}`
    : v.kind === "portal" ? "Sending gate" : v.kind === "coffin" ? "Stone coffin"
      : v.kind === "dungeon" ? `Through ${v.name || "the dungeon"}`
        : v.kind === "warp" ? cap(v.name || "the game carries you on")
          : v.kind === "ride" ? v.name || "Jump on Torrent"
          : v.kind === "spring" ? `Spiritspring ${v.dir === "up" ? "up" : "down"}`
            : v.kind === "unmapped" ? `${cap(v.name || "an unmapped stretch")} (not on the path map)`
              : v.dir === "up" ? "Way up" : "Way down";
  return `${what}${to}${v.needs ? ` · needs: ${v.needs}` : ""}`;
}
// A connection's marks on the shown map: where it is entered (filled)
// and where it lets out (a ring). A click on one shows the other end.
function viaMarks(v, layer) {
  for (const [end, other, entered] of [[v.from, v.to, true], [v.to, v.from, false]]) {
    if (end.map !== shownMap) continue;
    const m = L.circleMarker(ll(end.at[0], end.at[1]), {
      radius: 8, color: entered ? "#15130f" : "#f6f0e0", weight: 2.5, fillColor: v.needs ? "#e0a03a" : "#ff8147",
      fillOpacity: entered ? 1 : 0.25, pane: "via", className: "via-mark",
    }).bindTooltip(entered ? viaTitle(v) : v.kind === "warp" ? "The game sets you down here" : `${viaName(v)} lets out here`);
    m.on("click", () => {
      if (other.map !== shownMap && typeof showMap === "function") showMap(other.map);
      map.setView(ll(other.at[0], other.at[1]), Math.max(map.getZoom(), 5));
    });
    m.addTo(layer);
  }
}

// The line as the crow flies from `a` to `b` (map pixels): no way to walk.
function crowLine(a, b, layer) {
  L.polyline([ll(a[0], a[1]), ll(b[0], b[1])], { ...CROW, pane: "walk" }).bindTooltip(CROW_TITLE, { sticky: true }).addTo(layer);
}

// The endpoint is always on the graph. Gaps are displayed separately.
const walked = (path) => path.points;
// A staged descent ends the drawn walk at a safe point. The rest is
// described in words, with no straight line across the drop.
const descent = (path) => path.notes?.at(-1)?.kind === "descent";
function hopLength(path, goal = path.goal) {
  if (!path.ends_short || descent(path) || !goal) return 0;
  const a = path.points.at(-1);
  return Math.hypot(goal[0] - a[0], goal[1] - a[1]);
}

// What the guide names on a path (stage 61): a drop that hurts (a
// deadly one is never on a path), a ladder or a lift, straight up or
// down where the line on the map would only show a point.
const updown = (n) => (n.down_m < 0 ? "up" : "down");
function noteTitle(n) {
  const m = Math.round(Math.abs(n.down_m));
  // A jump or drop checked by hand says itself what to do.
  if (n.text) return n.text.replace(/\.$/, "");
  if (n.kind === "jump") return "From the marker, run northwest about 8 m and jump just before the edge to the lower roof";
  if (n.kind === "drop") {
    if (!n.hp_pct) return `One-way drop (about ${m} m). Check the landing first`;
    return `A drop of about ${m} m: costs about ${n.hp_pct} % of your health (no safe way round known that is not much longer)`;
  }
  if (n.kind === "lift" && n.text) return `${n.text} (about ${m} m)`;
  return n.kind === "lift" ? `Take the lift ${updown(n)} (about ${m} m)` : `Climb the ladder ${updown(n)} (about ${m} m)`;
}
function noteMark(n, layer) {
  const drop = ["drop", "jump", "descent", "scripted"].includes(n.kind);
  L.circleMarker(ll(n.at[0], n.at[1]), {
    radius: drop ? 7 : 6, color: "#15130f", weight: 2.5, fillColor: drop ? "#d9412b" : "#f6f0e0", fillOpacity: 0.9,
    pane: "via", className: drop ? "drop-mark" : "climb-mark",
  }).bindTooltip(noteTitle(n)).addTo(layer);
}
// The bar's words for what is still ahead: the next ladder or lift ("then
// climb the ladder up"), and the drops that hurt ("a drop that hurts
// (about 35 % health)"); empty without any.
function noteText(notes) {
  if (!notes || !notes.length) return "";
  let t = "";
  const jump = notes.find((n) => n.kind === "jump" || n.kind === "scripted");
  if (jump) t += ` · ${jump.text && !jump.atLip ? "Ahead: " : ""}${noteTitle(jump)}.`;
  const down = notes.find((n) => n.kind === "descent");
  if (down) t += ` · ${down.atLip ? "From here" : "Ahead"}: ${down.text}`;
  const climb = notes.find((n) => n.kind === "lift" || n.kind === "ladder");
  if (climb && climb.text) t += ` · then ${climb.text[0].toLowerCase()}${climb.text.slice(1)}`;
  else if (climb) t += ` · then ${climb.kind === "lift" ? "take the lift" : "climb the ladder"} ${updown(climb)}`;
  const ledge = notes.find((n) => n.kind === "drop" && !n.hp_pct);
  if (ledge) {
    const here = ledge === notes[0] && ledge.atLip;
    t += ` · ${here ? "Drop down here" : "One-way drop ahead"} (about ${Math.round(ledge.down_m)} m). ${ledge.text || "Check the landing first."}`;
  }
  // Said at the step only: a way may have several.
  const words = notes.find((n) => ["unproved", "hurts", "through"].includes(n.kind) && n.atLip);
  if (words) t += ` · ${words.text}`;
  const drops = notes.filter((n) => n.kind === "drop" && n.hp_pct > 0);
  if (drops.length) {
    const worst = Math.max(...drops.map((d) => d.hp_pct));
    t += drops.length === 1 ? ` · a drop that hurts (about ${worst} % health)`
      : ` · ${drops.length} drops that hurt (up to about ${worst} % health each)`;
  }
  return t;
}

// Where a path to a waypoint inside a small dungeon ends in its stead:
// the dungeon's entrance (stage 50).
function entranceText(e) {
  const name = e.name || (typeof dungeonName === "function" ? dungeonName(e.dungeon) : "the dungeon");
  return `The entrance of ${name}: the rest of the way is inside. No way in there to the waypoint is known from outside.`;
}
function entranceMark(e, layer) {
  L.circleMarker(ll(e.at[0], e.at[1]), {
    radius: 8, color: "#15130f", weight: 2.5, fillColor: "#ff8147", fillOpacity: 0.25, pane: "via", className: "entrance-mark",
  }).bindTooltip(entranceText(e)).addTo(layer);
}

const REASON_TEXT = {
  unreachable: "no walking path known from here (a lift, a cave, a jump or another island on the way?)",
  start_off_mesh: "no walking path: no ground known where you stand",
  no_graph: "no walking paths for this map",
};

// A path that goes on round a waypoint just reached (`corner.at`: the
// index of its point) leads there until the player has passed it: nearer
// than this, or beyond it (the nearest place on the way up to it is the
// corner itself, the player past the end of the way there). As the game's
// golden line does (navigate.rs, corner_passed); or on the way on, 2 m
// nearer its first 60 m than the way up to the corner (a corner cut
// short). Once the server saw it passed, `corner.passed` says so.
const CORNER_PASSED_M = 4, CORNER_PASSED_BY_M = 2, CORNER_PASSED_ON_M = 60;
function nearestOn(points, from, to, p) {
  let best = { d: Infinity, i: from, t: 0 };
  for (let i = from; i < to; i++) {
    const [a, b] = [points[i], points[i + 1]];
    const dx = b[0] - a[0], dy = b[1] - a[1];
    const l2 = dx * dx + dy * dy;
    const t = l2 ? ((p.x - a[0]) * dx + (p.y - a[1]) * dy) / l2 : 0;
    const k = Math.max(0, Math.min(1, t));
    const d = Math.hypot(a[0] + k * dx - p.x, a[1] + k * dy - p.y);
    if (d < best.d) best = { d, i, t };
  }
  return best;
}
function cornerPassed(points, at, p) {
  const c = points[at];
  if (!c || at === 0 || Math.hypot(c[0] - p.x, c[1] - p.y) < CORNER_PASSED_M) return true;
  const before = nearestOn(points, 0, at, p);
  if (before.i + 1 === at && before.t >= 1) return true;
  let end = at, s = 0;
  while (end + 1 < points.length && s < CORNER_PASSED_ON_M) {
    s += Math.hypot(points[end + 1][0] - points[end][0], points[end + 1][1] - points[end][1]);
    end++;
  }
  return end > at && nearestOn(points, at, end, p).d + CORNER_PASSED_BY_M < before.d;
}

// Within 4 m of the corner and not beyond the way up to it: the way still
// leads through it (round a sharp corner the way on can be nearer).
function cornerShortOf(points, at, p) {
  const c = points[at];
  if (!c || at === 0 || Math.hypot(c[0] - p.x, c[1] - p.y) >= CORNER_PASSED_M) return false;
  const before = nearestOn(points, 0, at, p);
  return !(before.i + 1 === at && before.t >= 1);
}

// Metres from one point of a way to the next, with the height where both
// have one, as the mod counts them: a ladder is as long as it is high.
const stepLength = (a, b) => Math.hypot(b[0] - a[0], b[1] - a[1],
  Number.isFinite(a[2]) && Number.isFinite(b[2]) ? b[2] - a[2] : 0);

// The nearest point of a polyline to p: segment index, the point, and the
// length from there to the end. With the player's height (`p.h`, inside a
// small dungeon) a metre of height counts as three: a path that leaves a
// cave and comes back over it is taken where it runs in the cave. Round a
// waypoint just reached (`corner`) only the way up to it counts until the
// player has passed it, then only the way on from it.
function ahead(points, p, corner) {
  const high = Number.isFinite(p.h);
  let [lo, hi] = [0, points.length - 1];
  const at = corner && Number.isInteger(corner.at) ? corner.at : -1;
  if (at > 0 && at < points.length - 1) {
    if ((corner.passed || cornerPassed(points, at, p)) && !cornerShortOf(points, at, p)) lo = at;
    else hi = at;
  }
  let best = { c: Infinity, d: Math.hypot(points[lo][0] - p.x, points[lo][1] - p.y), i: lo, q: points[lo] };
  for (let i = lo; i < hi; i++) {
    const [a, b] = [points[i], points[i + 1]];
    const dx = b[0] - a[0], dy = b[1] - a[1];
    const l2 = dx * dx + dy * dy;
    const t = l2 ? Math.max(0, Math.min(1, ((p.x - a[0]) * dx + (p.y - a[1]) * dy) / l2)) : 0;
    const q = [a[0] + t * dx, a[1] + t * dy, a[2] + t * (b[2] - a[2])];
    const d = Math.hypot(q[0] - p.x, q[1] - p.y);
    const c = d + (high && Number.isFinite(a[2]) && Number.isFinite(b[2]) ? 3 * Math.abs(a[2] + t * (b[2] - a[2]) - p.h) : 0);
    if (c < best.c) best = { c, d, i, q };
  }
  let rest = 0;
  let prev = best.q;
  for (let k = best.i + 1; k < points.length; k++) {
    rest += stepLength(prev, points[k]);
    prev = points[k];
  }
  return { ...best, rest };
}

// The path to `next` (a waypoint) for the player `p`, as the bar shows it:
// null when there is none to show (off, another waypoint, another map
// with no connection known). With connections on the way: `via` (the
// connections), `then` (metres on foot after the first) and `rest` up
// to the first.
function walkGuide(next, p) {
  const v = walk.view;
  if (!walk.on || !v || v.world_epoch % 2 === 1) return null;
  const st = v.status || {};
  if (st.state === "building") {
    // Nothing to count while the graphs wait for the mod's other lists or
    // are only read again: a share is shown while they are built.
    return { building: st.total ? `paths ${Math.floor((100 * st.done) / st.total)}%` : "getting the paths ready" };
  }
  // Off (an unsupported game version) or failed (a notice says so).
  if (st.state !== "ready") return null;
  const path = v.path;
  if (!path || !next || !p || path.target.waypoint !== next.id || path.target.route !== (activeRoute() || {}).id
    || path.map !== p.name) {
    return null;
  }
  const via = path.via || [];
  // On another map: only with a path through a connection, or to the
  // closed way that keeps the player from the first one (stage 71).
  if (mapOf(next) !== p.name && !(path.found && (via.length || path.blocked || descent(path)))) return null;
  if (!path.found) return { found: false, reason: path.reason };
  const points = walked(path);
  const a = ahead(points, p, path.corner);
  const then = (path.parts || []).slice(1).reduce((sum, q) => sum + q.length_m, 0);
  const thenShort = (path.parts || []).slice(1).reduce((sum, q, i) => sum + hopLength(q, via[i+1]?.from.at || [next.x, next.y]), 0);
  // The path ends short of the waypoint: from where to where no way is
  // known, and whether the player is already past the walking path's end.
  let short = null;
  if (path.ends_short && !descent(path)) {
    const from = points.at(-1), to = via[0]?.from.at || path.entrance?.at || [next.x, next.y];
    const past = a.i >= points.length - 2 && (p.x - from[0]) * (to[0] - from[0]) + (p.y - from[1]) * (to[1] - from[1]) >= 0;
    short = { from, to, past };
  }
  // Strayed off it (the server finds a new one shortly): no length.
  // From inside a small dungeon to a waypoint outside: how far the way
  // out is (`out`: the path's first point on the land).
  let out = null;
  if (p.inside && Number.isInteger(path.out) && path.out > a.i && path.out < path.points.length) {
    let rest = a.d, prev = a.q;
    for (let k = a.i + 1; k <= path.out; k++) {
      rest += stepLength(prev, path.points[k]);
      prev = path.points[k];
    }
    out = { rest, at: path.points[path.out] };
  }
  // A waypoint inside a small dungeon no way reaches from here (stage
  // 50): the path leads to the dungeon's entrance (`entrance`: its id,
  // name and place), the rest of the way is inside.
  // What the guide names still ahead (stage 61): the notes whose nearest
  // point of the path lies after the player's place on it.
  const nearestAt = (q) => {
    let best = 0, bd = Infinity;
    path.points.forEach((r, k) => {
      const d = Math.hypot(r[0] - q[0], r[1] - q[1], r[2] - q[2]);
      if (d < bd) { bd = d; best = k; }
    });
    return best;
  };
  const notes = (path.notes || []).filter((d) => nearestAt(d.at) >= a.i).map((d) => {
    if (d.hp_pct || !["drop", "jump", "descent", "scripted", "unproved", "hurts", "through"].includes(d.kind)) return d;
    const [x, y, h] = d.at;
    const atLip = p.live && Math.hypot(x - p.x, y - p.y) < 2 && Math.abs(h - p.h) < 1;
    return { ...d, atLip };
  });
  const aboard = via[0]?.kind === "lift" && !!activeLift()?.hand_lift;
  // The last connection leads where no ground is known: the way ends there.
  const gate = via.length && (path.parts || []).length <= via.length ? via.at(-1) : null;
  return { found: true, gate, rest: a.rest, off: a.d > 40, a, via, aboard, then, thenShort, short, out, endsOff: path.ends_off_m || 0,
    noWayIn: !!path.no_way_in, descent: descent(path),
    entrance: path.entrance || null, notes, blocked: path.blocked || null, shorterClosed: path.shorter_closed || null };
}

// What a closed way says. A hidden wall (stage 67) is no closed way to be
// told of in spoiler-free mode: there the line gives nothing away. A line
// with the names of people and places (`named`) is for the others.
const closedSays = (b) => {
  if (!window.codexPlaces?.spoilerFree()) return b.named || b.says;
  return b.kind === "wall" ? "The way goes on here." : b.says;
};

// Close to the path's end (metres left to walk; the server's CLOSE_M) the
// line says what to do there, the steed first; farther off where to go
// (`go`), and what is missing there. Behind a connection neither: the
// bar names the connection.
const CLOSE_M = 15;
const isClose = (g) => !g.off && g.rest <= CLOSE_M;
function closedLine(g, says) {
  const b = g.blocked;
  if (!b || (g.via && g.via.length)) return says;
  if (isClose(g)) return b.stance ? `${b.stance} ${says}` : says;
  return !b.go ? says : b.go_only ? b.go : `${b.go} ${says}`;
}

// A closed way on the path (stage 57): the server's line for what opens
// it, and for key items each one's name, whether the player holds it and,
// if not, the nearest one not picked up (its area, spot, and what shows
// and adds it). `b` is the path's `blocked` or `shorter_closed`. Stage 71:
// every key item of the gate (`b.needs`; an older answer has only `item`),
// not only the first.
function gateInfo(b) {
  if (!b) return null;
  const info = { says: closedSays(b), keys: [] };
  // A boss's fog wall (stage 57b): the boss of the places list nearest to
  // where it stands, named unless spoiler-free mode hides it, and its region.
  // An entry approach already has an instruction, including any dismount.
  // The boss can still be alive when the player enters the mist.
  if (b.kind === "boss" && b.action?.phases?.[0]?.step !== "enter") info.says = bossLine(b) || b.says;
  const I = window.codexItems;
  const file = I && I.items && I.items.file;
  if (!file) return info;
  const needs = b.needs && b.needs.length ? b.needs
    : b.item ? [{ id: b.item, held: b.item_held }] : [];
  const areas = new Map((file.areas || []).map((a) => [a.id, a.name]));
  for (const n of needs) info.keys.push(keyOf(b, n, I, file, areas));
  return info;
}

// One key item of a closed way: `{ id, held, name, area, show, add }`;
// `show` and `add` only for one that is not held and has a known place.
function keyOf(b, n, I, file, areas) {
  let best = null;
  let name = null;
  for (const e of file.entries) {
    const it = e.items.find((i) => i.id === n.id && i.t === 1);
    if (!it) continue;
    if (!name && I.namesShown(e)) name = it.name;
    if (I.isPicked(e)) continue;
    for (const q of e.places || []) {
      const d = q.map === b.map ? Math.hypot(q.x - b.at[0], q.y - b.at[1]) : 1e7;
      if (!best || d < best.d) best = { e, q, d, shown: I.namesShown(e), name: it.name };
    }
  }
  const k = { id: n.id, held: !!n.held, name: name || (best && best.shown ? best.name : null), flag: best ? best.e.flag : null };
  if (best && !k.held) {
    k.area = areas.get(String(best.q.block || "").slice(0, 6)) || null;
    // The spot on the map, which stays there: the page stops following the
    // player, like every other "show on map".
    k.show = () => {
      const at = { x: best.q.x, y: best.q.y, h: best.q.h, map: best.q.map };
      followBox.checked = false;
      if (best.q.map && best.q.map !== shownMap) pickMap(best.q.map);
      map.setView(ll(at.x, at.y), Math.max(map.getZoom(), 2), { animate: false });
      I.showEntry(best.e, at);
    };
    // Added before the stop that needs it (the next one, whose way is
    // closed), with the item's flags so it is ticked off when picked up.
    k.add = () => plan.addToRoute(I.candidateOf(best.e, best.q), { now: true });
  }
  return k;
}

// "A fog wall: beat Margit, the Fell Omen (Stormhill) first"; spoiler-free:
// "A fog wall: beat the boss of Stormhill first". Null without the places list.
// A way that waits for a boss leads with its own name.
function bossLine(b) {
  const P = window.codexPlaces;
  const list = P && P.places && P.places.file && P.places.file.places;
  if (!list) return null;
  const at = b.boss || b.at;
  let best = null;
  for (const p of list) {
    if (p.kind !== "boss" || p.map !== b.map) continue;
    const d = Math.hypot(p.x - at[0], p.y - at[1]);
    if (d < 150 && (!best || d < best.d)) best = { p, d };
  }
  if (!best) return null;
  const p = best.p;
  // A fog wall, or a way that waits for a boss (its own name first: "The
  // crater of the fallen star: open once its boss is beaten").
  const lead = b.says && !b.says.startsWith("A boss's fog wall") ? b.says.split(":")[0] : "A fog wall";
  const where = p.region ? ` (${p.region})` : "";
  if (P.nameShown(p) && p.name) return `${lead}: beat ${p.name}${where} first`;
  return `${lead}: beat the boss${p.region ? ` of ${p.region}` : " here"} first`;
}

function activeLift() {
  const target = window.codexGuide?.view?.target;
  if (!target?.lift_exit) return null;
  const route = activeRoute();
  return route?.id === target.route && route.waypoints[walkedTo(route)]?.id === target.waypoint ? target : null;
}

// Fills the bar's line for a closed way (`box`, the #hud-gate element):
// "Locked: needs Rusty Key, not held · in Stormveil Castle, here". A gate
// of several key items has one line each, with its own buttons.
function gateLine(box, g) {
  const target = activeLift();
  if (target) {
    delete box.dataset.key;
    box.textContent = target.hand_lift || LIFT_WAIT;
    box.hidden = false;
    return;
  }
  const b = g && g.found ? (g.blocked || g.shorterClosed) : null;
  const info = gateInfo(b);
  box.hidden = !info;
  if (!info) return;
  // A door that opens from its other side, at the path's end (finding
  // 23): no way in is known, and nothing sends the player to the door.
  info.says = g.blocked && g.noWayIn ? `No way in is known · ${info.says}` : closedLine(g, info.says);
  // The bar is drawn with every position: the line (and its buttons) only
  // when what it says changes.
  const key = JSON.stringify([!!g.blocked, b.id, info.says, info.keys.map((k) => [k.id, k.name, k.held, k.area, k.flag, !!k.show])]);
  if (box.dataset.key === key) return;
  box.dataset.key = key;
  box.textContent = "";
  box.append(g.blocked ? info.says : `A shorter way is closed: ${info.says}`);
  const many = info.keys.length > 1;
  for (const k of info.keys) {
    const state = k.held ? "held" : "not held yet";
    let t = many ? `${k.name || "a key"}, ${state}` : `${k.name ? ` (${k.name}` : " (a key"}, ${state})`;
    if (k.area) t += ` · in ${k.area},`;
    const row = many ? document.createElement("span") : box;
    if (many) row.className = "gate-item";
    row.append(t);
    if (k.show) row.append(gateButton("here", "Where the nearest one lies: its spot on the map, with Go here and Add to route", k.show));
    if (k.add) row.append(gateButton("add to route", "Add it to the route, before the stop that needs it", k.add));
    if (many) box.append(row);
  }
}

function gateButton(text, title, onclick) {
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = "link";
  btn.textContent = text;
  btn.title = title;
  btn.onclick = onclick;
  return btn;
}

// Where a path leads that ends at a closed way. A hidden wall is not
// told (stage 67).
const toClosed = (g) => (g.blocked && g.blocked.kind !== "wall" ? " to a closed way" : "");

// The bar's words for a path through connections: "1.05 km to the lift,
// take the lift down, then 430 m on foot".
function crossText(g) {
  const v = g.via[0];
  // A gate the mod knows no ground behind: what to do there, and no more.
  if (g.gate && g.via.length === 1) {
    const to = g.off ? "" : `${fmtDistance(g.rest)} to ${v.kind === "warp" ? "the way in" : viaName(v)}. `;
    return to + (v.stance && isClose(g) ? `${v.stance} ` : "") + g.gate.name + noteText(g.notes);
  }
  let t = g.aboard ? `on ${viaName(v)}` : `${g.off ? "" : `${fmtDistance(g.rest)} to ${viaName(v)}, `}${viaDo(v)}`;
  if (v.from.map !== v.to.map && v.kind !== "warp") t += ` to the ${MAP_TITLE[v.to.map] || v.to.map}`;
  t += `, then ${fmtDistance(g.then)} on foot${toClosed(g)}`;
  if (g.thenShort) t += ` (the last ${fmtDistance(g.thenShort)}: ${NO_PATH})`;
  if (g.via.length > 1) t += ` (${g.via.length - 1} more ${g.via.length > 2 ? "connections" : "connection"} on the way)`;
  t += noteText([...(g.notes || []), ...(walk.view.path.parts || []).slice(1).flatMap((q) => q.notes || [])]);
  const needs = g.via.filter((x) => x.needs).map((x) => x.needs);
  if (needs.length) t += ` · needs: ${needs.join("; ")}`;
  if (v.stance && isClose(g)) t += ` · ${v.stance.replace(/\.$/, "")}`;
  if (g.gate) t += ` · ${g.gate.name}`;
  return t;
}

// Draws the part of the path still ahead of the player, and behind the
// connections the parts on the map shown.
function drawWalk() {
  const v = walk.view;
  const p = plan.player;
  const r = activeRoute();
  const to = walkedTo(r);
  const next = to !== null ? r.waypoints[to] : null;
  const g = next && p ? walkGuide(next, p) : null;
  drawInside(g, p, !next ? "the waypoint" : next.death ? wpTitle(r, to) : `${wpNo(r, to)}/${wpCount(r)} ${wpTitle(r, to)}`);
  partsLayer.clearLayers();
  if (!g || !g.found) {
    pathLine.remove();
    pathCasing.remove();
    return;
  }
  // The parts after the first connection, whole, and the connections.
  for (const part of (v.path.parts || []).slice(1)) {
    if (part.map !== shownMap) continue;
    const line = walked(part).map((q) => ll(q[0], q[1]));
    L.polyline(line, { color: "#15130f", weight: 7, opacity: 0.6, interactive: false, pane: "walk" }).addTo(partsLayer);
    L.polyline(line, { color: "#ff8147", weight: 4, opacity: 0.95, interactive: false, pane: "walk", dashArray: "10 6" }).addTo(partsLayer);
    if (part.ends_short && !descent(part)) {
      const i = v.path.parts.indexOf(part);
      crowLine(part.points.at(-1), v.path.via?.[i]?.from.at || [v.path.target.x, v.path.target.y], partsLayer);
    }
  }
  for (const x of g.via) viaMarks(x, partsLayer);
  if (g.entrance && p.name === shownMap) entranceMark(g.entrance, partsLayer);
  if (p.name === shownMap) for (const n of g.notes) noteMark(n, partsLayer);
  for (const part of (v.path.parts || []).slice(1)) {
    if (part.map === shownMap) for (const n of part.notes || []) noteMark(n, partsLayer);
  }
  if (g.aboard || p.name !== shownMap) {
    pathLine.remove();
    pathCasing.remove();
    return;
  }
  // What no walking path covers, from its end (or from the player, past
  // it) to the waypoint: as the crow flies.
  if (g.short) crowLine(g.short.past ? [p.x, p.y] : g.short.from, g.short.to, partsLayer);
  if (g.short && g.short.past) {
    pathLine.remove();
    pathCasing.remove();
    return;
  }
  const pts = walked(v.path);
  const ahead = [g.a.q, ...pts.slice(g.a.i + 1)];
  // On a dungeon's plan (dungeon.js): the path on the floor shown, and
  // faint where it goes on another floor.
  const D = window.codexDungeon;
  const runs = D && D.shown() ? D.split(ahead) : null;
  const line = runs ? runs.here : ahead.map((q) => ll(q[0], q[1]));
  if (runs) {
    for (const r of runs.other) {
      L.polyline(r, { color: "#ff8147", weight: 3, opacity: 0.45, interactive: false, pane: "walk", dashArray: "2 7", className: "path-other-floor" }).addTo(partsLayer);
    }
  }
  pathCasing.setLatLngs(line);
  pathLine.setLatLngs(line);
  if (!map.hasLayer(pathCasing)) pathCasing.addTo(map);
  if (!map.hasLayer(pathLine)) pathLine.addTo(map);
}

// Inside a small dungeon no map shows the place: the path ahead as a
// plain drawing (seen from above, north up), with the player's dot, up
// to this far along it. It says which waypoint the way leads to (`label`)
// and, when that one is outside, where the way out is.
const INSIDE_AHEAD_M = 260;
function drawInside(g, p, label = "the waypoint") {
  const box = $("inside-map");
  // The dungeon's plan shows the path itself.
  const planShown = window.codexDungeon && window.codexDungeon.shown();
  if (!p || !p.inside || !g || !g.found || g.off || planShown || (g.short && g.short.past)) {
    box.hidden = true;
    return;
  }
  // From the player along the path, as far as the drawing reaches.
  const pts = [[p.x, p.y], g.a.q.slice(0, 2)];
  let len = 0, whole = true;
  for (const q of walked(walk.view.path).slice(g.a.i + 1)) {
    const last = pts[pts.length - 1];
    const d = Math.hypot(q[0] - last[0], q[1] - last[1]);
    if (len + d > INSIDE_AHEAD_M) { whole = false; break; }
    len += d;
    pts.push([q[0], q[1]]);
  }
  const xs = pts.map((q) => q[0]), ys = pts.map((q) => q[1]);
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const W = 200, H = 130, PAD = 14;
  // One scale both ways; at least 30 m across, so a short way is not blown up.
  const k = Math.min((W - 2 * PAD) / Math.max(x1 - x0, 30), (H - 2 * PAD) / Math.max(y1 - y0, 30 * H / W));
  const at = (q) => [W / 2 + (q[0] - (x0 + x1) / 2) * k, H / 2 + (q[1] - (y0 + y1) / 2) * k];
  const d = pts.slice(1).map((q, i) => `${i ? "L" : "M"}${at(q).map((v) => v.toFixed(1)).join(" ")}`).join(" ");
  const end = at(pts[pts.length - 1]), you = at(pts[0]);
  // The way ends at a connection (a lift) or at the waypoint, if it is that near.
  const endMark = !whole || g.short || g.descent ? ""
    : g.via.length ? `<rect class="im-via" x="${(end[0] - 4).toFixed(1)}" y="${(end[1] - 4).toFixed(1)}" width="8" height="8" rx="1.5"/>`
      : `<circle class="im-goal" cx="${end[0].toFixed(1)}" cy="${end[1].toFixed(1)}" r="5"/>`;
  // The way out: a square on the path where it reaches the land, if
  // the drawing gets that far.
  const outAt = g.out && g.out.rest <= len + g.a.d + 0.5 ? at(g.out.at) : null;
  const outMark = outAt ? `<rect class="im-out" x="${(outAt[0] - 5).toFixed(1)}" y="${(outAt[1] - 5).toFixed(1)}" width="10" height="10" rx="2"/>` : "";
  $("inside-map-svg").innerHTML = `<path class="im-casing" d="${d}"/><path class="im-path" d="${d}"/>${outMark}${endMark}`
    + `<circle class="im-you" cx="${you[0].toFixed(1)}" cy="${you[1].toFixed(1)}" r="4.5"/>`;
  $("inside-map-title").textContent = `In ${typeof dungeonName === "function" ? dungeonName(p.inside) : "a dungeon"}`;
  // "95 m to the way out · 208 m to 2/6 Kukri": which waypoint, always.
  const to = g.descent ? `${fmtDistance(g.rest)} to the descent toward ${label}`
    : g.short ? `${fmtDistance(g.rest)} on foot toward ${label}, then ${g.noWayIn ? NO_WAY_IN : NO_PATH}`
    : whole
    ? `${fmtDistance(g.rest)} to ${g.via.length ? (VIA_NAME[g.via[0].kind] || "the way on") : label}`
    : `${fmtDistance(g.rest)} to ${label} (the next ${fmtDistance(len)} drawn)`;
  $("inside-map-note").textContent = (g.out ? `${fmtDistance(g.out.rest)} to the way out · ` : "") + to;
  box.hidden = false;
}

// A failed build is shown as a notice; building is in the bar.
function showPathsState() {
  const st = (walk.view && walk.view.status) || {};
  setNotice("paths", st.state === "failed" ? [
    "Walking paths could not be built from your game files",
    st.error || "unknown error",
    "The map and routes still work; the next waypoint is shown as the crow flies.",
  ] : st.older?.length ? [
    `Older walking paths are used on: ${st.older.map((m) => MAP_TITLE[m]).join(", ")}`,
    "This version's paths do not fit the map in your game files, so the ways there are less exact.",
    "A mod that changes the map or a game update can cause this. Without such a mod: verify the game files in Steam, or look for a newer version of this mod.",
  ] : walk.view?.world_epoch % 2 === 1 ? [
    "Waiting for the current character’s world state",
    "Walking paths will resume once the game reports which ways are open.",
  ] : null);
}

function onPath(view) {
  const before = walk.view && walk.view.status ? walk.view.status.state : null;
  if (walk.view?.world_epoch !== view.world_epoch) {
    // Discard responses still in flight for the old character or gates.
    ++walk.legsSeq;
    walk.legsKey = "";
    walk.legs = [];
    walk.hops = [];
    legsLayer.clearLayers();
    fadeRoute(false);
    $("route-walk").hidden = true;
  }
  walk.view = view;
  showPathsState();
  // The graphs became ready: the legs can be found now.
  if (before !== (view.status && view.status.state)) walk.legsKey = "";
  updateGuide();
  drawLegs();
}

// --- travel legs (stage 60) -----------------------------------------------------------

// The travel "Best order" planned before the route's waypoint `i`, when
// its mark still fits the leg (made after the waypoint before it, as
// the server keeps it): { row, foot_m, place (the grace in the places
// list, or null), name (null when spoiler-free mode hides it: a grace
// not discovered is never named), lit }; null without one.
function travelLeg(r, i) {
  const w = r && r.waypoints[i];
  const t = w && w.travel;
  if (!t || !Number.isInteger(t.grace)) return null;
  const before = i > 0 ? r.waypoints[i - 1].id : 0;
  if ((t.after || 0) !== before) return null;
  return { row: t.grace, foot_m: t.foot_m, ...graceOf(t.grace) };
}

// The Site of Grace of the row `row` (the number the guide and the route's
// marks give): { place, name, lit }, as travelLeg says.
function graceOf(row) {
  const P = window.codexPlaces;
  const place = P && P.places.file ? P.places.file.places.find((q) => q.kind === "grace" && q.id === `g${row}`) || null : null;
  const lit = !!(place && P.places.known && place.flags && P.places.found.has(place.flags[0]));
  const name = place && place.name && lit && P.nameShown(place) ? place.name : null;
  return { place, name, lit };
}

// "Travel to Gatefront, then 120 m on foot".
function travelText(leg) {
  return `Travel to ${leg.name || "a Site of Grace"}, then ${fmtDistance(leg.foot_m)} on foot`;
}

// --- legs between waypoints (route planning) ---------------------------------------

// A point as the planning request takes it: `x,y,h,map` (the height
// empty when the point has none).
const legPoint = (w) => `${w.x.toFixed(1)},${w.y.toFixed(1)},${typeof w.h === "number" ? w.h.toFixed(1) : ""},${mapOf(w)}`;

// Where a travel leg's grace stands, as the order's server takes it: a
// grace in a dungeon at its spot in there (`inner`); null when unknown.
function graceSpot(place) {
  if (!place) return null;
  const inner = place.dungeon && Array.isArray(place.inner) ? place.inner : null;
  const [x, y, h] = inner || [place.x, place.y, place.h];
  if (!Number.isFinite(x) || !Number.isFinite(y)) return null;
  return { map: place.map || "overworld", x, y, h: Number.isFinite(h) ? h : null };
}

// The route's walks as runs of points to plan (stage 62): a leg "Best
// order" planned with travel (stage 60) starts a run of its own at its
// grace, and the hop from the waypoint before it to the grace is drawn
// by itself, not as a walk. No grace is named here.
function legRuns(r) {
  const shown = shownWaypoints(r);
  const runs = [[]], hops = [];
  shown.forEach((w, j) => {
    const leg = j > 0 ? travelLeg(r, r.waypoints.indexOf(w)) : null;
    const at = leg && graceSpot(leg.place);
    if (at) {
      const before = shown[j - 1];
      hops.push({ from: { map: mapOf(before), x: before.x, y: before.y }, to: at });
      runs.push([legPoint(at)]);
    }
    runs.at(-1).push(legPoint(w));
  });
  return { runs: runs.filter((run) => run.length > 1), hops };
}

// Violet marks the travel leg on the map.
const TRAVEL_COLOR = "#b86bff";

// A travel leg's hop on the shown map: a dashed violet line from the
// waypoint before to the grace, and a ring at the grace where the walk
// on starts.
function drawHop(hop) {
  const { from: a, to: b } = hop;
  // Across maps only the local endpoint has meaningful coordinates.
  // Keep the mark visible around the waypoint or grace, even on touch.
  if (a.map !== b.map) {
    const leaving = a.map === shownMap;
    const here = leaving ? a : b, other = leaving ? b : a;
    if (here.map !== shownMap) return;
    const label = leaving ? "Travel to" : "Arrive from";
    L.circleMarker(ll(here.x, here.y), {
      radius: 20, color: TRAVEL_COLOR, weight: 3, fillOpacity: leaving ? 0.6 : 0.15,
      interactive: false, pane: "via", className: leaving ? "travel-depart" : "travel-grace",
    }).bindTooltip(`${label} ${MAP_TITLE[other.map] || "another map"}`, {
      permanent: true, direction: leaving ? "top" : "bottom", offset: [0, leaving ? -20 : 20],
      pane: "via", className: "travel-label",
    }).addTo(legsLayer);
    return;
  }
  if (a.map !== shownMap) return;
  L.polyline([ll(a.x, a.y), ll(b.x, b.y)], {
    color: TRAVEL_COLOR, weight: 3, opacity: 0.9, dashArray: "4 8", interactive: false, pane: "walk", className: "travel-hop",
  }).addTo(legsLayer);
  L.circleMarker(ll(b.x, b.y), {
    radius: 6, color: TRAVEL_COLOR, weight: 2, fillOpacity: 0.3, interactive: false, pane: "walk", className: "travel-grace",
  }).addTo(legsLayer);
}

// The straight route line stays, faint, under the legs.
function fadeRoute(faint) {
  routeLine.setStyle({ opacity: faint ? 0.3 : 0.95 });
  routeCasing.setStyle({ opacity: faint ? 0.2 : 0.55 });
}

// Draws the legs on the shown map, and says how far the route is on foot.
function showLegs() {
  const legs = walk.legs;
  const out = $("route-walk");
  legsLayer.clearLayers();
  const here = legs.filter((leg) => leg.map === shownMap);
  fadeRoute(here.length > 0);
  for (const hop of walk.hops) drawHop(hop);
  let total = 0, straight = 0, all = 0, vias = 0;
  for (const leg of legs) {
    if (leg.found) all += leg.length_m;
    if (leg.then) { vias += 1; viaMarks(leg.then, legsLayer); }
    if (leg.map !== shownMap) continue;
    if (!leg.found) {
      if (leg.points.length > 1) crowLine(leg.points[0], leg.points[leg.points.length - 1], legsLayer);
      straight += leg.length_m;
      continue;
    }
    L.polyline(walked(leg).map((q) => ll(q[0], q[1])), {
      color: "#ff9964", weight: 3, opacity: 0.9, interactive: false, pane: "walk",
    }).addTo(legsLayer);
    if (leg.ends_short) crowLine(leg.points.at(-1), leg.goal, legsLayer);
    total += leg.length_m;
    straight += hopLength(leg);
  }
  out.hidden = !legs.length;
  out.textContent = `On foot on this map: ${fmtDistance(total)}`
    + (straight ? ` + ${fmtDistance(straight)} as the crow flies, ${NO_PATH}` : "")
    + (vias ? ` · the whole route: ${fmtDistance(all)} on foot through ${vias} ${vias > 1 ? "connections" : "connection"} between the maps` : "");
}

async function drawLegs() {
  const r = activeRoute();
  const st = (walk.view && walk.view.status) || {};
  if (!walk.legsOn || !r || st.state !== "ready" || walk.view?.world_epoch % 2 === 1) {
    ++walk.legsSeq;
    legsLayer.clearLayers();
    fadeRoute(false);
    walk.legsKey = "";
    walk.legs = [];
    walk.hops = [];
    $("route-walk").hidden = true;
    return;
  }
  const { runs, hops } = legRuns(r);
  // A moved departure can leave the walk unchanged. Publish both
  // together so a pending request never draws new hops over old legs.
  const key = runs.length || hops.length ? JSON.stringify([shownMap, runs, hops]) : "";
  if (key === walk.legsKey) { showLegs(); return; }
  walk.legsKey = key;
  const seq = ++walk.legsSeq;
  const legs = [];
  // At most 200 points a request.
  for (const points of runs) {
    for (let i = 0; i + 1 < points.length; i += 199) {
      const part = points.slice(i, i + 200).join(";");
      try {
        const res = await fetch(`/api/path/plan?map=${shownMap}&points=${encodeURIComponent(part)}`, { cache: "no-store" });
        if (res.ok) legs.push(...(await res.json()).legs);
      } catch { /* drawn without */ }
    }
  }
  if (seq !== walk.legsSeq) return;
  walk.legs = legs;
  walk.hops = hops;
  showLegs();
}

pathBox.addEventListener("change", () => {
  walk.on = pathBox.checked;
  localStorage.setItem("wayfarers-codex.paths", walk.on ? "1" : "0");
  updateGuide();
});
legsBox.addEventListener("change", () => {
  walk.legsOn = legsBox.checked;
  localStorage.setItem("wayfarers-codex.legs", walk.legsOn ? "1" : "0");
  walk.legsKey = "";
  drawLegs();
});

hooks.path.push(onPath);
hooks.shown.push(() => { drawWalk(); drawLegs(); });
// Routes changed (waypoints moved, added): plan.js redraws; the legs follow.
hooks.data.push(() => setTimeout(drawLegs, 300));

// For plan.js and scripted page tests.
window.codexWalk = { walk, guide: walkGuide, travelLeg, graceOf, travelText, draw: drawWalk, drawInside, drawLegs, crossText, REASON_TEXT, ahead, cornerPassed, cornerShortOf,
  entranceText, noteText, noteTitle, gateInfo, gateLine, closedSays, toClosed };
