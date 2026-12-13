// Wayfarer’s Codex page: the explored map. The DLL records where the
// character in the game has been, as cells of 64 m (a quarter of the
// page's grid), per character and per map (`/api/explored`, then the
// event stream's `explored`: all of it first, then the cells added). The
// map is drawn slightly darker where the character has not been; explored
// cells look as before. Switched with "Explored" in the map's layers
// control; recording and "Forget explored" are on the Position tab.
//
// Drawn as a grid layer of canvas tiles in a pane just above the map's
// tiles: a tile is darkened once and the explored cells cut out of it, so
// it stays quick on a phone; a new cell redraws only the tiles it touches.
//
// Uses `map`, `$`, `hooks`, `shownMap`, `mapInfo` from app.js and `api`,
// `enqueue`, `toast` from plan.js.
"use strict";

const explored = {
  view: null, // the last `all`: recording, character, cell_m, grid, problem
  cells: {}, // map → Uint8Array of grid × grid (1: explored)
  counts: {},
};

map.createPane("explored").style.zIndex = 250; // over the tiles (200), under the rest
map.getPane("explored").style.pointerEvents = "none";

const EXPLORED_SHADE = "rgba(10, 12, 20, 0.28)";

const ExploredLayer = L.GridLayer.extend({
  createTile(coords) {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 256;
    this._paint(canvas, coords);
    return canvas;
  },
  _paint(canvas, coords) {
    const g = canvas.getContext("2d");
    g.clearRect(0, 0, 256, 256);
    const v = explored.view;
    if (!v || !v.character) return;
    const scale = Math.pow(2, coords.z); // screen px per map px
    const span = 256 / scale; // map px covered by this tile
    const x0 = coords.x * span, y0 = coords.y * span;
    const size = mapInfo().image_px || v.grid * v.cell_m;
    // Only over the map's picture.
    const sx = (x) => Math.round((Math.min(Math.max(x, 0), size) - x0) * scale);
    const left = sx(x0), right = sx(x0 + span);
    const top = Math.round((Math.min(Math.max(y0, 0), size) - y0) * scale);
    const bottom = Math.round((Math.min(Math.max(y0 + span, 0), size) - y0) * scale);
    if (right <= left || bottom <= top) return;
    g.fillStyle = EXPLORED_SHADE;
    g.fillRect(left, top, right - left, bottom - top);
    const bits = explored.cells[shownMap];
    if (!bits) return;
    const cell = v.cell_m, grid = v.grid;
    const c0 = Math.max(0, Math.floor(x0 / cell)), c1 = Math.min(grid - 1, Math.floor((x0 + span) / cell));
    const r0 = Math.max(0, Math.floor(y0 / cell)), r1 = Math.min(grid - 1, Math.floor((y0 + span) / cell));
    // Cell edges rounded the same way on both sides: no seams.
    const edge = (m, o) => Math.round((m - o) * scale);
    for (let r = r0; r <= r1; r++) {
      const row = r * grid;
      for (let c = c0; c <= c1; c++) {
        if (!bits[row + c]) continue;
        const a = edge(c * cell, x0), b = edge(r * cell, y0);
        g.clearRect(a, b, edge((c + 1) * cell, x0) - a, edge((r + 1) * cell, y0) - b);
      }
    }
  },
  // Redraws the tiles that show any of `cells` (all of them without).
  repaint(cells) {
    const v = explored.view;
    for (const t of Object.values(this._tiles || {})) {
      const coords = t.coords;
      if (cells && v) {
        const span = 256 / Math.pow(2, coords.z);
        const x0 = coords.x * span, y0 = coords.y * span;
        const hit = cells.some((n) => {
          const cx = (n % v.grid) * v.cell_m, cy = Math.floor(n / v.grid) * v.cell_m;
          return cx < x0 + span && cx + v.cell_m > x0 && cy < y0 + span && cy + v.cell_m > y0;
        });
        if (!hit) continue;
      }
      this._paint(t.el, coords);
    }
  },
});

const exploredLayer = new ExploredLayer({ pane: "explored", tileSize: 256, minZoom: -6, maxZoom: 3, updateWhenZooming: false });
exploredLayer.addTo(map);

function exploredBits(name) {
  const v = explored.view;
  if (!explored.cells[name]) explored.cells[name] = new Uint8Array(v.grid * v.grid);
  return explored.cells[name];
}

function onExplored(msg) {
  if (msg.all) {
    explored.view = msg.all;
    explored.cells = {};
    explored.counts = {};
    for (const [name, list] of Object.entries(msg.all.maps || {})) {
      const bits = exploredBits(name);
      for (const n of list) bits[n] = 1;
      explored.counts[name] = list.length;
    }
    exploredLayer.repaint();
  } else if (msg.add && explored.view) {
    for (const [name, list] of Object.entries(msg.add)) {
      const bits = exploredBits(name);
      for (const n of list) bits[n] = 1;
      explored.counts[name] = (explored.counts[name] || 0) + list.length;
      if (name === shownMap) exploredLayer.repaint(list);
    }
  }
  renderExplored();
}

function renderExplored() {
  const v = explored.view;
  const st = $("explored-state");
  if (!v) return;
  $("explored-record").checked = !!v.recording;
  $("explored-forget").disabled = !v.character;
  if (!v.character) {
    st.textContent = v.recording
      ? "No character loaded yet: the explored map starts when you load one."
      : "Recording is off.";
  } else {
    const n = explored.counts[shownMap] || 0;
    const km2 = (n * v.cell_m * v.cell_m) / 1e6;
    st.textContent = `${v.character}: ${n} cells explored on the ${MAP_TITLE[shownMap]} map (${km2.toFixed(1)} km²)`
      + (v.recording ? "" : " · recording is off");
  }
  if (v.problem) st.textContent += ` · ${v.problem}`;
}

$("explored-record").addEventListener("change", (e) => {
  const on = e.target.checked;
  enqueue(async () => {
    const v = await api("PUT", "/api/explored", { record: on });
    onExplored({ all: v });
  });
});

// Forget asks twice: the first press arms the button for a few seconds.
$("explored-forget").addEventListener("click", (e) => {
  const b = e.currentTarget;
  if (!b.classList.contains("armed")) {
    b.classList.add("armed");
    b.textContent = `Really forget where ${explored.view && explored.view.character ? explored.view.character : "this character"} has been?`;
    clearTimeout(b.timer);
    b.timer = setTimeout(() => { b.classList.remove("armed"); b.textContent = "Forget explored"; }, 4000);
    return;
  }
  b.classList.remove("armed");
  b.textContent = "Forget explored";
  enqueue(async () => {
    const v = await api("DELETE", "/api/explored");
    onExplored({ all: v });
    toast("Forgot the explored map of this character.");
  });
});

hooks.explored.push(onExplored);
hooks.shown.push(() => { exploredLayer.repaint(); renderExplored(); });
// A map built later: its size bounds the shade.
hooks.open.push(() => setTimeout(() => exploredLayer.repaint(), 1500));

// For the page test.
window.codexExplored = { explored, layer: exploredLayer };
