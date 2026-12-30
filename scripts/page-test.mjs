// Scripted test of the route and marker page, driven like a player would:
// real mouse clicks and drags on the map, buttons, typing, a file import.
// Runs against `page-preview` (made-up walk on a 60 m circle around the
// Church of Elleh) through a headless Chromium-family browser's DevTools
// protocol, or Firefox (firefox-bridge.mjs). No dependencies.
//
//   node scripts/page-test.mjs <browser> <profile dir> <base url> <out dir> main
//   node scripts/page-test.mjs <browser> <profile dir> <base url> <out dir> persist
//   node scripts/page-test.mjs <browser> <profile dir> <base url> <out dir> lan <data dir>
//   node scripts/page-test.mjs <browser> <profile dir> <base url> <out dir> maps <place file>
//   node scripts/page-test.mjs <browser> <profile dir> <base url> <out dir> nodlc
//   node scripts/page-test.mjs <browser> <profile dir> <base url> <out dir> version
//   node scripts/page-test.mjs <browser> <profile dir> <base url> <out dir> paths
//   node scripts/page-test.mjs <browser> <profile dir> <base url> <out dir> items <picked file>
//   node scripts/page-test.mjs <browser> <profile dir> <base url> <out dir> guide <data dir>
//
// `main` starts from an empty data folder and leaves `expected.json` in the
// out dir; `persist` runs after the server restarted on the same folder and
// checks everything came back. `lan` starts with LAN access off and drives
// the PC's Devices tab and a phone: a second browser context that opens the
// page through this PC's LAN address, so the server sees a non-loopback
// peer. `maps` moves the preview's player between the overworld, the
// underground and the DLC (through the place file) and checks the map tabs,
// following the player's map, and a route across maps; `nodlc` runs with
// the DLC's map absent; `paths` runs with the preview's made-up path graph
// (a wall to walk around, an island no path reaches) and checks the walking
// path to the next waypoint, the Path toggle, the line as the crow flies when there
// is no path, and the paths between waypoints. `items` runs with the made-up item list
// page-test.sh writes (flags 101-106 near the walk, 201-203 in a cave,
// 301 in the DLC) and picks items up through the picked file: filters,
// picked shown/faded/hidden, counts, search, the popup and its wiki link,
// adding an item to the route, spoiler-free mode, names kept as text.
// `guide` drives the Guide tab (the in-game guide's settings, saved in the
// data folder's config.toml) and checks the fast travel suggestion in the
// next-waypoint bar, against the preview's made-up graces. `details` runs
// with made-up details (item facts, a boss's numbers) and places with
// regions and a dungeon: the boxes in the popups, the lists of a dungeon
// and a boss whose rows open the full details, folding, spoiler-free
// mode, a phone. `detailshots <folder>` only takes screenshots, with a
// game run's own data (page-test.sh's DETAILS_DATA). Prints one
// PASS/FAIL line per check. The LAN
// address is read at run time and never printed.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync, rmSync, writeFileSync, renameSync } from "node:fs";
import { basename, join } from "node:path";
import { launchFirefox } from "./firefox-bridge.mjs";
import { launchBrowser } from "./headless-browser.mjs";

const [browser, profile, base, outDir, phase, dataDir] = process.argv.slice(2);
if (!phase || (["lan", "maps", "items", "itemsold", "gathered", "places", "quests", "questrewards", "questshots", "questrewardshots", "travel", "placeslive", "modslive", "guide", "guidenone", "quick", "details", "detailshots", "merchants", "merchantshots", "lookup", "logbook", "dungeons", "bestorder", "queststops", "itemgates", "pad"].includes(phase) && !dataDir)) {
  console.error("usage: page-test.mjs <browser> <profile dir> <base url> <out dir> main|persist|version|lan|windows|maps|nodlc|paths|items|itemsold|places|quests|questrewards|modslive|search|guide|guidenone|quick|details|polish|detailshots|merchants|merchantshots|lookup|logbook|logbookfix|dungeons [data dir|place file|picked file|shots dir]");
  process.exit(2);
}

// The walk: centre of the circle in map pixels (m60_42_36 local
// (-40.7, 79.3)), its radius, and its direction (angle grows).
const CX = 3671.3, CY = 7216.7, R = 60;
const at = (deg) => ({
  x: CX + R * Math.cos((deg * Math.PI) / 180),
  y: CY - R * Math.sin((deg * Math.PI) / 180),
});
const FAR = { x: CX + 150, y: CY + 150 };

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
// How long a click waits for its target to be shown, uncovered and still.
const SETTLE_MS = 4000;
const PRESS_MS = 80;
// How long a page may take to open: no check of the page's, only the machine's.
const OPEN_MS = 60000;
// The page's own size in every tab, whatever the browser's window leaves it:
// a window of 1280 x 800 leaves 1280 x 657 in one browser and more in
// another. PAGE_SIZE=1280x657 looks at another one.
const [WIDTH, HEIGHT] = (process.env.PAGE_SIZE || "1280x800").split("x").map(Number);
let failures = 0;
// The tab last opened or worked in, for the picture of a failed check.
let lastPage = null;
const pictures = [];
// What a check looks at follows an event (an answer of the server, a frame
// drawn), and how long that takes depends on the machine: a condition given
// as a function is looked at again until it holds, and fails after this. (The
// preview's player is in a cave for 10 s of every 30: longer than that.)
const HOLDS_MS = 12000;
function check(name, ok, detail = "") {
  if (typeof ok === "function") return holds(ok).then(async (r) => check(name, r, typeof detail === "function" ? await detail() : detail));
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `  (${detail})` : ""}`);
  if (!ok) {
    failures++;
    pictures.push(picture(`fail-${phase}-${failures}.png`));
  }
  return ok;
}
async function holds(cond) {
  const end = Date.now() + HOLDS_MS;
  for (;;) {
    let ok = false, error = null;
    try { ok = await cond(); } catch (e) { error = e; }
    if (ok) return ok;
    if (Date.now() >= end) { if (error) throw error; return ok; }
    await sleep(50);
  }
}
// What the page showed when a check failed, next to the other pictures.
async function picture(file) {
  try {
    const r = await lastPage?.call("Page.captureScreenshot", { format: "png" });
    if (r?.result?.data) writeFileSync(join(outDir, file), Buffer.from(r.result.data, "base64"));
  } catch { /* the tab is gone */ }
}

// --- browser -----------------------------------------------------------------

// The phases share one profile and the browser is killed after each: without
// this its next start brings back the last phase's tabs, whose event streams
// take the host's six connections and leave the test's tab in the background.
try {
  const d = join(profile, "Default");
  for (const f of readdirSync(d)) {
    if (/^(Sessions|Current Session|Current Tabs|Last Session|Last Tabs|Session_\d+)$/.test(f)) {
      rmSync(join(d, f), { recursive: true, force: true });
    }
  }
} catch { /* a new profile */ }

const FIREFOX = /firefox/i.test(basename(browser));
const firefox = FIREFOX ? await launchFirefox(browser, profile) : null;
const { proc, kill } = firefox || launchBrowser(browser, profile, [
  "--headless=new", "--disable-gpu", "--no-first-run", "--disable-extensions",
  `--user-data-dir=${profile}`, "--window-size=1280,800",
  // web/update.js asks GitHub: never from a test.
  "--host-resolver-rules=MAP api.github.com 127.0.0.1:9",
  "--remote-debugging-port=0", "about:blank",
]);
let stopping = false;
const stop = (code) => { stopping = true; kill(); process.exit(code); };
// A browser that ends by itself would leave the phase without a result.
proc.on("exit", (code, signal) => {
  if (!stopping) { console.log(`FAIL  the browser ended by itself (${signal ?? code})`); stop(1); }
});
// What the browser was asked and has not answered yet: said when time is up.
const waiting = new Map();
const asked = (what, answer) => {
  const key = Symbol(what);
  waiting.set(key, { what: what.replace(/\s+/g, " ").slice(0, 160), since: Date.now() });
  return answer.finally(() => waiting.delete(key));
};
setTimeout(() => {
  const open = [...waiting.values()].map((w) => `${w.what} [${Math.round((Date.now() - w.since) / 1000)} s]`);
  console.log(`FAIL  timed out  (${open.length ? `no answer to: ${open.join("; ")}` : "nothing asked of the browser"})`);
  stop(1);
}, 600000).unref();

// The browser's tabs: DevTools' HTTP side, or the bridge to Firefox.
const port = FIREFOX ? null : await asked("the browser's port", new Promise((resolve) => {
  let buf = "";
  proc.stderr.on("data", (d) => {
    buf += d;
    const m = buf.match(/DevTools listening on ws:\/\/[^:]+:(\d+)\//);
    if (m) resolve(m[1]);
  });
}));
const devtools = (path, init) => asked(`/json/${path}`, fetch(`http://127.0.0.1:${port}/json/${path}`, init));
const browserTabs = firefox?.tabs || {
  list: async () => (await devtools("list")).json(),
  open: async (url) => (await devtools(`new?${encodeURIComponent(url)}`, { method: "PUT" })).json(),
  close: (id) => devtools(`close/${id}`),
  activate: (id) => devtools(`activate/${id}`),
  version: async () => (await devtools("version")).json(),
};

// Closes any tab of the page left open (restored all the same).
for (const t of await browserTabs.list()) {
  if (t.type === "page" && t.url.startsWith("http")) await browserTabs.close(t.id);
}

// A DevTools protocol session on a WebSocket.
async function session(url) {
  if (firefox) return firefox.session(url);
  const ws = new WebSocket(url);
  await asked("a tab's connection", new Promise((r) => ws.addEventListener("open", r, { once: true })));
  let next = 1;
  const pending = new Map();
  ws.addEventListener("message", (e) => {
    const msg = JSON.parse(e.data);
    if (msg.id && pending.has(msg.id)) {
      pending.get(msg.id)(msg);
      pending.delete(msg.id);
    }
  });
  const call = (method, params = {}) => asked(`${method} ${params.expression || ""}`, new Promise((resolve) => {
    const id = next++;
    pending.set(id, resolve);
    ws.send(JSON.stringify({ id, method, params }));
  }));
  return { ws, call };
}

// No real controller reaches a page under test: one in use on this computer
// would move the focus and the map (pad.js). The pad phase brings its own.
const NO_PADS = "if (!window.__pad) navigator.getGamepads = () => [];";

// Two frames drawn (a tab behind another draws none): two looks within one
// frame would take a sliding popup or map for a still one.
const FRAMES = `new Promise((go) => { const t = setTimeout(go, 250);
  requestAnimationFrame(() => requestAnimationFrame(() => { clearTimeout(t); go(); })); })`;
const MAP_MOVES = "!!(map._panAnim?._inProgress || map._animatingZoom)";

const OWN_SIZE = ["Emulation.setDeviceMetricsOverride", { width: WIDTH, height: HEIGHT, deviceScaleFactor: 1, mobile: false }];

async function connect(target) {
  const { ws, call } = await session(target.webSocketDebuggerUrl);
  // Without Page.enable first the script is not run in the page being opened.
  await call("Page.enable");
  await call(...OWN_SIZE);
  await call("Page.addScriptToEvaluateOnNewDocument", { source: NO_PADS });
  await call("Runtime.evaluate", { expression: NO_PADS });
  // The page lays itself out for a new width with the next frame it draws,
  // and folds its drawer then. Under load that frame comes late: whoever
  // looked at the drawer before it saw the old width's.
  const settled = async (method, params) => {
    lastPage = page;
    // "Clear" means back to the test's own size, not to the window's.
    if (method === "Emulation.clearDeviceMetricsOverride") [method, params] = OWN_SIZE;
    // A page being loaded again is the new one from here on, with all its
    // scripts: what is asked of it next must not still find the old one.
    if (method === "Page.reload") await call("Runtime.evaluate", { expression: "window.__before = true" });
    const answer = await call(method, params);
    if (method === "Page.reload") await page.waitFor(`!window.__before && document.readyState !== "loading"`, OPEN_MS);
    if (/^Emulation\.(set|clear)DeviceMetricsOverride$/.test(method)) {
      const phone = params?.width ? `${params.width <= 780}` : `matchMedia("(max-width: 780px)").matches`;
      await page.waitFor(`[${phone} ? "horizontal" : "vertical", undefined]
        .includes(document.querySelector("#panel .tabs")?.getAttribute("aria-orientation"))`);
    }
    return answer;
  };
  const page = {
    call: settled,
    ws,
    async eval(expr) {
      lastPage = page;
      const r = await call("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true });
      if (r.error) throw new Error(`${expr}: ${r.error.message}`);
      if (r.result.exceptionDetails) throw new Error(`${expr}: ${r.result.exceptionDetails.exception?.description}`);
      return r.result.result.value;
    },
    async waitFor(expr, ms = 10000) {
      const end = Date.now() + ms;
      while (Date.now() < end) {
        try { if (await page.eval(expr)) return true; } catch { /* page loading */ }
        await sleep(100);
      }
      return false;
    },
    async mouse(type, x, y, buttons = 0) {
      await call("Input.dispatchMouseEvent", {
        type, x, y, button: type === "mouseMoved" && !buttons ? "none" : "left", buttons, clickCount: 1,
      });
    },
    // Pressed as long as a person does: a control the page draws anew in
    // that time never gets the click.
    async click(x, y) {
      await page.mouse("mouseMoved", x, y);
      await page.mouse("mousePressed", x, y, 1);
      await sleep(PRESS_MS);
      await page.mouse("mouseReleased", x, y);
    },
    // Screen position of a map pixel.
    async screenOf(p) {
      return page.eval(`(() => { const c = map.latLngToContainerPoint(ll(${p.x}, ${p.y}));
        const r = map.getContainer().getBoundingClientRect();
        return { x: Math.round(r.left + c.x), y: Math.round(r.top + c.y) }; })()`);
    },
    // Where a map pixel lies on the screen; nothing of the page may lie over
    // it there (the map's own markers and lines may). Waits for the map to
    // stand still first (a popup panning into view) and gives the page the
    // time it needs to settle (a bar still fading out); what still lies over
    // the point then is a real overlap.
    async settledAt(p) {
      const probe = async () => {
        const moving = await page.eval(`${FRAMES}.then(() => ${MAP_MOVES})`);
        const s = await page.screenOf(p);
        const over = await page.eval(`(() => { const h = document.elementFromPoint(${s.x}, ${s.y});
          if (!h) return "nothing"; if (h.closest("#map") && !h.closest(".leaflet-control-container")) return null;
          return h.id || String(h.className.baseVal ?? h.className) || h.tagName; })()`);
        return { s, over, moving };
      };
      let last = null, now = await probe();
      const end = Date.now() + SETTLE_MS;
      while (Date.now() < end && (now.over || now.moving || !last || last.s.x !== now.s.x || last.s.y !== now.s.y)) {
        last = now;
        await sleep(40);
        now = await probe();
      }
      if (now.over) throw new Error(`map point ${p.x}, ${p.y} lies under ${now.over}: ${await page.eval(`(() => { const r = (e) => { const b = e.getBoundingClientRect(); return [b.left, b.top, b.right, b.bottom].map(Math.round); };
        return JSON.stringify({ at: [${now.s.x}, ${now.s.y}], map: r(map.getContainer()), bar: r(document.getElementById("hud")), says: document.getElementById("hud").innerText }); })()`)}`);
      return now.s;
    },
    // Clicks the map at a map pixel, once it has settled there.
    async clickMap(p) {
      const s = await page.settledAt(p);
      await page.click(s.x, s.y);
    },
    // Clicks an element where a person would: at its centre, after
    // scrolling it into view; it must be shown and not lie under anything
    // else there (its own label aside). It waits for that: shown, uncovered
    // and standing still (a popup fading out or panning into view, the drawer
    // folding away after a resize); an element that never gets there fails.
    async clickSel(sel) {
      const probe = () => page.eval(`${FRAMES}.then(() => { const e = document.querySelector(${JSON.stringify(sel)});
        if (!e) return null; e.scrollIntoView({ block: "nearest" }); const r = e.getBoundingClientRect();
        const x = Math.round(r.left + r.width / 2), y = Math.round(r.top + r.height / 2);
        const h = r.width ? document.elementFromPoint(x, y) : null;
        // (Or another element of the same selector: a popup fading out under its successor.)
        const ok = !!h && (h === e || e.contains(h) || (e.labels && [...e.labels].some((l) => l === h || l.contains(h)))
          || !!h.closest(${JSON.stringify(sel)}));
        return { x, y, shown: !!r.width, over: ok ? null : h ? (h.id || String(h.className.baseVal ?? h.className) || h.tagName) : "nothing",
          moving: !!e.closest(".leaflet-map-pane") && ${MAP_MOVES} }; })`);
      let last = null, s = await probe();
      const end = Date.now() + SETTLE_MS;
      while (s && Date.now() < end && (!s.shown || s.over || s.moving || !last || last.x !== s.x || last.y !== s.y)) {
        last = s;
        await sleep(40);
        s = await probe();
      }
      if (!s) throw new Error(`no element ${sel}`);
      if (!s.shown) throw new Error(`element ${sel} is not shown: ${await page.eval(`(() => {
        let e = document.querySelector(${JSON.stringify(sel)});
        while (e && getComputedStyle(e).display !== "none") e = e.parentElement;
        const d = document.readyState !== "loading" && typeof codexPlan === "object" ? codexPlan.data : null;
        return JSON.stringify({ hiddenBy: e ? e.id || e.className || e.tagName : null, width: innerWidth,
          tab: document.querySelector("[role=tab][aria-selected=true]")?.id, active: d?.active, finished: d?.finished,
          progress: d?.routes?.map((r) => r.progress) }); })()`)}`);
      if (s.over) throw new Error(`element ${sel} lies under ${s.over}`);
      await page.click(s.x, s.y);
    },
    // A waypoint row's tool (Make next, up, down, remove): behind the
    // row's "..." button (stage 40), opened first when folded.
    async wpTool(id, sel) {
      const row = `.wp-row[data-id="${id}"]`;
      if (await page.eval(`document.querySelector(${JSON.stringify(row + " .wp-tools")}).hidden`)) {
        await page.clickSel(`${row} .wp-more`);
        if (!(await page.waitFor(`!document.querySelector(${JSON.stringify(row + " .wp-tools")}).hidden`, 2000))) throw new Error(`waypoint ${id}: no tools`);
      }
      await page.clickSel(`${row} ${sel}`);
    },
    async type(sel, text) {
      await page.clickSel(sel);
      await page.eval(`document.querySelector(${JSON.stringify(sel)}).select()`);
      await call("Input.insertText", { text });
      await call("Input.dispatchKeyEvent", { type: "keyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 });
      await call("Input.dispatchKeyEvent", { type: "keyUp", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 });
    },
    data: () => page.eval(`fetch("/api/data", { cache: "no-store" }).then((r) => r.json())`),
    async idle() {
      await page.eval("codexPlan.queue");
      await sleep(150);
      await page.eval("codexPlan.queue");
    },
    // Closes the tab, not just the connection: a tab left open in front
    // would put the others in the background, where input is delayed.
    async close() {
      ws.close();
      await browserTabs.close(target.id);
    },
    activate: () => browserTabs.activate(target.id),
  };
  await call("Page.enable");
  await call("Runtime.enable");
  await call("DOM.enable");
  return page;
}

// Phones (stage 40): the drawer folded away, the map in full; at a phone's
// width the page remembers the drawer apart from a wide window's panel.
async function drawerAway(a) {
  await sleep(300);
  if (await a.eval(`!document.body.classList.contains("panel-closed")`)) await a.clickSel("#panel-toggle");
  await a.waitFor(`document.body.classList.contains("panel-closed")`, 3000);
}
// The panel open again: a click on its selected tab (the tool rail stays).
async function panelOpen(a) {
  if (await a.eval(`document.body.classList.contains("panel-closed")`)) await a.clickSel('#panel .tabs [aria-selected="true"]');
  await a.waitFor(`!document.body.classList.contains("panel-closed")`, 3000);
}

async function openPage(url) {
  const t = await browserTabs.open(url);
  const page = await connect(t);
  await page.waitFor(`document.readyState !== "loading" && typeof codexPlan === "object" && document.getElementById("status").textContent === "Tracking"`, OPEN_MS);
  if (await page.eval(`!window.__pad && /native code/.test(String(navigator.getGamepads))`)) {
    throw new Error("a real controller could reach the page under test");
  }
  await page.idle();
  return page;
}

// The tab (or window) the page itself opened, by the end of its address.
async function opened(end, ms = 10000) {
  for (const until = Date.now() + ms; Date.now() < until; await sleep(100)) {
    const t = (await browserTabs.list()).find((x) => x.type === "page" && x.url.endsWith(end));
    if (t) return t;
  }
  throw new Error(`no tab with ${end} was opened`);
}

// The page with one of its scripts arriving late, as over a slow network.
async function openLate(url, script, ms) {
  const t = await browserTabs.open("about:blank");
  const page = await connect(t);
  page.ws.addEventListener("message", async (e) => {
    const msg = JSON.parse(e.data);
    if (msg.method !== "Fetch.requestPaused") return;
    await sleep(ms);
    await page.call("Fetch.continueRequest", { requestId: msg.params.requestId });
  });
  await page.call("Fetch.enable", { patterns: [{ urlPattern: `*/${script}` }] });
  await page.call("Page.navigate", { url });
  await page.waitFor(`document.readyState !== "loading" && typeof codexPlan === "object" && document.getElementById("status").textContent === "Tracking"`, OPEN_MS);
  return page;
}

const near = (a, b, tol = 1.5) => Math.abs(a.x - b.x) <= tol && Math.abs(a.y - b.y) <= tol;
const fmtP = (p) => `${p.x.toFixed(1)}, ${p.y.toFixed(1)}`;
const route = (d) => d.routes.find((r) => r.id === d.active);
const states = (r) => r.waypoints.map((w) => {
  const s = r.progress.find((d) => d.waypoint === w.id);
  return s ? s.state[0].toUpperCase() : ".";
}).join("");
const rowCount = (page) => page.eval(`document.querySelectorAll("#waypoints li").length`);
// The next-waypoint bar (stage 40): its small heading ("Next waypoint ·
// 2/4"), its text, and the distance and direction beside it ("" when hidden),
// one line: "Next waypoint · 2/4 | Waypoint 2 · 120 m on foot | 95 m NE".
const barLine = (page) => page.eval(`[$("hud-kicker").textContent, $("hud-text").textContent,
  $("hud-range").hidden ? "" : $("hud-range").textContent].join(" | ")`);
// Resets the active route's progress (Reset shows only when there is any).
async function resetRoute(page) {
  if (await page.eval(`!$("route-reset").hidden`)) await page.clickSel("#route-reset");
  await page.idle();
  await check("route progress reset", async () => await page.waitFor(`(() => { const r = codexPlan.data.routes.find((x) => x.id === codexPlan.data.active);
    return !!r && r.progress.length <= 1 && $("route-reset").hidden === !r.progress.length; })()`, 3000));
}
// Opens the Route tab's "Route settings" (name, reach, Delete; folded
// since stage 40) as a person would, unless open.
async function routeSettings(page) {
  if (!(await page.eval(`$("route-settings").open`))) await page.clickSel("#route-settings > summary");
  await page.waitFor(`$("route-settings").open`, 2000);
}
// Clicks a box in the map's Layers box (the guidance path and the grid
// moved there in stage 40), opened first when folded.
async function inLayers(page, sel) {
  // An open popup puts the map's buttons aside (stage 40): a click on the
  // map closes it first, as a person would.
  if (await page.eval(`!!document.querySelector(".leaflet-popup")`)) { await page.eval("map.closePopup(); 0"); await sleep(300); }
  const folded = await page.eval(`$("layers-body").hidden`);
  if (folded) await page.clickSel("#layers-toggle");
  await page.clickSel(sel);
  // Folded again as it was: an open box lies over the map (and, on a low
  // window, puts the map's bottom buttons aside), remembered for later phases.
  if (folded && !(await page.eval(`$("layers-body").hidden`))) await page.clickSel("#layers-toggle");
}
// Sets the active route's reach to 5 m, in the Route tab's box as a person
// would; true when saved. The preview's player walks a 60 m circle round
// (CX, CY): with the default 30 m it reaches waypoints within 90 m of the
// centre, and a waypoint reached is no longer the next one, so a check of
// which one is next would depend on where the walk is. With 5 m nothing
// further than 65 m from the centre (or nearer than 55 m) is ever reached.
const shortReach = async (page) => {
  await page.eval(`(() => { const e = document.getElementById("route-radius"); e.value = "5";
    e.dispatchEvent(new Event("change")); })()`);
  await page.idle();
  return route(await page.data()).radius_m === 5;
};

// --- quests: the tab, the NPC markers, spoiler-free, Go here (stage 25) ------------

// Runs with the made-up quests of page-test.sh: a witch (at the church
// with flag 9101, in her tower with 9102 or 9103, and a character no flag
// switches), a wolf (in the woods with 9111 and without 9112), a hermit in
// a place no map shows (9121) and a knight in the DLC (9131). `dataDir` is
// the file with the flags that are set.
async function questsPhase() {
  const pickedFile = dataDir;
  const pick = (flags) => writeFileSync(pickedFile, `${flags.join(" ")}\n`);
  pick([9101, 9111, 9160, 9121, 9131]);
  const a = await openPage(`${base}/?zoom=1&tab=quests&spoiler=0`);
  await a.waitFor(`!!codexQuests.quests.file && codexQuests.quests.known`);
  await a.eval(`followBox.checked = false; map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
  await sleep(400);
  const CHURCH = { x: CX - 60, y: CY - 20 }, TOWER = { x: CX + 60, y: CY - 20 }, WOODS = { x: CX - 60, y: CY + 60 };
  const marks = () => a.eval(`codexQuests.layer.getLayers().map((l) => ({ x: l.getLatLng().lng, y: -l.getLatLng().lat,
    cls: l.getElement().className, title: l.options.title }))`);
  const markAt = (all, p) => all.find((m) => near(m, p, 0.2));
  const rows = (group) => a.eval(`(() => { const h = document.querySelector('.quest-group[data-group="${group}"]');
    return h ? [...h.nextElementSibling.querySelectorAll(".quest-line")].map((li) => li.dataset.quest) : []; })()`);
  const badge = (id) => text(a, `.quest-line[data-quest="${id}"] .quest-badge`);
  const has = (sel) => a.eval(`!!document.querySelector(${JSON.stringify(sel)})`);
  const count = (sel) => a.eval(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
  const openLine = async (id) => {
    if (!(await has(`.quest-line[data-quest="${id}"].open`))) await a.clickSel(`.quest-line[data-quest="${id}"] .quest-head`);
    await sleep(150);
  };
  const state = (id) => a.eval(`(() => { const l = codexQuests.quests.file.lines.find((x) => x.id === "${id}");
    const s = codexQuests.stateOf(l); return { p: s.progress, step: s.step, done: s.done, end: s.end }; })()`);
  const closePopup = async () => { await a.eval("map.closePopup(); 0"); await sleep(400); };
  const L1 = (id) => `.quest-line[data-quest="${id}"]`;

  await check("quests: Quests tab opened by ?tab=quests, list loaded", async () => (await visible(a, "#pane-quests"))
    && (await text(a, "#quests-state")) === "4 questlines: 1 in progress, 0 done, 0 failed, 3 not met.", async () => await text(a, "#quests-state"));
  await check("quests: the lines in groups by state", async () => JSON.stringify(await rows("active")) === '["wolf"]'
    && JSON.stringify(await rows("not_met")) === '["witch","hermit","knight"]' && (await rows("done")).length === 0,
    async () => `${await rows("active")} | ${await rows("not_met")}`);
  await check("quests: state and step in each row's badge", async () => (await badge("wolf")) === "In progress: step 2" && (await badge("witch")) === "Not met",
    async () => `${await badge("wolf")} | ${await badge("witch")}`);
  await check("quests: a row shows where the NPC is and the current step", async () => (await text(a, `${L1("wolf")} .quest-at`)) === "Now at Test Woods"
    && (await text(a, `${L1("wolf")} .quest-current`)) === "Fight beside the wolf.", async () => await text(a, `${L1("wolf")} .quest-summary`));
  await check("quests: a DLC line is marked", async () => (await text(a, `${L1("knight")} .quest-tag.dlc`)) === "DLC");

  // The markers: one per NPC standing on the map shown.
  let m = await marks();
  await check("quests: a marker where each NPC stands now (the church, the woods)", async () => { m = await marks(); return m.length === 2 && !!markAt(m, CHURCH) && !!markAt(m, WOODS)
    && markAt(m, CHURCH).title === "Test Witch" && markAt(m, WOODS).title === "Test Wolf"; }, () => JSON.stringify(m));
  check("quests: no marker for a character no flag switches, a place off the map or another map",
    !m.some((x) => near(x, { x: CX, y: CY + 90 }, 0.2)) && !m.some((x) => x.title === "Test Hermit" || x.title === "Shadow Knight"));
  check("quests: a marker tells the line's state", markAt(m, WOODS).cls.includes("quest-active") && markAt(m, CHURCH).cls.includes("quest-notmet"),
    `${markAt(m, WOODS).cls} | ${markAt(m, CHURCH).cls}`);

  // The steps of a line.
  await openLine("wolf");
  await check("quests: a click shows the steps: done ones ticked, the next one highlighted",
    async () => (await count(`${L1("wolf")} .quest-step`)) === 2 && (await has(`${L1("wolf")} .quest-step[data-step="1"].done`))
    && (await text(a, `${L1("wolf")} .quest-step[data-step="1"] .quest-tick`)) === "✓"
    && (await has(`${L1("wolf")} .quest-step[data-step="2"].current`)) && !(await has(`${L1("wolf")} .quest-step[data-step="2"].done`)),
    async () => await text(a, `${L1("wolf")} .quest-steps`));
  await check("quests: the NPC's place now and the wiki link",
    async () => (await text(a, `${L1("wolf")} .quest-places`)).startsWith("Test Wolf: Test Woods")
    && (await a.eval(`document.querySelector('${L1("wolf")} .quest-wiki a')?.href`)) === "https://eldenring.wiki.gg/wiki/Test_Wolf"
    && (await text(a, `${L1("wolf")} .quest-wiki a`)) === "More on the wiki",
    async () => `${await text(a, `${L1("wolf")} .quest-places`)} | ${await a.eval(`document.querySelector('${L1("wolf")} .quest-wiki a')?.href`)}`);
  await check("quests: the outcomes and how sure the line is, without spoiler-free mode", async () => (await text(a, `${L1("wolf")} .quest-ends`)).includes("The wolf went mad.")
    && (await text(a, `${L1("wolf")} .quest-sure`)) === "How sure: Made up.", async () => await text(a, `${L1("wolf")} .quest-ends`));
  // Go here for the current step: the NPC's place, with its height.
  await check("quests: the current step has Go here", async () => await has(`${L1("wolf")} .quest-step.current .quest-go .go-here`));
  await a.clickSel(`${L1("wolf")} .quest-step.current .quest-go .go-here`);
  await a.idle();
  let r = route(await a.data());
  const w = r && r.waypoints[r.next];
  check("quests: Go here makes the step's place the next waypoint, with its height", !!w && near(w, WOODS) && w.name === "Test Woods"
    && Math.abs((w.h ?? w.height ?? -1) - 61.5) < 0.01, JSON.stringify(w));
  await check("quests: the bar shows it as next", async () => (await text(a, "#hud-text")).includes("Test Woods"), async () => await text(a, "#hud-text"));

  // The marker's popup.
  await a.eval(`showTab("route"); 0`);
  await a.clickMap(WOODS);
  await check("quests: clicking an NPC opens its popup: name, state, place, next step",
    async () => await a.waitFor(`document.querySelector(".quest-popup .quest-npc-name")?.textContent === "Test Wolf"`, 3000)
    && (await text(a, ".quest-popup .quest-badge")) === "In progress: step 2" && (await text(a, ".quest-popup .quest-where")) === "Now at Test Woods"
    && (await text(a, ".quest-popup .quest-next")) === "Next: Fight beside the wolf." && (await has(".quest-popup .quest-wiki a")),
    async () => await text(a, ".quest-popup"));
  await a.clickSel(".quest-popup .quest-open");
  await sleep(300);
  await check("quests: the popup's link opens the questline in the tab", async () => (await visible(a, "#pane-quests")) && (await has(`${L1("wolf")}.open`))
    && !(await has(".quest-popup")));

  // Live: the witch is met and served; she moves to her tower.
  pick([9102, 9111, 9160, 9121, 9131, 9150, 9151]);
  await a.waitFor(`document.querySelector('${L1("witch")} .quest-badge')?.textContent === "In progress: step 3"`);
  m = await marks();
  await check("quests: flags set in the game move the line on, live", async () => (await rows("active")).includes("witch") && (await state("witch")).step === 2,
    async () => JSON.stringify(await state("witch")));
  check("quests: the NPC's marker moves with its flags (church to tower)", !markAt(m, CHURCH) && markAt(m, TOWER)?.title === "Test Witch"
    && markAt(m, TOWER).cls.includes("quest-active"), JSON.stringify(m));
  await openLine("witch");
  await check("quests: an optional step and a point of no return are marked, with the step's note",
    async () => (await text(a, `${L1("witch")} .quest-step[data-step="1"] .quest-tag`)) === "Optional"
    && (await text(a, `${L1("witch")} .quest-step.current .quest-tag.warn`)) === "Point of no return"
    && (await text(a, `${L1("witch")} .quest-step.current .quest-note`)) === "Ends the wolf's line.",
    async () => await text(a, `${L1("witch")} .quest-steps`));
  await check("quests: a step with a place of its own names it and can be shown", async () => (await text(a, `${L1("witch")} .quest-step[data-step="4"] .quest-tag.place`)) === "Test Vault"
    && (await has(`${L1("witch")} .quest-step[data-step="4"] .quest-show`)), async () => await text(a, `${L1("witch")} .quest-step[data-step="4"]`));
  await check("quests: a step without a place says so", async () => (await text(a, `${L1("witch")} .quest-step.current .quest-nospot`)) === "No map position for this step.");
  // A later step done ticks the ones before, but not an optional one.
  pick([9102, 9111, 9160, 9121, 9131, 9152]);
  await a.waitFor(`document.querySelector('${L1("witch")} .quest-badge')?.textContent === "In progress: step 4"`);
  const st = await state("witch");
  check("quests: a later step done ticks the earlier ones, not an optional one", JSON.stringify(st.done) === "[false,true,true,false]", JSON.stringify(st));

  // Spoiler-free: only NPCs met, their place and the steps up to the next.
  await a.clickSel("#quests-spoiler");
  await sleep(300);
  await check("quests: spoiler-free lists only NPCs already met", async () => JSON.stringify(await rows("active")) === '["witch","wolf"]' && (await rows("not_met")).length === 0
    && (await text(a, "#quests-note")) === "2 questlines of NPCs you have not met are hidden: spoiler-free mode.",
    async () => `${await rows("active")} | ${await rows("not_met")} | ${await text(a, "#quests-note")}`);
  pick([9102, 9111, 9160, 9121, 9131, 9150, 9151]);
  await a.waitFor(`document.querySelector('${L1("witch")} .quest-badge')?.textContent === "In progress: step 3"`);
  await openLine("witch");
  await check("quests: spoiler-free shows the steps up to the next one and hides the later ones",
    async () => (await count(`${L1("witch")} .quest-step`)) === 3 && (await text(a, `${L1("witch")} .quest-hidden`)) === "1 later step hidden: spoiler-free mode"
    && !(await text(a, `${L1("witch")} .quest-steps`)).includes("vault"), async () => await text(a, `${L1("witch")} .quest-detail`));
  await check("quests: spoiler-free hides the outcomes and the notes on how sure", async () => !(await has(`${L1("witch")} .quest-ends`))
    && !(await has(`${L1("witch")} .quest-sure`)) && !(await text(a, "#pane-quests")).includes("The witch is free."));
  await check("quests: spoiler-free keeps the NPC's place and the next step", async () => (await text(a, `${L1("witch")} .quest-places`)).startsWith("Test Witch: Test Tower")
    && (await has(`${L1("witch")} .quest-step.current`)));
  // The hermit is met in the game: he appears, with his place off the map.
  m = await marks();
  await check("quests: spoiler-free draws only the NPCs met", async () => { m = await marks(); return m.length === 2 && !!markAt(m, TOWER) && !!markAt(m, WOODS); }, () => JSON.stringify(m));
  pick([9102, 9111, 9160, 9121, 9131, 9150, 9151, 9170]);
  await a.waitFor(`!!document.querySelector('${L1("hermit")}')`);
  await check("quests: an NPC met in the game appears at once, with a place no map shows named",
    async () => (await text(a, `${L1("hermit")} .quest-at`)) === "Now at Test Hold (not on the map)" && (await badge("hermit")) === "In progress: step 2",
    async () => await text(a, L1("hermit")));
  // The other tabs' spoiler switches count too.
  await a.clickSel("#quests-spoiler");
  await sleep(200);
  await check("quests: spoiler-free off shows everything again", async () => (await rows("not_met")).includes("knight") && (await has(`${L1("witch")} .quest-ends`))
    && (await count(`${L1("witch")} .quest-step`)) === 4);
  await a.eval(`(() => { const b = $("items-spoiler"); b.checked = true; b.dispatchEvent(new Event("change")); })()`);
  await sleep(200);
  await check("quests: the Items tab's spoiler-free switch counts here too", async () => !(await rows("not_met")).includes("knight") && !(await has(`${L1("witch")} .quest-ends`)));
  await a.eval(`(() => { const b = $("items-spoiler"); b.checked = false; b.dispatchEvent(new Event("change")); })()`);
  await sleep(200);

  // The ends: done, failed, dead.
  pick([9102, 9111, 9160, 9121, 9131, 9150, 9151, 9152, 9153, 9170]);
  await a.waitFor(`document.querySelector('${L1("witch")} .quest-badge')?.textContent === "Done"`);
  await check("quests: a line whose end is reached is done, its outcome marked", async () => (await rows("done")).includes("witch")
    && (await text(a, `${L1("witch")} .quest-end.reached`)).includes("The witch is free.") && (await count(`${L1("witch")} .quest-step.done`)) === 4
    && !(await has(`${L1("witch")} .quest-step.current`)), async () => await text(a, `${L1("witch")} .quest-detail`));
  pick([9102, 9111, 9160, 9121, 9131, 9150, 9151, 9152, 9153, 9170, 9165]);
  await a.waitFor(`document.querySelector('${L1("wolf")} .quest-badge')?.textContent === "Failed"`);
  await check("quests: a failing end puts the line under failed", async () => (await rows("failed")).includes("wolf"));
  pick([9102, 9111, 9160, 9121, 9131, 9150, 9151, 9152, 9153, 9170, 9179]);
  await a.waitFor(`document.querySelector('${L1("hermit")} .quest-badge')?.textContent === "Failed"`);
  await openLine("hermit");
  await check("quests: a dead NPC fails its line", async () => (await text(a, `${L1("hermit")} .quest-dead`)) === "The NPC is dead: the questline cannot go on."
    && (await rows("active")).includes("wolf"), async () => await text(a, `${L1("hermit")} .quest-detail`));

  // The layer's switches.
  await check("quests: the layers control has the quest NPCs", async () => (await a.eval(`$("layers-npcs").checked`)) === true
    && (await text(a, 'label.layers-row:has(#layers-npcs)')).trim() === "Quest NPCs");
  await inLayers(a, "#layers-npcs");
  await sleep(200);
  await check("quests: switched off in the layers control: no markers, the tab's box follows", async () => (await marks()).length === 0
    && (await a.eval(`$("quests-show").checked`)) === false);
  await a.clickSel("#quests-show");
  await sleep(200);
  await check("quests: switched on in the tab: markers back, the layers control follows", async () => (await marks()).length === 2
    && (await a.eval(`$("layers-npcs").checked`)) === true);
  await inLayers(a, "#layers-none");
  await sleep(200);
  const off = (await marks()).length;
  await inLayers(a, "#layers-all");
  await sleep(200);
  await check("quests: Hide all and Show all switch the NPCs with the other layers", async () => off === 0 && (await marks()).length === 2);

  // The other maps, the search.
  await a.eval(`pickMap("dlc"); 0`);
  await sleep(400);
  m = await marks();
  await check("quests: an NPC of the DLC is drawn on the DLC's map", async () => { m = await marks(); return m.length === 1 && m[0].title === "Shadow Knight"; }, () => JSON.stringify(m));
  await a.eval(`pickMap("overworld"); 0`);
  await sleep(400);
  await a.eval(`(() => { const s = $("quests-search"); s.value = "herm"; s.dispatchEvent(new Event("input")); })()`);
  await check("quests: the search finds a line by its NPC's name", async () => (await count(".quest-line")) === 1 && (await has(L1("hermit"))));
  await a.eval(`(() => { const s = $("quests-search"); s.value = "nobody"; s.dispatchEvent(new Event("input")); })()`);
  await check("quests: a search without a find says so", async () => (await count(".quest-line")) === 0 && (await text(a, "#quests-note")) === "No questline with that name.");
  await a.eval(`(() => { const s = $("quests-search"); s.value = ""; s.dispatchEvent(new Event("input")); })()`);
  // "Show on map" of an NPC's place.
  await openLine("wolf");
  await a.eval(`map.setView(ll(${CX + 300}, ${CY + 300}), 1, { animate: false }); 0`);
  await a.clickSel(`${L1("wolf")} .quest-npc-show`);
  await sleep(400);
  let c = await a.eval(`({ x: map.getCenter().lng, y: -map.getCenter().lat })`);
  await check("quests: Show on map centres the map on the NPC", async () => { c = await a.eval(`({ x: map.getCenter().lng, y: -map.getCenter().lat })`); return near(c, WOODS, 2); }, () => JSON.stringify(c));

  // A phone: the tab fits, nothing wider than the panel.
  await a.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  await sleep(400);
  await a.eval(`document.body.classList.contains("panel-closed") && $("panel-toggle").click(); showTab("quests"); 0`);
  await sleep(300);
  await openLine("witch");
  // Against the panel's own box: the tab's heading reaches into its padding (stage 40).
  let fit = await a.eval(`(() => { const p = $("pane-quests"); const pr = $("panel-content").getBoundingClientRect();
    const wide = [...p.querySelectorAll("*")].filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && (r.right > pr.right + 1 || r.left < pr.left - 1); });
    return { ok: wide.length === 0 && pr.width <= 391, wide: wide.slice(0, 3).map((e) => e.className || e.tagName), w: Math.round(pr.width) }; })()`);
  await check("quests: on a phone (390 px) the tab and an open line fit the panel", async () => { fit = await a.eval(`(() => { const p = $("pane-quests"); const pr = $("panel-content").getBoundingClientRect();
    const wide = [...p.querySelectorAll("*")].filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && (r.right > pr.right + 1 || r.left < pr.left - 1); });
    return { ok: wide.length === 0 && pr.width <= 391, wide: wide.slice(0, 3).map((e) => e.className || e.tagName), w: Math.round(pr.width) }; })()`); return fit.ok; }, () => JSON.stringify(fit));
  let tap = await a.eval(`(() => { const r = document.querySelector('${L1("witch")} .quest-head').getBoundingClientRect(); return Math.round(r.height); })()`);
  await check("quests: a line's row is large enough to tap", async () => { tap = await a.eval(`(() => { const r = document.querySelector('${L1("witch")} .quest-head').getBoundingClientRect(); return Math.round(r.height); })()`); return tap >= 34; }, () => `${tap}`);
  await a.call("Emulation.clearDeviceMetricsOverride");

  // The setting is remembered; no errors.
  await a.clickSel("#quests-spoiler");
  await sleep(200);
  const b = await openPage(`${base}/?tab=quests`);
  await b.waitFor(`!!codexQuests.quests.file && codexQuests.quests.known`);
  await check("quests: spoiler-free is remembered in this browser", async () => (await b.eval(`$("quests-spoiler").checked`)) === true
    && !(await b.eval(`!!document.querySelector('.quest-line[data-quest="knight"]')`)));
  await b.clickSel("#quests-spoiler");
  check("quests: ?quest=<id> opens a line", await (async () => {
    const d = await openPage(`${base}/?tab=quests&quest=wolf&spoiler=0`);
    await d.waitFor(`!!codexQuests.quests.file`);
    const ok = await d.eval(`!!document.querySelector('.quest-line[data-quest="wolf"].open')`);
    await d.close();
    return ok;
  })());
  await b.close();
  await a.close();
}

// The questlines' rewards (stage 34), with page-test.sh's made-up
// rewards on the quests' lines and the made-up item list with its icons:
// the row under a closed line, the groups of an open one, ticks, ends
// locked by others, the details a click opens and the way back,
// spoiler-free mode, a phone.
async function questRewards() {
  const pickedFile = dataDir;
  const pick = (flags) => writeFileSync(pickedFile, `${flags.join(" ")}\n`);
  pick([9160, 9111]);
  const a = await openPage(`${base}/?zoom=1&tab=quests&spoiler=0`);
  await a.waitFor(`!!codexQuests.quests.file && codexQuests.quests.known && !!items.file && !!items.icons`);
  await a.eval(`followBox.checked = false; $("items-show").checked && $("items-show").click(); map.setView(ll(${CX}, ${CY}), 1, { animate: false });
    window.testErrors = []; addEventListener("error", (e) => testErrors.push(String(e.message))); 0`);
  await sleep(500);
  const L1 = (id) => `.quest-line[data-quest="${id}"]`;
  const has = (sel) => a.eval(`!!document.querySelector(${JSON.stringify(sel)})`);
  const count = (sel) => a.eval(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
  const chips = (sel) => a.eval(`[...document.querySelectorAll(${JSON.stringify(`${sel} .quest-reward`)})].map((b) => ({ flag: +b.dataset.flag,
    name: b.querySelector(".quest-reward-name").textContent, got: b.classList.contains("got"), locked: b.classList.contains("locked"),
    icon: b.querySelector(".item-icon")?.dataset.icon ?? null, tick: !!b.querySelector(".quest-reward-tick"), title: b.title, text: b.textContent }))`);
  const openLine = async (id) => {
    if (!(await has(`${L1(id)}.open`))) await a.clickSel(`${L1(id)} .quest-head`);
    await sleep(200);
  };
  const closeLine = async (id) => {
    if (await has(`${L1(id)}.open`)) await a.clickSel(`${L1(id)} .quest-head`);
    await sleep(200);
  };

  // A closed line: one row of chips, six and "+2 more". (The tab draws
  // the icons when the sheets are there, up to 1.5 s after they came.)
  await a.waitFor(`!!document.querySelector('${L1("witch")} .quest-rewards.closed .quest-reward .item-icon')`, 5000);
  let c = await chips(`${L1("witch")} .quest-rewards.closed`);
  await check("questrewards: a closed line has a Rewards row with the items' names", async () => (await text(a, `${L1("witch")} .quest-rewards-label`)) === "Rewards"
    && c.length === 6 && c[0].name === "Test Bell" && c[1].name === "Test Stone [1]" && c[3].name === "Test Blade +1",
    JSON.stringify(c.map((x) => x.name)));
  check("questrewards: each chip has the item's icon", c[0].icon === "229" && c[1].icon === "300" && c[3].icon === "700",
    JSON.stringify(c.map((x) => x.icon)));
  await check("questrewards: more than six: \"+2 more\" opens the line", async () => (await text(a, `${L1("witch")} .quest-rewards-more`)) === "+2 more");
  await a.clickSel(`${L1("witch")} .quest-rewards-more`);
  await sleep(200);
  await check("questrewards: ... and it does", async () => await has(`${L1("witch")}.open .quest-rewards.open`));
  await check("questrewards: a line with one reward shows it", async () => JSON.stringify((await chips(`${L1("wolf")} .quest-rewards.closed`)).map((x) => x.name)) === '["Test Seed"]');
  await check("questrewards: a line without rewards has no row", async () => !(await has(`${L1("hermit")} .quest-rewards`)));

  // An open line: groups by step, end, death and the line.
  let groups = await a.eval(`[...document.querySelectorAll('${L1("witch")} .quest-reward-group')].map((g) => ({ g: g.dataset.group,
    label: g.querySelector(".quest-reward-label").textContent, text: g.textContent }))`);
  await check("questrewards: an open line groups them by step, by outcome, on the body and by the line",
    async () => { groups = await a.eval(`[...document.querySelectorAll('${L1("witch")} .quest-reward-group')].map((g) => ({ g: g.dataset.group,
    label: g.querySelector(".quest-reward-label").textContent, text: g.textContent }))`); return JSON.stringify(groups.map((g) => g.g)) === '["s0","s1","s2","s3","e0","e1","dead","line"]'
    && groups[0].label === "Step 1" && groups[4].label === "Outcome" && groups[5].label === "If it fails"
    && groups[6].label === "If Test Witch dies" && groups[7].label === "From Test Witch"; }, () => JSON.stringify(groups.map((g) => [g.g, g.label])));
  await check("questrewards: an outcome's group names it and the outcome that locks it out",
    async () => groups[4].text.includes("The witch is free.") && (await text(a, `${L1("witch")} .quest-reward-group[data-group="e0"] .quest-reward-locks`)) === "Locked by The witch turned on you.",
    groups[4].text);
  c = await chips(`${L1("witch")} .quest-rewards.open`);
  const chip = (flag) => c.find((x) => x.flag === flag);
  check("questrewards: a bell bearing tells the stock it opens", chip(104).text.includes("+12 wares") && chip(104).title.includes("Opens 12 wares at Twin Maiden Husks"),
    chip(104).title);
  check("questrewards: a ware tells who sells it and its price", chip(9190).text.includes("shop") && chip(9190).title.includes("Sold by Test Merchant for 500 runes"),
    chip(9190).title);
  check("questrewards: the hover names every item of a reward", chip(103).title.startsWith("Test Blade, Test Arrow ×10") && chip(103).title.endsWith("Click for its details"),
    chip(103).title);
  await check("questrewards: a step's group tells the step on hover",
    async () => (await a.eval(`document.querySelector('${L1("witch")} .quest-reward-group[data-group="s3"]').title`)) === "Take the ring from the vault.");

  // Picked up: ticked, live.
  check("questrewards: nothing ticked before it is picked up", !c.some((x) => x.got || x.tick));
  pick([9160, 9111, 101, 9190]);
  await a.waitFor(`document.querySelector('${L1("witch")} .quest-reward[data-flag="101"]')?.classList.contains("got")`);
  c = await chips(`${L1("witch")} .quest-rewards.open`);
  check("questrewards: a reward picked up is ticked, live (the item list's flag)", chip(101).got && chip(101).tick && chip(101).title.endsWith("Picked up"),
    JSON.stringify(chip(101)));
  check("questrewards: a ware sold out is ticked", chip(9190).got && chip(9190).title.endsWith("Bought out"), chip(9190).title);

  // An end reached locks the other's rewards.
  pick([9160, 9111, 101, 9158]);
  await a.waitFor(`document.querySelector('${L1("witch")} .quest-reward[data-flag="104"]')?.classList.contains("locked")`);
  c = await chips(`${L1("witch")} .quest-rewards.open`);
  check("questrewards: an end reached marks the other end's rewards locked", chip(104).locked && !chip(107).locked
    && chip(104).title.endsWith("Out of reach in this playthrough"), JSON.stringify([chip(104), chip(107)].map((x) => [x.locked, x.title])));
  check("questrewards: ... and the steps not done of a failed line", chip(103).locked && !chip(101).locked);
  pick([9160, 9111, 101]);
  await a.waitFor(`!document.querySelector('${L1("witch")} .quest-reward.locked')`);

  // A click: the item's details, with the way back.
  await a.clickSel(`${L1("witch")} .quest-reward[data-flag="103"]`);
  const popOk = await a.waitFor(`!!document.querySelector(".item-popup .detail-back")`, 3000);
  await check("questrewards: a click opens the item's details (the item list's entry)", async () => popOk
    && (await text(a, ".item-popup .item-title")).includes("Test Blade") && (await text(a, ".item-popup")).includes("A blade made up for the page test."),
    async () => popOk ? await text(a, ".item-popup") : "no popup");
  await check("questrewards: ... with the way back to the line", async () => (await text(a, ".item-popup .detail-back")) === "‹ Test Witch");
  await a.clickSel(".item-popup .detail-back");
  await sleep(400);
  await check("questrewards: the way back closes the details and shows the line", async () => !(await has(".item-popup .detail-back"))
    && (await visible(a, "#pane-quests")) && (await has(`${L1("witch")}.open`)));
  // An entry with no place opens where the NPC stands, and a ware the
  // item list's shops do not hold still shows its item.
  await a.clickSel(`${L1("witch")} .quest-reward[data-flag="110"]`);
  await check("questrewards: a reward without a place opens its details too", async () => await a.waitFor(`document.querySelector(".item-popup .item-title")?.textContent.includes("Quest Seed")`, 3000));
  await a.eval("map.closePopup(); 0");
  await sleep(300);
  await a.clickSel(`${L1("witch")} .quest-reward[data-flag="9190"]`);
  await check("questrewards: a ware opens its item", async () => await a.waitFor(`document.querySelector(".item-popup .item-title")?.textContent.includes("Test Lantern")`, 3000));
  await a.eval("map.closePopup(); 0");
  await sleep(300);
  // While the map follows the player: the details stay in view (following
  // stops; the next position used to pan the map back and the popup away).
  await a.eval("followBox.checked = true; 0");
  await a.clickSel(`${L1("witch")} .quest-reward[data-flag="103"]`);
  await a.waitFor(`!!document.querySelector(".item-popup .item-title")`, 3000);
  await sleep(1500);
  let stays = await a.eval(`(() => {
    const p = document.querySelector(".item-popup");
    if (!p) return { open: false, follow: followBox.checked };
    const r = p.getBoundingClientRect(), m = map.getContainer().getBoundingClientRect();
    return { open: true, follow: followBox.checked, inView: r.right > m.left && r.left < m.right && r.bottom > m.top && r.top < m.bottom };
  })()`);
  await check("questrewards: while following the player, a reward's details stay in view (following stops)",
    async () => { stays = await a.eval(`(() => {
    const p = document.querySelector(".item-popup");
    if (!p) return { open: false, follow: followBox.checked };
    const r = p.getBoundingClientRect(), m = map.getContainer().getBoundingClientRect();
    return { open: true, follow: followBox.checked, inView: r.right > m.left && r.left < m.right && r.bottom > m.top && r.top < m.bottom };
  })()`); return stays.open && !stays.follow && stays.inView; }, () => JSON.stringify(stays));
  await a.eval("map.closePopup(); 0");
  await sleep(300);

  // Spoiler-free: the rewards of steps reached, picked up ones; a count.
  await closeLine("witch");
  pick([9160, 9111, 9150]);
  await a.clickSel("#quests-spoiler");
  await a.waitFor(`!!document.querySelector('${L1("witch")}')`);
  await sleep(300);
  c = await chips(`${L1("witch")} .quest-rewards.closed`);
  await check("questrewards: spoiler-free names only the rewards of the steps reached, and counts the rest",
    async () => JSON.stringify(c.map((x) => x.name)) === '["Test Bell","Test Stone [1]"]' && (await text(a, `${L1("witch")} .quest-rewards-hidden`)) === "+6 more rewards",
    async () => `${JSON.stringify(c.map((x) => x.name))} | ${await text(a, `${L1("witch")} .quest-rewards-hidden`)}`);
  await openLine("witch");
  await check("questrewards: spoiler-free in an open line: the groups reached, \"6 more rewards\", no locks named",
    async () => JSON.stringify(await a.eval(`[...document.querySelectorAll('${L1("witch")} .quest-reward-group')].map((g) => g.dataset.group)`)) === '["s0","s1"]'
    && (await text(a, `${L1("witch")} .quest-rewards-hidden`)) === "6 more rewards (hidden: spoiler-free mode)"
    && !(await text(a, `${L1("witch")} .quest-detail`)).includes("Boss Halberd") && !(await has(`${L1("witch")} .quest-reward-locks`)),
    async () => await text(a, `${L1("witch")} .quest-rewards.open`));
  pick([9160, 9111, 9150, 110]);
  await a.waitFor(`!!document.querySelector('${L1("witch")} .quest-reward[data-flag="110"]')`);
  await check("questrewards: spoiler-free names a reward once picked up", async () => (await text(a, `${L1("witch")} .quest-rewards-hidden`)) === "5 more rewards (hidden: spoiler-free mode)"
    && (await has(`${L1("witch")} .quest-reward[data-flag="110"].got`)));
  await a.clickSel("#quests-spoiler");
  await sleep(300);
  await check("questrewards: spoiler-free off names them all again", async () => (await count(`${L1("witch")} .quest-rewards.open .quest-reward`)) === 8);

  // A phone: the rewards fit the panel; chips are large enough to tap.
  await a.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  await sleep(400);
  await a.eval(`document.body.classList.contains("panel-closed") && $("panel-toggle").click(); showTab("quests"); 0`);
  await sleep(300);
  await openLine("witch");
  // Against the panel's own box: the tab's heading reaches into its padding (stage 40).
  let fit = await a.eval(`(() => { const p = $("pane-quests"); const pr = $("panel-content").getBoundingClientRect();
    const wide = [...p.querySelectorAll(".quest-rewards, .quest-rewards *")].filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && (r.right > pr.right + 1 || r.left < pr.left - 1); });
    const tall = Math.min(...[...p.querySelectorAll(".quest-reward")].map((e) => e.getBoundingClientRect().height));
    return { ok: wide.length === 0, wide: wide.slice(0, 3).map((e) => e.className || e.tagName), tall: Math.round(tall) }; })()`);
  await check("questrewards: on a phone (390 px) the rewards fit the panel, chips large enough to tap", async () => { fit = await a.eval(`(() => { const p = $("pane-quests"); const pr = $("panel-content").getBoundingClientRect();
    const wide = [...p.querySelectorAll(".quest-rewards, .quest-rewards *")].filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && (r.right > pr.right + 1 || r.left < pr.left - 1); });
    const tall = Math.min(...[...p.querySelectorAll(".quest-reward")].map((e) => e.getBoundingClientRect().height));
    return { ok: wide.length === 0, wide: wide.slice(0, 3).map((e) => e.className || e.tagName), tall: Math.round(tall) }; })()`); return fit.ok && fit.tall >= 32; }, () => JSON.stringify(fit));
  await a.call("Emulation.clearDeviceMetricsOverride");
  let errors = await a.eval("testErrors");
  await check("questrewards: no script errors", async () => { errors = await a.eval("testErrors"); return errors.length === 0; }, () => JSON.stringify(errors));
  await a.close();
}

// Screenshots of the Quests tab with the quests a game run built
// (QUESTS_DATA of page-test.sh; nothing of it is in the repo). `dataDir`
// is the folder the JPEGs go to, with captions.txt.
async function questShots() {
  const captions = [];
  const jpeg = async (page, name, caption) => {
    await sleep(700);
    const r = await page.call("Page.captureScreenshot", { format: "jpeg", quality: 85 });
    writeFileSync(join(dataDir, name), Buffer.from(r.result.data, "base64"));
    captions.push(`${name}\t${caption}`);
    writeFileSync(join(dataDir, "captions.txt"), `${captions.join("\n")}\n`);
  };
  const a = await openPage(`${base}/?zoom=0&tab=quests&spoiler=0`);
  await a.waitFor(`!!codexQuests.quests.file && codexQuests.quests.known`, 20000);
  await a.call("Emulation.setDeviceMetricsOverride", { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
  await a.eval(`localStorage.setItem("wayfarers-codex.panel", "open"); $("items-show").checked && $("items-show").click();
    followBox.checked = false; map.invalidateSize(); map.setView(ll(${CX}, ${CY - 30}), 0, { animate: false }); 0`);
  await sleep(1200);
  const open = async (id) => { await a.eval(`codexQuests.openLine(${JSON.stringify(id)}); 0`); await sleep(300); };
  // Scrolls the panel only: scrollIntoView would move the whole page too.
  const scroll = (sel, end = false) => a.eval(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) return 0;
    let c = e.parentElement;
    while (c && !(/auto|scroll/.test(getComputedStyle(c).overflowY) && c.scrollHeight > c.clientHeight)) c = c.parentElement;
    if (c) { const r = e.getBoundingClientRect(), cr = c.getBoundingClientRect(); c.scrollTop += ${end} ? r.bottom - cr.bottom : r.top - cr.top; }
    scrollTo(0, 0); return 0; })()`);
  await jpeg(a, "quests-tab.jpg", "The Quests tab: the questlines in groups (in progress, not met, done, failed), each with its state, the NPC's place now and the current step; the NPCs' markers on the map");
  await open("ranni");
  await scroll('.quest-line[data-quest="ranni"]');
  await jpeg(a, "quests-ranni-steps.jpg", "A questline opened (Ranni): where she is now, the steps with the done ones ticked and the next one highlighted with Go here, points of no return marked");
  await scroll(".quest-ends", true);
  await jpeg(a, "quests-ranni-outcomes.jpg", "The end of the same line: the later steps, the outcomes, how sure the line is, and the link to the wiki");
  // An NPC's marker and its popup.
  const mark = await a.eval(`(() => { const m = codexQuests.markers().find((x) => x.line.id === "ranni") || codexQuests.markers()[0]; if (!m) return null;
    map.setView(ll(m.place.x, m.place.y), 1, { animate: false }); return { x: m.place.x, y: m.place.y, name: m.npc.name }; })()`);
  if (mark) {
    await sleep(900);
    await a.clickMap(mark);
    await a.waitFor(`!!document.querySelector(".quest-popup .quest-npc-name")`, 3000);
    await jpeg(a, "quests-npc-popup.jpg", `An NPC's marker clicked on the map (${mark.name}): the state, where the NPC is now, the next step, Go here and Add to route`);
    await a.clickSel(".quest-popup .go-here");
    await a.idle();
    await jpeg(a, "quests-go-here.jpg", "After Go here: the NPC's place is the next waypoint of the route, shown in the bar over the map");
  }
  await a.eval(`map.closePopup(); map.setView(ll(${CX}, ${CY - 30}), -1, { animate: false }); 0`);
  await a.clickSel("#quests-spoiler");
  await a.eval(`codexQuests.quests.open = null; document.querySelector("#panel .panel-content").scrollTop = 0; 0`);
  await open("blaidd");
  await scroll("#quests-state");
  await jpeg(a, "quests-spoiler-free.jpg", "Spoiler-free mode: only the NPCs already met, with their place and the steps up to the next one; later steps, outcomes and NPCs not met are hidden");
  await a.clickSel("#quests-spoiler");
  await a.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  await sleep(500);
  await a.eval(`document.body.classList.contains("panel-closed") && $("panel-toggle").click(); 0`);
  await open("sellen");
  await scroll('.quest-line[data-quest="sellen"]');
  await jpeg(a, "quests-phone-390.jpg", "On a phone (390 px wide): a questline opened in the panel");
  await a.close();
}

// Screenshots of the questlines' rewards (stage 34) with real data
// (QUESTS_DATA with the item list, icons and details); `dataDir` is the
// folder the JPEGs go to, with captions.txt.
async function questRewardShots() {
  const captions = [];
  const jpeg = async (page, name, caption) => {
    await sleep(800);
    const r = await page.call("Page.captureScreenshot", { format: "jpeg", quality: 85 });
    writeFileSync(join(dataDir, name), Buffer.from(r.result.data, "base64"));
    captions.push(`${name}\t${caption}`);
    writeFileSync(join(dataDir, "captions.txt"), `${captions.join("\n")}\n`);
  };
  const a = await openPage(`${base}/?zoom=0&tab=quests&spoiler=0`);
  await a.waitFor(`!!codexQuests.quests.file && codexQuests.quests.known && !!items.file && !!items.icons`, 30000);
  await a.call("Emulation.setDeviceMetricsOverride", { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
  await a.eval(`localStorage.setItem("wayfarers-codex.panel", "open"); $("items-show").checked && $("items-show").click();
    followBox.checked = false; map.invalidateSize(); map.setView(ll(${CX}, ${CY - 30}), 0, { animate: false }); 0`);
  await sleep(1500);
  const open = async (id) => { await a.eval(`codexQuests.openLine(${JSON.stringify(id)}); 0`); await sleep(400); };
  const scroll = (sel, end = false) => a.eval(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) return 0;
    let c = e.parentElement;
    while (c && !(/auto|scroll/.test(getComputedStyle(c).overflowY) && c.scrollHeight > c.clientHeight)) c = c.parentElement;
    if (c) { const r = e.getBoundingClientRect(), cr = c.getBoundingClientRect(); c.scrollTop += ${end} ? r.bottom - cr.bottom : r.top - cr.top; }
    scrollTo(0, 0); return 0; })()`);
  await scroll(".quest-group");
  await jpeg(a, "rewards-list.jpg", "The Quests tab: under each questline a Rewards row with the items' icons and names (six, then \"+N more\"); ticked ones are picked up");
  await open("ranni");
  await scroll('.quest-line[data-quest="ranni"] .quest-rewards-head');
  await jpeg(a, "rewards-ranni.jpg", "Ranni's line opened: the rewards by step (Renna's gifts ticked, the blade, the statue, the doll, the key, the Dark Moon Ring, Astel's remembrance, the Dark Moon Greatsword)");
  await open("sellen");
  await scroll('.quest-line[data-quest="sellen"] .quest-reward-group[data-group^="e"]');
  await jpeg(a, "rewards-sellen-endings.jpg", "Sellen's two endings: what each gives, each marked \"Locked by\" the other (the gold sign: the Kris and the masters' attire; the red sign: her bell bearing, with the stock it opens at the Twin Maiden Husks)");
  await open("millicent");
  await scroll('.quest-line[data-quest="millicent"] .quest-rewards-head');
  await jpeg(a, "rewards-millicent.jpg", "Millicent's outcomes: helping her (the insignia, the needles, the stone by the flower) or killing her as her challenger (her prosthesis); Gowry's Pest Threads as shop stock the line unlocks");
  // A click on a reward: the item's details.
  await open("blaidd");
  await scroll('.quest-line[data-quest="blaidd"] .quest-rewards-head');
  const flag = await a.eval(`(() => { const b = [...document.querySelectorAll('.quest-line[data-quest="blaidd"] .quest-reward')].pop(); if (!b) return null; b.click(); return b.dataset.flag; })()`);
  await a.waitFor(`!!document.querySelector(".item-popup .detail-back")`, 5000);
  await jpeg(a, "rewards-details.jpg", `A reward clicked (Blaidd's armour, flag ${flag}): the item's details as in the Items tab, with the way back to the questline`);
  await a.eval("map.closePopup(); 0");
  await sleep(300);
  // Spoiler-free.
  await a.clickSel("#quests-spoiler");
  await sleep(400);
  await open("ranni");
  await scroll('.quest-line[data-quest="ranni"] .quest-rewards-head');
  await jpeg(a, "rewards-spoiler-free.jpg", "Spoiler-free mode: only the rewards of the steps reached (and those picked up) are named; the rest are counted (\"N more rewards\")");
  await a.clickSel("#quests-spoiler");
  // A phone.
  await a.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  await sleep(600);
  await a.eval(`document.body.classList.contains("panel-closed") && $("panel-toggle").click();
    $("layers-toggle") && $("layers-toggle").getAttribute("aria-expanded") === "true" && $("layers-toggle").click(); 0`);
  await open("sellen");
  await scroll('.quest-line[data-quest="sellen"] .quest-reward-group[data-group^="e"]');
  await jpeg(a, "rewards-phone-390.jpg", "On a phone (390 px wide): Sellen's endings with what each gives and the one that locks it out");
  await a.eval(`codexQuests.quests.open = null; showTab("quests"); 0`);
  await sleep(300);
  await scroll('.quest-line[data-quest="ranni"] .quest-rewards');
  await jpeg(a, "rewards-phone-list-390.jpg", "On a phone (390 px wide): the list with each line's Rewards row");
  await a.close();
}

// --- places: the layer, the tab, counts, search and jump, spoiler-free ------------

// Travel to a grace (stage 55): the popup's button on a lit grace only,
// two presses, the game's refusal, the setting. `dataDir`: the made-up
// game's folder (refuse.txt, asked.txt).
async function travelPhase() {
  const refuse = (word) => writeFileSync(`${dataDir}/refuse.txt`, `${word}\n`);
  const asked = () => { try { return readFileSync(`${dataDir}/asked.txt`, "utf8").trim().split("\n").filter(Boolean); } catch { return []; } };
  refuse("");
  const a = await openPage(`${base}/?zoom=1&tab=places`);
  await a.waitFor(`codexPlaces.places.file && codexPlaces.places.known && window.codexTravel && codexTravel.view()`);
  await a.eval(`followBox.checked = false; map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
  await sleep(300);
  const openGrace = async (id) => {
    await a.eval(`codexPlaces.open(codexPlaces.places.file.places.find((p) => p.id === ${JSON.stringify(id)})); 0`);
    await sleep(700);
  };
  const row = () => a.eval(`(() => { const r = document.querySelector(".place-popup .travel-row"); if (!r) return null;
    const b = r.querySelector("button"), w = r.querySelector(".travel-why");
    return { hidden: r.hidden, text: b.textContent, disabled: b.disabled, why: w.hidden ? "" : w.textContent, tab: b.tabIndex }; })()`);
  const press = () => a.eval(`document.querySelector(".place-popup .travel-row button").click(); 0`);
  const toastText = () => a.eval(`$("toast").hidden ? "" : $("toast").textContent`);

  await check("travel: the view says offered, possible, button shown", async () => await a.eval(`(() => { const v = codexTravel.view();
    return v.offered === true && v.can === true && v.button === true; })()`), async () => JSON.stringify(await a.eval("codexTravel.view()")));
  await openGrace("g2");
  await check("travel: an unlit grace has no Travel here", async () => (await row()) === null, async () => JSON.stringify(await row()));
  await openGrace("p1");
  await check("travel: a place that is no grace has none", async () => (await row()) === null);
  await openGrace("g1");
  let r = await row();
  await check("travel: a lit grace has Travel here, enabled, reachable by keyboard", async () => { r = await row(); return r && !r.hidden && r.text === "Travel here" && !r.disabled && r.tab === 0 && r.why === ""; },
    () => JSON.stringify(r));
  let order = await a.eval(`(() => { const b = [...document.querySelectorAll(".place-popup button")].map((x) => x.className);
    return b; })()`);
  await check("travel: the button comes after Go here and Add to route", async () => { order = await a.eval(`(() => { const b = [...document.querySelectorAll(".place-popup button")].map((x) => x.className);
    return b; })()`); return order.indexOf("travel-here") > order.findIndex((c) => c.includes("place-add")); },
    () => JSON.stringify(order));
  await press();
  await sleep(200);
  r = await row();
  await check("travel: the first press asks (nothing travels yet)", async () => { r = await row(); return r.text === "Travel to Test Grace?" && asked().length === 0 && r.why.startsWith("Press again"); },
    () => `${JSON.stringify(r)} asked ${asked()}`);
  await press();
  await a.waitFor(`!document.querySelector(".place-popup .travel-row")`);
  await check("travel: the second press travels: the game is asked for the grace's flag", () => asked().join(",") === "9001", () => asked().join(","));
  await check("travel: the popup closes, a toast says so, the page follows the character",
    async () => (await toastText()) === "Travelling to Test Grace." && (await a.eval("followBox.checked")) === true, async () => await toastText());

  // The game says no: the button is disabled with the reason.
  refuse("fighting");
  await openGrace("g1");
  await a.waitFor(`document.querySelector(".place-popup .travel-row button")?.disabled === true`);
  r = await row();
  await check("travel: while enemies are near the button is disabled with the reason", async () => { r = await row(); return r.disabled
    && r.why === "You can't travel while enemies are near (a health bar is shown)"; }, () => JSON.stringify(r));
  refuse("Cannot travel to a site of grace from this location");
  await a.waitFor(`document.querySelector(".place-popup .travel-why")?.textContent.startsWith("Cannot travel to a site of grace from this location")`);
  r = await row();
  await check("travel: the game's own sentence is shown", async () => { r = await row(); return r.disabled && r.why.startsWith("Cannot travel to a site of grace from this location ("); }, () => r.why);
  refuse("");
  await a.waitFor(`document.querySelector(".place-popup .travel-row button")?.disabled === false`);
  r = await row();
  await check("travel: possible again: enabled, no reason", async () => { r = await row(); return !r.disabled && r.why === ""; }, () => JSON.stringify(r));
  // Refused between the two presses: the answer is shown, nothing travels.
  await press();
  await sleep(100);
  refuse("menu");
  await press();
  await sleep(600);
  await check("travel: refused at the press: the reason as a toast, not travelled", async () => (await toastText()).startsWith("Close the game's menu first")
    && asked().length === 1, async () => `${await toastText()} | asked ${asked()}`);
  refuse("");

  // The setting hides the button, and is kept.
  await check("travel: the setting is on by default", async () => (await a.eval(`$("travel-button").checked && !$("travel-button").disabled`)) === true
    && (await a.eval(`$("travel-note").hidden`)) === true);
  await a.eval(`(() => { const b = $("travel-button"); b.checked = false; b.dispatchEvent(new Event("change")); })()`);
  await a.waitFor(`codexTravel.view().button === false`);
  await openGrace("g1");
  await check("travel: with the setting off a lit grace has no Travel here", async () => (await row()) === null, async () => JSON.stringify(await row()));
  const b = await openPage(`${base}/?zoom=1&tab=places`);
  await b.waitFor(`window.codexTravel && codexTravel.view()`);
  await check("travel: the setting is kept for the next visit", async () => (await b.eval(`$("travel-button").checked`)) === false);
  await b.eval(`(() => { const x = $("travel-button"); x.checked = true; x.dispatchEvent(new Event("change")); })()`);
  await b.waitFor(`codexTravel.view().button === true`);
  await b.waitFor(`codexPlaces.places.file && codexPlaces.places.known`);
  await b.eval(`codexPlaces.open(codexPlaces.places.file.places.find((p) => p.id === "g1")); 0`);
  await b.waitFor(`document.querySelector(".place-popup .travel-row") && !document.querySelector(".place-popup .travel-row").hidden`);
  check("travel: switched on again: the button is back", true);

  // Stage 60: a route's travel leg offers the same "Travel here" for its
  // grace when lit and discovered; an unlit one is not named and says why.
  const post = (path, body) => b.eval(`fetch(${JSON.stringify(path)}, { method: "POST",
    headers: { "Content-Type": "application/json" }, body: ${JSON.stringify(JSON.stringify(body))} }).then((r) => r.json())`);
  const legRoute = async (name, grace) => {
    const r = await post("/api/routes", { name, waypoints: [{ name: "Far", x: CX + 300, y: CY, travel: { grace, foot_m: 120, after: 0 } }] });
    await post("/api/active", { route: r.id });
    await b.waitFor(`activeRoute()?.name === ${JSON.stringify(name)} && !!document.querySelector(".wp-travel-leg")`, 8000);
    await b.idle();
    await sleep(1000); // (the new route's own redraws are over)
  };
  await b.eval(`map.closePopup(); showTab("route"); 0`);
  const clickLeg = async () => { await b.clickSel(".wp-travel-leg"); await sleep(300); };
  const legRow = () => b.eval(`(() => { const r = document.querySelector(".wp-travel .travel-row"); if (!r) return null;
    return { hidden: r.hidden, text: r.querySelector("button").textContent, disabled: r.querySelector("button").disabled }; })()`);
  await legRoute("By travel", 1);
  await clickLeg();
  const leg = await text(b, ".wp-travel-leg");
  r = await legRow();
  await check("travel: a travel leg's click offers Travel here for a lit, discovered grace", async () => { r = await legRow(); return leg === "Travel to Test Grace, then 120 m on foot"
    && r && !r.hidden && r.text === "Travel here" && !r.disabled; }, () => `${leg} ${JSON.stringify(r)}`);
  const pressLeg = () => b.eval(`document.querySelector(".wp-travel .travel-row button").click(); 0`);
  await pressLeg();
  await sleep(200);
  await pressLeg();
  await b.waitFor(`!$("toast").hidden && $("toast").textContent.startsWith("Travelling")`, 5000);
  await check("travel: two presses on the leg's button travel to its grace", () => asked().join(",") === "9001,9001", () => asked().join(","));
  await legRoute("By an unlit grace", 2);
  await clickLeg();
  const unlit = await text(b, ".wp-travel-leg");
  const why = await b.eval(`$("toast").textContent`);
  await check("travel: an unlit grace's leg is unnamed and offers nothing", async () => unlit === "Travel to a Site of Grace, then 120 m on foot"
    && (await legRow()) === null && why === "Travel is possible once the Site of Grace is lit in the game.", `${unlit} | ${why}`);
  // The bar from the server's own target (one of the preview's made-up
  // graces, 100 m from the waypoint and far from the player): the travel
  // leads.
  const warp = await post("/api/routes", { name: "Warp bar", waypoints: [{ name: "South", x: 4072, y: 8479, travel: { grace: 61433100, foot_m: 120, after: 0 } }] });
  await post("/api/active", { route: warp.id });
  const led = await b.waitFor(`$("hud-text").textContent === "South · travel to Preview grace south, then 120 m on foot"`, 8000);
  check("travel: the bar leads with the route's travel before the warp", led, `${await text(b, "#hud-text")} | ${await text(b, "#hud-ft")}`);
  await b.call("Page.captureScreenshot", { format: "png" }).then((s) =>
    writeFileSync(join(outDir, "page-travel.png"), Buffer.from(s.result.data, "base64")));
  await travelHints(b, { post, asked, refuse });
  await a.close();
  await b.close();
}

// The travel hint as a button (finding 44): in the bar and in the next
// stop's row, with the same two presses as a grace's popup.
async function travelHints(b, { post, asked, refuse }) {
  const pick = (flags) => writeFileSync(`${dataDir}-picked.txt`, `${flags.join(" ")}\n`);
  const LIT = [9001, 9003, 9008, 9101, 9102];
  const BAR = "#hud-ft button", ROW = ".wp-row .wp-travel-hint";
  const HINT = "Fast travel to Preview grace south (35 m from it)";
  const isText = (sel, want) => b.waitFor(`document.querySelector(${JSON.stringify(sel)})?.textContent === ${JSON.stringify(want)}`, 8000);
  const gone = (sel) => b.waitFor(`!document.querySelector(${JSON.stringify(sel)})`, 8000);
  const there = (sel) => b.waitFor(`!!document.querySelector(${JSON.stringify(sel)})?.checkVisibility()`, 8000);
  const enabled = (sel) => b.waitFor(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); return !!e && e.checkVisibility() && !e.disabled; })()`, 5000);
  const last = () => asked().at(-1);
  const OFFER = "#hud-offer .travel-here", ROWOFFER = ".wp-hint .travel-here";
  const enter = async () => {
    for (const type of ["keyDown", "keyUp"]) await b.call("Input.dispatchKeyEvent", { type, key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: type === "keyDown" ? "\r" : undefined });
    await sleep(150);
  };
  const shots = process.env.TRAVEL_SHOTS || "";
  const shoot = async (name) => {
    if (!shots) return;
    await sleep(250);
    const r = await b.call("Page.captureScreenshot", { format: "png" });
    writeFileSync(join(shots, name), Buffer.from(r.result.data, "base64"));
  };

  // The route's own travel leads the bar: its hint is a button too.
  await check("hint: the route's own travel has a button in the bar", async () => await isText(BAR, "Travel to Preview grace south"), async () => await text(b, "#hud-ft"));
  await check("hint: a row with a Best order travel gets no second one", async () => await b.eval(`document.querySelectorAll(".wp-travel").length === 1
    && !document.querySelector(".wp-travel-hint")`));
  let n = asked().length;
  if (await there(BAR)) {
    await b.clickSel(BAR);
    if (await enabled(OFFER)) { await b.clickSel(OFFER); await b.clickSel(OFFER); await sleep(400); }
  }
  await check("hint: ... two presses there travel to its grace", () => asked().length === n + 1 && last() === "9101", () => asked().join(","));

  // The guide's suggestion for a far stop; the second stop's is another.
  const farRoute = await post("/api/routes", { name: "Far hint", waypoints: [{ name: "Castle gate", x: 4100, y: 8600 },
    { name: "Shadow gate", x: 4500, y: 5900, map: "dlc" }, { name: "Church", x: 3700, y: 7480 }] });
  await b.eval(`showTab("route"); 0`);
  await post("/api/active", { route: farRoute.id });
  await check("hint: the bar's suggestion is a button, reached by keyboard", async () => await isText(BAR, HINT)
    && await b.eval(`(() => { const e = document.querySelector(${JSON.stringify(BAR)}); return e.type === "button" && e.tabIndex === 0
      && e.getAttribute("aria-expanded") === "false"; })()`), async () => await text(b, "#hud-ft"));
  await check("hint: the next stop's row has it as a button, the others none", async () => await isText(ROW, HINT)
    && await b.eval(`document.querySelectorAll(".wp-hint").length === 1 && document.querySelector(".wp-hint").closest(".wp-row").matches(".wp-row-next")`));
  await shoot("desktop-closed.png");

  // The bar: open, armed, through redraws.
  n = asked().length;
  if (await there(BAR)) await b.clickSel(BAR);
  await check("hint: a click in the bar offers Travel here", async () => await enabled(OFFER) && (await text(b, OFFER)) === "Travel here"
    && await b.eval(`document.querySelector(${JSON.stringify(BAR)}).getAttribute("aria-expanded") === "true"`));
  await shoot("desktop-open.png");
  await b.eval(`window.__offer = document.querySelector(${JSON.stringify(OFFER)}); window.__offer?.focus();
    window.__ups = 0; window.__was = updates; // (the page sets its own count back every second)
    window.__count = setInterval(() => { if (updates !== window.__was) { window.__ups++; window.__was = updates; } }, 20); 0`);
  await b.waitFor(`window.__ups >= 5`, 8000);
  await check("hint: the open offer survives position updates and keeps the focus", async () => await b.eval(`clearInterval(window.__count), window.__ups >= 5 && !!window.__offer
    && window.__offer === document.querySelector(${JSON.stringify(OFFER)}) && document.activeElement === window.__offer`));
  await enter();
  await check("hint: the first press asks, nothing travels", async () => (await text(b, OFFER)) === "Travel to Preview grace south?" && asked().length === n,
    async () => await text(b, OFFER));
  await shoot("desktop-armed.png");
  await enter();
  await sleep(500);
  await check("hint: the second press travels to the hint's grace", () => asked().length === n + 1 && last() === "9101", () => asked().join(","));
  await check("hint: the offer goes when the travel started, the focus is on the hint", async () => await gone(OFFER)
    && await b.eval(`document.activeElement?.matches(${JSON.stringify(BAR)}) && document.activeElement.getAttribute("aria-expanded") === "false"`));

  // The row's button; one live offer at a time.
  if (await there(BAR)) await b.clickSel(BAR);
  await enabled(OFFER);
  if (await there(OFFER)) await b.clickSel(OFFER); // armed
  if (await there(ROW)) await b.clickSel(ROW);
  await check("hint: the row's offer takes the bar's away, and is not armed", async () => await enabled(ROWOFFER)
    && await b.eval(`document.querySelectorAll(".travel-row").length === 1`) && (await text(b, ROWOFFER)) === "Travel here");
  // The list drawn anew, and a stop's tools opened: the offer stays.
  await b.eval(`window.__offer = document.querySelector(${JSON.stringify(ROWOFFER)}); window.__offer?.focus(); render(); 0`);
  await check("hint: the row's offer and its focus survive the list drawn anew", async () => await b.eval(`!!window.__offer && window.__offer.isConnected
    && document.activeElement === window.__offer && !!window.__offer.closest(".wp-row-next")`));
  await b.eval(`document.querySelector(".wp-row-next .wp-more").click(); 0`);
  n = asked().length;
  if (await enabled(ROWOFFER)) { await b.clickSel(ROWOFFER); await b.clickSel(ROWOFFER); await sleep(500); }
  await check("hint: the row's button travels to the right grace after two presses", () => asked().length === n + 1 && last() === "9101", () => asked().join(","));

  // The game says no.
  refuse("fighting");
  if (await there(BAR)) await b.clickSel(BAR);
  await check("hint: the game's reason when it says no", async () => await b.waitFor(`document.querySelector(${JSON.stringify(OFFER)})?.disabled
    && document.querySelector("#hud-offer .travel-why").textContent.startsWith("You can't travel while enemies are near")`, 5000));
  refuse("");
  await enabled(OFFER);
  await b.eval(`document.querySelector(${JSON.stringify(OFFER)})?.focus(); 0`);
  refuse("fighting");
  await b.waitFor(`document.querySelector(${JSON.stringify(OFFER)})?.disabled`, 5000);
  await sleep(300);
  refuse("");
  await enabled(OFFER);
  await check("hint: possible again: the offer has the focus it had", async () => await b.eval(`!!document.activeElement?.matches(${JSON.stringify(OFFER)})`));

  // Another stop, another grace: the offer goes, the button follows; the
  // open tools of a row stay as they are when only the hint changes.
  await post(`/api/routes/${farRoute.id}/progress`, { action: "set_next", waypoint: farRoute.waypoints[1].id });
  await check("hint: another grace: the open offer goes, bar and row name the new one", async () => await b.waitFor(`/^Fast travel to Preview grace shadow/
    .test(document.querySelector(${JSON.stringify(BAR)})?.textContent) && !document.querySelector(".travel-row")
    && document.querySelector(${JSON.stringify(ROW)})?.closest(".wp-row").dataset.id === "${farRoute.waypoints[1].id}"`, 8000), async () => await text(b, "#hud-ft"));

  // Unlit in the game: never offered.
  pick([9001, 9003, 9008, 9101]);
  await check("hint: a grace that is not lit is text, no button", async () => await gone(BAR) && await gone(ROW)
    && /^Fast travel to Preview grace shadow/.test(await text(b, "#hud-ft")), async () => await text(b, "#hud-ft"));
  pick(LIT);
  await check("hint: lit again: the buttons are back", async () => await there(BAR) && await there(ROW));

  // Switched off in the Places tab, with an offer open.
  const button = (on) => b.eval(`(() => { const x = $("travel-button"); x.checked = ${on}; x.dispatchEvent(new Event("change")); })()`);
  if (await there(BAR)) await b.clickSel(BAR);
  await button(false);
  await check("hint: travel switched off: plain text, no button, no offer", async () => await gone(BAR) && await gone(ROW) && await gone(".travel-row")
    && await b.eval(`!$("hud-ft").hidden`) && /^Fast travel to Preview grace shadow/.test(await text(b, "#hud-ft")), async () => await text(b, "#hud-ft"));
  // An answer from before the switch that arrives after it changes nothing.
  await button(true);
  await there(BAR);
  await b.eval(`(() => { const f = window.fetch; window.fetch = async (u, o) => { const r = await f(u, o);
    if (!/\\/api\\/travel$/.test(String(u)) || (o?.method || "GET") !== "GET" || window.__late) return r;
    await new Promise((go) => { window.__late = go; }); window.fetch = f; return r; }; codexTravel.read(); })(); 0`);
  const held = await b.waitFor("!!window.__late", 5000);
  await button(false);
  const off = await gone(BAR);
  await b.eval("__late(); 0");
  await sleep(500);
  check("hint: ... and an older answer that comes late does not switch it on", held && off && await b.eval(`!document.querySelector("${BAR}") && !$("travel-button").checked`));
  await button(true);
  await check("hint: switched on again: buttons", async () => await there(BAR) && await there(ROW));

  // The guide's hint goes and comes: the list follows without being drawn
  // anew, so the row, its open tools and the focus stay.
  await post(`/api/routes/${farRoute.id}/progress`, { action: "set_next", waypoint: farRoute.waypoints[0].id });
  await isText(ROW, HINT);
  await b.idle();
  await sleep(1000); // (the changed route's own redraws are over)
  await b.eval(`window.__row = document.querySelector(".wp-row-next"); if (window.__row.querySelector(".wp-tools").hidden) window.__row.querySelector(".wp-more").click();
    window.__row.querySelector(".wp-down").focus(); 0`);
  const kept = () => b.eval(`window.__row.isConnected && !window.__row.querySelector(".wp-tools").hidden
    && document.activeElement === window.__row.querySelector(".wp-down")`);
  const setFar = (m) => b.eval(`$("guide-far").value = "${m}"; saveGuide(); 0`);
  await setFar(5000);
  await check("hint: the guide's hint goes: no button, the row, its tools and the focus as they were", async () => await gone(BAR) && await gone(ROW) && await kept());
  await setFar(600);
  await check("hint: ... it comes back: the button too, the row as it was", async () => await there(BAR) && await there(ROW) && await kept());

  // A phone: nothing overlaps, nothing sticks out.
  await b.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  await drawerAway(b);
  await post(`/api/routes/${farRoute.id}/progress`, { action: "set_next", waypoint: farRoute.waypoints[0].id });
  await isText(BAR, HINT);
  await shoot("phone-closed.png");
  if (await there(BAR)) await b.clickSel(BAR);
  await enabled(OFFER);
  await shoot("phone-open.png");
  if (await there(OFFER)) await b.clickSel(OFFER);
  await sleep(200);
  let phone = JSON.parse(await b.eval(`(() => {
    const hud = $("hud").getBoundingClientRect();
    const parts = ["#hud-arrow", "#hud .guidance", "#hud-range", ${JSON.stringify(BAR)}, ${JSON.stringify(OFFER)}, "#hud-offer .travel-why"]
      .map((s) => [s, document.querySelector(s)]).filter(([, e]) => e?.checkVisibility()).map(([s, e]) => [s, e.getBoundingClientRect()]);
    const over = [];
    parts.forEach(([s, r], i) => {
      if (r.left < hud.left - 1 || r.right > hud.right + 1 || r.top < hud.top - 1 || r.bottom > hud.bottom + 1) over.push(s + " outside");
      for (const [t, q] of parts.slice(i + 1)) if (r.left < q.right - 1 && q.left < r.right - 1 && r.top < q.bottom - 1 && q.top < r.bottom - 1) over.push(s + " / " + t);
    });
    for (const e of document.querySelectorAll(".map-tools, .map-caption, .leaflet-control, #panel, .app-header")) {
      const q = e.getBoundingClientRect();
      if (e.checkVisibility({ checkVisibilityCSS: true }) && q.width && q.height && hud.left < q.right - 1 && q.left < hud.right - 1 && hud.top < q.bottom - 1 && q.top < hud.bottom - 1) over.push("bar / " + (e.id || e.className));
    }
    return JSON.stringify({ n: parts.length, over, wide: document.documentElement.scrollWidth, text: document.querySelector(${JSON.stringify(OFFER)})?.textContent });
  })()`));
  await check("hint: on a phone the armed offer fits the bar and nothing overlaps", async () => { phone = JSON.parse(await b.eval(`(() => {
    const hud = $("hud").getBoundingClientRect();
    const parts = ["#hud-arrow", "#hud .guidance", "#hud-range", ${JSON.stringify(BAR)}, ${JSON.stringify(OFFER)}, "#hud-offer .travel-why"]
      .map((s) => [s, document.querySelector(s)]).filter(([, e]) => e?.checkVisibility()).map(([s, e]) => [s, e.getBoundingClientRect()]);
    const over = [];
    parts.forEach(([s, r], i) => {
      if (r.left < hud.left - 1 || r.right > hud.right + 1 || r.top < hud.top - 1 || r.bottom > hud.bottom + 1) over.push(s + " outside");
      for (const [t, q] of parts.slice(i + 1)) if (r.left < q.right - 1 && q.left < r.right - 1 && r.top < q.bottom - 1 && q.top < r.bottom - 1) over.push(s + " / " + t);
    });
    for (const e of document.querySelectorAll(".map-tools, .map-caption, .leaflet-control, #panel, .app-header")) {
      const q = e.getBoundingClientRect();
      if (e.checkVisibility({ checkVisibilityCSS: true }) && q.width && q.height && hud.left < q.right - 1 && q.left < hud.right - 1 && hud.top < q.bottom - 1 && q.top < hud.bottom - 1) over.push("bar / " + (e.id || e.className));
    }
    return JSON.stringify({ n: parts.length, over, wide: document.documentElement.scrollWidth, text: document.querySelector(${JSON.stringify(OFFER)})?.textContent });
  })()`)); return phone.n >= 5 && !phone.over.length && phone.wide <= 390
    && phone.text === "Travel to Preview grace south?"; }, () => JSON.stringify(phone));
  await shoot("phone-armed.png");
  if (await b.eval(`document.body.classList.contains("panel-closed")`)) await panelOpen(b);
  await b.eval(`document.querySelector(".wp-hint")?.scrollIntoView({ block: "center" }); document.querySelector(${JSON.stringify(ROW)})?.click(); 0`);
  await sleep(600);
  await shoot("phone-row.png");
  await b.call("Emulation.clearDeviceMetricsOverride");
  await sleep(300);
  await panelOpen(b);
  await shoot("desktop-row.png");

  // No hint any more (a stop nearby): no button, no offer.
  await b.eval(`document.querySelector(".travel-row") || document.querySelector(${JSON.stringify(BAR)})?.click(); 0`);
  await post(`/api/routes/${farRoute.id}/progress`, { action: "set_next", waypoint: farRoute.waypoints[2].id });
  await check("hint: gone with the hint: no button in the bar or the list, no offer", async () => await b.waitFor(`$("hud-ft").hidden && !$("hud").hidden
    && !document.querySelector(".hud-travel, .wp-travel-hint, .travel-row")`, 15000), async () => await text(b, "#hud-ft"));
}

async function placesPhase() {
  const pickedFile = dataDir;
  const pick = (flags) => writeFileSync(pickedFile, `${flags.join(" ")}\n`);
  pick([9001, 9003, 9008]);
  const a = await openPage(`${base}/?zoom=1&tab=places`);
  await a.waitFor(`codexPlaces.places.file && codexPlaces.places.known && codexPlaces.places.symbols.size > 0`);
  await a.eval(`followBox.checked = false; map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
  await sleep(400);
  const P = {
    g1: { x: CX - 40, y: CY }, g2: { x: CX + 40, y: CY }, cata: { x: CX, y: CY - 40 }, castle: { x: CX, y: CY + 40 },
    gaol: { x: CX - 80, y: CY - 80 }, statue: { x: CX + 80, y: CY + 80 }, shack: { x: CX + 80, y: CY - 80 },
    b1: { x: CX - 80, y: CY + 40 }, b2: { x: CX + 80, y: CY + 40 },
  };
  const marks = () => a.eval(`codexPlaces.layer.getLayers().map((l) => { const e = l.getElement(); const i = e.querySelector("img");
    return { x: l.getLatLng().lng, y: -l.getLatLng().lat, cls: e.className, title: l.options.title,
      src: i ? i.getAttribute("src") : null, loaded: i ? i.complete && i.naturalWidth > 0 : false, w: i ? i.width : 0 }; })`);
  const markAt = (all, p) => all.find((m) => near(m, p, 0.2));
  const kindCount = (k) => a.eval(`document.querySelector('#places-kinds .count[data-kind="${k}"]')?.textContent ?? null`);
  const mapCount = (n) => a.eval(`[...document.querySelectorAll("#places-maps li")]
    .find((li) => li.textContent.startsWith(MAP_TITLE["${n}"]))?.querySelector(".count").textContent ?? null`);
  const popup = () => a.eval(`document.querySelector(".place-popup .leaflet-popup-content")?.textContent ?? null`);
  const closePopup = async () => { await a.eval("map.closePopup(); 0"); await sleep(400); };
  const results = () => a.eval(`[...document.querySelectorAll("#places-results li")].map((li) => li.textContent)`);
  const setQuery = (q) => a.eval(`(() => { const s = $("places-search"); s.value = ${JSON.stringify(q)};
    s.dispatchEvent(new Event("input")); })()`);

  await check("places: Places tab opened by ?tab=places, list loaded", async () => (await visible(a, "#pane-places"))
    && (await text(a, "#places-state")).startsWith("11 places"), async () => await text(a, "#places-state"));
  let m = await marks();
  await check("places: one marker per place on the map shown (9)", async () => { m = await marks(); return m.length === 9; }, () => `${m.length}`);
  const g1 = markAt(m, P.g1), g2 = markAt(m, P.g2);
  await a.waitFor(`[...document.querySelectorAll(".place-symbol img")].every((i) => i.complete && i.naturalWidth > 0)`);
  m = await marks();
  await check("places: the game's symbol where one was cut (graces, catacombs, legacy dungeon)",
    async () => { m = await marks(); return [P.g1, P.g2, P.cata, P.castle].every((p) => markAt(m, p).loaded && markAt(m, p).cls.includes("place-symbol"))
    && markAt(m, P.g1).src.startsWith("/places/symbol/1.png?v=") && markAt(m, P.cata).src.startsWith("/places/symbol/4.png?v="); },
    () => JSON.stringify([g1, markAt(m, P.cata)]));
  check("places: a plain shape without a symbol (evergaol, statue, shack, bosses)",
    [P.gaol, P.statue, P.shack, P.b1, P.b2].every((p) => markAt(m, p).cls.includes("place-shape") && !markAt(m, p).src));
  check("places: lit grace in colour, unlit grace grey", !g1.cls.includes("undiscovered") && g2.cls.includes("undiscovered"),
    `${g1.cls} | ${g2.cls}`);
  check("places: a boss is defeated when one of its rewards was given", !markAt(m, P.b1).cls.includes("undiscovered")
    && markAt(m, P.b2).cls.includes("undiscovered"));
  await check("places: counts per map (discovered / all)", async () => (await mapCount("overworld")) === "3 / 9"
    && (await mapCount("underground")) === "0 / 1" && (await mapCount("dlc")) === "0 / 1",
    async () => `${await mapCount("overworld")}, ${await mapCount("underground")}, ${await mapCount("dlc")}`);
  await check("places: counts per kind on this map", async () => (await kindCount("grace")) === "1 / 2" && (await kindCount("boss")) === "1 / 2"
    && (await kindCount("catacombs")) === "1 / 1" && (await kindCount("legacy")) === "0 / 1" && (await kindCount("cross")) === null,
    async () => `grace ${await kindCount("grace")} boss ${await kindCount("boss")}`);
  await check("places: each kind in the list has its symbol or a shape", async () => await a.eval(
    `!!document.querySelector('#places-kinds li[data-kind="grace"] img.place-kind-symbol')
      && !!document.querySelector('#places-kinds li[data-kind="boss"] span.place-kind-symbol')`));

  // Live: the grace is lit in the game.
  pick([9001, 9002, 9003, 9008]);
  await a.waitFor(`document.querySelector('#places-kinds .count[data-kind="grace"]')?.textContent === "2 / 2"`);
  m = await marks();
  await check("places: a grace lit in the game shows live (symbol in colour, counts)", async () => !markAt(m, P.g2).cls.includes("undiscovered")
    && (await kindCount("grace")) === "2 / 2" && (await mapCount("overworld")) === "4 / 9",
    async () => `${markAt(m, P.g2).cls}, ${await mapCount("overworld")}`);

  // Popups.
  await a.clickMap(P.g1);
  await a.waitFor(`!!document.querySelector(".place-popup")`);
  let pop = await popup();
  await check("places: a grace's popup: name, kind, lit", async () => { pop = await popup(); return pop.includes("Test Grace") && pop.includes("Site of Grace") && pop.includes("✓ Lit"); }, () => pop);
  await a.clickSel(".place-popup .place-add");
  await a.idle();
  let d = await a.data();
  let r = route(d);
  check("places: Add to route makes a quick route with the grace as waypoint", !!r && r.name === "Quick route" && r.waypoints.length === 1
    && r.waypoints[0].name === "Test Grace" && near(r.waypoints[0], P.g1) && (r.waypoints[0].map || "overworld") === "overworld",
    r ? JSON.stringify(r.waypoints) : "no route");
  await closePopup();
  await a.clickMap(P.b2);
  await a.waitFor(`!!document.querySelector(".place-popup")`);
  pop = await popup();
  await check("places: a boss's popup: name, not defeated", async () => { pop = await popup(); return pop.includes("Lurking Boss") && pop.includes("Boss") && pop.includes("Not defeated yet"); }, () => pop);
  await closePopup();
  await a.clickMap(P.b1);
  await a.waitFor(`!!document.querySelector(".place-popup")`);
  pop = await popup();
  await check("places: a dungeon's boss: defeated, shown at the entrance", async () => { pop = await popup(); return pop.includes("Test Boss") && pop.includes("✓ Defeated")
    && pop.includes("In Test Cave"); }, () => pop);
  await closePopup();
  await a.clickMap(P.statue);
  await a.waitFor(`!!document.querySelector(".place-popup")`);
  pop = await popup();
  await check("places: a mark without a name has its kind as title", async () => { pop = await popup(); return pop.startsWith("Statue that points to a catacomb")
    && pop.includes("Not discovered yet"); }, () => pop);
  await closePopup();
  await a.clickMap(P.shack);
  await a.waitFor(`!!document.querySelector(".place-popup")`);
  await check("places: names are text, never markup", async () => (await popup()).includes("<b>Bold</b> Shack")
    && await a.eval(`!document.querySelector(".place-popup b") && !window.placesXss`));
  await closePopup();

  // Kinds: one off, all off, all on; hide discovered.
  await a.clickSel("#places-kind-boss");
  await check("places: a kind switched off is not drawn", async () => (await marks()).length === 7, async () => `${(await marks()).length}`);
  await a.clickSel("#places-none");
  await check("places: hide all", async () => (await marks()).length === 0 && !(await a.eval(`$("places-kind-grace").checked`)));
  await a.clickSel("#places-all");
  await check("places: show all", async () => (await marks()).length === 9 && (await a.eval(`$("places-kind-boss").checked`)));
  await a.clickSel("#places-hide-found");
  m = await marks();
  await check("places: hide discovered leaves what is still to find", async () => { m = await marks(); return m.length === 5 && !markAt(m, P.g1) && !markAt(m, P.b1)
    && !!markAt(m, P.b2) && !!markAt(m, P.castle); }, () => `${m.length}`);
  await a.clickSel("#places-hide-found");
  await a.clickSel("#places-show");
  await check("places: the layer can be switched off", async () => (await marks()).length === 0);
  await a.clickSel("#places-show");

  // Fewer kinds zoomed out.
  await a.eval(`map.setView(ll(${CX}, ${CY}), -2.75, { animate: false }); 0`);
  await sleep(300);
  m = await marks();
  await check("places: zoomed out a little, the small kinds are not drawn (shack, statue)", async () => { m = await marks(); return m.length === 7 && !markAt(m, P.shack)
    && !markAt(m, P.statue) && !!markAt(m, P.g1); }, () => `${m.length}`);
  const wide = markAt(m, P.g1).w;
  await a.eval(`map.setView(ll(${CX}, ${CY}), -4.5, { animate: false }); 0`);
  await sleep(300);
  m = await marks();
  await check("places: zoomed out far, only the large kinds (the legacy dungeon)", async () => { m = await marks(); return m.length === 1 && !!markAt(m, P.castle); }, () => `${m.length}`);
  await a.eval(`map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
  await sleep(300);
  await check("places: symbols are drawn larger zoomed in", async () => markAt(await marks(), P.g1).w > wide, async () => `${markAt(await marks(), P.g1).w} > ${wide}`);

  // Search and jump.
  await setQuery("grace");
  let res = await results();
  await check("places: search finds places by name on every map", async () => { res = await results(); return res.length === 3 && res.some((t) => t.startsWith("Deep Grace"))
    && res.some((t) => t.includes("Underground")); }, () => res.join(" | "));
  await check("places: the map shows only the finds", async () => (await marks()).length === 2);
  await setQuery("LURK");
  await check("places: search finds bosses, any case", async () => (await results()).length === 1 && (await results())[0].startsWith("Lurking Boss"));
  await setQuery("bold");
  await check("places: a found name is text", async () => (await results())[0].startsWith("<b>Bold</b> Shack")
    && await a.eval(`!document.querySelector("#places-results b")`));
  await setQuery("nothing like this");
  await check("places: nothing found says so", async () => (await text(a, "#places-results-note")) === "None found");
  await setQuery("deep");
  await a.clickSel("#places-results li button");
  await a.waitFor(`shownMap === "underground" && !!document.querySelector(".place-popup")`);
  const c = await a.eval(`({ x: map.getCenter().lng, y: -map.getCenter().lat })`);
  await check("places: a result jumps to the place on its map and opens it", async () => (await a.eval("shownMap")) === "underground"
    && Math.abs(c.x - 3700) < 150 && Math.abs(c.y - 5000) < 150 && (await popup()).includes("Deep Grace")
    && !(await a.eval("followBox.checked")), async () => `${JSON.stringify(c)} ${await popup()}`);
  await closePopup();
  await setQuery("");
  await check("places: kinds and counts follow the map shown", async () => (await kindCount("grace")) === "0 / 1" && (await kindCount("boss")) === null);
  await a.eval(`pickMap("dlc"); 0`);
  await sleep(300);
  await a.eval(`map.setView(ll(4480, 6016), 1, { animate: false }); 0`);
  await sleep(300);
  await a.clickMap({ x: 4480, y: 6016 });
  await a.waitFor(`!!document.querySelector(".place-popup")`);
  pop = await popup();
  await check("places: a place without a flag has no state", async () => { pop = await popup(); return pop.includes("Shadow Cross") && !pop.includes("iscovered"); }, () => pop);
  await closePopup();
  await a.eval(`pickMap("overworld"); 0`);
  await sleep(300);
  await a.eval(`map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
  await sleep(300);

  // Spoiler-free.
  await a.clickSel("#places-spoiler");
  m = await marks();
  await check("places: spoiler-free keeps every symbol", async () => { m = await marks(); return m.length === 9; });
  check("places: spoiler-free hides the names of places not discovered", markAt(m, P.b2).title === "Boss"
    && markAt(m, P.castle).title === "Legacy dungeon" && markAt(m, P.g1).title === "Test Grace" && markAt(m, P.b1).title === "Test Boss",
    m.map((x) => x.title).join(" | "));
  await a.clickMap(P.b2);
  await a.waitFor(`!!document.querySelector(".place-popup")`);
  pop = await popup();
  await check("places: spoiler-free: a boss not defeated shows no name", async () => { pop = await popup(); return !pop.includes("Lurking") && pop.includes("Boss")
    && pop.includes("Name hidden") && pop.includes("Not defeated yet"); }, () => pop);
  await a.clickSel(".place-popup .place-add");
  // The preview's walk may have passed the route's only waypoint by now:
  // then the page asks (stage 51).
  if (await a.waitFor(`!!document.querySelector(".ask-popup .ask-continue")`, 800)) await a.clickSel(".ask-popup .ask-continue");
  await a.idle();
  d = await a.data();
  r = route(d);
  check("places: spoiler-free: the waypoint is not named after it either", r.waypoints.length === 2 && r.waypoints[1].name === "Boss",
    JSON.stringify(r.waypoints.map((w) => w.name)));
  await setQuery("lurking");
  await check("places: spoiler-free: search finds only names shown", async () => (await results()).length === 0
    && (await text(a, "#places-results-note")).includes("spoiler-free"), async () => await text(a, "#places-results-note"));
  await setQuery("test boss");
  await check("places: spoiler-free: a defeated boss is found", async () => (await results()).length === 1);
  await setQuery("");
  // Defeated now: its name shows.
  pick([9001, 9002, 9003, 9008, 9009]);
  await a.waitFor(`codexPlaces.places.found.has(9009)`);
  await sleep(200);
  await check("places: spoiler-free: the name shows once the boss is defeated", async () => markAt(await marks(), P.b2).title === "Lurking Boss");
  await a.clickSel("#places-spoiler");
  check("places: the Items tab's spoiler-free switch hides place names too", await a.eval(`(() => {
    const s = $("items-spoiler"); s.checked = true; s.dispatchEvent(new Event("change"));
    const t = codexPlaces.layer.getLayers().map((l) => l.options.title);
    s.checked = false; s.dispatchEvent(new Event("change"));
    return t.includes("Legacy dungeon") && !t.includes("Test Castle"); })()`));
  await check("places: settings are kept for the next visit", async () => await a.eval(
    `JSON.parse(localStorage.getItem("wayfarers-codex-places")).show === true`));
  await a.call("Page.captureScreenshot", { format: "png" }).then((s) =>
    writeFileSync(join(outDir, "page-places.png"), Buffer.from(s.result.data, "base64")));
  await a.close();
}

// --- placeslive: the places of a running game (scripts/run-test.sh PLACES=1) ------
// `dataDir` is a JSON file with what the page must show.

async function placesLive() {
  const want = JSON.parse(readFileSync(dataDir, "utf8"));
  const a = await openPage(`${base}/?zoom=1&tab=places`);
  const loaded = await a.waitFor(`codexPlaces.places.file && codexPlaces.places.known && codexPlaces.places.symbols.size > 0`, 20000);
  check("page: the places, their symbols and the flags are loaded", loaded, await text(a, "#places-state"));
  await a.eval(`(() => { const s = $("items-show"); if (s.checked) { s.checked = false; s.dispatchEvent(new Event("change")); }
    followBox.checked = false; pickMap("overworld"); map.setView(ll(${want.elleh.x}, ${want.elleh.y}), 0, { animate: false }); })()`);
  await sleep(500);
  await a.waitFor(`[...document.querySelectorAll(".place-symbol img")].every((i) => i.complete)`);
  const marks = () => a.eval(`codexPlaces.layer.getLayers().map((l) => { const e = l.getElement(); const i = e.querySelector("img");
    return { x: l.getLatLng().lng, y: -l.getLatLng().lat, cls: e.className, title: l.options.title,
      loaded: i ? i.complete && i.naturalWidth > 0 : null }; })`);
  const m = await marks();
  const count = (k) => a.eval(`document.querySelector('#places-kinds .count[data-kind="${k}"]')?.textContent ?? null`);
  await check("page: the list's size", async () => (await text(a, "#places-state")).startsWith(`${want.total} places`), async () => await text(a, "#places-state"));
  check("page: the game's symbols are drawn (every picture loaded)", m.length > 5 && m.filter((x) => x.loaded === true).length >= 5
    && m.every((x) => x.loaded !== false), `${m.length} markers, ${m.filter((x) => x.loaded).length} with a picture`);
  await check("page: graces lit / all on the overworld as in the save", async () => (await count("grace")) === want.graces, async () => `${await count("grace")} (save: ${want.graces})`);
  await check("page: bosses defeated / all on the overworld as in the save", async () => (await count("boss")) === want.bosses, async () => `${await count("boss")} (save: ${want.bosses})`);
  const find = (all, p) => all.find((x) => x.cls.includes("place-grace") && near(x, p, 0.2));
  if (want.lit) {
    await a.eval(`map.setView(ll(${want.lit.x}, ${want.lit.y}), 1, { animate: false }); 0`);
    await sleep(500);
    let g = find(await marks(), want.lit);
    await check(`page: the grace lit in this run is drawn lit (${want.lit.name})`, async () => { g = find(await marks(), want.lit); return !!g && !g.cls.includes("undiscovered"); }, () => g ? g.cls : "no marker");
    await a.call("Page.captureScreenshot", { format: "png" }).then((s) =>
      writeFileSync(join(outDir, "page-places.png"), Buffer.from(s.result.data, "base64")));
  }
  // With the items drawn too (their canvas): a click on a grace opens it,
  // with Go here (stage 17b: the items' canvas used to take every click).
  const g0 = want.lit || want.unlit;
  if (g0) {
    await a.eval(`(() => { const s = $("items-show"); if (!s.checked) { s.checked = true; s.dispatchEvent(new Event("change")); }
      map.setView(ll(${g0.x}, ${g0.y}), 1, { animate: false }); })()`);
    await sleep(800);
    await a.clickMap(g0);
    await check(`page: with the items shown, a click on a grace opens its popup with Go here (${g0.name})`,
      async () => await a.waitFor(`!!document.querySelector(".place-popup .place-go") && !!document.querySelector(".place-popup .item-title")?.textContent`, 3000),
      async () => await text(a, ".leaflet-popup-content"));
  }
  if (want.unlit) {
    await a.eval(`map.setView(ll(${want.unlit.x}, ${want.unlit.y}), 1, { animate: false }); 0`);
    await sleep(500);
    let g = find(await marks(), want.unlit);
    await check(`page: a grace not lit in the save is drawn grey (${want.unlit.name})`, async () => { g = find(await marks(), want.unlit); return !!g && g.cls.includes("undiscovered"); }, () => g ? g.cls : "no marker");
  }
  // Stage 24b: the boss whose reward flags the run set shows defeated,
  // with its rewards picked up where they are; the facts of the game's
  // own bosses (a fight of several health bars, the texts' sources).
  const pp = (sel) => `.place-popup ${sel}`;
  const openBoss = async (id) => {
    await a.eval(`(() => { const p = codexPlaces.places.file.places.find((p) => p.id === ${JSON.stringify(id)});
      pickMap(p.map); map.setView(ll(p.x, p.y), 1, { animate: false }); codexPlaces.open(p); })()`);
    await a.waitFor(`!!document.querySelector(".place-popup .item-title")`, 3000);
    await sleep(500);
  };
  await a.waitFor(`!!details.file && !!codexItems.items.file && codexItems.items.known`, 20000);
  if (want.defeated) {
    const d = want.defeated;
    await a.eval(`pickMap(${JSON.stringify(d.map)}); map.setView(ll(${d.x}, ${d.y}), 1, { animate: false }); 0`);
    await sleep(600);
    let b = (await marks()).find((x) => x.cls.includes("place-boss") && near(x, d, 0.2));
    await check(`page: the boss defeated in this run is drawn defeated (${d.name})`, async () => { b = (await marks()).find((x) => x.cls.includes("place-boss") && near(x, d, 0.2)); return !!b && !b.cls.includes("undiscovered"); }, () => b ? b.cls : "no marker");
    await openBoss(d.id);
    const rows = await a.eval(`[...document.querySelectorAll(".place-popup .boss-rewards li")].map((li) => li.className)`);
    await check(`page: its popup: defeated, its ${d.rewards} rewards picked up`,
      async () => (await text(a, pp(".place-state"))) === "✓ Defeated"
      && (await text(a, pp(".boss-rewards-section .place-heading"))) === `Rewards (${d.rewards} of ${d.rewards})`
      && rows.length === d.rewards && rows.every((c) => c.includes("picked")),
      async () => `${await text(a, pp(".place-state"))} / ${await text(a, pp(".boss-rewards-section .place-heading"))} / ${JSON.stringify(rows)}`);
    await a.clickSel(pp(".boss-rewards button.entry-row"));
    await a.waitFor(`!!document.querySelector(".item-popup .item-state")`, 3000);
    await sleep(300);
    await check("page: a reward of it, opened: picked up", async () => /Picked up/.test((await text(a, ".item-popup .item-state")) || "")
      && !/Not picked up/.test((await text(a, ".item-popup .item-state")) || ""), async () => await text(a, ".item-popup .item-state"));
    await a.eval("map.closePopup(); 0");
    await sleep(300);
    await a.eval(`pickMap(${JSON.stringify(d.map)}); map.setView(ll(${d.x}, ${d.y}), 1, { animate: false }); codexItems && 0`);
    await sleep(400);
    await openBoss(d.id);
    await a.call("Page.captureScreenshot", { format: "png" }).then((s) =>
      writeFileSync(join(outDir, "page-places-boss.png"), Buffer.from(s.result.data, "base64")));
    await a.eval("map.closePopup(); 0");
  }
  let facts = await a.eval(`(() => { const b = details.file.bosses, all = Object.entries(b);
    const fights = all.filter(([, v]) => v.fight && v.fight.length > 1);
    const place = (flag) => codexPlaces.places.file.places.find((p) => p.kind === "boss" && p.flags.includes(Number(flag)));
    const two = fights.find(([f, v]) => place(f) && codexDetails.fightPhases(v) > 1 && v.fight.every((m) => m.hp > 0));
    const hows = {}; for (const [, v] of all) hows[v.how || "none"] = (hows[v.how || "none"] || 0) + 1;
    const pics = {}; for (const [, v] of all) pics[v.pic_of || "none"] = (pics[v.pic_of || "none"] || 0) + 1;
    const other = all.find(([f, v]) => place(f) && v.text && v.from);
    return { n: all.length, fights: fights.length, hows, pics,
      two: two && { id: place(two[0]).id, name: place(two[0]).name, members: two[1].fight.map((m) => m.name), hps: two[1].fight.filter((m) => !m.same).map((m) => m.hp.toLocaleString("en-US")) },
      other: other && { id: place(other[0]).id, from: other[1].from, how: other[1].how } }; })()`);
  await check("page: the details name fights of several health bars, and where each boss's text and picture are from",
    async () => { facts = await a.eval(`(() => { const b = details.file.bosses, all = Object.entries(b);
    const fights = all.filter(([, v]) => v.fight && v.fight.length > 1);
    const place = (flag) => codexPlaces.places.file.places.find((p) => p.kind === "boss" && p.flags.includes(Number(flag)));
    const two = fights.find(([f, v]) => place(f) && codexDetails.fightPhases(v) > 1 && v.fight.every((m) => m.hp > 0));
    const hows = {}; for (const [, v] of all) hows[v.how || "none"] = (hows[v.how || "none"] || 0) + 1;
    const pics = {}; for (const [, v] of all) pics[v.pic_of || "none"] = (pics[v.pic_of || "none"] || 0) + 1;
    const other = all.find(([f, v]) => place(f) && v.text && v.from);
    return { n: all.length, fights: fights.length, hows, pics,
      two: two && { id: place(two[0]).id, name: place(two[0]).name, members: two[1].fight.map((m) => m.name), hps: two[1].fight.filter((m) => !m.same).map((m) => m.hp.toLocaleString("en-US")) },
      other: other && { id: place(other[0]).id, from: other[1].from, how: other[1].how } }; })()`); return facts.fights >= 15 && (facts.hows.ashes || 0) + (facts.hows.named || 0) + (facts.hows.mention || 0) >= 20 && (facts.pics.reward || 0) > 50; },
    () => `${facts.n} boss entries, ${facts.fights} with a fight; texts ${JSON.stringify(facts.hows)}; pictures ${JSON.stringify(facts.pics)}`);
  if (facts.two) {
    await a.clickSel("#tab-items");
    const spoiler = await a.eval(`$("items-spoiler").checked`);
    if (spoiler) await a.clickSel("#items-spoiler");
    await openBoss(facts.two.id);
    const names = await a.eval(`[...document.querySelectorAll(".place-popup .fight-name")].map((e) => e.textContent)`);
    const hps = await a.eval(`[...document.querySelectorAll(".place-popup .fight-member .boss-hp .stat-value")].map((e) => e.textContent)`);
    await check(`page: a boss of several phases lists each with its own numbers (${facts.two.name})`,
      async () => JSON.stringify(names) === JSON.stringify(facts.two.members) && JSON.stringify(hps) === JSON.stringify(facts.two.hps)
      && /^The fight: \d phases$/.test((await text(a, pp(".fight-heading"))) || ""),
      async () => `${await text(a, pp(".fight-heading"))}: ${names.map((n, i) => `${n}${hps[i] ? ` ${hps[i]} HP` : ""}`).join(", ")}`);
    if (facts.other) {
      await openBoss(facts.other.id);
      await check("page: a boss's text from an item that is none of its rewards is shown with its source",
        async () => ((await text(a, pp(".boss-about .place-heading"))) || "").startsWith(`From the game: ${facts.other.from}`)
        && ((await text(a, pp(".boss-about .item-caption"))) || "").length > 20, async () => await text(a, pp(".boss-about .place-heading")));
    }
    await a.eval("map.closePopup(); 0");
    if (spoiler) await a.clickSel("#items-spoiler");
  }
  await a.close();
}

// --- modslive: a game run with a mod package (scripts/run-test.sh MODS=<folder>) --
// `dataDir` is the package's expect.json: the page must show the moved
// and the added item where the mod puts them, with the mod's names, text
// and icon.

async function modsLive() {
  const want = JSON.parse(readFileSync(dataDir, "utf8"));
  const a = await openPage(`${base}/?zoom=1&tab=items`);
  const loaded = await a.waitFor(`codexItems.items.file && codexItems.items.known && !!codexItems.items.icons`, 30000);
  check("page: the item list, its icons and the picked-up flags are loaded", loaded, await text(a, "#items-state"));
  await a.eval(`(() => { const s = $("items-show"); if (!s.checked) { s.checked = true; s.dispatchEvent(new Event("change")); }
    followBox.checked = false; pickMap("overworld"); })()`);
  await a.clickSel("#tab-items");
  const note = await text(a, "#items-mods-note");
  await check("page: the Items tab says where the texts come from and that a mod folder is loaded",
    async () => /from the running game/.test(note || "") && /Mod folders loaded: 1/.test(note || "") && (await a.eval(`$("items-mods").checked`)), note);
  // An entry's popup at its place on the map.
  const open = async (flag, file) => {
    const at = await a.eval(`(() => { const e = codexItems.items.file.entries.find((e) => e.flag === ${flag});
      const p = e && e.places.find((p) => p.x != null);
      if (!p) return null;
      map.setView(ll(p.x, p.y), 3, { animate: false });
      codexItems.showEntry(e, { x: p.x, y: p.y, h: p.h, map: p.map });
      return { x: p.x, y: p.y, marker: codexItems.itemLayer.getLayers().some((l) => l.getLatLng
        && Math.abs(l.getLatLng().lng - p.x) < 0.3 && Math.abs(-l.getLatLng().lat - p.y) < 0.3) }; })()`);
    await sleep(900);
    const popup = await text(a, ".leaflet-popup-content");
    const icon = await a.eval(`document.querySelector(".leaflet-popup-content .item-icon")?.dataset.icon ?? null`);
    const s = await a.call("Page.captureScreenshot", { format: "png" });
    writeFileSync(join(outDir, file), Buffer.from(s.result.data, "base64"));
    return { at, popup: popup || "", icon };
  };
  const mv = await open(want.moved.flag, "page-mods-moved.png");
  check("page: the moved item is drawn where the mod puts it", !!mv.at && near(mv.at, want.moved, 0.2),
    mv.at ? `${fmtP(mv.at)}; the mod: ${want.moved.x}, ${want.moved.y}` : "no place");
  check("page: its popup has the mod's name and text", mv.popup.includes(want.renamed.name)
    && mv.popup.includes(want.renamed.caption.split("\n")[0]) && !mv.popup.includes(want.renamed.was), mv.popup.slice(0, 160));
  check("page: its popup shows the icon the mod repainted", mv.icon === String(want.icon.id), `icon ${mv.icon}`);
  const ad = await open(want.added.flag, "page-mods-added.png");
  check("page: the added item is drawn where the mod puts it", !!ad.at && near(ad.at, want.added, 0.2),
    ad.at ? `${fmtP(ad.at)}; the mod: ${want.added.x}, ${want.added.y}` : "no place");
  check("page: its popup names the item", ad.popup.length > 0 && !/Unknown item/.test(ad.popup), ad.popup.slice(0, 120));
  // The item named only by the mod is found by that name.
  await a.eval(`map.closePopup(); 0`);
  await a.type("#items-search", want.named.name);
  const found = await a.waitFor(`[...document.querySelectorAll("#items-results li")].some((li) => li.textContent.includes(${JSON.stringify(want.named.name)}))`, 5000);
  check(`page: the search finds the item the mod names (${want.named.name})`, found, await text(a, "#items-results-note"));
  const s = await a.call("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(outDir, "page-mods-search.png"), Buffer.from(s.result.data, "base64"));
  await a.close();
}

// --- main: create, edit, progress, markers, sync, export/import ----------------

async function main() {
  const a = await openPage(`${base}/?zoom=0`);
  let d = await a.data();
  await check("empty data folder to start", async () => { d = await a.data(); return d.routes.length === 0 && d.markers.length === 0; }, () => `${d.routes.length} routes`);

  // A request the server never answers is cut off with a message, and the
  // queue behind it goes on (finding 42).
  await check("a hanging request is cut off and the queue goes on", async () => await a.eval(`(async () => {
    const orig = window.fetch;
    window.fetch = (u, init) => String(u).includes("/api/data")
      ? new Promise((_, rej) => init.signal.addEventListener("abort", () => rej(init.signal.reason)))
      : orig(u, init);
    plan.apiMs = 300;
    let ran = false;
    const t0 = Date.now();
    reload();
    await enqueue(async () => { ran = true; });
    const ms = Date.now() - t0;
    window.fetch = orig;
    plan.apiMs = 15000;
    return ran && ms < 5000 && $("toast").textContent.includes("did not answer");
  })()`));
  // The best order may take longer than any other request.
  await check("a slow best order is waited for", async () => await a.eval(`(async () => {
    const orig = window.fetch;
    window.fetch = (u, init) => String(u) !== "/api/path/order" ? orig(u, init) : new Promise((done, rej) => {
      init.signal.addEventListener("abort", () => rej(init.signal.reason));
      setTimeout(() => done(new Response('{"order":[1,0]}')), 1200);
    });
    plan.apiMs = 300;
    const o = await codexSelect.askedOrder([{ map: "overworld", x: 1, y: 1 }, { map: "overworld", x: 2, y: 2 }], null, 0);
    window.fetch = orig;
    plan.apiMs = 15000;
    return !!o && o.order.length === 2;
  })()`));
  await check("a normal request still works afterwards", async () => { d = await a.data(); return Array.isArray(d.routes); });

  // A stream that goes quiet without a goodbye (finding 43): after the time
  // without any message the page says so and connects again.
  await a.eval(`codexStream.silentMs = 1200; codexStream.checkMs = 300; window.__oldStream = codexStream.es; window.__oldStream.close(); 0`);
  await check("a quiet stream is shown as disconnected", async () => await a.waitFor(`/disconnected/i.test($("status").textContent)`, 12000));
  await check("a quiet stream is opened again", async () => {
    const ok = await a.waitFor(`codexStream.es !== window.__oldStream && $("status").textContent === "Tracking"`, 15000);
    await a.eval(`codexStream.silentMs = 40000; codexStream.checkMs = 5000; 0`);
    return ok;
  });

  // The explorer can give the map its space back without changing maps or
  // routes, and hidden controls must leave the keyboard focus order.
  const mapWidth = await a.eval(`$("map").clientWidth`);
  await a.clickSel("#panel-toggle");
  await check("explorer closes accessibly and expands the map", async () => await a.waitFor(`document.querySelector("#panel .drawer").inert
    && getComputedStyle(document.querySelector("#panel .drawer")).display === "none"
    && $("panel-toggle").getAttribute("aria-expanded") === "false"
    && $("map").clientWidth > ${mapWidth} + 200`));
  // The tool rail stays: the selected tab opens it again (stage 40).
  await a.clickSel("#tab-route");
  await check("explorer reopens without changing the selected map", async () => await a.waitFor(`!document.querySelector("#panel .drawer").inert
    && $("panel-toggle").getAttribute("aria-expanded") === "true" && shownMap === "overworld" && !$("pane-route").hidden`));
  await a.eval(`$("tab-route").focus()`);
  // (Down the column of tabs; right goes into the pane, stage 54.)
  await a.call("Input.dispatchKeyEvent", { type: "keyDown", key: "ArrowDown", code: "ArrowDown" });
  await a.call("Input.dispatchKeyEvent", { type: "keyUp", key: "ArrowDown", code: "ArrowDown" });
  await check("explorer tabs support arrow keys and a single tab stop", async () => await a.eval(`document.activeElement.id === "tab-markers"
    && !$("pane-markers").hidden && $("tab-route").tabIndex === -1 && $("tab-markers").tabIndex === 0`));
  await a.call("Input.dispatchKeyEvent", { type: "keyDown", key: "Home", code: "Home" });
  await a.call("Input.dispatchKeyEvent", { type: "keyUp", key: "Home", code: "Home" });
  await check("Home selects the first explorer tab", async () => await a.eval(`document.activeElement.id === "tab-route" && !$("pane-route").hidden`));

  // New route, renamed by typing.
  await a.clickSel("#route-new");
  await a.idle();
  await a.type("#route-name", "Elleh loop");
  await a.idle();
  d = await a.data();
  await check("new route made active and renamed", async () => { d = await a.data(); return route(d)?.name === "Elleh loop"; }, () => `active ${d.active}`);
  const id = d.active;

  // The player walks through the first three waypoints, a third of the round
  // every 3.5 s. They stand still while the route is made: a waypoint reached
  // in between changes the list, and a route walked to its end asks before it
  // takes another one.
  const hold = (on) => on ? writeFileSync(dataDir, "") : rmSync(dataDir, { force: true });
  const angle = `(() => { const p = codexPlan.player; if (!p || !p.live) return -1;
    return ((Math.atan2(${CY} - p.y, p.x - ${CX}) * 180 / Math.PI) + 360) % 360; })()`;
  const between = async (from, to) => {
    const there = `(${angle}) > ${from} && (${angle}) < ${to}`;
    if (!await a.waitFor(there, 40000)) return false;
    hold(true);
    await sleep(300);
    return a.eval(there);
  };
  await check("the player stands between the last and the first waypoint", async () => await between(270, 335));

  // Waypoints by clicking the map at 0°, 120°, 240° on the walk's circle and
  // one point off it, at zoom 0 (1 px per metre).
  await a.eval(`followBox.checked = false; map.setView(ll(${CX}, ${CY}), 0, { animate: false }); 0`);
  // New is ready for waypoints at once: no "Add waypoints" press needed.
  await check("New starts adding waypoints", async () => await a.eval(`codexPlan.mode === "wp" && !$("modehint").hidden`));
  const targets = [at(0), at(120), at(240), FAR];
  for (const p of targets) {
    await a.clickMap(p);
    await a.idle();
  }
  d = await a.data();
  let r = route(d);
  check("4 waypoints added by clicking the map",
    r.waypoints.length === 4 && r.waypoints.every((w, i) => near(w, targets[i])),
    r.waypoints.map(fmtP).join(" | "));
  await check("waypoint list shows 4 rows", async () => (await rowCount(a)) === 4);

  // Name, reorder, delete.
  await a.type(`.wp-row[data-id="2"] .wp-name`, "Second");
  await a.idle();
  await a.wpTool(1, ".wp-down");
  await a.idle();
  d = await a.data();
  r = route(d);
  check("named and moved down", r.waypoints.map((w) => w.id).join() === "2,1,3,4" && r.waypoints[0].name === "Second",
    r.waypoints.map((w) => `${w.id}:${w.name}`).join());
  await a.wpTool(1, ".wp-up");
  await a.idle();
  const extra = { x: CX - 150, y: CY - 120 };
  await a.clickMap(extra);
  await a.idle();
  d = await a.data();
  const extraId = route(d).waypoints.at(-1).id;
  await a.wpTool(extraId, ".wp-del");
  await a.idle();
  d = await a.data();
  r = route(d);
  check("moved back up, added and deleted one", r.waypoints.map((w) => w.id).join() === "1,2,3,4", r.waypoints.map((w) => w.id).join());

  // Reorder by dragging a row's grip (stage 40), with a mouse: waypoint 1
  // dropped between 3 and 4; a line shows where it lands.
  await a.eval(`window.__ptypes = []; $("waypoints").addEventListener("pointerdown", (e) => window.__ptypes.push(e.pointerType)); 0`);
  const centreOf = (sel) => a.eval(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); e.scrollIntoView({ block: "nearest" });
    const r = e.getBoundingClientRect(); return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2), top: Math.round(r.top), bottom: Math.round(r.bottom) }; })()`);
  await centreOf(`.wp-row[data-id="4"]`);
  let g = await centreOf(`.wp-row[data-id="1"] .wp-grip`);
  let goal = (await centreOf(`.wp-row[data-id="4"]`)).top + 4;
  await a.mouse("mouseMoved", g.x, g.y);
  await a.mouse("mousePressed", g.x, g.y, 1);
  for (let k = 1; k <= 12; k++) await a.mouse("mouseMoved", g.x, Math.round(g.y + ((goal - g.y) * k) / 12), 1);
  const mid = await a.eval(`(() => { const l = document.querySelector("#waypoints .wp-drop-line"), r4 = document.querySelector('.wp-row[data-id="4"]').getBoundingClientRect();
    return !!l && !l.hidden && Math.abs(l.getBoundingClientRect().top - r4.top) <= 3 && !!document.querySelector('.wp-row[data-id="1"].dragging'); })()`);
  await a.mouse("mouseReleased", g.x, goal);
  await a.idle();
  r = route(await a.data());
  await check("drag a waypoint's grip (mouse): a line where it lands, saved in the new order", async () => mid && r.waypoints.map((w) => w.id).join() === "2,3,1,4"
    && [...await a.eval(`[...document.querySelectorAll("#waypoints .wp-row")].map((e) => e.dataset.id)`)].join() === "2,3,1,4"
    && !(await a.eval(`!!document.querySelector("#waypoints .wp-drop-line")`)), r.waypoints.map((w) => w.id).join());
  const again = await openPage(`${base}/`);
  await check("the dragged order is there after a reload", async () => await again.waitFor(`[...document.querySelectorAll("#waypoints .wp-row")].map((e) => e.dataset.id).join() === "2,3,1,4"`, 5000));
  await again.close();
  await a.activate();
  // With a finger (touch-type pointer events): waypoint 1 back to the top.
  await a.call("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 1 });
  g = await centreOf(`.wp-row[data-id="1"] .wp-grip`);
  goal = (await centreOf(`.wp-row[data-id="2"]`)).top + 3;
  await a.call("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: g.x, y: g.y }] });
  for (let k = 1; k <= 12; k++) await a.call("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x: g.x, y: Math.round(g.y + ((goal - g.y) * k) / 12) }] });
  await a.call("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await a.call("Emulation.setTouchEmulationEnabled", { enabled: false });
  await a.idle();
  r = route(await a.data());
  await check("drag a waypoint's grip with a finger: back to the top", async () => r.waypoints.map((w) => w.id).join() === "1,2,3,4"
    && (await a.eval("window.__ptypes.join()")) === "mouse,touch", async () => `${r.waypoints.map((w) => w.id).join()} | ${await a.eval("window.__ptypes.join()")}`);

  // Drag the far waypoint 40 px right and 20 px down.
  const s = await a.screenOf(FAR);
  await a.mouse("mouseMoved", s.x, s.y);
  await a.mouse("mousePressed", s.x, s.y, 1);
  for (let k = 1; k <= 10; k++) await a.mouse("mouseMoved", s.x + 4 * k, s.y + 2 * k, 1);
  await a.mouse("mouseReleased", s.x + 40, s.y + 20);
  await a.idle();
  d = await a.data();
  r = route(d);
  const moved = { x: FAR.x + 40, y: FAR.y + 20 };
  check("waypoint dragged on the map", near(r.waypoints[3], moved, 2), `${fmtP(r.waypoints[3])} expected ${fmtP(moved)}`);
  await a.call("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await a.call("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await check("Escape leaves add mode", async () => await a.eval(`codexPlan.mode === null && document.getElementById("modehint").hidden`));
  // A waypoint picked on the map moves by dragging it at any time (stage
  // 40), not only while adding: the drop is no click (no popup, nothing added).
  const s2 = await a.screenOf(moved);
  await a.mouse("mouseMoved", s2.x, s2.y);
  await a.mouse("mousePressed", s2.x, s2.y, 1);
  for (let k = 1; k <= 10; k++) await a.mouse("mouseMoved", s2.x - 4 * k, s2.y - 2 * k, 1);
  await a.mouse("mouseReleased", s2.x - 40, s2.y - 20);
  await a.idle();
  await sleep(300);
  r = route(await a.data());
  await check("a free waypoint dragged outside add mode: saved, no popup, nothing added", async () => r.waypoints.length === 4 && near(r.waypoints[3], FAR, 2)
    && !(await a.eval(`!!document.querySelector(".leaflet-popup")`)) && (await a.eval("codexPlan.mode")) === null, fmtP(r.waypoints[3]));
  const again2 = await openPage(`${base}/`);
  await check("the dragged waypoint is there after a reload", async () => await again2.waitFor(`(() => { const m = routeLayer.getLayers().find((l) => l.options.title && /^Waypoint 4/.test(l.options.title));
    return !!m && Math.abs(m.getLatLng().lng - ${FAR.x}) < 2 && Math.abs(-m.getLatLng().lat - ${FAR.y}) < 2; })()`, 5000));
  await again2.close();
  await a.activate();

  // Live progress: reset while the player is between 240° and 0°, so the
  // next waypoint ahead is the first; then the walk reaches 1, 2 and 3.
  const inWindow = await a.eval(`(${angle}) > 270 && (${angle}) < 335`);
  await resetRoute(a);
  await a.idle();
  hold(false);
  const ticked = await a.waitFor(`(() => { const r = codexPlan.data.routes.find((x) => x.id === codexPlan.data.active);
    return r && r.next === 3; })()`, 45000);
  d = await a.data();
  r = route(d);
  check("walk ticks off waypoints 1-3 in order", inWindow && ticked && states(r) === "RRR.", `states ${states(r)} next ${r.next}`);
  const hud = await a.eval(`document.getElementById("hud-text").textContent`);
  const hudRange = await a.eval(`$("hud-range").hidden ? "" : $("hud-range").textContent`);
  let hudKicker = await a.eval(`$("hud-kicker").textContent`);
  await check("next waypoint and distance shown", async () => { hudKicker = await a.eval(`$("hud-kicker").textContent`); return hudKicker === "Next waypoint · 4/4" && /^Waypoint 4( · |$)/.test(hud)
    && /^\d+ m (N|NE|E|SE|S|SW|W|NW)$/.test(hudRange); }, () => `${hudKicker} | ${hud} | ${hudRange}`);
  await check("list marks reached and next", async () => await a.eval(
    `[...document.querySelectorAll("#waypoints .wp-state")].map((b) => b.className.split(" ").pop()).join()`)
    === "wp-reached,wp-reached,wp-reached,wp-next");

  // Manual progress. Tick the last one: nothing is pending, the walk cannot
  // interfere, the route is complete.
  await a.clickSel(`.wp-row[data-id="4"] .wp-state`);
  await a.idle();
  r = route(await a.data());
  await check("route complete", async () => states(r) === "RRRR" && r.next === null
    && (await a.eval(`document.getElementById("hud-text").textContent`)) === "Elleh loop: route complete", states(r));
  // A 5 m reach, and the player stands between waypoints 2 and 3 from here on.
  await a.eval(`(() => { const e = document.getElementById("route-radius"); e.value = "5";
    e.dispatchEvent(new Event("change")); })()`);
  await a.idle();
  await check("reach distance changed", async () => route(await a.data()).radius_m === 5);
  const safe = await between(145, 215);
  await a.wpTool(2, `button[aria-label^="Make waypoint"]`);
  await a.idle();
  r = route(await a.data());
  await check("set next", async () => { r = route(await a.data()); return states(r) === "R..." && r.next === 1; }, () => states(r));
  await a.clickSel(`.wp-row[data-id="1"] .wp-state`);
  await a.idle();
  r = route(await a.data());
  await check("untick by hand", async () => { r = route(await a.data()); return states(r) === "...." && r.next === 0; }, () => states(r));
  await a.clickSel(`.wp-row[data-id="3"] .wp-state`);
  await a.idle();
  r = route(await a.data());
  await check("tick by hand", async () => { r = route(await a.data()); return safe && states(r) === "..R." && r.next === 0; }, () => states(r));
  // Waypoint 4 (off the walk) next: the rest is skipped, nothing changes
  // any more, so the later checks and the restart see a fixed state.
  await a.wpTool(4, `button[aria-label^="Make waypoint"]`);
  await a.idle();
  r = route(await a.data());
  await check("set next skips the pending ones before it", async () => { r = route(await a.data()); return states(r) === "SSR." && r.next === 3; }, () => states(r));

  // Markers: add by clicking, label and colour in the popup, delete one.
  await a.clickSel("#tab-markers");
  await a.clickSel("#mode-marker");
  const pinAt = { x: CX - 100, y: CY + 40 };
  await a.clickMap(pinAt);
  await a.idle();
  await a.waitFor(`document.querySelector(".pop-label")`);
  await a.eval(`document.querySelector(".pop-label").value = "Golden <b>Seed</b>";
    document.querySelector(".pop-color").value = "green";
    document.querySelector(".pop-note").value = "under the tree"; 0`);
  await a.clickSel(".pop-save");
  await a.idle();
  await a.clickMap({ x: CX + 100, y: CY - 100 });
  await a.idle();
  await a.clickSel(".pop-save");
  await a.idle();
  d = await a.data();
  await check("two markers added", async () => { d = await a.data(); return d.markers.length === 2 && d.markers[0].label === "Golden <b>Seed</b>"
    && d.markers[0].color === "green" && d.markers[0].note === "under the tree" && near(d.markers[0], pinAt); },
    () => JSON.stringify(d.markers[0]));
  await check("marker label shown as text", async () => await a.eval(
    `[...document.querySelectorAll(".pin-label")].some((t) => t.textContent === "Golden <b>Seed</b>" && !t.querySelector("b"))`));
  await a.clickSel(`.marker-row[data-id="2"] .danger`);
  await a.idle();
  d = await a.data();
  await check("marker deleted from the list", async () => { d = await a.data(); return d.markers.length === 1 && d.markers[0].id === 1; });
  await a.clickSel("#mode-marker");
  await a.clickSel("#tab-route");

  // A second page (the phone) follows changes without reloading.
  const b = await openPage(`${base}/`);
  await check("second page shows the same route", async () => (await rowCount(b)) === 4
    && (await b.eval(`document.getElementById("route-select").selectedOptions[0].textContent + " (" + $("wp-count").textContent + ")"`)) === "Elleh loop (4)");
  await routeSettings(a);
  await a.type("#route-name", "Elleh loop, renamed");
  await a.idle();
  await check("second page updates by itself", async () => await b.waitFor(
    `document.getElementById("route-select").selectedOptions[0].textContent === "Elleh loop, renamed" && $("wp-count").textContent === "4"`, 5000));
  await a.type("#route-name", "Elleh loop");
  await a.idle();
  // An edit from a page that has not seen the latest change: refused (409),
  // and that page reloads instead of overwriting.
  await b.eval(`codexPlan.data.routes[0].rev -= 1; 0`);
  await b.type(`.wp-row[data-id="4"] .wp-name`, "Stale edit");
  await b.idle();
  r = route(await a.data());
  await check("stale edit refused", async () => r.waypoints[3].name === "" &&
    (await b.eval(`document.getElementById("toast").textContent`)).includes("another device"));
  await b.close();
  await a.activate();

  // Export, then import the file through the page: the same route.
  const exported = await a.eval(`fetch("/api/routes/${id}/export").then((r) => r.text())`);
  const file = join(outDir, "export.route.json");
  writeFileSync(file, exported);
  const doc = await a.call("DOM.getDocument");
  const input = await a.call("DOM.querySelector", { nodeId: doc.result.root.nodeId, selector: "#route-file" });
  await a.call("DOM.setFileInputFiles", { nodeId: input.result.nodeId, files: [file] });
  await a.waitFor(`codexPlan.data.routes.length === 2`);
  await a.idle();
  d = await a.data();
  const orig = d.routes.find((x) => x.id === id);
  const imp = d.routes.find((x) => x.id !== id);
  check("import makes the imported route active", d.active === imp?.id, `active ${d.active}`);
  check("import keeps name, radius and waypoints", imp && imp.name === orig.name && imp.radius_m === orig.radius_m
    && JSON.stringify(imp.waypoints) === JSON.stringify(orig.waypoints) && imp.progress.length === 0);
  let reExported = await a.eval(`fetch("/api/routes/${imp.id}/export").then((r) => r.text())`);
  await check("export of the import is byte-identical", async () => { reExported = await a.eval(`fetch("/api/routes/${imp.id}/export").then((r) => r.text())`); return reExported === exported; }, () => `${exported.length} bytes`);

  // A file that is not a route: refused with a message.
  const bad = join(outDir, "not-a-route.json");
  writeFileSync(bad, JSON.stringify({ format: "something-else", name: "x", waypoints: [] }));
  await a.call("DOM.setFileInputFiles", { nodeId: input.result.nodeId, files: [bad] });
  await sleep(600);
  await a.idle();
  await check("bad import refused", async () => (await a.data()).routes.length === 2
    && (await a.eval(`document.getElementById("toast").textContent`)).includes("not a route file"));

  // Delete the import (the button asks twice), then pick the first route.
  await routeSettings(a);
  await a.clickSel("#route-delete");
  await a.clickSel("#route-delete");
  await a.idle();
  d = await a.data();
  await check("route deleted", async () => { d = await a.data(); return d.routes.length === 1 && d.active === null; },
    async () => `${d.routes.map((x) => x.id).join()} active ${d.active} toast ${await a.eval(`document.getElementById("toast").textContent`)}`);
  await a.eval(`(() => { const s = document.getElementById("route-select"); s.value = ${JSON.stringify(id)};
    s.dispatchEvent(new Event("change")); })()`);
  await a.idle();

  // Reload: everything comes back from the server.
  await a.call("Page.reload");
  await a.waitFor(`document.readyState !== "loading" && typeof codexPlan === "object" && document.querySelectorAll("#waypoints li").length === 4
    && document.querySelectorAll(".pin-label").length === 1`, OPEN_MS);
  // (A label drawn anew fades out beside its successor for a moment.)
  const back = async () => [await rowCount(a), await a.eval(`document.querySelectorAll(".pin-label").length`)];
  await check("page reload shows route and markers", async () => (await back()).join() === "4,1", async () => (await back()).join(" rows, ") + " markers");

  // Screenshot with the route, the next-waypoint bar and the marker.
  await a.eval(`followBox.checked = false; map.setView(ll(${CX + 40}, ${CY + 40}), 0, { animate: false }); 0`);
  await sleep(1500);
  const shot = await a.call("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(outDir, "page-route.png"), Buffer.from(shot.result.data, "base64"));

  d = await a.data();
  writeFileSync(join(outDir, "expected.json"), JSON.stringify(d, null, 1));

  // The map's layers control and Locate me.
  await check("layers control on the map with show all, hide all and four layers", async () => await a.eval(`!!$("layers")
    && !!$("layers-all") && !!$("layers-none")
    && ["items", "places", "markers", "route"].every((n) => $("layers-" + n) && $("layers-" + n).checked)`));
  await a.eval(`$("layers-none").click(); 0`);
  await check("hide all: items, places, markers and the route off the map", async () => await a.waitFor(`!$("items-show").checked
    && !$("places-show").checked && !map.hasLayer(markerLayer) && !map.hasLayer(routeLayer)
    && document.querySelectorAll(".pin-label").length === 0
    && ["items", "places", "markers", "route"].every((n) => !$("layers-" + n).checked)`));
  await a.eval(`$("layers-markers").click(); 0`);
  await check("one layer back on its own: markers", async () => await a.waitFor(`map.hasLayer(markerLayer) && !map.hasLayer(routeLayer)
    && document.querySelectorAll(".pin-label").length === 1`));
  await a.eval(`$("layers-all").click(); 0`);
  await check("show all: everything back, the tabs' own boxes in step", async () => await a.waitFor(`$("items-show").checked
    && $("places-show").checked && map.hasLayer(markerLayer) && map.hasLayer(routeLayer)`));
  await a.eval(`$("items-show").click(); 0`);
  await check("a tab's own box moves the layers control", async () => await a.waitFor(`!$("layers-items").checked`));
  await a.eval(`$("items-show").click(); followBox.checked = false; map.setView(ll(${CX + 2000}, ${CY + 2000}), -4, { animate: false }); 0`);
  await a.eval(`$("locate").click(); 0`);
  await check("locate me: following again, centred on the player, zoomed in", async () => await a.waitFor(`followBox.checked
    && map.getZoom() >= -1 && lastPoint
    && map.distance(map.getCenter(), ll(lastPoint.x, lastPoint.y)) < 64`));
  await check("the Items and Places tabs have real Show all / Hide all buttons", async () => await a.eval(`["items-cats-all", "items-cats-none",
    "places-all", "places-none"].every((id) => !$(id).classList.contains("link") && $(id).closest(".all-none"))`));

  await a.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  // Phones (stage 40): the tools are a bar at the bottom; the drawer opens
  // over the map, under the header, and leaves a strip of the map above it.
  if (await a.eval(`document.body.classList.contains("panel-closed")`)) await a.clickSel("#tab-route");
  await check("phone drawer: over the map under the header, a strip of map left, no horizontal overflow", async () => await a.waitFor(`(() => {
    const d = document.querySelector("#panel .drawer").getBoundingClientRect(), m = $("map").getBoundingClientRect();
    const h = document.querySelector(".app-header").getBoundingClientRect(), bar = document.querySelector("#panel .tabs").getBoundingClientRect();
    return !document.body.classList.contains("panel-closed") && $("map").clientHeight >= 300
      && d.top >= h.bottom + 40 && d.bottom <= bar.top + 1 && Math.abs(bar.bottom - 844) <= 1 && d.width === 390
      && $("panel").clientWidth === 390 && document.documentElement.scrollWidth === 390; })()`));
  const mapOpenAt = `(() => { const d = document.querySelector("#panel .drawer"); const r = $("map").getBoundingClientRect();
    const top = getComputedStyle(d).display === "none" ? r.bottom : d.getBoundingClientRect().top; return Math.round(top - r.top); })()`;
  const phoneMapShown = await a.eval(mapOpenAt);
  await a.clickSel("#panel-toggle");
  await check("phone explorer closes and releases its space", async () => await a.waitFor(`document.querySelector("#panel .drawer").inert
    && $("panel-toggle").getAttribute("aria-expanded") === "false" && (${mapOpenAt}) > ${phoneMapShown} + 200`));
  await a.clickSel("#tab-route");
  await check("phone explorer reopens (its tab) with route edits intact", async () => await a.waitFor(`!document.querySelector("#panel .drawer").inert
    && !$("pane-route").hidden && document.querySelectorAll("#waypoints li").length === 4`));
  for (const width of [390, 360]) {
    await a.call("Emulation.setDeviceMetricsOverride", { width, height: 844, deviceScaleFactor: 1, mobile: true });
    await check(`phone explorer tabs all fit at ${width} px`, async () => await a.waitFor(`(() => {
      const nav = document.querySelector("#panel .tabs"), bounds = nav.getBoundingClientRect();
      const tabs = [...nav.querySelectorAll('[role="tab"]')].filter(t => !t.hidden);
      // Six tabs; one can be hidden in a state (e.g. no LAN devices yet).
      return nav.querySelectorAll('[role="tab"]').length >= 6 && tabs.length >= 5
        && nav.scrollWidth === nav.clientWidth
        && document.documentElement.scrollWidth === ${width}
        && tabs.every(t => { const r = t.getBoundingClientRect();
          return r.left >= bounds.left && r.right <= bounds.right
            && r.top >= bounds.top && r.bottom <= bounds.bottom && r.height >= 44;
        });
    })()`));
  }
  await a.close();
}

// --- persist: after a server restart on the same data folder ------------------

async function persist() {
  const expected = JSON.parse(readFileSync(join(outDir, "expected.json"), "utf8"));
  const a = await openPage(`${base}/`);
  const d = await a.data();
  const strip = (x) => ({ ...x, rev: 0, progress: x.progress.map((p) => [p.waypoint, p.state]) });
  check("active route back after restart", d.active === expected.active, `${d.active}`);
  check("routes back after restart",
    JSON.stringify(d.routes.map(strip)) === JSON.stringify(expected.routes.map(strip)));
  check("markers back after restart", JSON.stringify(d.markers) === JSON.stringify(expected.markers));
  check("no data problems", d.problems.length === 0, d.problems.join("; "));
  await check("page shows them", async () => (await rowCount(a)) === 4);
  await a.close();
}

// --- lan: LAN access, pairing and cut-off ------------------------------------

// A page in a browser context of its own (own cookies): the phone.
async function openInNewContext(url) {
  const version = await browserTabs.version();
  const b = await session(version.webSocketDebuggerUrl);
  const ctx = await b.call("Target.createBrowserContext", {});
  const t = await b.call("Target.createTarget", { url, browserContextId: ctx.result.browserContextId });
  const id = t.result.targetId;
  return connect({ id, webSocketDebuggerUrl: FIREFOX ? id : `ws://127.0.0.1:${port}/devtools/page/${id}` });
}

// Whether a plain connection to `url` is refused (nothing listening).
async function refused(url) {
  try {
    await fetch(url, { signal: AbortSignal.timeout(3000) });
    return false;
  } catch (e) {
    return e.cause?.code === "ECONNREFUSED";
  }
}

const text = (page, sel) => page.eval(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? null`);
const visible = (page, sel) => page.eval(`(() => { const e = document.querySelector(${JSON.stringify(sel)});
  return !!e && !e.closest("[hidden]"); })()`);
const shot = async (page, name) => {
  const r = await page.call("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(outDir, name), Buffer.from(r.result.data, "base64"));
};

// The mod's version on the page, and the note on a page that stayed open
// while the mod was updated (a made-up newer version from /api/session).
async function versionPhase() {
  const version = readFileSync(new URL("../Cargo.toml", import.meta.url), "utf8").match(/^version = "(.+)"$/m)[1];
  const a = await openPage(`${base}/?zoom=0`);
  // The reconnect of the event stream is called by hand: keep hold of it.
  await a.call("Page.enable");
  await a.call("Page.addScriptToEvaluateOnNewDocument", { source:
    `window.EventSource = class extends EventSource { constructor(u) { super(u); window.testStream = this; } };` });
  const loaded = async () => {
    await a.waitFor(`!!window.testStream && testStream.readyState === 1 && $("version").textContent !== ""`, 15000);
    await a.idle();
  };
  await a.call("Page.reload");
  await loaded();
  await check("the running mod's version under the name", async () => await a.waitFor(
    `$("version").textContent === "Version ${version}"`) && (await visible(a, "#version")), async () => await text(a, "#version"));
  await a.clickSel("#tab-devices");
  await check("Devices tab names the version", async () => (await visible(a, "#devices-version"))
    && (await text(a, "#devices-version")) === `Wayfarer’s Codex ${version}`, async () => await text(a, "#devices-version"));
  await check("no update note on a current page", async () => !(await visible(a, "#updated")));
  // The time of day, top right, in 12 and 24 hours: nothing beside it,
  // nothing pushed out of the bar.
  let clock;
  const clockIs = (hours) => a.eval(`(() => {
      const at = (e) => e.getBoundingClientRect(), bar = document.querySelector(".app-header"), c = at($("clock"));
      const shown = [...bar.children].map((e) => [e.id || e.className, at(e)]).filter(([id, r]) => id !== "clock" && r.width);
      const two = (n) => String(n).padStart(2, "0"), now = new Date(), h = now.getHours();
      const want = ${hours} === 24 ? two(h) + ":" + two(now.getMinutes()) : (h % 12 || 12) + ":" + two(now.getMinutes()) + (h < 12 ? " AM" : " PM");
      const text = $("clock").textContent.replace(/\\s/g, " ");
      if (${hours} === 12) $("clock").textContent = "12:59 PM"; // the widest
      const w = at($("clock"));
      return { text, want, right: innerWidth - w.right, top: w.top,
        fits: bar.scrollWidth <= bar.clientWidth && document.documentElement.scrollWidth <= innerWidth,
        over: shown.filter(([id]) => { const r = at(document.getElementById(id) || document.querySelector("." + id.split(" ")[0]));
          return r.right > w.left && r.left < w.right && r.bottom > w.top && r.top < w.bottom; }).map(([id]) => id) };
    })()`);
  const pressClock = () => a.eval(`$("clock").click()`);
  if (await a.eval(`clock24`)) await pressClock();
  for (const hours of [12, 24]) {
    for (const width of [1920, 1280, 1000, 940, 800, 700, 500]) {
      await a.call("Emulation.setDeviceMetricsOverride", { width, height: 800, deviceScaleFactor: 1, mobile: false });
      await a.eval(`drawClock()`);
      await check(`the clock ends the bar at the top right (${hours} hours, ${width} px)`, async () => {
        clock = await clockIs(hours);
        return clock.text === clock.want && clock.right >= 0 && clock.right <= 32 && clock.top < 60 && clock.fits && !clock.over.length;
      }, () => JSON.stringify(clock));
      if (hours === 12 && (width === 1280 || width === 500)) await shot(a, `clock-${width}.png`);
    }
    await a.eval(`drawClock()`);
    await check(`the logbook's times go by the clock (${hours} hours)`, async () => (await a.eval(`lbClock(new Date(2026, 0, 1, 15, 5).getTime())`)).replace(/\s/g, " ")
      === (hours === 24 ? "15:05" : "3:05 PM"));
    if (hours === 12) await pressClock();
  }
  await a.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 800, deviceScaleFactor: 1, mobile: true });
  await check("no clock on a phone, which has its own", async () => (await a.eval(`getComputedStyle($("clock")).display`)) === "none");
  await a.call("Emulation.clearDeviceMetricsOverride");
  await check("the clock goes on by itself", async () => {
    await a.eval(`$("clock").textContent = "--"`);
    return await a.waitFor(`/^\\d\\d:\\d\\d$/.test($("clock").textContent)`, 3000);
  });
  await pressClock();
  await a.call("Page.reload");
  await loaded();
  await check("the page remembers 12 or 24 hours", async () => (await a.eval(`clock24`)) === false && / [AP]M$/.test((await text(a, "#clock")).replace(/\s/g, " ")));
  await a.eval(`(async () => { testStream.onopen(); await checkAccess(); })()`);
  await check("reconnect to the same mod: no note", async () => !(await visible(a, "#updated")));
  await shot(a, "version.png");

  await a.eval(`(() => {
    const real = window.fetch;
    window.fetch = async (url, o) => {
      const r = await real(url, o);
      return url === "/api/session" ? new Response(JSON.stringify({ ...(await r.json()), version: "99.0.0" })) : r;
    };
    testStream.onopen();
  })()`);
  await check("reconnect to a newer mod: the note to reload", async () => await a.waitFor(`!$("updated").hidden`)
    && (await visible(a, "#updated"))
    && (await text(a, "#updated span")) === "Wayfarer’s Codex was updated: reload the page");
  await check("the newer mod's version is shown", async () => (await text(a, "#version")) === "Version 99.0.0"
    && (await text(a, "#devices-version")) === "Wayfarer’s Codex 99.0.0");
  await a.clickSel("#logbook-open");
  await check("the note stays in the Logbook view", async () => await visible(a, "#updated"));
  await a.clickSel("#logbook-open");

  // A phone's width: the version and the note fit.
  await a.call("Emulation.setDeviceMetricsOverride", { width: 360, height: 740, deviceScaleFactor: 1, mobile: true });
  await sleep(300);
  await check("360 px: version and note fit, no horizontal overflow", async () => (await visible(a, "#version")) && (await visible(a, "#updated"))
    && (await a.eval(`document.documentElement.scrollWidth <= 360
      && ["version", "updated", "updated-reload", "logbook-open"].every((id) => $(id).getBoundingClientRect().right <= 360)`)));
  await shot(a, "version-phone.png");

  await a.eval(`window.testStream = null`);
  await a.clickSel("#updated-reload");
  await loaded();
  await check("Reload brings the current page: no note", async () => await a.waitFor(`$("version").textContent === "Version ${version}" && $("updated").hidden`));
}

async function lan() {
  const a = await openPage(`${base}/?zoom=0`);
  await check("Devices tab shown on this PC", async () => await visible(a, "#tab-devices"));
  await a.clickSel("#tab-devices");
  await a.waitFor(`codexLan.view !== null`);
  let v = await a.eval("codexLan.view");
  await check("LAN access off at the start", async () => !v.enabled && (await visible(a, "#lan-off-text")) && !(await visible(a, "#lan-pair")));
  await check("Linux firewall hint (not Windows')", async () => v.platform === "linux"
    && (await a.eval(`!document.getElementById("lan-firewall").hidden && document.getElementById("lan-firewall-windows").hidden`)));
  const ip = v.addresses[0];
  if (!check("this PC has a LAN address", !!ip)) return;
  const host = ip.includes(":") ? `[${ip}]` : ip;
  const lanBase = `http://${host}:${new URL(base).port}`;
  await check("LAN off: the LAN address refuses connections", async () => await refused(`${lanBase}/`));

  // A route on the PC, for the phone to see.
  await a.eval(`(async () => {
    const r = await api("POST", "/api/routes", { name: "Shared route", waypoints: [
      { x: 3600, y: 7200 }, { x: 3700, y: 7250 }, { x: 3800, y: 7300 }] });
    await api("POST", "/api/active", { route: r.id });
  })()`);
  await a.waitFor(`document.querySelectorAll("#waypoints li").length === 3`);

  // LAN on from the Devices tab: code, QR code, address.
  await a.clickSel("#lan-on");
  await a.waitFor(`codexLan.view.enabled && !!codexLan.view.code`);
  await a.waitFor(`(() => { const q = document.getElementById("lan-qr"); return !q.hidden && q.complete && q.naturalWidth > 0; })()`);
  v = await a.eval("codexLan.view");
  let shown = (await text(a, "#lan-code")).replace(/\s/g, "");
  await check("LAN on: code and QR code shown", async () => { shown = (await text(a, "#lan-code")).replace(/\s/g, ""); return /^\d{6}$/.test(shown) && shown === v.code && !v.listen_error; },
    () => v.listen_error || "");
  await check("LAN address shown to type on the phone",
    async () => (await text(a, "#lan-addrs")).includes(`${lanBase}/`) && /new code in \d+:\d\d/.test(await text(a, "#lan-expiry")));
  let zbar = false;
  try { execFileSync("zbarimg", ["--version"], { stdio: "ignore" }); zbar = true; } catch { /* not installed */ }
  if (zbar) {
    const r = await a.eval(`(() => { const qr = document.getElementById("lan-qr");
      qr.scrollIntoView({ block: "center" }); const b = qr.getBoundingClientRect();
      return { x: b.left, y: b.top, width: b.width, height: b.height }; })()`);
    const png = await a.call("Page.captureScreenshot", { format: "png", clip: { ...r, scale: 2 } });
    const file = join(outDir, "lan-qr.png");
    writeFileSync(file, Buffer.from(png.result.data, "base64"));
    let decoded = "";
    try { decoded = execFileSync("zbarimg", ["-q", "--raw", file], { encoding: "utf8" }).trim(); } catch { /* none */ }
    check("QR code holds the LAN address and the code in the fragment", decoded === `${lanBase}/#code=${v.code}`);
  } else {
    console.log("SKIP  QR code decoded (zbarimg not installed)");
  }
  await shot(a, "page-devices.png");

  // The phone, unpaired: the pairing screen and nothing else.
  const phone = await openInNewContext(`${lanBase}/`);
  // The form is there and pair.js has run (it fills in the device name).
  const onPairing = `!!document.getElementById("pair-form") && typeof codexPlan === "undefined"
    && document.getElementById("pair-name").value !== ""`;
  await check("phone gets the pairing screen", async () => await phone.waitFor(onPairing, 10000));
  await check("pairing screen names the device", async () => (await phone.eval(`document.getElementById("pair-name").value`)).length > 0);
  let refusedAll = await phone.eval(`Promise.all(["/api/data", "/api/position", "/events", "/api/map",
    "/map/0/14_28.jpg", "/api/routes/shared-route/export", "/app.js", "/api/lan"].map((p) =>
    fetch(p, { cache: "no-store" }).then(async (r) => [p, r.status, await r.text()]))).then((rs) =>
    rs.filter(([, st, body]) => st !== 403 || body.includes("Shared") || body.includes("tracking")).map((r) => r[0] + " " + r[1]))`);
  await check("unpaired phone gets no data, events, tiles or export", async () => { refusedAll = await phone.eval(`Promise.all(["/api/data", "/api/position", "/events", "/api/map",
    "/map/0/14_28.jpg", "/api/routes/shared-route/export", "/app.js", "/api/lan"].map((p) =>
    fetch(p, { cache: "no-store" }).then(async (r) => [p, r.status, await r.text()]))).then((rs) =>
    rs.filter(([, st, body]) => st !== 403 || body.includes("Shared") || body.includes("tracking")).map((r) => r[0] + " " + r[1]))`); return refusedAll.length === 0; }, () => refusedAll.join(", "));
  await shot(phone, "phone-pair.png");

  // A wrong code is refused and counted on the PC.
  const wrong = (c) => String((Number(c) + 1) % 1000000).padStart(6, "0");
  const msg = () => text(phone, "#pair-msg");
  // Types a code and presses Pair, as a player would.
  const enter = async (code) => {
    await phone.clickSel("#pair-code");
    await phone.eval(`document.getElementById("pair-code").select()`);
    await phone.call("Input.insertText", { text: code });
    await phone.clickSel("#pair-go");
  };
  await enter(wrong(v.code));
  await phone.waitFor(`document.getElementById("pair-msg").textContent.includes("tries left")`);
  await check("wrong code refused", async () => (await msg()).includes("wrong or expired code (4 tries left)"), async () => await msg());
  await check("PC counts the wrong code", async () => await a.waitFor(`document.getElementById("lan-tries").textContent.includes("1 of 5")`, 5000));

  // The right code, read off the PC page: the phone has the map.
  const code = (await text(a, "#lan-code")).replace(/\s/g, "");
  await phone.eval(`document.getElementById("pair-name").value = "Test phone"; 0`);
  await enter(code);
  const onMap = `document.readyState !== "loading" && typeof codexPlan === "object" && document.getElementById("status").textContent === "Tracking"`;
  await check("right code pairs: phone shows the map", async () => await phone.waitFor(onMap, OPEN_MS));
  await phone.idle();
  await check("PC lists the phone and has a new code", async () => await a.waitFor(`codexLan.view.devices.length === 1
    && codexLan.view.devices[0].name === "Test phone" && codexLan.view.code !== ${JSON.stringify(code)}
    && document.querySelector("#devices .device-name").textContent === "Test phone"`, 5000));
  const cookies = (await phone.call("Network.getAllCookies")).result?.cookies
    ?? (await phone.call("Storage.getCookies")).result?.cookies ?? [];
  const c = cookies.find((k) => k.name === "codex_device");
  check("device cookie is HttpOnly and SameSite=Strict", !!c && c.httpOnly && c.sameSite === "Strict" && c.path === "/",
    c ? `httpOnly ${c.httpOnly} sameSite ${c.sameSite}` : "no cookie");
  const devicesFile = readFileSync(join(dataDir, "devices.json"), "utf8");
  check("devices.json keeps a hash of the token, not the token", !!c && !devicesFile.includes(c.value)
    && devicesFile.includes(createHash("sha256").update(c.value).digest("hex")));
  await check("phone has no Devices tab", async () => !(await visible(phone, "#tab-devices")));
  await check("phone sees the same route", async () => (await rowCount(phone)) === 3
    && (await phone.eval(`document.getElementById("route-select").selectedOptions[0].textContent + " (" + $("wp-count").textContent + ")"`)) === "Shared route (3)");
  await a.clickSel("#tab-route");
  await routeSettings(a);
  await a.type("#route-name", "Shared route, renamed");
  await a.idle();
  await check("phone follows a change on the PC live", async () => await phone.waitFor(
    `document.getElementById("route-select").selectedOptions[0].textContent === "Shared route, renamed" && $("wp-count").textContent === "3"`, 5000));
  let pos = await phone.eval(`fetch("/api/position", { cache: "no-store" }).then((r) => r.json())`);
  await check("phone gets the live position", async () => { pos = await phone.eval(`fetch("/api/position", { cache: "no-store" }).then((r) => r.json())`); return pos.status === "tracking" && !!pos.map; });
  await shot(phone, "phone-map.png");

  // Removed on the PC (Remove asks twice): back to the pairing screen.
  await a.clickSel("#tab-devices");
  await a.clickSel(".device-remove");
  await a.clickSel(".device-remove");
  await check("removed device is back at the pairing screen", async () => await phone.waitFor(onPairing, 5000));
  await check("PC lists no devices", async () => await a.waitFor(`codexLan.view.devices.length === 0
    && !document.getElementById("devices-empty").hidden`, 5000));
  await check("removed device gets no data", async () => (await phone.eval(`fetch("/api/data").then((r) => r.status)`)) === 403);

  // Five wrong codes pause pairing; the PC page says why; New code lifts it.
  const now = (await a.eval("codexLan.view")).code;
  for (let i = 0; i < 5; i++) {
    const before = await msg();
    await enter(wrong(now));
    await phone.waitFor(`document.getElementById("pair-msg").textContent !== ${JSON.stringify(before)}
      && !document.getElementById("pair-go").disabled`, 5000);
  }
  await check("5th wrong code pauses pairing", async () => (await msg()).includes("pairing is now paused"), async () => await msg());
  await enter(now);
  await phone.waitFor(`!document.getElementById("pair-go").disabled`);
  await sleep(300);
  await check("right code refused while paused", async () => (await msg()).includes("paused after 5 wrong codes"), async () => await msg());
  await check("PC page says pairing is paused and why", async () => await a.waitFor(`!document.getElementById("lan-paused").hidden
    && document.getElementById("lan-paused").textContent.includes("5 wrong codes")
    && document.getElementById("lan-qr").hidden`, 5000));
  await shot(a, "page-devices-paused.png");
  await a.clickSel("#lan-new-code");
  await check("New code lifts the pause", async () => await a.waitFor(`document.getElementById("lan-paused").hidden
    && !!codexLan.view.code && !document.getElementById("lan-qr").hidden`, 5000));

  // Pairing in one step from the QR code's address (code in the fragment).
  const qrCode = await a.eval("codexLan.view.code");
  await phone.call("Page.navigate", { url: "about:blank" });
  await sleep(200);
  await phone.call("Page.navigate", { url: `${lanBase}/#code=${qrCode}` });
  await check("QR code address pairs in one step", async () => await phone.waitFor(onMap, OPEN_MS));
  await check("code taken out of the address bar", async () => (await phone.eval("location.hash")) === "");
  await phone.idle();

  // LAN off on the PC: the phone is cut off and says so; the LAN address
  // refuses connections; this PC keeps working.
  await a.clickSel("#lan-on");
  await a.waitFor(`codexLan.view.enabled === false`);
  await check("phone says LAN access is off", async () => await phone.waitFor(`!document.getElementById("cutoff").hidden
    && document.getElementById("cutoff").textContent.includes("switched off")`, 5000));
  await check("LAN off: the LAN address refuses connections again", async () => await refused(`${lanBase}/`));
  const local = await a.eval(`fetch("/api/position", { cache: "no-store" }).then((r) => r.json())`);
  await check("this PC keeps working", async () => local.status === "tracking" && (await visible(a, "#lan-off-text")));
  check("LAN off is saved, pairings kept", readFileSync(join(dataDir, "config.toml"), "utf8").includes("enabled = false")
    && JSON.parse(readFileSync(join(dataDir, "devices.json"), "utf8")).devices.length === 1);
  await shot(phone, "phone-lan-off.png");
  await phone.close();
  await a.close();
}

// --- windows: as on Windows, data folder not writable ---------------------------

async function windows() {
  const a = await openPage(`${base}/?zoom=0`);
  let d = await a.data();
  await check("/api/data says the data folder cannot be written", async () => { d = await a.data(); return !!d.folder_error; }, () => d.folder_error || "");
  await check("page notice: routes and markers cannot be saved", async () => await a.waitFor(`!document.getElementById("notice").hidden
    && document.getElementById("notice-text").textContent.includes("Your routes and markers cannot be saved")`, 5000));
  await check("page notice: the mods an unpacked zip took out of a profile were put back, restart",
    async () => await a.waitFor(`document.getElementById("notice-text").textContent.includes("Your other mods were put back into the profile")
      && document.getElementById("notice-text").textContent.includes("wayfarers-codex.me3 and with it the mods you added: mods/ui-mod")
      && document.getElementById("notice-text").textContent.includes("Restart the game to load them.")`, 5000));
  check("the profile has the player's package back, after ours",
    readFileSync(join(outDir, "profiles", "wayfarers-codex.me3"), "utf8").endsWith("path = 'wayfarers_codex.dll'\n\n[[packages]]\nid = 'ui'\npath = 'mods/ui-mod'\n"));
  await check("the live position still shows", async () => (await text(a, "#status")) === "Tracking");
  const saved = await a.eval(`api("POST", "/api/routes", { name: "Unsaved" }).then(() => "saved", (e) => String(e))`);
  check("saving a route fails with a message, no crash", saved !== "saved", saved);
  await shot(a, "page-readonly.png");
  await a.clickSel("#tab-devices");
  await a.waitFor(`codexLan.view !== null`);
  const v = await a.eval("codexLan.view");
  await check("Windows firewall hint (not Linux')", async () => v.platform === "windows"
    && (await a.eval(`document.getElementById("lan-firewall").hidden && !document.getElementById("lan-firewall-windows").hidden`)));
  await a.close();
}

// --- maps: tabs, following the player's map, a route across maps --------------

// The preview's walks on the other maps: 40 m circles at the Siofra River
// grace (underground) and the Gravesite Plain grace (DLC), in map pixels.
const UG = { x: 5018, y: 6293 }, DLC = { x: 4472, y: 5960 }, R2 = 40;
const onCircle = (c, deg) => ({
  x: c.x + R2 * Math.cos((deg * Math.PI) / 180),
  y: c.y - R2 * Math.sin((deg * Math.PI) / 180),
});

// --- items: the item layer with a made-up list --------------------------------

async function itemsPhase() {
  const pickedFile = dataDir;
  const pick = (flags) => writeFileSync(pickedFile, `${flags.join(" ")}\n`);
  pick([102, 201]);
  const a = await openPage(`${base}/?zoom=1&items=1`);
  await a.waitFor(`codexItems.items.file && codexItems.items.known`);
  // Finding 44: the picked-up flags come only through the stream (first all
  // of them, then the changes); no request's older answer can replace them.
  await check("items: the page asks for no picked list by request", async () => await a.eval(`!performance.getEntriesByType("resource").some((r) => r.name.includes("/api/items/picked"))`));
  await a.eval(`followBox.checked = false; map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
  await sleep(300);
  const P = {
    101: { x: CX - 40, y: CY }, 102: { x: CX, y: CY - 40 }, 103: { x: CX + 40, y: CY },
    104: { x: CX, y: CY + 40 }, 105: { x: CX - 80, y: CY - 80 }, 106: { x: CX + 80, y: CY + 80 },
    107: { x: CX - 40, y: CY + 80 }, 108: { x: CX + 40, y: CY + 80 }, 109: { x: CX - 80, y: CY + 40 },
  };
  const CAVE = { x: CX + 120, y: CY - 100 };
  // Circle markers drawn: flag -> fill opacity.
  const dots = () => a.eval(`Object.fromEntries(codexItems.itemLayer.getLayers()
    .filter((l) => l instanceof L.CircleMarker)
    .map((l) => [l.getLatLng().lng.toFixed(1) + "," + (-l.getLatLng().lat).toFixed(1),
      { fillOpacity: l.options.fillOpacity, fillColor: l.options.fillColor, color: l.options.color, weight: l.options.weight,
        icon: l.options.icon, iconId: l.options.iconId, unknown: l.options.unknown }]))`);
  // The colour the items canvas shows in the middle of a marker.
  const pixelAt = (p) => a.eval(`(() => {
    const c = document.querySelector(".leaflet-items-pane canvas");
    const q = map.latLngToContainerPoint(ll(${p.x}, ${p.y}));
    const r = c.getBoundingClientRect(), m = document.getElementById("map").getBoundingClientRect();
    const k = c.width / r.width;
    return [...c.getContext("2d").getImageData(Math.round((q.x + m.left - r.left) * k), Math.round((q.y + m.top - r.top) * k), 1, 1).data];
  })()`);
  const iconColor = (n) => [40 + 12 * n, 200 - 10 * n, 90];
  const isColor = (px, c) => px[3] > 240 && c.every((v, i) => Math.abs(px[i] - v) <= 6);
  const settings = () => a.eval(`fetch("/api/items/settings", { cache: "no-store" }).then((r) => r.json())`);
  const results = () => a.eval(`[...document.querySelectorAll("#items-results li")].map((li) => ({
    text: li.querySelector(".result-name").textContent, where: li.querySelector(".result-where").textContent,
    icon: li.querySelector(".item-icon")?.dataset.icon ?? null, picked: li.classList.contains("picked"),
    tick: li.querySelector(".result-state").textContent }))`);
  const dotAt = (all, p) => all[`${p.x.toFixed(1)},${p.y.toFixed(1)}`];
  const mapCount = (n) => a.eval(`[...document.querySelectorAll("#items-maps li")]
    .find((li) => li.textContent.startsWith(MAP_TITLE["${n}"]))?.querySelector(".count").textContent ?? null`);
  const noMapCount = () => a.eval(`document.querySelector('#items-maps li[data-map="none"] .count')?.textContent ?? null`);
  const noPlace = () => a.eval(`[...document.querySelectorAll("#items-noplace li")].map((li) => li.textContent)`);
  const catCount = (c) => text(a, `#items-cats .count[data-cat="${c}"]`);
  const srcCount = (c) => text(a, `#items-srcs .count[data-src="${c}"]`);
  const dungeonLabel = () => a.eval(`document.querySelector(".item-dungeon")?.textContent ?? null`);
  const popup = () => a.eval(`document.querySelector(".item-popup .leaflet-popup-content")?.textContent ?? null`);
  const popupLinks = () => a.eval(`[...document.querySelectorAll(".item-popup a[href^='https']")].map((x) => x.href)`);
  // Opening a popup may pan the map: let that end before the next click.
  // A popup with a description is tall and pans far: back to the start.
  const closePopup = async () => {
    await a.eval("map.closePopup(); 0");
    await sleep(400);
    await a.eval(`map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
    await sleep(200);
  };

  await check("items: spoiler-free mode off by default, names shown", async () => !(await a.eval(`$("items-spoiler").checked`)));
  await check("items: Items tab opened by ?items=1, list loaded", async () => (await visible(a, "#pane-items"))
    && (await text(a, "#items-state")).startsWith("15 items"), async () => await text(a, "#items-state"));
  await a.waitFor(`!!codexItems.items.icons && codexItems.items.settingsRev != null`, 5000);
  await sleep(200);
  let d = await dots();
  // Bulk categories are hidden at first: the rune (102) is not on the map.
  const groupNote = (g) => text(a, `#items-cats details[data-group="${g}"] .group-off`);
  await check("items: bulk categories hidden at first (runes, crafting materials, arrows, multiplayer)", async () => Object.keys(d).length === 8
    && !dotAt(d, P[102]) && (await settings()).hidden === null
    && !(await a.eval(`$("items-cat-runes").checked || $("items-cat-crafting_materials").checked || $("items-cat-ammunition").checked`))
    && (await a.eval(`$("items-cat-weapons").checked`)) && (await groupNote("materials")) === "3 hidden"
    && (await dungeonLabel()) === "0/1",
    async () => `${Object.keys(d).length} markers, materials: ${await groupNote("materials")}, cave ${await dungeonLabel()}`);
  await check("items: categories in five groups, each with the game's icon and found / total", async () => (await a.eval(`document.querySelectorAll("#items-cats details.items-group").length`)) === 5
    && (await a.eval(`document.querySelector('#items-cats li[data-cat="weapons"] .item-icon')?.dataset.icon`)) === "700"
    && (await a.eval(`document.querySelector('#items-cats li[data-cat="sorceries"] .swatch') !== null`))
    && (await catCount("runes")) === "1 / 2" && (await text(a, `#items-cats .count[data-group="equipment"]`)) === "0 / 3",
    async () => `equipment ${await text(a, '#items-cats .count[data-group="equipment"]')}, runes ${await catCount("runes")}`);
  await a.clickSel("#items-cats-all");
  await sleep(300);
  d = await dots();
  await check("items: 'show all' shows every category and the server keeps the choice", async () => Object.keys(d).length === 9 && !!dotAt(d, P[102])
    && JSON.stringify((await settings()).hidden) === "[]" && (await groupNote("materials")) === null,
    async () => JSON.stringify(await settings()));
  // Icons: each marker draws its item's picture; one without (999) is a dot.
  const order = await a.eval(`[300, 700, 50].map((id) => codexItems.items.icons.index.get(id))`);
  const px = [await pixelAt(P[101]), await pixelAt(P[103]), await pixelAt(P[102])];
  check("items: icon set loaded, markers carry their item's icon", dotAt(d, P[101]).iconId === 300 && dotAt(d, P[103]).iconId === 700
    && dotAt(d, P[107]).iconId === 702 && dotAt(d, P[101]).icon === order[0],
    `icons ${await a.eval("codexItems.items.icons.index.size")}, ${JSON.stringify(dotAt(d, P[101]))}`);
  check("items: the canvas shows the icons (a picked-up one faded)", isColor(px[0], iconColor(order[0])) && isColor(px[1], iconColor(order[1]))
    && !isColor(px[2], iconColor(order[2])), JSON.stringify(px));
  await check("items: one marker per item place on the map shown (9), canvas", async () => Object.keys(d).length === 9
    && (await a.eval(`!!document.querySelector(".leaflet-items-pane canvas")`)), Object.keys(d).join(" | "));
  await check("items: counts per map", async () => (await mapCount("overworld")) === "2 / 13" && (await mapCount("dlc")) === "0 / 1"
    && (await mapCount("underground")) === null && (await noMapCount()) === "0 / 1",
    async () => `${await mapCount("overworld")}, dlc ${await mapCount("dlc")}, no map ${await noMapCount()}`);
  await check("items: counts per category on this map", async () => (await catCount("runes")) === "1 / 2"
    && (await catCount("weapons")) === "0 / 2" && (await catCount("key_items")) === "0 / 3"
    && (await catCount("bell_bearings")) === "0 / 1" && (await catCount("ammunition")) === "0 / 1"
    && (await text(a, `#items-cats .count[data-group="key"]`)) === "0 / 5",
    async () => `runes ${await catCount("runes")} weapons ${await catCount("weapons")} key ${await catCount("key_items")}`);
  await check("items: cave entrance with its count", async () => (await dungeonLabel()) === "1/3", async () => await dungeonLabel());
  check("items: picked-up item faded (default)", dotAt(d, P[102]).fillOpacity < 0.5 && dotAt(d, P[101]).fillOpacity > 0.9);
  // Sources: counts on this map, rings, the filter.
  await check("items: counts per source (a list of format 1 has none: its kind tells)", async () => (await srcCount("treasure")) === "2 / 8"
    && (await srcCount("enemy")) === "0 / 1" && (await srcCount("boss")) === "0 / 1" && (await srcCount("npc")) === "0 / 2"
    && (await srcCount("map_fragment")) === "0 / 1",
    async () => ["treasure", "enemy", "boss", "npc", "map_fragment"].map((x) => `${x} ${d[x]}`).join() + (await text(a, "#items-srcs")));
  let ring = await a.eval("RING_COLOR");
  await check("items: bosses and map fragments have a ring, others not", async () => { ring = await a.eval("RING_COLOR"); return dotAt(d, P[107]).color === ring.boss
    && dotAt(d, P[108]).color === ring.map_fragment && dotAt(d, P[107]).weight > 2
    && dotAt(d, P[109]).weight < 2 && dotAt(d, P[101]).color === "#15130f"; },
    () => JSON.stringify([dotAt(d, P[107]), dotAt(d, P[108]), dotAt(d, P[109])]));
  await a.clickSel('#items-srcs input[data-src="boss"]');
  d = await dots();
  await check("items: source filter hides boss rewards, counts follow", async () => Object.keys(d).length === 8 && !dotAt(d, P[107])
    && (await mapCount("overworld")) === "2 / 12" && (await catCount("weapons")) === "0 / 1",
    async () => `${Object.keys(d).length} markers, ${await mapCount("overworld")}, weapons ${await catCount("weapons")}`);
  await a.clickSel('#items-srcs input[data-src="boss"]');
  // Quest rewards without a place: listed, no marker, counted.
  d = await dots();
  let np = await noPlace();
  await check("items: quest rewards without a place listed without a marker", async () => np.length === 2
    && np[0].includes("Quest Seed") && np[0].includes("Overworld") && np[1].includes("Quest Charm") && np[1].includes("no map")
    && Object.keys(d).length === 9 && (await visible(a, "#items-noplace-title")), np.join(" | "));
  await a.clickSel('#items-srcs input[data-src="npc"]');
  await check("items: source filter hides quest rewards too", async () => (await noPlace()).length === 0 && (await mapCount("overworld")) === "2 / 11"
    && (await noMapCount()) === "0 / 0" && !(await visible(a, "#items-noplace-title")), async () => `${await mapCount("overworld")}, ${await noMapCount()}`);
  await a.clickSel('#items-srcs input[data-src="npc"]');
  await a.clickSel("#items-hide-found");
  d = await dots();
  await check("items: 'Hide picked up' hides them, counts stay", async () => Object.keys(d).length === 8 && !dotAt(d, P[102]) && (await mapCount("overworld")) === "2 / 13"
    && (await a.eval(`getComputedStyle($("items-hide-found-label")).display !== "none" && $("items-hide-found-label").parentElement === $("items-search").parentElement`)));
  await a.clickSel("#items-hide-found");
  d = await dots();
  await check("items: switch off: picked up shown again, faded", async () => { d = await dots(); return Object.keys(d).length === 9 && dotAt(d, P[102]).fillOpacity < 0.5; });

  // Category filter.
  await a.clickSel('#items-cats input[data-cat="runes"]');
  d = await dots();
  await check("items: category filter hides runes, counts follow", async () => Object.keys(d).length === 8 && !dotAt(d, P[102])
    && (await mapCount("overworld")) === "1 / 11" && (await dungeonLabel()) === "1/2",
    async () => `${Object.keys(d).length} markers, ${await mapCount("overworld")}, cave ${await dungeonLabel()}`);
  await a.clickSel('#items-cats input[data-cat="runes"]');
  // A group: hide and show all of it, fold it (kept in this browser).
  // The list is drawn again when the server has the setting: a click
  // during that is lost.
  const groupIs = (note) => a.waitFor(`(document.querySelector('#items-cats details[data-group="equipment"] .group-off')?.textContent || "") === ${JSON.stringify(note)}`, 5000);
  await a.idle();
  await a.clickSel('#items-cats button[data-group-toggle="equipment"]');
  await groupIs("hidden");
  await a.idle();
  d = await dots();
  await check("items: a group's 'hide' hides its categories", async () => Object.keys(d).length === 7 && !dotAt(d, P[103]) && !dotAt(d, P[107])
    && (await groupNote("equipment")) === "hidden" && (await settings()).hidden.join() === "weapons,shields,ammunition,armour,talismans",
    async () => `${Object.keys(d).length} markers, ${(await settings()).hidden}`);
  await a.clickSel('#items-cats button[data-group-toggle="equipment"]');
  await groupIs("");
  await a.idle();
  await a.clickSel('#items-cats details[data-group="magic"] > summary .group-title');
  await sleep(200);
  d = await dots();
  await check("items: a group shown again; a folded group stays folded", async () => Object.keys(d).length === 9
    && !(await a.eval(`document.querySelector('#items-cats details[data-group="magic"]').open`))
    && (await a.eval(`JSON.parse(localStorage.getItem("wayfarers-codex-items")).folded.magic`)) === true
    && (await a.eval(`document.querySelector('#items-cats details[data-group="key"]').open`)));
  await a.clickSel("#items-cats-none");
  await sleep(200);
  d = await dots();
  await check("items: 'hide all' empties the map, the counts stay", async () => Object.keys(d).length === 0 && (await dungeonLabel()) === null
    && (await mapCount("overworld")) === "0 / 0" && (await catCount("weapons")) === "0 / 2", async () => `${Object.keys(d).length} markers, ${await mapCount("overworld")}`);
  // The search looks in every category, hidden or not, and on all maps.
  await a.type("#items-search", "blade");
  await sleep(200);
  d = await dots();
  await check("items: search finds an item of a hidden category and shows it", async () => { d = await dots(); return Object.keys(d).length === 1 && !!dotAt(d, P[103]); });
  await a.type("#items-search", "");
  await a.clickSel("#items-cats-all");
  await sleep(200);

  // Search.
  await a.type("#items-search", "blade");
  await sleep(200);
  d = await dots();
  await check("items: search by name", async () => Object.keys(d).length === 1 && !!dotAt(d, P[103])
    && (await a.eval(`document.querySelectorAll("#items-results li").length`)) === 1
    && (await text(a, "#items-results li")).includes("Test Blade"), async () => await text(a, "#items-results"));
  let rs = await results();
  await check("items: a result shows icon, name, category and map", async () => { rs = await results(); return rs[0]?.icon === "700" && rs[0].text === "Test Blade, Test Arrow ×10"
    && rs[0].where === "Overworld · Weapons" && !rs[0].picked; }, () => JSON.stringify(rs));
  await a.type("#items-search", "rune");
  await sleep(200);
  rs = await results();
  await check("items: results say picked up, not picked up first", async () => { rs = await results(); return rs.length === 2 && rs[0].text === "Cave Rune" && rs[0].where === "Overworld · Test Cave · Runes"
    && rs[1].text === "Test Rune [2]" && rs[1].picked && rs[1].tick === "✓" && rs[0].tick === ""; }, () => JSON.stringify(rs));
  await a.clickSel("#items-results li:first-child button");
  await a.waitFor(`!!document.querySelector(".item-popup")`, 3000);
  await check("items: a result in a cave opens the cave's list with the item marked", async () => (await popup())?.includes("Test Cave")
    && (await a.eval(`document.querySelector(".item-popup li.flash")?.textContent`)) === "Cave Rune", async () => await popup());
  await closePopup();
  await a.type("#items-search", "shadow");
  await sleep(200);
  rs = await results();
  await check("items: search across all maps (an item in the Realm of Shadow, no icon in the set)", async () => { rs = await results(); return rs.length === 1
    && rs[0].where === "Realm of Shadow · Consumables" && rs[0].icon === null; }, () => JSON.stringify(rs));
  await a.clickSel("#items-results li button");
  await a.waitFor(`shownMap === "dlc" && !!document.querySelector(".item-popup")`, 3000);
  await sleep(500); // the map pans the popup into view
  d = await dots();
  await check("items: the result jumps to the item on its map and opens its popup", async () => (await a.eval("shownMap")) === "dlc"
    && (await popup())?.includes("Shadow Item")
    // The item is in view; the map moved on from it only to bring the popup
    // clear of the "You are on the … map" note (stage 24b).
    && (await a.eval(`(() => { const p = map.latLngToContainerPoint(ll(5400, 4900)), s = map.getSize(); const w = $("where");
      const top = document.querySelector(".item-popup .leaflet-popup-content-wrapper").getBoundingClientRect().top;
      return p.x > 0 && p.x < s.x && p.y > 0 && p.y < s.y && Math.abs(p.x - s.x / 2) < 2 && (w.hidden || top >= w.getBoundingClientRect().bottom); })()`))
    && Object.values(d).length === 1 && Object.values(d)[0].icon === -1 && !Object.values(d)[0].unknown,
    async () => `${await a.eval("shownMap")}: ${await popup()} ${JSON.stringify(d)} centre ${await a.eval(`map.getCenter().lng.toFixed(0) + "," + (-map.getCenter().lat).toFixed(0)`)}`);
  await closePopup();
  await a.eval(`pickMap("overworld"); map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
  await sleep(300);
  await a.type("#items-search", "cave");
  await sleep(200);
  await check("items: search finds items in a cave", async () => (await a.eval(`document.querySelectorAll("#items-results li").length`)) === 3,
    async () => await text(a, "#items-results-note"));
  await a.type("#items-search", "test boss");
  await sleep(200);
  await check("items: search by boss name", async () => (await a.eval(`document.querySelectorAll("#items-results li").length`)) === 1
    && (await text(a, "#items-results li")).includes("Boss Halberd (Test Boss)"), async () => await text(a, "#items-results"));
  await a.type("#items-search", "quest");
  await sleep(200);
  const view = await a.eval(`[shownMap, map.getCenter().lat.toFixed(1)].join()`);
  await check("items: search finds quest rewards without a place", async () => (await a.eval(`document.querySelectorAll("#items-results li").length`)) === 2
    && (await text(a, "#items-results")).includes("place not known") && (await text(a, "#items-results")).includes("No map"),
    async () => await text(a, "#items-results"));
  await a.clickSel("#items-results li:last-child button");
  await sleep(200);
  await check("items: a quest reward found shows in the list, the map stays", async () => (await a.eval(`[shownMap, map.getCenter().lat.toFixed(1)].join()`)) === view
    && (await a.eval(`!!document.querySelector('#items-noplace li.flash[data-flag="111"]')`)), view);
  await a.type("#items-search", "");
  await sleep(200);

  // Live pickup through the server's event stream.
  const t0 = Date.now();
  pick([102, 201, 103]);
  const live = await a.waitFor(`codexItems.items.picked.has(103)`, 5000);
  const ms = Date.now() - t0;
  await sleep(150);
  d = await dots();
  await check("items: picked up live (event stream), marker fades, counts change", async () => live && dotAt(d, P[103]).fillOpacity < 0.5
    && (await mapCount("overworld")) === "3 / 13" && (await catCount("weapons")) === "1 / 2", `${ms} ms`);
  pick([102, 201, 103, 111]);
  await a.waitFor(`codexItems.items.picked.has(111)`, 5000);
  await sleep(150);
  np = await noPlace();
  await check("items: a quest reward picked up live, ticked and counted", async () => np[1]?.startsWith("✓ Quest Charm") && (await noMapCount()) === "1 / 1",
    async () => `${np.join(" | ")}; ${await noMapCount()}`);

  // Popups: names as text, wiki link, alternates note.
  await a.clickMap(P[101]);
  await a.waitFor(`!!document.querySelector(".item-popup")`, 3000);
  let links = await popupLinks();
  await check("items: popup with name, kind and state", async () => (await popup())?.includes("Test Stone [1]")
    && (await popup()).includes("On the ground") && (await popup()).includes("Not picked up yet"), async () => await popup());
  await check("items: popup shows the icon large, the category and the game's description as text",
    async () => (await a.eval(`(() => { const i = document.querySelector(".item-popup .popup-icon"); return i && i.dataset.icon + " " + i.offsetWidth; })()`)) === "300 96"
    && (await text(a, ".item-popup .item-info")) === "Reinforce test armaments"
    && (await text(a, ".item-popup .item-caption")).includes("Second paragraph <i>as text</i>.")
    && (await text(a, ".item-popup .item-cat")) === "Smithing stones" && !(await a.eval(`!!document.querySelector(".item-popup i")`)),
    async () => await popup());
  await shot(a, "page-items-popup.png");
  check("items: wiki link (English)", links.length === 1 && links[0] === "https://eldenring.wiki.gg/wiki/Test_Stone_1", links.join());
  await closePopup();
  await a.clickMap(P[103]);
  await a.waitFor(`!!document.querySelector(".item-popup")`, 3000);
  await check("items: popup of a picked-up item", async () => (await popup())?.includes("✓ Picked up") && (await popup()).includes("In a chest"), async () => await popup());
  await check("items: two items in one place: each with icon, descriptions folded", async () => (await a.eval(`document.querySelectorAll(".item-popup .popup-icon").length`)) === 2
    && (await a.eval(`document.querySelectorAll(".item-popup details.item-more").length`)) === 1
    && (await text(a, ".item-popup li:nth-child(2) .item-info")) === "Ten made-up arrows", async () => await popup());
  await closePopup();
  await a.clickMap(P[105]);
  await a.waitFor(`!!document.querySelector(".item-popup")`, 3000);
  await check("items: item in two places says so", async () => (await popup())?.includes("Shown in 2 places"), async () => await popup());
  await closePopup();
  await a.clickMap(P[106]);
  await a.waitFor(`!!document.querySelector(".item-popup")`, 3000);
  await check("items: names are text, never HTML", async () => (await popup())?.includes("<b>Bold</b> & <img src=x onerror=alert(1)>")
    && !(await a.eval(`!!document.querySelector(".item-popup b, .item-popup img")`)), async () => await popup());
  await closePopup();
  await a.clickMap(P[107]);
  await a.waitFor(`!!document.querySelector(".item-popup")`, 3000);
  await check("items: boss reward popup names the boss", async () => (await popup())?.includes("Boss Halberd")
    && (await popup()).includes("Reward for defeating Test Boss"), async () => await popup());
  await closePopup();
  await a.clickMap(P[109]);
  await a.waitFor(`!!document.querySelector(".item-popup")`, 3000);
  await check("items: NPC gift popup names the NPC", async () => (await popup())?.includes("Given by Test Maiden"), async () => await popup());
  await closePopup();
  await a.clickMap(P[108]);
  await a.waitFor(`!!document.querySelector(".item-popup")`, 3000);
  await check("items: map fragment popup", async () => (await popup())?.includes("Map fragment") && !(await popup()).includes("In a chest"), async () => await popup());
  await closePopup();
  await shot(a, "page-items.png");

  // The cave: its popup counts.
  const cs = await a.screenOf(CAVE);
  await a.click(cs.x, cs.y);
  await a.waitFor(`!!document.querySelector(".item-popup")`, 3000);
  await check("items: cave popup '3 items, 1 picked up'", async () => (await popup())?.includes("Test Cave") && (await popup()).includes("3 items, 1 picked up"), async () => await popup());
  await closePopup();
  // The same at the map's top edge: the items' canvas lies under the label
  // there too. (Come to by a change of zoom: the labels are stacked by how
  // far below the edge of that moment they lie. Beside the middle, where the
  // name of the area stands.)
  await a.eval(`map.setView(ll(${CAVE.x} + map.getSize().x / 8, ${CAVE.y} + map.getSize().y / 4 - 20), 0, { animate: false }); map.setZoom(1, { animate: false }); 0`);
  await a.clickMap(CAVE);
  await check("items: a cave's label at the map's top edge takes the click", async () => (await popup())?.includes("Test Cave"), popup);
  await closePopup();

  // Add to route from the popup.
  await a.clickMap(P[101]);
  await a.waitFor(`!!document.querySelector(".item-popup .item-add")`, 3000);
  await a.clickSel(".item-popup .item-add");
  await a.waitFor(`activeRoute()?.name === "Quick route" && activeRoute().waypoints.length === 1`, 5000);
  await a.idle();
  d = await a.data();
  const r = route(d);
  check("items: added to a new quick route from the popup", r?.name === "Quick route" && r.waypoints.length === 1
    && r.waypoints[0].name === "Test Stone [1]" && near(r.waypoints[0], P[101], 0.11) && r.waypoints[0].map === "overworld",
    r ? `${r.name}: ${r.waypoints.map((w) => `${w.name} ${fmtP(w)}`).join()}` : "no route");

  // Spoiler-free mode.
  await a.clickSel("#tab-items");
  await a.clickSel("#items-spoiler");
  d = await dots();
  const hidden = await a.eval("HIDDEN_COLOR");
  await check("items: spoiler-free: markers alike until picked up, counts stay", async () => dotAt(d, P[101]).fillColor === hidden
    && dotAt(d, P[104]).fillColor === hidden && dotAt(d, P[103]).fillColor !== hidden
    && dotAt(d, P[107]).fillColor === hidden && dotAt(d, P[107]).color === "#15130f" && dotAt(d, P[108]).color === "#15130f"
    && (await mapCount("overworld")) === "3 / 13" && (await catCount("weapons")) === "1 / 2" && (await srcCount("boss")) === "0 / 1",
    JSON.stringify([dotAt(d, P[107]), dotAt(d, P[108])]));
  // (101 has the route's waypoint on it now.) The route's bar lies at the
  // map's bottom since stage 40: the item is brought to the middle first.
  await a.eval(`map.panTo(ll(${P[104].x}, ${P[104].y}), { animate: false }); 0`);
  await sleep(300);
  await a.clickMap(P[104]);
  await a.waitFor(`!!document.querySelector(".item-popup")`, 3000);
  await check("items: spoiler-free: popup hides the name and the link", async () => (await popup())?.includes("Unknown item")
    && !(await popup()).includes("Bell Bearing") && (await popupLinks()).length === 0, async () => await popup());
  await closePopup();
  await a.clickMap(P[103]);
  await a.waitFor(`!!document.querySelector(".item-popup")`, 3000);
  await check("items: spoiler-free: a picked-up item keeps its name", async () => (await popup())?.includes("Test Blade"), async () => await popup());
  await closePopup();
  await a.clickMap(P[107]);
  await a.waitFor(`!!document.querySelector(".item-popup")`, 3000);
  await check("items: spoiler-free: the boss's name is hidden", async () => (await popup())?.includes("Reward for defeating a boss")
    && !(await popup()).includes("Test Boss") && !(await popup()).includes("Boss Halberd"), async () => await popup());
  await closePopup();
  await a.type("#items-search", "test boss");
  await sleep(200);
  await check("items: spoiler-free: search finds no boss not beaten", async () => (await a.eval(`document.querySelectorAll("#items-results li").length`)) === 0,
    async () => await text(a, "#items-results"));
  await a.type("#items-search", "stone");
  await sleep(200);
  await check("items: spoiler-free: search finds only items picked up", async () => (await a.eval(`document.querySelectorAll("#items-results li").length`)) === 0
    && (await text(a, "#items-results-note")).includes("spoiler-free"),
    async () => `${await a.eval('$("items-search").value')}: ${await text(a, "#items-results-note")} ${await text(a, "#items-results")}`);
  np = await noPlace();
  await check("items: spoiler-free: quest rewards not picked up are unnamed, counts stay", async () => np.length === 2 && np[0].startsWith("Unknown item")
    && !np[0].includes("Quest Seed") && np[1].includes("Quest Charm") && (await noMapCount()) === "1 / 1", np.join(" | "));
  await a.type("#items-search", "quest");
  await sleep(200);
  await check("items: spoiler-free: search finds only the quest reward picked up", async () => (await a.eval(`document.querySelectorAll("#items-results li").length`)) === 1
    && (await text(a, "#items-results")).includes("Quest Charm"), async () => await text(a, "#items-results"));
  await a.type("#items-search", "");
  await sleep(200);
  d = await dots();
  await check("items: spoiler-free: no icon until picked up (markers and the category list)", async () => dotAt(d, P[101]).icon === -1 && dotAt(d, P[101]).unknown
    && dotAt(d, P[107]).icon === -1 && dotAt(d, P[103]).iconId === 700 && !isColor(await pixelAt(P[101]), iconColor(order[0]))
    && (await a.eval(`document.querySelectorAll("#items-cats .item-icon").length`)) === 0, JSON.stringify(dotAt(d, P[101])));
  await a.clickMap(P[104]);
  await a.waitFor(`!!document.querySelector(".item-popup")`, 3000);
  await check("items: spoiler-free: popup without icon and description", async () => !(await a.eval(`!!document.querySelector(".item-popup .item-icon, .item-popup .item-caption, .item-popup .item-info")`))
    && !(await popup()).includes("made up"), async () => await popup());
  await closePopup();
  await a.clickMap(P[103]);
  await a.waitFor(`!!document.querySelector(".item-popup")`, 3000);
  await check("items: spoiler-free: a picked-up item shows its icon and description", async () => (await a.eval(`document.querySelector(".item-popup .popup-icon")?.dataset.icon`)) === "700"
    && (await popup()).includes("A blade made up for the page test."), async () => await popup());
  await closePopup();
  await shot(a, "page-items-spoiler.png");
  const kept = await openPage(`${base}/?zoom=1`);
  await check("items: spoiler-free setting kept in this browser", async () => await kept.eval(`$("items-spoiler").checked`));
  await kept.close();
  await a.activate();
  await a.clickSel("#items-spoiler");

  // Zoomed out: clusters.
  await a.eval(`map.setView(ll(${CX}, ${CY}), -4, { animate: false }); 0`);
  await sleep(300);
  let cl = await a.eval(`[...document.querySelectorAll(".item-cluster")].map((e) => e.textContent).join()`);
  await check("items: zoomed out, items close together are one cluster", async () => { cl = await a.eval(`[...document.querySelectorAll(".item-cluster")].map((e) => e.textContent).join()`); return cl.length > 0 && cl.split(",").every((n) => Number(n) >= 2); }, () => cl);
  let ci = await a.eval(`[...document.querySelectorAll(".item-cluster .cluster-icon")].map((e) => e.dataset.icon)`);
  await check("items: far out a cluster shows its count only", async () => { ci = await a.eval(`[...document.querySelectorAll(".item-cluster .cluster-icon")].map((e) => e.dataset.icon)`); return ci.length === 0; }, () => ci.join());
  await a.eval(`map.setView(ll(${CX}, ${CY}), -1.5, { animate: false }); 0`);
  await sleep(300);
  let ci2 = await a.eval(`[...document.querySelectorAll(".item-cluster.with-icons")].map((c) =>
    ({ n: Number(c.querySelector(".cluster-count").textContent), icons: [...c.querySelectorAll(".cluster-icon")].map((e) => e.dataset.icon) }))`);
  await check("items: nearer, a cluster shows its count and the icons of its most common categories (up to two)", async () => { ci2 = await a.eval(`[...document.querySelectorAll(".item-cluster.with-icons")].map((c) =>
    ({ n: Number(c.querySelector(".cluster-count").textContent), icons: [...c.querySelectorAll(".cluster-icon")].map((e) => e.dataset.icon) }))`); return ci2.length >= 1
    && ci2.every((c) => c.n >= 2 && c.icons.length >= 1 && c.icons.length <= 2); }, () => JSON.stringify(ci2));
  await shot(a, "page-items-clusters.png");
  // Left for the next start: runes hidden (checked in config.toml).
  await a.clickSel('#items-cats input[data-cat="runes"]');
  await sleep(300);
  await check("items: the hidden categories are kept by the server", async () => (await settings()).hidden.join() === "runes", async () => JSON.stringify(await settings()));
  const again = await openPage(`${base}/?zoom=1&items=1`);
  await again.waitFor(`codexItems.items.file && codexItems.items.settingsRev != null`);
  await sleep(300);
  await check("items: another page shows the same hidden categories", async () => !(await again.eval(`$("items-cat-runes").checked`))
    && (await again.eval(`$("items-cat-crafting_materials").checked`)));
  await again.close();
  // A phone's first minute (stage 41): the panel is built only while it
  // can be seen, and moving within the area drawn draws no marker again.
  await a.eval(`showTab("route"); $("items-cats").firstElementChild.dataset.mark = "1"; hooks.items.forEach((f) => f(items.status)); 0`);
  await sleep(200);
  await check("items: a status while the Items tab is hidden leaves its panel alone (built later)",
    async () => await a.eval(`$("items-cats").firstElementChild?.dataset.mark === "1" && items.panelStale === true`));
  await a.eval(`showTab("items"); 0`);
  await check("items: ... and the panel is built when the tab opens",
    async () => await a.waitFor(`$("items-cats").firstElementChild?.dataset.mark !== "1" && !items.panelStale`, 2000));
  await a.eval(`window.firstMarker = codexItems.itemLayer.getLayers()[0]; map.panBy([20, 15], { animate: false }); 0`);
  await sleep(300);
  await check("items: a small move keeps the markers drawn", async () => await a.eval(`codexItems.itemLayer.getLayers().includes(window.firstMarker)`));
  await a.eval(`map.setZoom(map.getZoom() + 1, { animate: false }); 0`);
  await sleep(400);
  await check("items: ... and a zoom draws them again", async () => await a.eval(`!codexItems.itemLayer.getLayers().includes(window.firstMarker)`));
  // Two pickups at one spot (a chest with two): both can be seen and
  // clicked, the first at its spot (stage 68).
  let pair = await a.eval(`(() => {
    const list = items.markers[shownMap];
    const seen = list.filter((m) => visible(m.e) && map.getBounds().contains(ll(m.x, m.y)));
    const m = seen[0], e = seen.map((q) => q.e).find((q) => q.flag !== m.e.flag);
    list.push({ ...m, e });
    codexItems.redraw(false);
    list.pop();
    const px = (q) => map.latLngToContainerPoint(q.getLatLng());
    const all = codexItems.itemLayer.getLayers().filter((q) => q.flag);
    const first = all.find((q) => q.flag === m.e.flag), both = all.filter((q) => q.flag === e.flag);
    const at = map.latLngToContainerPoint(ll(m.x, m.y));
    const near = Math.min(...both.map((q) => px(q).distanceTo(at)));
    codexItems.redraw(false);
    return { first: px(first).distanceTo(at), near, size: first.options.size };
  })()`);
  await check("items: two pickups at one spot are drawn side by side",
    async () => { pair = await a.eval(`(() => {
    const list = items.markers[shownMap];
    const seen = list.filter((m) => visible(m.e) && map.getBounds().contains(ll(m.x, m.y)));
    const m = seen[0], e = seen.map((q) => q.e).find((q) => q.flag !== m.e.flag);
    list.push({ ...m, e });
    codexItems.redraw(false);
    list.pop();
    const px = (q) => map.latLngToContainerPoint(q.getLatLng());
    const all = codexItems.itemLayer.getLayers().filter((q) => q.flag);
    const first = all.find((q) => q.flag === m.e.flag), both = all.filter((q) => q.flag === e.flag);
    const at = map.latLngToContainerPoint(ll(m.x, m.y));
    const near = Math.min(...both.map((q) => px(q).distanceTo(at)));
    codexItems.redraw(false);
    return { first: px(first).distanceTo(at), near, size: first.options.size };
  })()`); return pair.first < 1 && pair.near >= pair.size && pair.near < 2 * pair.size; }, () => JSON.stringify(pair));
  await a.close();
}

// One search over items and places: the made-up item list and the made-up
// places together.
async function searchPhase() {
  const a = await openPage(`${base}/?zoom=1&items=1`);
  await a.waitFor(`codexItems.items.file && codexItems.items.known && !!codexItems.items.icons && codexPlaces.places.file && codexPlaces.places.known && codexPlaces.places.symbols.size > 0`);
  await a.eval(`followBox.checked = false; map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
  const rows = () => a.eval(`[...document.querySelectorAll("#items-results li")].map((li) => li.classList.contains("result-divider")
    ? { divider: li.textContent }
    : { place: li.dataset.place ?? null, flag: li.dataset.flag ?? null, name: li.querySelector(".result-name").textContent,
        where: li.querySelector(".result-where").textContent, tick: li.querySelector(".result-state").textContent,
        symbol: li.querySelector("img.result-symbol")?.getAttribute("src") ?? null, shape: !!li.querySelector("span.result-symbol") })`);
  await a.type("#items-search", "test");
  await sleep(300);
  let r = await rows();
  const div = r.findIndex((x) => x.divider);
  const pl = r.filter((x) => x.place);
  const by = (name) => pl.find((x) => x.name === name);
  await check("search: items first, then the places under their own heading", async () => div >= 5 && r.slice(0, div).every((x) => x.flag) && r[div].divider === "Places (5)"
    && r.slice(div + 1).every((x) => x.place) && pl.length === 5
    && (await text(a, "#items-results-note")) === `${div} items and 5 places found on all maps`, async () => `${await text(a, "#items-results-note")}: ${pl.map((x) => x.name).join()}`);
  check("search: a place shows its map symbol, map, kind and whether it is discovered", by("Test Grace")?.symbol?.startsWith("/places/symbol/1.png")
    && by("Test Grace").tick === "✓" && by("Test Grace").where.startsWith("Overworld · ") && by("Test Castle").tick === ""
    && by("Test Boss").where.startsWith("Overworld · Test Cave · ") && by("Test Evergaol").shape, JSON.stringify(pl));
  await a.type("#items-search", "deep");
  await sleep(300);
  r = await rows();
  await check("search: a place on another map is found, with no item beside it", async () => r.length === 2 && r[0].divider === "Places (1)" && r[1].name === "Deep Grace"
    && r[1].where.startsWith("Underground · ") && (await text(a, "#items-results-note")) === "0 items and 1 places found on all maps", JSON.stringify(r));
  await a.clickSel("#items-results li.place-result button");
  await a.waitFor(`shownMap === "underground" && !!document.querySelector(".place-popup")`, 3000);
  await check("search: a click goes to the place on its map and opens it", async () => (await a.eval("shownMap")) === "underground"
    && (await a.eval(`document.querySelector(".place-popup .leaflet-popup-content")?.textContent ?? ""`)).includes("Deep Grace"));
  await a.eval(`map.closePopup(); pickMap("overworld"); 0`);
  await a.type("#items-search", "bold");
  await sleep(300);
  r = await rows();
  await check("search: a place's name is text, never HTML", async () => r.some((x) => x.place && x.name.startsWith("<b>Bold</b> Shack<img"))
    && !(await a.eval(`!!document.querySelector("#items-results b") || window.placesXss === 1`)), JSON.stringify(r.map((x) => x.name || x.divider)));
  await a.clickSel("#items-spoiler");
  await a.type("#items-search", "grace");
  await sleep(300);
  r = await rows();
  await check("search: spoiler-free finds only places discovered", async () => { r = await rows(); return r.filter((x) => x.place).map((x) => x.name).join() === "Test Grace"; }, () => JSON.stringify(r));
  await a.clickSel("#items-spoiler");
  await a.type("#items-search", "test");
  await sleep(300);
  await a.eval(`$("items-find").scrollIntoView(); 0`);
  await shot(a, "page-search.png");
  await a.type("#items-search", "");
  await a.close();
}

// A list as stage 11 wrote it (format 3) and no icon set: dots, the older
// categories in one group, nothing hidden at first.
// Gathered and mined pickups (stage 43): listed with their own source and
// filters, never ticked (even with their key among the picked flags) nor
// counted; the nodes that grow back only with their switch on.
async function gatheredPhase() {
  const a = await openPage(`${base}/?zoom=1&items=1`);
  await a.eval(`window.testErrors = []; addEventListener("error", (e) => testErrors.push(String(e.message))); 0`);
  await a.waitFor(`codexItems.items.file && codexItems.items.known && !!codexItems.items.icons && codexItems.items.settingsRev != null`, 8000);
  await a.eval(`followBox.checked = false; map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
  await sleep(400);
  const G = { x: CX - 120, y: CY }, H1 = { x: CX - 120, y: CY - 40 }, H2 = { x: CX - 120, y: CY + 40 };
  const dots = () => a.eval(`Object.fromEntries(codexItems.itemLayer.getLayers()
    .filter((l) => l instanceof L.CircleMarker)
    .map((l) => [l.getLatLng().lng.toFixed(1) + "," + (-l.getLatLng().lat).toFixed(1),
      { fillOpacity: l.options.fillOpacity, fillColor: l.options.fillColor, iconId: l.options.iconId, flag: l.flag }]))`);
  const dotAt = (all, p) => all[`${p.x.toFixed(1)},${p.y.toFixed(1)}`];
  const popup = () => a.eval(`document.querySelector(".item-popup .leaflet-popup-content")?.textContent ?? null`);
  const openAt = async (p) => {
    await a.eval(`(() => { let m = null; codexItems.itemLayer.eachLayer((l) => {
      if (l instanceof L.CircleMarker && Math.abs(l.getLatLng().lng - ${p.x}) < 0.2 && Math.abs(-l.getLatLng().lat - ${p.y}) < 0.2) m = l; });
      if (m) m.fire("click"); return !!m; })()`);
    await a.waitFor(`!!document.querySelector(".item-popup .leaflet-popup-content")`, 3000);
    const t = await popup();
    await a.eval("map.closePopup(); 0");
    await sleep(300);
    await a.eval(`map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
    await sleep(300);
    return t;
  };
  // Every category shown (crafting materials are hidden at first).
  await a.clickSel("#items-cats-all");
  await sleep(400);
  let d = await dots();
  const g = dotAt(d, G);
  await check("gathered: a gathered glovewort is on the map, with its icon, not ticked though its key is among the picked flags",
    async () => !!g && g.flag === 4000000000 && g.iconId === 300 && g.fillOpacity > 0.9
      && !(await a.eval("codexItems.isPicked(codexItems.items.byFlag.get(4000000000))")), JSON.stringify(g));
  await check("gathered: nodes that grow back are off the map at first (switch off)", async () => !dotAt(d, H1) && !dotAt(d, H2)
    && !(await a.eval(`$("items-regrow").checked`)), Object.keys(d).length);
  const t = await openAt(G);
  check("gathered: its popup says gathered once and that the picked-up state is not read yet",
    /Test Glovewort \[1\]/.test(t || "") && /Gathered or mined \(once\)/.test(t || "") && /Picked-up state not read yet/.test(t || "")
      && !/✓ Picked up/.test(t || ""), t);
  // The counts: gathered ones beside the picked / total, not in it.
  const srcCount = await text(a, `#items-srcs .count[data-src="gathering"]`);
  let srcTitle = await a.eval(`[...document.querySelectorAll("#items-srcs li")].find((li) => li.querySelector('[data-src="gathering"]'))?.textContent ?? ""`);
  await check("gathered: its own source, 'Gathered and mined', counted apart (2 on this map: the glovewort and the cave's stone)",
    async () => { srcTitle = await a.eval(`[...document.querySelectorAll("#items-srcs li")].find((li) => li.querySelector('[data-src="gathering"]'))?.textContent ?? ""`); return srcCount === "2 gathered" && srcTitle.startsWith("Gathered and mined"); }, () => `${srcTitle}`);
  const map = await a.eval(`[...document.querySelectorAll("#items-maps li")].find((li) => li.textContent.startsWith(MAP_TITLE.overworld))?.querySelector(".count").textContent ?? null`);
  let expect = await a.eval(`(() => { const es = codexItems.items.byMap.overworld.filter((e) => e.source !== "gathering");
    return es.filter((e) => codexItems.items.picked.has(e.flag)).length + " / " + es.length + " · 2 gathered"; })()`);
  await check("gathered: the map's count leaves them out of picked / total", async () => { expect = await a.eval(`(() => { const es = codexItems.items.byMap.overworld.filter((e) => e.source !== "gathering");
    return es.filter((e) => codexItems.items.picked.has(e.flag)).length + " / " + es.length + " · 2 gathered"; })()`); return map === expect; }, () => `${map} (want ${expect})`);
  await check("gathered: the glovewort's category counts it apart", async () => (await text(a, `#items-cats .count[data-cat="gloveworts"]`)) === "1 gathered",
    async () => await text(a, `#items-cats .count[data-cat="gloveworts"]`));
  // The cave: its counted items as before, the mined stone beside them.
  let cave = await a.eval(`document.querySelector(".item-dungeon")?.title ?? null`);
  await check("gathered: the cave's mark counts the mined stone apart", async () => { cave = await a.eval(`document.querySelector(".item-dungeon")?.title ?? null`); return /1 gathered \(not counted\)/.test(cave || ""); }, () => cave);
  await check("gathered: the mined stone lies at its spot inside the cave (for the plan)",
    async () => await a.eval(`codexItems.items.byFlag.get(4000000001).places[0].inner?.length === 3
      && codexItems.items.home.get(4000000001).dungeon?.d.id === "m31_03"`));
  // The switch for the nodes that grow back.
  await a.clickSel("#items-regrow");
  await sleep(400);
  d = await dots();
  await check("gathered: the switch shows the nodes that grow back, at each of their spots", async () => { d = await dots(); return !!dotAt(d, H1) && !!dotAt(d, H2); });
  const h = await openAt(H1);
  check("gathered: their popup says they grow back and are not counted", /Grows back after a rest/.test(h || ""), h);
  await check("gathered: still not counted with the switch on", async () => (await text(a, `#items-srcs .count[data-src="gathering"]`)) === "3 gathered");
  await a.clickSel("#items-regrow");
  await sleep(300);
  // The category and source filters.
  await a.clickSel("#items-cat-gloveworts");
  await sleep(400);
  await check("gathered: hiding the gloveworts' category takes the glovewort off the map", async () => !dotAt(await dots(), G));
  await a.clickSel("#items-cat-gloveworts");
  await sleep(300);
  await a.eval(`document.querySelector('#items-srcs input[data-src="gathering"]').click(); 0`);
  await sleep(400);
  await check("gathered: the source filter takes them off the map", async () => !dotAt(await dots(), G));
  await a.eval(`document.querySelector('#items-srcs input[data-src="gathering"]').click(); 0`);
  await sleep(300);
  // Spoiler-free mode: no name, no icon.
  await a.clickSel("#items-spoiler");
  await sleep(400);
  const s = dotAt(await dots(), G);
  const st = await openAt(G);
  check("gathered: spoiler-free mode hides the glovewort's name and icon", !!s && s.iconId === 0
    && /Unknown item/.test(st || "") && !/Glovewort/.test(st || ""), `${JSON.stringify(s)} ${st}`);
  await a.clickSel("#items-spoiler");
  await sleep(300);
  // Stage 45: the DLL reads the gathered pickups' state. The limited ones
  // are ticked and counted like any pickup; those that grow back never.
  const readFile = `${dataDir}.read`;
  writeFileSync(readFile, "1\n");
  await a.waitFor(`!!codexItems.items.status.gathered`, 5000);
  await sleep(400);
  const gr = dotAt(await dots(), G);
  await check("gathered, state read: the glovewort whose key is among the picked flags is ticked (faded)",
    async () => (await a.eval("codexItems.isPicked(codexItems.items.byFlag.get(4000000000))")) && !!gr && gr.fillOpacity < 0.9
      && !(await a.eval("codexItems.isPicked(codexItems.items.byFlag.get(4000000001))")), JSON.stringify(gr));
  const tr = await openAt(G);
  check("gathered, state read: its popup says picked up, no longer 'not read yet'",
    /✓ Picked up/.test(tr || "") && !/not read yet/.test(tr || ""), tr);
  await check("gathered, state read: the source counts them as picked / total (the glovewort picked, the cave's stone not)",
    async () => (await text(a, `#items-srcs .count[data-src="gathering"]`)) === "1 / 2", async () => await text(a, `#items-srcs .count[data-src="gathering"]`));
  const mapR = await a.eval(`[...document.querySelectorAll("#items-maps li")].find((li) => li.textContent.startsWith(MAP_TITLE.overworld))?.querySelector(".count").textContent ?? null`);
  let expectR = await a.eval(`(() => { const es = codexItems.items.byMap.overworld.filter((e) => !e.respawns);
    return es.filter((e) => codexItems.items.picked.has(e.flag)).length + " / " + es.length; })()`);
  await check("gathered, state read: the map's picked / total includes them", async () => { expectR = await a.eval(`(() => { const es = codexItems.items.byMap.overworld.filter((e) => !e.respawns);
    return es.filter((e) => codexItems.items.picked.has(e.flag)).length + " / " + es.length; })()`); return mapR === expectR; }, () => `${mapR} (want ${expectR})`);
  await check("gathered, state read: the glovewort's category counts it picked", async () => (await text(a, `#items-cats .count[data-cat="gloveworts"]`)) === "1 / 1",
    async () => await text(a, `#items-cats .count[data-cat="gloveworts"]`));
  let caveR = await a.eval(`document.querySelector(".item-dungeon")?.title ?? null`);
  await check("gathered, state read: the cave's mark counts the mined stone with its items", async () => { caveR = await a.eval(`document.querySelector(".item-dungeon")?.title ?? null`); return !/gathered/.test(caveR || ""); }, () => caveR);
  await a.clickSel("#items-regrow");
  await sleep(400);
  const hr = await openAt(H1);
  await check("gathered, state read: nodes that grow back are still not counted",
    async () => /Grows back after a rest/.test(hr || "") && (await text(a, `#items-srcs .count[data-src="gathering"]`)) === "1 / 2 · 1 gathered",
    async () => `${await text(a, `#items-srcs .count[data-src="gathering"]`)} ${hr}`);
  await a.clickSel("#items-regrow");
  await sleep(300);
  rmSync(readFile, { force: true });
  await a.waitFor(`!codexItems.items.status.gathered`, 5000);
  await sleep(400);
  await check("gathered: without the state read again, back to 'not counted'",
    async () => (await text(a, `#items-srcs .count[data-src="gathering"]`)) === "2 gathered"
      && !(await a.eval("codexItems.isPicked(codexItems.items.byFlag.get(4000000000))")));
  await check("gathered: no page errors", async () => (await a.eval("testErrors.length")) === 0, async () => JSON.stringify(await a.eval("testErrors")));
}

async function itemsOld() {
  const a = await openPage(`${base}/?zoom=1&items=1`);
  await a.waitFor(`codexItems.items.file && codexItems.items.known && codexItems.items.settingsRev != null`);
  await a.eval(`followBox.checked = false; map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
  await sleep(400);
  const d = await a.eval(`codexItems.itemLayer.getLayers().filter((l) => l instanceof L.CircleMarker)
    .map((l) => ({ icon: l.options.icon, radius: l.options.radius, unknown: l.options.unknown, fill: l.options.fillColor }))`);
  await check("items without an icon set: every marker is a dot in its category's colour", async () => d.length === 9 && d.every((m) => m.icon === -1 && !m.unknown && m.radius < 9)
    && (await a.eval("codexItems.items.icons")) === null && new Set(d.map((m) => m.fill)).size >= 4, JSON.stringify(d.slice(0, 2)));
  await check("items without an icon set: the older categories in one group, swatches, nothing hidden", async () => (await a.eval(`document.querySelectorAll("#items-cats details.items-group").length`)) === 1
    && (await a.eval(`document.querySelectorAll("#items-cats li").length`)) === 12 && (await a.eval(`document.querySelectorAll("#items-cats .item-icon").length`)) === 0
    && (await a.eval(`[...document.querySelectorAll("#items-cats input")].every((i) => i.checked)`))
    && (await text(a, `#items-cats .count[data-cat="key_items"]`)) === "0 / 6", async () => await text(a, "#items-cats"));
  await a.clickMap({ x: CX - 40, y: CY });
  await a.waitFor(`!!document.querySelector(".item-popup")`, 3000);
  const body = await a.eval(`document.querySelector(".item-popup .leaflet-popup-content")?.textContent ?? null`);
  await check("items without an icon set: popup with the name, no icon, no description", async () => body?.includes("Test Stone [1]")
    && !(await a.eval(`!!document.querySelector(".item-popup .item-icon, .item-popup .item-caption")`)), body);
  await a.type("#items-search", "blade");
  await sleep(200);
  await check("items without an icon set: the search list works", async () => (await a.eval(`document.querySelectorAll("#items-results li").length`)) === 1
    && (await a.eval(`!!document.querySelector("#items-results .result-icon.none")`)), async () => await text(a, "#items-results"));
  await shot(a, "page-items-dots.png");
  await a.close();
}

async function maps() {
  const placeFile = dataDir;
  const goTo = (place) => writeFileSync(placeFile, `${place}\n`);
  goTo("overworld");
  const a = await openPage(`${base}/?zoom=0`);
  const shown = () => a.eval("shownMap");
  const tabSel = (n) => a.eval(`document.getElementById("maptab-${n}").getAttribute("aria-selected")`);
  const hereTab = () => a.eval(`MAPS.filter((n) => document.getElementById("maptab-" + n).classList.contains("here")).join()`);
  const dotShown = () => a.eval("map.hasLayer(marker)");
  await a.waitFor(`mapsInfo.dlc && mapsInfo.dlc.state === "ready" && mapsInfo.underground.state === "ready"`);
  await check("three map tabs, overworld shown and the player's", async () => (await shown()) === "overworld"
    && (await tabSel("overworld")) === "true" && (await hereTab()) === "overworld"
    && (await visible(a, "#maptab-dlc")) && (await visible(a, "#maptab-underground")) && (await dotShown()));

  // A route across maps, waypoints added by clicking each map's tab and
  // the map: 1 on the overworld walk, 2 underground at a pixel the
  // overworld walk passes (only reachable underground), 3 on the
  // underground walk, 4 on the DLC walk.
  await a.clickSel("#route-new");
  await a.idle();
  await a.type("#route-name", "Across the maps");
  await a.idle();
  // The player stands still, not on the first waypoint, until all are there.
  await a.waitFor(`(() => { const p = codexPlan.player; return !!p && p.live && !p.inside && Math.hypot(p.x - ${at(0).x}, p.y - ${at(0).y}) > 60; })()`, 30000);
  writeFileSync(`${placeFile}-hold`, "");
  const add = async (tab, p) => {
    await a.clickSel(`#maptab-${tab}`);
    await a.eval(`followBox.checked = false; map.setView(ll(${p.x}, ${p.y}), 0, { animate: false }); 0`);
    await sleep(200);
    await a.clickMap(p);
    await a.idle();
  };
  const wps = [["overworld", at(0)], ["underground", at(180)], ["underground", onCircle(UG, 0)], ["dlc", onCircle(DLC, 0)]];
  for (const [tab, p] of wps) await add(tab, p);
  await check("modehint names the map shown", async () => (await text(a, "#modehint")).includes("Realm of Shadow"), async () => await text(a, "#modehint"));
  await a.clickSel("#mode-wp");
  rmSync(`${placeFile}-hold`, { force: true });
  let d = await a.data();
  let r = route(d);
  check("waypoints added on the map shown", r.waypoints.length === 4
    && r.waypoints.every((w, i) => w.map === wps[i][0] && near(w, wps[i][1])),
    r.waypoints.map((w) => `${w.map} ${fmtP(w)}`).join(" | "));
  await check("a picked tab stops following the player's map", async () => (await shown()) === "dlc" && (await a.eval("userPicked")));
  await check("the dot only on its own map", async () => !(await dotShown()));
  await check("hint says where the player is", async () => (await visible(a, "#where"))
    && (await text(a, "#where-text")) === "You are on the Overworld map", async () => await text(a, "#where-text"));
  const wpOnMap = () => a.eval(`document.querySelectorAll(".leaflet-marker-pane .wp").length`);
  await check("each map shows its own waypoints", async () => (await wpOnMap()) === 1);
  await a.clickSel("#maptab-underground");
  await sleep(200);
  await check("underground tab: its two waypoints and the line between them", async () => (await wpOnMap()) === 2
    && (await a.eval("routeLine.getLatLngs().length")) === 1 && (await a.eval("routeLine.getLatLngs()[0].length")) === 2);
  await check("waypoint list tags the maps", async () => (await a.eval(
    `[...document.querySelectorAll("#waypoints .wp-map")].map((t) => t.textContent).join()`)) === "OW,UG,UG,DLC");
  await shot(a, "page-maps-route-underground.png");

  // Markers go on the map shown too.
  await a.clickSel("#tab-markers");
  await a.clickSel("#mode-marker");
  await a.clickMap(onCircle(UG, 90));
  await a.idle();
  await a.clickSel(".pop-save");
  await a.idle();
  await a.clickSel("#mode-marker");
  await a.clickSel("#tab-route");
  d = await a.data();
  await check("a marker added on the underground map", async () => { d = await a.data(); return d.markers.length === 1 && d.markers[0].map === "underground"; });
  await a.clickSel("#maptab-overworld");
  await sleep(200);
  await check("the underground marker is not on the overworld",
    async () => (await a.eval(`document.querySelectorAll(".leaflet-marker-pane .pin").length`)) === 0);

  // Back to the player: the Show button (from another tab) follows again.
  await a.clickSel("#maptab-dlc");
  await check("another map's tab shows the hint at once", async () => await visible(a, "#where"));
  await a.clickSel("#where-show");
  await check("Show goes back to the player's map and follows", async () => (await shown()) === "overworld"
    && !(await a.eval("userPicked")) && (await a.eval("followBox.checked")) && (await dotShown())
    && !(await visible(a, "#where")));

  // Progress: reset, the overworld walk reaches 1; 2 (underground, at a
  // pixel the walk passes) stays pending through a whole lap. Up to a lap
  // (10.5 s) and a cave visit (10 s) before the walk comes to 1.
  await resetRoute(a);
  await a.idle();
  const ticked1 = await a.waitFor(`(() => { const r = codexPlan.data.routes.find((x) => x.id === codexPlan.data.active);
    return r && r.next === 1; })()`, 30000);
  check("the overworld waypoint ticks off", ticked1);
  const hud = await barLine(a);
  await check("next waypoint on another map: its map named, no distance",
    async () => hud === "Next waypoint · 2/4 | Waypoint 2 · Underground | " && (await a.eval(`document.getElementById("hud-arrow").classList.contains("away")`)), hud);
  await sleep(11500);
  r = route(await a.data());
  await check("an underground waypoint is not reached on the overworld", async () => { r = route(await a.data()); return states(r) === "R..."; }, () => states(r));

  // Down to the underground: the page follows; 3 is reached and 2, still
  // pending, is skipped.
  goTo("underground");
  await check("the page follows the player underground", async () => await a.waitFor(`shownMap === "underground"`, 5000)
    && (await tabSel("underground")) === "true" && (await hereTab()) === "underground");
  await check("dot on the underground map", async () => await a.waitFor("map.hasLayer(marker)", 3000));
  const ticked3 = await a.waitFor(`(() => { const r = codexPlan.data.routes.find((x) => x.id === codexPlan.data.active);
    return r && r.next === 3; })()`, 20000);
  r = route(await a.data());
  await check("the underground waypoint ticks off, the other one skipped", async () => { r = route(await a.data()); return ticked3 && states(r) === "RSR."; }, () => states(r));
  await check("next on the DLC: named", async () => (await barLine(a)) === "Next waypoint · 4/4 | Waypoint 4 · Realm of Shadow | ",
    async () => await barLine(a));
  await shot(a, "page-maps-underground.png");

  // Into the DLC.
  await check("still on the underground before", async () => (await shown()) === "underground");
  goTo("dlc");
  await check("the page follows the player into the DLC", async () => await a.waitFor(`shownMap === "dlc"`, 5000)
    && (await hereTab()) === "dlc" && (await a.waitFor("map.hasLayer(marker)", 3000)));
  const done = await a.waitFor(`(() => { const r = codexPlan.data.routes.find((x) => x.id === codexPlan.data.active);
    return r && r.next === null; })()`, 20000);
  r = route(await a.data());
  await check("the DLC waypoint ticks off: route complete", async () => done && states(r) === "RSRR"
    && (await text(a, "#hud-text")) === "Across the maps: route complete", async () => `${states(r)} ${await text(a, "#hud-text")}`);
  await shot(a, "page-maps-dlc.png");

  // Export keeps the maps; a file with an unknown map is refused.
  let exported = await a.eval(`fetch("/api/routes/${d.active}/export").then((r) => r.text())`);
  await check("export names each waypoint's map", async () => { exported = await a.eval(`fetch("/api/routes/${d.active}/export").then((r) => r.text())`); return ["overworld", "underground", "dlc"].every((m) => exported.includes(`"map": "${m}"`)); });
  const bad = join(outDir, "moon.route.json");
  writeFileSync(bad, exported.replace('"map": "dlc"', '"map": "moon"'));
  const doc = await a.call("DOM.getDocument");
  const input = await a.call("DOM.querySelector", { nodeId: doc.result.root.nodeId, selector: "#route-file" });
  await a.call("DOM.setFileInputFiles", { nodeId: input.result.nodeId, files: [bad] });
  await sleep(600);
  await a.idle();
  await check("a route with an unknown map is refused with a message", async () => (await a.data()).routes.length === 1
    && (await text(a, "#toast")).includes(`unknown map "moon"`), async () => await text(a, "#toast"));

  // The player's text stays text on every map's lists.
  await a.type(`.wp-row[data-id="3"] .wp-name`, "Siofra <i>grace</i>");
  await a.idle();
  await check("waypoint name shown as text", async () => (await a.eval(
    `document.querySelector('.wp-row[data-id="3"] .wp-name').value`)) === "Siofra <i>grace</i>"
    && (await a.eval(`!document.querySelector("#waypoints i")`)));
  goTo("overworld");
  await a.close();
}

// --- nodlc: a player without the DLC ----------------------------------------------

async function nodlc() {
  const a = await openPage(`${base}/?zoom=0`);
  await a.waitFor(`mapsInfo.dlc && mapsInfo.dlc.state === "absent"`);
  await check("no DLC: no DLC tab", async () => !(await visible(a, "#maptab-dlc")) && (await visible(a, "#maptab-underground")));
  await check("no DLC: no error shown", async () => (await a.eval(`document.getElementById("notice").hidden`))
    && (await text(a, "#mapstate")) === "");
  await a.close();
}

// --- springs: the spiritsprings on the map and in routes (stage 39) ---------------

// The preview's made-up springs (PREVIEW_PATHS=1): two under a ledge 40 m
// over the field's north edge, at (3632, 7000) and, sealed, at (3664,
// 7000); one in the Realm of Shadow at (4480, 6000). The places are the
// places phase's: the one nearest the ledge is "Test Evergaol" (flag
// 9005, not discovered at first).
async function springsPhase() {
  const pickedFile = dataDir;
  const pick = (flags) => writeFileSync(pickedFile, `${flags.join(" ")}\n`);
  pick([9001, 9003, 9008]);
  const a = await openPage(`${base}/?zoom=0`);
  const loaded = await a.waitFor(`codexSprings.springs.loaded && codexPlaces.places.file && codexPlaces.places.known`, 10000);
  await a.eval(`window.testErrors = []; addEventListener("error", (e) => testErrors.push(String(e.message))); 0`);
  await check("springs: the list is loaded with the paths", async () => loaded && (await a.eval("codexSprings.springs.list.length")) === 3);
  await a.eval(`followBox.checked = false; map.setView(ll(3650, 7000), 0, { animate: false }); 0`);
  await sleep(400);
  const marks = () => a.eval(`codexSprings.layer.getLayers().map((l) => { const e = l.getElement();
    return { x: l.getLatLng().lng, y: -l.getLatLng().lat, cls: e ? e.className : "", title: l.options.title,
      drawn: !!(e && e.querySelector("svg path.spring-wind")), w: e ? e.getBoundingClientRect().width : 0 }; })`);
  let m = await marks();
  await check("springs: a drawn swirl for each spring of the map shown (2)", async () => { m = await marks(); return m.length === 2 && m.every((x) => x.drawn && x.w >= 16)
    && near(m[0], { x: 3632, y: 7000 }, 0.2) && near(m[1], { x: 3664, y: 7000 }, 0.2); }, () => JSON.stringify(m));
  check("springs: the sealed one is marked as sealed", m.length === 2 && !m[0].cls.includes("sealed") && m[1].cls.includes("sealed")
    && m[0].title === "Spiritspring" && m[1].title === "Spiritspring (sealed)", JSON.stringify(m.map((x) => [x.cls, x.title])));
  await shot(a, "page-springs.png");

  // The Layers box: its own row, on at first.
  await check("springs: the layers box has the row, on at first", async () => (await a.eval(`$("layers-springs").checked`)) === true
    && (await text(a, "label.layers-row:has(#layers-springs)")).trim() === "Spiritsprings");
  await a.eval(`$("layers-springs").click(); 0`);
  await sleep(200);
  await check("springs: the row hides them, remembered", async () => (await marks()).length === 0 && !(await a.eval("map.hasLayer(codexSprings.layer)"))
    && JSON.parse(await a.eval(`localStorage.getItem("wayfarers-codex.layers")`)).springs === false);
  await a.eval(`$("layers-springs").click(); 0`);
  await sleep(200);
  await check("springs: the row shows them again", async () => (await marks()).length === 2);
  await a.eval(`$("layers-none").click(); 0`);
  await sleep(200);
  const hidden = (await marks()).length;
  await a.eval(`$("layers-all").click(); 0`);
  await sleep(200);
  await check("springs: Hide all and Show all switch them with the other layers", async () => hidden === 0 && (await marks()).length === 2, `${hidden}`);

  // The popup.
  const popup = () => a.eval(`document.querySelector(".spring-popup .leaflet-popup-content")?.textContent.trim() ?? null`);
  const openAt = async (i) => { await a.eval(`codexSprings.layer.getLayers()[${i}].fire("click"); 0`); await sleep(400); return popup(); };
  let t = await openAt(0);
  check("springs: the popup says what it is and which way it takes you", !!t && t.startsWith("Spiritspring")
    && t.includes("Up to and down from the ground 40 m above, near Test Evergaol"), t);
  check("springs: the popup says it needs Torrent, and nothing of a cairn", !!t && t.includes("Needs Torrent") && !/cairn/i.test(t), t);
  await check("springs: the popup offers Go here and Add to route", async () => await a.eval(`!!document.querySelector(".spring-popup .place-go")
    && !!document.querySelector(".spring-popup .place-add")`));
  await shot(a, "page-springs-popup.png");
  t = await openAt(1);
  check("springs: a sealed one names its cairn", !!t && t.includes("Sealed by a stone cairn") && t.includes("Sealed: break the stone cairn beside it first.")
    && t.includes("Needs Torrent"), t);
  // Spoiler-free: the mark stays, a place not discovered is not named.
  const spoiler = (on) => a.eval(`(() => { const b = $("places-spoiler"); if (b.checked !== ${on}) { b.checked = ${on};
    b.dispatchEvent(new Event("change")); } })()`);
  await spoiler(true);
  await sleep(300);
  await check("springs: spoiler-free closes the open popup and keeps the marks", async () => (await popup()) === null && (await marks()).length === 2);
  t = await openAt(0);
  check("springs: spoiler-free does not name a place not discovered", !!t && !t.includes("Evergaol")
    && t.includes("Up to and down from the ground 40 m above") && t.includes("Needs Torrent"), t);
  pick([9001, 9003, 9005, 9008]);
  await a.waitFor(`codexPlaces.places.found.has(9005)`, 10000);
  t = await openAt(0);
  check("springs: spoiler-free names the place once it is discovered", !!t && t.includes("near Test Evergaol"), t);
  await spoiler(false);
  await a.eval("map.closePopup(); 0");

  // The Realm of Shadow's on its own map.
  await a.eval(`pickMap("dlc"); map.setView(ll(4480, 6000), 0, { animate: false }); 0`);
  await sleep(400);
  m = await marks();
  await check("springs: the Realm of Shadow's spring is on its map", async () => { m = await marks(); return m.length === 1 && near(m[0], { x: 4480, y: 6000 }, 0.2); }, () => JSON.stringify(m));
  t = await openAt(0);
  check("springs: a way up only is said so", !!t && t.includes("Up to the ground 22 m above, near Shadow Cross") && !t.includes("down from"), t);
  await a.eval(`map.closePopup(); pickMap("overworld"); 0`);

  // Routes: the ledge is reached through the open spring.
  const post = (path, body) => a.eval(`fetch(${JSON.stringify(path)}, { method: "POST",
    headers: { "Content-Type": "application/json" }, body: ${JSON.stringify(JSON.stringify(body))} })
    .then((r) => r.json())`);
  const r1 = await post("/api/routes", { name: "Up the cliff", waypoints: [{ name: "Up top", x: 3640, y: 6940, h: 140 }] });
  await post("/api/active", { route: r1.id });
  const found = await a.waitFor(`(() => { const v = codexWalk.walk.view;
    return v && v.path && v.path.target.route === ${JSON.stringify(r1.id)} && v.path.found && (v.path.via || []).length === 1; })()`, 10000);
  const v = (await a.eval("codexWalk.walk.view.path")) || {};
  const via = (v.via || [])[0] || {};
  check("springs: the path to the ledge rides the open spring up", found && via.kind === "spring" && via.dir === "up"
    && via.from && Math.abs(via.from.at[0] - 3632) < 1 && !via.needs && (v.parts || []).length === 2,
    JSON.stringify([v.found, v.reason, v.via]));
  await a.waitFor(`document.getElementById("hud-text").textContent.includes("spiritspring")`, 5000);
  // Stage 40's bar: the waypoint's number in its kicker, the step in its text.
  let hud = await barLine(a);
  await check("springs: the bar names the step", async () => { hud = await barLine(a); return /^Next waypoint · 1\/1 \| Up top · \d+ m to the spiritspring, ride the spiritspring up, then \d+ m on foot/.test(hud); }, () => hud);
  await a.eval(`followBox.checked = false; map.setView(ll(3650, 7050), 0, { animate: false }); 0`);
  await sleep(400);
  await shot(a, "page-springs-route.png");
  // Route planning: up through the spring, and down into it.
  const plan = (points) => a.eval(`fetch("/api/path/plan?map=overworld&points=${points}").then((r) => r.json())`);
  const up = await plan("3640,7100,100,overworld;3640,6940,140,overworld");
  const down = await plan("3640,6940,140,overworld;3640,7100,100,overworld");
  const step = (p) => ((p.legs || []).find((l) => l.then) || {}).then || {};
  check("springs: a planned route takes the spring up and down", (up.legs || []).length === 2 && up.legs.every((l) => l.found)
    && step(up).kind === "spring" && step(up).dir === "up" && (down.legs || []).length === 2 && step(down).kind === "spring"
    && step(down).dir === "down", JSON.stringify([up.legs && up.legs.map((l) => [l.found, l.then]), down.legs && down.legs.map((l) => [l.found, l.then])]));
  await check("springs: nothing run from a place's name", async () => (await a.eval("window.placesXss")) === undefined);
  await check("springs: no errors on the page", async () => (await a.eval("testErrors.length")) === 0, async () => await a.eval("testErrors.join(' | ')"));
  await a.close();
}

// --- paths: the walking path to the next waypoint --------------------------------

// The preview's made-up graph (PREVIEW_PATHS=1): open ground around the
// walk, a wall at x = 3795 down to y = 7400, an island out of reach.
async function paths() {
  const a = await openPage(`${base}/?zoom=-1`);
  const post = (path, body) => a.eval(`fetch(${JSON.stringify(path)}, { method: "POST",
    headers: { "Content-Type": "application/json" }, body: ${JSON.stringify(JSON.stringify(body))} })
    .then((r) => r.json())`);
  const EAST = { x: 3900, y: 7217 }, ISLAND = { x: 4150, y: 7150 };
  const r1 = await post("/api/routes", { name: "Around the wall", waypoints: [{ name: "Beyond the wall", ...EAST }] });
  await post("/api/active", { route: r1.id });
  const found = await a.waitFor(`(() => { const v = codexWalk.walk.view;
    return v && v.path && v.path.target.route === ${JSON.stringify(r1.id)} && v.path.found; })()`, 10000);
  let v = await a.eval("codexWalk.walk.view");
  await check("graphs ready and a walking path found", async () => { v = await a.eval("codexWalk.walk.view"); return found && v.status.state === "ready"; }, () => JSON.stringify(v.status));
  const p = v.path || { points: [], length_m: 0, straight_m: 0 };
  check("the path goes around the wall", p.points.some((q) => q[1] >= 7390) && p.length_m > p.straight_m + 100,
    `${p.length_m.toFixed(0)} m against ${p.straight_m.toFixed(0)} m straight`);
  await a.eval(`followBox.checked = false; map.setView(ll(3780, 7300), -1, { animate: false }); 0`);
  await a.waitFor(`document.getElementById("hud-text").textContent.includes("on foot")`, 5000);
  let hud = await barLine(a);
  await check("the bar gives the length on foot", async () => { hud = await barLine(a); return /^Next waypoint · 1\/1 \| Beyond the wall · \d+ m on foot \| \d+ m (E|NE|SE)$/.test(hud); }, () => hud);
  await check("the path is drawn instead of the straight line", async () => (await a.eval("map.hasLayer(pathLine) && pathLine.getLatLngs().length > 3"))
    && (await a.eval("guideLine.getLatLngs().length")) === 0);
  await shot(a, "page-paths.png");
  // Before the graphs are there: a share only while they are built.
  const waits = await a.eval(`(() => {
    const w = codexWalk.walk, kept = [w.view, plan.player];
    const says = (status, inside) => {
      w.view = { ...kept[0], path: null, status: { state: "building", ...status } };
      plan.player = { ...kept[1], inside };
      updateGuide();
      return $("hud-text").textContent;
    };
    try {
      return [null, "m30_00"].flatMap((inside) => [says({ waiting: true, done: 0, total: 0 }, inside), says({ done: 468, total: 1872 }, inside)]);
    } finally { [w.view, plan.player] = kept; updateGuide(); }
  })()`);
  await check("paths not there yet: no share while they wait, one while they are built", waits.length === 4
    && [0, 2].every((i) => waits[i].includes(" · getting the paths ready") && !waits[i].includes("%"))
    && [1, 3].every((i) => waits[i].includes(" · paths 25%")), () => waits.join(" | "));
  await inLayers(a, "#paths-on");
  await sleep(300);
  await check("Path off: the straight line, no path", async () => !(await a.eval("map.hasLayer(pathLine)"))
    && (await a.eval("guideLine.getLatLngs().length")) === 2 && !(await text(a, "#hud-text")).includes("on foot"),
    async () => await text(a, "#hud-text"));
  await inLayers(a, "#paths-on");
  await sleep(300);
  await check("Path on again, remembered", async () => (await a.eval(`localStorage.getItem("wayfarers-codex.paths")`)) === "1"
    && (await a.eval("map.hasLayer(pathLine)")));

  // A walking path that ends short of its waypoint (40 m past the field's
  // east edge): drawn as far as it goes, the rest as the crow flies.
  const r1b = await post("/api/routes", { name: "Past the edge", waypoints: [{ name: "Off the edge", x: 4040, y: 7217 }] });
  await post("/api/active", { route: r1b.id });
  await a.waitFor(`(() => { const v = codexWalk.walk.view;
    return v.path && v.path.target.route === ${JSON.stringify(r1b.id)} && v.path.found; })()`, 10000);
  await a.waitFor(`document.getElementById("hud-text").textContent.includes("Off the edge")`, 5000);
  const vs = await a.eval("codexWalk.walk.view.path");
  let hudShort = await barLine(a);
  await check("a path that ends short: the bar says where no walking path goes on", async () => { hudShort = await barLine(a); return vs.ends_short
    && /^Next waypoint · 1\/1 \| Off the edge · \d+ m on foot, then no walking path: find your own way \| \d+ m (E|NE|SE)$/.test(hudShort); },
    () => `${vs.ends_short} | ${hudShort}`);
  const crow = () => a.eval(`partsLayer.getLayers().filter((l) => l.options.className === "crow-line").map((l) => ({
    dash: l.options.dashArray, weight: l.options.weight, tip: l.getTooltip().getContent(),
    from: l.getLatLngs()[0], to: l.getLatLngs()[1], solid: pathLine.getLatLngs().slice(-1)[0] }))`);
  const c = await crow();
  await check("a path that ends short: the path stops there, a faint dashed line as the crow flies goes on", async () => c.length === 1
    && c[0].dash === "3 9" && c[0].weight < 2 && c[0].tip.includes("not a way to walk")
    && c[0].from.lat === c[0].solid.lat && c[0].from.lng === c[0].solid.lng && c[0].to.lng > c[0].solid.lng
    && (await a.eval("guideLine.getLatLngs().length")) === 0, JSON.stringify(c));
  await a.eval(`followBox.checked = false; map.setView(ll(3900, 7217), 0, { animate: false }); 0`);
  await sleep(400);
  await shot(a, "page-paths-short.png");

  // A waypoint no path reaches: the line as the crow flies, and the bar says so.
  const r2 = await post("/api/routes", { name: "To the island", waypoints: [{ name: "Island", ...ISLAND }] });
  await post("/api/active", { route: r2.id });
  const other = await a.waitFor(`(() => { const v = codexWalk.walk.view;
    return v.path && v.path.target.route === ${JSON.stringify(r2.id)}; })()`, 10000);
  await a.waitFor(`document.getElementById("hud-text").textContent.includes("Island")`, 5000);
  const v2 = await a.eval("codexWalk.walk.view.path");
  const hud2 = await text(a, "#hud-text");
  await check("unreachable: the line as the crow flies, and the bar says so", async () => other && !v2.found && v2.reason === "unreachable"
    && /Island · no walking path: find your own way \| \d+ m (E|NE|SE)/.test(await barLine(a)) && (await a.eval(`document.getElementById("hud").title`)).includes("no walking path known")
    && (await a.eval("guideLine.getLatLngs().length")) === 2 && !(await a.eval("map.hasLayer(pathLine)")),
    `${v2.reason} | ${hud2}`);
  let gl = await a.eval(`({ dash: guideLine.options.dashArray, weight: guideLine.options.weight, color: guideLine.options.color,
    tip: guideLine.getTooltip().getContent(), path: pathLine.options.color })`);
  await check("unreachable: that line is faint and dashed, not styled like a path", async () => { gl = await a.eval(`({ dash: guideLine.options.dashArray, weight: guideLine.options.weight, color: guideLine.options.color,
    tip: guideLine.getTooltip().getContent(), path: pathLine.options.color })`); return gl.dash === "3 9" && gl.weight < 2
    && gl.color !== gl.path && gl.tip.startsWith("As the crow flies"); }, () => JSON.stringify(gl));
  await a.eval(`map.setView(ll(3900, 7190), 0, { animate: false }); 0`);
  await sleep(400);
  await shot(a, "page-paths-nopath.png");

  // Route planning: the paths between consecutive waypoints.
  const r3 = await post("/api/routes", { name: "Planned", waypoints: [{ x: CX, y: CY }, { ...EAST }, { ...ISLAND }] });
  await post("/api/active", { route: r3.id });
  await a.waitFor(`codexPlan.data.active === ${JSON.stringify(r3.id)}`);
  await a.clickSel("#tab-route");
  // On by default (unless switched off before in this browser).
  await check("paths between waypoints on by default", async () => await a.eval(`$("route-legs").checked && localStorage.getItem("wayfarers-codex.legs") !== "0"`));
  const legs = await a.waitFor("codexWalk.walk.legs.length === 2 && !document.getElementById(\"route-walk\").hidden", 10000);
  let ls = await a.eval("codexWalk.walk.legs");
  await check("paths between waypoints: one found, one straight", async () => { ls = await a.eval("codexWalk.walk.legs"); return legs && ls[0].found && !ls[1].found
    && ls[1].reason === "unreachable" && ls[0].length_m > ls[0].points.length; }, () => JSON.stringify(ls.map((l) => [l.found, l.reason, Math.round(l.length_m)])));
  await check("the Route tab gives the length on foot", async () => /^On foot on this map: \d+ m \+ \d+ m as the crow flies, no walking path: find your own way$/
    .test(await text(a, "#route-walk")), async () => await text(a, "#route-walk"));
  await a.eval(`map.setView(ll(3800, 7250), -1, { animate: false }); 0`);
  await sleep(500);
  await shot(a, "page-paths-legs.png");
  await check("world change clears displayed legs until the next snapshot", async () => await a.eval(`(() => {
    const saved = codexWalk.walk.view, seq = codexWalk.walk.legsSeq;
    hooks.path.forEach((f) => f({ ...saved, world_epoch: 3 }));
    const cleared = !codexWalk.walk.legs.length && !legsLayer.getLayers().length
      && $("route-walk").hidden && codexWalk.walk.legsSeq > seq;
    hooks.path.forEach((f) => f(saved));
    return cleared;
  })()`) && await a.waitFor(`codexWalk.walk.legs.length === 2 && !$("route-walk").hidden`, 5000));
  await a.clickSel("#route-legs");
  await sleep(200);
  await check("paths between waypoints off, remembered", async () => (await a.eval("legsLayer.getLayers().length")) === 0 && !(await visible(a, "#route-walk"))
    && (await a.eval(`localStorage.getItem("wayfarers-codex.legs")`)) === "0");
  // Back on, as the next run's browser expects it.
  await a.clickSel("#route-legs");

  // A waypoint on the underground map: the path leads to the lift, and
  // goes on below; each part on its own map.
  const BELOW = { name: "Below", x: 3600, y: 7350, map: "underground", h: -500 };
  const r4 = await post("/api/routes", { name: "Down the lift", waypoints: [BELOW] });
  check("a waypoint keeps its height", r4.waypoints[0].h === -500 && r3.waypoints[0].h === undefined, JSON.stringify(r4.waypoints[0]));
  await post("/api/active", { route: r4.id });
  const across = await a.waitFor(`(() => { const v = codexWalk.walk.view;
    return v.path && v.path.target.route === ${JSON.stringify(r4.id)} && v.path.found && (v.path.via || []).length === 1; })()`, 10000);
  const v4 = (await a.eval("codexWalk.walk.view.path")) || {};
  const parts4 = v4.parts || [];
  check("another map: a path through the lift, a part on each map", across && parts4.length === 2
    && parts4[0].map === "overworld" && parts4[1].map === "underground" && v4.via[0].kind === "lift" && v4.via[0].dir === "down"
    && parts4[1].points.every((q) => q[2] === -500) && Math.abs(v4.length_m - parts4[0].length_m - parts4[1].length_m) < 1,
    JSON.stringify([v4.found, v4.reason, parts4.map((q) => [q.map, Math.round(q.length_m)]), v4.via]));
  await a.waitFor(`document.getElementById("hud-text").textContent.includes("take the lift")`, 5000);
  let hud4 = await barLine(a);
  await check("the bar names the lift and the way on below",
    async () => { hud4 = await barLine(a); return /^Next waypoint · 1\/1 \| Below · \d+ m to the lift, take the lift down to the Underground, then \d+ m on foot · Underground \| $/.test(hud4); }, () => hud4);
  // Stage 71: the first way to the other map is closed, so the path has no
  // connection yet. It is shown up to there, with what opens it.
  const shut = await a.eval(`(() => {
    const w = codexWalk.walk, kept = w.view, path = kept.path;
    const says = "The crater of the fallen star: open once its boss is beaten";
    const at = path.parts[0].points.at(-1);
    const bar = (blocked, via, parts) => {
      w.view = { ...kept, path: { ...path, via, parts, blocked } };
      updateGuide();
      const gate = $("hud-gate");
      return { text: $("hud-text").textContent, gate: gate.hidden ? null : gate.textContent, line: map.hasLayer(pathLine) };
    };
    const lever = { id: 3, kind: "lever", says, map: "overworld", at };
    const out = { first: bar(lever, [], []), later: bar(lever, path.via, path.parts),
      wall: bar({ ...lever, kind: "wall" }, [], []), none: bar(null, [], []) };
    w.view = kept;
    updateGuide();
    return { ...out, says };
  })()`);
  check("another map: a path to the closed way before the first connection is shown, with what opens it",
    /^Below · \d+ m on foot to a closed way · Underground/.test(shut.first.text) && shut.first.gate === shut.says && shut.first.line, JSON.stringify(shut));
  check("a closed way after a connection is said too", / take the lift down to the Underground, then \d+ m on foot to a closed way/.test(shut.later.text), shut.later.text);
  check("a hidden wall is not told there, and without a way only the map is named",
    /^Below · \d+ m on foot · Underground/.test(shut.wall.text) && /^Below · Underground/.test(shut.none.text), JSON.stringify(shut));
  // The Realm of Shadow's kinds of connection (stage 23b) have their
  // own words: a spiritspring, a stretch the path map does not hold; the
  // cocoon into the DLC is a warp with its name.
  let words = await a.eval(`(() => {
    const end = (map) => ({ map, at: [0, 0, 0] });
    const v = (kind, dir, from, to, needs, name) => ({ kind, dir, from: end(from), to: end(to), needs, name });
    const arm = v("warp", "across", "underground", "dlc", "Mohg", "touch the withered arm in the cocoon");
    const halls = v("unmapped", "across", "dlc", "dlc", undefined, "the Shadow Keep's lower halls");
    return [
      viaDo(v("spring", "up", "dlc", "dlc")), viaDo(v("spring", "down", "dlc", "dlc")),
      viaDo(halls), viaDo(arm), viaName(v("spring", "up", "dlc", "dlc")), viaName(halls),
      viaName(v("unmapped", "across", "dlc", "dlc")),
      viaTitle(v("spring", "up", "dlc", "dlc", "the spring's stone cairn broken")),
      viaTitle(arm), viaTitle(halls),
      crossText({ off: false, rest: 120, then: 90, via: [arm] }),
    ];
  })()`);
  await check("the Realm of Shadow's connections have their words", async () => { words = await a.eval(`(() => {
    const end = (map) => ({ map, at: [0, 0, 0] });
    const v = (kind, dir, from, to, needs, name) => ({ kind, dir, from: end(from), to: end(to), needs, name });
    const arm = v("warp", "across", "underground", "dlc", "Mohg", "touch the withered arm in the cocoon");
    const halls = v("unmapped", "across", "dlc", "dlc", undefined, "the Shadow Keep's lower halls");
    return [
      viaDo(v("spring", "up", "dlc", "dlc")), viaDo(v("spring", "down", "dlc", "dlc")),
      viaDo(halls), viaDo(arm), viaName(v("spring", "up", "dlc", "dlc")), viaName(halls),
      viaName(v("unmapped", "across", "dlc", "dlc")),
      viaTitle(v("spring", "up", "dlc", "dlc", "the spring's stone cairn broken")),
      viaTitle(arm), viaTitle(halls),
      crossText({ off: false, rest: 120, then: 90, via: [arm] }),
    ];
  })()`); return words[0] === "ride the spiritspring up"
    && words[1] === "drop into the spiritspring" && words[2] === "go on to where the line continues"
    && words[3] === "touch the withered arm in the cocoon"
    && words[4] === "the spiritspring" && words[5] === "the Shadow Keep's lower halls" && words[6] === "an unmapped stretch"
    && words[7] === "Spiritspring up · needs: the spring's stone cairn broken"
    && /^Touch the withered arm in the cocoon \(to the .+\) · needs: Mohg$/.test(words[8])
    && words[9] === "The Shadow Keep's lower halls (not on the path map)"
    && words[10] === "120 m to where the game carries you on, touch the withered arm in the cocoon, then 90 m on foot · needs: Mohg"; },
    () => JSON.stringify(words));
  // A gate without known ground behind it (the Chapel of Anticipation): the
  // way ends there, and its own words are said.
  let gates;
  await check("the way to a place behind a gate says what to do at the gate", async () => { gates = await a.eval(`(() => {
    const end = { map: "overworld", at: [0, 0, 0] };
    const v = (kind, name, stance) => ({ kind, dir: "across", from: end, to: end, name, stance });
    const say = (via, rest, more) => codexWalk.crossText({ off: false, rest, then: 0, via, gate: via.at(-1), ...more });
    const portal = v("portal", "Use the sending gate.", "Dismount first.");
    return [say([portal], 110), say([portal], 5), say([v("warp", "Go in here to the last fight.")], 60),
      say([v("lift"), portal], 40, { then: 90 })];
  })()`); return gates[0] === "110 m to the sending gate. Use the sending gate."
    && gates[1] === "5 m to the sending gate. Dismount first. Use the sending gate."
    && gates[2] === "60 m to the way in. Go in here to the last fight."
    && /then 90 m on foot .* · Use the sending gate\.$/.test(gates[3]); }, () => JSON.stringify(gates));
  // The metres left count the height, as the mod does: up a 30 m ladder.
  const tall = await a.eval(`codexWalk.ahead([[0, 0, 0], [10, 0, 0], [10, 0, 30], [20, 0, 30]], { x: 5, y: 0, h: 0 }).rest`);
  await check("the metres left count a ladder's height", () => Math.abs(tall - 45) < 0.01, () => tall);
  // Game files the calculated paths do not fit: said once, by map.
  const older = await a.eval(`(() => {
    const was = walk.view;
    const say = (older) => { walk.view = { ...was, world_epoch: 2, status: { ...(was?.status || {}), state: "ready", older } }; showPathsState(); return document.body.innerText; };
    const [with_, without] = [say(["overworld", "dlc"]), say(undefined)];
    walk.view = was; showPathsState();
    return [with_.includes("Older walking paths are used on: Overworld, Realm of Shadow"), without.includes("Older walking paths")];
  })()`);
  await check("older paths are said, by map", () => older[0] === true && older[1] === false, () => JSON.stringify(older));
  // What the server sends for a way on the calculated network and over three
  // connections (recorded, page-answers/), as the player goes along it.
  const answer = JSON.parse(readFileSync(new URL("page-answers/across-maps.json", import.meta.url), "utf8"));
  const { name: farName, x: farX, y: farY, h: farH, map: farMap } = answer.target;
  const farRoute = await post("/api/routes", { name: "Far", waypoints: [{ name: farName, x: farX, y: farY, h: farH, map: farMap }] });
  await post("/api/active", { route: farRoute.id });
  await a.waitFor(`(() => { const t = codexWalk.walk.view.path?.target; return t && t.route === ${JSON.stringify(farRoute.id)}
    && activeRoute()?.id === t.route; })()`, 10000);
  const told = await a.eval(`(() => {
    const w = codexWalk.walk, kept = [w.view, plan.player, shownMap];
    const path = { ...${JSON.stringify(answer)}, target: { ...kept[0].path.target } };
    w.view = { ...kept[0], path };
    const at = (x, h) => {
      plan.player = { ...kept[1], name: "overworld", x, y: 7217, h, live: true, inside: null };
      updateGuide();
      return $("hud-text").textContent;
    };
    const parts = () => partsLayer.getLayers().map((l) => l.getTooltip()?.getContent() || (l.getLatLngs ? "line of " + l.getLatLngs().length : ""));
    const on = (map) => { shownMap = map; updateGuide(); return parts(); };
    const out = { start: at(3671, 100), line: pathLine.getLatLngs().map((q) => [q.lat, q.lng]), marks: parts(),
      below: on("underground"), shadow: on("dlc") };
    shownMap = "overworld";
    out.crates = at(3730, 112);
    out.unproved = at(3745, 112);
    out.pool = at(3755, 112);
    [w.view, plan.player, shownMap] = kept;
    updateGuide();
    return out;
  })()`);
  const saw = JSON.stringify(told);
  check("a recorded answer: the bar counts to the first connection, up the ladder, and names the rest",
    /^Far side · 116 m to .+, jump on Torrent to the Underground, then 60 m on foot \(2 more connections on the way\) · then climb the ladder up/.test(told.start)
    && !/not checked|crates|Poison/.test(told.start), saw);
  check("a recorded answer: the line goes up the ladder and on", told.line.length === 8 && told.line.every((q) => q.every(Number.isFinite)), saw);
  check("a recorded answer: the words of a step are said at the step", / · Break the crates\./.test(told.crates)
    && / · This step is not checked\./.test(told.unproved) && / · Poison for about 20 m\./.test(told.pool), saw);
  check("a recorded answer: each map shows its parts and its ends of the connections",
    told.marks.some((t) => /^Jump on Torrent/.test(t)) && told.below.includes("line of 3") && told.below.some((t) => /^The old stairs/.test(t))
    && told.shadow.filter((t) => t === "line of 2").length >= 2 && told.shadow.some((t) => /^Spiritspring up/.test(t)), saw);
  await post("/api/active", { route: r4.id });
  await a.waitFor(`codexWalk.walk.view.path?.target.route === ${JSON.stringify(r4.id)}`, 10000);
  // Round a waypoint reached early (stage 31): the path goes on to its
  // point and round it; the drawn way leads to the corner until the
  // player has passed it, even where the way back runs nearer, then on.
  let corner = await a.eval(`(() => {
    const pts = [[0, 0, 0], [0, -20, 0], [0, -40, 0], [6, -40, 0], [6, -20, 0], [6, 0, 0]];
    const c = { at: 2, keys_from: 1, keys_at: 40, passed: false };
    const seg = (p, cc) => codexWalk.ahead(pts, p, cc).i;
    return [
      seg({ x: 3.5, y: -25 }, c), seg({ x: 3.5, y: -25 }, null),
      seg({ x: 1, y: -38.5 }, c), seg({ x: 6, y: -30 }, c), seg({ x: 2.5, y: -20 }, { ...c, passed: true }),
      codexWalk.cornerPassed(pts, 2, { x: 0.5, y: -10 }), codexWalk.cornerPassed(pts, 2, { x: 6, y: -30 }),
      codexWalk.cornerShortOf(pts, 2, { x: 0.5, y: -37.5 }), codexWalk.cornerShortOf(pts, 2, { x: 0.5, y: -41 }),
    ];
  })()`);
  await check("round a waypoint reached early the drawn way leads to it until passed, then on",
    async () => { corner = await a.eval(`(() => {
    const pts = [[0, 0, 0], [0, -20, 0], [0, -40, 0], [6, -40, 0], [6, -20, 0], [6, 0, 0]];
    const c = { at: 2, keys_from: 1, keys_at: 40, passed: false };
    const seg = (p, cc) => codexWalk.ahead(pts, p, cc).i;
    return [
      seg({ x: 3.5, y: -25 }, c), seg({ x: 3.5, y: -25 }, null),
      seg({ x: 1, y: -38.5 }, c), seg({ x: 6, y: -30 }, c), seg({ x: 2.5, y: -20 }, { ...c, passed: true }),
      codexWalk.cornerPassed(pts, 2, { x: 0.5, y: -10 }), codexWalk.cornerPassed(pts, 2, { x: 6, y: -30 }),
      codexWalk.cornerShortOf(pts, 2, { x: 0.5, y: -37.5 }), codexWalk.cornerShortOf(pts, 2, { x: 0.5, y: -41 }),
    ];
  })()`); return JSON.stringify(corner) === JSON.stringify([1, 3, 1, 3, 3, false, true, true, false]); }, () => JSON.stringify(corner));
  await a.eval(`followBox.checked = false; map.setView(ll(3600, 7280), 0, { animate: false }); 0`);
  await sleep(400);
  const marks = (sel) => a.eval(`partsLayer.getLayers().filter((l) => ${sel}).length`);
  await check("on the player's map: the path to the lift and the lift's mark", async () => (await a.eval("map.hasLayer(pathLine) && pathLine.getLatLngs().length > 2"))
    && (await marks("l instanceof L.CircleMarker")) === 1 && (await marks("!(l instanceof L.CircleMarker)")) === 0
    && (await a.eval("guideLine.getLatLngs().length")) === 0);
  await shot(a, "page-paths-cross-overworld.png");
  await a.eval(`pickMap("underground"); 0`);
  await a.waitFor(`shownMap === "underground"`, 5000);
  await a.eval(`map.setView(ll(3550, 7320), 0, { animate: false }); 0`);
  await sleep(600);
  await check("on the other map: the part below and where the lift lets out", async () => !(await a.eval("map.hasLayer(pathLine)"))
    && (await marks("l instanceof L.CircleMarker")) === 1 && (await marks("!(l instanceof L.CircleMarker)")) === 2);
  await shot(a, "page-paths-cross-underground.png");
  // Route planning across the maps.
  const r5 = await post("/api/routes", { name: "Planned down", waypoints: [{ x: CX, y: CY }, BELOW] });
  await post("/api/active", { route: r5.id });
  await a.waitFor(`codexPlan.data.active === ${JSON.stringify(r5.id)}`);
  const legs5 = await a.waitFor(`codexWalk.walk.legs.length === 2 && codexWalk.walk.legs[1].map === "underground"`, 10000);
  const l5 = await a.eval("codexWalk.walk.legs");
  await check("paths between waypoints cross the maps", async () => legs5 && l5[0].map === "overworld" && l5[0].then && l5[0].then.kind === "lift" && l5.every((l) => l.found)
    && /^On foot on this map: \d+ m · the whole route: \d+ m on foot through 1 connection between the maps$/.test(await text(a, "#route-walk")),
    async () => `${JSON.stringify(l5.map((l) => [l.map, l.found, Math.round(l.length_m)]))} | ${await text(a, "#route-walk")}`);
  await a.eval(`pickMap("overworld"); 0`);

  // Stage 23a. The preview has a sending gate with a need right beside
  // the player that lets out at "Below": the free lift, eight times as
  // far, was taken above all the same.
  check("a free way is taken before a shorter one with a need", v4.via.length === 1 && !v4.via[0].needs && v4.length_m > 200,
    JSON.stringify([Math.round(v4.length_m), v4.via.map((v) => [v.kind, v.needs])]));
  // The plateau: only a dungeon without a path of its own leads there,
  // and it needs a medallion. The bar and the mark name both.
  const PLATEAU = { name: "Plateau", x: 4150, y: 7350, map: "overworld", h: 100 };
  const r6 = await post("/api/routes", { name: "Onto the plateau", waypoints: [PLATEAU] });
  await post("/api/active", { route: r6.id });
  const onto = await a.waitFor(`(() => { const v = codexWalk.walk.view;
    return v.path && v.path.target.route === ${JSON.stringify(r6.id)} && v.path.found && (v.path.via || []).length === 1; })()`, 10000);
  let v6 = (await a.eval("codexWalk.walk.view.path")) || {};
  await check("the only way has a need: taken, as a walk through the dungeon", async () => { v6 = (await a.eval("codexWalk.walk.view.path")) || {}; return onto && v6.via[0].kind === "dungeon" && v6.via[0].dir === "across"
    && v6.via[0].name === "the Hidden Path" && v6.via[0].needs === "the Secret Medallion (both halves)" && (v6.parts || []).length === 2; },
    () => JSON.stringify([v6.found, v6.reason, v6.via]));
  await a.waitFor(`document.getElementById("hud-text").textContent.includes("Hidden Path")`, 5000);
  let hud6 = await barLine(a);
  await check("the bar names the dungeon and what it needs",
    async () => { hud6 = await barLine(a); return /^Next waypoint · 1\/1 \| Plateau · \d+ m to the Hidden Path, go through it, then \d+ m on foot · needs: the Secret Medallion \(both halves\) \| $/.test(hud6); }, () => hud6);
  await a.eval(`followBox.checked = false; map.setView(ll(4040, 7350), 1, { animate: false }); 0`);
  await sleep(400);
  let tips6 = await a.eval(`partsLayer.getLayers().filter((l) => l instanceof L.CircleMarker).map((l) => l.getTooltip().getContent())`);
  await check("its marks say the same", async () => { tips6 = await a.eval(`partsLayer.getLayers().filter((l) => l instanceof L.CircleMarker).map((l) => l.getTooltip().getContent())`); return tips6.length === 2 && tips6.includes("Through the Hidden Path · needs: the Secret Medallion (both halves)")
    && tips6.includes("the Hidden Path lets out here"); }, () => JSON.stringify(tips6));
  await shot(a, "page-paths-needs.png");
  // The far cave: only the game carries the player there.
  const CAVE = { name: "Far cave", x: 3850, y: 7280, map: "underground", h: -500 };
  const r7 = await post("/api/routes", { name: "Into the far cave", waypoints: [CAVE] });
  await post("/api/active", { route: r7.id });
  const carried = await a.waitFor(`(() => { const v = codexWalk.walk.view;
    return v.path && v.path.target.route === ${JSON.stringify(r7.id)} && v.path.found && (v.path.via || []).length === 1; })()`, 10000);
  let v7 = (await a.eval("codexWalk.walk.view.path")) || {};
  await check("a warp of the game's is a way", async () => { v7 = (await a.eval("codexWalk.walk.view.path")) || {}; return carried && v7.via[0].kind === "warp" && v7.via[0].dir === "across" && !v7.via[0].needs; },
    () => JSON.stringify([v7.found, v7.reason, v7.via]));
  await a.waitFor(`document.getElementById("hud-text").textContent.includes("carries")`, 5000);
  let hud7 = await barLine(a);
  await check("the bar says how the warp is taken",
    async () => { hud7 = await barLine(a); return /^Next waypoint · 1\/1 \| Far cave · \d+ m to where the game carries you on, rest at the forge and talk to the maiden, then \d+ m on foot · Underground \| $/.test(hud7); }, () => hud7);
  let tips7 = await a.eval(`partsLayer.getLayers().filter((l) => l instanceof L.CircleMarker).map((l) => l.getTooltip().getContent())`);
  await check("the warp's mark says it too", async () => { tips7 = await a.eval(`partsLayer.getLayers().filter((l) => l instanceof L.CircleMarker).map((l) => l.getTooltip().getContent())`); return tips7.length === 1 && tips7[0] === "Rest at the forge and talk to the maiden (to the Underground)"; }, () => JSON.stringify(tips7));
  // Inside a small dungeon (stage 23c): the preview's cave under the
  // walk, a passage at height 60 from its mouth at (3640, 7248) east.
  const goTo = (place) => writeFileSync(dataDir, `${place}\n`);
  const DEEP = { name: "Deep in the cave", x: 3752, y: 7248, h: 60 };
  const r16 = await post("/api/routes", { name: "Into the cave", waypoints: [DEEP] });
  await post("/api/active", { route: r16.id });
  const pathTo = (id, extra = "true") => a.waitFor(`(() => { const v = codexWalk.walk.view;
    return v.path && v.path.target.route === ${JSON.stringify(id)} && v.path.found && (${extra}); })()`, 10000);
  // From the land: through the mouth and down, to the waypoint's floor.
  const inFromLand = await pathTo(r16.id);
  const v16 = (await a.eval("codexWalk.walk.view.path")) || { points: [[0, 0, 0]] };
  const end16 = v16.points[v16.points.length - 1];
  check("from the land a waypoint inside a dungeon is reached through its mouth", inFromLand && end16[2] === 60
    && v16.points.some((q) => Math.abs(q[0] - 3640) < 9 && Math.abs(q[1] - 7248) < 9) && !v16.ends_off_m,
    JSON.stringify([v16.found, v16.reason, Math.round(v16.length_m || 0), end16, v16.ends_off_m]));
  await check("on the land: no drawing of a dungeon", async () => !(await visible(a, "#inside-map")));
  // Stage 50: a waypoint in the cave's chamber no way reaches: the path
  // leads to the cave's entrance (its mark), not to the field over it,
  // and the bar and the mark there say the rest is inside.
  const CHAMBER = { name: "Sealed chamber", x: 3716, y: 7300, h: 20 };
  const r50 = await post("/api/routes", { name: "Into the chamber", waypoints: [CHAMBER] });
  await post("/api/active", { route: r50.id });
  const toMouth = await pathTo(r50.id, "!!v.path.entrance");
  const v50 = (await a.eval("codexWalk.walk.view.path")) || { points: [[0, 0, 0]] };
  const end50 = v50.points[v50.points.length - 1];
  check("a waypoint inside a dungeon no way reaches: the path leads to the dungeon's entrance", toMouth
    && v50.entrance.dungeon === "m31_07" && v50.entrance.name === "Test Hollow" && !v50.ends_off_m && !v50.reason
    && Math.abs(end50[0] - 3640) < 2 && Math.abs(end50[1] - 7248) < 2 && Math.abs(end50[2] - 100) < 2,
    JSON.stringify([v50.found, v50.reason, v50.entrance, end50, v50.ends_off_m]));
  await a.waitFor(`document.getElementById("hud-text").textContent.includes("entrance")`, 5000);
  let hud50 = await barLine(a);
  await check("the bar says the path leads to the entrance and the rest is inside",
    async () => { hud50 = await barLine(a); return /^Next waypoint · 1\/1 \| Sealed chamber · \d+ m on foot to the entrance of Test Hollow, the rest is inside \| /.test(hud50); }, () => hud50);
  let tip50 = await a.eval(`(() => { const m = partsLayer.getLayers().find((l) => l instanceof L.CircleMarker
    && (l.options.className || "").includes("entrance-mark")); return m ? m.getTooltip().getContent() : null; })()`);
  await check("a mark at the entrance says so", async () => { tip50 = await a.eval(`(() => { const m = partsLayer.getLayers().find((l) => l instanceof L.CircleMarker
    && (l.options.className || "").includes("entrance-mark")); return m ? m.getTooltip().getContent() : null; })()`); return tip50 === "The entrance of Test Hollow: the rest of the way is inside. No way in there to the waypoint is known from outside."; },
    () => JSON.stringify(tip50));
  const guide50 = await a.waitFor(`fetch("/api/guide", { cache: "no-store" }).then((r) => r.json()).then((g) => g.target
    && g.target.entrance === "m31_07" && Math.abs(g.target.px[0] - 3640) < 2 && Math.abs(g.target.px[1] - 7248) < 2)`, 5000);
  check("the in-game guide leads to the entrance", guide50,
    JSON.stringify(await a.eval(`fetch("/api/guide", { cache: "no-store" }).then((r) => r.json()).then((g) => g.target && [g.target.entrance, g.target.px])`)));
  await shot(a, "page-paths-entrance.png");
  await post("/api/active", { route: r16.id });
  await pathTo(r16.id, "!v.path.entrance");
  goTo("cave");
  const inside = await a.waitFor(`!!(codexPlan.player && codexPlan.player.inside)`, 10000);
  let pos = await a.eval(`fetch("/api/position", { cache: "no-store" }).then((r) => r.json())`);
  await check("inside: the true place beside the last one outside", async () => { pos = await a.eval(`fetch("/api/position", { cache: "no-store" }).then((r) => r.json())`); return inside && pos.inside && pos.inside.name === "overworld"
    && Math.abs(pos.inside.x - 3700) < 0.5 && Math.abs(pos.inside.y - 7248) < 0.5 && pos.map && !pos.map.live && pos.layer === "dungeon"; },
    () => JSON.stringify([pos.inside, pos.map, pos.layer, pos.block]));
  // The player stands on the path found from the land: it is kept.
  const shortIn = await pathTo(r16.id);
  await a.waitFor(`/^In /.test(document.getElementById("hud-text").textContent) && document.getElementById("hud-text").textContent.includes("on foot")`, 5000);
  let hud16 = await text(a, "#hud-text");
  await check("inside: the bar says where and how far on foot", async () => { hud16 = await text(a, "#hud-text"); return shortIn && /^In a dungeon: \d+ m to 1\/1 Deep in the cave on foot$/.test(hud16); }, () => hud16);
  let drawing = await a.eval(`(() => { const b = document.getElementById("inside-map");
    return { shown: !b.hidden, title: document.getElementById("inside-map-title").textContent,
      note: document.getElementById("inside-map-note").textContent,
      path: (b.querySelector(".im-path") || { getAttribute: () => "" }).getAttribute("d").split("L").length,
      you: !!b.querySelector(".im-you"), goal: !!b.querySelector(".im-goal"), out: !!b.querySelector(".im-out") }; })()`);
  await check("inside: the path's drawing with the player's dot and the waypoint", async () => { drawing = await a.eval(`(() => { const b = document.getElementById("inside-map");
    return { shown: !b.hidden, title: document.getElementById("inside-map-title").textContent,
      note: document.getElementById("inside-map-note").textContent,
      path: (b.querySelector(".im-path") || { getAttribute: () => "" }).getAttribute("d").split("L").length,
      you: !!b.querySelector(".im-you"), goal: !!b.querySelector(".im-goal"), out: !!b.querySelector(".im-out") }; })()`); return drawing.shown && drawing.title === "In a dungeon"
    && /^\d+ m to 1\/1 Deep in the cave$/.test(drawing.note) && drawing.path >= 2 && drawing.you && drawing.goal && !drawing.out; }, () => JSON.stringify(drawing));
  await a.eval(`followBox.checked = false; map.setView(ll(3700, 7248), 1, { animate: false }); 0`);
  await sleep(400);
  await shot(a, "page-paths-inside.png");
  // The endpoint is a safe marker. The item is still below it.
  let down = await a.eval(`(() => {
    const v = codexWalk.walk.view, old = v.path, at = [3700,7248,60];
    try {
      v.path = { ...old, points: [at], ends_short: true,
        notes: [{ kind: "descent", at, down_m: 40, text: "down the gravestone ledges." }] };
      updateGuide();
      return $("hud-text").textContent;
    } finally { v.path = old; updateGuide(); }
  })()`);
  await check("a staged descent gives directions at the safe marker",
    async () => { down = await a.eval(`(() => {
    const v = codexWalk.walk.view, old = v.path, at = [3700,7248,60];
    try {
      v.path = { ...old, points: [at], ends_short: true,
        notes: [{ kind: "descent", at, down_m: 40, text: "down the gravestone ledges." }] };
      updateGuide();
      return $("hud-text").textContent;
    } finally { v.path = old; updateGuide(); }
  })()`); return down.endsWith("0 m to the descent · From here: down the gravestone ledges."); }, () => down);
  // A waypoint clicked on the land over the cave (no height): out through
  // the mouth and back over it, never the passage under it.
  const OVER = { name: "On the hill", x: 3752, y: 7248 };
  const r17 = await post("/api/routes", { name: "Out of the cave", waypoints: [OVER] });
  await post("/api/active", { route: r17.id });
  const out = await pathTo(r17.id);
  const v17 = (await a.eval("codexWalk.walk.view.path")) || { points: [[0, 0, 0]] };
  const end17 = v17.points[v17.points.length - 1];
  check("from inside to the land over it: out through the mouth", out && end17[2] === 100 && v17.points[0][2] === 60 && v17.length_m > 150,
    JSON.stringify([v17.found, v17.reason, Math.round(v17.length_m || 0), v17.points[0], end17]));
  await a.waitFor(`document.getElementById("hud-text").textContent.includes("On the hill")`, 5000);
  const hud17 = await text(a, "#hud-text");
  // Stage 30: the path knows where it leaves the dungeon, the bar and
  // the drawing say how far that is and which waypoint the way leads to.
  await a.waitFor(`document.getElementById("hud-text").textContent.includes("way out")`, 5000);
  const hud17b = await text(a, "#hud-text");
  const m17 = /^In a dungeon: (\d+) m to 1\/1 On the hill on foot · (\d+) m to the way out$/.exec(hud17b) || [];
  const out17 = Number.isInteger(v17.out) ? v17.points[v17.out] : null;
  check("inside: the way out on the bar", !!out17 && out17[2] > 85 && Math.abs(out17[0] - 3640) < 12 && +m17[2] > 40 && +m17[2] < +m17[1], `${hud17} | ${hud17b} | ${JSON.stringify([v17.out, out17])}`);
  let drawing17 = await a.eval(`(() => { const b = document.getElementById("inside-map");
    return { shown: !b.hidden, note: document.getElementById("inside-map-note").textContent,
      out: !!b.querySelector(".im-out"), you: !!b.querySelector(".im-you") }; })()`);
  await check("inside: the drawing marks the way out and names the waypoint outside", async () => { drawing17 = await a.eval(`(() => { const b = document.getElementById("inside-map");
    return { shown: !b.hidden, note: document.getElementById("inside-map-note").textContent,
      out: !!b.querySelector(".im-out"), you: !!b.querySelector(".im-you") }; })()`); return drawing17.shown && drawing17.out && drawing17.you
    && /^\d+ m to the way out · \d+ m to 1\/1 On the hill$/.test(drawing17.note); }, () => JSON.stringify(drawing17));
  // The server makes the guide's target with the first position sample
  // after the path thread set the path, which can be after the page drew
  // that path: wait for the target to have it.
  const guideTarget = `fetch("/api/guide", { cache: "no-store" }).then((r) => r.json()).then((v) => v.target || {})`;
  // (By its route: the route before ends at the same spot.)
  await a.waitFor(`${guideTarget}.then((t) => t.route === ${JSON.stringify(r17.id)} && t.walk_m !== null)`, 5000);
  let g17 = await a.eval(guideTarget);
  await check("inside: the guide's target says the dungeon and the way on foot", async () => { g17 = await a.eval(guideTarget); return g17.inside === "m31_07" && g17.dungeon === null
    && g17.walk_m > 150 && g17.walk_m > g17.distance_m; }, () => JSON.stringify([g17.inside, g17.dungeon, g17.walk_m, g17.distance_m]));
  await shot(a, "page-paths-inside-out.png");
  // A waypoint put on something in a small dungeon is reached only in
  // that dungeon: 4 m from the player, but in another cave's name.
  const routeNext = async (id) => (await a.eval(`fetch("/api/data", { cache: "no-store" }).then((r) => r.json())`))
    .routes.find((x) => x.id === id).next;
  const NEAR = { name: "Grace in a cave", x: 3704, y: 7248, h: 60, grace: 73103 };
  const r19 = await post("/api/routes", { name: "Another cave", waypoints: [{ ...NEAR, dungeon: "m31_03" }] });
  await post("/api/active", { route: r19.id });
  await sleep(1500);
  await check("a waypoint in another dungeon is not reached from this one", async () => (await routeNext(r19.id)) === 0, async () => String(await routeNext(r19.id)));
  const r20 = await post("/api/routes", { name: "This cave", waypoints: [{ ...NEAR, dungeon: "m31_07" }] });
  await post("/api/active", { route: r20.id });
  const kept = r20.waypoints[0].dungeon === "m31_07" && r20.waypoints[0].grace === 73103;
  await a.waitFor(`document.getElementById("hud-text").textContent.includes("route complete")`, 8000);
  await check("a waypoint in this dungeon is reached inside it", async () => kept && (await routeNext(r20.id)) === null, async () => JSON.stringify([r20.waypoints[0], await routeNext(r20.id)]));
  await post("/api/active", { route: r17.id });
  // Outside again: the usual bar, no drawing; a click on the hill from
  // the land stays on the land.
  goTo("overworld");
  await a.waitFor(`codexPlan.player && !codexPlan.player.inside`, 10000);
  // The preview walks at height 100, on the land.
  const onLand = await pathTo(r17.id, "v.path.points[0][2] > 85");
  await a.waitFor(`/^On the hill · .*on foot/.test(document.getElementById("hud-text").textContent)`, 8000);
  const v18 = (await a.eval("codexWalk.walk.view.path")) || { points: [] };
  await check("outside again: the usual bar, no drawing, the path on the land", async () => onLand && v18.points.every((q) => q[2] > 85)
    && !(await visible(a, "#inside-map")) && /^Next waypoint · 1\/1 \| On the hill · \d+ m on foot \| \d+ m [NESW]{1,2}$/.test(await barLine(a)),
    async () => `${await barLine(a)} | ${JSON.stringify(v18.points.map((q) => q[2]).filter((h) => h <= 85))}`);
  // On the land over it, within the reach distance on the map and near
  // its height: a waypoint in the cave is not reached (stage 30: a grace
  // just inside a cave's mouth was ticked off on the way to the cave).
  const r21 = await post("/api/routes", { name: "Under the hill", radius_m: 200, waypoints: [{ ...NEAR, h: 100, dungeon: "m31_07" }] });
  await post("/api/active", { route: r21.id });
  await sleep(1500);
  await check("a waypoint in a dungeon is not reached from the land", async () => (await routeNext(r21.id)) === 0, async () => String(await routeNext(r21.id)));
  for (const h of [95, 140]) {
    const other = await post("/api/routes", { name: "Other floor " + h, radius_m: 200, waypoints: [{ ...NEAR, h, grace: undefined }] });
    await post("/api/active", { route: other.id });
    await sleep(1500);
    await check("same spot at height " + h + " stays pending on floor 100", async () => (await routeNext(other.id)) === 0);
  }
  const r22 = await post("/api/routes", { name: "On the hill", radius_m: 200, waypoints: [{ ...NEAR, h: 100, grace: undefined }] });
  await post("/api/active", { route: r22.id });
  await a.waitFor(`document.getElementById("hud-text").textContent.includes("route complete")`, 8000);
  await check("the same waypoint on the land is", async () => (await routeNext(r22.id)) === null, async () => String(await routeNext(r22.id)));
  let roof = await a.eval(`codexWalk.noteText([{kind:"jump",down_m:6}])`);
  await check("the roof jump names the run-up and takeoff", async () => { roof = await a.eval(`codexWalk.noteText([{kind:"jump",down_m:6}])`); return roof.includes("northwest") && roof.includes("8 m") && roof.includes("jump") && !/drop|ladder/i.test(roof); }, () => roof);
  const fence = { kind: "jump", down_m: -2.5, text: "Jump over the fence." };
  let [far, near] = await a.eval(`[${JSON.stringify(fence)}, ${JSON.stringify({ ...fence, atLip: true })}].map((n) => codexWalk.noteText([n]))`);
  await check("a jump listed by hand says its own words", async () => { ([far, near] = await a.eval(`[${JSON.stringify(fence)}, ${JSON.stringify({ ...fence, atLip: true })}].map((n) => codexWalk.noteText([n]))`)); return far === " · Ahead: Jump over the fence." && near === " · Jump over the fence."; }, () => JSON.stringify([far, near]));
  let statue = await a.eval(`codexWalk.noteText([{kind:"scripted",down_m:507,text:"jump off the statue's head"}])`);
  await check("a protected landing uses the guide's words", async () => { statue = await a.eval(`codexWalk.noteText([{kind:"scripted",down_m:507,text:"jump off the statue's head"}])`); return statue === " · Ahead: jump off the statue's head."; }, () => statue);
  let hole = await a.eval(`codexWalk.noteText([{kind:"drop",down_m:12,text:"Drop through the hole in the floor."}])`);
  await check("so does a drop", async () => { hole = await a.eval(`codexWalk.noteText([{kind:"drop",down_m:12,text:"Drop through the hole in the floor."}])`); return hole === " · One-way drop ahead (about 12 m). Drop through the hole in the floor."; }, () => hole);
  let aheadDrop = await a.eval(`codexWalk.noteText([{kind:"drop",down_m:14.25}])`);
  await check("a distant drop never tells the player to drop here", async () => { aheadDrop = await a.eval(`codexWalk.noteText([{kind:"drop",down_m:14.25}])`); return aheadDrop.includes("drop ahead") && !aheadDrop.includes("here"); }, () => aheadDrop);
  let ledge = await a.eval(`codexWalk.noteText([{kind:"drop",down_m:14.25,atLip:true}])`);
  await check("a short one-way drop names the action without claiming damage", async () => { ledge = await a.eval(`codexWalk.noteText([{kind:"drop",down_m:14.25,atLip:true}])`); return ledge.includes("Drop down here") && ledge.includes("14 m") && !ledge.includes("health"); }, () => ledge);
  // Stage 57b: the bar's line for a closed way. A boss's fog wall names
  // the boss nearest to where it stands (spoiler-free: its region only);
  // a key of two halves names the one not held yet.
  // A made-up places list with one boss (this phase's page loads none),
  // put back afterwards.
  const gate = await a.eval(`(async () => {
    const P = codexPlaces.places, kept = P.file;
    const boss = { id: "b1", kind: "boss", name: "Test Warden", region: "Test Vale", map: "overworld", x: 3600, y: 7200, h: 100, flags: [999999990] };
    P.file = { build: kept ? kept.build : "", places: [boss] };
    const box = document.createElement("span");
    const line = (b) => { box.dataset.key = ""; codexWalk.gateLine(box, { found: true, blocked: b }); return box.textContent; };
    const fog = { id: 1, kind: "boss", says: "A boss's fog wall: open once the boss is beaten", map: boss.map,
      at: [boss.x + 20, boss.y, boss.h], boss: [boss.x + 1, boss.y, boss.h] };
    const named = line(fog);
    // Finding 13: far away where to go, "Dismount first" only close by.
    const door = { id: 5, kind: "one_way", says: "Open the door", go: "Ride to the door of Test Catacombs.", go_only: true,
      stance: "Dismount first.", map: boss.map, at: [3600, 7200, 100] };
    const shut = { ...door, says: "Opens from the other side", go_only: false, stance: undefined };
    const at = (b, rest, more) => { box.dataset.key = ""; codexWalk.gateLine(box, { found: true, blocked: b, rest, ...more }); return box.textContent; };
    const end = { map: "overworld", at: [3600, 7200, 100] };
    const cross = (rest) => codexWalk.crossText({ rest, then: 50, via: [{ kind: "lift", dir: "down", stance: "Dismount first.", from: end, to: end }] });
    const far = { door: [at(door, 533), at(door, 14), at(door, 5, { off: true })], shut: [at(shut, 533), at(shut, 14)],
      behind: at(door, 5, { via: [{}] }), noWayIn: [at(shut, 533, { noWayIn: true }), at(shut, 14, { noWayIn: true })] };
    const W = codexWalk.walk, keptView = W.view;
    W.view = { path: { parts: [] } };
    far.cross = [cross(300), cross(10)];
    const wheel = { rest: 3, then: 50, via: [{ kind: "lift", name: "the waterwheel", dir: "down", from: end, to: end }] };
    far.wheel = [codexWalk.crossText(wheel), codexWalk.crossText({ ...wheel, aboard: true })];
    // A ledge in the shaft: said before the ride, with the way on.
    far.ledge = ["Step off", "Run off"].map((step_off) => codexWalk.crossText({ rest: 30, then: 50, via: [{ kind: "lift", dir: "down", step_off, from: end, to: end }] }));
    W.view = keptView;
    const entry = { ...fog, says: "Dismount first. Stop at the boss fog. Enter when ready.", action: { phases: [{ step: "enter" }] } };
    const entrance = line(entry);
    const crater = line({ ...fog, id: 3, says: "The crater of the fallen star: open once its boss is beaten" });
    const flip = (on) => { const b = $("items-spoiler"); b.checked = on; b.dispatchEvent(new Event("change")); };
    flip(true);
    const hidden = line(fog);
    const hiddenEntrance = line(entry);
    const found = codexPlaces.nameShown(boss);
    flip(false);
    // And a made-up item list with the half not held yet, put back too.
    const I = codexItems.items, keptItems = I.file;
    I.file = { areas: [{ id: "m60_40", name: "Test Vale" }], entries: [{ flag: 999999991, items: [{ id: 8106, t: 1, name: "Dectus Medallion (Right)" }],
      places: [{ map: "overworld", x: 3610, y: 7210, h: 100, block: "m60_40_36_00" }] }] };
    const lift = line({ id: 2, kind: "key", says: "The Grand Lift of Dectus: needs both halves of the Dectus Medallion",
      map: "overworld", at: [3600, 7200, 100], item: 8106, item_held: false });
    I.file = keptItems;
    P.file = kept;
    // Stage 67: a hidden wall, in the bar and the route list (one line
    // builder) and in the line about a best order.
    const wall = { id: 30031570, kind: "wall", says: "Hit this wall to open the way.", map: "overworld", at: [3600, 7200, 100] };
    const walls = { plain: [line(wall), codexWalk.closedSays(wall)] };
    flip(true);
    walls.hidden = [line(wall), codexWalk.closedSays(wall)];
    // A door a quest opens: names only while not spoiler-free.
    const quest = { id: 7, kind: "event", says: "Bring the witch the treasure.", named: "Test Rise: give Test Witch the treasure.", map: "overworld", at: [3600, 7200, 100] };
    const quests = { hidden: line(quest) };
    flip(false);
    quests.plain = line(quest);
    return { boss: boss.name, region: boss.region, found, named, hidden, lift, crater, entrance, hiddenEntrance, walls, quests, far };
  })()`);
  check("a door a quest opens says who only while not spoiler-free",
    gate.quests.plain === "Test Rise: give Test Witch the treasure." && gate.quests.hidden === "Bring the witch the treasure.", JSON.stringify(gate.quests));
  check("a hidden wall says to hit it, and spoiler-free only that the way goes on",
    gate.walls.plain.every((t) => t === "Hit this wall to open the way.") && gate.walls.hidden.every((t) => t === "The way goes on here."), JSON.stringify(gate.walls));
  check("a closed way says where to go from afar, and to dismount only close to it", JSON.stringify(gate.far.door) === JSON.stringify(
    ["Ride to the door of Test Catacombs.", "Dismount first. Open the door", "Ride to the door of Test Catacombs."])
    && gate.far.shut.join("|") === "Ride to the door of Test Catacombs. Opens from the other side|Opens from the other side"
    && gate.far.behind === "Open the door", JSON.stringify(gate.far));
  // What hangs over its ground says so, at its own place only, and never
  // where no way in is known.
  const hang = await a.eval(`(() => {
    const at = { map: "overworld", x: 2090, y: 5241.5 }, open = { noWayIn: false, short: null };
    return [hangs(at, open), hangs({ ...at, x: 2094 }, open), hangs({ ...at, map: "dlc" }, open),
      hangs(at, { ...open, noWayIn: true }), hangs({ map: "dlc", x: 5227.6, y: 4317.1 }, open), HANGS_SAYS];
  })()`);
  check("what hangs overhead is told apart, and only where a way leads below it",
    JSON.stringify(hang) === JSON.stringify([true, false, false, false, true, "It hangs overhead. Shoot it down."]), JSON.stringify(hang));
  // Finding 23: the back of a door that opens from its other side, and no
  // way round known: no way in, and nothing sends the player to the door.
  check("a door that opens only from its other side says no way in is known",
    gate.far.noWayIn.every((t) => t === "No way in is known · Opens from the other side"), JSON.stringify(gate.far.noWayIn));
  check("a connection asks for the stance only close to it", !gate.far.cross[0].includes("Dismount")
    && gate.far.cross[1].endsWith("Dismount first"), JSON.stringify(gate.far.cross));
  check("the waterwheel names the ride and stops pointing back once aboard",
    gate.far.wheel[0].includes("ride the waterwheel down") && gate.far.wheel[1].startsWith("on the waterwheel, then "),
    JSON.stringify(gate.far.wheel));
  check("a lift left at a ledge says so before the ride",
    gate.far.ledge[0].includes("take the lift down and step off at the ledge, then 50 m on foot")
      && gate.far.ledge[1].includes("and run off at the ledge"), JSON.stringify(gate.far.ledge));
  check("an entry fog keeps its approach instruction in either spoiler mode",
    gate.entrance === "Dismount first. Stop at the boss fog. Enter when ready." && gate.entrance === gate.hiddenEntrance, gate.entrance);
  check("a fog wall names its boss and region", gate.named === `A fog wall: beat ${gate.boss} (${gate.region}) first`, JSON.stringify(gate));
  check("a way that waits for a boss leads with its name", gate.crater === `The crater of the fallen star: beat ${gate.boss} (${gate.region}) first`, gate.crater);
  check("spoiler-free, a fog wall names the boss's region only", gate.found
    || (gate.hidden === `A fog wall: beat the boss of ${gate.region} first` && !gate.hidden.includes(gate.boss)), JSON.stringify(gate));
  check("a Grand Lift without its medallion says so, and where the half lies", gate.lift
    .startsWith("The Grand Lift of Dectus: needs both halves of the Dectus Medallion (Dectus Medallion (Right), not held yet) · in Test Vale,"), gate.lift);
  // Stage 71: every key item of a gate, its buttons, and "here" staying put.
  const two = await a.eval(`(async () => {
    const I = codexItems.items, keptItems = I.file, keptPlan = plan.addToRoute;
    I.file = { areas: [{ id: "m60_40", name: "Test Vale" }, { id: "m60_41", name: "Far Vale" }], entries: [
      { flag: 999999992, items: [{ id: 8105, t: 1, name: "Dectus Medallion (Left)" }],
        places: [{ map: "overworld", x: 3650, y: 7250, h: 100, block: "m60_40_36_00" }] },
      { flag: 999999993, items: [{ id: 8106, t: 1, name: "Dectus Medallion (Right)" }],
        places: [{ map: "overworld", x: 3900, y: 7400, h: 100, block: "m60_41_36_00" }] }] };
    const added = [];
    plan.addToRoute = (wp, opts) => { added.push([wp, opts]); return Promise.resolve(); };
    const lift = { id: 2, kind: "key", says: "The Grand Lift of Dectus: needs both halves of the Dectus Medallion",
      map: "overworld", at: [3600, 7200, 100], item: 8105, item_held: false,
      needs: [{ id: 8105, held: false }, { id: 8106, held: false }] };
    const box = document.createElement("span");
    const draw = (b) => { box.dataset.key = ""; codexWalk.gateLine(box, { found: true, blocked: b }); };
    const btns = () => [...box.querySelectorAll("button")].map((x) => x.textContent);
    draw(lift);
    const both = { text: box.textContent, buttons: btns(), rows: box.querySelectorAll(".gate-item").length };
    // The "here" of the second item: the view goes there, and the page stops following the player.
    followBox.checked = true;
    map.setView(ll(100, 100), 1, { animate: false });
    box.querySelectorAll(".gate-item")[1].querySelector("button").click();
    const c = map.getCenter(), want = ll(3900, 7400);
    const shown = { follow: followBox.checked, off: Math.hypot(c.lat - want.lat, c.lng - want.lng) };
    map.closePopup();
    // Its "add to route": the item as a waypoint with its flag, before the stop.
    box.querySelectorAll(".gate-item")[0].querySelectorAll("button")[1].click();
    const adds = added.map(([w, o]) => ({ name: w.name, items: w.items, x: w.x, now: o && o.now }));
    // One half held: named as held, without buttons; the other keeps its two.
    draw({ ...lift, item: 8106, needs: [{ id: 8105, held: true }, { id: 8106, held: false }] });
    const half = { text: box.textContent, rows: [...box.querySelectorAll(".gate-item")].map((r) => r.querySelectorAll("button").length) };
    // An item with no known place is named without buttons.
    draw({ ...lift, needs: [{ id: 8105, held: false }, { id: 7777, held: false }] });
    const noPlace = { text: box.textContent, rows: [...box.querySelectorAll(".gate-item")].map((r) => r.querySelectorAll("button").length) };
    // Spoiler-free hides the names, as it does today.
    const flip = (on) => { const b2 = $("items-spoiler"); b2.checked = on; b2.dispatchEvent(new Event("change")); };
    flip(true);
    draw(lift);
    const hidden = box.textContent;
    flip(false);
    // An older answer with only the first item still reads.
    draw({ ...lift, needs: undefined, item: 8106 });
    const old = { text: box.textContent, buttons: btns() };
    I.file = keptItems;
    plan.addToRoute = keptPlan;
    return { both, shown, adds, half, noPlace, hidden, old };
  })()`);
  check("a gate of two halves names both, each with its area, here and add to route",
    two.both.rows === 2 && two.both.text.includes("Dectus Medallion (Left), not held yet · in Test Vale,")
    && two.both.text.includes("Dectus Medallion (Right), not held yet · in Far Vale,")
    && two.both.buttons.join() === "here,add to route,here,add to route", JSON.stringify(two.both));
  check("\"here\" shows the item's spot, and the view stays there: the page stops following the player",
    two.shown.follow === false && two.shown.off < 1e-3, JSON.stringify(two.shown));
  check("\"add to route\" adds the item with its flag, before the stop that needs it",
    two.adds.length === 1 && two.adds[0].name === "Dectus Medallion (Left)" && JSON.stringify(two.adds[0].items) === "[999999992]"
    && two.adds[0].x === 3650 && two.adds[0].now === true, JSON.stringify(two.adds));
  check("a half already held is named as held and has no buttons; the other one has both",
    two.half.text.includes("Dectus Medallion (Left), held") && two.half.rows.join() === "0,2", JSON.stringify(two.half));
  check("an item with no known place is named without buttons", two.noPlace.text.includes("a key, not held yet")
    && two.noPlace.rows.join() === "2,0", JSON.stringify(two.noPlace));
  check("spoiler-free, the halves' names stay hidden", !two.hidden.includes("Dectus Medallion (") && two.hidden.includes("a key"), two.hidden);
  check("an answer of an older server (one item only) still shows its line", two.old.text.includes("(Dectus Medallion (Right), not held yet) · in Far Vale,")
    && two.old.buttons.join() === "here,add to route", JSON.stringify(two.old));
  // A fixed position so "Wall here" always means the same first link.
  goTo("at 3520 7320 100");
  const wallTrip = await post("/api/routes", { name: "Past the wall", radius_m: 5,
    waypoints: [{ name: "East across the field", x: 3600, y: 7320, h: 100 }] });
  await post("/api/active", { route: wallTrip.id });
  const direct = "v.path.points[0][0] === 3520 && v.path.length_m <= 81";
  await check("the guide bar offers Wall here on a walk", async () => await pathTo(wallTrip.id, direct)
    && await visible(a, "#wall-here"));
  await a.clickSel("#wall-here");
  await check("Wall here closes the link and finds the way round", async () => await a.waitFor('!$("wall-undo").hidden && $("wall-result").textContent.includes("Way closed")')
    && await pathTo(wallTrip.id, "v.path.length_m > 81"), async () => await text(a, "#wall-result"));
  await a.clickSel("#wall-undo");
  await check("Undo restores the shorter walk", async () => await pathTo(wallTrip.id, direct));
  await a.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  // The drawer folds away after the resize; the bar is clear of it then.
  await a.waitFor('document.body.classList.contains("panel-closed") && getComputedStyle($("hud")).visibility === "visible"');
  await check("Wall here fits on a phone", async () => await visible(a, "#wall-here") && await a.eval(`(() => {
    const r = $("wall-here").getBoundingClientRect();
    return r.left >= 0 && r.right <= innerWidth && r.bottom <= innerHeight && r.height >= 40;
  })()`));
  await a.clickSel("#wall-here");
  await a.waitFor('!$("wall-undo").hidden');
  await shot(a, "page-wall-phone.png");
  await a.clickSel("#wall-show");
  await check("the phone lists the wall just marked", async () => await a.waitFor('$("wall-list").textContent.includes("Marked by you")'));
  await a.clickSel("#wall-list button");
  await check("the list reopens a wall", async () => await a.waitFor('!$("wall-list").childElementCount && $("wall-note").textContent.includes("reopened")')
    && await pathTo(wallTrip.id, direct));
  await a.clickSel("#wall-done");
  await a.call("Emulation.clearDeviceMetricsOverride");
  goTo("overworld");
  // GATE_SHOTS=<folder>: the line in the real bar, at desktop and phone width.
  if (process.env.GATE_SHOTS) {
    const farRoute = await post("/api/routes", { name: "Gate shots", radius_m: 5, waypoints: [{ name: "The lift", x: 3900, y: 7400, map: "overworld", h: 100 }] });
    await post("/api/active", { route: farRoute.id });
    await a.waitFor(`!document.getElementById("hud").hidden`, 10000);
    await a.eval(`(() => {
      const I = codexItems.items;
      I.file = { areas: [{ id: "m60_40", name: "Test Vale" }, { id: "m60_41", name: "Far Vale" }], entries: [
        { flag: 999999992, items: [{ id: 8105, t: 1, name: "Dectus Medallion (Left)" }],
          places: [{ map: "overworld", x: 3650, y: 7250, h: 100, block: "m60_40_36_00" }] },
        { flag: 999999993, items: [{ id: 8106, t: 1, name: "Dectus Medallion (Right)" }],
          places: [{ map: "overworld", x: 3900, y: 7400, h: 100, block: "m60_41_36_00" }] }] };
      const lift = { id: 2, kind: "key", says: "The Grand Lift of Dectus: needs both halves of the Dectus Medallion",
        map: "overworld", at: [3600, 7200, 100], item: 8105, item_held: false,
        needs: [{ id: 8105, held: false }, { id: 8106, held: false }, { id: 7777, held: false }] };
      // The bar's own redraws would clear it: its line is always this gate.
      const orig = codexWalk.gateLine;
      codexWalk.gateLine = (box, g) => orig(box, box.id === "hud-gate" ? { found: true, blocked: lift } : g);
      codexWalk.gateLine($("hud-gate"), null);
      return 0;
    })()`);
    for (const [name, w, h, mobile] of [["gate-desktop", 1280, 900, false], ["gate-phone", 390, 844, true]]) {
      await a.call("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile });
      await sleep(800);
      console.log("gate shot", name, await a.eval(`$("hud-gate").hidden + " " + $("hud-gate").textContent.slice(0, 80)`));
      const r = await a.call("Page.captureScreenshot", { format: "png" });
      writeFileSync(join(process.env.GATE_SHOTS, `${name}.png`), Buffer.from(r.result.data, "base64"));
    }
    await a.call("Emulation.clearDeviceMetricsOverride");
  }
  await a.close();
}

// --- guide: the in-game guide's settings and the fast travel bar -----------------

async function guide() {
  const a = await openPage(`${base}/?zoom=0`);
  const g = () => a.eval(`fetch("/api/guide", { cache: "no-store" }).then((r) => r.json())`);
  const config = () => readFileSync(join(dataDir, "config.toml"), "utf8");
  await a.clickSel("#tab-guide");
  await a.waitFor(`codexGuide.view !== null`);
  await a.idle();
  await check("guide tab: defaults shown", async () => await a.eval(`$("guide-on").checked && !$("guide-pillar")
    && $("guide-arrow").checked && $("guide-trail").checked && $("guide-color").value === "#ffc850"
    && $("guide-far").value === "" && $("guide-far").placeholder === "any"`));
  await check("the Guide tab explains a missing walk, a lift ride and a closed way", async () => await a.eval(`(() => {
    const v = codexGuide.view, old = v.target;
    const show = (state) => {
      v.target = { on_player_map: true, ...state };
      renderGuide();
      return $("guide-where").textContent;
    };
    try {
      return /^Showing the way to .* in the game/.test(show({ index: 0, total: 1, name: "Church" }))
        && /^Showing the way to .* Travel to a Site of Grace, then 120 m on foot/.test(show({ index: 0, total: 1, name: "Church",
          fast_travel: { grace: 1, foot_m: 120, pauses: false } }))
        && /^Walking guidance resumes after fast travel/.test(show({ index: 0, total: 1, name: "Church",
          fast_travel: { grace: 1, foot_m: 120, pauses: true } }))
        && /No walking path/.test(show({ no_path: true }))
        && /Wait for the lift/.test(show({ lift_exit: true }))
        && /Step off at the ledge/.test(show({ lift_exit: true, hand_lift: "Ride the waterwheel down. Step off at the ledge (321 m)." }))
        && show({ lift_exit: true, hand_lift: "Ride the lift down. Run off at the ledge." }) === "Ride the lift down. Run off at the ledge."
        && /35%/.test(show({ closed: "A direct drop costs about 35% of your health." }));
    } finally {
      v.target = old;
      renderGuide();
    }
  })()`));
  await check("style: the three choices are offered when the game has the grace light, the grace light chosen (the default)",
    async () => await a.eval(`$("guide-style-grace").checked && !$("guide-style-drawn").disabled && !$("guide-style-grace").disabled
      && !$("guide-style-both").disabled && $("guide-style-note").hidden`) && (await g()).grace.available === true);
  await check("style: each choice says what it looks like", async () => /arrows.*trail/is.test(await text(a, "#guide-style"))
    && /golden\s+light.*its shape, brightness and height/is.test(await text(a, "#guide-style")),
    async () => await text(a, "#guide-style"));
  await check("shape: the flow is the default, to be chosen with the grace light (the default style)",
    async () => (await g()).settings.shape === "flow" && await a.eval(`$("guide-shape-flow").checked && !$("guide-shape-flow").disabled
      && !$("guide-shape-line").disabled && !$("guide-shape-rays")`));
  await check("shape: each choice says what it looks like", async () => /Line.*Points of gold every few metres.*one band on the ground.*line to follow/is.test(await text(a, "#guide-shape"))
    && /Flow.*runs along the way ahead of you.*ribbons and sparkles.*direction/is.test(await text(a, "#guide-shape")), async () => await text(a, "#guide-shape"));
  await check("brightness: brighter by day is the default, to be chosen with the grace light",
    async () => (await g()).settings.brightness === "day" && await a.eval(`$("guide-bright-day").checked && !$("guide-bright-day").disabled
      && !$("guide-bright-clear").disabled && !$("guide-bright-subtle").disabled`));
  await check("brightness: each choice says what it looks like", async () => /Brighter by day.*day in the game.*subtle\s+at night/is.test(await text(a, "#guide-bright"))
    && /Clear.*every 8 m in Flow.*every 3 m in Line/is.test(await text(a, "#guide-bright"))
    && /Subtle.*every 11 m in\s+Flow.*every 6 m in Line/is.test(await text(a, "#guide-bright")),
    async () => await text(a, "#guide-bright"));
  await check("guide tab: graces counted", async () => /5 of 6 Sites of Grace discovered/.test(await text(a, "#guide-graces")),
    async () => await text(a, "#guide-graces"));

  // A second tab, as a phone would be: follows changes without reloading.
  const b = await openPage(`${base}/?zoom=0`);
  await b.clickSel("#tab-guide");
  await b.waitFor(`codexGuide.view !== null`);

  await check("path shown ahead defaults to each style's range", async () => await a.eval(`$("guide-ahead").value === "0"`));
  await a.eval(`(() => { const s = $("guide-ahead"); s.value = "20"; s.dispatchEvent(new Event("change")); })()`);
  await b.waitFor(`$("guide-ahead").value === "20"`);
  await check("both pages and config use the new path distance", async () => (await g()).settings.path_ahead_m === 20
    && config().includes("path_ahead_m = 20"));

  // The distance box, as a person leaves it (the change event).
  const setFar = (m) => a.eval(`(() => { const f = $("guide-far"); f.focus(); f.value = ${JSON.stringify(m)};
    f.dispatchEvent(new Event("change")); f.blur(); return 1; })()`);
  await a.activate();
  // The drawn guide's own switches count with the drawn guide (the grace
  // light is the default style since 0.4.1).
  await a.clickSel("#guide-style-drawn");
  await a.idle();
  let v = await g();
  await check("the retired pillar control and setting are absent", async () => !("pillar" in v.settings)
    && !/pillar/i.test(await text(a, "#pane-guide")));
  await a.eval(`(() => { const c = $("guide-color"); c.value = "#40a0ff"; c.dispatchEvent(new Event("change")); return 1; })()`);
  await a.idle();
  await setFar("900");
  await a.idle();
  v = await g();
  await check("colour and fast travel distance saved", async () => { v = await g(); return v.settings.color === "#40a0ff" && v.settings.fast_travel_m === 900
    && config().includes('color = "#40a0ff"') && config().includes("fast_travel_from_m = 900"); }, () => config().replace(/\n/g, " | "));
  await b.activate();
  await check("the other tab follows without reloading", async () => await b.waitFor(`$("guide-color").value === "#40a0ff" && $("guide-far").value === "900"`));
  await b.close();
  await a.activate();
  await setFar("50");
  await a.idle();
  v = await g();
  await check("a bad distance is refused and the old one kept", async () => v.settings.fast_travel_m === 900
    && (await a.eval(`$("guide-far").value`)) === "900" && !(await a.eval(`$("toast").hidden`)),
    async () => await text(a, "#toast"));
  // 600, the default before, can be chosen; empty is whenever it is shorter.
  await setFar("600");
  await a.idle();
  await check("600 m can be chosen and stays", async () => (await g()).settings.fast_travel_m === 600 && config().includes("fast_travel_from_m = 600")
    && !config().includes("fast_travel_m = "));
  await setFar("");
  await a.idle();
  await check("an empty distance: whenever it is shorter", async () => (await g()).settings.fast_travel_m === 0 && config().includes("fast_travel_from_m = 0")
    && (await a.eval(`$("guide-far").value`)) === "");
  // The style: the grace light alone greys the drawn guide's own switches
  // (it is the default: the drawn guide first, so that the choice is saved).
  await a.clickSel("#guide-style-drawn");
  await a.idle();
  await a.clickSel("#guide-style-grace");
  await a.idle();
  v = await g();
  await check("style grace light: saved", async () => { v = await g(); return v.settings.style === "grace" && config().includes('style = "grace"'); },
    () => config().replace(/\n/g, " | "));
  await check("style grace light: the drawn arrows, trail and colour are greyed",
    async () => await a.eval(`$("guide-style-grace").checked && $("guide-arrow").disabled
      && $("guide-trail").disabled && $("guide-color").disabled`));
  await check("Grace light starts 1.2 m above the ground", async () => v.settings.height_m === 1.2
    && await a.eval(`$("guide-height").value === "1.2" && !$("guide-height").disabled`));
  for (const m of [0.2, 0.5, 1.2, 0.8]) {
    await a.eval(`(() => { const h = $("guide-height"); h.value = "${m}"; h.dispatchEvent(new Event("change")); return 1; })()`);
    await a.idle();
    await check(`Grace light saves ${m} m`, async () => (await g()).settings.height_m === m && config().includes(`height_m = ${m}`));
  }
  // The grace light's brightness: three choices, saved and shown again.
  await check("brightness: the three choices can be made with the grace light", async () => await a.eval(`!$("guide-bright-day").disabled
    && !$("guide-bright-clear").disabled && !$("guide-bright-subtle").disabled && $("guide-bright-day").checked`));
  check("brightness: the next save writes it, as brighter by day", /brightness = "day"/.test(config()),
    config().replace(/\n/g, " | "));
  await a.clickSel("#guide-bright-clear");
  await a.idle();
  v = await g();
  await check("brightness clear: saved", async () => { v = await g(); return v.settings.brightness === "clear" && config().includes('brightness = "clear"')
    && v.settings.style === "grace"; }, () => config().replace(/\n/g, " | "));
  await a.clickSel("#guide-bright-subtle");
  await a.idle();
  v = await g();
  await check("brightness subtle: saved, the other settings kept", async () => v.settings.brightness === "subtle"
    && config().includes('brightness = "subtle"') && v.settings.style === "grace" && v.settings.color === "#40a0ff"
    && (await a.eval(`$("guide-bright-subtle").checked && !$("guide-bright-clear").checked && !$("guide-bright-day").checked`)),
    config().replace(/\n/g, " | "));
  // The grace light's shape: the line or the flow, saved and shown again.
  await check("shape: every choice can be made with the grace light", async () => await a.eval(`!$("guide-shape-line").disabled
    && !$("guide-shape-flow").disabled && $("guide-shape-flow").checked`) && /shape = "flow"/.test(config()),
    config().replace(/\n/g, " | "));
  await a.clickSel("#guide-shape-line");
  await a.idle();
  v = await g();
  await check("shape line: saved, the other settings kept", async () => v.settings.shape === "line" && config().includes('shape = "line"')
    && v.settings.brightness === "subtle" && v.settings.style === "grace"
    && (await a.eval(`$("guide-shape-line").checked && !$("guide-shape-flow").checked`)), config().replace(/\n/g, " | "));
  await a.clickSel("#guide-shape-flow");
  await a.idle();
  v = await g();
  await check("shape flow: saved, the other settings kept", async () => v.settings.shape === "flow" && config().includes('shape = "flow"')
    && v.settings.brightness === "subtle" && v.settings.style === "grace"
    && (await a.eval(`$("guide-shape-flow").checked && !$("guide-shape-line").checked`)),
    config().replace(/\n/g, " | "));
  // The rays of 0.5.9 and before: an old page that still sends them gets the flow.
  await a.eval(`api("PUT", "/api/guide", { ...codexGuide.view.settings, shape: "rays" }).then(() => reloadGuide())`);
  await a.idle();
  await check("shape rays from an old page: read as the flow", async () => (await g()).settings.shape === "flow" && config().includes('shape = "flow"'));
  await a.eval(`$("guide-style").scrollIntoView(); 0`);
  await shot(a, "page-guide-style.png");
  await a.eval(`$("guide-height").scrollIntoView({block: "center"}); 0`);
  await shot(a, "page-guide-height.png");
  await a.clickSel("#guide-style-both");
  await a.idle();
  v = await g();
  await check("style both: saved, the drawn guide's switches count again", async () => v.settings.style === "both"
    && config().includes('style = "both"') && (await a.eval(`$("guide-style-both").checked
      && !$("guide-color").disabled`)));
  const c = await openPage(`${base}/?zoom=0`);
  await c.clickSel("#tab-guide");
  await check("style: a page opened later shows the choice", async () => await c.waitFor(`codexGuide.view !== null
    && $("guide-style-both").checked && !$("guide-style-drawn").checked`),
    async () => await c.eval(`JSON.stringify([codexGuide.view === null, ...["both", "drawn", "grace"].map((s) => $("guide-style-" + s).checked)])`));
  await check("brightness: a page opened later shows the choice, to be changed with the style both",
    async () => await c.eval(`$("guide-bright-subtle").checked && !$("guide-bright-subtle").disabled && !$("guide-bright-day").checked`));
  await check("a new page keeps the chosen distance across styles", async () => await c.eval(`$("guide-ahead").value === "20" && !$("guide-ahead").disabled`));
  await check("shape: a page opened later shows the choice", async () => await c.eval(`$("guide-shape-flow").checked
    && !$("guide-shape-flow").disabled && !$("guide-shape-line").checked`));
  await c.clickSel("#guide-shape-line");
  await c.idle();
  await check("shape line: saved from the other page", async () => (await g()).settings.shape === "line" && config().includes('shape = "line"'));
  await c.clickSel("#guide-bright-day");
  await c.idle();
  await check("brightness by day: saved from the other page", async () => (await g()).settings.brightness === "day"
    && config().includes('brightness = "day"') && (await g()).settings.style === "both");
  await c.close();
  await a.activate();
  await a.clickSel("#guide-style-drawn");
  await a.idle();
  v = await g();
  await check("style drawn guide: saved, the other settings kept", async () => { v = await g(); return v.settings.style === "drawn" && config().includes('style = "drawn"')
    && v.settings.color === "#40a0ff" && !("pillar" in v.settings); }, () => config().replace(/\n/g, " | "));
  await check("style drawn guide: the brightness is kept and greyed", async () => v.settings.brightness === "day"
    && await a.eval(`$("guide-bright-day").checked && $("guide-bright-day").disabled && $("guide-bright-clear").disabled`));
  await check("Drawn guide keeps the grace light height and disables the control", async () => v.settings.height_m === 0.8
    && await a.eval(`$("guide-height").value === "0.8" && $("guide-height").disabled`));
  await check("style drawn guide: the shape is kept and greyed", async () => v.settings.shape === "line"
    && await a.eval(`$("guide-shape-line").checked && $("guide-shape-line").disabled
      && $("guide-shape-flow").disabled`));
  await a.clickSel("#guide-on");
  await a.idle();
  await check("guide off: saved, parts and style greyed", async () => (await g()).settings.enabled === false
    && (await a.eval(`$("guide-color").disabled && $("guide-trail").disabled && $("guide-style-drawn").disabled
      && $("guide-style-grace").disabled && $("guide-ahead").disabled`)));
  await a.clickSel("#guide-on");
  await a.idle();

  // Fast travel: a waypoint 1.4 km away by the made-up "south" grace.
  const post = (path, body) => a.eval(`fetch(${JSON.stringify(path)}, { method: "POST",
    headers: { "Content-Type": "application/json" }, body: ${JSON.stringify(JSON.stringify(body))} }).then((r) => r.json())`);
  const r = await post("/api/routes", { name: "Far south", waypoints: [{ name: "Castle gate", x: 4100, y: 8600 }] });
  await post("/api/active", { route: r.id });
  const ok = await a.waitFor(`!$("hud-ft").hidden`, 8000);
  await check("bar: fast travel suggested for a far waypoint", async () => ok
    && /^Fast travel to Preview grace south \(35 m from it\)$/.test(await text(a, "#hud-ft")), async () => await text(a, "#hud-ft"));
  await check("bar: next waypoint still named", async () => /^Next waypoint · 1\/1 \| Castle gate( · |$| \|)/.test(await barLine(a)), async () => await barLine(a));
  await check("map: the grace is marked", async () => (await a.eval(`document.querySelectorAll(".grace-mark").length`)) === 1);
  // The mark lets clicks through to the grace's own symbol under it
  // (before 17b it took them and showed only its title).
  await check("map: the grace's mark takes no clicks", async () => await a.eval(`getComputedStyle(document.querySelector(".grace-mark")).pointerEvents === "none"
    && !document.querySelector(".grace-mark").getAttribute("title")`));
  await check("guide tab: says where to fast travel", async () => /Fast travel to Preview grace south/.test(await text(a, "#guide-where")),
    async () => await text(a, "#guide-where"));
  await a.activate();
  await a.eval(`map.setView(ll(3900, 7900), -2, { animate: false }); 0`);
  await sleep(500);
  await shot(a, "page-guide.png");
  // Farther than the setting: no suggestion.
  // In the walk's cave (10 s of every 30) the walk from the player is not
  // known, so fast travel is suggested there: the waits below outlast a
  // visit.
  await setFar("5000");
  await a.idle();
  await check("no suggestion when the waypoint is nearer than the setting", async () => await a.waitFor(`$("hud-ft").hidden`, 15000));
  await setFar("600");
  await a.idle();
  await a.waitFor(`!$("hud-ft").hidden`, 8000);
  // A waypoint near the player: walk.
  const near = await post("/api/routes", { name: "Near", waypoints: [{ name: "Church", x: 3700, y: 7480 }] });
  await post("/api/active", { route: near.id });
  await check("no suggestion for a near waypoint", async () => await a.waitFor(`$("hud-ft").hidden
    && document.querySelectorAll(".grace-mark").length === 0`, 15000));
  // (The walk steps into a cave for 10 s of every 30. This preview has no
  // path data, so the search ends without a path.)
  await check("guide tab: says that no walking path is known", async () => await a.waitFor(`/No walking path is known from here/
    .test($("guide-where").textContent)`, 25000), async () => await text(a, "#guide-where"));
  await check("guide tab: in the cave, the way shows once back", async () => await a.waitFor(`/In a dungeon/
    .test($("guide-where").textContent)`, 25000), async () => await text(a, "#guide-where"));
  // On another map: the nearest discovered grace there.
  const dlc = await post("/api/routes", { name: "Shadow", waypoints: [{ name: "Shadow gate", x: 4500, y: 5900, map: "dlc" }] });
  await post("/api/active", { route: dlc.id });
  await check("bar: fast travel to another map's grace", async () => await a.waitFor(`/Fast travel to Preview grace shadow/.test($("hud-ft").textContent)
    && !$("hud-ft").hidden`, 8000), async () => await text(a, "#hud-ft"));
  await check("guide tab: the game shows the way once there", async () => /on the Realm of Shadow map/.test(await text(a, "#guide-where")),
    async () => await text(a, "#guide-where"));
  await shot(a, "page-guide-tab.png");
  await a.close();
}

// --- guidenone: a game without the grace light, and a config of 0.3.0 ------------

async function guideNone() {
  const a = await openPage(`${base}/?zoom=0`);
  const g = () => a.eval(`fetch("/api/guide", { cache: "no-store" }).then((r) => r.json())`);
  const config = () => readFileSync(join(dataDir, "config.toml"), "utf8");
  await a.clickSel("#tab-guide");
  await a.waitFor(`codexGuide.view !== null`);
  await a.idle();
  let v = await g();
  await check("old config: mist_trail = true is read as the style both", async () => { v = await g(); return v.settings.style === "both" && v.settings.trail === false; },
    () => JSON.stringify(v.settings));
  check("no grace light: the server says why", v.grace.available === false && /not found in this game version/.test(v.grace.reason),
    JSON.stringify(v.grace));
  await check("no grace light: the drawn guide is shown as chosen, the other two cannot be picked",
    async () => await a.eval(`$("guide-style-drawn").checked && !$("guide-style-drawn").disabled && $("guide-style-grace").disabled
      && $("guide-style-both").disabled && !$("guide-style-grace").checked && !$("guide-style-both").checked`));
  const note = await text(a, "#guide-style-note");
  await check("no grace light: the tab says why and that the drawn guide is shown", async () => (await visible(a, "#guide-style-note"))
    && /^The grace light is not available: .*not found in this game version.*\. The drawn guide is shown\.$/.test(note), note);
  await check("no grace light: the drawn guide's switches count", async () => await a.eval(`!$("guide-arrow").disabled && !$("guide-trail").disabled && !$("guide-color").disabled && !$("guide-ahead").disabled`));
  await check("old config: no brightness reads as brighter by day; greyed without the grace light", async () => v.settings.brightness === "day"
    && await a.eval(`$("guide-bright-day").checked && $("guide-bright-day").disabled && $("guide-bright-clear").disabled
      && $("guide-bright-subtle").disabled`), JSON.stringify(v.settings));
  await shot(a, "page-guide-none.png");
  // A change elsewhere on the tab keeps the chosen style for a game that has it.
  await a.clickSel("#guide-arrow");
  await a.idle();
  v = await g();
  await check("no grace light: another change keeps the chosen style and rewrites the old setting",
    async () => { v = await g(); return v.settings.arrow === false && v.settings.style === "both" && config().includes('style = "both"')
    && !config().includes("mist_trail") && config().includes("trail = false"); }, () => config().replace(/\n/g, " | "));
  await check("no grace light: still the drawn guide shown", async () => await a.eval(`$("guide-style-drawn").checked
    && !$("guide-style-note").hidden`));
  await a.close();
}

// --- co-op partners ------------------------------------------------------------------

// `dataDir` is the file with the pretended partners (as /api/coop has them).
async function coopPhase() {
  const file = dataDir;
  const partner = (key, name, place, more = {}) => ({ key, name, version: "0.5.9", newer: false, place, quiet: false, ...more });
  const at = (x, y, m = "overworld", live = true) => ({ map: m, x, y, live });
  const errors = [];
  const listen = (page) => page.ws.addEventListener("message", (e) => {
    const msg = JSON.parse(e.data);
    if (msg.method === "Runtime.exceptionThrown") errors.push(msg.params.exceptionDetails.exception?.description || msg.params.exceptionDetails.text);
  });
  const says = (list) => { writeFileSync(`${file}.new`, JSON.stringify(list)); renameSync(`${file}.new`, file); };
  const a = await openPage(`${base}/?zoom=0`);
  await a.eval(`followBox.checked = false; map.setView(ll(${CX}, ${CY}), 0, { animate: false }); 0`);
  listen(a);
  const names = () => a.eval(`[...document.querySelectorAll(".partner-name")].map((e) => e.textContent).sort().join(",")`);
  const dots = () => a.eval(`[...codexCoop.dots.values()].filter((d) => map.hasLayer(d)).length`);
  await check("coop: off until it is switched on, and called experimental", async () => await a.waitFor(`$("coop-state").textContent.startsWith("Off")`, 3000)
    && await a.eval(`!$("coop-share").checked && !$("coop-share").disabled && [...document.querySelectorAll("h2")].some((h) => h.textContent === "Co-op partners (experimental)")`));
  await a.eval(`$("coop-share").click(); 0`);
  await check("coop: nobody there: said so in the settings, nothing on the map", async () =>
    await a.waitFor(`$("coop-state").textContent.includes("Nobody")`, 3000) && await dots() === 0);
  const nasty = "<img src=x onerror=alert(1)>";
  says([partner(1, "Ada", at(CX + 60, CY - 40)), partner(2, nasty, at(CX - 80, CY + 30)), partner(3, "Far", at(4000, 5000, "underground"))]);
  await check("coop: two partners on this map, by name", async () => await a.waitFor(`document.querySelectorAll(".partner-name").length === 2`, 4000)
    && await dots() === 2 && await names() === ["Ada", nasty].sort().join(","), names);
  await check("coop: a name is text, never a part of the page", async () => await a.eval(`!document.querySelector(".partner-name img, #coop-list img")`));
  await check("coop: each in a colour of their own, not the player's", async () => await a.eval(`(() => {
    const c = [...codexCoop.dots.values()].map((d) => d.options.fillColor); return new Set([...c, marker.options.fillColor]).size === c.length + 1; })()`));
  await check("coop: the third is listed with their map", async () => await a.eval(`$("coop-list").children.length === 3
    && $("coop-list").textContent.includes("Underground")`));
  says([partner(1, "Ada", at(CX + 90, CY - 40)), partner(3, "Far", at(4000, 5000, "underground"))]);
  await check("coop: one moves, one leaves", async () => await a.waitFor(`document.querySelectorAll(".partner-name").length === 1
    && Math.abs(codexCoop.dots.get(1).getLatLng().lng - ${CX + 90}) < 0.1`, 4000));
  await inLayers(a, "#layers-partners");
  await check("coop: the layer hides them", async () => (await names()) === "");
  await inLayers(a, "#layers-partners");
  await check("coop: and shows them again", async () => (await names()) === "Ada");
  // What is larger: the route with its way, and the trail.
  const wp = (id, x, y) => ({ id, name: `Stop ${id}`, x, y, map: "overworld" });
  writeFileSync(file.replace(/json$/, "more"), JSON.stringify({
    route: { next: 2, file: { format: "wayfarers-codex-route", version: 1, name: "Ada's round", radius_m: 15,
      waypoints: [wp(1, CX + 20, CY), wp(2, CX + 60, CY + 50), wp(3, CX - 40, CY + 60)], progress: [{ waypoint: 1, state: "reached", unix_ms: 1 }] } },
    way: { map: "overworld", points: [[CX + 90, CY - 40], [CX + 60, CY + 50]] },
    trail: { overworld: [[[CX, CY - 90], [CX + 90, CY - 40]], [[CX - 90, CY], [CX - 60, CY]]] },
  }));
  says([partner(1, "Ada", at(CX + 90, CY - 40), { about: { level: 87, health: 60 }, route_rev: 1, trail_rev: 1 }), partner(3, "Far", at(4000, 5000, "underground"))]);
  const drawn = (c) => a.eval(`document.querySelectorAll("path.${c}").length`);
  await check("coop: the partner's route, way and trail are drawn", async () => await a.waitFor(`document.querySelectorAll("path.partner-stop").length === 3`, 5000)
    && await drawn("partner-route") === 1 && await drawn("partner-way") === 1 && await drawn("partner-trail") === 2);
  await check("coop: in the partner's colour, not the own route's", async () => await a.eval(`document.querySelector("path.partner-way").getAttribute("stroke") === codexCoop.colour(1)`));
  await check("coop: level, health and the route's progress in the list", async () => await a.waitFor(`["level 87", "60 % health", "Ada's round, 1 of 3"].every((t) => $("coop-list").textContent.includes(t))`, 3000),
    () => a.eval(`$("coop-list").textContent`));
  await inLayers(a, "#layers-partner-routes");
  await check("coop: the routes' layer hides the route only", async () => await drawn("partner-stop") === 0 && await drawn("partner-trail") === 2);
  await inLayers(a, "#layers-partner-routes");
  await inLayers(a, "#layers-partner-trails");
  await check("coop: the trails' layer hides the trail only", async () => await drawn("partner-stop") === 3 && await drawn("partner-trail") === 0);
  await inLayers(a, "#layers-partner-trails");
  const picture = await a.call("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(outDir, "coop-partner.png"), Buffer.from(picture.result.data, "base64"));
  await a.eval(`document.querySelector("#coop-list .coop-copy").click(); 0`);
  await a.idle();
  await check("coop: Copy to my routes makes it a route of one's own, nothing reached", async () => {
    const r = (await a.data()).routes.find((x) => x.name === "Ada's round");
    return !!r && r.waypoints.length === 3 && !(r.progress || []).length;
  });
  await a.eval(`document.querySelectorAll("#coop-list .coop-show")[1].click(); 0`);
  await check("coop: Show on map opens the partner's map at them", async () => await a.waitFor(`shownMap === "underground"
    && document.querySelector(".partner-name")?.textContent === "Far"`, 4000));
  await a.eval(`showMap("overworld"); 0`);
  says([partner(1, "Ada", at(CX + 90, CY - 40), { quiet: true }), partner(4, "New", null, { newer: true })]);
  await check("coop: a silent one is pale, a newer mod is told", async () => await a.waitFor(`codexCoop.dots.get(1).options.fillOpacity < 0.5
    && $("coop-list").textContent.includes("newer version")`, 4000));
  await a.eval(`$("coop-share").click(); 0`);
  await check("coop: sharing off: saved, nobody seen", async () => await a.waitFor(`$("coop-state").textContent.startsWith("Off")
    && !document.querySelector(".partner-name")`, 4000));
  const b = await openPage(`${base}/`);
  listen(b);
  await check("coop: the switch is off on the next page too", async () => await b.waitFor(`!$("coop-share").checked`, 3000));
  await b.eval(`$("coop-share").click(); 0`);
  await check("coop: on again: they are back on both pages", async () => await a.waitFor(`$("coop-share").checked
    && codexCoop.view.partners.length === 2`, 4000) && await b.waitFor(`codexCoop.view.partners.length === 2`, 4000));
  check("coop: no script error on the pages", errors.length === 0, errors.slice(0, 3).join(" | "));
}

// Two mods, Ada's page `a` and Bo's page `b`, following one route together.
async function togetherPhase() {
  const errors = [];
  const open = async (url) => {
    const page = await openPage(url);
    page.ws.addEventListener("message", (e) => {
      const msg = JSON.parse(e.data);
      if (msg.method === "Runtime.exceptionThrown") errors.push(msg.params.exceptionDetails.exception?.description || msg.params.exceptionDetails.text);
    });
    await page.eval(`showTab("route"); 0`);
    return page;
  };
  const a = await open(`${base}/`);
  const b = await open(`${dataDir}/`);
  const wp = (name, x, y) => ({ name, x: CX + x, y: CY + y, map: "overworld" });
  const own = await a.eval(`api("POST", "/api/routes", ${JSON.stringify({ name: "Ada's own", waypoints: [wp("One", 200, 0), wp("Two", 240, 40), wp("Three", 280, 0)] })})
    .then((r) => api("POST", "/api/active", { route: r.id }).then(() => r.id))`);
  const names = (page) => page.eval(`(plan.data.routes.find((r) => r.id === codexCoop.view.partners[0]?.together?.route)?.waypoints || []).map((w) => w.name).join(",")`);
  const both = async (want, ms = 5000) => {
    for (const end = Date.now() + ms; Date.now() < end; await sleep(100)) if (await names(a) === want && await names(b) === want) return true;
    return false;
  };
  const say = async () => `${await names(a)} / ${await names(b)}`;
  const box = `document.querySelector("#coop-list .coop-together input")`;
  const says = `document.querySelector("#coop-list .coop-together").textContent`;
  const seen = `codexCoop.view.partners.length === 1 && !!${box}`;
  await a.waitFor(`!$("coop-share").disabled`, 4000);
  await a.eval(`$("coop-share").click(); 0`);
  await sleep(1500);
  await check("together: one alone shares: neither sees the other", async () => await a.eval(`codexCoop.view.share && !codexCoop.view.partners.length`)
    && await b.eval(`!codexCoop.view.share && !codexCoop.view.partners.length`));
  await b.eval(`$("coop-share").click(); 0`);
  await check("together: where the other looks is shown", async () => await a.waitFor(`document.querySelector(".partner-arrow-tip")?.style.transform === "rotate(90deg)"`, 8000));
  await check("together: each sees the other", async () => await a.waitFor(seen, 8000) && await b.waitFor(seen, 8000));
  await a.eval(`${box}.click(); 0`);
  await check("together: one alone waits, the other is asked and gets nothing", async () => await a.waitFor(`${says}.includes("Waiting until Bo")`, 4000)
    && await b.waitFor(`${says}.includes("Ada wants")`, 4000) && !(await b.data()).routes.length);
  await b.eval(`${box}.click(); 0`);
  await check("together: both on: Ada's route is there for both, and followed", async () => await both("One,Two,Three")
    && (await a.data()).active === "together-with-bo" && (await b.data()).active === "together-with-ada", say);
  await check("together: Ada's own route stays", async () => (await a.data()).routes.find((r) => r.id === own)?.waypoints.length === 3);
  await b.eval(`editRoute((c) => { c.waypoints.push(${JSON.stringify(wp("Golden Seed", 300, 60))}); }); 0`);
  await check("together: Bo adds one: it comes by itself, and Ada is told", async () => await both("One,Two,Three,Golden Seed")
    && await a.waitFor(`!$("toast").hidden && $("toast").textContent.includes("Bo added “Golden Seed”") && !!document.querySelector("#toast .coop-undo")`, 3000),
    async () => `${await say()}; ${await a.eval(`$("toast").textContent`)}`);
  await check("together: who made the change is not told of it", async () => !(await b.eval(`$("toast").textContent`)).includes("Golden Seed"));
  await a.clickSel("#toast .coop-undo");
  await check("together: Undo in the note takes it back for both", async () => await both("One,Two,Three"), say);
  await Promise.all([a.eval(`editRoute((c) => { c.waypoints.unshift(${JSON.stringify(wp("From Ada", 180, 0))}); }); 0`),
    b.eval(`editRoute((c) => { c.waypoints.splice(1, 1); }); 0`)]);
  await check("together: two edits at the same moment both stay", async () => await both("From Ada,One,Three"), say);
  await b.eval(`document.querySelector("#waypoints .wp-row .wp-state").click(); 0`);
  await check("together: Bo's tick shows at Ada's waypoint, and is not Ada's", async () => await a.waitFor(`document.querySelector("#waypoints .wp-row .wp-tag-partner")?.textContent === "✓ Bo"
    && document.querySelectorAll(".wp-tag-partner").length === 1`, 5000) && !(await a.data()).routes.find((r) => r.id === "together-with-bo").progress.length);
  await check("together: the shared route is drawn once", async () => await a.waitFor(`codexCoop.more.get(codexCoop.view.partners[0].key)?.route?.together === true`, 6000)
    && await a.eval(`document.querySelectorAll("path.partner-stop").length`) === 0);
  const picture = await a.call("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(outDir, "together.png"), Buffer.from(picture.result.data, "base64"));
  await b.eval(`${box}.click(); 0`);
  await a.waitFor(`${says}.includes("Waiting until Bo")`, 4000);
  await a.eval(`editRoute((c) => { c.waypoints.length = 1; }); 0`);
  await sleep(1000);
  await check("together: off at Bo's: the route stays there as it was", async () => (await b.data()).routes.find((r) => r.id === "together-with-ada")?.waypoints.length === 3);
  await b.eval(`${box}.click(); 0`);
  await check("together: on again: both as one", async () => await both("From Ada"), say);
  check("together: no script error on the pages", errors.length === 0, errors.slice(0, 3).join(" | "));
}

// --- quick routes, Go here, right-click, the explored map (stage 17b) ------------------

// Runs with the made-up items and places and the preview's walk; `dataDir`
// is the preview's data folder. With QUICK_SHOTS set, JPEG screenshots go
// there (quick-*.jpg, with captions.txt).
// Stage 51: the death waypoint in the list, passed waypoints and walked
// routes going from sight, the question when a walked route is extended,
// the guide bar of a walked route, Delete at the top. The data folder has a
// followed route "walk" whose first waypoint is a death's, and a second one
// with a death's, both away from the preview's walk.
async function waypointsPhase() {
  const a = await openPage(`${base}/?zoom=0`);
  await a.eval(`followBox.checked = false; map.setView(ll(${CX}, ${CY}), 0, { animate: false }); 0`);
  await sleep(400);
  await a.eval(`showTab("route"); 0`);
  const esc = async () => {
    await a.call("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    await a.call("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  };
  const rows = () => a.eval(`[...document.querySelectorAll("#waypoints li.wp-row")].map((li) =>
    li.querySelector(".wp-state").textContent + li.querySelector(".wp-name").value).join(",")`);
  const marks = () => a.eval(`document.querySelectorAll(".leaflet-marker-icon.wp").length`);
  const hud = () => a.eval(`$("hud").hidden ? "" : $("hud-text").textContent`);
  const tick = async (name) => {
    const id = await a.eval(`codexPlan.data.routes.find((x) => x.id === codexPlan.data.active)
      .waypoints.find((w) => w.name === ${JSON.stringify(name)}).id`);
    await a.clickSel(`.wp-row[data-id="${id}"] .wp-state`);
    await a.idle();
    await sleep(250);
  };
  const followed = async () => route(await a.data());

  // Delete is at the top, with the settings folded.
  await check("delete: in the route's commands, settings folded", async () => await a.eval(`!$("route-settings").open
    && !$("route-delete").hidden && !!$("route-delete").closest(".route-commands") && !!$("route-delete").querySelector("svg")`)
    && await visible(a, "#route-delete"));

  // The death waypoint in the list and on the map.
  await check("death: first in the list with its sign, the others numbered from 1",
    async () => (await rows()) === "Your runes,1a,2b,3c" && (await a.eval(`!!document.querySelector(".wp-row-death .wp-state svg")`)),
    async () => await rows());
  await check("death: its marker has the sign and stays where it is", (async () => await a.eval(`(() => {
    const e = document.querySelector(".leaflet-marker-icon.wp-death");
    return !!e && !!e.querySelector("svg") && !e.classList.contains("leaflet-marker-draggable"); })()`)));
  await check("death: the guide bar leads back", async () => (await text(a, "#hud-kicker")) === "Back to where you died"
    && (await hud()).startsWith("Your runes") && (await a.eval(`$("hud-close").hidden`)),
    async () => `${await text(a, "#hud-kicker")} | ${await hud()}`);
  await check("death: not counted among the waypoints", async () => (await text(a, "#route-progress")) === "0 of 3 reached"
    && (await text(a, "#wp-count")) === "3", async () => await text(a, "#route-progress"));
  await tick("Your runes");
  await check("death: passed, it goes", async () => (await rows()) === "1a,2b,3c" && (await marks()) === 3, async () => await rows());

  // Passed waypoints.
  await tick("a");
  await check("hide: the last passed one stays", async () => (await rows()) === "1a,2b,3c" && (await marks()) === 3, async () => await rows());
  await tick("b");
  await check("hide: gone once the next is passed", async () => (await rows()) === "2b,3c" && (await marks()) === 2
    && (await text(a, "#route-progress")) === "2 of 3 reached", async () => await rows());

  // Walked to its end.
  await tick("c");
  let d = await a.data();
  await check("walked: the route goes from the map and is not followed", async () => !d.active && !!d.finished && (await marks()) === 0
    && (await a.eval(`$("route-body").hidden && !$("route-walked").hidden`)), JSON.stringify([d.active, d.finished]));
  await check("walked: the bar says so, with a Dismiss button", async () => (await hud()) === "walk: route complete"
    && await visible(a, "#hud-close") && (await a.eval(`$("hud-close").getAttribute("aria-label")`)) === "Dismiss", async () => await hud());
  await check("walked: the tick is no button", async () => await a.eval(`(() => { const t = $("hud-arrow");
    return t.classList.contains("done") && t.tagName === "SPAN" && t.tabIndex < 0 && getComputedStyle(t).cursor === "default"; })()`));
  await check("walked: the bar goes by itself", async () => await a.waitFor(`$("hud").hidden`, 9000));

  // Walk again.
  await a.clickSel("#route-walked-again");
  await a.idle();
  await sleep(250);
  await check("walk again: every waypoint is back and followed", async () => (await rows()) === "1a,2b,3c" && (await marks()) === 3
    && (await hud()).startsWith("a") && (await a.eval(`$("route-walked").hidden`)), async () => `${await rows()} ${await hud()}`);
  for (const n of ["a", "b", "c"]) await tick(n);
  await a.clickSel("#hud-close");
  await check("walked: Dismiss takes the bar away at once", async () => await a.eval(`$("hud").hidden`));

  // A waypoint added to the walked route: asked first.
  const P = { x: CX + 200, y: CY - 100 }, Q = { x: CX + 230, y: CY + 60 };
  await a.clickSel("#quick-route");
  await a.clickMap(P);
  await a.waitFor(`!!document.querySelector(".ask-popup .ask-new")`, 3000);
  d = await a.data();
  await check("ask: a map click asks, in the panel and at the spot, nothing added yet", async () => !d.active && d.routes.every((r) => r.waypoints.length <= 4)
    && d.routes.length === 2 && await visible(a, "#route-ask .ask-continue") && await visible(a, ".ask-popup .ask-new")
    && (await a.eval(`document.activeElement.classList.contains("ask-new")`)));
  await esc();
  await check("ask: Escape adds nothing", async () => await a.waitFor(`$("route-ask").hidden && !document.querySelector(".ask-popup")`, 3000)
    && !(await followed()));
  await a.clickMap(P);
  await a.waitFor(`!!document.querySelector(".ask-popup .ask-continue")`, 3000);
  await a.clickSel(".ask-popup .ask-continue");
  await a.idle();
  await sleep(300);
  let r = await followed();
  await check("ask: Continue appends to the walked route and shows it from there", async () => !!r && r.name === "walk"
    && r.waypoints.length === 4 && r.next === 3 && (await rows()) === "3c,4" && (await marks()) === 2
    && (await a.eval(`$("route-ask").hidden`)), async () => r ? `${await rows()} next ${r.next}` : "none");
  await a.clickMap(Q);
  await a.idle();
  await check("ask: a route not walked is just added to", async () => (await followed()).waypoints.length === 5
    && (await a.eval(`$("route-ask").hidden`)));
  await esc();
  // The two added on the map have no name: ticked by id.
  for (const w of (await followed()).waypoints.slice(-2)) {
    await a.clickSel(`.wp-row[data-id="${w.id}"] .wp-state`);
    await a.idle();
    await sleep(250);
  }
  await check("ask: the route is walked again", async () => !(await followed()) && !!(await a.data()).finished);
  await a.eval(`map.closePopup(); 0`);
  await sleep(300);
  // "Go here" from a right-click (beside the waypoints), then New route.
  const R = { x: Q.x - 80, y: Q.y + 40 };
  const s = await a.settledAt(R);
  await a.call("Input.dispatchMouseEvent", { type: "mousePressed", x: s.x, y: s.y, button: "right", buttons: 2, clickCount: 1 });
  await a.call("Input.dispatchMouseEvent", { type: "mouseReleased", x: s.x, y: s.y, button: "right", buttons: 0, clickCount: 1 });
  await a.waitFor(`!!document.querySelector(".spot-popup .spot-go")`, 3000);
  await a.clickSel(".spot-popup .spot-go");
  await a.waitFor(`!!document.querySelector(".ask-popup .ask-new")`, 3000);
  await a.clickSel("#route-ask .ask-new");
  await a.idle();
  await sleep(300);
  d = await a.data();
  r = route(d);
  const walk = d.routes.find((x) => x.name === "walk");
  check("ask: Go here asks too; New route starts a quick route, the walked one stays hidden", !!r && r.name === "Quick route"
    && r.waypoints.length === 1 && near(r.waypoints[0], R) && walk.hidden.length === walk.waypoints.length && !d.finished,
    JSON.stringify([r && r.name, walk.hidden, walk.waypoints.length]));

  // The settings, both on; the death waypoint off removes the one left.
  await a.eval(`showTab("guide"); 0`);
  await check("settings: both on by default", async () => await a.waitFor(`$("guide-death").checked && $("guide-hide").checked`, 3000));
  await a.clickSel("#guide-death");
  await a.idle();
  await sleep(300);
  d = await a.data();
  await check("settings: off, the death waypoint goes", async () => { d = await a.data(); return d.routes.every((x) => x.waypoints.every((w) => !w.death)); });
  await a.clickSel("#guide-hide");
  await a.idle();
  await sleep(300);
  await a.eval(`showTab("route"); 0`);
  await tick("");
  await sleep(7000);
  r = await followed();
  await check("old way: the walked route stays, followed, with its bar", async () => !!r && r.name === "Quick route" && (await marks()) === 1
    && (await rows()) === "1" && (await hud()) === "Quick route: route complete" && await visible(a, "#hud-close"),
    async () => `${await rows()} | ${await hud()}`);
  await a.clickSel("#hud-close");
  await check("old way: Dismiss hides the bar", async () => await a.eval(`$("hud").hidden`));
  await a.clickSel("#quick-route");
  await a.clickMap(P);
  await check("old way: it still asks", async () => await a.waitFor(`!!document.querySelector(".ask-popup .ask-continue")`, 3000));
  await a.clickSel(".ask-popup .ask-continue");
  await a.idle();
  await sleep(300);
  await check("old way: a new next waypoint brings the bar back", async () => (await hud()) !== "" && (await a.eval(`$("hud-close").hidden`)), async () => await hud());
  await esc();
  await a.eval(`map.closePopup(); 0`);
  await sleep(300);

  // A phone's width: the commands still fit, Delete among them, two presses.
  for (const width of [390, 360]) {
    await a.call("Emulation.setDeviceMetricsOverride", { width, height: 844, deviceScaleFactor: 1, mobile: true });
    await sleep(500);
    await a.eval(`showTab("route"); 0`);
    await sleep(500);
    await check(`delete: fits at ${width} px`, async () => await a.eval(`(() => { const row = document.querySelector(".route-commands");
      const b = $("route-delete"), r = b.getBoundingClientRect();
      return !b.hidden && r.width > 0 && r.left >= 0 && r.right <= ${width} && row.scrollWidth <= row.clientWidth + 1
        && !!b.querySelector("svg").getBoundingClientRect().width; })()`));
  }
  await a.call("Emulation.setDeviceMetricsOverride", { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
  await sleep(500);
  const before = (await a.data()).routes.length;
  await a.clickSel("#route-delete");
  await check("delete: the first press asks again", async () => (await text(a, "#route-delete span")) === "Really delete?"
    && (await a.data()).routes.length === before);
  await a.clickSel("#route-delete");
  await a.idle();
  await check("delete: the second press deletes", async () => (await a.data()).routes.length === before - 1);
  await a.close();
}

async function quickPhase() {
  const shots = process.env.QUICK_SHOTS || "";
  const captions = [];
  const jpeg = async (page, name, caption) => {
    if (!shots) return;
    await sleep(500); // popups fade in
    const r = await page.call("Page.captureScreenshot", { format: "jpeg", quality: 85 });
    writeFileSync(join(shots, name), Buffer.from(r.result.data, "base64"));
    captions.push(`${name}\t${caption}`);
    writeFileSync(join(shots, "captions.txt"), `${captions.join("\n")}\n`);
  };
  const a = await openPage(`${base}/?zoom=0`);
  await a.waitFor(`!!codexPlaces.places.file && codexPlaces.places.symbols.size > 0 && !!items.file && !!items.icons`);
  await a.eval(`followBox.checked = false; map.setView(ll(${CX}, ${CY}), 0, { animate: false }); 0`);
  await sleep(400);
  let d = await a.data();
  await check("quick: no route to start", async () => { d = await a.data(); return d.routes.length === 0 && !d.active; });
  await check("quick: the Route button is on the map", async () => await visible(a, "#quick-route")
    && (await text(a, "#quick-route")).trim() === "Route");

  // The stream sends the explored map whole only once: a page whose
  // explored.js is still on its way must get it all the same.
  const slow = await openLate(`${base}/?zoom=0`, "explored.js", 1000);
  const got = await slow.waitFor(`!!(window.codexExplored && codexExplored.explored.view)`, 5000);
  check("quick: a script that loads late still gets what the stream sent first", got);
  await slow.close();
  await a.activate();

  // 1. A quick route: the button, then clicks on the map, no dialog.
  await a.eval(`window.__dialogs = 0; window.prompt = window.alert = window.confirm = () => { window.__dialogs++; return null; }; 0`);
  await a.clickSel("#quick-route");
  await check("quick: the button starts adding waypoints (Done, hint with Done)", async () => await a.eval(`codexPlan.mode === "wp"
    && $("quick-route").getAttribute("aria-pressed") === "true" && $("quick-route-text").textContent === "Done"
    && !$("modehint").hidden && !$("modehint-done").hidden`));
  const Q = [{ x: CX - 130, y: CY - 110 }, { x: CX + 130, y: CY - 120 }, { x: CX + 140, y: CY + 130 }];
  for (const p of Q) {
    await a.clickMap(p);
    await a.idle();
  }
  d = await a.data();
  let r = route(d);
  await check("quick: each click is a waypoint of a new quick route, no name asked", async () => !!r && r.name === "Quick route"
    && r.waypoints.length === 3 && r.waypoints.every((w, i) => near(w, Q[i]))
    && (await a.eval("window.__dialogs")) === 0 && !(await a.eval(`!!document.querySelector(".leaflet-popup")`)),
    r ? `${r.name}: ${r.waypoints.map(fmtP).join(" | ")}` : "no route");
  await jpeg(a, "quick-route-placing.jpg", "Quick route: Route on the map pressed (Done), three waypoints placed by clicking the map, the hint with Done at the bottom");
  // Drag the second one.
  const s2 = await a.screenOf(Q[1]);
  await a.mouse("mouseMoved", s2.x, s2.y);
  await a.mouse("mousePressed", s2.x, s2.y, 1);
  for (let k = 1; k <= 10; k++) await a.mouse("mouseMoved", s2.x - 3 * k, s2.y + 2 * k, 1);
  await a.mouse("mouseReleased", s2.x - 30, s2.y + 20);
  await a.idle();
  r = route(await a.data());
  const dragged = { x: Q[1].x - 30, y: Q[1].y + 20 };
  check("quick: a waypoint dragged", r.waypoints.length === 3 && near(r.waypoints[1], dragged, 2), fmtP(r.waypoints[1]));
  // Click a waypoint: its popup; Later moves it, Remove takes it away.
  const ids = r.waypoints.map((w) => w.id);
  await a.clickMap(Q[0]);
  await a.waitFor(`!!document.querySelector(".wp-popup .wp-pop-down")`, 3000);
  await check("quick: clicking a waypoint opens its popup, no waypoint added", async () => (await text(a, ".wp-popup .item-title")) === "1. Waypoint 1"
    && route(await a.data()).waypoints.length === 3, async () => await text(a, ".wp-popup .item-title"));
  await a.clickSel(".wp-popup .wp-pop-down");
  await a.idle();
  r = route(await a.data());
  await check("quick: Later moves it one on", async () => { r = route(await a.data()); return r.waypoints.map((w) => w.id).join() === [ids[1], ids[0], ids[2]].join(); },
    () => r.waypoints.map((w) => w.id).join());
  await a.clickMap(Q[0]);
  await a.waitFor(`!!document.querySelector(".wp-popup .wp-pop-del")`, 3000);
  await a.clickSel(".wp-popup .wp-pop-del");
  await a.idle();
  r = route(await a.data());
  await check("quick: Remove takes it away", async () => { r = route(await a.data()); return r.waypoints.map((w) => w.id).join() === [ids[1], ids[2]].join(); },
    () => r.waypoints.map((w) => w.id).join());
  await a.call("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await a.call("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await check("quick: Escape ends it (Route again, no hint)", async () => await a.eval(`codexPlan.mode === null && $("modehint").hidden
    && $("quick-route-text").textContent === "Route" && $("quick-route").getAttribute("aria-pressed") === "false"`));
  // The map's buttons are back once the closed popup has faded out (stage 40).
  await check("quick: the map's buttons are back once the popup is gone", async () => await a.waitFor(`!document.querySelector(".leaflet-popup")
    && getComputedStyle(document.querySelector("#map .leaflet-control-container")).visibility === "visible"`, 3000),
    async () => await a.eval(`[document.querySelectorAll(".leaflet-popup").length, $("layers").className, innerHeight].join()`));
  await a.clickSel("#quick-route");
  await a.clickSel("#modehint-done");
  await check("quick: the hint's Done ends it too", async () => await a.eval(`codexPlan.mode === null && $("modehint").hidden`));
  await a.clickMap({ x: CX - 200, y: CY - 200 });
  await a.idle();
  await check("quick: a click when not adding adds nothing", async () => route(await a.data()).waypoints.length === 2);

  // 2. Keep as…: the quick route gets a name.
  await check("quick: the Route tab offers Keep as… for a quick route", async () => await visible(a, "#route-keep-open"));
  await a.clickSel("#route-keep-open");
  await a.type("#route-keep-name", "Evening loop");
  await a.idle();
  r = route(await a.data());
  await check("quick: Keep as… names it", async () => r.name === "Evening loop" && r.waypoints.length === 2
    && !(await visible(a, "#route-keep-open")), r.name);
  // The bar on a map 860 px wide: its buttons beside the text, whatever the
  // distance says (a row of their own made it half as tall again).
  const tall = await a.eval(`(() => { const r = $("hud-range"), was = r.textContent; const out = ["8 m N", "95 m NE", "120 m NE", "339 m NW", "1.35 km SW"].map((t) => {
    r.textContent = t; return [t, Math.round($("hud").getBoundingClientRect().height), $("hud-walls").getBoundingClientRect().top < $("hud-text").getBoundingClientRect().bottom]; });
    r.textContent = was; return { map: map.getContainer().clientWidth, out }; })()`);
  check("quick: the bar's buttons stay beside its text at every distance", (WIDTH !== 1280 || tall.map === 860) && tall.out.every((t) => t[2]), JSON.stringify(tall));
  // The places and items below lie 20 to 100 m from the walk: a 5 m reach,
  // so the walk never ticks them off and the next one is what the test set.
  check("quick: the route's reach set to 5 m (the walk reaches none of the waypoints below)", await shortReach(a));

  // 3. Everything clickable: a grace over an item (the items' canvas lies
  // under the places), with Go here.
  const G1 = { x: CX - 40, y: CY };
  const gs = await a.screenOf(G1);
  await check("quick: a grace's symbol is on top where an item lies under it", async () => await a.eval(`(() => {
    const e = document.elementFromPoint(${gs.x}, ${gs.y}); return !!e && !!e.closest(".leaflet-places-pane .place-grace"); })()`),
    async () => await a.eval(`(() => { const e = document.elementFromPoint(${gs.x}, ${gs.y}); return e ? e.className || e.tagName : "none"; })()`));
  await a.click(gs.x, gs.y);
  await check("quick: clicking a grace opens its popup with Go here", async () => await a.waitFor(`document.querySelector(".place-popup .item-title")?.textContent === "Test Grace"
    && !!document.querySelector(".place-popup .place-go")`, 3000), async () => await text(a, ".place-popup"));
  await jpeg(a, "quick-grace-popup.jpg", "A Site of Grace clicked on the map (an item lies under it): its popup with Go here and Add to route");
  await a.clickSel(".place-popup .place-go");
  await a.idle();
  r = route(await a.data());
  await check("quick: Go here on a grace makes it the next waypoint, now", async () => { r = route(await a.data()); return r.waypoints.length === 3
    && r.waypoints[r.next]?.name === "Test Grace" && near(r.waypoints[r.next], G1) && r.next === 0; },
    () => `${r.next}: ${r.waypoints.map((w) => w.name || "·").join(" | ")}`);
  await check("quick: the bar shows it as next", async () => (await text(a, "#hud-text")).includes("Test Grace"), async () => await text(a, "#hud-text"));
  // A boss: Add to route (at the end).
  const B2 = { x: CX + 80, y: CY + 40 };
  await a.clickMap(B2);
  await a.waitFor(`document.querySelector(".place-popup .item-title")?.textContent === "Lurking Boss"`, 3000);
  await a.clickSel(".place-popup .place-add");
  await a.idle();
  r = route(await a.data());
  await check("quick: Add to route on a boss adds it last", async () => { r = route(await a.data()); return r.waypoints.length === 4 && r.waypoints[3].name === "Lurking Boss"
    && near(r.waypoints[3], B2) && r.waypoints[r.next].name === "Test Grace"; }, () => r.waypoints.map((w) => w.name || "·").join(" | "));
  // A waypoint on a place is on top of it: its click opens the place's
  // popup, with the waypoint's line and buttons (stage 20).
  await a.clickMap(B2);
  await check("quick: a waypoint on a place opens the place's popup with the waypoint's line", async () => await a.waitFor(`document.querySelector(".place-popup .item-title")?.textContent === "Lurking Boss"
    && document.querySelector(".place-popup .wp-here-line")?.textContent === "Waypoint 4 of your route" && !document.querySelector(".wp-popup")`, 3000),
    async () => await a.eval(`[...document.querySelectorAll(".leaflet-popup")].map((p) => p.className + ": " + p.textContent).join(" || ")`));
  await a.eval("map.closePopup(); 0");
  await sleep(300);
  // Go here on the other boss.
  const B1 = { x: CX - 80, y: CY + 40 };
  await a.clickMap(B1);
  await a.waitFor(`document.querySelector(".place-popup .item-title")?.textContent === "Test Boss"`, 3000);
  await a.clickSel(".place-popup .place-go");
  await a.idle();
  r = route(await a.data());
  await check("quick: Go here on a boss", async () => { r = route(await a.data()); return r.waypoints[r.next]?.name === "Test Boss" && near(r.waypoints[r.next], B1) && r.waypoints.length === 5; },
    () => r.waypoints.map((w) => w.name || "·").join(" | "));
  // An item on the canvas: Go here.
  const I107 = { x: CX - 40, y: CY + 80 };
  await a.clickMap(I107);
  await check("quick: clicking an item opens its popup with Go here", async () => await a.waitFor(`!!document.querySelector(".item-popup .item-go")`, 3000));
  await a.clickSel(".item-popup .item-go");
  await a.idle();
  r = route(await a.data());
  await check("quick: Go here on an item", async () => { r = route(await a.data()); return near(r.waypoints[r.next], I107, 0.11) && r.waypoints.length === 6
    && r.waypoints[r.next].name.includes("Boss Halberd"); }, () => r.waypoints.map((w) => w.name || "·").join(" | "));

  // 4. Right-click anywhere clear of the guide's bar: the spot's popup.
  const SPOT = { x: CX - 160, y: CY + 30 };
  const ss = await a.settledAt(SPOT);
  await a.mouse("mouseMoved", ss.x, ss.y);
  await a.call("Input.dispatchMouseEvent", { type: "mousePressed", x: ss.x, y: ss.y, button: "right", buttons: 2, clickCount: 1 });
  await a.call("Input.dispatchMouseEvent", { type: "mouseReleased", x: ss.x, y: ss.y, button: "right", buttons: 0, clickCount: 1 });
  await check("quick: right-click on the map opens the spot's popup", async () => await a.waitFor(`!!document.querySelector(".spot-popup .spot-go")`, 3000));
  await a.clickSel(".spot-popup .spot-go");
  await a.idle();
  r = route(await a.data());
  await check("quick: Go here on a spot", async () => { r = route(await a.data()); return near(r.waypoints[r.next], SPOT, 1.5) && r.waypoints.length === 7; }, () => fmtP(r.waypoints[r.next]));
  // Right-click on a grace (one that is no waypoint): its own popup.
  await a.eval("map.closePopup(); 0");
  await sleep(300);
  const g2s = await a.settledAt({ x: CX + 40, y: CY });
  await a.mouse("mouseMoved", g2s.x, g2s.y);
  await a.call("Input.dispatchMouseEvent", { type: "mousePressed", x: g2s.x, y: g2s.y, button: "right", buttons: 2, clickCount: 1 });
  await a.call("Input.dispatchMouseEvent", { type: "mouseReleased", x: g2s.x, y: g2s.y, button: "right", buttons: 0, clickCount: 1 });
  await check("quick: right-click on a grace opens the grace's popup", async () => await a.waitFor(`document.querySelector(".place-popup .item-title")?.textContent === "Hidden Grace"
    && !document.querySelector(".spot-popup")`, 3000));
  await a.eval("map.closePopup(); 0");
  // Long-press as a phone would send it (Leaflet's contextmenu).
  await a.eval(`map.fire("contextmenu", { latlng: ll(${SPOT.x + 30}, ${SPOT.y}), originalEvent: new MouseEvent("contextmenu") }); 0`);
  await check("quick: a long press (contextmenu) opens the spot's popup", async () => await a.waitFor(`!!document.querySelector(".spot-popup .spot-add")`, 3000));
  await a.eval("map.closePopup(); 0");
  // With no route: Go here makes a quick route.
  await a.eval(`(() => { const e = $("route-select"); e.value = ""; e.dispatchEvent(new Event("change")); })()`);
  await a.idle();
  await a.clickMap({ x: CX + 40, y: CY + 80 });
  await a.waitFor(`!!document.querySelector(".item-popup .item-go")`, 3000);
  await a.clickSel(".item-popup .item-go");
  await a.idle();
  d = await a.data();
  r = route(d);
  check("quick: Go here with no route makes a quick route", !!r && r.name === "Quick route" && r.waypoints.length === 1
    && d.routes.length === 2, r ? r.name : "none");

  // 5. The explored map: the preview's character, cells around the walk.
  const ex = () => a.eval(`({ who: codexExplored.explored.view?.character ?? null,
    n: codexExplored.explored.counts.overworld || 0, rec: codexExplored.explored.view?.recording })`);
  await a.waitFor(`(codexExplored.explored.counts.overworld || 0) > 0`, 5000);
  let e = await ex();
  await check("quick: explored: the character and cells around the walk", async () => { e = await ex(); return e.who === "Preview Wayfarer" && e.n > 0 && e.rec === true; },
    () => JSON.stringify(e));
  // The shade: at the player's place clear, far away dark.
  const shade = (p) => a.eval(`(() => { const c = map.latLngToContainerPoint(ll(${p.x}, ${p.y}));
    const pane = map.getPane("explored"); const r0 = map.getContainer().getBoundingClientRect();
    const x = r0.left + c.x, y = r0.top + c.y;
    for (const cv of pane.querySelectorAll("canvas")) { const r = cv.getBoundingClientRect();
      if (x >= r.left && x < r.right && y >= r.top && y < r.bottom) {
        const k = cv.width / r.width;
        return cv.getContext("2d").getImageData(Math.floor((x - r.left) * k), Math.floor((y - r.top) * k), 1, 1).data[3]; } }
    return null; })()`);
  await a.eval(`map.setView(ll(${CX}, ${CY}), -1, { animate: false }); 0`);
  await sleep(500);
  // (On the walk: in the cave the player's place is another one.)
  await a.waitFor("codexPlan.player.live && !codexPlan.player.inside", 15000);
  const here = await a.eval(`({ x: codexPlan.player.x, y: codexPlan.player.y })`);
  const FARAWAY = { x: CX + 600, y: CY - 300 };
  let clear = await shade(here), dark = await shade(FARAWAY);
  // (The cell the player just stepped into comes with the next message.)
  await check("quick: explored: clear where the player walked, darker where not", async () => {
    [clear, dark] = [await shade(here), await shade(FARAWAY)];
    return clear === 0 && dark > 60;
  }, () => `alpha here ${clear}, far ${dark}`);
  if (shots) {
    // Only the shade, for the picture.
    await inLayers(a, "#layers-none");
    await inLayers(a, "#layers-explored");
    await a.eval(`map.setView(ll(${CX}, ${CY}), 0, { animate: false }); 0`);
    await jpeg(a, "quick-explored.jpg", "The explored map after the preview's walk around the church (other layers hidden): the 64 m cells walked through look as before, the rest of the map is slightly darker");
    await inLayers(a, "#layers-all");
    await a.eval(`map.setView(ll(${CX}, ${CY}), -1, { animate: false }); 0`);
    await sleep(500);
  }
  // The switch in the layers control.
  await check("quick: explored: an Explored switch in the layers control, on", async () => await a.eval(`$("layers-explored").checked && map.hasLayer(codexExplored.layer)`));
  await inLayers(a, "#layers-explored");
  await check("quick: explored: switched off, no shade", async () => await a.eval(`!$("layers-explored").checked && !map.hasLayer(codexExplored.layer)`));
  await inLayers(a, "#layers-explored");
  await sleep(500);
  await check("quick: explored: on again, shade back", async () => await a.eval(`map.hasLayer(codexExplored.layer)`) && (await shade(FARAWAY)) > 60);
  // Kept in the data folder per character.
  const file = () => { try { return readdirSync(join(dataDir, "explored")).filter((f) => f.endsWith(".json")); } catch { return []; } };
  const saved = await (async () => { for (let i = 0; i < 30; i++) { if (file().length) return true; await sleep(500); } return false; })();
  check("quick: explored: saved in the data folder (explored/<slot and hash>.json)", saved && /^slot0-[0-9a-f]{8}\.json$/.test(file()[0]), file().join());
  // Forget (asks twice), then it grows again with the walk.
  await a.clickSel("#tab-position");
  await check("quick: explored: the Position tab names the character", async () => (await text(a, "#explored-state")).startsWith("Preview Wayfarer:"),
    async () => await text(a, "#explored-state"));
  const before = (await ex()).n;
  await a.clickSel("#explored-forget");
  await check("quick: explored: Forget asks again first", async () => (await text(a, "#explored-forget")).startsWith("Really forget"));
  await a.clickSel("#explored-forget");
  await a.idle();
  // The walk is quick (36 m/s): a few cells come back at once.
  const afterForget = await a.waitFor(`(codexExplored.explored.counts.overworld || 0) < ${before}`, 3000);
  check("quick: explored: forgotten (then only the cells around where the player walks on)", before >= 10 && afterForget,
    `${before} → ${(await ex()).n}`);
  const n1 = (await ex()).n;
  const grew = await a.waitFor(`(codexExplored.explored.counts.overworld || 0) > ${n1}`, 25000);
  check("quick: explored: grows live with the walk", grew, `${n1} → ${(await ex()).n}`);
  // Recording off: nothing new.
  await a.clickSel("#explored-record");
  await a.idle();
  await check("quick: explored: recording switched off (config.toml)", async () => await a.eval(`!$("explored-record").checked`)
    && readFileSync(join(dataDir, "config.toml"), "utf8").includes("record = false"));
  const n2 = (await ex()).n;
  await sleep(3000);
  await check("quick: explored: no new cells while off", async () => (await ex()).n === n2, async () => `${n2} → ${(await ex()).n}`);
  await a.clickSel("#explored-record");
  await a.idle();

  // Hover help: a box after about a second, not before, gone on leaving.
  await a.clickSel("#tab-route");
  const tip = () => a.eval(`$("tip") && !$("tip").hidden ? $("tip").textContent : null`);
  const centre = (sel) => a.eval(`(() => { const r = document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect();
    return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) }; })()`);
  const hoverOn = async (sel) => { const c = await centre(sel); await a.mouse("mouseMoved", c.x - 2, c.y); await a.mouse("mouseMoved", c.x, c.y); };
  const away = async () => { await a.mouse("mouseMoved", 900, 600); await a.mouse("mouseMoved", 905, 605); };
  await away();
  const layersFolded = await a.eval(`$("layers-body").hidden`);
  if (layersFolded) await a.clickSel("#layers-toggle");
  await away();
  await hoverOn("#layers-none");
  await sleep(350);
  const early = await tip();
  await sleep(1000);
  const late = await tip();
  await jpeg(a, "quick-tip.jpg", "Hover help: the mouse rests on Hide all for a second; the box under it says what it does");
  check("tips: none at once, then what the control does", early === null && late === "Hide everything the map draws: items, places, markers, the route, the explored map and the journey",
    `${early} → ${late}`);
  await check("tips: the box is near the control, not over it, inside the window", async () => await a.eval(`(() => {
    const t = $("tip").getBoundingClientRect(), c = $("layers-none").getBoundingClientRect();
    const over = t.left < c.right && t.right > c.left && t.top < c.bottom && t.bottom > c.top;
    return !over && t.left >= 0 && t.right <= innerWidth && t.top >= 0 && t.bottom <= innerHeight && Math.abs(t.top - c.bottom) < 30; })()`));
  await away();
  await sleep(150);
  await check("tips: gone on leaving", async () => (await tip()) === null);
  if (layersFolded) await a.clickSel("#layers-toggle");
  await a.eval("document.activeElement.blur(); 0"); // Escape in the explorer would close it
  await hoverOn("#quick-route");
  await sleep(1300);
  await check("tips: the Route button says what it does", async () => (await tip())?.startsWith("Add waypoints: each click on the map is one"), async () => await tip());
  await a.call("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await a.call("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await check("tips: gone on Escape", async () => (await tip()) === null);
  await away();
  await hoverOn("#route-new");
  await sleep(1300);
  await check("tips: a panel button", async () => (await tip()) === "Start a new route with a name, then click the map for its waypoints", async () => await tip());
  await away();
  await hoverOn("#tab-route");
  await sleep(1300);
  const shownTab = await tip();
  const nc = await centre("#tab-route");
  await a.mouse("mousePressed", nc.x, nc.y, 1);
  await check("tips: an explorer tab, gone on a click", async () => shownTab === "Plan routes and follow one" && (await tip()) === null, shownTab);
  await a.mouse("mouseReleased", nc.x, nc.y);
  await a.eval("document.activeElement.blur(); 0");
  // A place's name, from its title, without the browser's own title box.
  await a.eval(`map.setView(ll(${CX}, ${CY}), 0, { animate: false }); 0`);
  await sleep(400);
  const g2c = await a.screenOf({ x: CX + 40, y: CY });
  await away();
  await a.mouse("mouseMoved", g2c.x, g2c.y);
  await sleep(1300);
  await check("tips: a grace on the map shows its name, its title set aside while shown", async () => (await tip()) === "Hidden Grace"
    && await a.eval(`(() => { const e = document.elementFromPoint(${g2c.x}, ${g2c.y}).closest(".place"); return !!e && !e.getAttribute("title"); })()`),
    async () => await tip());
  await away();
  await sleep(150);
  await check("tips: the title is back after", async () => await a.eval(`[...document.querySelectorAll(".place-grace")].every((e) => !!e.getAttribute("title"))`)
    && (await tip()) === null);
  // Keyboard focus shows it after the same wait.
  await a.eval(`$("route-new").focus(); 0`);
  await a.call("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
  await a.call("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
  await sleep(1300);
  await check("tips: on keyboard focus too", async () => (await tip()) === "Load a route file" && (await a.eval("document.activeElement.id")) === "route-import",
    async () => `${await a.eval("document.activeElement.id")}: ${await tip()}`);
  await a.eval("document.activeElement.blur(); 0");

  // The panel's collapse button (stage 40; the edge handle before): hides
  // the drawer, the map gets the room, the tool rail stays and its tabs
  // bring the drawer back; it stays so after a reload.
  const width = await a.eval(`$("map").clientWidth`);
  await a.clickSel("#panel-toggle");
  await check("collapse: hides the panel, the map gets its room", async () => await a.waitFor(`document.body.classList.contains("panel-closed")
    && $("map").clientWidth > ${width} + 200 && $("panel-toggle").getAttribute("aria-expanded") === "false"
    && document.querySelector("#panel .drawer").inert`));
  await jpeg(a, "quick-handle.jpg", "The panel collapsed: the tool rail stays at the left edge, its tabs open the panel again");
  await check("collapse: the tool rail stays beside the map, focus on the open tab", async () => await a.eval(`(() => {
    const t = document.querySelector("#panel .tabs").getBoundingClientRect(), m = $("map").getBoundingClientRect();
    return t.width > 0 && Math.abs(t.right - m.left) < 2 && document.activeElement && document.activeElement.getAttribute("role") === "tab"; })()`));
  await a.close();
  const a2 = await openPage(`${base}/`);
  await check("collapse: the panel stays hidden after a reload", async () => await a2.eval(`document.body.classList.contains("panel-closed") && document.querySelector("#panel .drawer").inert`));
  await a2.clickSel('#panel .tabs [aria-selected="true"]');
  await check("collapse: a tab shows the panel again (remembered)", async () => await a2.waitFor(`!document.body.classList.contains("panel-closed")
    && !document.querySelector("#panel .drawer").inert && localStorage.getItem("wayfarers-codex.panel") === "open"
    && $("panel-toggle").getAttribute("aria-expanded") === "true"`));
  // By keyboard: Enter on the collapse button, then on the tab it leaves the focus on.
  await a2.eval(`$("panel-toggle").focus(); 0`);
  await a2.call("Input.dispatchKeyEvent", { type: "keyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" });
  await a2.call("Input.dispatchKeyEvent", { type: "keyUp", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 });
  const keyClosed = await a2.waitFor(`document.body.classList.contains("panel-closed")`);
  await a2.call("Input.dispatchKeyEvent", { type: "keyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, text: "\r" });
  await a2.call("Input.dispatchKeyEvent", { type: "keyUp", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 });
  await check("collapse: works from the keyboard", async () => keyClosed && await a2.waitFor(`!document.body.classList.contains("panel-closed")`));
  await a2.eval(`map.setView(ll(${CX}, ${CY}), -0.5, { animate: false }); 0`);
  await phone(a2, jpeg);
}

// The phone part of the quick phase: the Route button and the hint.
async function phone(a, jpeg) {
  // Phone: the Route button and the hint.
  await a.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  await sleep(300);
  if (await a.eval(`!document.body.classList.contains("panel-closed")`)) await a.clickSel("#panel-toggle");
  await a.eval(`map.invalidateSize(); map.setView(ll(${CX}, ${CY}), -0.5, { animate: false }); 0`);
  await a.clickSel("#quick-route");
  await sleep(400);
  await check("phone: the Route button and the hint's Done fit, nothing over them", async () => await a.eval(`(() => {
    const on = (e) => { const r = e.getBoundingClientRect(); return document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)?.closest("#" + e.id) === e; };
    const b = $("quick-route").getBoundingClientRect(), h = $("modehint").getBoundingClientRect();
    return b.height >= 40 && b.right <= 390 && h.right <= 390 && h.left >= 0 && on($("quick-route")) && on($("modehint-done")); })()`));
  await jpeg(a, "quick-phone.jpg", "Phone, 390 px: Done (the Route button while adding), the route's waypoints and the explored shade; the hint with Done at the bottom");
  await a.clickSel("#modehint-done");
  // The panel open again: the browser remembers it for the next phases
  // (phones and wide windows each their own).
  await a.clickSel("#tab-route");
  await a.waitFor(`localStorage.getItem("wayfarers-codex.panel.compact") === "open" && localStorage.getItem("wayfarers-codex.panel") === "open"`);
  await a.close();
}

// --- details: the facts in the popups of items, bosses and places (stage 19) ---------

// Runs with page-test.sh's made-up details (a halberd with a skill, a
// talisman in the cave, a stone with a long list, the Test Boss's numbers)
// and places with regions, the cave as a catacomb with boss and grace.
async function detailsPhase() {
  const pickedFile = dataDir;
  const pick = (flags) => writeFileSync(pickedFile, `${flags.join(" ")}\n`);
  pick([9001, 9003, 9012]);
  const a = await openPage(`${base}/?zoom=1`);
  await a.waitFor(`!!items.file && !!items.icons && !!details.file && !!codexPlaces.places.file && codexPlaces.places.known
    && codexPlaces.places.symbols.size > 0`, 15000);
  await a.eval(`followBox.checked = false; map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
  await sleep(400);
  const ip = (sel) => `.item-popup ${sel}`, pp = (sel) => `.place-popup ${sel}`;
  const has = (sel) => a.eval(`!!document.querySelector(${JSON.stringify(sel)})`);
  const all = (sel) => a.eval(`[...document.querySelectorAll(${JSON.stringify(sel)})].map((e) => e.textContent)`);
  const box = async (scope, title) => (await a.eval(`(() => { const b = [...document.querySelectorAll(${JSON.stringify(`${scope} .stat-box`)})]
    .find((b) => b.querySelector(".stat-title")?.textContent === ${JSON.stringify(title)});
    return b ? [...b.children].slice(1).map((c) => c.tagName === "DL" ? [...c.children].map((d) => d.textContent).join(" ") : c.textContent).join(" | ") : null; })()`));
  // The map pans to bring a popup into view: clicks wait for it.
  const settle = () => sleep(450);
  const closePopup = async () => { await a.eval("map.closePopup(); 0"); await sleep(350); };
  const HALBERD = { x: CX - 40, y: CY + 80 }, STONE = { x: CX - 40, y: CY }, BLADE = { x: CX + 40, y: CY }, RUNE = { x: CX, y: CY - 40 };
  const CAVE = { x: CX + 120, y: CY - 100 };

  await check("details: the status names the details, the page loaded them", async () => (await a.eval(`items.status.details`)) === "dtest1"
    && (await a.eval(`Object.keys(details.file.items).length`)) === 6);

  // A weapon: the picture large, the facts in boxes, the game's words.
  await a.eval(`openEntry(items.byFlag.get(107), { x: ${HALBERD.x}, y: ${HALBERD.y}, map: "overworld" }); 0`);
  await a.waitFor(`!!document.querySelector(".item-popup .facts-weapon")`, 3000);
  await settle();
  await check("details: a weapon: the icon large at the top, its type beside the category",
    async () => (await a.eval(`(() => { const i = document.querySelector(".item-popup .detail-pic .popup-icon"); return i && i.dataset.icon + " " + i.offsetWidth; })()`)) === "702 96"
    && (await text(a, ip(".item-cat"))) === "Weapons" && (await text(a, ip(".item-type"))) === "Test Halberd"
    && (await a.eval(`document.querySelector(".item-popup .detail-pic").getBoundingClientRect().bottom <= document.querySelector(".item-popup .item-title").getBoundingClientRect().top`)),
    async () => await text(a, ip(".detail-head")));
  await check("details: attack, scaling and requirements as the file has them (zero values left out)",
    async () => (await box(".item-popup", "Attack Power")) === "Bodily 129 Lightning 40 Critical 100"
    && (await box(".item-popup", "Attribute Scaling")) === "Str D Dex E"
    && (await box(".item-popup", "Attributes Required")) === "Str 14 Dex 12",
    async () => `${await box(".item-popup", "Attack Power")} / ${await box(".item-popup", "Attribute Scaling")} / ${await box(".item-popup", "Attributes Required")}`);
  await check("details: the game's own words where the file has them, English otherwise",
    async () => (await box(".item-popup", "Test Weight")) === "8.5" && (await box(".item-popup", "Weight")) === null
    && (await box(".item-popup", "Upgrade")) === "Test Stone [1], to +25"
    && (await box(".item-popup", "Passive Effects")) === "Causes made-up buildup",
    async () => `${await box(".item-popup", "Test Weight")} / ${await box(".item-popup", "Upgrade")}`);
  await check("details: a weapon that is no shield shows no guard box", async () => (await box(".item-popup", "Guarded Damage Negation")) === null);
  await check("details: the skill: name, cannot be replaced, FP cost, its text folded",
    async () => (await text(a, ip(".skill-name"))) === "Test Sweep (cannot be replaced)" && (await text(a, ip(".skill-cost"))) === "FP Cost 0 (8 / 12)"
    && (await has(ip(".skill-text.folded"))) && (await text(a, ip(".skill-box .stat-title"))) === "Test Skill",
    async () => `${await text(a, ip(".skill-name"))} / ${await text(a, ip(".skill-cost"))}`);
  const clipped = (sel) => a.eval(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); return e.scrollHeight > e.clientHeight + 2; })()`);
  const wasClipped = await clipped(ip(".skill-text"));
  await a.clickSel(ip(".skill-box .fold-more"));
  await sleep(250);
  await check("details: \"more\" unfolds a long text, \"less\" folds it again", async () => wasClipped && !(await has(ip(".skill-text.folded")))
    && !(await clipped(ip(".skill-text"))) && (await text(a, ip(".skill-box .fold-more"))) === "less"
    && (await text(a, ip(".skill-text"))).includes("A fifth line"),
    async () => `${wasClipped} ${await has(ip(".skill-text.folded"))} ${await clipped(ip(".skill-text"))} ${await text(a, ip(".skill-box .fold-more"))}`);
  await a.clickSel(ip(".skill-box .fold-more"));
  await sleep(200);
  await check("details: the description is the game's, folded, kept as text", async () => (await has(ip(".item-caption.folded")))
    && (await text(a, ip(".item-caption"))).includes("It was never wielded.") && (await has(ip(".skill-text.folded"))));
  await check("details: the popup keeps Go here and Add to route, inside the map", async () => (await has(ip(".route-buttons .go-here"))) && (await has(ip(".item-add")))
    && await a.eval(`(() => { const r = document.querySelector(".item-popup .leaflet-popup-content-wrapper").getBoundingClientRect(), m = $("map").getBoundingClientRect();
      return r.top >= m.top && r.bottom <= m.bottom && r.left >= m.left && r.right <= m.right; })()`));
  await shot(a, "page-details-weapon.png");

  // From the reward to its boss.
  await check("details: a boss's reward links to the boss", async () => (await text(a, ip(".boss-link"))) === "About the boss");
  await a.clickSel(ip(".boss-link"));
  await a.waitFor(`document.querySelector(".place-popup .item-title")?.textContent === "Test Boss"`, 3000);
  await sleep(400);
  await check("details: boss: the picture is its reward's icon, and says so",
    async () => (await a.eval(`document.querySelector(".place-popup .detail-pic .boss-pic")?.dataset.icon`)) === "702"
    && (await text(a, pp(".boss-pic-note"))).includes("its reward") && (await text(a, pp(".place-kind"))) === "Boss · Testgrave",
    async () => `${await text(a, pp(".boss-pic-note"))} / ${await text(a, pp(".place-kind"))}`);
  await check("details: boss: HP, weak, resists and immune in plain words", async () => (await text(a, pp(".boss-hp .stat-value"))) === "4,174"
    && JSON.stringify(await all(pp(".boss-summary li"))) === JSON.stringify(["Weak to cut", "Resists sacred", "Immune to sleep and madness"]),
    async () => `${await text(a, pp(".boss-hp .stat-value"))} ${JSON.stringify(await all(pp(".boss-summary li")))}`);
  await check("details: boss: the numbers are folded under \"more\"", async () => !(await a.eval(`document.querySelector(".place-popup .boss-more").open`))
    && (await text(a, pp(".boss-more summary"))).startsWith("more"));
  await a.clickSel(pp(".boss-more summary"));
  await sleep(250);
  await check("details: boss: the numbers: absorption per damage type, status resistances",
    async () => (await box(".place-popup .boss-more", "Damage Negation")) === "Bodily 0% VS Strike 0% VS Cut -10% VS Pierce 0% Magic 0% Fire 0% Lightning 0% Sacred 40%"
    && (await box(".place-popup .boss-more", "Resistance")) === "Poison 316 Scarlet Rot 316 Blood Loss 316 Frostbite 316 Sleep immune Madness immune"
    && (await text(a, pp(".boss-more dd.weak"))) === "-10%",
    async () => `${await box(".place-popup .boss-more", "Damage Negation")} / ${await box(".place-popup .boss-more", "Resistance")}`);
  await a.clickSel(pp(".boss-more summary"));
  await check("details: boss: the game's text about it, from its reward, folded",
    async () => (await text(a, pp(".boss-about .place-heading"))) === "From the game: Boss Halberd"
    && (await text(a, pp(".boss-about .item-caption"))).includes("who guards a made-up cave") && (await has(pp(".boss-about .item-caption.folded"))));
  await check("details: boss: where, not defeated, rewards with icon, wiki link",
    async () => (await text(a, pp(".place-in"))).startsWith("In Test Cave") && (await text(a, pp(".place-state"))) === "Not defeated yet"
    && (await text(a, pp(".boss-rewards-section .place-heading"))) === "Rewards (0 of 1)"
    && (await a.eval(`document.querySelector(".place-popup .boss-rewards .list-icon")?.dataset.icon`)) === "702"
    && (await a.eval(`document.querySelector(".place-popup .boss-wiki a")?.href`)) === "https://eldenring.wiki.gg/wiki/Test_Boss"
    && (await has(pp(".place-go"))) && (await has(pp(".place-add"))),
    async () => `${await text(a, pp(".place-state"))} / ${await text(a, pp(".boss-rewards-section"))}`);
  await shot(a, "page-details-boss.png");
  await a.clickSel(pp(".boss-rewards button.entry-row"));
  await a.waitFor(`!!document.querySelector(".item-popup .detail-back")`, 3000);
  await settle();
  await check("details: a reward's row opens its full details, with the way back", async () => (await text(a, ip(".detail-back"))) === "‹ Test Boss"
    && (await has(ip(".facts-weapon"))) && !(await has(".place-popup")), async () => await text(a, ip(".detail-head")));
  await a.clickSel(ip(".detail-back"));
  await a.waitFor(`document.querySelector(".place-popup .item-title")?.textContent === "Test Boss"`, 3000);
  await settle();
  await check("details: back returns to the boss", async () => !(await has(".item-popup")));
  await closePopup();

  // The dungeon: the place's popup with what is inside.
  await a.clickMap(RUNE); // the catacombs' symbol lies over an item
  await a.waitFor(`document.querySelector(".place-popup .item-title")?.textContent === "Test Catacombs"`, 3000);
  await settle();
  await a.waitFor(`document.querySelector(".place-popup .place-big-symbol")?.complete`, 3000);
  await settle();
  await check("details: dungeon: the game's symbol large, kind and region, discovered",
    async () => (await a.eval(`(() => { const i = document.querySelector(".place-popup .detail-pic .place-big-symbol"); return i.naturalWidth > 0 && i.getAttribute("src").startsWith("/places/symbol/4.png") && i.offsetHeight >= 60; })()`))
    && (await text(a, pp(".place-kind"))) === "Catacombs · Testgrave" && (await text(a, pp(".place-state"))) === "✓ Discovered");
  await check("details: dungeon: its items (as the Items tab filters them), bosses and graces, with counts",
    async () => (await text(a, pp(".place-items-section .place-heading"))) === "Items (0 of 1 picked up)"
    && JSON.stringify(await all(pp(".place-items .entry-row-name"))) === JSON.stringify(["Cave Talisman"])
    && (await text(a, pp(".place-bosses-section .place-heading"))) === "Bosses (0 of 1 defeated)"
    && JSON.stringify(await all(pp(".place-bosses .entry-row-name"))) === JSON.stringify(["Test Boss"])
    && (await text(a, pp(".place-graces-section .place-heading"))) === "Sites of Grace (1 of 1 lit)"
    && JSON.stringify(await all(pp(".place-graces .entry-row-name"))) === JSON.stringify(["✓ Cave Grace"]),
    async () => await text(a, pp(".leaflet-popup-content")));
  await shot(a, "page-details-dungeon.png");
  // The owner's finding: an item inside a dungeon showed no description.
  await a.clickSel(pp(".place-items button.entry-row"));
  await a.waitFor(`!!document.querySelector(".item-popup .detail-back")`, 3000);
  await settle();
  await check("details: an item in a dungeon's list opens its full details: icon, the game's text, the facts",
    async () => (await a.eval(`(() => { const i = document.querySelector(".item-popup .detail-pic .popup-icon"); return i && i.dataset.icon + " " + i.offsetWidth; })()`)) === "18750 96"
    && (await text(a, ip(".item-title"))) === "Cave Talisman" && (await text(a, ip(".item-info"))) === "Raises made-up vigor"
    && (await text(a, ip(".item-caption"))) === "A talisman made up for the page test." && (await box(".item-popup", "Test Weight")) === "0.8"
    && (await text(a, ip(".item-state"))) === "Not picked up yet" && (await text(a, ip(".detail-back"))) === "‹ Test Catacombs",
    async () => await text(a, ip(".leaflet-popup-content")));
  await check("details: its popup has the wiki link and Go here (to the dungeon's entrance)",
    async () => (await a.eval(`document.querySelector(".item-popup .item-title a")?.href`)) === "https://eldenring.wiki.gg/wiki/Cave_Talisman" && (await has(ip(".go-here"))));
  await a.clickSel(ip(".detail-back"));
  await a.waitFor(`document.querySelector(".place-popup .item-title")?.textContent === "Test Catacombs"`, 3000);
  await settle();
  await a.clickSel(pp(".place-bosses button.entry-row"));
  await a.waitFor(`document.querySelector(".place-popup .item-title")?.textContent === "Test Boss"`, 3000);
  await settle();
  await check("details: the dungeon's boss opens from its row, with the way back", async () => (await text(a, pp(".detail-back"))) === "‹ Test Catacombs"
    && (await text(a, pp(".boss-hp .stat-value"))) === "4,174", async () => await text(a, pp(".leaflet-popup-content")));
  await a.clickSel(pp(".detail-back"));
  await a.waitFor(`document.querySelector(".place-popup .item-title")?.textContent === "Test Catacombs"`, 3000);
  await settle();
  await a.clickSel(pp(".place-graces button.entry-row"));
  await a.waitFor(`document.querySelector(".place-popup .item-title")?.textContent === "Cave Grace"`, 3000);
  await settle();
  await check("details: grace: the symbol, the region, lit", async () => (await text(a, pp(".place-kind"))) === "Site of Grace · Testgrave"
    && (await text(a, pp(".place-state"))) === "✓ Lit" && (await has(pp(".place-big-symbol"))));
  await closePopup();

  // The items' own dungeon marker: the same rows.
  await a.eval(`map.setView(ll(${CAVE.x}, ${CAVE.y - 60}), 1, { animate: false }); 0`);
  await sleep(300);
  await a.eval(`openDungeon(items.dungeonById.get("m31_03")); 0`);
  await a.waitFor(`!!document.querySelector(".item-popup .dungeon-list")`, 3000);
  await settle();
  await check("details: the items' dungeon popup: the place's symbol and kind, rows that open",
    async () => (await has(ip(".detail-pic .place-big-symbol"))) && (await text(a, ip(".detail-sub"))) === "Catacombs · Testgrave"
    && (await text(a, ip(".dungeon-count"))) === "1 items, 0 picked up" && (await has(ip(".dungeon-list button.entry-row"))));
  await a.clickSel(ip(".dungeon-list button.entry-row"));
  await a.waitFor(`!!document.querySelector(".item-popup .detail-back")`, 3000);
  await settle();
  await check("details: a row of the items' dungeon popup opens the item's details", async () => (await text(a, ip(".item-title"))) === "Cave Talisman"
    && (await text(a, ip(".detail-back"))) === "‹ Test Cave" && (await has(ip(".facts-talisman"))) && (await has(ip(".item-caption"))));
  await a.clickSel(ip(".detail-back"));
  await a.waitFor(`!!document.querySelector(".item-popup .dungeon-list")`, 3000);
  await settle();
  await check("details: back returns to the dungeon's list", async () => (await text(a, ip(".item-title"))) === "Test Cave", async () => await text(a, ip(".item-title")));
  await closePopup();
  await a.eval(`map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
  await sleep(300);

  // A legacy dungeon: its bosses and graces by its region.
  await a.eval(`codexPlaces.open(codexPlaces.places.file.places.find((p) => p.id === "p2")); 0`);
  await a.waitFor(`document.querySelector(".place-popup .item-title")?.textContent === "Test Castle"`, 3000);
  await settle();
  await check("details: legacy dungeon: the bosses and graces of its region",
    async () => JSON.stringify(await all(pp(".place-bosses .entry-row-name"))) === JSON.stringify(["Lurking Boss"])
    && JSON.stringify(await all(pp(".place-graces .entry-row-name"))) === JSON.stringify(["Hidden Grace"]) && !(await has(pp(".place-items"))),
    async () => await text(a, pp(".leaflet-popup-content")));
  await closePopup();


  // Stage 24b: a fight of several health bars, the text and the picture
  // from somewhere other than the rewards, the wiki's other titles.
  await a.eval(`codexPlaces.open(codexPlaces.places.file.places.find((p) => p.id === "b9009")); 0`);
  await a.waitFor(`!!document.querySelector(".place-popup .boss-fight")`, 3000);
  await settle();
  await check("details: fight: every phase and member by name, with when it is met",
    async () => (await text(a, pp(".fight-heading"))) === "The fight: 3 phases"
    && JSON.stringify(await all(pp(".fight-name"))) === JSON.stringify(["Lurker, First Form", "Lurking Boss", "Lurking Boss, Unbound", "Lurking Helper"])
    && JSON.stringify(await all(pp(".fight-when"))) === JSON.stringify(["Phase 1", "Phase 2", "Phase 3", "Phase 3 · shares the health bar"]),
    async () => `${await text(a, pp(".fight-heading"))} ${JSON.stringify(await all(pp(".fight-name")))} ${JSON.stringify(await all(pp(".fight-when")))}`);
  const member = (n, sel) => `.place-popup .fight-member:nth-of-type(${n}) ${sel}`;
  await check("details: fight: each member has its own HP, weaknesses and resistances",
    async () => JSON.stringify(await all(pp(".fight-member .boss-hp .stat-value"))) === JSON.stringify(["3,000", "9,000", "500"])
    && JSON.stringify(await all(member(1, ".boss-summary li"))) === JSON.stringify(["Weak to cut", "Resists fire", "Immune to sleep and madness"])
    && JSON.stringify(await all(member(2, ".boss-summary li"))) === JSON.stringify(["Weak to fire", "Resists magic", "Immune to scarlet rot, sleep and madness"])
    && (await all(member(4, ".boss-summary li")))[0] === "No damage type it is weak to or resists",
    async () => `${JSON.stringify(await all(pp(".fight-member .boss-hp .stat-value")))} ${JSON.stringify(await all(member(2, ".boss-summary li")))}`);
  await check("details: fight: a new name on the same character repeats no numbers",
    async () => (await text(a, member(3, ".fight-same"))).includes("9,000 again") && !(await has(member(3, ".facts")))
    && (await a.eval(`document.querySelectorAll(".place-popup .fight-member.same").length`)) === 1);
  await check("details: fight: the numbers of each are folded under its own \"more\"",
    async () => (await a.eval(`document.querySelectorAll(".place-popup .fight-member .boss-more").length`)) === 3
    && !(await a.eval(`[...document.querySelectorAll(".place-popup .boss-more")].some((d) => d.open)`))
    && (await text(a, pp(".fight-note"))).startsWith("3 health bars shown") && (await text(a, pp(".fight-note"))).includes("share it"),
    async () => await text(a, pp(".fight-note")));
  await a.clickSel(member(2, ".boss-more summary"));
  await sleep(250);
  check("details: fight: a member's numbers: its own absorptions and status resistances",
    (await box(".place-popup .fight-member:nth-of-type(2) .boss-more", "Damage Negation")) === "Bodily 10% VS Strike 10% VS Cut 10% VS Pierce 10% Magic 40% Fire -20% Lightning 0% Sacred 0%"
    && (await box(".place-popup .fight-member:nth-of-type(2) .boss-more", "Resistance")) === "Poison 200 Scarlet Rot immune Blood Loss 200 Frostbite 200 Sleep immune Madness immune",
    await box(".place-popup .fight-member:nth-of-type(2) .boss-more", "Damage Negation"));
  await a.clickSel(member(2, ".boss-more summary"));
  await check("details: boss: the picture of the spirit ashes of its kind, named",
    async () => (await a.eval(`document.querySelector(".place-popup .detail-pic .boss-pic")?.dataset.icon`)) === "300"
    && (await text(a, pp(".boss-pic-note"))) === "Picture: spirit ashes of its kind (Lurking Ashes)", async () => await text(a, pp(".boss-pic-note")));
  await check("details: boss: a text from an item no pickup gives, with what it is",
    async () => (await text(a, pp(".boss-about .place-heading"))) === "From the game: Lurking Shackle (named after it)"
    && (await text(a, pp(".boss-about .item-caption"))) === "A shackle made up to bind the Lurking Boss."
    && (await a.eval(`document.querySelector(".place-popup .boss-about").dataset.how`)) === "named",
    async () => await text(a, pp(".boss-about")));
  await check("details: fight: the popup stays inside the map, with its buttons", async () => (await has(pp(".place-go"))) && (await has(pp(".place-add")))
    && (await a.eval(`(() => { const c = document.querySelector(".place-popup .leaflet-popup-content").getBoundingClientRect(), m = $("map").getBoundingClientRect();
      return c.top >= m.top - 1 && c.bottom <= m.bottom + 1 && c.left >= m.left - 1 && c.right <= m.right + 1; })()`)));
  await shot(a, "page-details-fight.png");
  // By the map's edge the map cannot pan the popup's top into view: the
  // popup is shortened to what fits and scrolls.
  await closePopup();
  const bounds = await a.eval(`(() => { const b = map.options.maxBounds; map.setMaxBounds(L.latLngBounds(ll(${CX} - 2000, ${CY} + 2000), ll(${CX} + 2000, ${CY} - 120)));
    return [b.getWest(), b.getSouth(), b.getEast(), b.getNorth()]; })()`);
  await sleep(500);
  await a.eval(`codexPlaces.open(codexPlaces.places.file.places.find((p) => p.id === "b9009")); 0`);
  await a.waitFor(`!!document.querySelector(".place-popup .boss-fight")`, 3000);
  await sleep(2000);
  let edge = await a.eval(`(() => { const c = document.querySelector(".place-popup .leaflet-popup-content-wrapper").getBoundingClientRect(), m = $("map").getBoundingClientRect();
    const box = document.querySelector(".place-popup .leaflet-popup-content");
    return { top: Math.round(c.top - m.top), height: Math.round(c.height), scrolls: box.scrollHeight > box.clientHeight + 4, map: Math.round(m.height) }; })()`);
  await check("details: a tall popup by the map's edge is shortened to the map and scrolls", async () => { edge = await a.eval(`(() => { const c = document.querySelector(".place-popup .leaflet-popup-content-wrapper").getBoundingClientRect(), m = $("map").getBoundingClientRect();
    const box = document.querySelector(".place-popup .leaflet-popup-content");
    return { top: Math.round(c.top - m.top), height: Math.round(c.height), scrolls: box.scrollHeight > box.clientHeight + 4, map: Math.round(m.height) }; })()`); return edge.top >= 0 && edge.scrolls && edge.height < edge.map - 100; },
    () => JSON.stringify(edge));
  await closePopup();
  await a.eval(`map.setMaxBounds(L.latLngBounds([${bounds[1]}, ${bounds[0]}], [${bounds[3]}, ${bounds[2]}])); map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
  await sleep(400);
  await a.eval(`codexPlaces.open(codexPlaces.places.file.places.find((p) => p.id === "b9009")); 0`);
  await a.waitFor(`!!document.querySelector(".place-popup .boss-fight")`, 3000);
  await settle();
  await check("details: a fight of one phase: who is fought together, who shares the bar",
    async () => JSON.stringify(await a.eval(`(() => { const m = (name, more) => ({ name, npc: 1, hp: 10, neg: [0, 0, 0, 0, 0, 0, 0, 0], res: [1, 1, 1, 1, 1, 1], ph: 1, ...more });
      const duo = codexDetails.bossBoxes({ fight: [m("Duo"), m("One", { shares: true }), m(null, { shares: true })] });
      const pair = codexDetails.bossBoxes({ fight: [m("Knight"), m("Warrior")] });
      const t = (root, sel) => [...root.querySelectorAll(sel)].map((e) => e.textContent);
      return [t(duo, ".fight-heading")[0], t(duo, ".fight-when"), t(duo, ".fight-name")[2], t(duo, ".fight-note")[0].split(".")[0],
        t(pair, ".fight-heading")[0], t(pair, ".fight-when")]; })()`))
    === JSON.stringify(["The fight: 3 together", ["", "shares the health bar", "shares the health bar"], "Unnamed in the game",
      "One health bar; those who share it have the health of their own row", "The fight: 2 together", ["", "Fought together"]]));
  await check("details: a boss of one health bar says so under its numbers, as before",
    async () => (await a.eval(`codexDetails.bossBoxes(details.file.bosses[107]).querySelector(".boss-more p").textContent`)).includes("one health bar")
    && !(await a.eval(`!!codexDetails.bossBoxes(details.file.bosses[107]).querySelector(".boss-fight")`)));
  await check("details: wiki: the kind in brackets is cut, a name the wiki has under another title is replaced",
    async () => (await a.eval(`codexPlaces.wikiTitle("Crystalian (Staff)")`)) === "Crystalian"
    && (await a.eval(`codexPlaces.wikiTitle("Fia's Champion")`)) === "Fia's Champions"
    && (await a.eval(`codexPlaces.wikiTitle("Flying Dragon Agheel")`)) === "Flying Dragon Agheel"
    && (await a.eval(`document.querySelector(".place-popup .boss-wiki a")?.href`)) === "https://eldenring.wiki.gg/wiki/Lurking_Boss");
  await closePopup();
  await check("details: search finds a boss by a name of its fight",
    async () => JSON.stringify(await a.eval(`codexPlaces.search("unbound").map((r) => r.name)`)) === JSON.stringify(["Lurking Boss (Lurking Boss, Unbound)"])
    && JSON.stringify(await a.eval(`codexPlaces.search("lurking").map((r) => r.name)`)) === JSON.stringify(["Lurking Boss"]),
    async () => JSON.stringify(await a.eval(`codexPlaces.search("unbound").map((r) => r.name)`)));

  // Goods: used up or kept, costs, crafting; a long list folded.
  await a.eval(`openEntry(items.byFlag.get(101), { x: ${STONE.x}, y: ${STONE.y}, map: "overworld" }); 0`);
  await a.waitFor(`!!document.querySelector(".item-popup .facts-goods")`, 3000);
  await settle();
  await check("details: a material: how many are held, what it is crafted into, six shown",
    async () => (await box(".item-popup", "No. Held")) === "999"
    && (await text(a, ip(".stat-names p"))) === "Test Pot 1, Test Pot 2, Test Pot 3, Test Pot 4, Test Pot 5, Test Pot 6"
    && (await text(a, ip(".stat-names .fold-more"))) === "and 2 more", async () => await text(a, ip(".facts")));
  await a.clickSel(ip(".stat-names .fold-more"));
  await sleep(200);
  await check("details: \"and 2 more\" shows the whole list", async () => (await text(a, ip(".stat-names p"))).endsWith("Test Pot 7, Test Pot 8")
    && (await text(a, ip(".stat-names .fold-more"))) === "less");
  await closePopup();
  await a.eval(`openEntry(items.byFlag.get(102), { x: ${RUNE.x}, y: ${RUNE.y}, map: "overworld" }); 0`);
  await a.waitFor(`!!document.querySelector(".item-popup .facts-goods")`, 3000);
  await settle();
  await check("details: a consumable: consumable, FP cost, held and stored, what it is crafted from",
    async () => (await text(a, ip(".use-kind .stat-value"))) === "Consumable" && (await box(".item-popup", "FP Cost")) === "5"
    && (await box(".item-popup", "No. Held")) === "99 (stored 600)" && (await text(a, ip(".stat-names p"))) === "Test Root, Test Moth ×2",
    async () => await text(a, ip(".facts")));
  await closePopup();
  // Two items in one place: each folded under Details, with its type.
  await a.eval(`openEntry(items.byFlag.get(103), { x: ${BLADE.x}, y: ${BLADE.y}, map: "overworld" }); 0`);
  await a.waitFor(`!!document.querySelector(".item-popup .item-names")`, 3000);
  await settle();
  await check("details: two items in one place: the facts folded under Details, per item",
    async () => (await a.eval(`document.querySelectorAll(".item-popup details.item-more").length`)) === 1
    && (await a.eval(`document.querySelectorAll(".item-popup details.item-more .facts-weapon").length`)) === 1
    && (await text(a, ip("details.item-more .facts-line"))) === "Test Sword" && !(await has(ip(".detail-pic"))),
    async () => await text(a, ip(".leaflet-popup-content")));
  await closePopup();
  // An item the file has nothing for: as before, text only.
  await a.eval(`openEntry(items.byFlag.get(106), { x: ${CX + 80}, y: ${CY + 80}, map: "overworld" }); 0`);
  await a.waitFor(`!!document.querySelector(".item-popup .detail-head")`, 3000);
  await settle();
  await check("details: an item without facts: no boxes, names kept as text", async () => !(await has(ip(".facts"))) && !(await has(ip("b")))
    && (await text(a, ip(".item-title"))).includes("<b>Bold</b>"));
  await closePopup();

  // Spoiler-free: nothing of what is not found yet.
  await a.clickSel("#tab-items");
  await a.clickSel("#items-spoiler");
  await sleep(300);
  await check("details: spoiler-free mode switched on in the Items tab", async () => await a.eval(`$("items-spoiler").checked`));
  await a.eval(`codexPlaces.open(codexPlaces.places.file.places.find((p) => p.id === "b9009")); 0`);
  await a.waitFor(`!!document.querySelector(".place-popup .detail-head")`, 3000);
  await settle();
  await check("details: spoiler-free: a fight not won yet: no phases, names or numbers, and no search by them",
    async () => !(await has(pp(".boss-fight"))) && !(await text(a, pp(".leaflet-popup-content"))).includes("Lurk")
    && !(await text(a, pp(".leaflet-popup-content"))).includes("9,000") && !(await has(pp(".boss-about")))
    && (await a.eval(`codexPlaces.search("unbound").length`)) === 0, async () => await text(a, pp(".leaflet-popup-content")));
  await closePopup();
  await a.eval(`codexPlaces.open(codexPlaces.places.file.places.find((p) => p.id === "b107")); 0`);
  await a.waitFor(`!!document.querySelector(".place-popup .detail-head")`, 3000);
  await settle();
  await check("details: spoiler-free: a boss not defeated: no name, picture, numbers, text or wiki link",
    async () => (await text(a, pp(".item-title"))) === "Boss" && !(await has(pp(".detail-pic"))) && !(await has(pp(".facts")))
    && !(await has(pp(".boss-about"))) && !(await has(pp(".boss-wiki"))) && !(await text(a, pp(".leaflet-popup-content"))).includes("4,174")
    && JSON.stringify(await all(pp(".boss-rewards .entry-row-name"))) === JSON.stringify(["Unknown item"])
    && !(await has(pp(".boss-rewards .list-icon"))), async () => await text(a, pp(".leaflet-popup-content")));
  await a.clickSel(pp(".boss-rewards button.entry-row"));
  await a.waitFor(`!!document.querySelector(".item-popup .detail-back")`, 3000);
  await settle();
  await check("details: spoiler-free: its reward's details stay hidden", async () => (await text(a, ip(".item-title"))) === "Unknown item"
    && !(await has(ip(".facts"))) && !(await has(ip(".detail-pic"))) && !(await has(ip(".item-caption"))) && !(await has(ip(".boss-link")))
    && (await text(a, ip(".detail-back"))) === "‹ Boss", async () => await text(a, ip(".leaflet-popup-content")));
  await closePopup();
  await a.eval(`codexPlaces.open(codexPlaces.places.file.places.find((p) => p.id === "p1")); 0`);
  await a.waitFor(`!!document.querySelector(".place-popup .detail-head")`, 3000);
  await settle();
  await check("details: spoiler-free: a discovered dungeon lists unknown items and bosses without names",
    async () => JSON.stringify(await all(pp(".place-items .entry-row-name"))) === JSON.stringify(["Unknown item"])
    && JSON.stringify(await all(pp(".place-bosses .entry-row-name"))) === JSON.stringify(["Unknown boss"])
    && JSON.stringify(await all(pp(".place-graces .entry-row-name"))) === JSON.stringify(["✓ Cave Grace"]), async () => await text(a, pp(".leaflet-popup-content")));
  await closePopup();
  pick([9001, 9003, 9012, 107]);
  await a.waitFor(`codexItems.items.picked.has(107)`, 5000);
  await sleep(200);
  await a.eval(`codexPlaces.open(codexPlaces.places.file.places.find((p) => p.id === "b107")); 0`);
  await a.waitFor(`!!document.querySelector(".place-popup .facts-boss")`, 3000);
  await settle();
  await check("details: spoiler-free: defeated, the boss shows name, picture, numbers and rewards", async () => (await text(a, pp(".item-title"))) === "Test Boss"
    && (await has(pp(".boss-pic"))) && (await text(a, pp(".place-state"))) === "✓ Defeated"
    && JSON.stringify(await all(pp(".boss-rewards .entry-row-name"))) === JSON.stringify(["✓ Boss Halberd (Test Boss)"]));
  await closePopup();
  await a.clickSel("#items-spoiler");

  // The details taken away (the list is being rebuilt): text only again.
  await a.eval(`dropDetails(); openEntry(items.byFlag.get(107), { x: ${HALBERD.x}, y: ${HALBERD.y}, map: "overworld" }); 0`);
  await a.waitFor(`!!document.querySelector(".item-popup .detail-head")`, 3000);
  await settle();
  await check("details: without the details file the popup has the game's text and no boxes", async () => !(await has(ip(".facts")))
    && (await text(a, ip(".item-info"))) === "A halberd for the test" && (await has(ip(".item-caption"))));
  await closePopup();
  await a.eval(`loadDetails("dtest1")`);
  await a.waitFor(`!!details.file`, 3000);
  await settle();

  // Phone: the same boxes two abreast, the popup inside the map, the
  // corner controls out of its way.
  await a.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  await drawerAway(a);
  await a.eval(`map.invalidateSize(); map.setView(ll(${CX}, ${CY}), 0, { animate: false }); 0`);
  await sleep(300);
  await a.eval(`openEntry(items.byFlag.get(107), { x: ${HALBERD.x}, y: ${HALBERD.y}, map: "overworld" }); 0`);
  await a.waitFor(`!!document.querySelector(".item-popup .facts-weapon")`, 3000);
  await sleep(600);
  await check("phone: the popup is a sheet inside the screen, scrolling inside itself", async () => await a.eval(`(() => {
    const r = document.querySelector(".item-popup .leaflet-popup-content-wrapper").getBoundingClientRect(), m = $("map").getBoundingClientRect();
    const c = document.querySelector(".item-popup .leaflet-popup-content");
    return r.left >= 0 && r.right <= 390 && r.top >= m.top - 1 && r.bottom <= 845 && c.scrollWidth <= c.clientWidth + 1; })()`));
  await check("phone: the boxes stay two abreast, nothing cut", async () => await a.eval(`(() => {
    const b = [...document.querySelectorAll(".item-popup .facts-weapon > .stat-box")].slice(0, 2).map((e) => e.getBoundingClientRect());
    const dd = [...document.querySelectorAll(".item-popup .stat-pairs dd")];
    return b.length === 2 && Math.abs(b[0].top - b[1].top) < 1 && b[1].left > b[0].right && dd.every((d) => d.scrollWidth <= d.clientWidth + 1); })()`));
  await check("phone: the map's top controls stay, above the sheet (stage 20; Follow and Layers since stage 40)", async () => await a.eval(`(() => {
    const r = document.querySelector(".item-popup").getBoundingClientRect();
    return [".map-tools", ".leaflet-top.leaflet-right"].every((s) => { const e = document.querySelector(s), c = e.getBoundingClientRect();
      return getComputedStyle(e).display !== "none" && c.height > 0 && c.bottom <= r.top; }); })()`));
  await shot(a, "phone-details-weapon.png");
  await closePopup();
  await a.call("Emulation.clearDeviceMetricsOverride");
  await sleep(200);
  await panelOpen(a);
  await a.waitFor(`localStorage.getItem("wayfarers-codex.panel") === "open"`);

  // Stage 23c: Go here on what lies in a small dungeon leads to where
  // it is inside (the fixture's talisman and the cave's grace carry it).
  const dg = await a.eval(`(() => { const d = items.dungeonById.get("m31_03").d; return { x: d.x, y: d.y }; })()`);
  const goInside = async (open, popup, button, name) => {
    await a.eval(`${open}; 0`);
    await a.waitFor(`!!document.querySelector(${JSON.stringify(`${popup} .go-here`)})`, 3000);
    // The popup pans into view first: clicked where it ended (a click
    // during the pan missed it on a busy machine).
    await sleep(400);
    const said = await has(`${popup} .go-inside`);
    await a.clickSel(`${popup} ${button}`);
    await a.idle();
    // The new waypoint is the next one once the page has the data.
    let w = {};
    for (let i = 0; i < 20 && w.name !== name; i++) {
      const r = route(await a.data());
      w = (r && r.waypoints[r.next]) || {};
      if (w.name !== name) await sleep(150);
    }
    return { said, w };
  };
  const at = `{ x: ${dg.x}, y: ${dg.y}, map: "overworld" }`;
  const tal = await goInside(`codexItems.showEntry(items.byFlag.get(202), ${at})`, ".item-popup", ".go-here", "Cave Talisman");
  check("inside: Go here on an item in a dungeon leads to where it lies inside, with its height",
    tal.said && near(tal.w, { x: dg.x + 30, y: dg.y - 20 }, 0.11) && tal.w.h === 55.5 && tal.w.name === "Cave Talisman"
    && tal.w.dungeon === "m31_03" && tal.w.grace === undefined, JSON.stringify(tal));
  const herb = await goInside(`codexItems.showEntry(items.byFlag.get(201), ${at})`, ".item-popup", ".go-here", "Cave Herb");
  check("inside: an item with no place inside known still leads to the dungeon's entrance",
    !herb.said && near(herb.w, dg, 0.11) && herb.w.h === undefined && herb.w.dungeon === undefined, JSON.stringify(herb));
  const grace = await goInside(`codexPlaces.open(codexPlaces.places.file.places.find((p) => p.id === "g4"))`, ".place-popup", ".place-go", "Cave Grace");
  check("inside: Go here on a dungeon's grace leads to where it stands inside",
    grace.said && near(grace.w, { x: dg.x + 5, y: dg.y + 3 }, 0.11) && grace.w.h === 70 && grace.w.name === "Cave Grace"
    // Stage 30: reached only in its dungeon, or when the grace is lit.
    && grace.w.dungeon === "m31_03" && grace.w.grace === 9012, JSON.stringify(grace));
  await a.close();
}

// --- polish (stage 20): the bar and the layers box, the phone's drawer handle, a
// waypoint on a place, the details as a sheet on phones ---------------------------------

// Runs with the details phase's data (items, details, places with a
// dungeon). POLISH_SHOTS=<folder> takes JPEG screenshots with captions.txt.
async function polishPhase() {
  const shots = process.env.POLISH_SHOTS || "";
  const captions = [];
  const jpeg = async (page, name, caption) => {
    if (!shots) return;
    await sleep(500); // popups fade in
    const r = await page.call("Page.captureScreenshot", { format: "jpeg", quality: 85 });
    writeFileSync(join(shots, name), Buffer.from(r.result.data, "base64"));
    captions.push(`${name}\t${caption}`);
    writeFileSync(join(shots, "captions.txt"), `${captions.join("\n")}\n`);
  };
  const ready = `!!items.file && !!items.icons && !!details.file && !!codexPlaces.places.file && codexPlaces.places.known
    && codexPlaces.places.symbols.size > 0`;
  let a = await openPage(`${base}/?zoom=0`);
  await a.waitFor(ready, 15000);
  await a.eval(`localStorage.removeItem("wayfarers-codex.layers-box"); localStorage.setItem("wayfarers-codex.panel", "open"); 0`);
  const reload = async () => {
    await a.call("Page.reload", { ignoreCache: true });
    await sleep(300);
    await a.waitFor(`document.readyState !== "loading" && typeof codexPlan === "object" && document.getElementById("status").textContent === "Tracking"`, OPEN_MS);
    await a.waitFor(ready, 15000);
    await a.idle();
    await a.eval(`followBox.checked = false; map.setView(ll(${CX}, ${CY}), 0, { animate: false }); 0`);
    await sleep(400);
  };
  const size = async (w, h) => {
    if (w === 1280) await a.call("Emulation.clearDeviceMetricsOverride");
    else await a.call("Emulation.setDeviceMetricsOverride", { width: w, height: h, deviceScaleFactor: 1, mobile: true });
    await sleep(200);
  };
  const has = (sel) => a.eval(`!!document.querySelector(${JSON.stringify(sel)})`);
  const closePopup = async () => { await a.eval("map.closePopup(); 0"); await sleep(400); };
  // Nothing lies over the element (its centre and corners hit it).
  const clear = (sel) => a.eval(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) return false;
    const r = e.getBoundingClientRect(); if (!r.width) return false;
    return [[0.5, 0.5], [0.15, 0.2], [0.85, 0.2], [0.15, 0.8], [0.85, 0.8]].every(([fx, fy]) => {
      const h = document.elementFromPoint(r.left + r.width * fx, r.top + r.height * fy); return !!h && (h === e || e.contains(h)); }); })()`);
  // The next-waypoint bar (stage 40: at the bottom, centred): inside the
  // map, over none of the map's own things (the buttons at the bottom
  // right, the north arrow and scale at the bottom left, Follow and the
  // layers box at the top), its text all shown.
  const barOk = () => a.eval(`(() => {
    const h = $("hud").getBoundingClientRect(), m = $("mapwrap").getBoundingClientRect();
    const apart = (r) => !r.width || h.right <= r.left || h.bottom <= r.top || h.left >= r.right || h.top >= r.bottom;
    const others = [...document.querySelectorAll(".leaflet-bottom.leaflet-right .leaflet-control, .map-caption > *, .map-tools, #layers")]
      .filter((e) => getComputedStyle(e).display !== "none" && getComputedStyle(e).visibility !== "hidden");
    const over = others.filter((e) => !apart(e.getBoundingClientRect())).map((e) => e.id || e.className.baseVal || e.className);
    const t = $("hud-text");
    return { ok: !$("hud").hidden && getComputedStyle($("hud")).visibility !== "hidden" && !over.length
      && h.left >= m.left && h.right <= m.right && h.top >= m.top && h.bottom <= m.bottom
      && t.scrollWidth <= t.clientWidth + 1 && t.scrollHeight <= t.clientHeight + 1,
      h: [h.left, h.top, h.right, h.bottom].map(Math.round).join(","), over, lines: Math.round(h.height) }; })()`);
  const folded = () => a.eval(`$("layers").classList.contains("folded") && $("layers-body").hidden
    && $("layers-toggle").getAttribute("aria-expanded") === "false"`);

  await reload();
  // 1. The next-waypoint bar with a long text and the layers box.
  const LONG = "Down the lift to the Underground, then on foot along the river past the Siofra";
  await a.eval(`addToRoute({ name: ${JSON.stringify(LONG)}, x: ${CX + 900}, y: ${CY - 700}, map: "overworld" }, { now: true }); 0`);
  await a.idle();
  await a.waitFor(`$("hud-text").textContent.includes("Siofra")`, 5000);
  // The grace below lies 20 to 100 m from the walk: a 5 m reach, so the walk
  // never ticks it off and the next one is what the test set.
  check("polish: the route's reach set to 5 m (the walk reaches none of its waypoints)", await shortReach(a));
  await check("polish: a wide window: the layers box is folded at first (on every screen since stage 40)", async () => await folded() && await clear("#layers-toggle"));
  let b = await barOk();
  await check("polish: 1280: the long bar at the bottom, between the map's corner things, wrapped, all shown", async () => { b = await barOk(); return b.ok; }, () => JSON.stringify(b));
  await jpeg(a, "polish-bar-1280.jpg", "1280 px: a long next-waypoint text wraps in the bar at the bottom, between the north arrow and scale and the map's buttons");
  await a.clickSel("#layers-toggle");
  await sleep(300);
  b = await barOk();
  await check("polish: 1280: the Layers button opens the box; its rows and the bar stay clear", async () => !(await folded()) && (await clear("#layers-items"))
    && (await clear("#layers-all")) && b.ok, JSON.stringify(b));
  await jpeg(a, "polish-bar-layers-1280.jpg", "1280 px: the layers box open at the top right; the bar stays at the bottom");
  await check("polish: Escape folds the layers box", async () => await (async () => {
    await a.call("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    await a.call("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
    return a.waitFor(`$("layers").classList.contains("folded")`, 2000); })());
  // "You are looking at another map": at the top, under Follow and the
  // Layers button, clear of the bar.
  await a.eval(`pickMap("underground"); 0`);
  await a.waitFor(`!$("where").hidden`, 3000);
  await sleep(300);
  await check("polish: the other-map bar is at the top under Follow and Layers, clear of the next-waypoint bar", async () => await a.eval(`(() => {
    const w = $("where").getBoundingClientRect(), h = $("hud").getBoundingClientRect(), l = $("layers").getBoundingClientRect(), f = document.querySelector(".map-tools").getBoundingClientRect();
    return w.width > 0 && w.top >= l.bottom && w.top >= f.bottom && (w.bottom <= h.top || $("hud").hidden); })()`) && await clear("#where-show"));
  await a.eval(`pickMap("overworld"); map.setView(ll(${CX}, ${CY}), 0, { animate: false }); 0`);
  await a.clickSel("#layers-toggle");
  await reload();
  await check("polish: open is remembered after a reload", async () => !(await folded()) && (await a.eval(`localStorage.getItem("wayfarers-codex.layers-box")`)) === "open");
  await a.clickSel("#layers-toggle");
  await reload();
  await check("polish: folded is remembered after a reload", async () => (await folded()) && (await a.eval(`localStorage.getItem("wayfarers-codex.layers-box")`)) === "folded");

  // Phones: folded at first; the bar at the bottom above the tool bar.
  await a.eval(`localStorage.removeItem("wayfarers-codex.layers-box"); localStorage.removeItem("wayfarers-codex.panel.compact"); 0`);
  for (const [w, h] of [[390, 844], [360, 640]]) {
    await size(w, h);
    await reload();
    await check(`polish: ${w} px: the layers box is folded at first`, async () => await folded());
    b = await barOk();
    await check(`polish: ${w} px: the bar at the bottom, clear of Follow, Layers and the map's buttons, the whole text shown`, async () => b.ok
      && await clear("#layers-toggle") && await clear(".map-tools .toggle") && await clear(".leaflet-control-zoom-in"), JSON.stringify(b));
    if (w === 390) await jpeg(a, "polish-bar-390.jpg", "Phone, 390 px: the long bar wrapped at the bottom of the map, the tool bar under the map");
    await a.clickSel("#layers-toggle");
    await sleep(300);
    await check(`polish: ${w} px: opened, the box's rows are clear; the bar steps aside until it folds`, async () => !(await folded())
      && await clear("#layers-items") && await clear("#layers-all")
      && await a.eval(`getComputedStyle($("hud")).visibility === "hidden"`));
    if (w === 390) await jpeg(a, "polish-layers-open-390.jpg", "Phone, 390 px: Layers opened over the map; the bar is back when it folds");
    await a.clickSel("#layers-toggle");
    await sleep(200);
    b = await barOk();
    await check(`polish: ${w} px: folded again, the bar is back`, async () => (await folded()) && b.ok, JSON.stringify(b));
  }

  // 2. Phones: the tool bar at the bottom and its drawer (stage 40; the
  // drawer's grab tab before).
  for (const [w, h] of [[390, 844], [360, 640]]) {
    await size(w, h);
    await a.eval(`localStorage.removeItem("wayfarers-codex.panel.compact"); 0`);
    await reload();
    const open = () => a.eval(`!document.body.classList.contains("panel-closed")`);
    const bar = `(() => { const t = document.querySelector("#panel .tabs").getBoundingClientRect();
      const tabs = [...document.querySelectorAll("#panel .tabs [role=tab]")].filter((e) => !e.hidden).map((e) => e.getBoundingClientRect());
      return Math.abs(t.bottom - ${h}) <= 1 && Math.round(t.width) === ${w} && tabs.length >= 7
        && tabs.every((r) => r.height >= 44 && r.left >= 0 && r.right <= ${w} + 0.5 && r.top >= t.top - 0.5); })()`;
    check(`polish: ${w} px: the drawer is closed at first, the tools a bar at the screen's bottom, the map above it`, !(await open())
      && await a.eval(bar) && await a.eval(`$("map").getBoundingClientRect().bottom <= document.querySelector("#panel .tabs").getBoundingClientRect().top + 1`)
      && await clear("#tab-items"));
    if (w === 390) await jpeg(a, "polish-toolbar-closed-390.jpg", "Phone, 390 px: the map with the tool bar at the bottom, the drawer closed");
    await a.clickSel("#tab-items");
    await check(`polish: ${w} px: a tab opens its drawer over the map, under the header, above the bar`, async () => await a.waitFor(`(() => {
      const d = document.querySelector("#panel .drawer").getBoundingClientRect(), hd = document.querySelector(".app-header").getBoundingClientRect();
      const t = document.querySelector("#panel .tabs").getBoundingClientRect();
      return !document.body.classList.contains("panel-closed") && !$("pane-items").hidden && d.top >= hd.bottom && Math.abs(d.bottom - t.top) <= 1
        && Math.round(d.width) === ${w}; })()`, 3000) && await clear("#panel-toggle") && await a.eval(bar));
    if (w === 390) await jpeg(a, "polish-toolbar-open-390.jpg", "Phone, 390 px: the Items tab's drawer open over the map, its close button at the top right");
    await a.clickSel("#panel-toggle");
    await check(`polish: ${w} px: its close button hides the drawer, the map in full`, async () => await a.waitFor(`document.body.classList.contains("panel-closed")
      && document.querySelector("#panel .drawer").inert`, 3000) && await clear("#tab-route"));
    await reload();
    check(`polish: ${w} px: closed is remembered (apart from a wide window's panel)`, !(await open())
      && (await a.eval(`localStorage.getItem("wayfarers-codex.panel.compact")`)) === "closed");
    await a.clickSel("#tab-route");
    await check(`polish: ${w} px: the tab brings the drawer back`, async () => await a.waitFor(`!document.body.classList.contains("panel-closed")
      && !$("pane-route").hidden && localStorage.getItem("wayfarers-codex.panel.compact") === "open"`, 3000));
  }
  // A long press with a finger on the drawer's close button shows what it
  // does, and does not close the drawer; a tap does.
  await a.call("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 1 });
  const c = await a.eval(`(() => { const r = $("panel-toggle").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
  await a.call("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: c.x, y: c.y }] });
  await sleep(900);
  const pressTip = await a.eval(`$("tip").hidden ? null : $("tip").textContent`);
  await a.call("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await sleep(400);
  await check("polish: a long press on the drawer's close button says what it does and does not close it", async () => pressTip === "Collapse this panel"
    && await a.eval(`!document.body.classList.contains("panel-closed")`), String(pressTip));
  await a.call("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: c.x, y: c.y }] });
  await sleep(60);
  await a.call("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await check("polish: a tap on it closes the drawer", async () => await a.waitFor(`document.body.classList.contains("panel-closed")`, 3000));
  await a.call("Emulation.setTouchEmulationEnabled", { enabled: false });
  await a.clickSel("#tab-route");
  await a.waitFor(`!document.body.classList.contains("panel-closed")`, 3000);

  // 3. A place that is a waypoint: its click opens the place's popup with
  // the waypoint's line and buttons.
  await size(1280);
  await reload();
  const GRACE = { x: CX - 40, y: CY };
  // The walk passes within reach of this grace on every round (10.5 s),
  // and a waypoint on it is ticked off then: the steps with it on the
  // route begin when the walker has just left its reach.
  await a.waitFor(`(() => { const p = codexPlan.player;
    return p && !p.inside && p.live && p.x < ${CX - 15} && p.y > ${CY} && Math.hypot(p.x - ${GRACE.x}, p.y - ${GRACE.y}) > 32; })()`, 45000);
  await a.eval(`codexPlaces.open(codexPlaces.places.file.places.find((p) => p.id === "g1")); 0`);
  await a.waitFor(`!!document.querySelector(".place-popup .place-add")`, 3000);
  await check("polish: a place not on the route has no waypoint line", async () => !(await has(".place-popup .wp-here")));
  await a.clickSel(".place-popup .place-add");
  await a.idle();
  let r = route(await a.data());
  const gi = r.waypoints.findIndex((w) => w.name === "Test Grace");
  check("polish: the grace is added as the last waypoint", gi === r.waypoints.length - 1 && gi >= 1, r.waypoints.map((w) => w.name).join(" | "));
  await closePopup();
  await a.eval(`map.setView(ll(${GRACE.x}, ${GRACE.y}), 1, { animate: false }); 0`);
  await sleep(400);
  // A waypoint on a grace stays on it: it cannot be dragged (stage 40).
  const gw = r.waypoints[gi];
  const gs = await a.screenOf(GRACE);
  await a.mouse("mouseMoved", gs.x, gs.y);
  await a.mouse("mousePressed", gs.x, gs.y, 1);
  for (let k = 1; k <= 10; k++) await a.mouse("mouseMoved", gs.x + 5 * k, gs.y + 3 * k, 1);
  await a.mouse("mouseReleased", gs.x + 50, gs.y + 30);
  await a.idle();
  const gw2 = route(await a.data()).waypoints.find((w) => w.id === gw.id);
  await check("polish: a waypoint on a grace cannot be dragged, its tooltip says why", async () => !!gw.grace && gw2 && gw2.x === gw.x && gw2.y === gw.y
    && await a.eval(`routeLayer.getLayers().some((l) => (l.options.title || "") === "Test Grace (stays on its Site of Grace)" && !l.options.draggable)`),
    JSON.stringify([gw, gw2]));
  await a.eval(`map.setView(ll(${GRACE.x}, ${GRACE.y}), 1, { animate: false }); 0`);
  await sleep(400);
  await a.clickMap(GRACE);
  const opened = await a.waitFor(`!!document.querySelector(".place-popup .wp-here-line")`, 3000);
  await check("polish: clicking the waypoint on the grace opens the grace's popup, with the waypoint's line", async () => opened
    && !(await has(".wp-popup")) && (await text(a, ".place-popup .item-title")) === "Test Grace"
    && (await text(a, ".place-popup .wp-here-line")) === `Waypoint ${gi + 1} of your route`,
    async () => await a.eval(`[...document.querySelectorAll(".leaflet-popup")].map((p) => p.className + ": " + p.textContent).join(" || ")`));
  await check("polish: the place's popup keeps its details, Go here and Add to route, and has the waypoint's buttons",
    async () => (await has(".place-popup .detail-pic")) && (await has(".place-popup .place-go")) && (await has(".place-popup .place-add"))
    && (await has(".place-popup .wp-pop-up")) && (await has(".place-popup .wp-pop-down")) && (await has(".place-popup .wp-pop-del"))
    && await a.eval(`document.querySelector(".place-popup .wp-pop-down").disabled && !document.querySelector(".place-popup .wp-pop-up").disabled`));
  await sleep(600); // the map pans the popup into view
  await check("polish: 1280: the popup pans inside the map, clear of Follow and Layers; the bar steps aside while it is open (stage 40)", async () => await a.eval(`(() => {
    const p = document.querySelector(".place-popup .leaflet-popup-content-wrapper").getBoundingClientRect(), m = $("map").getBoundingClientRect();
    const f = document.querySelector(".map-tools").getBoundingClientRect();
    return !$("hud").hidden && getComputedStyle($("hud")).display === "none" && p.top >= f.bottom && p.top >= m.top && p.bottom <= m.bottom; })()`));
  await jpeg(a, "polish-waypoint-place-1280.jpg", "1280 px: a Site of Grace that is a waypoint: its click opens the grace's popup, with \"Waypoint 2 of your route\" and the waypoint's buttons");
  await a.clickSel(".place-popup .wp-pop-up");
  await a.idle();
  r = route(await a.data());
  await check("polish: Earlier in the place's popup moves the waypoint", async () => { r = route(await a.data()); return r.waypoints[gi - 1]?.name === "Test Grace"; }, () => r.waypoints.map((w) => w.name).join(" | "));
  await a.clickMap(GRACE);
  await a.waitFor(`!!document.querySelector(".place-popup .wp-here-line")`, 3000);
  // First now, so the next one too (the first waypoint not reached).
  await check("polish: the line follows the new place", async () => (await text(a, ".place-popup .wp-here-line")) === `Waypoint ${gi} of your route: the next one`,
    async () => await text(a, ".place-popup .wp-here-line"));
  await a.clickSel(".place-popup .place-go");
  await a.idle();
  r = route(await a.data());
  await check("polish: Go here on it makes that waypoint the next one, no second one added",
    async () => { r = route(await a.data()); return r.waypoints.filter((w) => w.name === "Test Grace").length === 1 && r.waypoints[r.next]?.name === "Test Grace"; },
    () => `${r.next}: ${r.waypoints.map((w) => w.name).join(" | ")}`);
  await a.clickMap(GRACE);
  await a.waitFor(`!!document.querySelector(".place-popup .wp-pop-del")`, 3000);
  await check("polish: the line says it is the next one", async () => (await text(a, ".place-popup .wp-here-line")) === `Waypoint ${gi} of your route: the next one`,
    async () => await text(a, ".place-popup .wp-here-line"));
  await a.clickSel(".place-popup .wp-pop-del");
  await a.idle();
  r = route(await a.data());
  await check("polish: Remove in the place's popup takes the waypoint away", async () => { r = route(await a.data()); return !r.waypoints.some((w) => w.name === "Test Grace"); },
    () => r.waypoints.map((w) => w.name).join(" | "));
  await a.clickMap(GRACE);
  await a.waitFor(`document.querySelector(".place-popup .item-title")?.textContent === "Test Grace"`, 3000);
  await check("polish: then the grace's popup is a plain place's again", async () => !(await has(".place-popup .wp-here")));
  await closePopup();
  // The bar comes back where the place lies: the place glides clear of it.
  await a.eval(`(() => { const h = map.getSize().y; map.setView(ll(${GRACE.x}, ${GRACE.y}), 1, { animate: false }); map.panBy([0, 90 - h / 2], { animate: false }); })(); 0`);
  const underBar = () => a.eval(`(() => { const b = $("hud").getBoundingClientRect(), m = map.getContainer().getBoundingClientRect(), c = map.latLngToContainerPoint(ll(${GRACE.x}, ${GRACE.y}));
    return { shown: b.height > 0, under: m.top + c.y >= b.top && m.left + c.x >= b.left && m.left + c.x <= b.right }; })()`);
  const before = await underBar();
  await a.eval(`L.popup({ autoPan: false }).setLatLng(ll(${GRACE.x}, ${GRACE.y})).setContent("here").openOn(map); 0`);
  await a.waitFor(`getComputedStyle($("hud")).display === "none"`, 3000);
  await closePopup();
  await a.settledAt(GRACE);
  let after = await underBar();
  await check("polish: a place whose popup closes does not stay under the bar", async () => { after = await underBar(); return before.shown && before.under && after.shown && !after.under; }, () => JSON.stringify([before, after]));
  // A dungeon's entrance (items) that is a waypoint: the same.
  await a.eval(`addToRoute({ name: "Test Cave", x: ${CX + 120}, y: ${CY - 100}, map: "overworld" }); 0`);
  await a.idle();
  r = route(await a.data());
  await a.eval(`waypointPopup(${r.waypoints[r.waypoints.length - 1].id}); 0`);
  await check("polish: a waypoint on a dungeon's entrance opens the dungeon's popup with the waypoint's line",
    async () => await a.waitFor(`document.querySelector(".leaflet-popup .wp-here-line")?.textContent === "Waypoint ${r.waypoints.length} of your route"
      && !!document.querySelector(".leaflet-popup .dungeon-list")`, 3000));
  await closePopup();

  // 4. Phones: a details popup is a sheet over the map's lower part,
  // never above Follow and Layers, which stay usable; the drawer closes;
  // a clear close.
  for (const [w, h, drawer] of [[390, 844, true], [390, 844, false], [360, 640, true], [360, 640, false]]) {
    await size(w, h);
    await reload();
    if (drawer) { await panelOpen(a); await sleep(300); } else { await drawerAway(a); await sleep(300); }
    await a.eval(`openEntry(items.byFlag.get(107), { x: ${CX - 40}, y: ${CY + 80}, map: "overworld" }); 0`);
    await a.waitFor(`!!document.querySelector(".item-popup .facts-weapon")`, 3000);
    await sleep(600);
    const where = `${w} px, drawer ${drawer ? "open" : "hidden"}`;
    let s = await a.eval(`(() => {
      const p = document.querySelector(".item-popup"), r = p.getBoundingClientRect();
      const c = p.querySelector(".leaflet-popup-content");
      const tops = [...document.querySelectorAll(".leaflet-top .leaflet-control, .map-tools")].map((e) => e.getBoundingClientRect().bottom);
      return { sheet: !!p.closest(".sheet-host"), left: r.left, right: r.right, top: r.top, bottom: r.bottom,
        under: Math.max(...tops), inside: c.scrollWidth <= c.clientWidth + 1, scrolls: c.scrollHeight > c.clientHeight };
    })()`);
    await check(`polish: ${where}: the details are a sheet from under Follow and Layers to the screen's bottom`, async () => { s = await a.eval(`(() => {
      const p = document.querySelector(".item-popup"), r = p.getBoundingClientRect();
      const c = p.querySelector(".leaflet-popup-content");
      const tops = [...document.querySelectorAll(".leaflet-top .leaflet-control, .map-tools")].map((e) => e.getBoundingClientRect().bottom);
      return { sheet: !!p.closest(".sheet-host"), left: r.left, right: r.right, top: r.top, bottom: r.bottom,
        under: Math.max(...tops), inside: c.scrollWidth <= c.clientWidth + 1, scrolls: c.scrollHeight > c.clientHeight };
    })()`); return s.sheet && s.left === 0
      && Math.round(s.right) === w && Math.abs(s.bottom - h) <= 1 && s.top >= s.under && s.top <= s.under + 12 && s.inside; }, () => JSON.stringify(s));
    // Follow and Layers stay usable above it; the zoom buttons, Locate,
    // Route and the bar (at the bottom since stage 40) lie under it; the
    // drawer closes.
    await check(`polish: ${where}: the drawer closes, Follow and Layers stay usable above the sheet`, async () => (await a.eval(`document.body.classList.contains("panel-closed")`))
      && (await clear(".map-tools .toggle")) && (await clear("#layers-toggle")));
    await check(`polish: ${where}: a clear close button, nothing over it`, async () => await a.eval(`(() => {
      const b = document.querySelector(".item-popup .leaflet-popup-close-button").getBoundingClientRect(); return b.width >= 40 && b.height >= 40; })()`)
      && await clear(".item-popup .leaflet-popup-close-button"));
    if (w === 390 && drawer) await jpeg(a, "polish-sheet-390.jpg", "Phone, 390 px: an item's details as a sheet (the drawer closed when it opened), Follow and Layers above it, with a large close");
    if (w === 360 && !drawer) await jpeg(a, "polish-sheet-360.jpg", "Phone, 360 px, drawer hidden: the same sheet");
    if (w === 390 && drawer) {
      // Zooming (a pinch) keeps the sheet.
      const zoom = await a.eval("map.getZoom()");
      await a.eval("map.zoomIn(); 0");
      await sleep(500);
      await check("polish: the map zooms with the sheet open, the sheet stays", async () => (await a.eval("map.getZoom()")) > zoom && (await has(".item-popup .facts-weapon")));
      // The way back from a dungeon's list stays in the sheet.
      await a.eval(`openDungeon(items.dungeonById.get("m31_03")); 0`);
      await a.waitFor(`!!document.querySelector(".item-popup .dungeon-list button.entry-row")`, 3000);
      await sleep(300);
      await a.clickSel(".item-popup .dungeon-list button.entry-row");
      await check("polish: a row in the sheet opens the item, with the way back, still a sheet", async () => await a.waitFor(`!!document.querySelector(".sheet-host .item-popup .detail-back")`, 3000));
      await a.clickSel(".item-popup .detail-back");
      await check("polish: back to the dungeon's list in the sheet", async () => await a.waitFor(`!!document.querySelector(".sheet-host .item-popup .dungeon-list")`, 3000));
      await a.clickSel(".item-popup .leaflet-popup-close-button");
      await check("polish: the close button closes the sheet; the map's buttons are back", async () => await a.waitFor(`!document.querySelector(".item-popup")`, 3000)
        && (await clear(".leaflet-control-zoom-in")) && (await clear("#locate")) && (await clear("#quick-route")) && (await clear("#layers-toggle")));
      // A place that is a waypoint, on a phone: the same popup as a sheet.
      await a.eval(`addToRoute({ name: "Test Grace", x: ${GRACE.x}, y: ${GRACE.y}, map: "overworld" }); 0`);
      await a.idle();
      r = route(await a.data());
      await a.eval(`waypointPopup(${r.waypoints[r.waypoints.length - 1].id}); 0`);
      await check("polish: phone: the waypoint on a place opens its popup as a sheet with the waypoint's line",
        async () => await a.waitFor(`!!document.querySelector(".sheet-host .place-popup .wp-here-line")`, 3000));
      await jpeg(a, "polish-waypoint-place-390.jpg", "Phone, 390 px: the grace that is a waypoint, its popup as a sheet: the waypoint's line and buttons, Go here, Add to route");
    }
    await closePopup();
  }
  await size(1280);
  await reload();
  await a.eval(`openEntry(items.byFlag.get(107), { x: ${CX - 40}, y: ${CY + 80}, map: "overworld" }); 0`);
  await a.waitFor(`!!document.querySelector(".item-popup .facts-weapon")`, 3000);
  await sleep(500);
  await check("polish: 1280: the details stay a popup on the map", async () => await a.eval(`!!document.querySelector(".leaflet-popup-pane .item-popup")
    && !document.querySelector(".sheet-host .leaflet-popup")`));
  await closePopup();
  await a.eval(`localStorage.removeItem("wayfarers-codex.layers-box"); localStorage.setItem("wayfarers-codex.panel", "open"); 0`);
  await a.close();
}

// --- details: screenshots with the game's own data (stage 19) ------------------------

// Runs with a preview that serves an item list, details, icons and places
// built by a game run (DETAILS_DATA of page-test.sh; nothing of it is in
// the repo). `dataDir` is the folder the JPEG screenshots go to, with
// captions.txt.
async function detailShots() {
  const captions = [];
  const jpeg = async (page, name, caption) => {
    await sleep(700); // popups fade in, the map pans
    const r = await page.call("Page.captureScreenshot", { format: "jpeg", quality: 88 });
    writeFileSync(join(dataDir, name), Buffer.from(r.result.data, "base64"));
    captions.push(`${name}\t${caption}`);
    writeFileSync(join(dataDir, "captions.txt"), `${captions.join("\n")}\n`);
  };
  // Opens the entry of an item (lot category and id) where it lies, or in
  // its dungeon's list; the place of a name and kind.
  const openItem = (a, t, id) => a.eval(`(() => {
    const want = ${typeof t === "string" ? `(i) => ${t}` : `(i) => i.t === ${t} && i.id === ${id}`};
    const e = items.file.entries.find((e) => e.items.length === 1 && want(e.items[0]));
    if (!e) return null;
    followBox.checked = false;
    const pl = e.places.find((p) => p.x != null);
    if (pl) {
      if (pl.map !== shownMap) pickMap(pl.map);
      map.setView(ll(pl.x, pl.y), 0.5, { animate: false });
      openEntry(e, { x: pl.x, y: pl.y, map: pl.map });
    } else {
      const dg = items.dungeonById.get(e.places[0].dungeon);
      if (dg.d.map !== shownMap) pickMap(dg.d.map);
      map.setView(ll(dg.d.x, dg.d.y), 0.5, { animate: false });
      showEntry(e, { x: dg.d.x, y: dg.d.y, map: dg.d.map }, { label: dg.d.name, go: () => openDungeon(dg) });
    }
    return e.items[0].name; })()`);
  const openPlace = (a, kind, name) => a.eval(`(() => {
    const p = codexPlaces.places.file.places.find((p) => p.kind === ${JSON.stringify(kind)} && p.name === ${JSON.stringify(name)});
    if (!p) return null;
    codexPlaces.goTo(p);
    return p.name; })()`);
  // Inside the map, and nothing of the map's controls over its corners.
  // On a phone the popup is a sheet over the map's lower part.
  const fits = (a) => a.eval(`(() => { const p = document.querySelector(".leaflet-popup-content-wrapper"); const r = p.getBoundingClientRect();
    if (p.closest(".leaflet-detailSheet-pane")) return r.top >= 0 && r.bottom <= window.innerHeight + 1 && r.left >= 0 && r.right <= window.innerWidth + 1;
    const m = $("map").getBoundingClientRect();
    const own = (x, y) => !!document.elementFromPoint(x, y)?.closest(".leaflet-popup");
    return r.top >= m.top - 1 && r.bottom <= m.bottom + 1 && r.left >= m.left - 1 && r.right <= m.right + 1
      && own(r.left + 6, r.top + 6) && own(r.right - 6, r.top + 40) && own(r.left + 6, r.bottom - 6) && own(r.right - 6, r.bottom - 6); })()`);
  const a = await openPage(`${base}/?zoom=0`);
  await a.waitFor(`!!items.file && !!items.icons && !!details.file && !!codexPlaces.places.file && codexPlaces.places.symbols.size > 0`, 20000);
  await a.call("Emulation.setDeviceMetricsOverride", { width: 1280, height: 960, deviceScaleFactor: 1, mobile: false });
  await a.eval(`map.invalidateSize(); 0`);
  const item = async (t, id, file, caption) => {
    const name = await openItem(a, t, id);
    await a.waitFor(`!!document.querySelector(".item-popup .detail-head")`, 3000);
    await sleep(500);
    await check(`shots: ${name || `${t}`}: its popup, inside the map`, async () => !!name && await fits(a));
    await jpeg(a, file, caption);
  };
  const place = async (kind, name, file, caption) => {
    const got = await openPlace(a, kind, name);
    await a.waitFor(`!!document.querySelector(".place-popup .detail-head")`, 3000);
    await sleep(1800); // the pan, and a tall popup shortened to the map
    let ok = !!got && await fits(a);
    await check(`shots: ${name}: its popup, inside the map`, async () => { ok = !!got && await fits(a); return ok; }, async () => ok ? "" : await a.eval(`(() => { const p = map._popup, b = map.options.maxBounds;
      const r = document.querySelector(".leaflet-popup-content-wrapper").getBoundingClientRect(), m = $("map").getBoundingClientRect();
      return JSON.stringify({ popup: [Math.round(r.top), Math.round(r.bottom)], map: [Math.round(m.top), Math.round(m.bottom)], maxHeight: p.options.maxHeight,
        room: b && Math.round(map.project(p.getLatLng()).y - map.project(b.getNorthWest()).y), zoom: map.getZoom(), bar: barDepth() }); })()`));
    await jpeg(a, file, caption);
  };
  await item(2, 9000000, "details-weapon.jpg", "A weapon (Uchigatana, in Deathtouched Catacombs): the icon large, attack, scaling, requirements, weight, upgrade path, passive effect and its skill, from the game's params; the way back to the dungeon's list at the top");
  await item(`i.cat === "shields" && !!factsOf(i)`, 0, "details-shield.jpg", "A shield: guarded damage negation and guard boost beside the attack");
  await item(`i.cat === "armour" && !!factsOf(i) && factsOf(i).poise > 5`, 0, "details-armour.jpg", "An armour piece: damage negation, resistances, weight and poise");
  await item(4, 1040, "details-talisman.jpg", "A talisman (Erdtree's Favor): the game's effect line, its weight, the description folded");
  await item(1, 1400, "details-consumable.jpg", "A consumable: consumable or reusable, how many are held and stored, what it is crafted from");
  await item(1, 4710, "details-sorcery.jpg", "A sorcery (Rock Sling): FP and stamina cost, slots, requirements");
  await item(5, 12200, "details-ash-of-war.jpg", "An Ash of War: the affinity it gives, what it fits on, its skill with the FP cost and the game's text");
  await item(1, 232000, "details-spirit-ash.jpg", "A spirit ash (Lone Wolf Ashes): its FP cost");
  await item(`i.cat === "crafting_materials" && !!factsOf(i) && (factsOf(i).crafts || []).length > 6`, 0, "details-material.jpg", "A crafting material: where the game says it is found, what it is crafted into (folded after six)");
  await place("boss", "Margit, the Fell Omen", "details-boss.jpg", "A boss (Margit): the picture is its reward's icon (the game has none of the boss), HP, what it is weak to, resists and is immune to, its rewards, the wiki link");
  await a.eval(`document.querySelector(".place-popup .boss-more").open = true; 0`);
  await sleep(300);
  await jpeg(a, "details-boss-numbers.jpg", "The same boss with \"more: the numbers\" open: absorption per damage type, status resistances");
  await place("boss", "Godrick the Grafted", "details-boss-remembrance.jpg", "A great boss (Godrick): the picture and the text are its remembrance's");
  await place("catacombs", "Stormfoot Catacombs", "details-dungeon.jpg", "A dungeon (Stormfoot Catacombs): the game's symbol large, the region, its items, boss and grace with what is picked up, defeated and lit; every row opens the details");
  await a.eval(`document.querySelector(".place-popup .place-items button.entry-row").click(); 0`);
  await a.waitFor(`!!document.querySelector(".item-popup .detail-back")`, 3000);
  await jpeg(a, "details-dungeon-item.jpg", "An item opened from the dungeon's list: the same full details, with the way back at the top");
  await place("legacy", "Stormveil Castle", "details-legacy.jpg", "A legacy dungeon (Stormveil Castle): its items by category (stage 24a), its bosses and Sites of Grace");
  await place("grace", "Church of Elleh", "details-grace.jpg", "A Site of Grace: the symbol, the region, lit or not");
  // Stage 24b: fights of several health bars, texts and pictures from
  // more of the game, the places tied to the map from the other side.
  const fights = await a.eval(`Object.values(details.file.bosses).some((b) => b.fight && b.fight.length > 1)`);
  if (fights) {
    const by = (test) => a.eval(`(() => { const all = details.file.bosses; const f = Object.keys(all).find((f) => { const b = all[f]; return ${test}; });
      const p = f && codexPlaces.places.file.places.find((p) => p.kind === "boss" && p.flags.includes(Number(f)));
      return p ? p.name : null; })()`);
    await place("boss", "Rennala, Queen of the Full Moon", "fight-two-phases.jpg", "A boss of two phases (Rennala): each phase is its own character in the game, with its own HP, weaknesses and resistances");
    await a.eval(`document.querySelectorAll(".place-popup .fight-member .boss-more")[1].open = true; 0`);
    await sleep(300);
    await jpeg(a, "fight-two-phases-numbers.jpg", "The second phase's numbers open: its own absorptions and status resistances");
    await place("boss", "Godskin Duo", "fight-duo.jpg", "A duo with one health bar (Godskin Duo): the bar, and the two who share it with the health of their own rows");
    await place("boss", "Fia's Champion", "fight-champions.jpg", "A fight in rounds (Fia's Champions): one, one, then three together; no text of the game tells of them; the wiki link leads to the wiki's own title");
    await place("boss", "Malenia, Blade of Miquella", "fight-same-character.jpg", "A new name on the same character (Malenia): the second phase repeats no numbers");
    await place("boss", "Valiant Gargoyle", "fight-together.jpg", "Two with a health bar each (the Valiant Gargoyles)");
    await place("boss", "Elden Beast", "fight-elden-beast.jpg", "Radagon and the Elden Beast, placed on the map through the game's row from the Ashen Capital (stage 14b had no position for the fight)");
    const ashes = await by(`b.pic_of === "ashes" && b.how === "ashes"`);
    if (ashes) await place("boss", ashes, "boss-text-ashes.jpg", `A boss of a kind the game has spirit ashes of (${ashes}): their picture and their text`);
    const mention = await by(`b.how === "mention" && !!b.text`);
    if (mention) await place("boss", mention, "boss-text-mention.jpg", `A boss a text of the game tells of (${mention}): an item no pickup gives, its text kept in the details`);
    const none = await by(`!b.how && !(b.fight && b.fight.length)`);
    if (none) await place("boss", none, "boss-no-text.jpg", `A boss no text of the game tells of (${none}): numbers, rewards and the wiki link`);
    await place("boss", "Ancestor Spirit", "place-ancestor-spirit.jpg", "The Ancestor Spirit on the underground map, through Siofra River's row to its ground; its region is Siofra River's");
    await place("boss", "Grafted Scion", "place-grafted-scion.jpg", "The Grafted Scion of the Chapel of Anticipation, through Stormveil Castle's row to the chapel");
    await place("grace", "Fractured Marika", "place-fractured-marika.jpg", "The Site of Grace Fractured Marika (Stone Platform), one of the three graces stage 14b could not place; the other two are rows without a name");
    await place("boss", "Godrick the Grafted", "boss-defeated.jpg", "A boss defeated (its reward flags set, as in the game run's check): defeated, both rewards picked up");
  }
  // Phone.
  await a.eval("map.closePopup(); 0");
  await a.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true });
  await drawerAway(a);
  await a.eval(`map.invalidateSize(); 0`);
  await sleep(300);
  await item(2, 9000000, "details-phone-weapon.jpg", "Phone, 390 px: the weapon's popup, the same boxes two abreast");
  await place("boss", "Godrick the Grafted", "details-phone-boss.jpg", "Phone, 390 px: a boss's popup");
  if (fights) await place("boss", "Rennala, Queen of the Full Moon", "fight-phone.jpg", "Phone, 390 px: a fight of two phases, the same boxes two abreast");
  await a.close();
}

// --- merchants and the areas' item lists (stage 24a) ---------------------------------

// Runs with page-test.sh's made-up merchants (Test Merchant; Test Husks
// in two places with a bell bearing's stock), a castle's block with four
// items and a cellar block beside its mark.
async function merchantsPhase() {
  const pickedFile = dataDir;
  const pick = async (flags) => {
    writeFileSync(pickedFile, `${flags.join(" ")}\n`);
    await a.waitFor(`[${flags.join(",")}].every((f) => items.picked.has(f)) && items.picked.size === ${flags.length}`, 8000);
    await sleep(200);
  };
  writeFileSync(pickedFile, "9001 402\n");
  const a = await openPage(`${base}/?zoom=1&items=1`);
  await a.waitFor(`!!items.file && items.known && !!items.icons && !!details.file && !!codexPlaces.places.file && codexPlaces.places.symbols.size > 0`, 15000);
  await a.eval(`localStorage.removeItem("wayfarers-codex-items"); items.settings.merchants = true; items.settings.spoiler = false;
    followBox.checked = false; map.setView(ll(${CX}, ${CY}), 1, { animate: false }); 0`);
  await sleep(400);
  const ip = (sel) => `.item-popup ${sel}`;
  const has = (sel) => a.eval(`!!document.querySelector(${JSON.stringify(sel)})`);
  const all = (sel) => a.eval(`[...document.querySelectorAll(${JSON.stringify(sel)})].map((e) => e.textContent)`);
  const settle = () => sleep(450);
  const closePopup = async () => { await a.eval("map.closePopup(); 0"); await sleep(350); };
  const marks = () => a.eval(`codexItems.itemLayer.getLayers().filter((l) => l.merchant).map((l) => l.merchant + ":" + l.options.title).sort()`);
  const openMerchant = async (id, n = 0) => {
    await a.eval(`(() => { const r = codexMerchants.M.byMap.overworld.filter((r) => r.m.id === ${JSON.stringify(id)})[${n}]; codexMerchants.open(r.m, r); })(); 0`);
    await a.waitFor(`document.querySelector(".item-popup .merchant-body")?.dataset.merchant === ${JSON.stringify(id)}`, 3000);
    await settle();
  };

  await check("merchants: the list is format 11 with merchants, shops and areas",
    async () => (await a.eval(`[items.file.format, items.file.merchants.length, items.file.shops.length, items.file.areas.length].join(" ")`)) === "11 2 2 3");
  await check("merchants: a marker at each place a merchant can stand, named", async () => JSON.stringify(await marks())
    === JSON.stringify(["t1:Test Merchant", "t2:Test Husks", "t2:Test Husks"]), async () => JSON.stringify(await marks()));
  await check("merchants: the marker is a badge with the bag, on the items layer", async () => await a.eval(`(() => {
    const e = document.querySelector(".leaflet-items-pane .item-merchant"); return !!e && !!e.querySelector(".merchant-bag svg") && e.offsetWidth === 28; })()`));
  await check("merchants: the Items tab lists each once with its wares' count and the place near it",
    async () => JSON.stringify(await all("#items-merchants li")) === JSON.stringify(["Test Merchant · <b>Bold</b> Shack<img src=x onerror=window.placesXss=1>3", "Test Husks · Test Evergaol5"])
    && !(await a.eval(`$("items-merchants-title").hidden`)), async () => JSON.stringify(await all("#items-merchants li")));

  // The popup: a click on the marker.
  await a.clickMap({ x: CX + 60, y: CY - 60 });
  await a.waitFor(`!!document.querySelector(".item-popup .merchant-body")`, 3000);
  await settle();
  await check("merchants: a click opens the merchant: the bag, the name, \"Merchant\", the place near it",
    async () => (await text(a, ip(".item-title"))) === "Test Merchant" && (await text(a, ip(".merchant-kind"))) === "Merchant"
    && (await has(ip(".detail-pic .merchant-bag"))) && (await text(a, ip(".merchant-near"))) === "Near <b>Bold</b> Shack<img src=x onerror=window.placesXss=1>" && (await a.eval(`window.placesXss`)) == null,
    async () => `${await text(a, ip(".item-title"))} / ${await text(a, ip(".merchant-near"))}`);
  await check("merchants: its stock: each ware with icon, price, how many are sold; a ware offered later says so",
    async () => JSON.stringify(await all(ip(".shop-wares li"))) === JSON.stringify(["Test Blade800 runes · 1 in stock", "Test Arrow ×1020 runes", "Late Charm2 × Test Heart · 1 in stock · later"])
    && (await a.eval(`[...document.querySelectorAll(".item-popup .shop-wares .item-icon")].map((i) => i.dataset.icon).join(" ")`)) === "700 701 18751"
    && (await text(a, ip("details.shop summary .count"))) === "3" && !(await has(ip(".shop-out"))) && (await text(a, ip(".shop-title"))) === "Stock",
    async () => `${JSON.stringify(await all(ip(".shop-wares li")))} ${await text(a, ip("details.shop summary .count"))}`);
  await check("merchants: the popup has Go here and Add to route", async () => (await has(ip(".route-buttons .go-here"))) && (await has(ip(".merchant-add"))));

  // A ware's details, and the way back.
  await a.clickSel(ip('.shop-wares li[data-row="100"] button'));
  await a.waitFor(`!!document.querySelector(".item-popup .ware-body")`, 3000);
  await settle();
  await check("merchants: a ware opens the item's details: icon large, category, type, who sells it, the price",
    async () => (await a.eval(`(() => { const i = document.querySelector(".item-popup .detail-pic .popup-icon"); return i && i.dataset.icon + " " + i.offsetWidth; })()`)) === "700 96"
    && (await text(a, ip(".item-title"))) === "Test Blade" && (await text(a, ip(".item-cat"))) === "Weapons"
    && (await text(a, ip(".item-type"))) === "Test Sword" && (await text(a, ip(".ware-source"))) === "Sold by Test Merchant"
    && (await text(a, ip(".ware-cost"))) === "800 runes · 1 for sale",
    async () => `${await text(a, ip(".ware-source"))} / ${await text(a, ip(".ware-cost"))} / ${await text(a, ip(".item-type"))}`);
  await check("merchants: the item's facts and the game's text as for an item on the map, its state, where else it lies",
    async () => (await has(ip(".facts-weapon"))) && (await text(a, ip(".item-caption"))).includes("A blade made up")
    && (await text(a, ip(".ware-state"))) === "Not sold out" && (await text(a, ip(".ware-also"))) === "Also found in the world: 1 place, 0 picked up.",
    async () => `${await text(a, ip(".ware-state"))} / ${await text(a, ip(".ware-also"))}`);
  await a.clickSel(ip(".detail-back"));
  await a.waitFor(`!!document.querySelector(".item-popup .merchant-body")`, 3000);
  await check("merchants: the way back leads to the merchant's list", async () => (await text(a, ip(".item-title"))) === "Test Merchant");
  await a.clickSel(ip('.shop-wares li[data-row="102"] button'));
  await a.waitFor(`!!document.querySelector(".item-popup .ware-body")`, 3000);
  await check("merchants: a ware paid with items, offered later",
    async () => (await text(a, ip(".ware-cost"))) === "2 × Test Heart · 1 for sale" && (await text(a, ip(".ware-later"))).startsWith("Not offered yet"),
    async () => await text(a, ip(".ware-cost")));

  // Sold out and offered, live.
  await pick([9001, 402, 7001, 7005]);
  await openMerchant("t1");
  await check("merchants: a sold-out ware is ticked and counted, live; the later ware is offered",
    async () => JSON.stringify(await all(ip(".shop-wares li"))) === JSON.stringify(["✓ Test Blade800 runes · 1 in stock", "Test Arrow ×1020 runes", "Late Charm2 × Test Heart · 1 in stock"])
    && (await has(ip('.shop-wares li.picked[data-row="100"]'))) && (await text(a, ip(".shop-out"))) === "1 of 2 sold out",
    async () => JSON.stringify(await all(ip(".shop-wares li"))));

  // Several shops, several places, a bell bearing.
  await openMerchant("t2", 1);
  await check("merchants: a merchant with a bell bearing's stock: its own stock open, the bell bearing's folded and not handed in",
    async () => JSON.stringify(await all(ip(".shop-title"))) === JSON.stringify(["Own stock", "Test Bell Bearing"])
    && (await a.eval(`[...document.querySelectorAll(".item-popup details.shop")].map((d) => d.open + ":" + d.classList.contains("locked")).join(" ")`)) === "true:false false:true"
    && (await text(a, ip("details.shop.locked .shop-state"))) === "not handed in"
    && (await a.eval(`document.querySelector(".item-popup details.shop.locked summary .item-icon")?.dataset.icon`)) === "400",
    async () => `${JSON.stringify(await all(ip(".shop-title")))} ${await text(a, ip("details.shop.locked .shop-state"))}`);
  await check("merchants: it says the character stands in one of two places", async () => (await text(a, ip(".merchant-places"))).startsWith("Shown in 2 places"));
  await check("merchants: a ware's name is text, never HTML", async () => (await a.eval(`window.waresXss`)) == null
    && (await all(ip(".shop-wares li"))).some((t) => t.includes("<b>Bold</b> Ware<img")) && !(await has(ip(".shop-wares img"))));
  await a.eval(`document.querySelector(".item-popup details.shop.locked").open = true; 0`);
  await a.clickSel(ip('details.shop.locked li[data-row="101"] button'));
  await a.waitFor(`!!document.querySelector(".item-popup .ware-body")`, 3000);
  await check("merchants: a ware of a bell bearing's stock names it and what unlocks it",
    async () => (await text(a, ip(".ware-source"))) === "Sold by Test Husks (Test Bell Bearing)"
    && (await text(a, ip(".ware-locked"))) === "Offered once Test Bell Bearing is handed in."
    && (await text(a, ip(".ware-cost"))) === "20 runes for 10 · any number for sale",
    async () => `${await text(a, ip(".ware-source"))} / ${await text(a, ip(".ware-locked"))} / ${await text(a, ip(".ware-cost"))}`);
  await pick([9001, 402, 7001, 7005, 7010]);
  await openMerchant("t2");
  await check("merchants: handing the bell bearing in shows live", async () => (await text(a, ip('details.shop[data-shop="100"] .shop-state'))) === "✓ handed in"
    && !(await has(ip("details.shop.locked"))));
  await closePopup();

  // The search.
  await a.type("#items-search", "test blade");
  await sleep(300);
  await check("merchants: the search finds a ware at each merchant that sells it, with price and seller, after the items",
    async () => JSON.stringify(await all("#items-results .merchant-result .result-name")) === JSON.stringify(["Test Blade · 800 runes", "Test Blade · 800 runes"])
    && JSON.stringify(await all("#items-results .merchant-result .result-where"))
      === JSON.stringify(["Sold by Test Merchant · Overworld · near <b>Bold</b> Shack<img src=x onerror=window.placesXss=1>", "Sold by Test Husks (Test Bell Bearing) · Overworld · near Test Evergaol"])
    && (await text(a, "#items-results .merchants-divider")) === "Merchants and their wares (2)"
    && (await text(a, "#items-results-note")) === "1 items and 2 at merchants found on all maps",
    async () => `${JSON.stringify(await all("#items-results .merchant-result .result-where"))} / ${await text(a, "#items-results-note")}`);
  await check("merchants: while searching only the merchants that match are on the map", async () => (await marks()).length === 3);
  await a.clickSel('#items-results .merchant-result[data-merchant="t1"] .result-go');
  await a.waitFor(`!!document.querySelector(".item-popup .merchant-body")`, 3000);
  await settle();
  await check("merchants: a result opens the merchant with the ware marked", async () => (await text(a, ip(".item-title"))) === "Test Merchant"
    && (await has(ip('.shop-wares li.flash[data-row="100"]'))));
  await a.type("#items-search", "husk");
  await sleep(300);
  await check("merchants: the search finds a merchant by name, and its ware",
    async () => JSON.stringify(await all("#items-results .merchant-result .result-name")) === JSON.stringify(["Test Husks", "Husk Stone · 1,200 runes"])
    && JSON.stringify(await marks()) === JSON.stringify(["t2:Test Husks", "t2:Test Husks"]),
    async () => JSON.stringify(await all("#items-results .merchant-result .result-name")));
  await a.type("#items-search", "");
  await sleep(300);
  await closePopup();

  // Spoiler-free.
  await pick([9001, 402]);
  await a.clickSel("#items-spoiler");
  await sleep(400);
  await check("merchants: spoiler-free: a merchant not dealt with keeps its marker and loses its name",
    async () => JSON.stringify(await marks()) === JSON.stringify(["t1:Unknown merchant", "t2:Unknown merchant", "t2:Unknown merchant"])
    && (await a.eval(`document.querySelectorAll(".item-merchant.unknown").length`)) === 3
    && JSON.stringify(await all("#items-merchants li button")) === JSON.stringify(["Unknown merchant · Test Grace", "Unknown merchant · Test Grace"]),
    async () => `${JSON.stringify(await marks())} ${JSON.stringify(await all("#items-merchants li button"))}`);
  await openMerchant("t1");
  await check("merchants: spoiler-free: its popup names no ware, and no place not discovered", async () => (await text(a, ip(".item-title"))) === "Unknown merchant"
    && !(await has(ip(".shop-wares li"))) && (await text(a, ip(".shop-hidden"))) === "3 wares hidden: spoiler-free mode"
    && (await has(ip(".merchant-hidden"))) && (await text(a, ip(".merchant-near"))) === "Near Test Grace",
    async () => `${await text(a, ip(".item-title"))} / ${await text(a, ip(".shop-hidden"))} / ${await text(a, ip(".merchant-near"))}`);
  await a.type("#items-search", "blade");
  await sleep(300);
  await check("merchants: spoiler-free: the search finds no hidden ware and no hidden merchant", async () => !(await has("#items-results .merchant-result")));
  await a.type("#items-search", "");
  await pick([9001, 402, 7001]);
  await openMerchant("t1");
  await check("merchants: spoiler-free: once something is sold out there, the merchant and its stock are shown, but not what is offered later",
    async () => (await text(a, ip(".item-title"))) === "Test Merchant"
    && JSON.stringify(await all(ip(".shop-wares li"))) === JSON.stringify(["✓ Test Blade800 runes · 1 in stock", "Test Arrow ×1020 runes"])
    && (await text(a, ip(".shop-hidden"))) === "1 ware hidden: spoiler-free mode",
    async () => `${JSON.stringify(await all(ip(".shop-wares li")))} / ${await text(a, ip(".shop-hidden"))}`);
  await openMerchant("t2");
  await check("merchants: spoiler-free: a bell bearing not handed in is not named",
    async () => (await text(a, ip(".item-title"))) === "Unknown merchant" && JSON.stringify(await all(ip(".shop-title"))) === JSON.stringify(["Stock", "A bell bearing's stock"])
    && !(await has(ip("details.shop summary .item-icon"))), async () => JSON.stringify(await all(ip(".shop-title"))));
  await a.clickSel("#items-spoiler");
  await sleep(300);
  await closePopup();

  // Off and on.
  await a.clickSel("#items-merchants-show");
  await sleep(300);
  await check("merchants: the switch takes them off the map and is kept in this browser", async () => (await marks()).length === 0
    && (await a.eval(`JSON.parse(localStorage.getItem("wayfarers-codex-items")).merchants`)) === false
    && (await all("#items-merchants li")).length === 2);
  await a.clickSel("#items-merchants-show");
  await sleep(300);
  await check("merchants: and back on", async () => (await marks()).length === 3);
  await a.clickSel("#items-show");
  await sleep(300);
  await check("merchants: the items layer's switch takes them off with the items", async () => (await marks()).length === 0);
  await a.clickSel("#items-show");
  await sleep(300);

  // The areas.
  await check("areas: the Items tab counts each area of the map shown, as the filters count (runes are hidden at first)",
    async () => JSON.stringify(await all("#items-areas li")) === JSON.stringify(["Far Depths0 / 1", "Test Castle1 / 3", "Test Cellar0 / 1"])
    && !(await a.eval(`$("items-areas-title").hidden`)), async () => JSON.stringify(await all("#items-areas li")));
  await a.eval(`[...document.querySelectorAll("#items-areas li button")].find((b) => b.textContent === "Test Castle").click(); 0`);
  await a.waitFor(`!!document.querySelector(".item-popup .area-popup-body")`, 3000);
  await settle();
  await check("areas: a click opens the area's popup at its legacy dungeon's mark: symbol, name, counts",
    async () => (await text(a, ip(".item-title"))) === "Test Castle" && (await text(a, ip(".area-count"))) === "3 items, 1 picked up"
    && (await has(ip(".detail-pic .place-big-symbol"))) && (await text(a, ip(".detail-sub"))) === "Legacy dungeon · Test Castle"
    && (await a.eval(`(() => { const c = itemPopup.getLatLng(); const p = ll(${CX}, ${CY + 140}); return Math.abs(c.lat - p.lat) < 0.01 && Math.abs(c.lng - p.lng) < 0.01; })()`)),
    async () => `${await text(a, ip(".area-count"))} / ${await text(a, ip(".detail-sub"))}`);
  await check("areas: its items by category, picked up / all each, in the list's order",
    async () => JSON.stringify(await all(ip("details.area-cat summary"))) === JSON.stringify(["Weapons0 / 1", "Smithing stones1 / 2"])
    && JSON.stringify(await all(ip(".area-rows li"))) === JSON.stringify(["Castle Blade", "✓ Castle Stone", "Castle Stone ×2"])
    && (await text(a, ip(".area-heading"))) === "Items (1 of 3 picked up)",
    async () => `${JSON.stringify(await all(ip("details.area-cat summary")))} ${JSON.stringify(await all(ip(".area-rows li")))}`);
  await a.clickSel(ip(".area-rows li button"));
  await a.waitFor(`!!document.querySelector(".item-popup .detail-back")`, 3000);
  await settle();
  await check("areas: a row opens the item's details where the item lies, with the way back",
    async () => (await text(a, ip(".item-title"))) === "Castle Blade" && (await text(a, ip(".detail-back"))) === "‹ Test Castle"
    && (await a.eval(`(() => { const c = itemPopup.getLatLng(); const p = ll(${CX - 20}, ${CY + 150}); return Math.abs(c.lat - p.lat) < 0.01 && Math.abs(c.lng - p.lng) < 0.01; })()`)));
  await a.clickSel(ip(".detail-back"));
  await a.waitFor(`!!document.querySelector(".item-popup .area-popup-body")`, 3000);
  await check("areas: back in the area's list", async () => (await text(a, ip(".item-title"))) === "Test Castle");
  await closePopup();

  // The legacy dungeon's popup of the places layer.
  await a.eval(`codexPlaces.goTo(codexPlaces.places.file.places.find((p) => p.id === "p100000")); 0`);
  await a.waitFor(`!!document.querySelector(".place-popup .area-items")`, 3000);
  await settle();
  await check("areas: the legacy dungeon's popup lists its block's items and the unmarked block's beside it, by category",
    async () => JSON.stringify(await all(".place-popup .area-heading")) === JSON.stringify(["Test Castle: items (1 of 3 picked up)", "Test Cellar: items (0 of 1 picked up)"])
    && JSON.stringify(await all(".place-popup details.area-cat summary")) === JSON.stringify(["Weapons0 / 1", "Smithing stones1 / 2", "Talismans0 / 1"])
    && (await has(".place-popup .place-bosses")) && (await has(".place-popup .place-graces")),
    async () => `${JSON.stringify(await all(".place-popup .area-heading"))} ${JSON.stringify(await all(".place-popup details.area-cat summary"))}`);
  await a.clickSel('.place-popup .area-items[data-area="m10_02"] .area-rows li button');
  await a.waitFor(`!!document.querySelector(".item-popup .detail-back")`, 3000);
  await settle();
  await check("areas: a row there opens the item's details, the way back leads to the place",
    async () => (await text(a, ip(".item-title"))) === "Cellar Charm" && (await text(a, ip(".detail-back"))) === "‹ Test Castle");
  await a.clickSel(ip(".detail-back"));
  await a.waitFor(`!!document.querySelector(".place-popup .area-items")`, 3000);
  await check("areas: back in the place's popup", async () => (await text(a, ".place-popup .place-title")) === "Test Castle");
  await closePopup();
  // With every category shown, the rune counts too.
  await a.clickSel("#items-cats-all");
  await sleep(300);
  await check("areas: the counts follow the category filter", async () => (await all("#items-areas li")).includes("Test Castle1 / 4"), async () => JSON.stringify(await all("#items-areas li")));
  await a.eval(`setHidden((h) => h.add("runes")); 0`);
  await sleep(300);

  // A waypoint on a merchant opens it.
  await openMerchant("t1");
  await check("merchants: the popup is inside the map", async () => await a.eval(`(() => { const r = document.querySelector(".item-popup .leaflet-popup-content-wrapper").getBoundingClientRect();
    const m = $("map").getBoundingClientRect(); return r.top >= m.top - 1 && r.bottom <= m.bottom + 1 && r.left >= m.left - 1 && r.right <= m.right + 1; })()`));
  await shot(a, "page-merchants.png");
  await closePopup();

  // Phone: the popup is a sheet, the rows fit.
  await a.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  await drawerAway(a);
  await a.eval(`map.invalidateSize(); 0`);
  await sleep(300);
  await openMerchant("t2");
  await check("merchants: phone, 390 px: the merchant's rows fit the width", async () => await a.eval(`(() => {
    const rows = [...document.querySelectorAll(".item-popup .shop-wares li, .item-popup details.shop summary")];
    return rows.length >= 3 && rows.every((r) => { const b = r.getBoundingClientRect(); return b.left >= 0 && b.right <= 390; })
      && document.querySelector(".item-popup .leaflet-popup-content").scrollWidth <= document.querySelector(".item-popup .leaflet-popup-content").clientWidth + 1; })()`));
  await shot(a, "phone-merchants.png");
  await a.eval("map.closePopup(); 0");
  // The panel open again, at the full width (as the details phase leaves
  // it): the next phases share this browser's profile and expect it open.
  await a.call("Emulation.clearDeviceMetricsOverride");
  await sleep(200);
  await panelOpen(a);
  await check("merchants: the panel is left open for the next phases", async () => await a.waitFor(`localStorage.getItem("wayfarers-codex.panel") !== "closed"
    && !document.body.classList.contains("panel-closed")`, 3000));
  await check("merchants: no page errors", async () => (await a.eval(`window.waresXss`)) == null);
  await a.close();
}

// Screenshots with a game run's own data (page-test.sh, MERCHANT_SHOTS).
async function merchantShots() {
  const captions = [];
  const jpeg = async (page, name, caption) => {
    await sleep(800);
    const r = await page.call("Page.captureScreenshot", { format: "jpeg", quality: 88 });
    writeFileSync(join(dataDir, name), Buffer.from(r.result.data, "base64"));
    captions.push(`${name}\t${caption}`);
    writeFileSync(join(dataDir, "captions.txt"), `${captions.join("\n")}\n`);
  };
  const a = await openPage(`${base}/?zoom=0&items=1`);
  await a.waitFor(`!!items.file && !!items.icons && !!details.file && !!codexPlaces.places.file && codexPlaces.places.symbols.size > 0`, 20000);
  await a.call("Emulation.setDeviceMetricsOverride", { width: 1280, height: 960, deviceScaleFactor: 1, mobile: false });
  await a.eval(`items.settings.merchants = true; items.settings.spoiler = false; followBox.checked = false; map.invalidateSize(); redraw(); 0`);
  const merchant = (name, n = 0) => a.eval(`(() => {
    const r = codexMerchants.M.byMap[shownMap].filter((r) => r.m.name === ${JSON.stringify(name)})[${n}];
    if (!r) return null;
    codexMerchants.goTo(r);
    return r.m.name; })()`);
  const fits = () => a.eval(`(() => { const r = document.querySelector(".leaflet-popup-content-wrapper").getBoundingClientRect();
    const m = $("map").getBoundingClientRect(); return r.top >= m.top - 1 && r.bottom <= m.bottom + 1 && r.left >= m.left - 1 && r.right <= m.right + 1; })()`);
  const open = async (name, file, caption, after) => {
    const got = await merchant(name);
    await a.waitFor(`!!document.querySelector(".item-popup .merchant-body")`, 3000);
    if (after) await a.eval(after);
    await sleep(500);
    await check(`shots: ${name}: its popup, inside the map`, async () => !!got && await fits());
    await jpeg(a, file, caption);
  };
  // The map with the merchants' markers around Limgrave.
  await a.eval(`map.closePopup(); map.setView(ll(3700, 7100), -0.5, { animate: false }); 0`);
  await jpeg(a, "merchants-map.jpg", "Limgrave with the merchants' markers (a bag in a gold ring) among the items");
  await open("Merchant Kalé", "merchant-kale.jpg", "Merchant Kalé at the Church of Elleh: his stock from the game's shop rows, each ware with icon, price and how many are in stock, ticked when sold out; a ware opens the item's details");
  await a.eval(`document.querySelector(".item-popup .shop-wares li button").click(); 0`);
  await a.waitFor(`!!document.querySelector(".item-popup .ware-body")`, 3000);
  await jpeg(a, "merchant-ware.jpg", "A ware opened from the list: the item's full details, who sells it, the price, how many are for sale, sold out or not, and where else the item lies in the world");
  await open("Twin Maiden Husks", "merchant-husks.jpg", "The Twin Maiden Husks: their own stock and one folded stock per bell bearing, each with whether the bell bearing is handed in");
  await open("Twin Maiden Husks", "merchant-husks-bell.jpg", "A bell bearing's stock unfolded",
    `(() => { const d = document.querySelectorAll(".item-popup details.shop"); d[0].open = false; d[1].open = true; d[1].scrollIntoView({ block: "start" }); })(); 0`);
  await open("Finger Reader Enia", "merchant-enia.jpg", "Finger Reader Enia: the remembrances' rewards are paid with a remembrance, the bosses' armour with runes");
  await open("Smithing Master Hewg", "merchant-hewg.jpg", "Smithing Master Hewg: duplicates of Ashes of War, paid with Lost Ashes of War");
  await a.eval(`map.closePopup(); 0`);
  await a.type("#items-search", "lantern");
  await sleep(500);
  await jpeg(a, "merchant-search.jpg", "The search finds wares: the item where it lies, then every merchant that sells it with the price");
  await a.type("#items-search", "");
  // A legacy dungeon and an area.
  await a.eval(`codexPlaces.goTo(codexPlaces.places.file.places.find((p) => p.kind === "legacy" && p.name === "Stormveil Castle")); 0`);
  await a.waitFor(`!!document.querySelector(".place-popup .area-items")`, 3000);
  await sleep(500);
  await check("shots: Stormveil Castle: its popup with the items, inside the map", async () => await fits());
  await jpeg(a, "legacy-stormveil.jpg", "A legacy dungeon (Stormveil Castle): its items by category with picked up / all, then its bosses and Sites of Grace; each row opens the item's details");
  await a.eval(`document.querySelector(".place-popup details.area-cat[open] .area-rows li button").click(); 0`);
  await a.waitFor(`!!document.querySelector(".item-popup .detail-back")`, 3000);
  await jpeg(a, "legacy-item.jpg", "An item opened from the legacy dungeon's list, shown where it lies, with the way back");
  await a.eval(`pickMap("underground"); 0`);
  await sleep(800);
  await a.eval(`codexMerchants.goToArea(codexMerchants.M.areas.find((x) => x.name === "Nokron, Eternal City")); 0`);
  await a.waitFor(`!!document.querySelector(".item-popup .area-popup-body")`, 3000);
  await sleep(500);
  await jpeg(a, "area-nokron.jpg", "An area without a mark of its own (Nokron, underground), opened from the Items tab's list");
  await a.eval(`pickMap("overworld"); 0`);
  await sleep(800);
  // Spoiler-free.
  await a.clickSel("#items-spoiler");
  await sleep(300);
  await open("Smithing Master Iji", "merchant-spoiler.jpg", "Spoiler-free mode: a merchant the save does not show any dealing with keeps its marker; name and wares are hidden");
  await open("Merchant Kalé", "merchant-spoiler-met.jpg", "Spoiler-free mode: a merchant you bought something out at is shown with its stock");
  await a.clickSel("#items-spoiler");
  // Phone.
  await a.eval("map.closePopup(); 0");
  await a.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true });
  await drawerAway(a);
  await a.eval(`map.invalidateSize(); 0`);
  await sleep(300);
  await merchant("Merchant Kalé");
  await a.waitFor(`!!document.querySelector(".item-popup .merchant-body")`, 3000);
  await jpeg(a, "merchant-phone.jpg", "Phone, 390 px: a merchant's stock as a sheet");
  await a.close();
}

// --- the logbook: the view, the numbers, filters, the map (stage 33b) -------------------

// Until the recording (stage 33a) is in the preview, the logbook's server
// side is a fake in this test, built from docs/logbook-api.md: a made-up
// character and journey, served through the DevTools protocol's request
// interception (Fetch), with its own state for the settings and "forget".
// LOGBOOK_SHOTS (a folder) takes JPEG screenshots with captions.txt.
function logbookFixture() {
  const H = 3600000, M = 60000;
  const day1 = Date.UTC(2026, 11, 5, 9, 0), day2 = Date.UTC(2026, 11, 6, 18, 0);
  const ev = [];
  const add = (t, kind, more = {}) => ev.push({ t, kind, map: "overworld", region: "Limgrave", ...more });
  const P = (dx, dy) => ({ x: Math.round((CX + dx) * 10) / 10, y: Math.round((CY + dy) * 10) / 10 });
  add(day1 + 2 * M, "grace", { what: "Test Grace", id: "g1", ...P(-40, 0) });
  add(day1 + 6 * M, "pickup", { what: "Test Stone [1]", id: 101, ...P(-40, 0) });
  add(day1 + 9 * M, "pickup", { what: "Test Rune [2]", id: 102, ...P(0, -40) });
  add(day1 + 14 * M, "death", { by: "Test Soldier", ...P(30, 20) });
  add(day1 + 20 * M, "level", { level: 10, ...P(-40, 0) });
  add(day1 + 31 * M, "death", { by: "Margit, the Fell Omen", region: "Stormhill", ...P(120, -90) });
  add(day1 + 38 * M, "death", { by: "Margit, the Fell Omen", region: "Stormhill", ...P(121, -91) });
  add(day1 + 45 * M, "death", { by: "Margit, the Fell Omen", region: "Stormhill", ...P(119, -89) });
  add(day1 + 52 * M, "death", { region: "Stormhill", ...P(122, -92) });
  add(day1 + 60 * M, "death", { by: "Margit, the Fell Omen", region: "Stormhill", ...P(118, -88) });
  add(day1 + 66 * M, "boss", { what: "Margit, the Fell Omen", id: "b10001", region: "Stormhill", ...P(120, -90) });
  add(day1 + 70 * M, "route", { route: "To the castle", map: null, x: null, y: null, region: null });
  add(day1 + 75 * M, "waypoint", { what: "Castle gate", route: "To the castle", region: "Stormhill", ...P(150, -120) });
  add(day1 + 80 * M, "travel", { what: "Hidden Grace", id: "g2", from: { map: "overworld", ...P(-40, 0), region: "Limgrave" }, ...P(40, 0) });
  add(day1 + 90 * M, "level", { level: 20, ...P(40, 0) });
  add(day1 + 100 * M, "dungeon", { what: "Test Cave", id: "m31_03", ...P(120, -100) });
  add(day1 + 110 * M, "quest", { id: "witch", quest: "Test Witch", step: 1, what: "Meet the witch at the church.", map: null, x: null, y: null, region: null });
  add(day2 + 5 * M, "map", { what: "Underground", map: "underground", x: 3700, y: 5000, region: "Siofra River" });
  add(day2 + 12 * M, "pickup", { what: "Deep Seed", id: 105, map: "underground", x: 3710, y: 5010, region: "Siofra River" });
  add(day2 + 25 * M, "death", { by: "Test Watcher", map: "underground", x: 3760, y: 5050, region: "Siofra River" });
  add(day2 + 40 * M, "level", { level: 30, map: "underground", x: 3720, y: 5020, region: "Siofra River" });
  add(day2 + 70 * M, "level", { level: 42, map: "underground", x: 3720, y: 5020, region: "Siofra River" });
  for (let i = 0; i < 12; i++) add(day2 + (80 + i * 3) * M, "pickup", { what: `Shard ${i + 1}`, id: 300 + i, map: "underground", x: 3700 + i * 8, y: 5030, region: "Siofra River" });
  ev.sort((p, q) => q.t - p.t);
  const overview = () => (state.noChar ? { format: 1, character: null, since_unix_ms: null, totals: null, regions: [], bosses: [],
    series: { level: [], deaths_per_hour: [] }, settings: { ...state.settings } } : {
    format: 1,
    character: {
      key: "s0-test01", name: "Test Wayfarer", level: 42,
      attributes: { vigor: 30, mind: 12, endurance: 15, strength: 18, dexterity: 25, intelligence: 9, faith: 9, arcane: 7 },
      runes_held: 12345, ng_cycle: 0,
      // A weapon at +3 the list knows at +0 (named by the server), a
      // talisman the list knows (no name given), armour nobody knows.
      // The card (stage 52): the armour a chest piece, the blade held,
      // the left hand bare.
      equipment: state.equipment || { right: [5003], left: [], armour: [40100], talismans: [1000],
        armour_slots: [null, 40100, null, null], held_right: 5003, held_left: 110000 },
      equipment_names: { 5003: "Test Blade +3" },
    },
    since_unix_ms: day1,
    totals: state.forgotAll ? { play_seconds: 0, walked_m: 0, ridden_m: 0, deaths: 0, kills: 0, bosses_defeated: 0, graces_lit: 0, items_picked: 0, quests_done: 0,
      explored_pct: { overworld: 0, underground: 0, dlc: 0 } } : {
      play_seconds: state.playSeconds ?? 123456, walked_m: 84211.5, ridden_m: 40210, deaths: state.events.filter((e) => e.kind === "death").length,
      kills: state.kills.filter((k) => !k.critter).reduce((n, k) => n + k.count, 0),
      critters: state.kills.filter((k) => k.critter).reduce((n, k) => n + k.count, 0),
      bosses_defeated: 1, graces_lit: 1, items_picked: 15, quests_done: 1,
      explored_pct: { overworld: 23.4, underground: 4.1, dlc: 0 } },
    regions: state.forgotAll ? [] : [
      { region: "Stormhill", play_seconds: 5400, deaths: 5, kills: 29, items_picked: 0, bosses_defeated: 1, graces_lit: 0 },
      { region: "Limgrave", play_seconds: 30000, deaths: 1, kills: 159, items_picked: 2, bosses_defeated: 0, graces_lit: 1 },
      { region: "Siofra River", play_seconds: 7200, deaths: 1, kills: 12, items_picked: 13, bosses_defeated: 0, graces_lit: 0 },
    ],
    kills: state.forgotAll ? [] : state.kills,
    bosses: state.forgotAll ? [] : [
      { boss: "b10001", name: "Margit, the Fell Omen", tries: 6, defeated_unix_ms: day1 + 66 * M, deaths_to_it: 5 },
      { boss: "b20002", name: "Test Watcher", tries: 3, defeated_unix_ms: null, deaths_to_it: 3 },
      // Defeated before the logbook (stage 33a): no tries known.
      { boss: "b30003", name: "Old Boss", tries: null, defeated_unix_ms: null, deaths_to_it: null },
    ],
    series: state.forgotAll ? { level: [], deaths_per_hour: [] } : {
      level: [[day1, 9], [day1 + 20 * M, 10], [day1 + 90 * M, 20], [day2 + 40 * M, 30], [day2 + 70 * M, 42]],
      // Every hour in the world, the empty ones too (stage 33a).
      deaths_per_hour: [[day1, 6], [day1 + H, 0], [day2, 1], [day2 + H, 0], [day2 + 2 * H, 0]],
    },
    settings: { ...state.settings },
    ...(state.problem ? { problem: "events.jsonl: made up for the test" } : {}),
  });
  const trail = {
    overworld: [[[day1, CX - 40, CY], [day1 + 60000, CX, CY - 30], [day1 + 120000, CX + 40, CY]], [[day1 + 30 * M, CX + 100, CY - 80], [day1 + 31 * M, CX + 120, CY - 90]]],
    underground: [[[day2 + 5 * M, 3700, 5000], [day2 + 10 * M, 3740, 5030]]],
  };
  // Normal enemies defeated (stage 35): 12 kinds (two named, the rest by
  // model), 200 in all, as the server groups them.
  const kills = [
    { name: "Unknown enemy", npc_name_id: null, model: "c4300", npc_param_ids: [43000010, 43000020], count: 143, regions: { Limgrave: 120, Stormhill: 23 } },
    { name: "Test Brigand", npc_name_id: 9100, model: "c0000", npc_param_ids: [30000010], count: 2, regions: { Limgrave: 2 } },
    { name: "Unknown enemy", npc_name_id: null, model: "c2120", npc_param_ids: [21200000], count: 30, regions: { Limgrave: 25, Stormhill: 5 } },
    { name: "Albert the Test Knight", npc_name_id: 9200, model: null, npc_param_ids: [31000000, 31000100], count: 1, regions: { Stormhill: 1 } },
    ...[4500, 4510, 4520, 4530, 4540, 4550, 4560, 4570].map((m, i) => ({ name: "Unknown enemy", npc_name_id: null, model: `c${m}`, npc_param_ids: [m * 10000],
      count: i < 6 ? 4 - (i % 2) : 2 - (i % 2), regions: i < 6 ? { [i % 2 ? "Siofra River" : "Limgrave"]: 4 - (i % 2) } : { "Siofra River": 2 - (i % 2) } })),
    // Critters (stage 37): harmless animals, apart from the enemies.
    { name: "Springhare", npc_name_id: null, model: "c6100", npc_param_ids: [61000010], count: 9, regions: { Limgrave: 9 }, critter: true },
    { name: "Sheep", npc_name_id: null, model: "c6060", npc_param_ids: [60600010], count: 4, regions: { Limgrave: 3, Stormhill: 1 }, critter: true },
  ];
  const state = { events: ev, trail, kills, settings: { record: true, trail: true, journey: true, kills: true, critters: true, walk: true }, forgotAll: false, posts: [], gets: [] };
  state.overview = overview;
  return state;
}

async function logbookPage(url, state) {
  const t = await browserTabs.open("about:blank");
  const page = await connect(t);
  const send = (requestId, status, body) => page.call("Fetch.fulfillRequest", { requestId, responseCode: status,
    responseHeaders: [{ name: "Content-Type", value: "application/json" }, { name: "Cache-Control", value: "no-store" }],
    body: Buffer.from(JSON.stringify(body)).toString("base64") });
  page.ws.addEventListener("message", (e) => {
    const msg = JSON.parse(e.data);
    if (msg.method !== "Fetch.requestPaused") return;
    const { requestId, request } = msg.params;
    const u = new URL(request.url);
    if (state.none) return send(requestId, 404, { error: "not found" });
    const q = u.searchParams;
    if (request.method === "POST" && state.noChar) return send(requestId, 409, { error: "no character loaded" });
    if (request.method === "POST") {
      let body = {};
      try { body = JSON.parse(request.postData || "{}"); } catch { /* bad */ }
      state.posts.push({ path: u.pathname, body });
      if (u.pathname === "/api/logbook/settings") { state.settings = { record: !!body.record, trail: !!body.trail, journey: !!body.journey, kills: body.kills ?? state.settings.kills, critters: body.critters ?? state.settings.critters, walk: body.walk ?? state.settings.walk }; return send(requestId, 200, state.settings); }
      if (u.pathname === "/api/logbook/forget") {
        if (body.what === "trail" || body.what === "all") state.trail = {};
        if (body.what === "journey" || body.what === "all") state.events = [];
        if (body.what === "all") state.forgotAll = true;
        return send(requestId, 200, state.overview());
      }
      return send(requestId, 404, { error: "not found" });
    }
    state.gets.push(u.pathname + u.search);
    if (u.pathname === "/api/logbook") return send(requestId, 200, state.overview());
    if (state.noChar && u.pathname !== "/api/logbook") return send(requestId, 200, u.pathname.endsWith("/trail") ? { map: q.get("map"), pieces: [] } : { events: [], more: false });
    if (u.pathname === "/api/logbook/events") {
      // At most 15 a page: the page must follow `more`.
      const kinds = q.get("kinds") ? new Set(q.get("kinds").split(",")) : null;
      const from = q.get("from") ? Number(q.get("from")) : Infinity;
      const limit = Math.min(15, Number(q.get("limit") || 200));
      const all = state.events.filter((e) => e.t < from && (!kinds || kinds.has(e.kind)));
      return send(requestId, 200, { events: all.slice(0, limit), more: all.length > limit });
    }
    if (u.pathname === "/api/logbook/trail") {
      const since = Number(q.get("since") || 0);
      const pieces = (state.trail[q.get("map")] || []).map((p) => p.filter((pt) => pt[0] > since)).filter((p) => p.length);
      return send(requestId, 200, { map: q.get("map"), pieces });
    }
    return send(requestId, 404, { error: "not found" });
  });
  await page.call("Fetch.enable", { patterns: [{ urlPattern: "*/api/logbook*", requestStage: "Request" }] });
  await page.call("Page.navigate", { url });
  await page.waitFor(`document.readyState !== "loading" && typeof codexPlan === "object" && document.getElementById("status").textContent === "Tracking"`, OPEN_MS);
  // The preview records its own logbook and pushes it on the event
  // stream: this page takes the pushes for the test (window.__lbPush) and
  // reads the fake server's anew.
  await page.eval(`window.__lbPush = hooks.logbook.splice(0); loadOverview(); 0`);
  await sleep(400);
  await page.idle();
  return page;
}

// Waits (up to 3 s) until fn() is true on the test's side (the fake
// server's state after the page's POST).
async function until(fn, ms = 3000) {
  const end = Date.now() + ms;
  while (Date.now() < end) { if (fn()) return true; await sleep(50); }
  return !!fn();
}

// JPEG screenshots with captions, for the logbook's phases (LOGBOOK_SHOTS).
function logbookShots() {
  const shots = process.env.LOGBOOK_SHOTS || "";
  const file = join(shots || ".", "captions.txt");
  return async (page, name, caption) => {
    if (!shots) return;
    await sleep(600);
    const r = await page.call("Page.captureScreenshot", { format: "jpeg", quality: 86 });
    writeFileSync(join(shots, name), Buffer.from(r.result.data, "base64"));
    let old = "";
    try { old = readFileSync(file, "utf8"); } catch { /* the first */ }
    const lines = old.split("\n").filter((l) => l && !l.startsWith(`${name}\t`));
    writeFileSync(file, `${[...lines, `${name}\t${caption}`].join("\n")}\n`);
  };
}
const lbText = (page, sel) => page.eval(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? null`);
const lbAll = (page, sel) => page.eval(`[...document.querySelectorAll(${JSON.stringify(sel)})].map((e) => e.textContent)`);
async function lbOpen(a) {
  if (await a.eval(`$("logbook").hidden`)) await a.clickSel("#logbook-open");
  await a.waitFor(`!$("logbook").hidden`);
}
async function lbConfirmForget(a, id) {
  await a.clickSel(`#${id}`);
  await a.waitFor(`$("lb-forget-dialog").open`, 2000);
  await a.clickSel("#lb-forget-confirm");
  await a.waitFor(`!$("lb-forget-dialog").open`, 2000);
  await a.idle();
}

// The character card (stage 52), on the logbookfix page: the gear by its
// place, empty places, the held weapons, details, keys, a live change,
// hiding it, the widths.
const LB_TILES = `[...document.querySelectorAll("#lb-figure .lb-slot")].map((t) => [t.id.slice(7), t.tagName === "BUTTON" ? t.getAttribute("aria-label") : t.textContent,
  t.classList.contains("held") ? "held" : ""].filter(Boolean).join(" = ")).join("|")`;
async function lbCard(a, st, jpeg) {
  await a.eval(`$("logbook").scrollTop = 0; 0`);
  let tiles = await a.eval(LB_TILES);
  await check("logbookfix: card: right hand, armour from the head down, left hand, talismans; empty places named; the held blade and the bare left hand marked",
    async () => { tiles = await a.eval(LB_TILES); return tiles === ["right-0 = Right hand, held: Test Blade +3 = held", "head = Head: No helm", "chest = Chest: Item #40100", "arms = Arms: No gauntlets",
      "legs = Legs: No greaves", "left-0 = Left hand, held: Unarmed = held", "talisman-0 = Talisman: Cave Talisman",
      "talisman-1 = Talisman: No talisman", "talisman-2 = Talisman: No talisman", "talisman-3 = Talisman: No talisman"].join("|"); }, () => tiles);
  await check("logbookfix: card: the icons (the sheet's when the game gives no single one), a mark where none is known",
    async () => await a.waitFor(`!!$("lb-fig-right-0").querySelector(".item-icon, .lb-slot-icon") && !!$("lb-fig-talisman-0").querySelector(".item-icon, .lb-slot-icon")
      && !!$("lb-fig-chest").querySelector(".lb-slot-mark")`, 5000), async () => await a.eval(`$("lb-figure").innerHTML.slice(0, 600)`));
  await check("logbookfix: card: beside the name on the desktop, 60 px tiles, inside the card", async () => await a.eval(`(() => {
    const f = $("lb-figure").getBoundingClientRect(), n = $("lb-character-title").getBoundingClientRect(), c = $("lb-character").getBoundingClientRect(),
      t = $("lb-fig-right-0").getBoundingClientRect(), h = $("lb-fig-head").getBoundingClientRect(), l = $("lb-fig-left-0").getBoundingClientRect();
    return f.left >= n.right && f.right <= c.right && t.width === 60 && t.right <= h.left && h.right <= l.left && h.bottom <= $("lb-fig-chest").getBoundingClientRect().top; })()`),
  async () => await a.eval(`JSON.stringify([$("lb-figure").getBoundingClientRect(), $("lb-character").getBoundingClientRect()])`));
  await jpeg(a, "logbook-card.jpg", "Desktop, 1280 px: the character card: the equipped gear's icons as a figure beside the name, the held weapons marked, empty places outlined");
  // The keys follow the figure; a button opens the item's details.
  // (An item's window that just closed gives the focus back a moment later:
  // from the start again then.)
  let order = [];
  await check("logbookfix: card: Tab goes through the filled places in the figure's order", async () => {
    await a.eval(`$("lb-fig-right-0").focus(); 0`);
    order = ["lb-fig-right-0"];
    for (let i = 0; i < 2; i++) {
      await a.call("Input.dispatchKeyEvent", { type: "keyDown", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
      await a.call("Input.dispatchKeyEvent", { type: "keyUp", key: "Tab", code: "Tab", windowsVirtualKeyCode: 9 });
      order.push(await a.eval(`document.activeElement.id`));
    }
    return order.join() === "lb-fig-right-0,lb-fig-chest,lb-fig-talisman-0";
  }, () => order.join());
  await a.clickSel("#lb-fig-right-0");
  await check("logbookfix: card: a click opens the item's details", async () => await a.waitFor(`$("lb-item-dialog").open && $("lb-item-title")?.textContent === "Test Blade +3"`, 5000));
  await a.clickSel("#lb-item-back");
  await check("logbookfix: card: back from the details, the focus on the figure's button",
    async () => await a.waitFor(`!$("lb-item-dialog").open && document.activeElement === $("lb-fig-right-0")`, 2000));
  // A live change of the equipment: two right weapons, the second held.
  st.equipment = { right: [5003, 5000], left: [110500], armour: [40100], talismans: [], armour_slots: [40100, null, null, null],
    held_right: 5000, held_left: 110500 };
  await a.eval(`document.activeElement.blur(); 0`);
  await a.call("Input.dispatchMouseEvent", { type: "mouseMoved", x: 3, y: 3 });
  await a.eval(`fetch("/api/logbook", { cache: "no-store" }).then((r) => r.json()).then((ov) => __lbPush.forEach((f) => f(ov))); 0`);
  await check("logbookfix: card: a live change of equipment: both right weapons, only the held one marked, the helm on the head",
    async () => await a.waitFor(`!!$("lb-fig-right-1") && $("lb-fig-right-1").classList.contains("held") && !$("lb-fig-right-0").classList.contains("held")
      && $("lb-fig-left-0").classList.contains("held") && $("lb-fig-head").tagName === "BUTTON" && $("lb-fig-chest").tagName === "DIV"
      && $("lb-fig-talisman-0").tagName === "DIV"`, 5000), async () => await a.eval(LB_TILES));
  // An icon the game cannot give (503 or 404 here): the sheet's or a
  // mark, and not asked again at the next redraw.
  await check("logbookfix: card: an icon the game cannot give: a mark, not asked for again at the next redraw", async () => await a.waitFor(`(() => {
    const t = $("lb-fig-left-0"); return !t.querySelector("img") && !!t.querySelector(".lb-slot-mark, .item-icon"); })()`, 5000)
    && await a.eval(`(async () => {
      const c = codexLogbook.logbook.overview.character;
      c.equipment_icons = { 110500: 60000 };
      logbookView.all();
      await new Promise((r) => setTimeout(r, 700));
      const asked = () => performance.getEntriesByType("resource").filter((e) => e.name.endsWith("/api/icon?id=60000")).length;
      const before = asked();
      logbookView.all();
      await new Promise((r) => setTimeout(r, 300));
      const t = $("lb-fig-left-0");
      delete c.equipment_icons;
      return before >= 1 && asked() === before && !t.querySelector("img") && !!t.querySelector(".lb-slot-mark");
    })()`), async () => await a.eval(`$("lb-fig-left-0").innerHTML`));
  // A record without the places (before stage 52): by the armour ids.
  await check("logbookfix: card: without the server's places, armour goes by its id and nothing is marked held", async () => await a.eval(`(() => {
    const c = codexLogbook.logbook.overview.character, eq = c.equipment;
    c.equipment = { right: [5003], left: [], armour: [40200, 40000], talismans: [] };
    const f = codexLogbook.model.figure();
    c.equipment = eq;
    return f.armour.map((p) => (p.item ? p.item.id : "-")).join() === "40000,-,40200,-" && f.right.tiles.length === 1 && !f.right.tiles[0].held
      && f.left.tiles.length === 1 && f.left.tiles[0].item === null && !f.left.tiles[0].held; })()`));
  delete st.equipment;
  await a.eval(`fetch("/api/logbook", { cache: "no-store" }).then((r) => r.json()).then((ov) => __lbPush.forEach((f) => f(ov))); 0`);
  await a.waitFor(`!$("lb-fig-right-1")`, 5000);
  // Narrow windows: above the name where the card is narrow.
  await a.call("Emulation.setDeviceMetricsOverride", { width: 900, height: 900, deviceScaleFactor: 1, mobile: false });
  await check("logbookfix: card: at 900 px the figure sits above the name, nothing sideways", async () => await a.waitFor(`(() => {
    const f = $("lb-figure").getBoundingClientRect(), n = $("lb-character-title").getBoundingClientRect(), c = $("lb-character").getBoundingClientRect();
    return f.bottom <= n.top && f.left >= c.left && f.right <= c.right && $("logbook").scrollWidth <= $("logbook").clientWidth + 1; })()`, 3000));
  await a.call("Emulation.clearDeviceMetricsOverride");
  // The next click only once the window has its own width again.
  await a.waitFor(`window.innerWidth !== 900`, 3000);
  await sleep(500);
  // "Make this page yours" hides it, the name takes the room.
  await a.clickSel("#lb-customize");
  await check("logbookfix: card: the customizer opens", async () => await a.waitFor(`!$("lb-customizer").hidden && !!document.querySelector('#lb-detail-options input[data-visible="figure"]')`, 3000),
    async () => await a.eval(`[$("lb-customizer").hidden, document.activeElement?.id, window.innerWidth, $("lb-customizer").textContent.slice(0, 300)].join(" / ")`));
  await a.eval(`document.querySelector('#lb-detail-options input[data-visible="figure"]').click(); 0`);
  await check("logbookfix: card: the customizer hides it (the list stays), kept in the browser", async () => await a.waitFor(`$("lb-figure").hidden
    && getComputedStyle($("lb-figure")).display === "none" && !$("lb-equipment").hidden`, 2000)
    && await a.eval(`JSON.parse(localStorage.getItem("wayfarers-codex.logbook-hidden")).includes("figure")`));
  await a.eval(`document.querySelector('#lb-detail-options input[data-visible="figure"]').click(); 0`);
  await check("logbookfix: card: and shows it again", async () => await a.waitFor(`!$("lb-figure").hidden`, 2000));
  await a.clickSel("#lb-done-layout");
  await a.eval(`$("logbook").scrollTop = 0; 0`);
}

// The blocks flow into the gaps (stage 59). Measured from the flow's own
// top left: each block's place, and the room to what follows.
const LB_FLOW = `(() => { const box = $("lb-flow"), at = box.getBoundingClientRect();
  const cards = [...box.children].filter((c) => !c.hidden).map((c) => { const r = c.getBoundingClientRect();
    return { id: c.id, x: Math.round(r.left - at.left), y: Math.round(r.top - at.top), b: Math.round(r.bottom - at.top), w: Math.round(r.width) }; });
  let next = box.nextElementSibling;
  while (next && next.hidden) next = next.nextElementSibling;
  return { two: box.classList.contains("lb-flowing"), width: Math.round(at.width), height: Math.round(at.height),
    after: Math.round(next.getBoundingClientRect().top - at.bottom), cards }; })()`;
// Two columns, each block right under the one above it (18 px) and in the
// column that ended highest when its turn came; the next full-width block
// under the longer column.
function lbFlowOk(f) {
  if (!f.two || f.cards.length < 2) return false;
  const columns = [...new Set([0, ...f.cards.map((c) => c.x)])];
  if (columns.length !== 2) return false;
  const next = new Map(columns.map((x) => [x, 0]));
  for (const c of f.cards) {
    if (Math.abs(c.y - next.get(c.x)) > 2 || c.y > Math.min(...next.values()) + 2) return false;
    next.set(c.x, c.b + 18);
  }
  return Math.abs(f.height - Math.max(...f.cards.map((c) => c.b))) <= 2 && Math.abs(f.after - 18) <= 2;
}
async function lbFlow(a, jpeg) {
  const size = (width) => a.call("Emulation.setDeviceMetricsOverride", { width, height: 800, deviceScaleFactor: 1, mobile: false });
  const settled = async () => { await sleep(600); return a.eval(LB_FLOW); };
  await a.eval(`$("logbook").scrollTop = 0; $("lb-equipment").open = false; 0`);
  for (const width of [1280, 1600]) {
    await size(width);
    let f = await settled();
    await check(`logbookfix: blocks: at ${width} px two columns, no gap under either that the next block could fill`, async () => { f = await settled(); return lbFlowOk(f)
      && f.cards.map((c) => c.id).join() === "lb-character,lb-totals,lb-regions,lb-bosses"; }, () => JSON.stringify(f));
    await jpeg(a, `logbook-flow-${width}.jpg`, `Desktop, ${width} px: the blocks in two columns, each under the shorter one`);
  }
  await size(1280);
  const closed = await settled();
  await a.eval(`$("lb-equipment").open = true; 0`);
  let open = await settled();
  await check("logbookfix: blocks: a fold opened: they close up anew, none over another", async () => { open = await settled(); return lbFlowOk(open) && open.cards[0].b > closed.cards[0].b; },
    () => JSON.stringify({ closed, open }));
  await a.eval(`$("lb-equipment").open = false; 0`);
  await check("logbookfix: blocks: and closed again", async () => lbFlowOk(await settled()));
  // The reader's place: at the regions, what is above them grows.
  await a.eval(`$("logbook").scrollTop += $("lb-regions").getBoundingClientRect().top - $("logbook").getBoundingClientRect().top - 60; 0`);
  await a.mouse("mouseMoved", 3, 3);
  const before = await a.eval(`Math.round($("lb-regions").getBoundingClientRect().top)`);
  await a.eval(`$("lb-totals").append(el("div", { id: "lb-test-grow", style: "height: 700px" })); 0`);
  const grown = await settled();
  await check("logbookfix: blocks: a block grown: the next ones go where there is room, the one read stays put", async () => lbFlowOk(grown)
    && Math.abs((await a.eval(`Math.round($("lb-regions").getBoundingClientRect().top)`)) - before) <= 2,
  async () => `${before} / ${await a.eval(`Math.round($("lb-regions").getBoundingClientRect().top)`)} ${JSON.stringify(grown)}`);
  await a.eval(`$("lb-test-grow").remove(); $("logbook").scrollTop = 0; 0`);
  await settled();
  const tick = (ids) => a.eval(`for (const id of ${JSON.stringify(ids)}) document.querySelector('#lb-section-options input[data-visible="' + id + '"]').click(); 0`);
  await a.clickSel("#lb-customize");
  await a.waitFor(`!$("lb-customizer").hidden`);
  await tick(["totals"]);
  let three = await settled();
  await check("logbookfix: blocks: one hidden: the rest fill its place", async () => { three = await settled(); return lbFlowOk(three) && three.cards.length === 3; }, () => JSON.stringify(three));
  await tick(["regions", "bosses"]);
  let one = await settled();
  await check("logbookfix: blocks: one left: the whole width", async () => { one = await settled(); return !one.two && one.cards.length === 1 && one.cards[0].w === one.width && Math.abs(one.after - 18) <= 2; },
    () => JSON.stringify(one));
  await tick(["totals", "regions", "bosses"]);
  await a.clickSel("#lb-done-layout");
  await a.eval(`$("logbook").scrollTop = 0; 0`);
  await check("logbookfix: blocks: all shown again", async () => lbFlowOk(await settled()));
}

// Live overviews patch the page (stage 59): with one a second for 10 s,
// what the pointer rests on stays the same node with its title and tooltip.
const LB_PUSH = `fetch("/api/logbook", { cache: "no-store" }).then((r) => r.json()).then((ov) => __lbPush.forEach((f) => f(ov)))`;
async function lbLive(a, st) {
  let secs = 123456;
  const push = async () => { st.playSeconds = secs += 60; await a.eval(`${LB_PUSH}.then(() => 0)`); };
  const hover = async (id) => {
    await a.mouse("mouseMoved", 3, 3);
    await a.eval(`$("${id}").scrollIntoView({ block: "center" }); 0`);
    await sleep(600);
    const p = await a.eval(`(() => { const r = $("${id}").getBoundingClientRect(); return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) }; })()`);
    await a.mouse("mouseMoved", p.x, p.y);
    return a.waitFor(`!$("tip").hidden`, 3000);
  };
  for (const [id, block, what] of [["lb-record", "lb-settings", "a Settings hint"], ["lb-fig-right-0", "lb-character", "a hint on the character card"]]) {
    const tip = await hover(id);
    await a.eval(`window.__n = $("${id}"); window.__text = $("tip").textContent; window.__changes = 0;
      window.__watch = new MutationObserver((l) => { __changes += l.length; });
      __watch.observe($("${block}"), { subtree: true, childList: true, attributes: true, characterData: true }); 0`);
    const seen = [];
    for (let i = 0; i < 10; i++) {
      await push();
      await sleep(1000);
      seen.push(await a.eval(`$("${id}") === __n && __n.matches(":hover") && !$("tip").hidden && $("tip").textContent === __text
        && (__n.tagName === "INPUT" || !!(__n.getAttribute("title") || __n.dataset.tipTitle))`));
    }
    let changes = await a.eval(`__watch.disconnect(), __changes`);
    await check(`logbookfix: live: 10 overviews a second apart leave ${what} and its block untouched`, async () => { changes = await a.eval(`__watch.disconnect(), __changes`); return tip && seen.every(Boolean) && changes === 0; },
      () => `tip ${tip}, ${seen.map(Number).join("")}, ${changes} changes`);
  }
  await a.mouse("mouseMoved", 3, 3);
  await a.eval(`$("logbook").scrollTop = 0; 0`);
  await sleep(300);
  await a.eval(`window.__t = $("lb-totals"); window.__v = $("lb-stat-play_seconds").querySelector("strong"); window.__text = __v.textContent;
    window.__chart = document.querySelector("#lb-chart-level svg"); window.__kinds = [];
    window.__watch = new MutationObserver((l) => { __kinds.push(...l.map((m) => m.type)); });
    __watch.observe($("lb-totals"), { subtree: true, childList: true, attributes: true, characterData: true }); 0`);
  secs += 3600;
  await push();
  let r = await a.eval(`(() => { __watch.disconnect(); return { same: $("lb-totals") === __t && $("lb-stat-play_seconds").querySelector("strong") === __v,
    was: __text, is: __v.textContent, kinds: __kinds.join(), chart: !!__chart && document.querySelector("#lb-chart-level svg") === __chart }; })()`);
  await check("logbookfix: live: the play time changes the number, the totals block and the charts are not built again",
    async () => { r = await a.eval(`(() => { __watch.disconnect(); return { same: $("lb-totals") === __t && $("lb-stat-play_seconds").querySelector("strong") === __v,
    was: __text, is: __v.textContent, kinds: __kinds.join(), chart: !!__chart && document.querySelector("#lb-chart-level svg") === __chart }; })()`); return r.same && r.was !== r.is && r.kinds === "characterData" && r.chart; }, () => JSON.stringify(r));
  // A new event: the row pointed at stays itself, the new one comes above it.
  await a.eval(`window.__row = document.querySelector("#lb-events .lb-event-row"); window.__key = __row.dataset.key; 0`);
  st.events.unshift({ t: Date.UTC(2026, 11, 6, 20, 50), kind: "death", by: "Patch Test Knight", map: "overworld", x: CX, y: CY, region: "Limgrave" });
  await push();
  await check("logbookfix: live: a new event is added above, the rows there stay themselves", async () => await a.waitFor(`
    document.querySelector("#lb-events .lb-event-row strong").textContent === "Died to Patch Test Knight"
    && __row.isConnected && __row.dataset.key === __key && document.querySelectorAll("#lb-events .lb-event-row")[1] === __row`, 5000));
  st.events.shift();
  delete st.playSeconds;
  await a.eval(`${LB_PUSH}.then(() => 0)`);
  // One death fewer than before: the page drops the journey and reads it
  // again page by page, and what follows needs all of it.
  await check("logbookfix: live: a death taken back: the journey is read again", async () => await a.waitFor(`codexLogbook.logbook.complete
    && codexLogbook.logbook.events.length === ${st.events.length}`, 10000),
  async () => await a.eval(`codexLogbook.logbook.events.length + " of ${st.events.length}"`));
  await a.eval(`$("logbook").scrollTop = 0; 0`);
}

// Split view (stage 52): the logbook beside the map, from the fake server.
const LB_BOXES = `(() => { const r = (id) => { const e = $(id), b = e.getBoundingClientRect(); return b.width ? [Math.round(b.left), Math.round(b.right)] : null; };
  return JSON.stringify({ map: r("mapwrap"), logbook: r("logbook"), panel: r("panel"), divider: r("lb-divider"), leaflet: map.getSize().x }); })()`;
const LB_SHOWN = `[...document.querySelectorAll("#logbook-body [data-section]")].filter((n) => !n.hidden).map((n) => n.dataset.section).join()`;
async function lbKeyPress(a, key, code) {
  for (const type of ["keyDown", "keyUp"]) await a.call("Input.dispatchKeyEvent", { type, key, code: key, windowsVirtualKeyCode: code });
}
async function lbSplit(jpeg) {
  const st = logbookFixture();
  const a = await logbookPage(`${base}/?zoom=0`, st);
  await a.call("Emulation.setDeviceMetricsOverride", { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
  await a.eval(`Object.keys(localStorage).filter((k) => k.startsWith("wayfarers-codex.logbook-hidden") || k === "wayfarers-codex.split").forEach((k) => localStorage.removeItem(k)); 0`);
  await a.waitFor(`codexLogbook.logbook.complete`, 8000);
  const boxes = async () => JSON.parse(await a.eval(LB_BOXES));
  const before = await boxes();
  await check("split: a switch beside Logbook, off at first", async () => await visible(a, "#lb-split-toggle") && await a.eval(`$("lb-split-toggle").getAttribute("aria-pressed") === "false" && $("logbook").hidden`));
  await a.clickSel("#lb-split-toggle");
  const on = await a.waitFor(`codexLogbook.logbook.mode === "side" && !$("logbook").hidden && map.getSize().x === $("mapwrap").clientWidth
    && $("mapwrap").clientWidth < ${before.map[1] - before.map[0]}`, 3000);
  let b = await boxes();
  await check("split: the map and the logbook side by side, the map's panel still there, the map its new size", async () => { b = await boxes(); return on && b.panel[1] <= b.map[0]
    && b.map[1] <= b.divider[0] && b.divider[1] <= b.logbook[0] && b.logbook[1] === 1280 && b.map[1] - b.map[0] >= 320 && b.leaflet === b.map[1] - b.map[0]; }, () => JSON.stringify(b));
  await check("split: not the full view: the map's tabs stay, the address too", async () => await a.eval(`location.hash === "" && getComputedStyle($("maptabs")).visibility === "visible"
    && $("logbook-open").getAttribute("aria-expanded") === "false"`));
  await check("split: the panel shows fewer blocks at first, in one column, nothing sideways", async () => (await a.eval(LB_SHOWN)) === "character,totals,bosses,timeline"
    && await a.eval(`$("lb-totals").getBoundingClientRect().top >= $("lb-character").getBoundingClientRect().bottom && $("logbook").scrollWidth <= $("logbook").clientWidth + 1`),
  async () => await a.eval(`${LB_SHOWN} + " " + $("logbook").scrollWidth + "/" + $("logbook").clientWidth`));
  await jpeg(a, "logbook-split.jpg", "Desktop, 1280 px: split view: the map's panel, the map, the logbook's panel with its own choice of blocks");
  // The map is still the map.
  await a.clickSel("#maptab-underground");
  await check("split: the map's tabs work, the panel stays", async () => await a.waitFor(`shownMap === "underground" && codexLogbook.logbook.mode === "side"`, 3000));
  await a.clickSel("#maptab-overworld");
  await a.waitFor(`shownMap === "overworld"`, 3000);
  const c0 = await a.eval(`(() => { followBox.checked = false; return map.getCenter().lng; })()`);
  const mid = Math.round((b.map[0] + b.map[1]) / 2);
  await a.mouse("mouseMoved", mid, 400);
  await a.mouse("mousePressed", mid, 400, 1);
  await a.mouse("mouseMoved", mid - 60, 400, 1);
  await a.mouse("mouseMoved", mid - 120, 400, 1);
  await a.mouse("mouseReleased", mid - 120, 400);
  await check("split: the map is dragged beside it", async () => await a.waitFor(`Math.abs(map.getCenter().lng - ${c0}) > 20`, 3000), async () => `${c0} -> ${await a.eval("map.getCenter().lng")}`);
  // The divider: the mouse, then the keys.
  b = await boxes();
  const x = Math.round((b.divider[0] + b.divider[1]) / 2), w0 = b.logbook[1] - b.logbook[0];
  await a.mouse("mouseMoved", x, 400);
  await a.mouse("mousePressed", x, 400, 1);
  await a.mouse("mouseMoved", x - 40, 400, 1);
  await a.mouse("mouseMoved", x - 60, 400, 1);
  await a.mouse("mouseReleased", x - 60, 400);
  await sleep(200);
  b = await boxes();
  await check("split: dragging the divider widens the panel, the map follows", async () => Math.abs(b.logbook[1] - b.logbook[0] - (w0 + 60)) <= 2 && b.leaflet === b.map[1] - b.map[0]
    && await a.eval(`JSON.parse(localStorage.getItem("wayfarers-codex.split")).width === ${b.logbook[1] - b.logbook[0]}`), `${w0} -> ${JSON.stringify(b)}`);
  const width = () => a.eval(`Math.round($("logbook").getBoundingClientRect().width)`);
  await a.eval(`$("lb-divider").focus(); 0`);
  const k0 = await width();
  await lbKeyPress(a, "ArrowRight", 39);
  const k1 = await width();
  await lbKeyPress(a, "ArrowLeft", 37);
  const k2 = await width();
  await lbKeyPress(a, "Home", 36);
  const k3 = await width();
  await lbKeyPress(a, "End", 35);
  const k4 = await width();
  await check("split: the divider by the keys: a step each way, Home the narrowest, End leaving the map its room", async () => k1 === k0 - 20 && k2 === k0 && k3 === 300
    && k4 > k0 && await a.eval(`$("mapwrap").clientWidth === 320 && $("lb-divider").getAttribute("aria-valuenow") === "${k4}"`), [k0, k1, k2, k3, k4].join());
  await a.eval(`$("lb-divider").dispatchEvent(new MouseEvent("dblclick")); 0`);
  await check("split: a double click: the first width again", async () => (await width()) === 420);
  // The other side: between the map's panel and the map.
  await a.clickSel("#lb-swap");
  await sleep(200);
  b = await boxes();
  await check("split: switched to the left: panel, logbook, divider, map; kept", async () => b.panel[1] <= b.logbook[0] && b.logbook[1] <= b.divider[0] && b.divider[1] <= b.map[0]
    && b.map[1] === 1280 && b.leaflet === b.map[1] - b.map[0]
    && await a.eval(`JSON.parse(localStorage.getItem("wayfarers-codex.split")).side === "left"`), JSON.stringify(b));
  await jpeg(a, "logbook-split-left.jpg", "Desktop: the logbook's panel on the left, between the map's panel and the map");
  // Its own choice of blocks.
  await a.clickSel("#lb-customize");
  await a.waitFor(`!$("lb-customizer").hidden`);
  await check("split: the panel's own choice of blocks", async () => /What the side panel shows/.test(await lbText(a, "#lb-customizer h3")));
  await a.eval(`for (const id of ["kills", "bosses"]) document.querySelector('#lb-section-options input[data-visible="' + id + '"]').click(); 0`);
  await a.clickSel("#lb-done-layout");
  await check("split: the choice applies and is its own", async () => (await a.eval(LB_SHOWN)) === "character,totals,kills,timeline"
    && await a.eval(`JSON.parse(localStorage.getItem("wayfarers-codex.logbook-hidden-side")).includes("bosses") && !localStorage.getItem("wayfarers-codex.logbook-hidden")`));
  // The full view a click away, and back.
  await a.clickSel("#lb-full");
  await check("split: Full view: the whole logbook over the map, every block", async () => await a.waitFor(`codexLogbook.logbook.mode === "full" && location.hash === "#logbook"
    && $("logbook").getBoundingClientRect().width === 1280`, 3000) && (await a.eval(LB_SHOWN)) === "character,totals,regions,bosses,kills,charts,timeline,settings",
  async () => await a.eval(LB_SHOWN));
  await a.clickSel("#logbook-close");
  await check("split: Back to map: the panel again", async () => await a.waitFor(`codexLogbook.logbook.mode === "side" && location.hash === "" && map.getSize().x === $("mapwrap").clientWidth`, 3000)
    && (await a.eval(LB_SHOWN)) === "character,totals,kills,timeline");
  // The map's explorer panel closed and opened: the split still fits.
  await a.clickSel("#panel-toggle");
  await sleep(300);
  b = await boxes();
  await check("split: with the map's panel closed the map takes its room", async () => { b = await boxes(); return b.leaflet === b.map[1] - b.map[0] && b.map[1] === 1280; }, () => JSON.stringify(b));
  await a.eval(`codexPanel.open(); 0`);
  await sleep(300);
  // Show on map from the panel: the panel stays.
  await a.eval(`document.querySelector("#lb-events .lb-map-link").scrollIntoView({ block: "center" }); 0`);
  await a.clickSel("#lb-events .lb-map-link");
  await check("split: Show on map beside the panel: centred, a popup, the panel stays", async () => await a.waitFor(`codexLogbook.logbook.mode === "side" && !!document.querySelector(".lb-popup")`, 3000));
  await a.eval(`map.closePopup(); $("lb-swap").focus(); 0`);
  await lbKeyPress(a, "Escape", 27);
  await check("split: Escape leaves the panel there", async () => await a.eval(`codexLogbook.logbook.mode === "side"`));
  // A phone's width has no split; wide again, it is back.
  await a.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true });
  await check("split: at 390 px no split and no switch", async () => await a.waitFor(`codexLogbook.logbook.mode === null && $("logbook").hidden && $("lb-divider").hidden
    && getComputedStyle($("lb-split-toggle")).display === "none"`, 3000));
  await a.clickSel("#logbook-open");
  await check("split: there Logbook opens the full view", async () => await a.waitFor(`codexLogbook.logbook.mode === "full" && $("logbook").getBoundingClientRect().width === 390
    && getComputedStyle($("lb-window")).display === "none"`, 3000));
  await a.clickSel("#logbook-close");
  await a.call("Emulation.setDeviceMetricsOverride", { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
  await check("split: wide again: the panel is back", async () => await a.waitFor(`codexLogbook.logbook.mode === "side"`, 3000));
  // Remembered by the browser.
  await a.call("Page.reload", {});
  await a.waitFor(`document.readyState !== "loading" && typeof codexPlan === "object" && document.getElementById("status")?.textContent === "Tracking"`, OPEN_MS);
  await a.eval(`window.__lbPush = hooks.logbook.splice(0); loadOverview(); 0`);
  await check("split: after a reload: on, on the left, the same blocks", async () => await a.waitFor(`codexLogbook.logbook.mode === "side" && document.body.classList.contains("lb-split-left")
    && !!$("lb-totals")`, 8000) && (await a.eval(LB_SHOWN)) === "character,totals,kills,timeline", async () => await a.eval(LB_SHOWN));
  await a.clickSel("#logbook-close");
  await check("split: Close panel: gone and kept off, the focus on the switch", async () => await a.waitFor(`codexLogbook.logbook.mode === null && $("logbook").hidden
    && document.activeElement === $("lb-split-toggle") && map.getSize().x === $("mapwrap").clientWidth`, 3000)
    && await a.eval(`JSON.parse(localStorage.getItem("wayfarers-codex.split")).on === false`));
  // The window's button.
  await a.eval(`window.__opened = null; window.open = (...args) => { window.__opened = args; return { focus() {} }; }; 0`);
  await a.clickSel("#logbook-open");
  await a.clickSel("#lb-window");
  await check("window: Open in a new window asks for the logbook's own address, sized", async () => await a.eval(`__opened?.[0] === "/#logbook-window" && /width=[0-9]+,height=[0-9]+/.test(__opened[2])`),
    async () => await a.eval(`JSON.stringify(window.__opened)`));
  await a.eval(`localStorage.removeItem("wayfarers-codex.split"); localStorage.removeItem("wayfarers-codex.logbook-hidden-side"); 0`);
  await a.close();
}

// The logbook's own window (stage 52), at its address as typed.
async function lbWindow(jpeg) {
  const st = logbookFixture();
  const a = await logbookPage(`${base}/#logbook-window`, st);
  await a.call("Emulation.setDeviceMetricsOverride", { width: 560, height: 900, deviceScaleFactor: 1, mobile: false });
  await a.waitFor(`codexLogbook.logbook.complete && !!$("lb-character")`, 8000);
  await sleep(400);
  await check("window: the logbook alone: no map, panel or map controls, no map tiles", async () => await a.eval(`codexLogbook.logbook.mode === "window"
    && ["mapwrap", "panel", "maptabs", "logbook-open", "lb-split-toggle", "logbook-close", "lb-window"].every((id) => getComputedStyle($(id)).display === "none")
    && Object.keys(tileLayers).length === 0 && /^Logbook/.test(document.title) && $("logbook").getBoundingClientRect().width === 560`),
  async () => await a.eval(`Object.keys(tileLayers).join() + " " + $("logbook").getBoundingClientRect().width`));
  await check("window: one column, nothing sideways, no buttons to a map it has not", async () => await a.eval(`$("lb-totals").getBoundingClientRect().top >= $("lb-character").getBoundingClientRect().bottom
    && $("logbook").scrollWidth <= $("logbook").clientWidth + 1 && !document.querySelector(".lb-map-link, button.lb-boss-name") && !!$("lb-figure") && !!$("lb-events")`));
  await jpeg(a, "logbook-window.jpg", "The logbook in a window of its own, 560 px (for a second screen)");
  await a.eval(`$("lb-fig-right-0").focus(); 0`);
  await a.clickSel("#lb-fig-right-0");
  await check("window: an item's details open there", async () => await a.waitFor(`$("lb-item-dialog").open && $("lb-item-title")?.textContent === "Test Blade +3"`, 5000));
  await a.clickSel("#lb-item-back");
  await a.waitFor(`!$("lb-item-dialog").open`, 2000);
  await a.clickSel("#lb-customize");
  await a.waitFor(`!$("lb-customizer").hidden`);
  await a.eval(`document.querySelector('#lb-section-options input[data-visible="regions"]').click(); 0`);
  await check("window: its own choice of blocks", async () => /Make this window yours/.test(await lbText(a, "#lb-customizer h3")) && await a.eval(`$("lb-regions").hidden
    && JSON.parse(localStorage.getItem("wayfarers-codex.logbook-hidden-window")).includes("regions") && !localStorage.getItem("wayfarers-codex.logbook-hidden")`));
  await a.clickSel("#lb-done-layout");
  await lbKeyPress(a, "Escape", 27);
  await check("window: Escape does not empty it", async () => await a.eval(`!$("logbook").hidden`));
  // Live, as the page is.
  st.events.unshift({ t: Date.UTC(2026, 11, 6, 20, 45), kind: "death", by: "Window Test Knight", map: "overworld", x: CX, y: CY, region: "Limgrave" });
  await a.eval(`document.activeElement.blur(); 0`);
  await a.mouse("mouseMoved", 3, 3);
  await a.eval(`fetch("/api/logbook", { cache: "no-store" }).then((r) => r.json()).then((ov) => __lbPush.forEach((f) => f(ov))); 0`);
  await check("window: a live update", async () => await a.waitFor(`document.querySelector("#lb-events .lb-event-row strong")?.textContent === "Died to Window Test Knight"
    && $("lb-stat-deaths").querySelector("strong").textContent === "8"`, 5000));
  await a.eval(`localStorage.removeItem("wayfarers-codex.logbook-hidden-window"); 0`);
  await a.close();
}

// The fake server's edge cases and exact numbers (logbookfix): no
// logbook, no character, bosses defeated before recording, the
// equipment's details and fallbacks, a problem file, paging, plus every
// number of the made-up character on the page.
async function logbookFixPhase() {
  const jpeg = logbookShots();
  // No logbook (an older mod: 404) and no character yet.
  {
    const st0 = logbookFixture();
    st0.none = true;
    const z = await logbookPage(`${base}/#logbook`, st0);
    await check("logbookfix: without a logbook from the game, a note and no layer rows", async () => await z.waitFor(`/has not sent a logbook/.test($("lb-empty")?.textContent || "")
      && $("layers-trail").closest("label").hidden && $("layers-journey").closest("label").hidden && $("lb-customize").disabled`, 5000),
    async () => await z.eval(`$("lb-empty")?.textContent`));
    await z.close();
    const st1 = logbookFixture();
    st1.noChar = true;
    const y = await logbookPage(`${base}/#logbook`, st1);
    await check("logbookfix: no character yet: the waiting state, no layer rows, the live trail as before", async () => await y.waitFor(`/No character loaded/.test($("lb-empty")?.textContent || "")
      && /Waiting for a character/.test($("lb-note").textContent) && $("layers-trail").closest("label").hidden && map.hasLayer(trail)
      && $("lb-section-nav").hidden`, 5000), async () => await y.eval(`$("lb-empty")?.textContent`));
    await jpeg(y, "logbook-nochar.jpg", "Desktop, 1280 px: no character loaded yet: the logbook's waiting state");
    await y.clickSel("#lb-empty-map");
    await check("logbookfix: Return to the map closes it", async () => await y.waitFor(`$("logbook").hidden`, 2000));
    await y.close();
  }
  const st = logbookFixture();
  st.problem = true;
  const a = await logbookPage(`${base}/?zoom=0`, st);
  await a.eval(`["wayfarers-codex.logbook-kinds", "wayfarers-codex.journey-kinds", "wayfarers-codex.logbook-hidden"].forEach((k) => localStorage.removeItem(k));
    localStorage.setItem("wayfarers-codex.panel", "open"); 0`);
  await a.call("Page.reload", { ignoreCache: true });
  await sleep(300);
  await a.waitFor(`document.readyState !== "loading" && typeof codexPlan === "object" && document.getElementById("status").textContent === "Tracking"`, OPEN_MS);
  await a.eval(`window.__lbPush = hooks.logbook.splice(0); loadOverview(); 0`);
  await a.waitFor(`codexLogbook.logbook.overview?.character?.key === "s0-test01"`, 5000);
  const total = st.events.length;
  await check("logbookfix: all events read, page by page", async () => await a.waitFor(`codexLogbook.logbook.events.length === ${total} && codexLogbook.logbook.complete`, 8000),
    async () => `${await a.eval("codexLogbook.logbook.events.length")} of ${total}, ${st.gets.filter((g) => g.startsWith("/api/logbook/events")).length} pages`);
  // The model: what any look of the view shows.
  const m = await a.eval(`(() => { const m = codexLogbook.model; return { hero: m.hero(), totals: m.totals(), regions: m.regions().map((r) => r.name),
    bosses: m.bosses().map((b) => [b.name, b.tries, b.status, b.deaths, !!b.event]), deaths: m.deaths().per,
    gear: m.equipment().map((g) => g.items == null ? "?" : g.items.map((i) => i.name).join(",") || "-"), counts: m.timeline().counts,
    rows: m.timeline().rows.length, byRegion: m.deathsByRegion().map((r) => r.name + " " + r.value),
    kills: m.kills(), killsByName: m.kills("name").rows.map((r) => r.name + (r.model ? " " + r.model : "")) }; })()`);
  const tv = Object.fromEntries(m.totals.stats.map((t) => [t.id, t.value]));
  check("logbookfix model: the character", m.hero.name === "Test Wayfarer" && m.hero.journey === "Journey 1 · First journey"
    && m.hero.level === "42" && m.hero.runes === "12,345", JSON.stringify(m.hero));
  check("logbookfix model: totals, distances, explored", tv.play_seconds === "34h 17m" && tv.deaths === "7" && tv.items_picked === "15"
    && m.totals.walked === "84.2 km" && m.totals.ridden === "40.2 km" && m.totals.explored.map((e) => e.text).join("|") === "23.4%|4.1%|0.0%", JSON.stringify(tv));
  check("logbookfix model: regions by time, deaths by region", m.regions.join("|") === "Limgrave|Siofra River|Stormhill"
    && m.byRegion.join("|") === "Stormhill 5|Limgrave 1|Siofra River 1");
  check("logbookfix model: bosses in the server's order, the one before recording without tries", JSON.stringify(m.bosses) === JSON.stringify([
    ["Margit, the Fell Omen", "6", `Defeated ${new Date(st.overview().bosses[0].defeated_unix_ms).toLocaleDateString("en-GB", { day: "numeric", month: "short" })}`, "5 deaths", true],
    ["Test Watcher", "3", "Not yet defeated", "3 deaths", false],
    ["Old Boss", "—", "Defeated before recording", "Attempts unavailable", false]]), JSON.stringify(m.bosses));
  check("logbookfix model: kills: the total, the kinds the most first (then by name and model), their regions",
    m.kills.total === "200" && m.kills.kinds === 12 && m.kills.on === true
    && m.kills.rows.map((r) => `${r.name}${r.model ? " " + r.model : ""} ${r.count}`).join("|") === ["Unknown enemy c4300 143", "Unknown enemy c2120 30",
      "Unknown enemy c4500 4", "Unknown enemy c4520 4", "Unknown enemy c4540 4", "Unknown enemy c4510 3", "Unknown enemy c4530 3", "Unknown enemy c4550 3",
      "Test Brigand 2", "Unknown enemy c4560 2", "Albert the Test Knight 1", "Unknown enemy c4570 1"].join("|")
    && m.kills.rows[0].regions === "Limgrave 120 · Stormhill 23" && m.kills.rows[0].share === 1,
  JSON.stringify(m.kills.rows.slice(0, 3)));
  check("logbookfix model: critters apart: their total and kinds (the most first), counted, not among the enemies",
    m.kills.critters.total === "13" && m.kills.critters.on === true && m.kills.critters.rows.map((r) => `${r.name} ${r.count}`).join("|") === "Springhare 9|Sheep 4"
    && m.kills.critters.rows[1].regions === "Limgrave 3 · Stormhill 1" && !m.kills.rows.some((r) => r.name === "Springhare"), JSON.stringify(m.kills.critters));
  check("logbookfix model: kills by name (a named kind without its model)", m.killsByName.slice(0, 3).join("|") === "Albert the Test Knight|Test Brigand|Unknown enemy c2120",
    m.killsByName.join("|"));
  check("logbookfix model: equipment by the server's name, the list's, else the id", m.gear.join("|") === "Test Blade +3|-|Item #40100|Cave Talisman", m.gear.join("|"));
  check("logbookfix model: deaths per map, the timeline's counts", m.deaths.overworld === 6 && m.deaths.underground === 1
    && m.counts.death === 7 && m.counts.pickup === 15 && m.rows === Math.min(50, total));
  // The view.
  await check("logbookfix: the header's Logbook beside Explore, the view closed", async () => await visible(a, "#logbook-open") && await a.eval(`$("logbook").hidden`));
  await a.clickSel("#logbook-open");
  await check("logbookfix: a full view below the header (address #logbook), the map's tabs aside", async () => await a.waitFor(`!$("logbook").hidden && location.hash === "#logbook"
    && $("logbook-open").getAttribute("aria-expanded") === "true" && getComputedStyle($("maptabs")).visibility === "hidden"`)
    && await a.eval(`(() => { const r = $("logbook").getBoundingClientRect(), m = $("mapwrap").getBoundingClientRect(), h = document.querySelector(".app-header").getBoundingClientRect();
      return r.left <= m.left && r.right >= m.right && r.top >= h.bottom - 1 && r.bottom >= m.bottom; })()`));
  await check("logbookfix: title, sections bar, the recording line and the problem", async () => (await lbText(a, "#logbook-title")) === "Logbook"
    && (await lbAll(a, "#lb-section-nav a")).join("|") === "Character|At a glance|Regions|Boss attempts|Kills|In numbers|The journey|Settings"
    && (await lbText(a, "#lb-recording")) === "Recording" && /could not read or write/.test(await lbText(a, "#lb-problem")));
  await check("logbookfix: the character card", async () => (await lbText(a, "#lb-character-title")) === "Test Wayfarer" && (await lbText(a, "#lb-journey-line")) === "Journey 1 · First journey"
    && (await lbText(a, "#lb-level")) === "42" && (await lbText(a, "#lb-runes")) === "12,345"
    && (await lbAll(a, "#lb-attrs .lb-attribute strong")).join(",") === "30,12,15,18,25,9,9,7");
  await check("logbookfix: the six totals, distances and explored", async () => (await lbText(a, "#lb-stat-play_seconds strong")) === "34h 17m"
    && (await lbText(a, "#lb-stat-deaths strong")) === "7" && (await lbText(a, "#lb-stat-bosses_defeated strong")) === "1"
    && (await lbText(a, "#lb-stat-graces_lit strong")) === "1" && (await lbText(a, "#lb-stat-items_picked strong")) === "15"
    && (await lbText(a, "#lb-stat-quests_done strong")) === "1" && (await lbText(a, "#lb-walked strong")) === "84.2 km"
    && (await lbText(a, "#lb-ridden strong")) === "40.2 km" && (await lbAll(a, "#lb-explored .lb-progress-label strong")).join("|") === "23.4%|4.1%|0.0%");
  await check("logbookfix: regions: time under the name, sortable", async () => await a.eval(`(() => { const r = document.querySelector("#lb-regions-table tbody tr");
    return r.querySelector("th").firstChild.textContent === "Limgrave" && r.querySelector("small").textContent === "8h 20m"
      && [...r.querySelectorAll("td")].map((c) => c.textContent).join(",") === "1,159,0,1,2"
      && [...document.querySelectorAll("#lb-regions-table thead th")].map((c) => c.textContent).join("|") === "Region / time|Deaths|Kills|Bosses|Graces|Items"; })()`));
  await a.eval(`(() => { const s = $("lb-region-sort"); s.value = "deaths"; s.dispatchEvent(new Event("change")); })(); 0`);
  await check("logbookfix: regions sorted by deaths", async () => (await a.eval(`document.querySelector("#lb-regions-table tbody th").firstChild.textContent`)) === "Stormhill");
  await a.eval(`(() => { const s = $("lb-region-sort"); s.value = "kills"; s.dispatchEvent(new Event("change")); })(); 0`);
  await check("logbookfix: regions sorted by kills", async () => (await a.eval(`[...document.querySelectorAll("#lb-regions-table tbody th")].map((t) => t.firstChild.textContent).join("|")`)) === "Limgrave|Stormhill|Siofra River");
  // Kills (stage 35): the total, the kinds, ten then more, sorted by name.
  await check("logbookfix: kills: the total, the kinds, ten rows, the first with its model, count, bar and regions", async () => await a.eval(`(() => {
    const li = [...document.querySelectorAll("#lb-kill-list li")], first = li[0];
    return $("lb-kills-total").textContent === "200" && $("lb-kills-kinds").textContent === "12 kinds" && $("lb-kills-state").textContent === "Counting"
      && li.length === 10 && first.querySelector(".lb-kill-name").firstChild.textContent === "Unknown enemy"
      && first.querySelector(".lb-kill-name small").textContent === "c4300" && first.querySelector(".lb-kill-count").textContent === "143"
      && first.querySelector(".lb-kill-bar span").style.width === "100%" && first.querySelector(".lb-kill-regions").textContent === "Limgrave 120 · Stormhill 23"
      && $("lb-kills-more").textContent === "Show more (2)"; })()`),
  async () => await a.eval(`[...document.querySelectorAll("#lb-kill-list li")].map((l) => l.textContent).join(" | ")`));
  await check("logbookfix: critters apart under the enemies: total, state, one line each", async () => await a.eval(`(() => {
    const li = [...document.querySelectorAll("#lb-critter-list li")];
    return $("lb-critters-total").textContent === "13" && $("lb-critters-state").textContent === "Counted apart"
      && li.map((l) => l.textContent).join("|") === "Springhare9|Sheep4" && li[1].title === "Limgrave 3 · Stormhill 1"
      && $("lb-kills").contains($("lb-critters")) && !$("lb-kill-list").contains($("lb-critters")); })()`),
  async () => await a.eval(`$("lb-critters")?.textContent`));
  await a.eval(`$("lb-kills").scrollIntoView({ block: "start" }); 0`);
  await jpeg(a, "logbook-kills.jpg", "Desktop: kills (stage 35): the enemies defeated, the most first, each kind with its count, a bar and its regions; unnamed kinds by model");
  await a.clickSel("#lb-kills-more");
  await check("logbookfix: kills: Show more shows all", async () => await a.waitFor(`document.querySelectorAll("#lb-kill-list li").length === 12 && $("lb-kills-more").textContent === "Show fewer"`, 2000));
  await a.eval(`(() => { const s = $("lb-kill-sort"); s.value = "name"; s.dispatchEvent(new Event("change")); })(); 0`);
  await check("logbookfix: kills sorted by name, a named kind without a model", async () => await a.waitFor(`(() => { const li = [...document.querySelectorAll("#lb-kill-list li")];
    return li[0].querySelector(".lb-kill-name").textContent === "Albert the Test Knight" && !li[0].querySelector(".lb-kill-name small")
      && li[1].querySelector(".lb-kill-name").textContent === "Test Brigand" && document.activeElement === $("lb-kill-sort"); })()`, 2000));
  await check("logbookfix: boss attempts", async () => await a.eval(`(() => { const li = [...document.querySelectorAll("#lb-boss-list li")];
    return li.length === 3 && li[0].querySelector(".lb-boss-tries").textContent === "6 tries" && /Defeated .* · 5 deaths/.test(li[0].textContent)
      && li[1].querySelector(".pending").textContent === "Not yet defeated" && /Defeated before recording · Attempts unavailable/.test(li[2].textContent); })()`));
  await check("logbookfix: charts: level steps to 42, deaths per hour, deaths by region, the heat map", async () => await a.eval(`!!document.querySelector("#lb-chart-level path.lb-line")
    && document.querySelector("#lb-chart-level .lb-end-label").textContent === "42" && document.querySelectorAll("#lb-chart-deaths .lb-bar:not(.zero)").length === 2
    && document.querySelectorAll("#lb-chart-deaths .lb-bar.zero").length === 3 && document.querySelectorAll("#lb-death-bars > div").length === 3
    && document.querySelectorAll("#lb-chart-level .lb-values tbody tr").length === 5`));
  {
    const at = await a.eval(`(() => { const b = document.querySelector("#lb-chart-deaths .lb-bar:not(.zero)"); b.scrollIntoView({ block: "center" });
      const r = b.getBoundingClientRect(); return { x: Math.round(r.left + r.width / 2), y: Math.round(r.bottom - 4) }; })()`);
    await a.mouse("mouseMoved", at.x, at.y);
    await check("logbookfix: a bar's readout", async () => await a.waitFor(`/^6 deaths · hour from/.test(document.querySelector("#lb-chart-deaths .lb-chart-tip:not([hidden])")?.textContent || "")`, 3000),
      async () => await a.eval(`document.querySelector("#lb-chart-deaths .lb-chart-tip")?.textContent`));
    await a.mouse("mouseMoved", 5, 5);
  }
  await check("logbookfix: the heat map's tabs and note", async () => await a.waitFor(`$("lb-heat-overworld")?.textContent === "Overworld 6"
    && $("lb-heat-underground").textContent === "Underground 1" && /^6 deaths on this map/.test($("lb-heat-note").textContent)`, 8000));
  const margitDeath = st.events.find((e) => e.kind === "death" && e.region === "Stormhill");
  const hp = await a.eval(`(() => { const v = codexLogbook.logbook.heatView, c = $("lb-heat-canvas"); c.scrollIntoView({ block: "center" });
    const r = c.getBoundingClientRect();
    return { x: Math.round(r.left + (${margitDeath.x} - v.x0) / (v.x1 - v.x0) * r.width), y: Math.round(r.top + (${margitDeath.y} - v.y0) / (v.y1 - v.y0) * r.height) }; })()`);
  await a.mouse("mouseMoved", hp.x, hp.y);
  await check("logbookfix: the heat map's hover", async () => await a.waitFor(`/^5 deaths here · Stormhill · by Margit/.test(document.querySelector(".lb-heat-wrap .lb-chart-tip:not([hidden])")?.textContent || "")`, 3000));
  await a.mouse("mouseMoved", 5, 5);
  // The equipment: chips, details in a dialog, back to the logbook.
  await a.eval(`$("logbook").scrollTop = 0; 0`);
  await a.clickSel("#lb-equipment > summary");
  await check("logbookfix: equipment as chips (icon where the list knows the item)", async () => await a.waitFor(`$("lb-equipment").open`) && await a.eval(`(() => {
    const dd = [...document.querySelectorAll("#lb-gear dd")].map((d) => d.textContent);
    const blade = document.querySelector('.lb-item-chip[data-item="2:5003"]'), tal = document.querySelector('.lb-item-chip[data-item="4:1000"]');
    return dd.join("|") === "Test Blade +3|Nothing equipped|Item #40100|Cave Talisman" && !!blade.querySelector(".list-icon") && !!tal.querySelector(".list-icon")
      && document.querySelector('.lb-item-chip[data-item="3:40100"]').classList.contains("unknown"); })()`),
  async () => await a.eval(`[...document.querySelectorAll("#lb-gear dd")].map((d) => d.textContent).join("|")`));
  await jpeg(a, "logbook-top.jpg", "Desktop, 1280 px: the logbook's top: title, Sections, Settings, Back to map; the sections bar, the recording line (with a made-up storage problem); the character with attributes and equipment as item chips; at a glance");
  await a.clickSel('.lb-item-chip[data-item="2:5003"]');
  await check("logbookfix: an item's details: the page's own facts and text, over the logbook (the list's +0 when the game cannot say)",
    async () => await a.waitFor(`$("lb-item-dialog").open && $("lb-item-title")?.textContent === "Test Blade +3" && !!document.querySelector("#lb-item-body .facts")
      && /A blade made up for the page test/.test($("lb-item-body").textContent) && /without its upgrade/.test($("lb-item-body").textContent)
      && !$("logbook").hidden`, 5000), async () => await a.eval(`$("lb-item-body").textContent.slice(0, 200)`));
  await jpeg(a, "logbook-item.jpg", "Desktop: an equipped item's details (the page's own facts and description) over the logbook, with Back to the logbook");
  await a.clickSel("#lb-item-back");
  await check("logbookfix: Back to the logbook closes it, focus back on the chip", async () => await a.waitFor(`!$("lb-item-dialog").open
    && document.activeElement === document.querySelector('.lb-item-chip[data-item="2:5003"]')`, 2000));
  await a.clickSel('.lb-item-chip[data-item="3:40100"]');
  await check("logbookfix: an item no list knows: its name and a note", async () => await a.waitFor(`$("lb-item-dialog").open && !!$("lb-item-none")`, 2000));
  await a.call("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await a.call("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  // Its close event comes a frame later and puts the focus back on the chip:
  // waited for, or it would take the focus from the card's Tab keys below.
  await check("logbookfix: Escape closes the item, not the logbook", async () => await a.waitFor(`!$("lb-item-dialog").open
    && document.activeElement === document.querySelector('.lb-item-chip[data-item="3:40100"]')`, 5000) && await a.eval(`!$("logbook").hidden`),
  async () => await a.eval(`"item open " + $("lb-item-dialog").open + ", focus on " + (document.activeElement?.dataset.item || document.activeElement?.id || document.activeElement?.tagName)`));
  await lbCard(a, st, jpeg);
  await lbFlow(a, jpeg);
  await lbLive(a, st);
  // Sections: hide one, the bar follows, kept; Show everything.
  await a.clickSel("#lb-customize");
  await a.waitFor(`!$("lb-customizer").hidden`);
  await a.clickSel('#lb-section-options input[data-visible="regions"]');
  await check("logbookfix: Sections hides a section and its link, kept in the browser", async () => await a.waitFor(`$("lb-regions").hidden
    && ![...document.querySelectorAll("#lb-section-nav a")].some((x) => x.textContent === "Regions")`)
    && await a.eval(`JSON.parse(localStorage.getItem("wayfarers-codex.logbook-hidden")).includes("regions")`));
  await jpeg(a, "logbook-sections.jpg", "Desktop: Sections: hide whole sections (Regions hidden here) or single figures; the choice is kept in this browser");
  await a.call("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await a.call("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await check("logbookfix: Escape closes Sections first", async () => await a.waitFor(`$("lb-customizer").hidden && !$("logbook").hidden`, 2000));
  await a.clickSel("#lb-customize");
  await a.clickSel("#lb-reset-layout");
  await a.clickSel("#lb-done-layout");
  await check("logbookfix: Show everything", async () => await a.waitFor(`!$("lb-regions").hidden && $("lb-customizer").hidden`));
  // The timeline.
  const timelineSeen = () => a.eval(`document.querySelectorAll("#lb-events .lb-event-row").length + " rows, first "
    + (document.querySelector("#lb-events .lb-event-row strong")?.textContent ?? $("lb-tl-empty")?.textContent) + ", "
    + codexLogbook.logbook.events.length + " events read"`);
  await check("logbookfix: the timeline, newest first, in days, each kind's title and detail", async () => await a.waitFor(`(() => {
    const rows = [...document.querySelectorAll("#lb-events .lb-event-row")];
    const t = rows.map((r) => r.querySelector("strong").textContent), d = rows.map((r) => r.querySelector("p").textContent);
    return rows.length === ${Math.min(50, total)} && document.querySelectorAll("#lb-events .lb-event-day").length >= 2 && t[0] === "Picked up Shard 12"
      && ["Died to Margit, the Fell Omen", "Defeated Margit, the Fell Omen", "Lit Test Grace", "Reached level 42", "Entered the Underground map",
        "Entered Test Cave", "Fast travel to Hidden Grace", "Reached Castle gate", "Made the route To the castle", "Meet the witch at the church.", "Died"].every((s) => t.includes(s))
      && d.some((x) => /^Fast travel · Limgrave · From Limgrave$/.test(x)) && d.some((x) => x === "Quest steps · Region unknown · Test Witch · Step 1")
      && d.some((x) => /^Deaths · Stormhill · Cause unknown$/.test(x)); })()`, 8000), async () => await timelineSeen());
  await check("logbookfix: events without a place say so, no map button", async () => await a.waitFor(`(() => { const r = [...document.querySelectorAll("#lb-events .lb-event-row")].find((e) => /Made the route/.test(e.textContent));
    return !!r && !r.querySelector("button") && r.querySelector(".lb-no-location").textContent === "No map location"; })()`, 8000), async () => await timelineSeen());
  await check("logbookfix: kind chips with counts, all on", async () => await a.waitFor(`$("lb-kind-death").querySelector(".lb-chip-count").textContent === "7"
    && $("lb-kind-pickup").querySelector(".lb-chip-count").textContent === "15" && [...document.querySelectorAll(".lb-kind-chip input")].every((i) => i.checked)`, 8000),
  async () => await a.eval(`[...document.querySelectorAll(".lb-kind-chip")].map((c) => c.id.slice(8) + " " + c.querySelector(".lb-chip-count").textContent
    + (c.querySelector("input").checked ? "" : " off")).join(", ")`));
  await a.clickSel("#lb-kinds-none");
  await check("logbookfix: None: no match, a reset", async () => await a.waitFor(`!$("lb-events") && /No events match these filters/.test($("lb-tl-empty").textContent) && !!$("lb-reset-filters")`));
  await a.clickSel("#lb-kind-death");
  await a.clickSel("#lb-kind-boss");
  await check("logbookfix: deaths and bosses only, kept in the browser", async () => await a.waitFor(`document.querySelectorAll("#lb-events .lb-event-row").length === 8
    && [...document.querySelectorAll("#lb-events .lb-event-row")].every((e) => e.matches(".lb-ev-death, .lb-ev-boss"))`)
    && await a.eval(`JSON.stringify(JSON.parse(localStorage.getItem("wayfarers-codex.logbook-kinds")).sort()) === '["boss","death"]'`));
  await a.eval(`$("lb-timeline").scrollIntoView({ block: "start" }); 0`);
  await jpeg(a, "logbook-timeline.jpg", "Desktop: the journey, filtered to deaths and bosses (kind chips with counts); each event with time, title, kind · region · cause, and Show on map");
  // Show on map and back.
  const uw = st.events.find((e) => e.kind === "death" && e.map === "underground");
  {
    // The Test Watcher's death, by its own button.
    await a.eval(`[...document.querySelectorAll("#lb-events .lb-event-row")].find((e) => /Test Watcher/.test(e.textContent)).querySelector(".lb-map-link").scrollIntoView({ block: "center" }); 0`);
    const s = await a.eval(`(() => { const b = [...document.querySelectorAll("#lb-events .lb-event-row")].find((e) => /Test Watcher/.test(e.textContent)).querySelector(".lb-map-link");
      const r = b.getBoundingClientRect(); return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) }; })()`);
    await a.click(s.x, s.y);
  }
  await check("logbookfix: Show on map: its map, centred, a popup from the logbook", async () => await a.waitFor(`$("logbook").hidden && location.hash === "" && shownMap === "underground"
    && map.distance(map.getCenter(), ll(${uw.x}, ${uw.y})) < 30 && /Died to Test Watcher/.test(document.querySelector(".lb-popup")?.textContent || "")
    && /FROM YOUR LOGBOOK/.test(document.querySelector(".lb-popup")?.textContent || "")`, 3000),
  async () => await a.eval(`JSON.stringify([$("logbook").hidden, location.hash, shownMap, map.getCenter(), document.querySelector(".lb-popup")?.textContent, document.activeElement?.className])`));
  await jpeg(a, "logbook-map-event.jpg", "Desktop: Show on map: the event's map (here the Underground), centred, with a popup and Return to logbook");
  await a.clickSel(".lb-pop-open");
  await check("logbookfix: Return to logbook: the row again, its button focused", async () => await a.waitFor(`!$("logbook").hidden
    && document.activeElement?.classList.contains("lb-map-link") && /Test Watcher/.test(document.activeElement.closest(".lb-event-row").textContent)`, 3000));
  await a.eval(`$("lb-bosses").scrollIntoView({ block: "center" }); 0`);
  await a.clickSel("#lb-boss-list li:first-child .lb-boss-name");
  const margit = st.events.find((e) => e.kind === "boss");
  await check("logbookfix: a boss's name shows where it was defeated", async () => await a.waitFor(`$("logbook").hidden && shownMap === "overworld"
    && map.distance(map.getCenter(), ll(${margit.x}, ${margit.y})) < 30`, 3000));
  // The map: the trail's past, the journey markers, the layers rows.
  await a.eval(`map.closePopup(); map.setView(ll(${CX + 60}, ${CY - 40}), 0, { animate: false }); 0`);
  await sleep(300);
  await check("logbookfix: the layers box has Your trail and Journey, on", async () => await a.eval(`!$("layers-trail").closest("label").hidden && $("layers-trail").checked
    && !$("layers-journey").closest("label").hidden && $("layers-journey").checked`));
  await check("logbookfix: the trail's past is on the map, in its pieces, the live trail goes on", async () => await a.waitFor(`map.hasLayer(trailPastLine)
    && trailPastLine.getLatLngs().length === 2 && map.hasLayer(trail)`, 3000));
  const kindsOnMap = () => a.eval(`[...new Set([...document.querySelectorAll(".journey-marker .jm")].map((e) => [...e.classList].find((c) => c.startsWith("lb-k-")).slice(5)))].sort().join(",")`);
  await check("logbookfix: journey markers of the first kinds (no pickups)", async () => await a.waitFor(`document.querySelectorAll(".journey-marker").length > 0`, 3000)
    && !(await kindsOnMap()).includes("pickup") && (await kindsOnMap()).includes("death"), async () => await kindsOnMap());
  await a.eval(`$("items-show").checked && $("items-show").click(); 0`);
  await jpeg(a, "logbook-map.jpg", "Desktop: the map with your trail (the gold line, its past from the logbook) and the journey markers; Your trail and Journey in the Layers box");
  await a.eval(`$("items-show").checked || $("items-show").click(); 0`);
  await a.eval(`map.setZoom(-3, { animate: false }); 0`);
  await check("logbookfix: markers only when zoomed in", async () => await a.waitFor(`document.querySelectorAll(".journey-marker").length === 0`, 3000));
  await a.eval(`map.setView(ll(${CX + 60}, ${CY - 40}), 0, { animate: false }); 0`);
  await inLayers(a, "#layers-trail");
  await check("logbookfix: Your trail off in the layers box: off the map, saved", async () => await a.waitFor(`!map.hasLayer(trailPastLine) && !map.hasLayer(trail)`, 3000)
    && await until(() => st.posts.some((p) => p.path === "/api/logbook/settings" && p.body.trail === false && p.body.journey === true && p.body.record === true)));
  await inLayers(a, "#layers-journey");
  await check("logbookfix: Journey off: no markers, saved", async () => await a.waitFor(`document.querySelectorAll(".journey-marker").length === 0`, 3000) && await until(() => st.settings.journey === false));
  await inLayers(a, "#layers-trail");
  await inLayers(a, "#layers-journey");
  await a.idle();
  await check("logbookfix: both on again", async () => await a.waitFor(`map.hasLayer(trailPastLine) && document.querySelectorAll(".journey-marker").length > 0`, 3000)
    && await until(() => st.settings.trail && st.settings.journey));
  await lbOpen(a);
  await check("logbookfix: the view's switches follow the layers box", async () => await a.waitFor(`$("lb-trail").checked && $("lb-journey").checked && $("lb-record").checked`, 3000),
    async () => await a.eval(`[$("lb-trail").checked, $("lb-journey").checked, $("lb-record").checked, JSON.stringify(codexLogbook.logbook.overview.settings)].join(" ")`) + " " + JSON.stringify(st.settings));
  await a.clickSel("#lb-jk-deaths");
  await a.clickSel("#logbook-close");
  await a.eval(`map.setView(ll(${CX + 60}, ${CY - 40}), 0, { animate: false }); 0`);
  await check("logbookfix: Deaths only on the map", async () => await a.waitFor(`document.querySelectorAll(".journey-marker").length > 0`, 3000) && (await kindsOnMap()) === "death", async () => await kindsOnMap());
  await lbOpen(a);
  await a.clickSel("#lb-settings-jump");
  await check("logbookfix: Settings jumps to the settings", async () => await a.waitFor(`document.activeElement === $("lb-record")`, 2000));
  await a.clickSel("#lb-record");
  await check("logbookfix: recording paused: saved, the line says so", async () => await a.waitFor(`$("lb-recording").textContent === "Recording paused"`, 3000)
    && await until(() => st.settings.record === false));
  await a.clickSel("#lb-record");
  await check("logbookfix: recording on again", async () => await until(() => st.settings.record === true) && await a.waitFor(`$("lb-recording").textContent === "Recording"`, 3000));
  await a.clickSel("#lb-kills-switch");
  await check("logbookfix: counting kills off: saved, the kills say so, recording stays on", async () => await until(() => st.settings.kills === false && st.settings.record === true)
    && await a.waitFor(`$("lb-kills-state").textContent === "Counting paused" && !$("lb-kills-switch").checked && $("lb-record").checked`, 3000),
  JSON.stringify(st.settings));
  await a.clickSel("#lb-kills-switch");
  await check("logbookfix: counting kills on again", async () => await until(() => st.settings.kills === true) && await a.waitFor(`$("lb-kills-state").textContent === "Counting"`, 3000));
  await a.clickSel("#lb-critters-switch");
  await check("logbookfix: critters off: saved, the kills stay on, the critters say so", async () => await until(() => st.settings.critters === false && st.settings.kills === true)
    && await a.waitFor(`$("lb-critters-state").textContent === "Not counted" && !$("lb-critters-switch").checked && $("lb-kills-switch").checked`, 3000),
  JSON.stringify(st.settings));
  await a.clickSel("#lb-critters-switch");
  await check("logbookfix: critters on again", async () => await until(() => st.settings.critters === true) && await a.waitFor(`$("lb-critters-state").textContent === "Counted apart"`, 3000));
  await a.clickSel("#lb-walk");
  await check("logbookfix: heights, doors and ways off: saved, the rest stays on", async () => await until(() => st.settings.walk === false && st.settings.record === true && st.settings.critters === true));
  await a.clickSel("#lb-walk");
  await check("logbookfix: and on again", async () => await until(() => st.settings.walk === true));
  // Live: a new death on the event stream's `logbook`.
  st.events.unshift({ t: Date.UTC(2026, 11, 6, 20, 30), kind: "death", by: "Live Test Knight", map: "overworld", x: CX, y: CY, region: "Limgrave" });
  await a.eval(`setFilter(LB_KIND_LIST); 0`);
  await a.eval(`fetch("/api/logbook", { cache: "no-store" }).then((r) => r.json()).then((ov) => __lbPush.forEach((f) => f(ov))); 0`);
  await check("logbookfix: live: the new event on top, the count up", async () => await a.waitFor(`document.querySelector("#lb-events .lb-event-row strong")?.textContent === "Died to Live Test Knight"
    && $("lb-stat-deaths").querySelector("strong").textContent === "8" && codexLogbook.logbook.events.length === ${total + 1}`, 5000));
  // Forget: a dialog each, Keep it keeps.
  await a.eval(`$("lb-settings").scrollIntoView({ block: "start" }); 0`);
  await jpeg(a, "logbook-settings.jpg", "Desktop: keep what matters: record, your trail, journey markers and their kinds (Deaths only picked); forget trail, events or the whole logbook");
  await a.clickSel("#lb-forget-journey");
  await check("logbookfix: Forget events asks first (Keep it focused)", async () => await a.waitFor(`$("lb-forget-dialog").open && document.activeElement === $("lb-forget-keep")
    && /timeline events/.test($("lb-forget-title").textContent) && /Test Wayfarer only/.test($("lb-forget-description").textContent)`, 2000));
  await jpeg(a, "logbook-forget.jpg", "Desktop: forgetting asks first, names what goes and what stays; Keep it is focused");
  await a.clickSel("#lb-forget-keep");
  await check("logbookfix: Keep it keeps (nothing asked of the server), focus back", async () => await a.waitFor(`!$("lb-forget-dialog").open && document.activeElement === $("lb-forget-journey")`, 2000)
    && !st.posts.some((p) => p.path === "/api/logbook/forget"));
  await lbConfirmForget(a, "lb-forget-trail");
  await check("logbookfix: Forget trail: asked the server, the trail gone, the journey kept", async () => await a.waitFor(`trailPastLine.getLatLngs().length === 0 && codexLogbook.logbook.events.length === ${total + 1}`, 3000)
    && st.posts.some((p) => p.path === "/api/logbook/forget" && p.body.what === "trail"));
  await lbConfirmForget(a, "lb-forget-journey");
  await check("logbookfix: Forget events: the journey starts here", async () => await a.waitFor(`codexLogbook.logbook.events.length === 0 && /Your story starts here/.test($("lb-tl-empty")?.textContent || "")`, 4000)
    && st.posts.some((p) => p.body.what === "journey"));
  await lbConfirmForget(a, "lb-forget-all");
  await check("logbookfix: Forget all: the totals start again", async () => await a.waitFor(`$("lb-stat-deaths")?.querySelector("strong").textContent === "0"
    && $("lb-stat-play_seconds").querySelector("strong").textContent === "0h 00m" && !$("lb-boss-list")`, 4000) && st.posts.some((p) => p.body.what === "all"));
  await check("logbookfix: Forget all: no kills, a calm note", async () => await a.waitFor(`$("lb-kills-total").textContent === "0" && !$("lb-kill-list")
    && /No enemy defeated yet/.test($("lb-kills").textContent)`, 3000));
  await check("logbookfix: hover help for the button, the layer rows and the view's controls", async () => await a.eval(`["#logbook-open", "#layers-trail", "#layers-journey", "#lb-record",
    "#lb-forget-all", "#lb-kinds-all", "#lb-customize", "#lb-settings-jump", "#logbook-close"]
    .every((s) => { const e = document.querySelector(s); const f = e && codexTips.find(e); return !!f && !!f.text; })`),
  async () => await a.eval(`["#logbook-open", "#layers-trail", "#layers-journey", "#lb-record", "#lb-forget-all", "#lb-kinds-all", "#lb-customize", "#lb-settings-jump", "#logbook-close"]
    .filter((s) => { const e = document.querySelector(s); const f = e && codexTips.find(e); return !(f && f.text); }).join(",")`));
  await a.call("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await a.call("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await check("logbookfix: Escape closes it, focus back on Logbook", async () => await a.waitFor(`$("logbook").hidden && document.activeElement === $("logbook-open")`, 2000));
  await a.close();

  // The phone: one column, Logbook beside the floating Explore.
  const st2 = logbookFixture();
  const b = await logbookPage(`${base}/?zoom=0`, st2);
  await b.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true });
  await b.waitFor(`codexLogbook.logbook.complete`, 8000);
  await sleep(500);
  await check("phone: Logbook as a book in the header beside the status, named for readers", async () => await b.eval(`(() => { const l = $("logbook-open").getBoundingClientRect(),
    s = $("status").getBoundingClientRect(), h = document.querySelector(".app-header").getBoundingClientRect();
    return l.height >= 40 && l.right <= 390 && l.left >= s.right && l.bottom <= h.bottom && $("logbook-open").getAttribute("aria-label") === "Logbook"; })()`));
  await b.clickSel("#logbook-open");
  await b.waitFor(`!$("logbook").hidden`);
  await sleep(400);
  await check("phone: the logbook fits 390 px in one column, nothing sideways", async () => await b.eval(`(() => { const v = $("logbook");
    return document.documentElement.scrollWidth === 390 && v.scrollWidth <= v.clientWidth + 1 && $("lb-totals").getBoundingClientRect().right <= 390
      && $("lb-character").getBoundingClientRect().bottom <= $("lb-totals").getBoundingClientRect().top; })()`),
  async () => await b.eval(`$("logbook").scrollWidth + " / " + $("logbook").clientWidth`));
  await check("phone: the blocks in one column, in their order", async () => await b.eval(`(() => {
    const r = ["character", "totals", "regions", "bosses"].map((id) => $("lb-" + id).getBoundingClientRect());
    return !$("lb-flow").classList.contains("lb-flowing") && r.every((c, i) => !i || (Math.abs(c.left - r[0].left) <= 1 && c.top >= r[i - 1].bottom)); })()`));
  await check("phone: the character card above the name, smaller tiles, within the screen", async () => await b.eval(`(() => {
    const f = $("lb-figure").getBoundingClientRect(), n = $("lb-character-title").getBoundingClientRect(), t = $("lb-fig-right-0").getBoundingClientRect();
    return f.bottom <= n.top && f.left >= 0 && f.right <= 390 && t.width === 50 && t.height === 50; })()`),
  async () => await b.eval(`JSON.stringify([$("lb-figure").getBoundingClientRect(), $("lb-fig-right-0").getBoundingClientRect()])`));
  await check("phone: the kills fit in one column, the total above the kinds", async () => await b.eval(`(() => { const t = $("lb-kills-total").getBoundingClientRect(),
    l = $("lb-kill-list").getBoundingClientRect(), li = [...document.querySelectorAll("#lb-kill-list li")].map((e) => e.getBoundingClientRect());
    return t.bottom <= l.top && l.right <= 390 && li[0].left === li[1].left && li[1].top >= li[0].bottom; })()`));
  await check("phone: the sections bar scrolls on its own", async () => await b.eval(`(() => { const n = $("lb-section-nav"); return n.scrollWidth > n.clientWidth && getComputedStyle(n).overflowX === "auto"; })()`));
  await jpeg(b, "logbook-phone-top.jpg", "Phone, 390 px: the logbook: title and its actions, the sections bar (scrolls sideways), the character, at a glance");
  await b.eval(`$("lb-charts").scrollIntoView({ block: "start" }); 0`);
  await jpeg(b, "logbook-phone-charts.jpg", "Phone: the charts stacked: level, deaths per hour, deaths by region, the heat map");
  await b.eval(`$("lb-kills").scrollIntoView({ block: "start" }); 0`);
  await jpeg(b, "logbook-phone-kills.jpg", "Phone: the kills: the total, then the kinds in one column");
  await b.eval(`$("lb-timeline").scrollIntoView({ block: "start" }); 0`);
  await jpeg(b, "logbook-phone-timeline.jpg", "Phone: the journey: kind chips, each event with time and icon, Show on map under its text");
  await check("phone: chips and map buttons are big enough to tap", async () => await b.eval(`[...document.querySelectorAll(".lb-kind-chip")].every((e) => e.getBoundingClientRect().height >= 44)
    && [...document.querySelectorAll(".lb-map-link")].slice(0, 5).every((e) => e.getBoundingClientRect().height >= 40)`));
  await b.eval(`$("lb-settings").scrollIntoView({ block: "start" }); 0`);
  await jpeg(b, "logbook-phone-settings.jpg", "Phone: the settings and the forget actions in one column");
  await b.clickSel("#logbook-close");
  await b.eval(`map.invalidateSize(); followBox.checked = false; map.setView(ll(${CX + 60}, ${CY - 40}), 0, { animate: false }); 0`);
  await sleep(400);
  await check("phone: back on the map, the journey markers there", async () => await b.waitFor(`$("logbook").hidden && document.querySelectorAll(".journey-marker").length > 0`, 3000));
  await jpeg(b, "logbook-phone-map.jpg", "Phone: the map with your trail and the journey markers; the Logbook book in the header");
  await b.close();
  await lbSplit(jpeg);
  await lbWindow(jpeg);
}

// The preview's own logbook (logbook): the real recorder behind the
// server (PREVIEW_LOGBOOK=1, a made-up history), a live death through
// PREVIEW_DEATHS_FILE (`dataDir`), settings and forget on the server.
async function logbookPhase() {
  const jpeg = logbookShots();
  const deathsFile = dataDir;
  const a = await openPage(`${base}/?zoom=0`);
  await a.eval(`["wayfarers-codex.logbook-kinds", "wayfarers-codex.journey-kinds", "wayfarers-codex.logbook-hidden"].forEach((k) => localStorage.removeItem(k)); 0`);
  const server = () => a.eval(`fetch("/api/logbook", { cache: "no-store" }).then((r) => r.json())`);
  const serverEvents = () => a.eval(`fetch("/api/logbook/events?limit=1000", { cache: "no-store" }).then((r) => r.json())`);
  await check("logbook: the preview keeps a logbook with a character", async () => await a.waitFor(`codexLogbook.active() && codexLogbook.logbook.complete`, 10000),
    async () => await a.eval(`codexLogbook.logbook.state`));
  let ov = await server();
  const evs = (await serverEvents()).events;
  check("logbook: the made-up history came through the recorder", evs.length >= 20 && new Set(evs.map((e) => e.kind)).size >= 8
    && (ov.series.level || []).length >= 2, `${evs.length} events, kinds ${[...new Set(evs.map((e) => e.kind))].join(",")}`);
  await a.clickSel("#logbook-open");
  await a.waitFor(`!$("logbook").hidden`);
  await sleep(500);
  const fmt = (v) => (v == null ? "—" : Math.round(v).toLocaleString("en-GB"));
  await check("logbook: the page shows the server's character and totals", async () => (await lbText(a, "#lb-character-title")) === ov.character.name
    && (await lbText(a, "#lb-level")) === fmt(ov.character.level) && (await lbText(a, "#lb-stat-deaths strong")) === fmt(ov.totals.deaths)
    && (await lbText(a, "#lb-walked strong")) === `${(ov.totals.walked_m / 1000).toFixed(1)} km`,
  async () => `${await lbText(a, "#lb-character-title")} / ${ov.character.name}, deaths ${await lbText(a, "#lb-stat-deaths strong")} / ${ov.totals.deaths}`);
  let names = await a.eval(`[...document.querySelectorAll("#lb-gear .lb-item-name")].map((e) => e.textContent)`);
  await check("logbook: the equipment's names from the server", async () => { names = await a.eval(`[...document.querySelectorAll("#lb-gear .lb-item-name")].map((e) => e.textContent)`); return Object.values(ov.character.equipment_names || {}).every((n) => names.includes(n)) && names.length >= 4; },
    () => names.join("|"));
  // The character card: the game's single icon at full size where the game
  // gives one (the longsword), else the sheet's.
  await check("logbook: the card shows the preview's gear, the game's icon at full size, both weapons held",
    async () => await a.waitFor(`(() => { const i = $("lb-fig-right-0")?.querySelector("img.lb-slot-icon");
      return !!i && i.getAttribute("src") === "/api/icon?id=700" && i.complete && i.naturalWidth > 0 && $("lb-fig-right-0").classList.contains("held")
        && $("lb-fig-left-0").classList.contains("held") && $("lb-fig-head").tagName === "BUTTON" && !!$("lb-fig-head").querySelector(".item-icon")
        && !$("lb-fig-left-0").querySelector("img.lb-slot-icon") && !!$("lb-fig-left-0").querySelector(".item-icon"); })()`, 8000),
    async () => await a.eval(`$("lb-figure")?.innerHTML.slice(0, 500)`));
  // The equipment's icons (equipment_icons) and the game's details (stage 36).
  await a.clickSel("#lb-equipment > summary");
  await check("logbook: each equipped item's chip has its icon", async () => await a.waitFor(`document.querySelectorAll("#lb-gear .lb-item-chip").length === 4
    && [...document.querySelectorAll("#lb-gear .lb-item-chip")].every((c) => !!c.querySelector(".item-icon"))`, 5000));
  await a.clickSel('.lb-item-chip[data-item="2:2000000"]');
  await check("logbook: a chip opens the game's details of the item (asked by type and id)", async () => await a.waitFor(`$("lb-item-dialog").open
    && $("lb-item-title")?.textContent === "Preview Longsword" && /121/.test($("lb-item-body").textContent)
    && /made up for the logbook's test/.test($("lb-item-body").textContent)`, 5000), async () => await a.eval(`$("lb-item-body").textContent.slice(0, 160)`));
  await jpeg(a, "logbook-preview-item.jpg", "Desktop: an equipped item's details from the game (stage 36's lookup), over the logbook");
  await a.clickSel("#lb-item-back");
  await a.clickSel('.lb-item-chip[data-item="2:31000000"]');
  await check("logbook: an item the game does not know: its name, no numbers", async () => await a.waitFor(`$("lb-item-dialog").open && !!$("lb-item-none")
    && $("lb-item-title")?.textContent === "Preview Shield"`, 5000));
  await a.clickSel("#lb-item-back");
  // (The preview's player goes on meanwhile: the server's list of now.)
  await check("logbook: the timeline holds the server's events (newest first)", async () => {
    const list = (await serverEvents()).events;
    return (await a.eval(`document.querySelectorAll("#lb-events .lb-event-row").length`)) === Math.min(50, list.length)
      && (await a.eval(`document.querySelector("#lb-events .lb-event-row").dataset.key.split("|")[0]`)) === String(list[0].t);
  });
  // Finding 62: an overview that only has more metres asks for no events;
  // one with another count, or without the count (an older server), does.
  const eventsAsked = (change) => a.eval(`(async () => {
    await lbEventsBusy;
    const orig = window.fetch;
    let asked = 0;
    window.fetch = (u, i) => { if (String(u).includes("/api/logbook/events")) asked++; return orig(u, i); };
    const ov = JSON.parse(JSON.stringify(logbook.overview));
    ${change}
    setOverview(ov);
    await lbEventsBusy;
    window.fetch = orig;
    return asked;
  })()`);
  await check("logbook: more metres alone ask for no events", async () => (await eventsAsked(`ov.totals.walked_m += 1; ov.totals.play_seconds += 1;`)) === 0);
  await check("logbook: another event count asks for the events", async () => (await eventsAsked(`ov.events_count += 1;`)) >= 1);
  await check("logbook: an overview without the count asks as before", async () => (await eventsAsked(`delete ov.events_count; delete ov.events_newest;`)) >= 1);
  // The server tells a change of only time and metres every 10 s: in 12 s
  // of the preview's walk, a few overviews, not twelve.
  await check("logbook: a walk alone sends few overviews", async () => await a.eval(`(async () => {
    let n = 0;
    hooks.logbook.push(() => { n++; });
    await new Promise((r) => setTimeout(r, 12000));
    return n <= 4;
  })()`));
  await check("logbook: bosses and regions from the server", async () => (await a.eval(`document.querySelectorAll("#lb-boss-list li").length`)) === ov.bosses.length
    && (await a.eval(`document.querySelectorAll("#lb-regions-table tbody tr").length`)) === Math.min(8, ov.regions.length));
  // Finding 63: a live update does not build the timeline's rows again, and
  // the rows an event asked for go when the logbook is closed.
  await check("logbook: a live update leaves the timeline alone", async () => await a.eval(`(async () => {
    await lbEventsBusy;
    const orig = lbModel.timeline;
    let n = 0;
    lbModel.timeline = function () { n++; return orig.apply(this, arguments); };
    const ov = JSON.parse(JSON.stringify(logbook.overview));
    ov.totals.walked_m += 1;
    setOverview(ov);
    lbModel.timeline = orig;
    return n === 0 && document.querySelectorAll("#lb-events .lb-event-row").length > 0;
  })()`));
  await a.eval(`logbook.shown = 120; 0`);
  await a.clickSel("#logbook-close");
  await check("logbook: closed, the timeline is back to 50 rows", async () => await a.eval(`logbook.shown === 50`));
  await a.clickSel("#logbook-open");
  await a.waitFor(`!$("logbook").hidden`);
  await check("logbook: reopened, the timeline is drawn", async () => await a.waitFor(`document.querySelectorAll("#lb-events .lb-event-row").length > 0`, 5000));
  await check("logbook: the kills from the recorder (the preview's made-up kinds)", async () => ov.totals.kills === 26 && ov.kills.length === 3
    && (await lbText(a, "#lb-kills-total")) === fmt(ov.totals.kills) && (await a.eval(`document.querySelectorAll("#lb-kill-list li").length`)) === ov.kills.length
    && (await lbText(a, "#lb-kill-list li .lb-kill-count")) === fmt(ov.kills[0].count) && (await lbText(a, "#lb-kill-list li .lb-kill-name small")) === ov.kills[0].model
    && ov.regions.reduce((n, r) => n + (r.kills || 0), 0) === ov.totals.kills,
  `${ov.totals.kills} kills, ${JSON.stringify(ov.kills.map((k) => [k.name, k.model, k.count]))}`);
  await jpeg(a, "logbook-preview-top.jpg", "Desktop, 1280 px: the logbook with the preview's own recorded history (the real recorder, made-up names)");
  // Finding 65: a trail answer that comes after the trail was forgotten (or
  // the character changed) does not bring the old trail back.
  await check("logbook: a late trail answer does not bring a forgotten trail back", async () => await a.eval(`(async () => {
    while (Object.keys(lbTrailBusy).length) await new Promise((r) => setTimeout(r, 50));
    const saved = logbook.trail;
    const orig = window.fetch;
    let release;
    const gate = new Promise((r) => { release = r; });
    window.fetch = async (u, i) => {
      if (!String(u).includes("/api/logbook/trail")) return orig(u, i);
      await gate;
      return new Response(JSON.stringify({ map: shownMap, pieces: [[[1, 10, 10], [2, 11, 11]]] }), { headers: { "content-type": "application/json" } });
    };
    logbook.trail = {};
    const p = loadTrail(true);
    window.fetch = orig;
    logbook.trail = {}; // forgotten while the request is under way
    const forgotten = logbook.trail;
    release();
    await p;
    const ok = Object.keys(forgotten).length === 0;
    logbook.trail = saved;
    return ok;
  })()`));
  // The trail's past on each map.
  const trailOf = (m) => a.eval(`fetch("/api/logbook/trail?map=${m}", { cache: "no-store" }).then((r) => r.json())`);
  const tr = await trailOf("overworld");
  await a.clickSel("#logbook-close");
  await check("logbook: the trail's past from the server on the map", async () => tr.pieces.length > 0 && await a.waitFor(`trailPastLine.getLatLngs().length > 0 && map.hasLayer(trailPastLine)`, 5000),
    `${tr.pieces.length} pieces`);
  // The walk record: the height on the trail, doors and lifts, the ways.
  await a.eval(`map.setView(ll(4094, 8580), 1, { animate: false }); 0`);
  await a.eval(`(() => { const p = map.latLngToContainerPoint(ll(4090, 8560)); const r = $("map").getBoundingClientRect();
    $("map").dispatchEvent(new MouseEvent("mousemove", { bubbles: true, clientX: r.left + p.x, clientY: r.top + p.y })); })()`);
  await check("logbook: the height where the pointer is on the trail", async () => await a.waitFor(`/^Height 100 m · /.test(document.querySelector(".walk-tip")?.textContent || "")`, 4000),
    async () => await a.eval(`fetch("/api/logbook/walk?map=overworld&x=4090&y=8560&r=8").then((r) => r.text())`));
  await check("logbook: suggested ways are off at first", async () => await a.eval(`!$("layers-ways").checked && !$("layers-ways").closest("label").hidden && !map.hasLayer(codexWalkRecord.layer)`));
  await a.eval(`$("layers-ways").click(); 0`);
  await check("logbook: the suggested ways on the map", async () => await a.waitFor(`codexWalkRecord.layer.getLayers().length >= 1 && map.hasLayer(codexWalkRecord.layer)`, 4000));
  await a.eval(`$("layers-ways").click(); 0`);
  await check("logbook: and off again", async () => await a.eval(`!map.hasLayer(codexWalkRecord.layer) && codexWalkRecord.layer.getLayers().length === 0`));
  await lbOpen(a);
  await check("logbook: the door and the lift in the timeline", async () => await a.waitFor(`(() => { const t = [...document.querySelectorAll("#lb-events .lb-event-row strong")].map((e) => e.textContent);
    return t.includes("Opened a door") && t.some((x) => /^Rode a lift (up|down)$/.test(x)); })()`, 4000),
  async () => await a.eval(`[...document.querySelectorAll("#lb-events .lb-event-row strong")].map((e) => e.textContent).join("|")`));
  await a.clickSel("#lb-settings-jump");
  await a.clickSel("#lb-share-walk");
  await check("logbook: Share a walk says what is in the file", async () => await a.waitFor(`$("walk-share").open && /km walked in/.test($("walk-share-sum").textContent)
    && /1 door opened · 1 lift ride/.test($("walk-share-sum").textContent) && !$("walk-share-save").disabled && $("walk-share-form").hidden`, 5000),
  async () => await a.eval(`$("walk-share-sum").textContent + " / " + $("walk-share-state").textContent`));
  await check("logbook: the file has no name in it", async () => !(await a.eval(`$("walk-share-text").textContent`)).includes(ov.character.name));
  await jpeg(a, "logbook-share.jpg", "Desktop: Share a walk: how much, what the file holds, saved by the player, nothing sent");
  await a.clickSel("#walk-share-save");
  await check("logbook: saved, then the form opens with the version", async () => await a.waitFor(`/^Saved: .*wayfarers-codex-walk-\\d+\\.json$/.test($("walk-share-state").textContent)
    && !$("walk-share-form").hidden && /template=walk\\.yml&version=\\d/.test($("walk-share-form").href)`, 5000), async () => await a.eval(`$("walk-share-state").textContent + $("walk-share-form").href`));
  await a.clickSel("#walk-share-close");
  await a.eval(`$("logbook-close").click(); 0`);
  // A live death: the event stream brings it.
  const before = ov.totals.deaths;
  const lastDeath = Math.max(0, ...(await serverEvents()).events.filter((e) => e.kind === "death").map((e) => e.t));
  writeFileSync(deathsFile, `${(Number(readFileSync(deathsFile, "utf8").trim()) || 0) + 1}\n`);
  await lbOpen(a);
  await check("logbook: a live death comes on the event stream", async () => await a.waitFor(`$("lb-stat-deaths")?.querySelector("strong").textContent === "${fmt(before + 1)}"
    && (() => { const i = codexLogbook.logbook.events.findIndex((e) => e.kind === "death"); // (the walk goes on: perhaps not the newest)
      return i >= 0 && codexLogbook.logbook.events[i].t > ${lastDeath}
        && document.querySelectorAll("#lb-events .lb-event-row")[i]?.classList.contains("lb-ev-death"); })()`, 15000),
  async () => await lbText(a, "#lb-stat-deaths strong"));
  // Scrolled to the bottom, a new overview (the game sends one each second)
  // keeps the reader there: the page used to jump up to the middle. (New
  // events are listed far above: what is seen stays where it is.)
  await a.eval(`$("logbook").scrollTop = $("logbook").scrollHeight; 0`);
  await sleep(300);
  const sc0 = await a.eval(`(() => { const v = $("logbook"); const at = v.scrollTop, seen = $("lb-forget-all").getBoundingClientRect().top;
    hooks.logbook.forEach((f) => f(codexLogbook.logbook.overview)); return { at, seen, now: $("lb-forget-all").getBoundingClientRect().top }; })()`);
  await sleep(1500);
  let sc1 = await a.eval(`$("lb-forget-all").getBoundingClientRect().top`);
  await check("logbook: at the bottom, a new overview keeps the scroll", async () => { sc1 = await a.eval(`$("lb-forget-all").getBoundingClientRect().top`); return sc0.at > 500 && Math.abs(sc0.now - sc0.seen) <= 2 && Math.abs(sc1 - sc0.seen) <= 2; },
    () => JSON.stringify({ ...sc0, sc1 }));
  // Pointing at something with a tooltip: a live overview leaves it be.
  const push = () => a.eval(`hooks.logbook.forEach((f) => f(codexLogbook.logbook.overview)); 0`);
  await a.eval(`$("lb-equipment").open = true; document.querySelector("#lb-gear .lb-item-chip").scrollIntoView({ block: "center" }); 0`);
  await sleep(300);
  const chipAt = await a.eval(`(() => { const c = document.querySelector("#lb-gear .lb-item-chip"); window.__chip = c;
    const r = c.getBoundingClientRect(); return { x: Math.round(r.left + r.width / 2), y: Math.round(r.top + r.height / 2) }; })()`);
  await a.mouse("mouseMoved", chipAt.x, chipAt.y);
  await sleep(200);
  await push();
  await sleep(300);
  await check("logbook: pointing at a chip, a live overview keeps the chip (the same node, under the pointer)",
    async () => await a.eval(`document.querySelector("#lb-gear .lb-item-chip") === __chip && __chip.matches(":hover")`));
  const plain = await a.eval(`(() => { const r = $("lb-character-title").getBoundingClientRect(); return { x: Math.round(r.left + 2), y: Math.round(r.top + r.height / 2) }; })()`);
  // A fold the reader opened stays open through live overviews.
  await a.eval(`(() => { const d = document.querySelector("#lb-charts details.lb-values"); d.open = true; d.scrollIntoView({ block: "center" }); })()`);
  await a.mouse("mouseMoved", plain.x, plain.y);
  await sleep(200);
  await push();
  await sleep(300);
  await check("logbook: an opened \"Read values\" fold stays open through a live overview",
    async () => await a.eval(`!!document.querySelector("#lb-charts details.lb-values[open]")`));
  // Show on map from the newest event with a place.
  await a.eval(`document.querySelector("#lb-events .lb-map-link").scrollIntoView({ block: "center" }); 0`);
  await a.clickSel("#lb-events .lb-map-link");
  await check("logbook: Show on map from a recorded event", async () => await a.waitFor(`$("logbook").hidden && !!document.querySelector(".lb-popup")`, 3000));
  await a.clickSel(".lb-pop-open");
  await a.waitFor(`!$("logbook").hidden`);
  // Settings on the server.
  await a.clickSel("#logbook-close");
  await inLayers(a, "#layers-journey");
  await check("logbook: Journey off in the layers box: saved on the server", async () => await (async () => {
    for (let i = 0; i < 30; i++) { if ((await server()).settings.journey === false) return true; await sleep(100); } return false; })());
  await inLayers(a, "#layers-journey");
  await lbOpen(a);
  await a.eval(`$("lb-settings").scrollIntoView({ block: "start" }); 0`);
  await a.clickSel("#lb-record");
  await check("logbook: recording paused on the server", async () => await (async () => {
    for (let i = 0; i < 30; i++) { if ((await server()).settings.record === false) return true; await sleep(100); } return false; })()
    && await a.waitFor(`$("lb-recording").textContent === "Recording paused"`, 3000));
  // On the element itself: the view above grows as the preview records, and
  // a click at a place read a moment before can miss the switch.
  await a.eval(`$("lb-record").click(); 0`);
  const on = await (async () => {
    for (let i = 0; i < 30; i++) { const s = (await server()).settings; if (s.record && s.journey) return true; await sleep(100); } return false; })();
  check("logbook: recording on again", on, on ? "" : JSON.stringify((await server()).settings));
  // Forget, through the dialogs, on the server.
  // (The preview walks on and records: only points after the forget stay.)
  const forgotAt = await a.eval("Date.now()") - 2000;
  const oldPoints = tr.pieces.flat().length;
  await lbConfirmForget(a, "lb-forget-trail");
  const after = (await trailOf("overworld")).pieces.flat();
  await check("logbook: Forget trail: the server's trail starts again, the past off the map", async () => after.every((pt) => pt[0] >= forgotAt)
    && await a.waitFor(`trailPastLine.getLatLngs().flat().length < ${Math.max(2, oldPoints)}`, 3000), `${after.length} points after, ${oldPoints} before`);
  await lbConfirmForget(a, "lb-forget-journey");
  await check("logbook: Forget events: the server's events are gone", async () => await a.waitFor(`codexLogbook.logbook.events.length === 0`, 4000)
    && (await serverEvents()).events.length === 0);
  await lbConfirmForget(a, "lb-forget-all");
  ov = await server();
  await check("logbook: Forget all: the recorded totals start again", async () => ov.totals.deaths === 0 && await a.waitFor(`$("lb-stat-deaths")?.querySelector("strong").textContent === "0"`, 4000),
    `deaths ${ov.totals.deaths}`);
  await a.close();
}

// The small dungeons' floor plans (stage 42), with the made-up plan of
// the preview's made-up cave (m31_07, codex-map's plan-sample: floor 1 a
// passage at 60 m, floor 2 a room 20 m under its east half), two items
// and a grace inside it, and one item without a spot inside. `dataDir`
// is the preview's place file. From outside, the cave's popup opens its
// plan; walking in shows it with the dot, the floor follows the player;
// a floor picked by hand stays; walking out goes back to the land.
async function dungeonsPhase() {
  const goTo = (place) => writeFileSync(dataDir, `${place}\n`);
  goTo("overworld");
  const a = await openPage(`${base}/?zoom=1`);
  await a.eval(`window.testErrors = []; addEventListener("error", (e) => testErrors.push(String(e.message))); 0`);
  const ready = await a.waitFor(`codexDungeon.has("m31_07") && !!items.file && !!codexPlaces.places.file && !!latest`, 15000);
  check("dungeons: the plans are there", ready, JSON.stringify(await a.eval("codexDungeon.dg.status")));
  await check("dungeons: on the land no plan", async () => !(await a.eval("!!codexDungeon.shown()")) && !(await visible(a, "#dungeon-bar")));
  // From outside: the cave's mark on the items layer, its popup, its plan.
  await a.eval(`followBox.checked = false; map.setView(ll(3640, 7248), 1, { animate: false }); 0`);
  await sleep(400);
  const mark = await a.eval(`(() => { let m = null; itemLayer.eachLayer((l) => {
    if (l.getElement && l.getElement()?.classList.contains("item-dungeon")) m = l; });
    if (m) m.fire("click"); return !!m; })()`);
  const offered = await a.waitFor(`!!document.querySelector(".leaflet-popup .dungeon-open-link")`, 3000);
  check("dungeons: the cave's popup offers its map", mark && offered, await text(a, ".leaflet-popup"));
  await a.clickSel(".leaflet-popup .dungeon-open-link");
  const opened = await a.waitFor(`codexDungeon.shown()?.id === "m31_07" && $("map").classList.contains("dungeon-open")
    && !$("dungeon-bar").hidden && !!document.querySelector(".leaflet-dungeon-pane img.dungeon-floor")`, 5000);
  check("dungeons: opened from outside, the plan and its bar", opened, await text(a, "#dungeon-bar"));
  await check("dungeons: ... its name, floor 1 of 2, no dot (the player is outside)", async () => (await text(a, "#dungeon-name")) === "Test Hollow"
    && (await text(a, "#dungeon-floor-label")) === "Floor 1 of 2" && !(await a.eval("map.hasLayer(marker)")),
    async () => `${await text(a, "#dungeon-name")} | ${await text(a, "#dungeon-floor-label")}`);
  const imgOk = await a.waitFor(`(() => { const i = document.querySelector(".leaflet-dungeon-pane img.dungeon-floor"); return i.complete && i.naturalWidth > 100; })()`, 5000);
  // Drawn where the plan lies (3630..3770 × 7226..7274), over the plain
  // background, not hidden.
  let pic = await a.eval(`(() => { const i = document.querySelector(".leaflet-dungeon-pane img.dungeon-floor");
    const r = i.getBoundingClientRect(), m = $("map").getBoundingClientRect();
    const tl = map.containerPointToLatLng([r.left - m.left, r.top - m.top]), br = map.containerPointToLatLng([r.right - m.left, r.bottom - m.top]);
    const cs = getComputedStyle(i);
    const hit = document.elementsFromPoint((r.left + r.right) / 2, (r.top + r.bottom) / 2).map((e) => e.tagName + "." + String(e.className.baseVal ?? e.className).split(" ")[0]);
    return { box: [tl.lng, -tl.lat, br.lng, -br.lat].map(Math.round), last: i.parentElement.lastElementChild === i,
      shown: cs.display !== "none" && cs.visibility !== "hidden" && Number(cs.opacity) > 0.5, hit: hit.slice(0, 4) }; })()`);
  await check("dungeons: the floor's picture loads, drawn where the plan lies", async () => { pic = await a.eval(`(() => { const i = document.querySelector(".leaflet-dungeon-pane img.dungeon-floor");
    const r = i.getBoundingClientRect(), m = $("map").getBoundingClientRect();
    const tl = map.containerPointToLatLng([r.left - m.left, r.top - m.top]), br = map.containerPointToLatLng([r.right - m.left, r.bottom - m.top]);
    const cs = getComputedStyle(i);
    const hit = document.elementsFromPoint((r.left + r.right) / 2, (r.top + r.bottom) / 2).map((e) => e.tagName + "." + String(e.className.baseVal ?? e.className).split(" ")[0]);
    return { box: [tl.lng, -tl.lat, br.lng, -br.lat].map(Math.round), last: i.parentElement.lastElementChild === i,
      shown: cs.display !== "none" && cs.visibility !== "hidden" && Number(cs.opacity) > 0.5, hit: hit.slice(0, 4) }; })()`); return imgOk && pic.shown && pic.last
    && Math.abs(pic.box[0] - 3630) < 3 && Math.abs(pic.box[1] - 7226) < 3 && Math.abs(pic.box[2] - 3770) < 3 && Math.abs(pic.box[3] - 7274) < 3; },
    () => JSON.stringify(pic));
  const counts = () => a.eval(`({ items: (() => { let n = 0; itemLayer.eachLayer(() => n++); return n; })(),
    places: (() => { let n = 0; codexPlaces.layer.eachLayer(() => n++); return n; })(),
    links: document.querySelectorAll(".leaflet-dungeonMarks-pane .dungeon-link").length,
    fog: document.querySelectorAll(".leaflet-dungeonMarks-pane .dungeon-fog").length,
    entrance: document.querySelectorAll(".leaflet-dungeonMarks-pane .dungeon-entrance").length })`);
  let c = await counts();
  await check("dungeons: floor 1 shows its item, the way down, the drop, the fog wall, the way in; nothing of the land", async () => { c = await counts(); return c.items === 1 && c.places === 0
    && c.links === 2 && c.fog === 1 && c.entrance === 1; }, () => JSON.stringify(c));
  let dropTitle = await a.eval(`[...document.querySelectorAll(".leaflet-dungeonMarks-pane .dungeon-drop")].map((e) => e.title).join("|")`);
  await check("dungeons: a way listed by hand names what it uses", async () => { dropTitle = await a.eval(`[...document.querySelectorAll(".leaflet-dungeonMarks-pane .dungeon-drop")].map((e) => e.title).join("|")`); return dropTitle === "Drop to floor 2: through the grate (one way)"; }, () => dropTitle);
  // The logbook draws the walked trail again with every new stretch of it.
  const trailOver = await a.eval(`(() => { setTrailShown(true); return map.hasLayer(trail) || map.hasLayer(trailPastLine); })()`);
  check("dungeons: the walked trail stays off the plan", trailOver === false);
  // A message over the map stands under the bar, whose buttons stay in reach.
  await a.eval(`setNotice("game", ["A message", "for this check"]); 0`);
  await check("dungeons: a message stands under the bar", async () => a.eval(`(() => { const n = $("notice").getBoundingClientRect(), b = $("dungeon-bar").getBoundingClientRect();
    return !$("notice").hidden && n.top >= b.bottom; })()`));
  await a.eval(`setNotice("game", null); 0`);
  // Stage 53: the bar's Add all offers the whole dungeon, not just the floor shown.
  await a.clickSel("#dungeon-add-all");
  await a.waitFor(`!$("select-box").hidden`, 3000);
  let addAll = `${await text(a, "#select-title")} | ${await text(a, "#select-box .select-summary")}`;
  await check("dungeons: the bar's Add all offers all of the dungeon", async () => { addAll = `${await text(a, "#select-title")} | ${await text(a, "#select-box .select-summary")}`; return /^Add all: Test Hollow \| \d+ items?, 1 Site of Grace/.test(addAll); }, () => addAll);
  await a.clickSel("#select-box .select-cancel");
  await a.clickSel("#dungeon-close");
  await check("dungeons: Land map closes it", async () => await a.waitFor(`!codexDungeon.shown() && $("dungeon-bar").hidden && !$("map").classList.contains("dungeon-open")`, 3000));

  // Walking in: the plan opens by itself, with the dot where the player is.
  await a.eval(`followBox.checked = true; 0`);
  goTo("cave");
  const inside = await a.waitFor(`codexDungeon.shown()?.id === "m31_07" && codexDungeon.playerAt()?.floor === 0 && map.hasLayer(marker)`, 8000);
  let dot = await a.eval(`(() => { const p = marker.getLatLng(); return [p.lng, -p.lat]; })()`);
  await check("dungeons: inside, the plan shows with the dot where the player is", async () => { dot = await a.eval(`(() => { const p = marker.getLatLng(); return [p.lng, -p.lat]; })()`); return inside && Math.hypot(dot[0] - 3700, dot[1] - 7248) < 3; }, () => JSON.stringify(dot));
  await check("dungeons: ... on floor 1, and no small drawing of the path", async () => (await text(a, "#dungeon-floor-label")) === "Floor 1 of 2"
    && !(await visible(a, "#inside-map")) && (await a.eval(`document.querySelectorAll("#dungeon-floor-list .dungeon-floor-btn.here").length`)) === 1);
  // The picture of the floor loaded and faded in before a screenshot.
  const pictureIn = async () => {
    await a.waitFor(`(() => { const i = document.querySelector(".leaflet-dungeon-pane img.dungeon-floor"); return !!i && i.complete && i.naturalWidth > 0; })()`, 5000);
    await sleep(600);
  };
  await pictureIn();
  await shot(a, "page-dungeon-floor1.png");
  // Down the ramp: the floor follows.
  goTo("cave-low");
  const low = await a.waitFor(`codexDungeon.shown()?.floor === 1 && codexDungeon.playerAt()?.floor === 1`, 8000);
  await sleep(300);
  c = await counts();
  await check("dungeons: 20 m lower the floor follows to floor 2", async () => low && (await text(a, "#dungeon-floor-label")) === "Floor 2 of 2", async () => await text(a, "#dungeon-floor-label"));
  check("dungeons: floor 2 shows its item and the grace, the way up", c.items === 1 && c.places === 1 && c.links === 1 && c.fog === 0 && c.entrance === 0, JSON.stringify(c));
  await pictureIn();
  await shot(a, "page-dungeon-floor2.png");
  // On a phone: the bar fits beside the map's controls, its buttons big
  // enough to tap.
  await a.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  await sleep(800);
  let fit = await a.eval(`(() => { const b = $("dungeon-bar").getBoundingClientRect(), m = $("map").getBoundingClientRect();
    const btn = document.querySelector(".dungeon-floor-btn").getBoundingClientRect();
    return { inside: b.left >= m.left && b.right <= m.right && b.top >= m.top, w: Math.round(b.width), h: Math.round(b.height), tap: Math.round(Math.min(btn.width, btn.height)) }; })()`);
  await check("dungeons: on a phone the bar fits the map, its floor buttons can be tapped", async () => { fit = await a.eval(`(() => { const b = $("dungeon-bar").getBoundingClientRect(), m = $("map").getBoundingClientRect();
    const btn = document.querySelector(".dungeon-floor-btn").getBoundingClientRect();
    return { inside: b.left >= m.left && b.right <= m.right && b.top >= m.top, w: Math.round(b.width), h: Math.round(b.height), tap: Math.round(Math.min(btn.width, btn.height)) }; })()`); return fit.inside && fit.tap >= 32 && fit.h <= 60; }, () => JSON.stringify(fit));
  await shot(a, "phone-dungeon.png");
  await a.call("Emulation.setDeviceMetricsOverride", { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
  await sleep(500);
  // A floor picked by hand stays, the dot pale; "Your floor" goes back.
  await a.clickSel("#dungeon-floor-list .dungeon-floor-btn:first-child");
  await sleep(1500);
  await check("dungeons: a floor picked by hand stays, the dot pale", async () => (await a.eval("codexDungeon.shown().floor")) === 0
    && (await a.eval("marker.options.fillOpacity")) < 1 && !(await a.eval(`$("dungeon-follow").hidden`)));
  await a.clickSel("#dungeon-follow");
  await check("dungeons: Your floor goes back to the player's", async () => await a.waitFor(`codexDungeon.shown().floor === 1 && $("dungeon-follow").hidden`, 3000));
  // Another map's tab closes the plan; it stays closed while the player
  // is still inside (no switching back by itself).
  await a.eval(`followBox.checked = false; 0`);
  await a.clickSel("#maptab-underground");
  const tabbed = await a.waitFor(`!codexDungeon.shown() && shownMap === "underground"`, 3000);
  await sleep(1500);
  await check("dungeons: another map's tab closes the plan, and it stays closed", async () => tabbed && !(await a.eval("!!codexDungeon.shown()"))
    && (await a.eval("shownMap")) === "underground");
  await a.clickSel("#maptab-overworld");
  await a.eval(`followBox.checked = true; 0`);
  await sleep(500);
  // Walking out: back to the land.
  goTo("overworld");
  const out = await a.waitFor(`!codexDungeon.shown() && $("dungeon-bar").hidden && !$("map").classList.contains("dungeon-open")`, 8000);
  await sleep(500);
  await check("dungeons: walking out goes back to the land map", async () => out && (await a.eval(`(() => { let n = 0; itemLayer.eachLayer(() => n++); return n; })()`)) > 0);
  await check("dungeons: no errors on the page", async () => (await a.eval("testErrors.length")) === 0, async () => await a.eval("testErrors.join(' | ')"));
  await a.close();
}

// Any item's details (stage 36): reward chips of items the item list
// does not name, their icon and details from the made-up game of
// page-test.sh (`dataDir`: its folder, with `asked.txt`), and items the
// details file knows not asked about.
async function lookupPhase() {
  const asked = () => { try { return readFileSync(join(dataDir, "asked.txt"), "utf8").split("\n").filter(Boolean); } catch { return []; } };
  const a = await openPage(`${base}/?zoom=1&tab=quests&spoiler=0`);
  await a.waitFor(`!!codexQuests.quests.file && codexQuests.quests.known && !!items.file && !!items.icons && !!codexDetails.details.file`);
  await a.eval(`followBox.checked = false; $("items-show").checked && $("items-show").click(); map.setView(ll(${CX}, ${CY}), 1, { animate: false });
    window.testErrors = []; addEventListener("error", (e) => testErrors.push(String(e.message))); 0`);
  await sleep(500);
  const wolf = `.quest-line[data-quest="wolf"]`;
  const chipSel = (flag) => `${wolf} .quest-reward[data-flag="${flag}"]`;
  await check("lookup: the rewards of items the list does not name have chips", async () => !!(await a.eval(`!!document.querySelector('${chipSel(9311)}') && !!document.querySelector('${chipSel(9312)}')`)));
  const iconOk = await a.waitFor(`(() => { const i = document.querySelector('${chipSel(9311)} img.item-icon.single'); return !!i && i.complete && i.naturalWidth === 16; })()`, 5000);
  await check("lookup: a chip's icon not on the sheets comes from /api/icon", async () => iconOk
    && (await a.eval(`document.querySelector('${chipSel(9311)} img.item-icon').getAttribute("src")`)) === "/api/icon?id=10040",
    async () => await a.eval(`document.querySelector('${chipSel(9311)}')?.innerHTML`));
  await check("lookup: an icon the game does not have leaves no broken picture",
    async () => await a.waitFor(`!document.querySelector('${chipSel(9312)} img')`, 5000), async () => await a.eval(`document.querySelector('${chipSel(9312)}')?.innerHTML`));
  // A click: the details, asked of the game.
  await a.clickSel(chipSel(9311));
  const got = await a.waitFor(`!!document.querySelector(".item-popup .facts-weapon")`, 5000);
  let pop = got ? await text(a, ".item-popup") : "no facts";
  await check("lookup: a chip for an item not in the list opens its details from the game", async () => { pop = got ? await text(a, ".item-popup") : "no facts"; return got
    && pop.includes("158") && pop.includes("Heavy") && pop.includes("+10") && pop.includes("Test Square"); }, () => pop);
  check("lookup: ... with the game's texts", pop.includes("A sword made heavy for the test") && pop.includes("A made-up sword, upgraded ten times."), pop);
  await check("lookup: ... and its type beside the category", async () => (await text(a, ".item-popup .item-type")) === "Test Straight Sword");
  await check("lookup: ... and nothing left waiting", async () => !(await a.eval(`!!document.querySelector(".item-popup .facts-asking")`)));
  check("lookup: the game was asked once for the item and the icon", asked().filter((x) => x === "item 2 2000110").length === 1
    && asked().includes("icon 10040"), asked().join(", "));
  await a.eval("map.closePopup(); 0");
  await sleep(300);
  // Again: from what the page kept.
  await a.clickSel(chipSel(9311));
  await a.waitFor(`!!document.querySelector(".item-popup .facts-weapon")`, 3000);
  check("lookup: opened again, the page does not ask again", asked().filter((x) => x === "item 2 2000110").length === 1, asked().join(", "));
  await a.eval("map.closePopup(); 0");
  await sleep(300);
  // An item the game does not know: the popup without numbers.
  await a.clickSel(chipSel(9312));
  const none = await a.waitFor(`!!document.querySelector(".item-popup .item-title") && !document.querySelector(".item-popup .facts-asking")`, 5000);
  await check("lookup: an item the game does not know opens without numbers", async () => none && (await text(a, ".item-popup .item-title")).includes("Lost Charm")
    && !(await a.eval(`!!document.querySelector(".item-popup .facts")`)) && asked().includes("item 4 999"), asked().join(", "));
  await a.eval("map.closePopup(); 0");
  await sleep(300);
  // An item of the details file: not asked.
  await a.clickSel(`.quest-line[data-quest="witch"] .quest-head`);
  await sleep(200);
  await a.clickSel(`.quest-line[data-quest="witch"] .quest-reward[data-flag="103"]`);
  const known = await a.waitFor(`!!document.querySelector(".item-popup .facts-weapon")`, 3000);
  check("lookup: an item the details file knows is not asked of the game", known && !asked().includes("item 1 5000"), asked().join(", "));
  await a.eval("map.closePopup(); 0");
  // The equipment's way in (the logbook): an item without a name or icon.
  await a.eval(`codexItems.showItem({ t: 2, id: 2000110, cat: "weapons" }, { x: ${CX}, y: ${CY} }); 0`);
  const named = await a.waitFor(`document.querySelector(".item-popup .item-title")?.textContent === "Heavy Test Sword +10"
    && !!document.querySelector(".item-popup .detail-pic img.item-icon")`, 5000);
  check("lookup: an item opened by its id alone gets the game's name and icon", named, await text(a, ".item-popup"));
  await a.eval("map.closePopup(); 0");
  await check("lookup: no errors on the page", async () => (await a.eval("testErrors.length")) === 0, async () => await a.eval("testErrors.join(' | ')"));
  await a.close();
}

// --- awake: "Keep screen on" for phones and tablets -------------------------------

// Over the home network (plain http) browsers offer no screen wake lock, so
// the page loops a tiny silent video; on a secure page it asks for the wake
// lock. The switch shows on touch devices only.
async function awakePhase() {
  const a = await openPage(`${base}/`);
  await a.eval(`window.testErrors = []; addEventListener("error", (e) => testErrors.push(String(e.message))); 0`);
  await check("awake: with a mouse the switch is not shown", async () => (await a.eval(`$("keep-awake-label").hidden`)) === true
    && !(await visible(a, "#keep-awake-label")));
  await check("awake: and nothing is held", async () => (await a.eval(`typeof codexAwake === "undefined" || !codexAwake.held()`)) === true);
  // A phone, reached over the network: no wake lock offered.
  await a.call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 1, mobile: true });
  await a.call("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 1 });
  await a.call("Page.addScriptToEvaluateOnNewDocument", { source: "delete Navigator.prototype.wakeLock;" });
  await a.call("Page.reload");
  await a.waitFor(`document.readyState !== "loading" && typeof codexPlan === "object" && document.getElementById("status").textContent === "Tracking"`, OPEN_MS);
  await a.eval(`window.testErrors = []; addEventListener("error", (e) => testErrors.push(String(e.message))); 0`);
  await drawerAway(a);
  await check("awake: on a phone the switch is shown, off at first", async () => (await visible(a, "#keep-awake-label"))
    && (await a.eval(`!$("keep-awake").checked && !("wakeLock" in navigator)`)) === true);
  let fits = await a.eval(`(() => { const r = document.querySelector("#mapwrap .map-tools").getBoundingClientRect();
    return r.right <= innerWidth && r.left >= 0; })()`);
  await check("awake: the map's buttons still fit a phone's width", async () => { fits = await a.eval(`(() => { const r = document.querySelector("#mapwrap .map-tools").getBoundingClientRect();
    return r.right <= innerWidth && r.left >= 0; })()`); return fits === true; });
  await sleep(500);
  const shot = await a.call("Page.captureScreenshot", { format: "jpeg", quality: 85 });
  writeFileSync(join(outDir, "awake-phone.jpg"), Buffer.from(shot.result.data, "base64"));
  await a.clickSel("#follow");
  await a.clickSel("#follow");
  await a.clickSel("#keep-awake-label");
  const playing = await a.waitFor(`(() => { const v = $("keep-awake-video"); return !!v && !v.paused && v.muted && v.loop; })()`, 5000);
  await check("awake: switched on, the silent video loops", async () => playing && (await a.eval("codexAwake.held()")) === true,
    async () => await a.eval(`JSON.stringify((() => { const v = $("keep-awake-video"); return v && { paused: v.paused, err: v.error && v.error.code, src: v.currentSrc.slice(0, 20) }; })())`));
  const t0 = await a.eval(`$("keep-awake-video").currentTime`);
  await sleep(1500);
  await check("awake: the video really plays (time moves on)", async () => (await a.eval(`$("keep-awake-video").currentTime`)) !== t0);
  // Chrome's engine keeps the screen on for a muted video only when it covers
  // enough of the window (a 1 px one did not, 0.5.1); invisible is fine.
  let cover = await a.eval(`(() => { const v = $("keep-awake-video"), r = v.getBoundingClientRect(), cs = getComputedStyle(v);
    return { w: r.width / innerWidth, h: r.height / innerHeight, op: cs.opacity, pe: cs.pointerEvents,
      top: document.elementFromPoint(innerWidth / 2, innerHeight / 2) !== v }; })()`);
  await check("awake: the video covers the window, invisible and not in the way", async () => { cover = await a.eval(`(() => { const v = $("keep-awake-video"), r = v.getBoundingClientRect(), cs = getComputedStyle(v);
    return { w: r.width / innerWidth, h: r.height / innerHeight, op: cs.opacity, pe: cs.pointerEvents,
      top: document.elementFromPoint(innerWidth / 2, innerHeight / 2) !== v }; })()`); return cover.w >= 0.99 && cover.h >= 0.99
    && cover.op === "0" && cover.pe === "none" && cover.top; }, () => JSON.stringify(cover));
  await check("awake: remembered", async () => (await a.eval(`localStorage.getItem("wayfarers-codex.keep-awake")`)) === "1");
  await a.clickSel("#keep-awake-label");
  await check("awake: switched off, the video stops", async () => await a.waitFor(`$("keep-awake-video").paused && !codexAwake.held()`, 3000)
    && (await a.eval(`localStorage.getItem("wayfarers-codex.keep-awake")`)) === "0");
  await a.clickSel("#keep-awake-label");
  await a.call("Page.reload");
  await a.waitFor(`document.readyState !== "loading" && typeof codexPlan === "object" && document.getElementById("status").textContent === "Tracking"`, OPEN_MS);
  await a.eval(`window.testErrors = []; addEventListener("error", (e) => testErrors.push(String(e.message))); 0`);
  await check("awake: after a reload it is still on", async () => (await a.eval(`$("keep-awake").checked`)) === true);
  // A browser may want a touch first: the page holds after one at the latest.
  if (!(await a.waitFor("codexAwake.held()", 3000))) {
    const r = await a.eval(`(() => { const r = $("map").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
    await a.call("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: r.x, y: r.y }] });
    await a.call("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  }
  await check("awake: and holds again (by itself or after the first touch)", async () => await a.waitFor("codexAwake.held()", 5000));
  await check("awake: no errors on the page", async () => (await a.eval("testErrors.length")) === 0, async () => await a.eval("testErrors.join(' | ')"));
  await a.call("Emulation.setTouchEmulationEnabled", { enabled: false });
  await a.call("Emulation.clearDeviceMetricsOverride");
  await a.close();
  // On a secure page (this PC's own address) the browser's wake lock is used
  // when it grants one; no video then.
  const b = await openPage(`${base}/`);
  await b.call("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 1 });
  await b.call("Page.reload");
  await b.waitFor(`document.readyState !== "loading" && typeof codexPlan === "object" && document.getElementById("status").textContent === "Tracking"`, OPEN_MS);
  const held = await b.waitFor("codexAwake.held()", 5000);
  const how = await b.eval(`"wakeLock" in navigator && isSecureContext ? ($("keep-awake-video") ? "video" : "lock") : "no lock offered"`);
  check("awake: on a secure page it holds too (the wake lock, or the video if refused)", held, how);
  await b.eval(`localStorage.setItem("wayfarers-codex.keep-awake", "0"); 0`);
  await b.close();
}

// Where a stop's name, the line under it and that line's first button
// start (px), for each row with such a line.
const lineStarts = (a) => a.eval(`[...document.querySelectorAll("#waypoints .wp-row")].filter((li) => li.querySelector(".wp-quest-text")).map((li) => {
  const r = document.createRange();
  r.selectNodeContents(li.querySelector(".wp-quest-text"));
  return { name: li.querySelector(".wp-name").getBoundingClientRect().left, text: r.getBoundingClientRect().left,
    button: li.querySelector(".wp-quest-buttons button")?.getBoundingClientRect().left ?? null }; })`);
const startTogether = (rows) => rows.length > 0 && rows.every((r) => Math.abs(r.text - r.name) < 1.5 && (r.button === null || Math.abs(r.button - r.name) < 1.5));

// What blocks a stop's item (web/gates.js): made-up gates, read from
// `<dataDir>.gates` by the preview as the game's flags and key items are.
async function itemGatesPhase() {
  const pick = (...flags) => writeFileSync(dataDir, `${flags.join(" ")}\n`);
  const game = (...now) => writeFileSync(`${dataDir}.gates`, `${now.join(" ")}\n`);
  // The witch's quest is met, its third step done, the one before 5501's not.
  const QUEST = [9150, 9151];
  pick(...QUEST);
  const a = await openPage(`${base}/?zoom=-1&tab=route`);
  const post = (path, body) => a.eval(`fetch(${JSON.stringify(path)}, { method: "POST",
    headers: { "Content-Type": "application/json" }, body: ${JSON.stringify(JSON.stringify(body))} })
    .then((r) => r.json())`);
  await a.waitFor(`codexQuests.quests.known && !!codexItems.items.file && codexWalk.walk.view?.status.state === "ready"`, 15000);
  await a.eval(`followBox.checked = false; map.fitBounds([ll(3420, 7020), ll(4220, 7480)], { animate: false });
    window.testErrors = []; addEventListener("error", (e) => testErrors.push(String(e.message))); 0`);
  const W = (name, x, y, flag) => ({ name, x, y, map: "overworld", h: 100, items: [flag] });
  const made = await post("/api/routes", { name: "Blocked stops", radius_m: 5, waypoints: [
    W("Locked Crown", 3850, 7100, 5502), W("Dropped Ash", 3760, 7380, 5503), W("Tower Stone", 3720, 7150, 5505),
    W("Far Rune", 3850, 7380, 5504), W("Roof Sword", 3740, 7250, 5507), W("Night Charm", 3770, 7200, 5508)] });
  await post("/api/active", { route: made.id });
  await a.eval("reload()");
  await a.waitFor(`document.querySelectorAll("#waypoints .wp-row").length === 6`, 5000);
  await a.idle();
  const rows = async () => Object.fromEntries(await a.eval(`[...document.querySelectorAll("#waypoints .wp-row")].map((li) => [
    li.querySelector(".wp-name").value, { tag: li.querySelector(".wp-tag-gate")?.textContent || "",
      text: li.querySelector(".wp-block .wp-quest-text")?.textContent || "", skip: !!li.querySelector(".wp-quest-skip") }])`));
  const shows = (name, tag) => a.waitFor(`[...document.querySelectorAll("#waypoints .wp-row")].some((li) =>
    li.querySelector(".wp-name").value === ${JSON.stringify(name)} && (li.querySelector(".wp-tag-gate")?.textContent || "") === ${JSON.stringify(tag)})`, 5000);
  const target = async () => (await (await fetch(`${base}/api/guide`)).json()).target;
  const until = async (f) => { for (let i = 0; i < 50; i++) { if (await f()) return true; await sleep(100); } return false; };

  // Not read: nothing is claimed, on the page or for the banner.
  await sleep(500);
  let r = await rows();
  await check("itemgates: before the game is read no stop is marked", async () => Object.values(r).every((x) => !x.tag && !x.text)
    && (await a.eval("window.codexGates?.gates.known")) === false && !(await target())?.gate, JSON.stringify(r));

  game();
  await check("itemgates: a lock is marked, with what opens it and Skip", async () => await shows("Locked Crown", "locked")
    && (r = await rows())["Locked Crown"].text === "Sealed: needs a Test Key" && r["Locked Crown"].skip, JSON.stringify(r));
  check("itemgates: a drop, a door and a night one say so, without Skip", r["Dropped Ash"].tag === "enemy drop"
    && r["Roof Sword"].tag === "way in" && r["Roof Sword"].text === "The door opens from inside: come in from the roof" && r["Night Charm"].tag === "at night"
    && !r["Dropped Ash"].skip && !r["Roof Sword"].skip && !r["Night Charm"].skip, JSON.stringify(r));
  check("itemgates: a generic drop is its tag alone, no second line", r["Dropped Ash"].tag === "enemy drop" && !r["Dropped Ash"].text
    && !r["Night Charm"].text, JSON.stringify([r["Dropped Ash"], r["Night Charm"]]));
  let starts = await lineStarts(a);
  await check("itemgates: the line and Skip start where the name does", async () => { starts = await lineStarts(a); return startTogether(starts); }, () => JSON.stringify(starts));
  check("itemgates: a far area is no mark on a stop", !!r["Locked Crown"].tag && !r["Far Rune"].tag && !r["Far Rune"].text, JSON.stringify(r["Far Rune"]));
  check("itemgates: the first gate still closed is shown", r["Tower Stone"].text === "Locked: beat Sir Test in Test Manor", JSON.stringify(r["Tower Stone"]));
  await check("itemgates: the guide's target carries the lock", async () => await until(async () => (await target())?.gate?.says === "Sealed: needs a Test Key"),
    async () => JSON.stringify(await target()));
  await a.eval(`document.querySelector("#waypoints").scrollIntoView(); 0`);
  const shot = async (name) => writeFileSync(join(outDir, name),
    Buffer.from((await a.call("Page.captureScreenshot", { format: "jpeg", quality: 90 })).result.data, "base64"));
  await shot("itemgates-route.jpg");

  // The details: every closed gate, the far area too.
  const lines = (flag) => a.eval(`(() => { const e = codexItems.items.file.entries.find((x) => x.flag === ${flag});
    codexItems.showEntry(e, e.places[0]); return [...document.querySelectorAll(".item-popup .item-gate")].map((p) => p.textContent); })()`);
  const far = await lines(5504), crown = await lines(5502), free = await lines(5501);
  check("itemgates: the details name a far area", far.join() === "In a far land, which opens late.", far.join(" | "));
  check("itemgates: ... every closed gate in order, and nothing when none is known", crown.length === 3 && crown[1] === "Sealed: needs a Test Key."
    && free.length === 0, JSON.stringify([crown, free]));
  await lines(5502);
  await sleep(300);
  await shot("itemgates-details.jpg");
  // The key is found while the details are open and a name has the focus
  // (not edited): the lines go, the panel follows once the field is left.
  const openLines = () => a.eval(`[...document.querySelectorAll(".item-popup .item-gate")].map((p) => p.dataset.gate).join()`);
  await a.eval(`document.querySelector("#waypoints .wp-name").focus(); 0`);
  const wasOpen = await openLines();
  game("8901x1");
  const followed = await a.waitFor(`!document.querySelector('.item-popup [data-gate="key"]')`, 4000);
  await check("itemgates: open details follow a gate that opens", async () => wasOpen === "area,key,drop" && followed && (await openLines()) === "area,drop",
    async () => JSON.stringify([wasOpen, await openLines()]));
  const kept = (await rows())["Locked Crown"].tag;
  await a.eval(`document.activeElement.blur(); 0`);
  await check("itemgates: a panel with a focused field follows once it is left", async () => kept === "locked" && await shows("Locked Crown", "enemy drop"),
    async () => JSON.stringify([kept, (await rows())["Locked Crown"]]));
  game();
  await check("itemgates: ... and follow one that closes", async () => await a.waitFor(`!!document.querySelector('.item-popup [data-gate="key"]')`, 4000)
    && await shows("Locked Crown", "locked"), async () => await openLines());
  await a.eval("map.closePopup(); 0");

  // Best order: the locked ones last, the others in the order.
  await a.clickSel("#route-best");
  const ordered = await a.waitFor(`activeRoute().waypoints.slice(-2).map((w) => w.name).join() === "Locked Crown,Tower Stone"`, 15000);
  await a.idle();
  const toast = await text(a, "#toast");
  check("itemgates: Best order puts the locked stops last, and no drop, door or night one", ordered,
    JSON.stringify(await a.eval("activeRoute().waypoints.map((w) => w.name)")));
  check("itemgates: ... and says so", toast.endsWith("2 are locked: last."), toast);
  await a.eval(`addToRoute({ name: "New Crown", x: 3810, y: 7210, h: 100, map: "overworld", items: [5509] }, { quiet: true })`);
  await a.idle();
  await a.eval(`addToRoute({ name: "New Ash", x: 3800, y: 7200, h: 100, map: "overworld", items: [5510] }, { quiet: true })`);
  await a.idle();
  let names = await a.eval("activeRoute().waypoints.map((w) => w.name)");
  await check("itemgates: a new locked stop goes last, a new drop before the locked ones", async () => { names = await a.eval("activeRoute().waypoints.map((w) => w.name)"); return names.at(-1) === "New Crown"
    && names.indexOf("New Ash") < names.indexOf("Locked Crown"); }, () => names.join(" > "));

  // Opened in the game: the marks go, or the next gate shows.
  game(7003, "8901x1");
  await check("itemgates: the key held clears its lock; what is behind shows", async () => await shows("Locked Crown", "enemy drop")
    && (await rows())["New Crown"]?.tag === "", async () => JSON.stringify(await rows()));
  r = await rows();
  await check("itemgates: the next gate shows once the first is open", async () => { r = await rows(); return r["Tower Stone"].text === "Sealed: serve the Test Witch"; }, () => JSON.stringify(r["Tower Stone"]));
  await a.eval(`$("items-spoiler").checked || $("items-spoiler").click(); 0`);
  await a.eval("questStopsChanged(); 0");
  await check("itemgates: spoiler-free names no one before they are met", async () => (await rows())["Tower Stone"].text === "Sealed: a quest nearby opens it",
    async () => JSON.stringify((await rows())["Tower Stone"]));
  game(7003, 7005, "8901x1");
  await check("itemgates: ... and does once met", async () => await a.waitFor(`[...document.querySelectorAll(".wp-block .wp-quest-text")]
    .some((e) => e.textContent === "Sealed: serve the Test Witch")`, 5000), async () => JSON.stringify(await rows()));
  await a.eval(`$("items-spoiler").click(); 0`);
  const drop = (await rows())["Dropped Ash"].tag;
  pick(...QUEST, 5503);
  await check("itemgates: picked up, a drop's mark goes", async () => drop === "enemy drop" && await shows("Dropped Ash", ""));
  await check("itemgates: no script errors", async () => (await a.eval("testErrors")).length === 0, async () => JSON.stringify(await a.eval("testErrors")));

  // An old route: its stop is known by its spot. Then with no page open.
  const old = (await a.data()).routes.find((x) => x.name === "An old route");
  await post("/api/active", { route: old.id });
  game();
  await a.eval("reload()");
  await check("itemgates: a stop of an old route is marked too", async () => old.waypoints.length === 6 && await shows("Old Blade", "locked"));
  let tags = await a.eval(`[...document.querySelectorAll("#waypoints .wp-row")].map((li) => li.querySelector(".wp-tag-gate")?.textContent || "").join()`);
  await check("itemgates: ... also one with no name and one in a small dungeon, not one of two on a spot", async () => { tags = await a.eval(`[...document.querySelectorAll("#waypoints .wp-row")].map((li) => li.querySelector(".wp-tag-gate")?.textContent || "").join()`); return tags === "locked,,locked,locked,,"; }, () => tags);
  await check("itemgates: ... and Best order leaves them last, as the banner says", async () => (await a.eval(`activeRoute().waypoints.filter((w) => waitsLast(w)).map((w) => w.id).join()`)) === "1,3,4,6");
  // Its last stop is a quest's reward: the quest's mark, not the scarab's,
  // until it is there; also in the game's banner (`needs`).
  const questTag = `document.querySelector('#waypoints .wp-row[data-id="6"] .wp-tag-quest')?.textContent || ""`;
  const oldQuest = await a.waitFor(`${questTag} === "needs quest" && activeRoute().waypoints[5].needs === "Test Witch's quest"`, 5000);
  await check("itemgates: ... a quest's reward on an old stop waits on the quest", async () => oldQuest && (await a.eval(`stopGate(activeRoute().waypoints[5])?.kind`)) === "drop",
    async () => await a.eval(`JSON.stringify([${questTag}, activeRoute().waypoints[5]])`));
  // While the game is not read, the page does not know the stop's item:
  // what it wrote stays.
  rmSync(`${dataDir}.gates`, { force: true });
  await a.waitFor(`!codexGates.gates.known`, 5000);
  await a.eval("reload()");
  await sleep(500);
  const saved = await a.eval(`activeRoute().waypoints[5].needs || ""`);
  game();
  check("itemgates: ... its saved mark stays while its item is not known", saved === "Test Witch's quest", saved);
  pick(...QUEST, 5503, 9158);
  await check("itemgates: ... and says how to get it once it is there", async () => await a.waitFor(`!(${questTag}) && !activeRoute().waypoints[5].needs
    && document.querySelector('#waypoints .wp-row[data-id="6"] .wp-tag-gate')?.textContent === "enemy drop"`, 8000));
  pick(...QUEST, 5503);

  // An enemy on a perch: the way goes to the ground under it, and once the
  // player is there the bar says what to look for; the way stays drawn.
  const perch = await post("/api/routes", { name: "Perch", radius_m: 5, waypoints: [
    { ...W("Perch Stone", 3731, 7217, 5516), h: 112 }] });
  await post("/api/active", { route: perch.id });
  await a.eval("reload()");
  const hud = () => text(a, "#hud-text");
  await check("itemgates: a drop on a perch has a way, to the ground under it", async () => await a.waitFor(`codexWalk.walk.view?.path?.found
    && !codexWalk.walk.view.path.no_way_in && / on foot/.test(document.querySelector("#hud-text").textContent)`, 15000), async () => await hud());
  await check("itemgates: ... and near it the bar says to look for the enemy and how far up, and the way stays", async () => await a.waitFor(`codexWalk.walk.view?.path?.found
    && /^Perch Stone · Dropped by an enemy here, 1[123] m above you$/.test(document.querySelector("#hud-text").textContent)`, 15000), async () => await hud());
  const bars = async (name) => {
    for (const [on, width, height, mobile] of [["desktop", 1280, 900, false], ["phone", 390, 844, true]]) {
      await a.call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: mobile ? 2 : 1, mobile });
      if (mobile) await a.eval(`window.codexPanel.map(); 0`);
      await sleep(500);
      let cut = await a.eval(`(() => { const t = document.querySelector("#hud-text"), b = t.getBoundingClientRect();
        return { cut: t.scrollWidth > t.clientWidth + 1, off: b.right > innerWidth + 1 || b.left < -1, text: t.textContent }; })()`);
      await check(`itemgates: ... the bar shows it whole, ${name}, ${on}`, async () => { cut = await a.eval(`(() => { const t = document.querySelector("#hud-text"), b = t.getBoundingClientRect();
        return { cut: t.scrollWidth > t.clientWidth + 1, off: b.right > innerWidth + 1 || b.left < -1, text: t.textContent }; })()`); return !cut.cut && !cut.off; }, () => JSON.stringify(cut));
      await shot(`itemgates-bar-${name}-${on}.jpg`);
    }
    await a.call("Emulation.setDeviceMetricsOverride", { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
    await a.eval(`window.codexPanel.open(); 0`);
  };
  await bars("above");
  const yard = await post("/api/routes", { name: "Yard", radius_m: 5, waypoints: [W("Yard Stone", 3731, 7217, 5517)] });
  await post("/api/active", { route: yard.id });
  await a.eval("reload()");
  await check("itemgates: ... about level with the player it says no height", async () => await a.waitFor(`codexWalk.walk.view?.path?.found
    && document.querySelector("#hud-text").textContent === "Yard Stone · Dropped by an enemy here"`, 15000), async () => await hud());
  await bars("level");

  // A later stop beside the player is taken first: the page names, marks
  // and leads to the same stop as the game, and the route's order stays.
  const two = await post("/api/routes", { name: "Two", radius_m: 5, waypoints: [
    { name: "Far Hill", x: 3300, y: 6400, map: "overworld" }, W("Near Sword", 3728, 7216, 5507)] });
  await post("/api/active", { route: two.id });
  await a.eval("reload()");
  const nextIs = (n, name) => `(() => { const rows = [...document.querySelectorAll("#waypoints .wp-row")];
    return document.querySelector("#hud-kicker").textContent === "Next waypoint · ${n}/2"
      && document.querySelector("#hud-text").textContent.startsWith(${JSON.stringify(name)})
      && rows.length === 2 && rows.map((li) => li.classList.contains("wp-row-next")).join() === "${n === 1},${n === 2}"
      && [...document.querySelectorAll(".leaflet-marker-icon.wp-next")].map((m) => m.textContent).join() === "${n}"; })()`;
  const says = async () => JSON.stringify([await text(a, "#hud-kicker"), await hud(), (await target())?.waypoint]);
  await check("itemgates: a stop beside the player is the next one in the bar, the list and on the map", async () => await a.waitFor(nextIs(2, "Near Sword"), 15000)
    && (await target())?.waypoint === two.waypoints[1].id, async () => await says());
  await check("itemgates: ... its way is drawn, and the route's order stays", async () => await a.waitFor(`codexWalk.walk.view?.path?.target.waypoint === ${two.waypoints[1].id}
    && / on foot/.test(document.querySelector("#hud-text").textContent)`, 5000)
    && (await a.eval("activeRoute().next")) === 0, async () => await says());
  await a.eval(`document.querySelector('#waypoints .wp-row[data-id="${two.waypoints[0].id}"] .wp-make-next').click(); 0`);
  const made1 = await a.waitFor(nextIs(1, "Far Hill"), 5000);
  await sleep(2500);
  await check("itemgates: ... “Make next” on the route's own next one leads there, and stays", async () => made1 && await a.eval(nextIs(1, "Far Hill"))
    && (await target())?.waypoint === two.waypoints[0].id, async () => await says());

  // Back to the first one with others done early and skipped: their marks stay.
  {
    const H = (name, x, y) => ({ name, x, y, map: "overworld" });
    const four = await post("/api/routes", { name: "Four", radius_m: 5, waypoints: [
      H("Far Hill", 3300, 6400), H("Other Hill", 3310, 6500), W("Near Sword", 3728, 7216, 5507), H("Last Hill", 3320, 6300)] });
    const [far, other, near, last] = four.waypoints.map((w) => w.id);
    await post(`/api/routes/${four.id}/progress`, { action: "toggle", waypoint: other });
    await post(`/api/routes/${four.id}/progress`, { action: "skip", waypoint: last });
    await post("/api/active", { route: four.id });
    await a.eval("reload()");
    // The walker comes by the sword once in a round of 10 s.
    const goes = (id) => a.waitFor(`codexWalk.walk && activeRoute()?.waypoints[walkedTo(activeRoute())]?.id === ${id}`, 15000);
    const click = (id, button) => a.eval(`document.querySelector('#waypoints .wp-row[data-id="${id}"] ${button}').click(); 0`);
    const stays = async (id) => {
      let on = await goes(id);
      for (let i = 0; on && i < 22; i++) {
        await sleep(500);
        on = (await target())?.waypoint === id;
      }
      return on && await goes(id);
    };
    const beside = await goes(near);
    await click(far, ".wp-make-next");
    const back = await stays(far);
    let kept = await a.eval(`activeRoute().progress.map((d) => d.waypoint + d.state).join()`);
    await check("itemgates: ... and what was picked up early or skipped stays so", async () => { kept = await a.eval(`activeRoute().progress.map((d) => d.waypoint + d.state).join()`); return beside && back && kept === `${other}reached,${last}skipped`; },
      () => JSON.stringify([beside, back, kept]));
    // Moved there by hand it is the player's choice too; an order worked out is not.
    await post(`/api/routes/${four.id}/progress`, { action: "reset" });
    await a.eval("reload()");
    const anew = await goes(near);
    await click(far, ".wp-down");
    await check("itemgates: ... a waypoint moved first by hand is led to first", async () => anew && await stays(other), async () => JSON.stringify([anew, await says()]));
  }

  // A long route, in the panel's own width and on a phone.
  const LONG = await a.eval(`codexItems.items.file.entries.filter((e) => e.flag >= 5520 && e.flag < 5540).map((e) => [e.items[0].name, e.places[0].x, e.places[0].y, e.flag])`);
  const long = await post("/api/routes", { name: "A long evening", radius_m: 5, waypoints: LONG.map((x) => W(...x)) });
  await post("/api/active", { route: long.id });
  await a.eval("reload()");
  await a.waitFor(`document.querySelectorAll("#waypoints .wp-row").length === 20 && document.querySelectorAll("#waypoints .wp-tag-gate").length === 19`, 5000);
  let marks = await a.eval(`({ rows: document.querySelectorAll("#waypoints .wp-row").length, tags: document.querySelectorAll("#waypoints .wp-tag-gate").length,
    lines: [...document.querySelectorAll("#waypoints .wp-block")].map((b) => b.dataset.gate).join() })`);
  await check("itemgates: a long route: 19 tags, a line only for the scarab, the locks and the door", async () => { marks = await a.eval(`({ rows: document.querySelectorAll("#waypoints .wp-row").length, tags: document.querySelectorAll("#waypoints .wp-tag-gate").length,
    lines: [...document.querySelectorAll("#waypoints .wp-block")].map((b) => b.dataset.gate).join() })`); return marks.rows === 20 && marks.tags === 19
    && marks.lines === "scarab,key,door,manor"; }, () => JSON.stringify(marks));
  for (const [name, width, height, mobile] of [["itemgates-long.jpg", 1280, 1700, false], ["itemgates-phone.jpg", 390, 1700, true]]) {
    await a.call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: mobile ? 2 : 1, mobile });
    await a.eval(`window.codexPanel.open(); document.querySelector("#waypoints").scrollIntoView(); 0`);
    await sleep(500);
    let at = await lineStarts(a);
    await check(`itemgates: ... each line starts at the name's column, ${width} px wide`, async () => { at = await lineStarts(a); return startTogether(at); }, () => JSON.stringify(at));
    let broken = await a.eval(`[...document.querySelectorAll("#waypoints .wp-sub > *")].filter((e) => e.getClientRects().length && e.getBoundingClientRect().height > 22).map((e) => e.textContent)`);
    await check(`itemgates: ... no tag or distance breaks in two, ${width} px wide`, async () => { broken = await a.eval(`[...document.querySelectorAll("#waypoints .wp-sub > *")].filter((e) => e.getClientRects().length && e.getBoundingClientRect().height > 22).map((e) => e.textContent)`); return broken.length === 0; }, () => JSON.stringify(broken));
    await shot(name);
  }
  await a.call("Emulation.setDeviceMetricsOverride", { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
  // A stop of a quest's reward, its `needs` written by the page.
  const waits = await post("/api/routes", { name: "Waits", radius_m: 5, waypoints: [W("Free Stone", 3700, 7100, 5501)] });
  await post("/api/active", { route: waits.id });
  await a.eval("reload()");
  const wrote = await a.waitFor(`!!activeRoute()?.waypoints[0].needs`, 5000);
  await a.close();
  const send = (path, body) => fetch(`${base}${path}`, { method: "POST",
    headers: { "Content-Type": "application/json", Origin: base }, body: JSON.stringify(body) });
  const had = await until(async () => !!(await target())?.needs);
  pick(...QUEST, 9152, 9153, 9154);
  await check("itemgates: a quest's mark goes from the banner with no page open", async () => wrote && had
    && await until(async () => { const t = await target(); return t && !t.needs; }), async () => JSON.stringify([wrote, had, await target()]));
  await send("/api/active", { route: old.id });
  const shut = await until(async () => (await target())?.gate?.kind === "lock");
  game("8901x1");
  await check("itemgates: a lock's mark goes with no page open", async () => shut && await until(async () => { const t = await target(); return t && !t.gate; }),
    async () => JSON.stringify([shut, await target()]));
}

// --- many places in their best order (stage 53) ------------------------------------

// Runs with page-test.sh's made-up items, places and route (see there): the
// preview's made-up graph, its wall at x 3795 (open south of y 7400) and
// its island; `dataDir` is the data folder.
// Route stops that wait on a quest (stage 72): made-up rewards on the
// made-up items of the walking paths' land (page-test.sh), quest flags in
// the picked file. The mark and its line, both buttons, the field the
// game's banner reads, Best order and a single new stop.
async function questStopsPhase() {
  const pick = (flags) => writeFileSync(dataDir, `${flags.join(" ")}\n`);
  const FLAGS = [9150, 9151, 9160, 9111, 9165];
  pick(FLAGS);
  const a = await openPage(`${base}/?zoom=-1&tab=route`);
  const post = (path, body) => a.eval(`fetch(${JSON.stringify(path)}, { method: "POST",
    headers: { "Content-Type": "application/json" }, body: ${JSON.stringify(JSON.stringify(body))} })
    .then((r) => r.json())`);
  await a.waitFor(`!!codexQuests.quests.file && codexQuests.quests.known && !!codexItems.items.file && codexWalk.walk.view
    && codexWalk.walk.view.status.state === "ready"`, 15000);
  await a.eval(`followBox.checked = false; map.fitBounds([ll(3420, 7020), ll(4220, 7480)], { animate: false });
    window.testErrors = []; addEventListener("error", (e) => testErrors.push(String(e.message))); 0`);
  const W = (name, x, y, flag) => ({ name, x, y, map: "overworld", h: 100, items: [flag] });
  const made = await post("/api/routes", { name: "Quest stops", radius_m: 5, waypoints: [
    W("Gift Crown", 3850, 7100, 5402), W("Free Stone", 3700, 7100, 5401), W("Body Bell", 3760, 7380, 5403),
    W("Wolf Fang", 3850, 7380, 5404), W("Ready Seed", 3720, 7150, 5405)] });
  await post("/api/active", { route: made.id });
  await a.eval("reload()");
  // The page writes what the stops wait on (the game's banner reads it).
  const synced = await a.waitFor(`activeRoute()?.waypoints.filter((w) => w.needs).length === 3`, 5000);
  await a.idle();
  let r = route(await a.data());
  const needs = Object.fromEntries(r.waypoints.map((w) => [w.name, w.needs || ""]));
  check("queststops: the page writes what each stop waits on, and nothing on the others", synced
    && needs["Gift Crown"] === "Test Witch's quest" && needs["Body Bell"] === "Test Wolf's quest"
    && needs["Wolf Fang"] === "Test Wolf's quest, now out of reach" && !needs["Free Stone"] && !needs["Ready Seed"], JSON.stringify(needs));
  const rows = () => a.eval(`[...document.querySelectorAll("#waypoints .wp-row")].map((li) => ({
    name: li.querySelector(".wp-name").value, tag: li.querySelector(".wp-tag-quest")?.textContent || "",
    text: li.querySelector(".wp-quest-text")?.textContent || "", route: !!li.querySelector(".wp-quest-route"),
    skip: !!li.querySelector(".wp-quest-skip"), id: +li.dataset.id }))`);
  let rs = await rows();
  const row = (n) => rs.find((x) => x.name === n) || {};
  check("queststops: a stop waiting on a step is marked \"needs quest\" and names what the step missing gives", row("Gift Crown").tag === "needs quest"
    && row("Gift Crown").text === "Needs Test Witch's quest: the Test Blade (given by Test Witch)", JSON.stringify(row("Gift Crown")));
  check("queststops: ... on a death: dropped by the NPC once dead", row("Body Bell").tag === "needs quest"
    && row("Body Bell").text === "Needs Test Wolf's quest: Test Wolf's death (dropped by Test Wolf)", JSON.stringify(row("Body Bell")));
  let starts = await lineStarts(a);
  await check("queststops: the quest's line and its buttons start where the name does", async () => { starts = await lineStarts(a); return startTogether(starts); }, () => JSON.stringify(starts));
  check("queststops: a stop out of reach says so", row("Wolf Fang").tag === "out of reach"
    && row("Wolf Fang").text === "Out of reach: Test Wolf's quest went another way in this playthrough", JSON.stringify(row("Wolf Fang")));
  check("queststops: both buttons on a waiting stop, only Skip on one out of reach", row("Gift Crown").route && row("Gift Crown").skip
    && row("Body Bell").route && !row("Wolf Fang").route && row("Wolf Fang").skip, JSON.stringify(rs.map((x) => [x.name, x.route, x.skip])));
  check("queststops: no mark on a free item or a reward whose step is done", !row("Free Stone").tag && !row("Ready Seed").tag
    && !row("Free Stone").skip, JSON.stringify([row("Free Stone"), row("Ready Seed")]));

  // A reward of a death that only one place gives: killed elsewhere.
  const bow = await post("/api/routes", { name: "Bow", radius_m: 5, waypoints: [W("Road Bow", 3850, 7380, 5450)] });
  await post("/api/active", { route: bow.id });
  await a.eval("reload()");
  await a.waitFor(`document.querySelector("#waypoints .wp-name")?.value === "Road Bow" && !!document.querySelector("#waypoints .wp-quest-text")`, 5000);
  const alive = (await rows())[0];
  pick([...FLAGS, 9169]);
  await a.waitFor(`document.querySelector("#waypoints .wp-tag-quest")?.textContent === "out of reach"`, 5000);
  const killed = (await rows())[0];
  await a.waitFor(`/now out of reach$/.test(activeRoute()?.waypoints[0].needs || "")`, 5000);
  const told = route(await a.data())?.waypoints[0].needs;
  pick([...FLAGS, 9169, 9168]);
  const lies = await a.waitFor(`!document.querySelector("#waypoints .wp-tag-quest")`, 5000);
  check("queststops: a death's reward is waited for, and out of reach once the NPC died elsewhere", alive.tag === "needs quest" && alive.route
    && killed.tag === "out of reach" && !killed.route && killed.skip && told === "Test Wolf's quest, now out of reach" && lies,
    JSON.stringify([alive, killed, told, lies]));
  pick(FLAGS);
  await post("/api/active", { route: made.id });
  await a.eval("reload()");
  await a.waitFor(`activeRoute()?.id === ${JSON.stringify(made.id)} && !!document.querySelector("#waypoints .wp-tag-quest")`, 5000);
  await a.idle();

  // The game's guide carries it for the banner while such a stop is next.
  await post(`/api/routes/${r.id}/progress`, { action: "set_next", waypoint: r.waypoints[0].id });
  const g = await a.waitFor(`fetch("/api/guide", { cache: "no-store" }).then((r) => r.json()).then((g) => g.target?.needs === "Test Witch's quest")`, 5000);
  check("queststops: the guide's target carries what the next stop waits on", g);
  await post(`/api/routes/${r.id}/progress`, { action: "reset" });
  await a.eval("reload()");
  await a.idle();

  // Best order: the waiting ones last, in their order.
  await a.clickSel("#route-best");
  const ordered = await a.waitFor(`activeRoute().waypoints.slice(-3).map((w) => w.name).join() === "Gift Crown,Body Bell,Wolf Fang"`, 15000);
  await a.idle();
  const toast1 = await text(a, "#toast");
  check("queststops: Best order puts the stops waiting on a quest last", ordered,
    JSON.stringify((await a.eval("activeRoute().waypoints.map((w) => w.name)"))));
  check("queststops: ... and says so", toast1.endsWith("3 wait on a quest: last."), toast1);
  // A single new stop goes before them; a new waiting one after them.
  await a.eval(`addToRoute({ name: "New Stone", x: 3800, y: 7200, map: "overworld", items: [5406] }, { quiet: true })`);
  await a.idle();
  await a.eval(`addToRoute({ name: "New Crown", x: 3810, y: 7210, map: "overworld", items: [5407] }, { quiet: true })`);
  await a.idle();
  let names = await a.eval("activeRoute().waypoints.map((w) => w.name)");
  await check("queststops: a new stop goes before those waiting, a new waiting one after them", async () => { names = await a.eval("activeRoute().waypoints.map((w) => w.name)"); return names.indexOf("New Stone") < names.indexOf("Gift Crown")
    && names.at(-1) === "New Crown"; }, () => names.join(" > "));

  // Skip this stop: that one is skipped, the rest stays as it was.
  rs = await rows();
  await a.clickSel(`#waypoints .wp-row[data-id="${row("Body Bell").id}"] .wp-quest-skip`);
  await a.idle();
  r = route(await a.data());
  const states = Object.fromEntries(r.progress.map((x) => [r.waypoints.find((w) => w.id === x.waypoint).name, x.state]));
  check("queststops: Skip this stop skips it alone", JSON.stringify(states) === '{"Body Bell":"skipped"}', JSON.stringify(states));
  await check("queststops: ... and its row loses the buttons", async () => !(await a.eval(`!!document.querySelector('#waypoints .wp-row[data-id="${row("Body Bell").id}"] .wp-quest')`)));

  // Make the quest my route: the witch's steps ahead with a spot.
  const before = (await a.data()).routes.length;
  await a.clickSel(`#waypoints .wp-row[data-id="${row("Gift Crown").id}"] .wp-quest-route`);
  const made2 = await a.waitFor(`codexPlan.data.routes.length === ${before + 1} && activeRoute()?.name === "Test Witch's quest"`, 5000);
  await a.idle();
  let q = route(await a.data());
  await check("queststops: Make the quest my route follows the quest's steps ahead", async () => { q = route(await a.data()); return made2 && q.waypoints.length === 1
    && q.waypoints[0].name === "Step 4 · Test Vault" && Math.abs(q.waypoints[0].x - (CX + 90)) < 0.2; }, () => JSON.stringify(q.waypoints));
  await check("queststops: ... and the route it came from is kept", async () => (await a.data()).routes.some((x) => x.id === r.id));
  check("queststops: ... and it knows its questline", q.quest === "witch", q.quest);
  // Again from the first route: the same route, its steps ahead made anew.
  await post(`/api/routes/${q.id}/progress`, { action: "toggle", waypoint: q.waypoints[0].id });
  await post("/api/active", { route: r.id });
  await a.eval("reload()");
  await a.idle();
  const count2 = (await a.data()).routes.length;
  await a.clickSel(`#waypoints .wp-row[data-id="${row("Gift Crown").id}"] .wp-quest-route`);
  const again = await a.waitFor(`codexPlan.data.active === ${JSON.stringify(q.id)} && activeRoute().waypoints.length === 2`, 5000);
  await a.idle();
  const q2 = route(await a.data());
  await check("queststops: Make the quest my route again uses that route, the step reached kept and the steps ahead added anew", async () => again
    && (await a.data()).routes.length === count2 && q2.waypoints.map((w) => w.name).join() === "Step 4 · Test Vault,Step 4 · Test Vault"
    && q2.progress.length === 1 && q2.progress[0].waypoint === q.waypoints[0].id, JSON.stringify([q2.waypoints, q2.progress]));
  await check("queststops: ... and says so", async () => (await text(a, "#toast")).startsWith("Following “Test Witch's quest” again"), async () => await text(a, "#toast"));

  // A body reward of an NPC who dies at either end (stage 72): waits for
  // an end, and the other end does not lock it.
  const ends = await post("/api/routes", { name: "Ends", radius_m: 5, waypoints: [W("Witch Bell", 3800, 7300, 5409)] });
  await post("/api/active", { route: ends.id });
  await a.eval("reload()");
  await a.idle();
  rs = await rows();
  check("queststops: a body reward tied to an end says which", row("Witch Bell").text === "Needs Test Witch's quest: its end “The witch is free.” (dropped by Test Witch)",
    JSON.stringify(row("Witch Bell")));
  pick([...FLAGS, 9157]);
  const other = await a.waitFor(`!document.querySelector("#waypoints .wp-tag-quest") && !activeRoute().waypoints[0].needs`, 8000);
  check("queststops: ... and is ready at the other end, which does not lock it", other);
  pick(FLAGS);
  await a.waitFor(`!!document.querySelector("#waypoints .wp-tag-quest")`, 8000);

  // What a scarab drops once the witch has left: its step is done by the
  // pickup alone, so it goes by its own condition, whatever the end.
  const ash = await post("/api/routes", { name: "Scarab", radius_m: 5, waypoints: [W("Scarab Ash", 3780, 7310, 5412)] });
  await post("/api/active", { route: ash.id });
  await a.eval("reload()");
  const waits = await a.waitFor(`activeRoute()?.id === ${JSON.stringify(ash.id)} && !!document.querySelector("#waypoints .wp-tag-quest")`, 5000);
  rs = await rows();
  check("queststops: a scarab's drop waits, and is not called the NPC's", waits && row("Scarab Ash").text === "Needs Test Witch's quest: the Test Blade",
    JSON.stringify(row("Scarab Ash")));
  pick([...FLAGS, 9152, 9153]);
  const still = await a.waitFor(`document.querySelector("#waypoints .wp-quest-text")?.textContent === "Needs Test Witch's quest: step 5 of 5"`, 8000);
  pick([...FLAGS, 9152, 9153, 9158]);
  const there = await a.waitFor(`!document.querySelector("#waypoints .wp-tag-quest") && !activeRoute().waypoints[0].needs`, 8000);
  check("queststops: ... until it is there, not until it is picked up", still && there, JSON.stringify([still, there, await rows()]));
  pick(FLAGS);

  // A pickup tied to a step (a chest opened with the key of the step
  // before, as the Dark Moon Ring): ready once the steps before it are
  // done, not only once its own step is.
  const vault = await post("/api/routes", { name: "Vault", radius_m: 5, waypoints: [W("Vault Ring", 3790, 7320, 5410)] });
  await post("/api/active", { route: vault.id });
  await a.eval("reload()");
  await a.waitFor(`activeRoute()?.id === ${JSON.stringify(vault.id)} && !!document.querySelector("#waypoints .wp-tag-quest")`, 5000);
  rs = await rows();
  check("queststops: a pickup waiting on the step before names what that step gives", row("Vault Ring").text === "Needs Test Witch's quest: the Test Blade",
    JSON.stringify(row("Vault Ring")));
  pick([...FLAGS, 9152]);
  const opened = await a.waitFor(`!document.querySelector("#waypoints .wp-tag-quest") && !activeRoute().waypoints[0].needs`, 8000);
  check("queststops: ... and is ready once that step is done, before its own", opened);
  pick(FLAGS);
  await a.waitFor(`!!document.querySelector("#waypoints .wp-tag-quest")`, 8000);

  // A line not met: "a quest" for the game; the page names it unless
  // spoiler-free.
  const hermit = await post("/api/routes", { name: "Hermit", radius_m: 5, waypoints: [W("Hermit Gift", 3780, 7250, 5408)] });
  await post("/api/active", { route: hermit.id });
  await a.eval("reload()");
  const quiet = await a.waitFor(`activeRoute()?.id === ${JSON.stringify(hermit.id)} && activeRoute().waypoints[0].needs === "a quest"`, 5000);
  await a.idle();
  rs = await rows();
  check("queststops: a line not met: the game's banner gets \"a quest\"", quiet, JSON.stringify(route(await a.data()).waypoints[0]));
  check("queststops: ... the page names it when spoilers are fine", row("Hermit Gift").text === "Needs Test Hermit's quest: step 1 of 2 first (given by Test Hermit)",
    JSON.stringify(row("Hermit Gift")));
  await a.eval(`$("quests-spoiler").checked = true; $("quests-spoiler").dispatchEvent(new Event("change")); 0`);
  await sleep(300);
  rs = await rows();
  check("queststops: ... and not in spoiler-free mode", row("Hermit Gift").text === "Needs a quest" && row("Hermit Gift").route,
    JSON.stringify(row("Hermit Gift")));
  await a.eval(`$("quests-spoiler").checked = false; $("quests-spoiler").dispatchEvent(new Event("change")); 0`);

  // The step is reached: the mark and the field go.
  await post("/api/active", { route: r.id });
  await a.eval("reload()");
  await a.idle();
  rs = await rows();
  pick([...FLAGS, 9152, 9153]);
  const cleared = await a.waitFor(`!activeRoute().waypoints.find((w) => w.name === "Gift Crown").needs
    && !document.querySelector('#waypoints .wp-row[data-id="${row("Gift Crown").id}"] .wp-tag-quest')`, 8000);
  await a.idle();
  let after = route(await a.data()).waypoints.find((w) => w.name === "Gift Crown");
  await check("queststops: once the step is reached the mark and the saved field go", async () => { after = route(await a.data()).waypoints.find((w) => w.name === "Gift Crown"); return cleared && !("needs" in after); }, () => JSON.stringify(after));
  await check("queststops: no script errors", async () => (await a.eval("testErrors")).length === 0, async () => JSON.stringify(await a.eval("testErrors")));
  await a.close();
}

async function bestOrderPhase() {
  const a = await openPage(`${base}/?zoom=-1`);
  const post = (path, body) => a.eval(`fetch(${JSON.stringify(path)}, { method: "POST",
    headers: { "Content-Type": "application/json" }, body: ${JSON.stringify(JSON.stringify(body))} })
    .then((r) => r.json())`);
  await a.waitFor(`!!codexItems.items.file && codexItems.items.known && !!codexPlaces.places.file && codexWalk.walk.view
    && codexWalk.walk.view.status.state === "ready"`, 15000);
  await a.eval(`followBox.checked = false; map.fitBounds([ll(3420, 7020), ll(4220, 7480)], { animate: false }); 0`);
  await sleep(500);
  const toastText = () => text(a, "#toast");
  const names = (r) => r.waypoints.map((w) => w.name);

  // 1. The Items tab: what the filters show in view.
  await a.clickSel("#tab-items");
  await a.eval("codexSelect.renderShown(); 0");
  let shown = await text(a, "#items-add-shown");
  await check("bestorder: Items tab offers what is shown in view, to do only", async () => { shown = await text(a, "#items-add-shown"); return shown === "Add all 8 shown to a route"; }, () => shown);
  await a.clickSel("#items-add-shown");
  await a.waitFor(`!$("select-box").hidden`, 3000);
  let sum = await text(a, "#select-box .select-summary");
  await check("bestorder: the summary counts them, the done one left out", async () => { sum = await text(a, "#select-box .select-summary"); return sum === "8 items (1 done left out)"; }, () => sum);
  await check("bestorder: the keyboard is in the summary", async () => await a.eval(`document.activeElement.classList.contains("select-new")`));
  const routesBefore = (await a.data()).routes.length;
  await a.clickSel("#select-box .select-new");
  const made = await a.waitFor(`codexPlan.data.routes.length === ${routesBefore + 1} && !!activeRoute() && activeRoute().waypoints.length === 8`, 15000);
  await a.idle();
  let r = route(await a.data());
  const order = names(r);
  const idx = (n) => order.findIndex((x) => x.startsWith(n));
  check("bestorder: Add all made a new route in the walking order", made && r.name === "Quick route"
    && idx("Far East Stone") < idx("East Stone") && idx("Chamber Stone") === 6 && idx("Island Stone") === 7, order.join(" > "));
  let t1 = await toastText();
  // The sealed chamber has an entrance approach only. Both it and the island lack a walk.
  // The page reports savings only when the measured length improved.
  await check("bestorder: the toast reports both missing legs and the measured walk", async () => { t1 = await toastText(); return /^Added 8 waypoints in their best order: [\d.]+ k?m( on foot|, 1 travel counted as 100 m,|, 2 travels each counted as 100 m,)( instead of [\d.]+ k?m in the list's order)? \(2 without a known walk\)(; travel saves [\d.]+ k?m)?\. 2 went last: no walk to them is known\.$/.test(t1); }, () => t1);
  const hollow = r.waypoints.find((w) => w.name === "Chamber Stone");
  check("bestorder: a dungeon's item goes in at its spot inside", !!hollow && hollow.dungeon === "m31_07" && hollow.h === 20, JSON.stringify(hollow));
  check("bestorder: a waypoint on an item carries its flag, so that picking it up ticks it off", Array.isArray(hollow?.items) && hollow.items.length === 1 && hollow.items[0] > 0, JSON.stringify(hollow));
  await check("bestorder: the route's legs are drawn", async () => await a.waitFor("codexWalk.walk.legsOn && codexWalk.walk.legs.length >= 7", 10000));

  // 2. A dungeon's popup: its items and its grace; only the grace is new
  // to the route.
  await a.clickSel("#tab-items");
  await a.eval("codexItems.renderItemsPanel(true); 0");
  await a.clickSel("#items-dungeons li button");
  await a.waitFor(`!!document.querySelector(".leaflet-popup .add-all")
    && !map._panAnim?._inProgress && !map._animatingZoom`, 5000);
  let b2 = await text(a, ".leaflet-popup .add-all");
  await check("bestorder: the dungeon's popup offers all of it", async () => { b2 = await text(a, ".leaflet-popup .add-all"); return b2 === "Add all 4 here to a route"; }, () => b2);
  await a.clickSel(".leaflet-popup .add-all");
  await a.waitFor(`!$("select-box").hidden`, 3000);
  let cur = await a.eval(`$("select-box").querySelector(".select-current")?.title || ""`);
  await check("bestorder: adding to the route followed says what it has already", async () => { cur = await a.eval(`$("select-box").querySelector(".select-current")?.title || ""`); return cur === "3 of them are waypoints of it already"; }, () => cur);
  await a.clickSel("#select-box .select-current");
  await a.waitFor("activeRoute().waypoints.length === 9", 10000);
  await a.idle();
  r = route(await a.data());
  const g = r.waypoints.at(-1);
  check("bestorder: only the dungeon's grace was added, with its flag and spot", g.name === "Hollow Grace" && g.grace === 9535
    && g.dungeon === "m31_07", JSON.stringify(g));
  // Two items on one spot are two, and one is known wherever it lies; a
  // waypoint from before they carried flags goes by its name.
  let known = await a.eval(`(() => {
    const at = { x: 100, y: 200, h: 5, map: "overworld" };
    const on = (w, c) => codexSelect.onRoute({ waypoints: [{ id: 1, ...at, ...w }], progress: [] }, { ...at, ...c });
    const memento = { name: "Memento", items: [7] }, hood = { name: "Hood", items: [8] };
    return [on(memento, hood), on(memento, memento), on(memento, { ...memento, x: 900 }), on({ name: "Hood" }, hood),
      on({ name: "Hood" }, memento), on({ name: "Boss" }, { name: "Boss" }), on({ name: "Boss" }, { name: "Boss", h: 60 }),
      on({ name: "Boss" }, { name: "Boss", dungeon: "m31_07" }), on(memento, { name: "Boss" })];
  })()`);
  await check("bestorder: what is on the route already goes by the items' flags, the floor and the dungeon",
    async () => { known = await a.eval(`(() => {
    const at = { x: 100, y: 200, h: 5, map: "overworld" };
    const on = (w, c) => codexSelect.onRoute({ waypoints: [{ id: 1, ...at, ...w }], progress: [] }, { ...at, ...c });
    const memento = { name: "Memento", items: [7] }, hood = { name: "Hood", items: [8] };
    return [on(memento, hood), on(memento, memento), on(memento, { ...memento, x: 900 }), on({ name: "Hood" }, hood),
      on({ name: "Hood" }, memento), on({ name: "Boss" }, { name: "Boss" }), on({ name: "Boss" }, { name: "Boss", h: 60 }),
      on({ name: "Boss" }, { name: "Boss", dungeon: "m31_07" }), on(memento, { name: "Boss" })];
  })()`); return JSON.stringify(known) === JSON.stringify([false, true, true, true, false, true, false, false, false]); }, () => JSON.stringify(known));
  // Finding 67: a redraw of the box looks at the route once, not once for
  // each place.
  let finds67 = -1;
  await check("bestorder: the box looks at the route once for all its places", async () => {
    finds67 = await a.eval(`(() => {
    let finds = 0;
    const progress = [];
    progress.find = function (...args) { finds++; return Array.prototype.find.apply(this, args); };
    const at = { map: "overworld", h: 5 };
    const r = { id: "t67", name: "t67", next: 1, waypoints: Array.from({ length: 30 }, (_, i) => ({ id: i + 1, ...at, x: 1000 + i, y: 1000, name: "w" + i })), progress };
    const saved = plan.data;
    plan.data = { ...saved, routes: [r], active: "t67" };
    try {
      codexSelect.offerAll("Test", Array.from({ length: 40 }, (_, i) => ({ kind: "place", name: "p" + i, x: 2000 + i, y: 2000, ...at, key: "p" + i })));
      return finds;
    } catch (e) {
      return String(e);
    } finally {
      plan.data = saved;
      codexSelect.closeOffer();
    }
  })()`);
    // Once for each waypoint (30), a few times over at most; for each place (40) it was 1,200.
    return typeof finds67 === "number" && finds67 > 0 && finds67 <= 150;
  }, () => `${finds67} looks at the progress`);
  // And to a new route named after the dungeon.
  await a.clickSel("#items-dungeons li button");
  await a.waitFor(`!!document.querySelector(".leaflet-popup .add-all")
    && !map._panAnim?._inProgress && !map._animatingZoom`, 5000);
  await a.clickSel(".leaflet-popup .add-all");
  await a.waitFor(`!$("select-box").hidden`, 3000);
  await a.clickSel("#select-box .select-new");
  await check("bestorder: a new route named after the dungeon", async () => await a.waitFor(`activeRoute()?.name === "Test Hollow" && activeRoute().waypoints.length === 4`, 10000));

  // 3. Select many: a box drawn round the east side. (The made-up graph's
  // message about older paths stands where the box begins: hidden first.)
  if (await visible(a, "#notice")) await a.clickSel("#notice-close");
  await a.clickSel("#tab-route");
  await a.clickSel("#mode-select");
  await check("bestorder: Select mode: the hint, the map does not pan", async () => (await text(a, "#modehint-text")).startsWith("Draw a box")
    && (await a.eval("!map.dragging.enabled()")) && (await visible(a, "#modehint-view")));
  await a.eval(`map.fitBounds([ll(3420, 7020), ll(4220, 7480)], { animate: false }); 0`);
  await sleep(400);
  const c0 = await a.screenOf({ x: 3815, y: 7060 }), c1 = await a.screenOf({ x: 3930, y: 7420 });
  await a.mouse("mouseMoved", c0.x, c0.y);
  await a.mouse("mousePressed", c0.x, c0.y, 1);
  for (let k = 1; k <= 5; k++) await a.mouse("mouseMoved", c0.x + ((c1.x - c0.x) * k) / 5, c0.y + ((c1.y - c0.y) * k) / 5, 1);
  await a.mouse("mouseReleased", c1.x, c1.y);
  await a.waitFor(`!$("select-box").hidden`, 3000);
  let sum3 = await text(a, "#select-box .select-summary");
  await check("bestorder: the box takes what the layers show in it", async () => { sum3 = await text(a, "#select-box .select-summary"); return sum3 === "2 items, 1 Site of Grace, 1 boss"; }, () => sum3);
  await check("bestorder: Select mode ends with the summary", async () => (await a.eval("codexPlan.mode")) === null && (await a.eval("map.dragging.enabled()")));
  await a.call("Input.dispatchKeyEvent", { type: "keyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await a.call("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await check("bestorder: Escape closes the summary, nothing added", async () => await a.waitFor(`$("select-box").hidden`, 2000));
  // Everything in view, from the keyboard's button; what is done comes in
  // on request.
  await a.clickSel("#mode-select");
  await a.clickSel("#modehint-view");
  await a.waitFor(`!$("select-box").hidden`, 3000);
  const sum4 = await text(a, "#select-box .select-summary");
  await a.clickSel("#select-include");
  let sum5 = await text(a, "#select-box .select-summary");
  await check("bestorder: everything in view, and what is done on request", async () => { sum5 = await text(a, "#select-box .select-summary"); return /\(2 done left out\)$/.test(sum4)
    && /^9 items, 3 Sites of Grace, 1 boss, 1 place$/.test(sum5); }, () => `${sum4} | ${sum5}`);
  await shot(a, "page-bestorder-summary.png");
  await a.clickSel("#select-box .select-cancel");
  // The limit.
  await a.eval(`codexSelect.offerAll("many", Array.from({ length: 501 }, (_, i) => ({ kind: "item", name: "x", x: 3500 + i, y: 7050,
    map: "overworld", done: false, key: "k" + i }))); 0`);
  const lim = await text(a, "#select-box .select-limit");
  await check("bestorder: more than the limit: said so, nothing to press", async () => /^That is 501 places: the best order is worked out for 500 at most\./.test(lim || "")
    && (await a.eval(`$("select-box").querySelector(".select-new").disabled`)), lim);
  await a.clickSel("#select-box .select-cancel");
  await shot(a, "page-bestorder.png");

  // 3b. The area the player is in: its name and Add all on the map.
  await check("bestorder: area: the map names the player's area", async () => await a.waitFor(`!$("area-bar").hidden
    && ["Test Vale", "Test Shore"].includes($("area-name").textContent)`, 5000), async () => await text(a, "#area-bar"));
  await shot(a, "page-area.png");
  // Beside the logbook the map is narrow: the bar is not over its controls.
  for (const w of [435, 600, 760]) {
    const free = await a.eval(`(async () => { const m = $("mapwrap"), box = (e) => e.getBoundingClientRect();
      m.style.maxWidth = "${w}px"; await new Promise((r) => setTimeout(r, 300));
      const b = box($("area-bar")), others = [document.querySelector(".map-tools"), $("layers")].map(box);
      const hit = others.some((o) => o.width && b.left < o.right && o.left < b.right && b.top < o.bottom && o.top < b.bottom);
      const inside = b.left >= box(m).left && b.right <= box(m).right; m.style.maxWidth = ""; return !hit && inside; })()`);
    check(`bestorder: area: on a map ${w} px wide the bar covers no control`, free === true);
  }
  const areaAll = (at) => a.eval(`(() => { const was = plan.player; plan.player = { name: "overworld", h: 100, live: true, ...${JSON.stringify(at)} };
    codexSelect.drawArea(); const name = $("area-name").textContent; $("area-add-all").click(); plan.player = was; codexSelect.drawArea();
    const said = [name, ...[...document.querySelectorAll("#select-title, #select-box .select-summary")].map((e) => e.textContent)].join(" | ");
    codexSelect.closeOffer(); return said; })()`);
  const vale = await areaAll({ x: 3650, y: 7300 }), shore = await areaAll({ x: 3950, y: 7300 });
  const hollow3 = await areaAll({ x: 3700, y: 7248, h: 60, inside: "m31_07" });
  check("bestorder: area: its own items, what is done left out", vale === "Test Vale | Add all: Test Vale | 1 item (2 done left out)", vale);
  check("bestorder: area: ... with its graces and bosses", shore === "Test Shore | Add all: Test Shore | 4 items, 1 Site of Grace, 1 boss", shore);
  check("bestorder: area: in a small dungeon that dungeon", hollow3.startsWith("Test Hollow | Add all: Test Hollow | 3 items, 1 Site of Grace"), hollow3);
  const layers = await a.eval(`(() => { const P = codexPlaces, list = P.places.byMap.overworld;
    list.push({ kind: "grace", region: "Test Deep", x: 3600, y: 7300, h: -300 });
    const said = [P.areaAt("overworld", 3650, 7300, -280), P.areaAt("overworld", 3650, 7300, 90)].join();
    list.pop(); return said; })()`);
  check("bestorder: area: one area under another is told by the height", layers === "Test Deep,Test Vale", layers);
  // Leyndell stands twice at one place, before and after the fire: the
  // player's own block says which, and each item's says to which it belongs.
  const twice = await a.eval(`(() => { const P = codexPlaces, I = codexItems, list = P.places.byMap.overworld, marks = I.items.markers.overworld;
    const was = plan.player, flags = [999999901, 999999902, 999999903];
    list.push({ id: "g110001", kind: "grace", region: "Test City", x: 3600, y: 7300, h: 100, map: "overworld", flags: [] },
      { id: "g110501", kind: "grace", region: "Test City of Ash", x: 3600.1, y: 7300, h: 100, map: "overworld", flags: [] });
    marks.push(...[["m11_00", 3620], ["m11_00", 3580], ["m11_05", 3580]].map(([block, x], i) =>
      ({ e: { flag: flags[i], kind: "corpse", items: [{ id: 1, t: 4, name: "Stone " + i }], places: [] }, x, y: 7300, h: 100, block })));
    const said = ["m11_00_00_00", "m11_05_00_00", "m60_40_40_00"].map((block) => {
      const area = P.areaAt("overworld", 3602, 7300, 100, block);
      return area + ":" + I.areaAll("overworld", area).candidates.filter((c) => flags.includes((c.items || [])[0])).length; });
    list.splice(-2); marks.splice(-3); plan.player = was; return said.join(); })()`);
  check("bestorder: area: a city that stands twice at one place keeps its items apart",
    /^Test City:2,Test City of Ash:1,(?!Test City of Ash)/.test(twice), twice);
  const away = await a.eval(`(() => { const was = plan.player; plan.player = { ...was, live: false }; codexSelect.drawArea();
    const gone = $("area-bar").hidden; plan.player = was; codexSelect.drawArea(); return gone; })()`);
  check("bestorder: area: no button without a live player", away === true);
  // More than one route holds: the nearest to the player.
  const near = await a.eval(`(() => { const was = plan.player; plan.player = { name: "overworld", x: 3500, y: 7050, h: 100, live: true };
    codexSelect.offerAll("large", Array.from({ length: 510 }, (_, i) => ({ kind: "item", name: "n" + i, x: 4009 - i, y: 7050,
      map: "overworld", done: false, key: "n" + i })), "large", true);
    const shut = $("select-box").querySelector(".select-new").disabled; $("select-box").querySelector(".select-nearest").click();
    const said = $("select-box").querySelector(".select-summary").textContent, open = !$("select-box").querySelector(".select-new").disabled;
    plan.player = was; codexSelect.closeOffer(); return [shut, said, open].join(" | "); })()`);
  check("bestorder: area: too many: the 500 nearest can be taken", near === "true | 500 items, the nearest to you | true", near);

  // Many stops: the wait is said; a world that changed meanwhile is asked again.
  const wait = await a.eval(`(async () => { const real = window.fetch; let asked = 0, said = null;
    window.fetch = async (url, init) => { if (url !== "/api/path/order") return real(url, init);
      asked++; said ??= $("toast").hidden ? "" : $("toast").textContent;
      return new Response(JSON.stringify({ error: "x" }), { status: asked < 2 ? 409 : 400, headers: { "Content-Type": "application/json" } }); };
    const o = await codexSelect.askedOrder(Array.from({ length: 120 }, (_, i) => ({ x: 3500 + i, y: 7050, map: "overworld" })), null);
    window.fetch = real; $("toast").hidden = true; return [said, asked, o].join(" | "); })()`);
  check("bestorder: many stops: the wait is said, a changed world asked again", wait === "Working out the best order of 120 stops… | 2 | ", wait);

  // 4. Best order of a route, the place of the last death kept first, and
  // undo.
  await post("/api/active", { route: "with-a-death" });
  await a.waitFor(`activeRoute()?.name === "With a death" && !$("route-best").hidden`, 5000);
  // Stage 60: the setting is on with no stored key; a route written
  // before travel marks (this one) reads unchanged.
  const before = await a.eval(`JSON.stringify(activeRoute().waypoints)`);
  await check("bestorder: travel: on by default, no stored key", async () => (await a.eval(`localStorage.getItem("wayfarers-codex.travel") === null && $("route-travel").checked`)) === true);
  check("bestorder: travel: an old route without travel marks reads unchanged", !before.includes("travel")
    && JSON.parse(before).map((w) => `${w.id}${w.name}${w.x},${w.y}`).join() === "1Your runes3450,7450,2East3850,7100,3West3700,7100", before);
  // Off: the order on foot alone (the checks of stage 53 below).
  const setTravel = (on) => a.eval(`(() => { const b = $("route-travel"); b.checked = ${on}; b.dispatchEvent(new Event("change")); return localStorage.getItem("wayfarers-codex.travel"); })()`);
  await check("bestorder: travel: switched off, kept", async () => (await setTravel(false)) === "0");
  await a.clickSel("#route-best");
  const reordered = await a.waitFor(`activeRoute().waypoints.map((w) => w.id).join() === "1,3,2"`, 10000);
  let t4 = await toastText();
  await check("bestorder: Best order: the death first, then west before east (the wall)", async () => { t4 = await toastText(); return reordered
    && /^Best order: [\d.]+ k?m on foot instead of [\d.]+ k?m\.$/.test(t4); }, () => t4);
  await check("bestorder: Undo is offered once", async () => await visible(a, "#route-best-undo"));
  const row = await a.eval(`(() => { const p = $("panel-content"), keep = p.style.paddingRight; p.style.paddingRight = "33px";
    const over = $("fit-route").getBoundingClientRect().right - document.querySelector(".waypoint-heading").getBoundingClientRect().right;
    p.style.paddingRight = keep; return over; })()`);
  check("bestorder: ... and the buttons beside it stay in the panel, also with a scroll bar", row <= 0.5, `${row}`);
  await shot(a, "page-bestorder-route.png");
  await a.clickSel("#route-best-undo");
  await check("bestorder: Undo brings the order back", async () => await a.waitFor(`activeRoute().waypoints.map((w) => w.id).join() === "1,2,3"`, 10000)
    && !(await visible(a, "#route-best-undo")));
  await check("bestorder: travel off: no leg travels", async () => (await a.eval(`activeRoute().waypoints.some((w) => w.travel) || !!document.querySelector(".wp-travel")`)) === false);

  // 4b. Stage 60: with travel on, Best order marks the leg that travels
  // to the lit grace; the route list says so and offers the travel.
  await check("bestorder: travel: switched on again", async () => (await setTravel(true)) === "1");
  // Planned without a live player: from some points of the preview's circle
  // the first stop is worth a travel of its own (304 m from the grace).
  await a.eval(`(() => { const real = window.fetch;
    window.fetch = (url, opts) => {
      if (url !== "/api/path/order") return real(url, opts);
      window.fetch = real;
      return real(url, { ...opts, body: JSON.stringify({ ...JSON.parse(opts.body), from: null }) });
    }; })()`);
  await a.clickSel("#route-best");
  const marked = await a.waitFor(`activeRoute().waypoints.some((w) => w.travel)`, 10000);
  const t4b = await toastText();
  const wr = JSON.parse(await a.eval(`JSON.stringify(activeRoute().waypoints)`));
  const k = wr.findIndex((w) => w.travel);
  const mark = k >= 0 ? wr[k].travel : null;
  check("bestorder: travel: Best order marks the travel leg (grace, walk on, the waypoint before)", marked && mark.grace === 531
    && mark.foot_m > 0 && mark.after === (k > 0 ? wr[k - 1].id : 0), JSON.stringify(wr));
  check("bestorder: travel: the toast counts the travel, not all on foot", /, 1 travel counted as 100 m/.test(t4b) && !/on foot/.test(t4b), t4b);
  await a.waitFor(`!!document.querySelector(".wp-travel")`, 5000);
  const legText = await text(a, ".wp-travel");
  await check("bestorder: travel: the route list shows the leg", async () => new RegExp(`^Travel to Lit Grace, then ${mark && mark.foot_m} m on foot$`).test(legText)
    && (await a.eval(`document.querySelector(".wp-travel").closest(".wp-row").dataset.id`)) === String(wr[k].id), legText);
  // Stage 62: the map draws the travel leg as a dashed violet hop from
  // the waypoint before to the grace and the walk on from the grace, not
  // as a walk from the waypoint before.
  const drawnLegs = (wp) => a.eval(`(() => { const W = codexWalk.walk, near = (q, x, y) => q && Math.hypot(q[0] - x, q[1] - y) < 25;
    const into = W.legs.filter((l) => near(l.points.at(-1), ${wp.x}, ${wp.y}));
    const hop = document.querySelector(".travel-hop");
    return JSON.stringify({ hops: W.hops, starts: into.map((l) => l.points[0].map(Math.round)), hopEls: document.querySelectorAll(".travel-hop").length,
      rings: document.querySelectorAll(".travel-grace").length, stroke: hop && hop.getAttribute("stroke"), dash: hop && hop.getAttribute("stroke-dasharray") }); })()`);
  await a.eval(`codexWalk.drawLegs(); 0`);
  await a.waitFor(`codexWalk.walk.hops.length === 1 && !!document.querySelector(".travel-hop")`, 8000);
  const dl = JSON.parse(await drawnLegs(wr[k]));
  const hop0 = dl.hops[0], prevWp = wr[k - 1];
  check("bestorder: travel: the map draws the hop from the waypoint before to the grace, dashed violet", dl.hops.length === 1 && dl.hopEls === 1 && dl.rings === 1
    && hop0.to.x === 3600 && hop0.to.y === 7300 && hop0.from.x === prevWp.x && hop0.from.y === prevWp.y && dl.stroke === "#b86bff" && !!dl.dash, JSON.stringify(dl));
  check("bestorder: travel: the walk to the waypoint starts at the grace, not at the waypoint before", dl.starts.length === 1
    && Math.hypot(dl.starts[0][0] - 3600, dl.starts[0][1] - 7300) < 25 && Math.hypot(dl.starts[0][0] - prevWp.x, dl.starts[0][1] - prevWp.y) > 25, JSON.stringify(dl));
  // Spoiler-free: the same grace not discovered is not named.
  let hidden = await a.eval(`(() => { const P = codexPlaces.places; const f = P.found; P.found = new Set(); const t = codexWalk.travelText(codexWalk.travelLeg(activeRoute(), ${k})); P.found = f; return t; })()`);
  await check("bestorder: travel: a grace not discovered is not named", async () => { hidden = await a.eval(`(() => { const P = codexPlaces.places; const f = P.found; P.found = new Set(); const t = codexWalk.travelText(codexWalk.travelLeg(activeRoute(), ${k})); P.found = f; return t; })()`); return /^Travel to a Site of Grace, then \d+ m on foot$/.test(hidden); }, () => hidden);
  // The bar: the guide's planned travel ("foot_m") is said the same way.
  let bar = await a.eval(`(() => { const v = guide.view; const was = v.target; v.target = { route: "r", waypoint: 9, fast_travel: { grace: 531, name: null, foot_m: 120, distance_m: 90 } };
    const t = fastTravelText({ id: "r" }, { id: 9 }); v.target = { route: "r", waypoint: 9, fast_travel: { grace: 531, name: "Lit Grace", distance_m: 90 } };
    const u = fastTravelText({ id: "r" }, { id: 9 }); v.target = was; return t + " | " + u; })()`);
  await check("bestorder: travel: the bar says the route's travel, the suggestion as before", async () => { bar = await a.eval(`(() => { const v = guide.view; const was = v.target; v.target = { route: "r", waypoint: 9, fast_travel: { grace: 531, name: null, foot_m: 120, distance_m: 90 } };
    const t = fastTravelText({ id: "r" }, { id: 9 }); v.target = { route: "r", waypoint: 9, fast_travel: { grace: 531, name: "Lit Grace", distance_m: 90 } };
    const u = fastTravelText({ id: "r" }, { id: 9 }); v.target = was; return t + " | " + u; })()`); return bar === "Travel to a Site of Grace, then 120 m on foot | Fast travel to Lit Grace (90 m from it)"; }, () => bar);
  // The whole bar, with a made-up walk from here that has a drop and a
  // closed way: before the warp the travel leads and they are not said;
  // after it (no travel left) and with the suggestion by length, as ever.
  let bars = JSON.parse(await a.eval(`(() => {
    const r = activeRoute(), n = r.waypoints[r.next], was = guide.view.target, at = plan.player, walk = codexWalk.guide;
    plan.player = { name: n.map || "overworld", x: n.x + 100, y: n.y, live: true };
    let blocked = { id: "x", kind: "locked" };
    codexWalk.guide = () => ({ found: true, rest: 2340, via: [], endsOff: 0,
      notes: [{ kind: "drop", down_m: 14, hp_pct: 0 }], blocked });
    const read = (fast_travel) => {
      guide.view.target = fast_travel && { route: r.id, waypoint: n.id, fast_travel };
      updateGuide();
      return { text: $("hud-text").textContent, gate: !$("hud-gate").hidden, ft: $("hud-ft").hidden ? "" : $("hud-ft").textContent, title: $("hud").title };
    };
    const g = { grace: 531, map: "overworld", x: 0, y: 0, distance_m: 90 };
    const out = { before: read({ ...g, name: "Lit Grace", foot_m: 151 }), unnamed: read({ ...g, name: null, foot_m: 151 }),
      after: read(null), far: read({ ...g, name: "Lit Grace" }), name: wpTitle(r, r.next) };
    blocked = null;
    out.open = read(null);
    codexWalk.guide = walk; plan.player = at; guide.view.target = was; updateGuide();
    return JSON.stringify(out);
  })()`));
  await check("bestorder: travel: before the warp the bar leads with the travel, without the walk's notes",
    async () => { bars = JSON.parse(await a.eval(`(() => {
    const r = activeRoute(), n = r.waypoints[r.next], was = guide.view.target, at = plan.player, walk = codexWalk.guide;
    plan.player = { name: n.map || "overworld", x: n.x + 100, y: n.y, live: true };
    let blocked = { id: "x", kind: "locked" };
    codexWalk.guide = () => ({ found: true, rest: 2340, via: [], endsOff: 0,
      notes: [{ kind: "drop", down_m: 14, hp_pct: 0 }], blocked });
    const read = (fast_travel) => {
      guide.view.target = fast_travel && { route: r.id, waypoint: n.id, fast_travel };
      updateGuide();
      return { text: $("hud-text").textContent, gate: !$("hud-gate").hidden, ft: $("hud-ft").hidden ? "" : $("hud-ft").textContent, title: $("hud").title };
    };
    const g = { grace: 531, map: "overworld", x: 0, y: 0, distance_m: 90 };
    const out = { before: read({ ...g, name: "Lit Grace", foot_m: 151 }), unnamed: read({ ...g, name: null, foot_m: 151 }),
      after: read(null), far: read({ ...g, name: "Lit Grace" }), name: wpTitle(r, r.next) };
    blocked = null;
    out.open = read(null);
    codexWalk.guide = walk; plan.player = at; guide.view.target = was; updateGuide();
    return JSON.stringify(out);
  })()`)); return bars.before.text === `${bars.name} · travel to Lit Grace, then 151 m on foot` && !bars.before.gate && bars.before.ft === "" && bars.before.title === ""; },
    () => JSON.stringify(bars.before));
  check("bestorder: travel: the bar does not name a grace not discovered",
    bars.unnamed.text === `${bars.name} · travel to a Site of Grace, then 151 m on foot` && bars.unnamed.ft === "", JSON.stringify(bars.unnamed));
  check("bestorder: travel: after the warp the bar is the walk again, with its notes",
    bars.after.text === `${bars.name} · 2.34 km on foot to a closed way` && bars.after.gate && bars.after.ft === ""
    && bars.open.text.startsWith(`${bars.name} · 2.34 km on foot · One-way drop ahead (about 14 m)`), JSON.stringify([bars.after, bars.open]));
  check("bestorder: travel: the suggestion by length leaves the bar's text as it was",
    bars.far.text === bars.after.text && bars.far.ft === "Fast travel to Lit Grace (90 m from it)", JSON.stringify(bars.far));
  // A click on the leg offers stage 55's travel to that grace.
  const offered = await a.eval(`(() => { const v = codexTravel.view(); return !!(v && v.offered && v.button); })()`);
  await a.clickSel(".wp-travel-leg");
  await sleep(300);
  const offer = await a.eval(`!!document.querySelector(".wp-travel .travel-row")`);
  let t4c = await toastText();
  await check("bestorder: travel: a click on the leg offers the grace travel (or says why not)", async () => { t4c = await toastText(); return offered ? offer : !offer && /^Travel from the page is/.test(t4c); }, () => `${offered} ${offer} ${t4c}`);
  // A manual edit that changes the leg drops the mark.
  await a.eval(`editRoute((c) => { const i = c.waypoints.findIndex((w) => w.travel); const [w] = c.waypoints.splice(i, 1); c.waypoints.push(w); }); 0`);
  await a.idle();
  const after = JSON.parse(await a.eval(`JSON.stringify(activeRoute().waypoints)`));
  const moved = after.find((w) => w.id === wr[k].id);
  const fits = after.indexOf(moved) > 0 && after[after.indexOf(moved) - 1].id === mark.after;
  check("bestorder: travel: a reorder by hand drops a mark that no longer fits", fits || !moved.travel, JSON.stringify(after));
  // Stage 62: travel off, Best order marks nothing: the old walking line.
  await setTravel(false);
  await a.clickSel("#route-best");
  await a.waitFor(`!activeRoute().waypoints.some((w) => w.travel)`, 10000);
  await a.eval(`codexWalk.drawLegs(); 0`);
  const offWr = JSON.parse(await a.eval(`JSON.stringify(activeRoute().waypoints)`));
  const offAt = offWr.findIndex((w) => w.id === wr[k].id);
  await a.waitFor(`codexWalk.walk.hops.length === 0 && !document.querySelector(".travel-hop") && codexWalk.walk.legs.length > 0`, 8000);
  const off = JSON.parse(await drawnLegs(offWr[offAt]));
  const offPrev = offWr[offAt - 1];
  check("bestorder: travel off: no hop, the walk to the waypoint comes from the waypoint before", off.hops.length === 0 && off.hopEls === 0 && off.rings === 0
    && (!offPrev || off.starts.some((q) => Math.hypot(q[0] - offPrev.x, q[1] - offPrev.y) < 25)), JSON.stringify(off));
  await setTravel(true);
  await a.eval(`plan.undoOrder = null; codexSelect.renderBest(); 0`);

  // 5. One new waypoint where it adds the least walking.
  const line = await post("/api/routes", { name: "Line", radius_m: 5, waypoints: [
    { name: "W1", x: 3700, y: 7100 }, { name: "S2", x: 3760, y: 7380 }, { name: "FE", x: 3850, y: 7380 }] });
  await post("/api/active", { route: line.id });
  await a.waitFor(`activeRoute()?.name === "Line"`, 5000);
  await a.idle();
  await a.clickSel("#mode-wp");
  await a.eval(`map.fitBounds([ll(3620, 7060), ll(3900, 7420)], { animate: false }); 0`);
  await sleep(400);
  await a.clickMap({ x: 3762, y: 7236 });
  await a.waitFor("activeRoute().waypoints.length === 4", 10000);
  await a.idle();
  await a.clickSel("#mode-wp");
  r = route(await a.data());
  let t5 = await toastText();
  await check("bestorder: a map click goes between the two it fits", async () => { t5 = await toastText(); return names(r).join() === "W1,,S2,FE"
    && t5 === "Added this spot as waypoint 2 of 4, between “W1” and “S2”."; }, () => `${names(r).join()} | ${t5}`);
  // The setting: always at the end.
  await a.clickSel("#tab-guide");
  await a.clickSel("#guide-insert");
  await a.waitFor("guide.view.settings.insert_best === false", 5000);
  await a.idle();
  const conf = readFileSync(join(dataDir, "config.toml"), "utf8");
  await a.eval(`codexPlan.addToRoute({ name: "Late", x: 3762, y: 7226, map: "overworld" }); 0`);
  await a.waitFor("activeRoute().waypoints.length === 5", 10000);
  await a.idle();
  r = route(await a.data());
  await check("bestorder: with the setting off it goes to the end, saved", async () => names(r).at(-1) === "Late" && /insert_best = false/.test(conf)
    && (await toastText()) === "Added “Late” to the route.", async () => `${names(r).join()} | ${await toastText()}`);
  await a.clickSel("#guide-insert");
  await a.waitFor("guide.view.settings.insert_best === true", 5000);
  await a.idle();
  // No distances: at the end, and said why.
  await a.eval(`codexPlan.addToRoute({ name: "Shadow spot", x: 5400, y: 4900, map: "dlc" }); 0`);
  await a.waitFor("activeRoute().waypoints.length === 6", 10000);
  await a.idle();
  const t6 = await toastText();
  r = route(await a.data());
  await check("bestorder: no graph for its map: at the end, and why", async () => { r = route(await a.data()); return names(r).at(-1) === "Shadow spot"
    && t6 === "Added “Shadow spot” at the end: the walking paths are not built for its map."; }, () => t6);
  await a.eval(`codexPlan.addToRoute({ name: "Island", x: 4150, y: 7150, map: "overworld" }); 0`);
  await a.waitFor("activeRoute().waypoints.length === 7", 10000);
  await a.idle();
  let t7 = await toastText();
  await check("bestorder: no walk to it: at the end, and why", async () => { t7 = await toastText(); return t7 === "Added “Island” at the end: no walk to it is known."; }, () => t7);

  // 5b. Stage 62: a single new waypoint is placed with travel too: next
  // to the lit grace, far from the route, its leg travels and is marked
  // like Best order's; with travel off it is walked and not marked.
  const hop = await post("/api/routes", { name: "Hop", radius_m: 5, waypoints: [{ name: "Far east", x: 3850, y: 7100 }] });
  await post("/api/active", { route: hop.id });
  await a.waitFor(`activeRoute()?.name === "Hop"`, 5000);
  await a.idle();
  // Without a live player (planning outside the game; the preview's
  // player circles near the grace and would make the first slot best):
  // the slots are before and after the route's one waypoint.
  await a.eval(`window.__player = plan.player; plan.player = null; codexPlan.addToRoute({ name: "By the grace", x: 3610, y: 7310, map: "overworld" }); 0`);
  await a.waitFor("activeRoute().waypoints.length === 2", 10000);
  await a.idle();
  await a.eval(`if (!plan.player) plan.player = window.__player; 0`);
  const t8 = await toastText();
  const hw = JSON.parse(await a.eval(`JSON.stringify(activeRoute().waypoints)`));
  const hm = hw[1] && hw[1].travel;
  check("bestorder: travel: a single new waypoint gets the travel leg, marked like Best order's",
    hw.map((w) => w.name).join() === "Far east,By the grace" && !!hm && hm.grace === 531 && hm.after === hw[0].id && hm.foot_m > 0,
    JSON.stringify(hw));
  check("bestorder: travel: the toast says the end has the least walking and travel",
    t8 === "Added “By the grace” as waypoint 2 of 2, at the end: the least walking and travel there.", t8);
  await a.waitFor(`!!document.querySelector(".wp-travel")`, 5000);
  let hopLeg = await text(a, ".wp-travel");
  await check("bestorder: travel: the route list shows the new waypoint's travel", async () => { hopLeg = await text(a, ".wp-travel"); return new RegExp(`^Travel to Lit Grace, then ${hm && hm.foot_m} m on foot$`).test(hopLeg); }, () => hopLeg);
  await setTravel(false);
  await a.eval(`codexPlan.addToRoute({ name: "Walked there", x: 3612, y: 7312, map: "overworld" }); 0`);
  await a.waitFor("activeRoute().waypoints.length === 3", 10000);
  await a.idle();
  let hw2 = JSON.parse(await a.eval(`JSON.stringify(activeRoute().waypoints)`));
  await check("bestorder: travel off: a single new waypoint is not marked", async () => { hw2 = JSON.parse(await a.eval(`JSON.stringify(activeRoute().waypoints)`)); return !hw2.find((w) => w.name === "Walked there").travel; }, () => JSON.stringify(hw2));
  await setTravel(true);

  // 5c. Stage 63: an insertion that makes travel available on later legs
  // saves those marks too. The server's answer is made up here: no travel
  // into or out of the new waypoint, two later legs. Its indices count the
  // unfinished stops before the insertion; the done stop before the first
  // of those legs is the waypoint its mark comes after.
  const later = await post("/api/routes", { name: "Later", radius_m: 5, waypoints: [
    { name: "First", x: 3700, y: 7100 }, { name: "Second", x: 3760, y: 7380 }, { name: "Ticked", x: 3800, y: 7380 },
    { name: "Fourth", x: 3850, y: 7380 }, { name: "Fifth", x: 3850, y: 7100 }] });
  await post(`/api/routes/${later.id}/progress`, { action: "toggle", waypoint: later.waypoints[2].id });
  await post("/api/active", { route: later.id });
  await a.waitFor(`activeRoute()?.name === "Later" && activeRoute().progress.length === 1`, 5000);
  await a.idle();
  await a.eval(`(() => {
    const real = window.fetch;
    window.__order = { real, asked: [] };
    window.fetch = (url, opts) => {
      const body = url === "/api/path/order" && opts && opts.body ? JSON.parse(opts.body) : null;
      if (!body || !body.insert) return real(url, opts);
      window.__order.asked.push(body);
      return Promise.resolve(new Response(JSON.stringify({ at: 1, added_m: 0, at_end_m: 50,
        travel_later: [[2, { grace: 531, foot_m: 120.4, unlocks: [0,4] }], [3, { grace: 531, foot_m: 80.6, unlocks: [4] }]] }),
        { status: 200, headers: { "Content-Type": "application/json" } }));
    };
  })(); 0`);
  // (Off the preview player's circle: 6 m from it, a late position ticked it.)
  await a.eval(`codexPlan.addToRoute({ name: "Unlock", x: 3780, y: 7240, map: "overworld" }); 0`);
  await a.waitFor("activeRoute().waypoints.length === 6", 10000);
  await a.idle();
  let asked = JSON.parse(await a.eval(`(() => { window.fetch = window.__order.real; return JSON.stringify(window.__order.asked); })()`));
  await check("bestorder: travel later: the insertion is asked over the unfinished stops", async () => { asked = JSON.parse(await a.eval(`(() => { window.fetch = window.__order.real; return JSON.stringify(window.__order.asked); })()`)); return asked.length === 1
    && asked[0].travel === true && asked[0].points.map((p) => `${p.x},${p.y}`).join(" ") === "3700,7100 3760,7380 3850,7380 3850,7100"; },
    () => JSON.stringify(asked));
  // As the server keeps it, not the page's copy.
  const lr = (await a.data()).routes.find((x) => x.id === later.id);
  const lw = lr.waypoints;
  check("bestorder: travel later: the new waypoint goes in, the done stop stays done",
    lw.map((w) => w.name).join() === "First,Unlock,Second,Ticked,Fourth,Fifth"
    && lr.progress.length === 1 && lr.progress[0].waypoint === lw[3].id, JSON.stringify(lr));
  const markOf = (w) => w && w.travel ? `${w.name}:${w.travel.grace},${w.travel.foot_m},${w.travel.after}` : null;
  check("bestorder: later travel depends on the inserted stop", lw[4].travel?.unlocks?.join() === [lw[0].id, lw[1].id].join() && lw[5].travel?.unlocks?.join() === String(lw[1].id));
  const saved = lw.map(markOf).filter(Boolean).join(" ");
  check("bestorder: travel later: both later legs are saved as travel, after the waypoint right before (the done one too)",
    saved === `Fourth:531,120,${lw[3]?.id} Fifth:531,81,${lw[4]?.id}`, saved || JSON.stringify(lw));
  await a.waitFor(`document.querySelectorAll(".wp-travel").length === 2`, 5000);
  let laterRows = await a.eval(`[...document.querySelectorAll(".wp-travel")]
    .map((e) => e.closest(".wp-row").dataset.id + ":" + e.textContent).join(" | ")`);
  await check("bestorder: travel later: the route list shows both legs",
    async () => { laterRows = await a.eval(`[...document.querySelectorAll(".wp-travel")]
    .map((e) => e.closest(".wp-row").dataset.id + ":" + e.textContent).join(" | ")`); return laterRows === `${lw[4]?.id}:Travel to Lit Grace, then 120 m on foot | ${lw[5]?.id}:Travel to Lit Grace, then 81 m on foot`; }, () => laterRows);

  // Only the local end of a hop between maps belongs on each map.
  const across = await post("/api/routes", { name: "Across maps", radius_m: 5, waypoints: [
    { id: 1, name: "Shadow spot", map: "dlc", x: 5400, y: 4900 },
    { id: 2, name: "West", x: 3700, y: 7100, travel: { grace: 531, after: 1, foot_m: 230 } }] });
  await post("/api/active", { route: across.id });
  await a.waitFor('activeRoute()?.name === "Across maps" && codexWalk.walk.hops[0]?.from.map === "dlc"', 8000);
  for (const [name, x, y, mark, label] of [
    ["dlc", 5400, 4900, "travel-depart", "Travel to Overworld"],
    ["overworld", 3600, 7300, "travel-grace", "Arrive from Realm of Shadow"],
  ]) {
    await a.eval(`pickMap("${name}"); map.setView(ll(${x}, ${y}), 0, { animate: false }); 0`);
    await a.idle();
    await check(`bestorder: travel: ${label} at the local endpoint only, without a line`, async () => await a.waitFor(`(() => {
      const marks = document.querySelectorAll(".travel-depart, .travel-grace");
      const labels = document.querySelectorAll(".travel-label");
      const p = map.latLngToContainerPoint(ll(${x}, ${y})), box = map.getContainer().getBoundingClientRect();
      const m = marks[0]?.getBoundingClientRect();
      return marks.length === 1 && marks[0].classList.contains("${mark}") && marks[0].getAttribute("stroke") === "#b86bff"
        && Math.hypot(m.x + m.width / 2 - box.x - p.x, m.y + m.height / 2 - box.y - p.y) < 2
        && labels.length === 1 && labels[0].textContent === "${label}" && !document.querySelector(".travel-hop");
    })()`, 2500));
    await shot(a, `page-bestorder-${mark}.png`);
  }
  await a.eval('$("route-legs").click(); 0');
  await check("bestorder: hiding legs clears travel marks and labels", async () => await a.waitFor('!document.querySelector(".travel-label, .travel-depart, .travel-grace")', 2500));

  // 6. A line says when a shorter order is available. Every question is
  // counted and its answer kept; `hold` keeps the next answers back.
  await setTravel(false);
  await a.eval(`(() => {
    const real = window.fetch;
    const s = window.__shorter = { real, asked: 0, answers: [], hold: null };
    window.fetch = async (url, opts) => {
      if (url !== "/api/path/order" || JSON.parse(opts.body).insert) return real(url, opts);
      s.asked++;
      const res = await real(url, opts);
      s.answers.push(await res.clone().json());
      await s.hold;
      return res;
    };
  })(); 0`);
  const asks = () => a.eval("__shorter.asked");
  // Longer than the page waits before it asks.
  const settle = async () => { await a.idle(); await sleep(1500); };
  const lineText = () => a.eval(`$("route-shorter").hidden ? null : $("route-shorter").textContent`);
  const shorter = await post("/api/routes", { name: "Shorter", radius_m: 5, waypoints: [
    { name: "West", x: 3700, y: 7100 }, { name: "East", x: 3850, y: 7100 }] });
  await post("/api/active", { route: shorter.id });
  await a.waitFor(`activeRoute()?.name === "Shorter"`, 5000);
  await settle();
  await check("bestorder: shorter: choosing a route asks nothing", async () => (await asks()) === 0 && (await lineText()) === null, async () => `${await asks()}`);
  // Two quick changes, the last one far back west: one question.
  const append = (name, x, y) => `codexPlan.queue.then(() => 0), editRoute((c) => {
    c.waypoints.push({ id: 0, name: ${JSON.stringify(name)}, x: ${x}, y: ${y}, map: "overworld" }); })`;
  await a.eval(`${append("West again", 3700, 7130)}; 0`);
  await a.eval(`${append("West too", 3720, 7110)}; 0`);
  await a.waitFor(`!$("route-shorter").hidden`, 10000);
  await settle();
  const said = await lineText();
  const last = await a.eval(`(() => { const o = __shorter.answers.at(-1); return o && fmtDistance(o.given_length_m - o.length_m); })()`);
  await check("bestorder: shorter: a change for the worse says what a better order saves, asked once",
    async () => said === `A shorter order is available: saves ${last}.` && (await asks()) === 1, async () => `${said} | ${last} | ${await asks()}`);
  await a.clickSel("#tab-route");
  await shot(a, "page-bestorder-shorter.png");
  // A name is no change of the order.
  await a.eval(`editRoute((c) => { c.name = "Shorter still"; }); 0`);
  await settle();
  await check("bestorder: shorter: a new name keeps the line and asks nothing", async () => (await lineText()) === said && (await asks()) === 1);
  await a.clickSel("#route-best");
  await a.waitFor(`!$("route-best-undo").hidden`, 10000);
  await settle();
  await check("bestorder: shorter: Best order takes the line away, and asks only its own question",
    async () => (await lineText()) === null && (await asks()) === 2, async () => `${await lineText()} | ${await asks()}`);
  await a.clickSel("#route-best-undo");
  await settle();
  await check("bestorder: shorter: Undo asks nothing", async () => (await lineText()) === null && (await asks()) === 2, async () => `${await asks()}`);
  // Reached, skipped, reset: the line goes, nothing is asked.
  await a.eval(`${append("Once more", 3710, 7140)}; 0`);
  await a.waitFor(`!$("route-shorter").hidden`, 10000);
  const before6 = await asks();
  await a.eval(`progress({ action: "toggle", waypoint: activeRoute().waypoints[0].id }); 0`);
  await settle();
  await check("bestorder: shorter: a waypoint reached takes the line away, no question",
    async () => (await lineText()) === null && (await asks()) === before6, async () => `${await lineText()} | ${await asks()}`);
  await a.eval(`progress({ action: "set_next", waypoint: activeRoute().waypoints[2].id }); 0`);
  await settle();
  await a.eval(`progress({ action: "reset" }); 0`);
  await settle();
  await check("bestorder: shorter: skipping and resetting ask nothing", async () => (await asks()) === before6, async () => `${await asks()}`);
  // An answer that comes after a waypoint was reached is not shown.
  await a.eval(`__shorter.hold = new Promise((r) => { __shorter.release = r; }); ${append("Late answer", 3730, 7120)}; 0`);
  await a.waitFor(`__shorter.answers.length === ${before6 + 1}`, 10000);
  await a.eval(`progress({ action: "toggle", waypoint: activeRoute().waypoints[0].id }); 0`);
  await a.idle();
  // Held, and an edit still goes through: the question waits for nobody.
  const n6 = await a.eval("activeRoute().waypoints.length");
  await a.eval(`editRoute((c) => { c.name = "Not held up"; }); 0`);
  await check("bestorder: shorter: an edit does not wait for the answer", async () => await a.waitFor(`activeRoute().name === "Not held up"`, 3000));
  await a.eval(`__shorter.release(); __shorter.hold = null; 0`);
  await settle();
  await check("bestorder: shorter: a late answer is not shown", async () => (await lineText()) === null
    && (await a.eval("activeRoute().waypoints.length")) === n6, async () => `${await lineText()}`);
  // The place of the last death, gone because the player is there, is a
  // waypoint reached: the server takes it out of the route.
  const before7 = await asks();
  await a.eval(`(() => {
    const data = plan.data, player = plan.player, r = activeRoute();
    const death = { id: 99, name: "", x: 3650, y: 7250, map: "overworld", death: true };
    plan.data = { ...data, routes: data.routes.map((x) => (x.id === r.id ? { ...r, waypoints: [death, ...r.waypoints] } : x)) };
    codexSelect.watchRoute();
    plan.player = { name: "overworld", x: death.x, y: death.y, live: true };
    plan.data = data;
    codexSelect.watchRoute();
    plan.player = player;
  })(); 0`);
  await settle();
  await check("bestorder: shorter: the place of death reached asks nothing", async () => (await asks()) === before7, async () => `${await asks()}`);
  await a.eval("window.fetch = __shorter.real; 0");
  await setTravel(true);
  await a.close();
}

// --- pad: the page with a controller and with keys only (stage 54) ----------------------

// A stand-in for navigator.getGamepads: one DualSense, not plugged in at
// first. The test sets its buttons and sticks.
const PAD_STUB = `window.__pad = { id: "DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)",
  index: 0, connected: false, mapping: "standard", axes: [0, 0, 0, 0],
  buttons: Array.from({ length: 18 }, () => ({ pressed: false, value: 0 })) };
  window.__mouse = { id: "ROG CHAKRAM (Vendor: 0b05 Product: 18e5)", index: 1, connected: false, mapping: "", axes: [-1, -1, 0, 0],
    buttons: [{ pressed: false, value: 0 }] };
  navigator.getGamepads = () => [window.__pad.connected ? window.__pad : null, window.__mouse.connected ? window.__mouse : null, null, null];`;
const BTN = { a: 0, b: 1, x: 2, y: 3, lb: 4, rb: 5, lt: 6, rt: 7, select: 8, start: 9, l3: 10, r3: 11, up: 12, down: 13, left: 14, right: 15 };

// Every control of `root` reached from one of them by the four directions;
// those that are not, by name. The map is a place to arrive at (on it the
// directions pan).
const UNREACHED = (root) => `(() => {
  const root = ${root};
  const all = codexPad.candidates(root);
  const mapBox = map.getContainer();
  const seen = new Set([all[0]]), queue = [all[0]];
  while (queue.length) {
    const a = queue.shift();
    for (const d of ["up", "down", "left", "right"]) {
      if ((d === "left" || d === "right") && a.matches('input[type="number"], #lb-divider')) continue;
      const to = codexPad.neighbour(a, d, { root });
      if (to && !seen.has(to)) { seen.add(to); if (to !== mapBox) queue.push(to); }
    }
  }
  return { n: all.length, missed: all.filter((e) => !seen.has(e) && e !== mapBox)
    .map((e) => { const r = e.getBoundingClientRect();
      return (e.id || e.getAttribute("aria-label") || e.textContent.trim().slice(0, 30) || e.className || e.tagName)
        + " @" + [r.left, r.top, r.width, r.height].map(Math.round).join(",") + " in " + (e.closest("[id]")?.id || ""); }) };
})()`;

async function padPhase() {
  const shots = process.env.PAD_SHOTS || "";
  const jpeg = async (page, name, caption) => {
    if (!shots) return;
    await sleep(400);
    const r = await page.call("Page.captureScreenshot", { format: "jpeg", quality: 85 });
    writeFileSync(join(shots, name), Buffer.from(r.result.data, "base64"));
    writeFileSync(join(shots, "captions.txt"), `${name}: ${caption}\n`, { flag: "a" });
  };
  const size = async (page, width, height) => {
    await page.call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1, mobile: false });
    await sleep(400);
  };
  const errors = [];
  const open = async () => {
    const t = await browserTabs.open("about:blank");
    const page = await connect(t);
    page.ws.addEventListener("message", (e) => {
      const msg = JSON.parse(e.data);
      if (msg.method === "Runtime.exceptionThrown") errors.push(msg.params.exceptionDetails.exception?.description || msg.params.exceptionDetails.text);
    });
    await page.call("Page.addScriptToEvaluateOnNewDocument", { source: PAD_STUB });
    await page.activate();
    await size(page, 1280, 800);
    await page.call("Page.navigate", { url: `${base}/?zoom=0` });
    await page.waitFor(`typeof codexPad === "object" && document.getElementById("status").textContent === "Tracking"
      && !!codexPlaces.places.file && !!codexItems.items.file`, OPEN_MS);
    await page.idle();
    return page;
  };
  // One press and one release, each seen by the page's own poll: a time
  // instead is too short on a busy machine (no press) or too long (the
  // direction repeats).
  const press = async (page, name) => {
    await page.eval(`(() => { const b = (on) => { __pad.buttons[${BTN[name]}] = { pressed: on, value: on ? 1 : 0 }; codexPad.poll(); };
      b(true); b(false); })()`);
    await sleep(30);
  };
  const a = await open();
  const tap = async (name, n = 1) => { for (let i = 0; i < n; i++) await press(a, name); };
  const hold = async (axis, value, ms) => {
    await a.eval(`__pad.axes[${axis}] = ${value}; 0`);
    await sleep(ms);
    await a.eval(`__pad.axes[${axis}] = 0; 0`);
    await sleep(90);
  };
  const VK = { Enter: 13, " ": 32, Escape: 27, Tab: 9, PageUp: 33, PageDown: 34, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40 };
  const key = async (k, n = 1) => {
    const code = k === " " ? "Space" : k;
    const typed = k === "Enter" ? "\r" : k === " " ? " " : undefined;
    for (let i = 0; i < n; i++) {
      await a.call("Input.dispatchKeyEvent", { type: typed ? "keyDown" : "rawKeyDown", key: k, code, windowsVirtualKeyCode: VK[k], text: typed });
      await a.call("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: VK[k] });
      await sleep(60);
    }
  };
  const now = () => a.eval(`(() => { const e = document.activeElement; return e ? (e.id || e.getAttribute("aria-label")
    || e.textContent.trim().slice(0, 40) || e.tagName) : ""; })()`);
  const context = () => a.eval("codexPad.context().name");
  const tabNow = () => a.eval(`document.querySelector('#panel .tabs [aria-selected="true"]').id`);
  const centre = () => a.eval(`(() => { const c = map.getCenter(); return { x: c.lng, y: -c.lat, z: map.getZoom() }; })()`);
  const hints = () => a.eval(`$("pad-hints").hidden ? "" : $("pad-hints").textContent`);
  // Moves until the focus is on `sel` (at most `max` steps).
  const walk = async (sel, dirs, max = 40, press = tap) => {
    for (let i = 0; i < max; i++) {
      if (await a.eval(`!!document.activeElement?.matches(${JSON.stringify(sel)})`)) return true;
      await press(dirs[0]);
      if (dirs.length > 1 && i > max / 2) dirs = dirs.slice(1);
    }
    return a.eval(`!!document.activeElement?.matches(${JSON.stringify(sel)})`);
  };
  const post = (path, body, method = "POST") => a.eval(`fetch(${JSON.stringify(path)}, { method: ${JSON.stringify(method)},
    headers: { "Content-Type": "application/json" }, body: ${JSON.stringify(JSON.stringify(body))} }).then((r) => r.json())`);

  // A route with two waypoints and a marker, to have rows to walk through.
  const made = await post("/api/routes", { name: "Pad route" });
  await post(`/api/routes/${made.id}`, { rev: made.rev, name: "Pad route", radius_m: 5, waypoints: [
    { id: 0, name: "Alpha", x: CX + 200, y: CY - 30, map: "overworld" },
    { id: 0, name: "Beta", x: CX + 240, y: CY + 30, map: "overworld" }] }, "PUT");
  await post("/api/active", { route: made.id });
  await post("/api/markers", { label: "Camp", x: CX - 150, y: CY + 120, map: "overworld", color: "gold" });
  await a.waitFor(`codexPlan.data.markers.length === 1 && activeRoute()?.waypoints.length === 2`);

  // 1. Mouse only: nothing of it shows.
  await a.clickSel("#tab-route");
  await check("pad: with the mouse no hint bar, ring or cross", async () => await a.eval(`$("pad-hints").hidden && $("pad-cursor").hidden
    && !document.body.classList.contains("navving")`));
  await check("pad: the page has the focus in the test", async () => await a.eval("document.hasFocus() && document.visibilityState === 'visible'"));

  // 2. The controller: seen from its first button; PlayStation names.
  await a.eval("__pad.connected = true; document.activeElement.blur(); 0");
  await sleep(100);
  await tap("down");
  let h = await hints();
  await check("pad: a button shows the hint bar with PlayStation names", async () => { h = await hints(); return /✕\s*Select/.test(h) && h.includes("L1") && h.includes("PlayStation buttons"); }, () => h);
  await check("pad: the focus is on a control", async () => await a.eval("document.activeElement !== document.body"), async () => await now());

  // Steam may send the same press as a key too: it acts once.
  // (One after the other, each once the page has it. Held for longer than
  // the page waits before it repeats, on a busy machine, it is no single
  // press: once more then.)
  for (let i = 0, held = Infinity; i < 20 && held > 300; i++) {
    await a.eval(`$("tab-route").focus(); __pad.buttons[13] = { pressed: true, value: 1 }; window.__at = performance.now(); codexPad.poll(); 0`);
    await a.call("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "ArrowDown", code: "ArrowDown", windowsVirtualKeyCode: 40 });
    await a.call("Input.dispatchKeyEvent", { type: "keyUp", key: "ArrowDown", code: "ArrowDown", windowsVirtualKeyCode: 40 });
    held = await a.eval(`__pad.buttons[13] = { pressed: false, value: 0 }; codexPad.poll(); performance.now() - __at`);
  }
  await check("pad: a press that arrives as a button and as a key moves once", async () => (await now()) === "tab-markers"
    && (await tabNow()) === "tab-route", async () => `${await now()} ${await tabNow()}`);

  // 3. LB and RB: the sidebar's tabs.
  await tap("rb");
  const t1 = await tabNow();
  await tap("rb", 2);
  const t2 = await tabNow();
  await tap("lb");
  const t3 = await tabNow();
  await check("pad: RB and LB switch the sidebar tabs", async () => t1 === "tab-markers" && t2 === "tab-places" && t3 === "tab-items" && (await now()) === "tab-items",
    `${t1} ${t2} ${t3}`);

  // 4. The D-pad: from the tabs into the pane, down it, back.
  await tap("lb", 2);
  await check("pad: back to the Route tab", async () => (await tabNow()) === "tab-route");
  await tap("right");
  await check("pad: right from a tab goes into its pane", async () => await a.eval(`!!document.activeElement.closest("#pane-route, .drawer")`), async () => await now());
  const reached = await walk("#route-new", ["down"], 6) || await walk("#route-new", ["up", "left"], 8);
  check("pad: the D-pad walks the pane", reached, await now());
  await tap("down");
  const below = await now();
  await check("pad: down goes to the next control below", async () => below !== "route-new" && await a.eval(`!!document.activeElement.closest("#panel")`), below);
  await tap("b");
  await check("pad: B in a pane goes to its tab", async () => (await now()) === "tab-route", async () => await now());

  // 5. The stick moves too; a ring is drawn round the focus.
  await hold(1, 1, 120);
  await check("pad: the left stick moves the focus", async () => (await now()) !== "tab-route", async () => await now());
  await check("pad: the focus has a ring", async () => await a.eval(`getComputedStyle(document.activeElement).outlineWidth === "3px"`));
  await tap("b");
  await sleep(200);
  await check("pad: B on the tabs closes the panel, to the map", async () => await a.eval(`document.body.classList.contains("panel-closed")`)
    && (await context()) === "map", async () => await context());
  await tap("y");
  await sleep(200);
  await check("pad: Y opens the panel again", async () => await a.eval(`!document.body.classList.contains("panel-closed")
    && !!document.activeElement.closest("#panel")`), async () => await now());
  await a.eval(`$("tab-route").focus(); 0`);

  // 6. A list in place of a drop-down.
  await walk("#route-select", ["right", "down"], 4);
  if (!(await a.eval(`document.activeElement.id === "route-select"`))) await a.eval(`$("route-select").focus(); 0`);
  await tap("a");
  await check("pad: A on the route list opens a list to pick from", async () => (await context()) === "picker"
    && await a.eval(`document.querySelectorAll("#pad-picker .pad-options button").length === $("route-select").options.length`));
  await jpeg(a, "pad-picker.jpg", "A on the route drop-down: the page's own list, moved through with the D-pad");
  await tap("b");
  await check("pad: B closes the list, the focus back", async () => (await a.eval(`!$("pad-picker")`)) && (await now()) === "route-select", async () => await now());

  // 7. A waypoint row: its tools by A, a move down, the focus kept.
  await a.eval(`document.querySelector(".wp-row .wp-more").focus(); 0`);
  await tap("a");
  await walk(".wp-down", ["down", "right", "left"], 6);
  if (!(await a.eval(`document.activeElement.matches(".wp-down")`))) await a.eval(`document.querySelector(".wp-row .wp-down").focus(); 0`);
  await tap("a");
  await a.waitFor(`activeRoute().waypoints[1].name === "Alpha"`, 5000);
  await sleep(600);
  await check("pad: a row's Down moves the waypoint and the focus stays in that row", async () => await a.eval(`activeRoute().waypoints[1].name === "Alpha"
    && document.activeElement.closest(".wp-row")?.querySelector(".wp-name").value === "Alpha"`), async () => await now());

  // 8. LT and RT: the maps.
  await tap("rt");
  const m1 = await a.eval("shownMap");
  await tap("lt");
  let m2 = await a.eval("shownMap");
  await check("pad: RT and LT switch the maps", async () => { m2 = await a.eval("shownMap"); return m1 === "underground" && m2 === "overworld"; }, () => `${m1} ${m2}`);

  // 9. Y: the map, with a cross; the right stick pans, Y held zooms.
  await a.eval(`followBox.checked = true; map.setView(ll(${CX}, ${CY}), 0, { animate: false }); 0`);
  await tap("y");
  await check("pad: Y goes to the map and its cross", async () => (await context()) === "map" && await a.waitFor(`!$("pad-cursor").hidden`, 1000), async () => await context());
  h = await hints();
  await check("pad: the map's hints", async () => { h = await hints(); return h.includes("Go here") && h.includes("Right stick"); }, () => h);
  const c0 = await centre();
  await hold(2, 1, 400);
  const c1 = await centre();
  await check("pad: the right stick pans and stops following", async () => c1.x > c0.x + 100 && Math.abs(c1.y - c0.y) < (c1.x - c0.x) / 3 // (it follows the walk until then)
    && await a.eval("!followBox.checked"), `${c0.x.toFixed(0)} → ${c1.x.toFixed(0)}`);
  await tap("down");
  let c2 = await centre();
  await check("pad: the D-pad pans on the map", async () => { c2 = await centre(); return c2.y > c1.y + 20; }, () => `${c1.y.toFixed(0)} → ${c2.y.toFixed(0)}`);
  await a.eval(`__pad.buttons[3] = { pressed: true, value: 1 }; 0`);
  await sleep(90);
  await hold(3, -1, 250);
  await a.eval(`__pad.buttons[3] = { pressed: false, value: 0 }; 0`);
  await sleep(150);
  const c3 = await centre();
  await check("pad: Y held and the stick up zooms in, and stays on the map", async () => c3.z > c2.z && (await context()) === "map", `${c2.z} → ${c3.z}`);
  await a.eval(`__pad.axes[2] = 0.1; 0`);
  await sleep(300);
  await a.eval(`__pad.axes[2] = 0; 0`);
  await check("pad: a resting stick's drift moves nothing", async () => Math.abs((await centre()).x - c3.x) < 0.5);

  // A mouse that counts as a joystick too, its stick read as held up and
  // left until it is first touched.
  await a.eval("__mouse.connected = true; 0");
  await sleep(400);
  let rest1 = await centre();
  await check("pad: a second device's stick that was never at rest moves nothing", async () => { rest1 = await centre(); return Math.abs(rest1.x - c3.x) < 0.5 && Math.abs(rest1.y - c3.y) < 0.5; },
    () => JSON.stringify([c3, rest1]));
  await hold(0, 1, 300);
  let rest2 = await centre();
  await check("pad: the controller's left stick works beside it", async () => { rest2 = await centre(); return rest2.x > rest1.x + 1 && Math.abs(rest2.y - rest1.y) < 0.5; }, () => JSON.stringify([rest1, rest2]));
  await a.eval("__mouse.axes = [0, 0, 0, 0]; 0");
  await sleep(90);
  await a.eval("__mouse.axes[0] = -1; 0");
  await sleep(300);
  await a.eval("__mouse.axes[0] = 0; 0");
  await sleep(90);
  let rest3 = await centre();
  await check("pad: once at rest, that stick counts as any other", async () => { rest3 = await centre(); return rest3.x < rest2.x - 1; }, () => JSON.stringify([rest2, rest3]));
  await a.eval("__mouse.connected = false; 0");

  // 10. A on a marker under the cross: its popup, the focus in it; B back.
  // (The made-up items lie on the places: out of the way.)
  await a.eval(`$("items-show").click(); 0`);
  await a.eval(`map.setView(ll(${CX - 40}, ${CY}), 0, { animate: false }); 0`);
  await sleep(400);
  let label = await text(a, "#pad-cursor .pad-cursor-name");
  await check("pad: the cross names what is under it", async () => { label = await text(a, "#pad-cursor .pad-cursor-name"); return label.includes("Test Grace"); }, () => label);
  await jpeg(a, "pad-map.jpg", "The map with the controller: the cross on a Site of Grace, the hint bar");
  await tap("a");
  await a.waitFor(`codexPad.context().name === "popup" && !!document.activeElement.closest(".leaflet-popup")`, 3000);
  await check("pad: A opens the marker's popup with the focus in it", async () => (await context()) === "popup"
    && await a.eval(`document.querySelector(".leaflet-popup").textContent.includes("Test Grace")
      && !!document.activeElement.closest(".leaflet-popup")`), async () => await now());
  await a.waitFor(`!!document.querySelector(".leaflet-popup .travel-here")?.checkVisibility()`, 4000);
  let inPopup = await a.eval(UNREACHED(`document.querySelector(".leaflet-popup")`));
  await check("pad: every control of the popup is reached by the D-pad", async () => { inPopup = await a.eval(UNREACHED(`document.querySelector(".leaflet-popup")`)); return inPopup.missed.length === 0 && inPopup.n >= 3; }, () => JSON.stringify(inPopup));
  await jpeg(a, "pad-popup.jpg", "A marker's popup opened from the cross: the focus ring on Go here");
  await tap("b");
  await sleep(500);
  await check("pad: B closes the popup and the focus is back on the map", async () => (await context()) === "map", async () => await context());

  // 11. X: "Go here" at an empty spot, then A.
  await a.eval(`map.setView(ll(${CX + 330}, ${CY - 200}), 0, { animate: false }); 0`);
  await sleep(300);
  await check("pad: nothing under the cross here", async () => await a.eval("codexPad.target() === null"));
  await tap("x");
  await a.waitFor(`!!document.activeElement?.matches(".go-here")`, 3000);
  await check("pad: X opens the spot with Go here focused", async () => await a.eval(`document.activeElement.matches(".spot-popup .go-here")`), async () => await now());
  await tap("a");
  await a.waitFor(`activeRoute().waypoints.length === 3`, 5000);
  await a.idle();
  let r = route(await a.data());
  const spot = r.waypoints[r.next];
  check("pad: A sets the waypoint there, as the next one", r.waypoints.length === 3 && near(spot, { x: CX + 330, y: CY - 200 }, 3),
    spot ? fmtP(spot) : "none");
  await sleep(500);
  await check("pad: and the focus is back on the map", async () => (await context()) === "map", async () => await context());

  // 12. Add waypoint: A adds where the cross is; B ends it.
  await a.eval(`setMode("wp", true); map.setView(ll(${CX + 380}, ${CY - 240}), 0, { animate: false }); map.getContainer().focus(); 0`);
  await sleep(300);
  await tap("a");
  await a.waitFor(`activeRoute().waypoints.length === 4`, 5000);
  await check("pad: while adding waypoints A adds one at the cross", async () => await a.eval(`activeRoute().waypoints.length === 4`));
  await tap("b");
  await check("pad: B ends adding", async () => await a.eval(`codexPlan.mode === null`));

  // 13. Select many: two corners, the summary, B.
  await a.eval(`setMode("select", true); map.setView(ll(${CX - 100}, ${CY - 100}), -0.5, { animate: false }); map.getContainer().focus(); 0`);
  await sleep(400);
  await tap("a");
  await hold(2, 1, 500);
  await hold(3, 1, 500);
  await tap("a");
  await a.waitFor(`!$("select-box").hidden`, 3000);
  await check("pad: Select many takes a box by two corners", async () => await a.eval(`!$("select-box").hidden && !!document.activeElement.closest("#select-box")`),
    async () => await text(a, "#select-box .select-summary").catch(() => "no summary"));
  let inOffer = await a.eval(UNREACHED(`$("select-box")`));
  await check("pad: every control of the summary is reached", async () => { inOffer = await a.eval(UNREACHED(`$("select-box")`)); return inOffer.missed.length === 0; }, () => JSON.stringify(inOffer));
  await tap("b");
  await check("pad: B cancels it", async () => await a.eval(`$("select-box").hidden`));
  await a.eval(`setMode("select", true); map.getContainer().focus(); 0`);
  await sleep(200);
  await tap("x");
  await check("pad: X in Select many takes everything in view", async () => await a.waitFor(`!$("select-box").hidden
    && $("select-box").textContent.includes("everything in view")`, 3000));
  await tap("b");

  // The question on a walked route (stage 51): New route or Continue.
  const walked = await a.eval("activeRoute().waypoints.map((w) => w.id)");
  for (const id of walked) await post(`/api/routes/${made.id}/progress`, { action: "toggle", waypoint: id });
  await a.waitFor(`!codexPlan.data.active || activeRoute()?.next === null`, 5000);
  await a.eval(`map.setView(ll(${CX + 330}, ${CY - 200}), 0, { animate: false }); map.getContainer().focus(); 0`);
  await sleep(300);
  await tap("x");
  await a.waitFor(`!!document.activeElement?.matches(".go-here")`, 3000);
  await tap("a");
  await a.waitFor(`!!document.activeElement?.matches(".ask-map .ask-new")`, 3000);
  await check("pad: a walked route asks, with the focus on the question", async () => await a.eval(`document.activeElement.matches(".ask-map .ask-new")`), async () => await now());
  check("pad: and Continue is a step from New route", await walk(".ask-continue", ["down", "right", "left"], 4), await now());
  await tap("b");
  await check("pad: B answers neither", async () => await a.waitFor(`$("route-ask").hidden && !document.querySelector(".ask-map .ask-new")?.checkVisibility()
    || codexPad.context().name !== "popup"`, 3000));
  // The route walked again, for what follows.
  await post(`/api/routes/${made.id}/progress`, { action: "reset" });
  await post("/api/active", { route: made.id });
  await a.waitFor(`activeRoute()?.next !== null && !!activeRoute()`, 5000);

  // 13b. L3 follows the player again, R3 puts the route in its best order;
  // the bar names both, R3 only with a route.
  const said = () => a.eval(`$("toast").hidden ? "" : $("toast").textContent`);
  await a.eval(`followBox.checked = false; map.panBy([400, 300], { animate: false }); 0`);
  await tap("l3");
  await check("pad: L3 follows the player again and says so", async () => await a.waitFor(`followBox.checked
    && Math.hypot(map.getCenter().lng - lastPoint.x, -map.getCenter().lat - lastPoint.y) < 30`, 4000)
    && (await said()) === "Following you.", async () => await said());
  await check("pad: the bar names L3 and R3", async () => /L3Follow me/.test(await hints()) && /R3Best order/.test(await hints()), async () => await hints());
  await a.eval(`$("toast").hidden = true; 0`);
  await tap("r3");
  await check("pad: R3 asks for the best order", async () => await a.waitFor(`!$("toast").hidden && /best order/i.test($("toast").textContent)`, 10000), async () => await said());
  await post("/api/active", { route: null });
  await a.waitFor("!activeRoute()", 5000);
  await tap("r3");
  await check("pad: without a route R3 says what it needs", async () => /^Follow a route first/.test(await said()) && !/R3/.test(await hints()), async () => `${await said()} | ${await hints()}`);
  await post("/api/active", { route: made.id });
  await a.waitFor(`!!activeRoute()`, 5000);
  // (The path to it is searched a moment later; the report names it.)
  await a.waitFor(`fetch("/api/path").then((r) => r.json()).then((p) => !!p.path)`, 5000);

  // 13c. "Report a problem": made when opened, saved as shown, sent nowhere.
  await a.eval(`$("tab-route").click(); $("report-open").focus(); 0`);
  await check("report: offered on the PC", async () => await a.waitFor(`!$("report-open").hidden`, 3000));
  await a.eval(`$("report-open").focus(); 0`);
  await tap("a");
  await check("report: A opens it, the focus on Save", async () => await a.waitFor(`$("report").open && document.activeElement === $("report-save")`, 4000), async () => await now());
  let told = await a.eval(`$("report-text").textContent`);
  await check("report: says where the player is and goes", async () => { told = await a.eval(`$("report-text").textContent`); return /Place: overworld \d+, \d+.*next waypoint: /.test(told); }, () => told.slice(0, 200));
  check("report: holds the log without names and addresses", told.includes("C:\\Users\\<user>\\codex") && !told.includes("192.168."),
    told.slice(-300));
  await a.eval(`$("report-note").value = "up a wall"; 0`);
  await shot(a, "page-report.png");
  await tap("a");
  await check("report: saved, and the form is offered", async () => await a.waitFor(`/^Saved: .*wayfarers-codex-report-\\d+\\.txt$/.test($("report-state").textContent)
    && !$("report-form").hidden`, 4000), async () => await a.eval(`$("report-state").textContent`));
  let form = new URL(await a.eval(`$("report-form").href`));
  await check("report: the link holds the version, the place and the note only", async () => { form = new URL(await a.eval(`$("report-form").href`)); return form.origin === "https://github.com"
    && [...form.searchParams.keys()].join() === "template,version,where,what" && form.searchParams.get("what") === "up a wall"
    && /^overworld /.test(form.searchParams.get("where")); }, () => form.href);
  await tap("b");
  await check("report: B closes it", async () => await a.waitFor(`!$("report").open`, 2000));

  // 13d. "Check for updates" and "Update available" (a made-up GitHub here:
  // `tag` is its newest release, a number an error's status; the real one
  // is out of the test browser's reach).
  await a.eval(`window.hub = { asked: [], tag: "v0.0.1" }; window.realFetch = window.fetch;
    window.fetch = (u, o) => String(u).startsWith("/") ? realFetch(u, o) : (hub.asked.push([String(u), o]), hub.tag === null ? Promise.reject(new TypeError("offline"))
      : Promise.resolve(typeof hub.tag === "number" ? new Response("{}", { status: hub.tag }) : new Response(JSON.stringify({ tag_name: hub.tag, html_url: "https://example.com/bad" })))); 0`);
  const HUB_KEY = "wayfarers-codex.update", HUB_PAGE = "https://github.com/Clodmony/wayfarers-codex/releases/tag/v";
  const upd = () => a.eval(`$("update-state").hidden ? "" : $("update-state").textContent`);
  const askHub = async (tag) => { await a.eval(`hub.tag = ${JSON.stringify(tag)}; $("update-check").click(); 0`); await a.waitFor(`!$("update-check").disabled`, 4000); return upd(); };
  // The game started `hours` after the last question to GitHub.
  const startHub = async (tag, hours) => { await a.eval(`hub.tag = ${JSON.stringify(tag)}; hub.asked.length = 0;
    0`); await a.eval(`(async () => { const now = Date.now; Date.now = () => now() + ${hours} * 3600e3; try { await codexUpdate.launch(pageVersion); } finally { Date.now = now; } return 0; })()`);
    return a.eval(`hub.asked.length`); };
  await check("update: asked for by itself when the page reached the mod", async () => await a.eval(`$("update-auto").checked && JSON.parse(localStorage.getItem("${HUB_KEY}")).asked > Date.now() - 600000`));
  await check("update: no note without an answer", async () => await a.eval(`$("update-new").hidden && $("update-state").hidden`));
  await check("update: a start with the newest version says nothing", async () => (await startHub("v0.0.1", 2)) === 1 && (await upd()) === "" && await a.eval(`$("update-new").hidden`), upd);
  await check("update: only the release is asked for, without cookies or the page's address", async () => await a.eval(`hub.asked.length === 1
    && hub.asked[0][0] === "https://api.github.com/repos/Clodmony/wayfarers-codex/releases/latest" && hub.asked[0][1].credentials === "omit" && hub.asked[0][1].referrerPolicy === "no-referrer"`));
  await a.eval(`localStorage.getItem("${HUB_KEY}") && (hub.tag = "v99.10.2", 0)`);
  await check("update: a start with a newer one shows the note beside the version", async () => (await startHub("v99.10.2", 5)) === 1
    && (await visible(a, "#update-new")) && await a.eval(`$("update-new").textContent === "Update available" && $("update-new").href === "${HUB_PAGE}99.10.2"
      && $("update-new").parentElement.contains($("version")) && $("update-get").href === "${HUB_PAGE}99.10.2"`), upd);
  await a.eval(`$("update-check").scrollIntoView({ block: "center" }); 0`);
  await shot(a, "page-update.png");
  await check("update: a reload within the hour shows it without asking again", async () => { await a.eval(`$("update-new").hidden = true; 0`);
    return (await startHub("v99.10.2", 0)) === 0 && await a.eval(`!$("update-new").hidden`); });
  await check("update: a start offline stays quiet and keeps the note", async () => (await startHub(null, 9)) === 1 && await a.eval(`!$("update-new").hidden`) && !/reached/.test(await upd()), upd);
  await check("update: pressed, the newest version is told so and the note goes", async () => /^You have the newest version \(\d+\.\d+\.\d+\)\.$/.test(await askHub("v0.0.1"))
    && await a.eval(`$("update-get").hidden && $("update-new").hidden`), upd);
  await check("update: compares numbers, not letters", async () => await a.eval(`codexUpdate.newer("0.5.10", "0.5.9") && codexUpdate.newer("v0.6.0", "0.5.9") && codexUpdate.newer("1.0.0", "0.9.9")
    && !codexUpdate.newer("0.5.9", "0.5.10") && !codexUpdate.newer("0.5.8", "0.5.8") && !codexUpdate.newer("<b>9.9.9</b>", "0.5.8")`));
  await check("update: pressed, no answer, too many requests and nonsense are told", async () => /could not be reached/.test(await askHub(null)) && /in an hour/.test(await askHub(403))
    && /no usable answer/.test(await askHub("newest")) && await a.eval(`$("update-get").hidden && $("update-new").hidden`), upd);
  await check("update: switched off, a start does not ask", async () => { await a.eval(`$("update-auto").click(); 0`);
    return (await startHub("v99.10.2", 20)) === 0 && await a.eval(`$("update-new").hidden`); });
  await a.eval(`window.fetch = realFetch; localStorage.removeItem("${HUB_KEY}"); $("update-auto").checked = true; $("tab-route").focus(); 0`);

  // 14. Start: the logbook; LB/RB its sections; B back to the map.
  await tap("start");
  await a.waitFor(`codexLogbook.logbook.mode === "full"`, 3000);
  await sleep(600);
  await check("pad: Menu opens the logbook", async () => await a.eval(`codexLogbook.logbook.mode === "full" && !!document.activeElement.closest("#logbook")`), async () => await now());
  await tap("rb", 4);
  const s1 = await a.eval(`$("logbook").scrollTop`);
  await check("pad: RB goes on to the logbook's next sections", async () => s1 > 100 && await a.waitFor(`!!document.activeElement.closest("#logbook")`, 2000), async () => `${s1} ${await now()}`);
  await tap("lb", 3);
  await check("pad: LB goes back up", async () => (await a.eval(`$("logbook").scrollTop`)) < s1);
  await hold(3, 1, 400);
  const s2 = await a.eval(`$("logbook").scrollTop`);
  // (Past a stretch without controls the D-pad reads on until one is there.)
  const inView = `(() => { const r = document.activeElement.getBoundingClientRect();
    return document.activeElement !== document.body && r.bottom > $("logbook").getBoundingClientRect().top
      && r.top < innerHeight; })()`;
  for (let i = 0; i < 6; i++) {
    await tap("down");
    if (await a.eval(inView)) break;
  }
  await check("pad: the right stick scrolls it, and the D-pad goes on from what is in sight", async () => s2 > 100 && await a.eval(inView)
    // (A control half under the sections' bar is scrolled clear of it: up
    // to its margin and height back.)
    && (await a.eval(`$("logbook").scrollTop`)) >= s2 - 120, async () => `${s2} ${await a.eval(`$("logbook").scrollTop`)} ${await now()}`);
  // A redraw can leave the focus far above what is being read.
  await a.eval(`$("logbook").scrollTop = 500;
    [...$("logbook").querySelectorAll("button")].find((b) => b.textContent === "Sections").focus({ preventScroll: true }); 0`);
  await tap("down");
  await check("pad: with the focus left above and nothing in sight, down reads on, not back",
    async () => (await a.eval(`$("logbook").scrollTop`)) > 500, async () => `${await a.eval(`$("logbook").scrollTop`)} ${await now()}`);
  await jpeg(a, "pad-logbook.jpg", "The logbook opened with Start: LB/RB for its sections, B back to the map");
  let inBook = await a.eval(UNREACHED("document.body"));
  await check("pad: every control of the logbook and the header is reached", async () => { inBook = await a.eval(UNREACHED("document.body")); return inBook.missed.length === 0 && inBook.n > 15; }, () => JSON.stringify(inBook));
  await a.eval(`$("lb-forget-trail").focus(); 0`);
  await tap("a");
  await check("pad: A opens a dialog with the focus in it", async () => (await context()) === "dialog"
    && await a.eval(`!!document.activeElement.closest("#lb-forget-dialog")`), async () => await now());
  let inDialog = await a.eval(UNREACHED(`$("lb-forget-dialog")`));
  await check("pad: both its buttons are reached", async () => { inDialog = await a.eval(UNREACHED(`$("lb-forget-dialog")`)); return inDialog.missed.length === 0 && inDialog.n === 2; }, () => JSON.stringify(inDialog));
  await tap("b");
  await check("pad: B closes the dialog, the logbook stays", async () => await a.eval(`!$("lb-forget-dialog").open && codexLogbook.logbook.mode === "full"`));
  await tap("b");
  await check("pad: B goes back to the map", async () => await a.eval(`codexLogbook.logbook.mode === null && $("logbook").hidden`));

  // 15. View/Create: the split view and back.
  await tap("select");
  await a.waitFor(`codexLogbook.logbook.mode === "side"`, 3000);
  await check("pad: View toggles the split view on", async () => await a.eval(`codexLogbook.logbook.mode === "side"`));
  await sleep(600);
  let inSplit = await a.eval(UNREACHED("document.body"));
  await check("pad: every control beside the map is reached", async () => { inSplit = await a.eval(UNREACHED("document.body")); return inSplit.missed.length === 0; }, () => JSON.stringify(inSplit));
  await a.eval(`$("lb-full").focus(); 0`);
  await tap("down", 2);
  await check("pad: down from the logbook's head goes to its section links", async () => await a.eval(`!!document.activeElement.closest("#lb-section-nav")`), async () => await now());
  await a.eval(`$("lb-divider").focus(); 0`);
  const w0 = await a.eval(`$("logbook").offsetWidth`);
  await tap("left");
  await check("pad: left and right on the divider size the panel", async () => (await a.eval(`$("logbook").offsetWidth`)) > w0);
  await jpeg(a, "pad-split.jpg", "The split view toggled with View/Create");
  await tap("select");
  await check("pad: and off", async () => await a.waitFor(`codexLogbook.logbook.mode === null`, 3000));

  // 16. Every control of every tab, by the D-pad alone.
  const tabs = await a.eval(`[...document.querySelectorAll('#panel .tabs [role="tab"]')].filter((t) => !t.hidden).map((t) => t.id.slice(4))`);
  const missed = [];
  let total = 0;
  for (const t of tabs) {
    await a.eval(`document.activeElement.blur(); showTab(${JSON.stringify(t)}); $("panel-content").scrollTop = 0; 0`);
    if (t === "route") await a.eval(`document.querySelector(".wp-row .wp-more").click(); $("route-settings").open = true; 0`);
    await sleep(500);
    const u = await a.eval(UNREACHED("document.body"));
    total += u.n;
    if (u.missed.length) missed.push(`${t}: ${u.missed.join(", ")}`);
  }
  check("pad: every control of every tab, the header and the map's buttons is reached", !missed.length && tabs.length === 8 && total > 150,
    `${tabs.length} tabs, ${total} controls${missed.length ? `; ${missed.join("; ")}` : ""}`);
  await a.eval(`window.codexLayers.setOpen(true, false); 0`);
  let withLayers = await a.eval(UNREACHED("document.body"));
  await check("pad: and the open Layers box", async () => { withLayers = await a.eval(UNREACHED("document.body")); return withLayers.missed.length === 0; }, () => JSON.stringify(withLayers));
  // Every row shown (co-op partners too): the box never lies on the
  // buttons at the lower right.
  const covered = [];
  for (const height of [700, 800, 839, 840, 900, 1080]) {
    await size(a, 1280, height);
    await sleep(250);
    const c = await a.eval(`(() => {
      const rows = [...document.querySelectorAll("#layers .layers-row")], was = rows.map((r) => r.hidden);
      rows.forEach((r) => { r.hidden = false; });
      const box = $("layers").getBoundingClientRect();
      const on = [...document.querySelectorAll("#map .leaflet-bottom.leaflet-right button, #map .leaflet-bottom.leaflet-right a")].filter((e) => {
        const r = e.getBoundingClientRect();
        return r.width && getComputedStyle(e).visibility !== "hidden" && r.left < box.right && r.right > box.left && r.top < box.bottom && r.bottom > box.top;
      }).length;
      rows.forEach((r, i) => { r.hidden = was[i]; });
      return { on, bottom: Math.round(box.bottom) };
    })()`);
    covered.push({ height, ...c });
  }
  await check("pad: the open Layers box covers no button", async () => covered.every((c) => c.on === 0), () => JSON.stringify(covered));
  await size(a, 1280, 800);
  await sleep(250);
  await a.eval(`window.codexLayers.setOpen(false, false); 0`);

  // 16b. The travel hint (finding 44): its buttons in the bar and in the
  // next stop's row, and the offer each opens, by the D-pad and A.
  await a.eval(`codexPlaces.places.file.places.push({ id: "g61433100", kind: "grace", name: "Preview grace south", map: "overworld", x: 4072, y: 8579, icon: 1, flags: [9003] });
    showTab("route"); 0`);
  const hinted = await post("/api/routes", { name: "Pad hint", waypoints: [{ name: "Castle gate", x: 4100, y: 8600 }] });
  await post("/api/active", { route: hinted.id });
  await check("pad: the travel hint is a button in the bar and in the list", async () => await a.waitFor(`!!document.querySelector("#hud-ft button")?.checkVisibility()
    && !!document.querySelector(".wp-travel-hint")?.checkVisibility()`, 8000));
  for (const [name, hint, offer] of [["bar", "#hud-ft button", "#hud-offer .travel-here"], ["list", ".wp-travel-hint", ".wp-hint .travel-here"]]) {
    await a.eval(`document.querySelector(${JSON.stringify(hint)})?.focus(); 0`);
    await tap("a");
    await a.waitFor(`!!document.querySelector(${JSON.stringify(offer)}) && !document.querySelector(${JSON.stringify(offer)}).disabled
      && document.querySelector(${JSON.stringify(offer)}).checkVisibility()`, 4000);
    const all = await a.eval(UNREACHED("document.body"));
    await check(`pad: the ${name}'s hint and its offer are reached by the D-pad`, async () => all.missed.length === 0
      && await a.eval(`codexPad.candidates(document.body).filter((e) => e.matches(${JSON.stringify(`${hint}, ${offer}`)})).length === 2`), JSON.stringify(all));
    await tap("down");
    const on = await a.eval(`!!document.activeElement?.matches(${JSON.stringify(offer)})`);
    await tap("a");
    await check(`pad: ... down goes from the ${name}'s hint to Travel here, A asks`, async () => on
      && (await a.eval(`document.activeElement?.textContent`)) === "Travel to Preview grace south?", async () => await now());
  }
  await post("/api/active", { route: made.id });
  await a.waitFor(`activeRoute()?.id === ${JSON.stringify(made.id)} && !document.querySelector(".travel-row")`, 5000);

  // 17. A small window, as the overlay's: the bar fits, the panel folds.
  await size(a, 800, 600);
  await tap("rb");
  await check("pad: in a small window the bar and the page fit", async () => await a.eval(`(() => { const b = $("pad-hints").getBoundingClientRect();
    return b.bottom <= 600 && b.width <= 800 && document.documentElement.scrollHeight <= 600 && $("map").getBoundingClientRect().height > 200; })()`));
  await jpeg(a, "pad-small.jpg", "800×600, as a small overlay window: the panel as a drawer, the hint bar");
  await tap("y");
  await sleep(400);
  await jpeg(a, "pad-small-map.jpg", "800×600: the map with the cross");
  await size(a, 1280, 800);

  // 18. A page that has not the focus (behind the game) leaves it alone.
  await a.eval(`window.__focus = document.hasFocus.bind(document); document.hasFocus = () => false; 0`);
  const before = await tabNow();
  await tap("rb");
  await a.eval(`__pad.buttons[5] = { pressed: true, value: 1 }; 0`);
  await sleep(100);
  await a.eval(`document.hasFocus = window.__focus; 0`);
  await sleep(150);
  await a.eval(`__pad.buttons[5] = { pressed: false, value: 0 }; 0`);
  await sleep(100);
  await check("pad: without the focus the controller does nothing, and a held button does not fire on return", async () => (await tabNow()) === before);
  // And switched off on the Position tab.
  await a.eval(`showTab("position"); 0`);
  await sleep(500);
  let state = await a.eval(`["pad-seen", "pad-button", "pad-keys", "pad-focus", "pad-state"].map((id) => $(id).textContent).join(" | ")`);
  await check("pad: the Position tab says what arrives", async () => { state = await a.eval(`["pad-seen", "pad-button", "pad-keys", "pad-focus", "pad-state"].map((id) => $(id).textContent).join(" | ")`); return state.includes("054c") && state.includes("| R1 | ArrowDown | yes |")
    && state.includes("both as a gamepad and as keys"); }, () => state);
  await a.eval(`$("pad-title").scrollIntoView({ block: "start" }); 0`);
  await jpeg(a, "pad-test.jpg", "The Position tab's controller readout");
  // A press without a move of the pointer first, as a tap is: the panel is
  // scrolled to its end, and the box must not move from under the release
  // as the hint bar goes.
  const at = await a.eval(`(() => { const r = $("pad-on").getBoundingClientRect(); return [r.left + 8, r.top + 8]; })()`);
  if (FIREFOX) { // Its presses always bring a move, and that takes the bar away first.
    await a.mouse("mouseMoved", at[0], at[1]);
    await a.waitFor(`$("pad-hints").hidden`, 2000);
    await a.clickSel("#pad-on");
  }
  else for (const type of ["mousePressed", "mouseReleased"]) {
    await a.call("Input.dispatchMouseEvent", { type, x: at[0], y: at[1], button: "left", clickCount: 1 });
  }
  await check("pad: a press as the hint bar goes reaches its control",
    async () => await a.waitFor(`!$("pad-on").checked && $("pad-hints").hidden`, 2000));
  await tap("rb");
  await check("pad: switched off, the controller does nothing", async () => (await tabNow()) === "tab-position" && await a.eval(`$("pad-hints").hidden`));
  await a.clickSel("#pad-on");
  await a.eval("__pad.connected = false; 0");

  // 19. Keys only.
  await a.clickSel("#tab-route");
  await check("pad: a click takes the hint bar away", async () => await a.eval(`$("pad-hints").hidden && !document.body.classList.contains("navving")`));
  await key("ArrowDown");
  h = await hints();
  await check("pad keys: an arrow shows the hints with key names", async () => { h = await hints(); return h.includes("Enter") && h.includes("Esc") && !h.includes("✕"); }, () => h);
  await a.eval(`$("tab-route").focus(); 0`);
  await key("ArrowDown", 2);
  await check("pad keys: up and down switch the tabs", async () => (await tabNow()) === "tab-items" && (await now()) === "tab-items", async () => await now());
  await key("ArrowUp", 2);
  await key("ArrowRight");
  await check("pad keys: right goes into the pane", async () => await a.eval(`!!document.activeElement.closest(".drawer")`) && (await tabNow()) === "tab-route", async () => await now());
  await a.eval(`$("mode-wp").focus(); 0`);
  await key("Enter");
  await check("pad keys: Enter presses", async () => await a.eval(`codexPlan.mode === "wp"`));
  await key("Escape");
  await check("pad keys: Escape ends the mode", async () => await a.eval(`codexPlan.mode === null`));
  // To the map by the arrows alone.
  await a.eval(`$("tab-route").focus(); 0`);
  await key("ArrowRight");
  let onMap = false;
  for (let i = 0; i < 6 && !onMap; i++) {
    await key("ArrowRight");
    onMap = (await context()) === "map";
  }
  check("pad keys: the arrows reach the map", onMap, await now());
  await a.eval(`followBox.checked = false; map.setView(ll(${CX - 40}, ${CY}), 0, { animate: false }); 0`);
  await sleep(300);
  const k0 = await centre();
  await key("ArrowRight", 2);
  await key("ArrowLeft", 2);
  const k1 = await centre();
  await key("ArrowRight");
  await check("pad keys: arrows pan the map", async () => Math.abs(k1.x - k0.x) < 2 && (await centre()).x > k1.x + 40);
  await key("ArrowLeft");
  await key("PageUp");
  const k2 = await centre();
  await key("PageDown");
  await check("pad keys: PageUp and PageDown zoom", async () => k2.z > k0.z && (await centre()).z === k0.z, `${k0.z} ${k2.z}`);
  await key("Enter");
  await a.waitFor(`!!document.querySelector(".leaflet-popup") && !!document.activeElement.closest(".leaflet-popup")`, 3000);
  await check("pad keys: Enter opens what is under the cross", async () => await a.eval(`document.querySelector(".leaflet-popup").textContent.includes("Test Grace")
    && !!document.activeElement.closest(".leaflet-popup")`), async () => await now());
  await key("Escape");
  await sleep(500);
  await check("pad keys: Escape closes it, back on the map", async () => (await a.eval("codexPad.context().name")) === "map", async () => await context());
  await a.eval(`map.setView(ll(${CX + 430}, ${CY - 300}), 0, { animate: false }); 0`);
  await sleep(300);
  const count = await a.eval("activeRoute().waypoints.length");
  await key(" ");
  await a.waitFor(`!!document.activeElement?.matches(".go-here")`, 3000);
  await key("Enter");
  await a.waitFor(`activeRoute().waypoints.length === ${count + 1}`, 5000);
  await check("pad keys: Space then Enter is Go here at the cross", async () => (await a.eval("activeRoute().waypoints.length")) === count + 1);
  await a.idle();
  await sleep(400);
  await key("Escape");
  await check("pad keys: Escape on the map goes to the panel", async () => await a.eval(`!!document.activeElement.closest("#panel")`), async () => await now());
  // The logbook from the header, and the split view.
  await a.eval(`$("maptab-overworld").focus(); 0`);
  await key("ArrowRight", 3);
  await check("pad keys: along the header to the logbook's button", async () => (await now()) === "logbook-open", async () => await now());
  await key("Enter");
  await a.waitFor(`codexLogbook.logbook.mode === "full"`, 3000);
  await sleep(500);
  await key("ArrowDown", 3);
  await check("pad keys: the logbook opens and the arrows walk it", async () => await a.eval(`!!document.activeElement.closest("#logbook")`), async () => await now());
  await key("Escape");
  await check("pad keys: Escape closes the logbook", async () => await a.waitFor(`codexLogbook.logbook.mode === null`, 3000));
  await a.eval(`$("lb-split-toggle").focus(); 0`);
  await key("Enter");
  const split = await a.waitFor(`codexLogbook.logbook.mode === "side"`, 3000);
  await key("Enter");
  await check("pad keys: Enter toggles the split view on and off", async () => split && await a.waitFor(`codexLogbook.logbook.mode === null`, 3000));
  await a.close();

  // The address that opens on the readout.
  const c = await openPage(`${base}/?controller`);
  await check("pad: ?controller opens on the readout", async () => await c.waitFor(`!$("pane-position").hidden && $("pad-state").textContent !== "" && (() => {
    const r = $("pad-state").getBoundingClientRect(); return r.top > 0 && r.bottom < innerHeight; })()`, 4000),
    async () => await c.eval(`JSON.stringify($("pad-state").getBoundingClientRect())`));
  await c.close();

  // The logbook in a window of its own (stage 52), opened with the page's
  // button: that gives the window the focus, and without it the page leaves
  // the controller alone (a tab opened from outside has none).
  const opener = await open();
  await opener.clickSel("#logbook-open");
  await opener.waitFor(`codexLogbook.logbook.mode === "full"`, 3000);
  await opener.clickSel("#lb-window");
  const b = await connect(await opened("#logbook-window"));
  b.ws.addEventListener("message", (e) => {
    const msg = JSON.parse(e.data);
    if (msg.method === "Runtime.exceptionThrown") errors.push(msg.params.exceptionDetails.exception?.description || "");
  });
  await size(b, 560, 900);
  await b.call("Page.addScriptToEvaluateOnNewDocument", { source: PAD_STUB });
  await b.call("Page.reload");
  await b.waitFor(`!!window.__pad && typeof codexPad === "object" && !!$("lb-settings")`, OPEN_MS);
  await check("pad: the logbook's own window has the focus once opened", async () => await b.waitFor("document.hasFocus()", 5000));
  await b.eval("__pad.connected = true; 0");
  for (const name of ["down", "down", "rb"]) await press(b, name);
  await check("pad: in the logbook's own window the D-pad and LB/RB work", async () => await b.waitFor(`!!document.activeElement.closest("#logbook")`, 2000),
    async () => await b.eval(`JSON.stringify({ focus: document.hasFocus(), visible: document.visibilityState, mode: codexPad.state.mode,
      last: codexPad.state.lastButton, at: document.activeElement.id || document.activeElement.outerHTML.slice(0, 120) })`));
  let own = await b.eval(UNREACHED("document.body"));
  await check("pad: every control of the logbook's window is reached", async () => { own = await b.eval(UNREACHED("document.body")); return own.missed.length === 0 && own.n > 10; }, () => JSON.stringify(own));
  check("pad: no script error on the pages", errors.length === 0, errors.slice(0, 3).join(" | "));
  await b.close();
}

if (FIREFOX && phase === "awake") {
  console.log("page-test awake: skipped (no touch screen to stand in for in Firefox)");
  stop(0);
}
try {
  await (phase === "persist" ? persist() : phase === "awake" ? awakePhase() : phase === "lan" ? lan() : phase === "version" ? versionPhase() : phase === "windows" ? windows()
    : phase === "coop" ? coopPhase() : phase === "together" ? togetherPhase() : phase === "maps" ? maps() : phase === "nodlc" ? nodlc() : phase === "paths" ? paths() : phase === "springs" ? springsPhase()
    : phase === "items" ? itemsPhase() : phase === "itemsold" ? itemsOld() : phase === "gathered" ? gatheredPhase() : phase === "search" ? searchPhase() : phase === "places" ? placesPhase() : phase === "travel" ? travelPhase() : phase === "quests" ? questsPhase() : phase === "questrewards" ? questRewards() : phase === "questshots" ? questShots() : phase === "questrewardshots" ? questRewardShots() : phase === "placeslive" ? placesLive() : phase === "modslive" ? modsLive() : phase === "guide" ? guide() : phase === "guidenone" ? guideNone() : phase === "quick" ? quickPhase() : phase === "waypoints" ? waypointsPhase() : phase === "bestorder" ? bestOrderPhase() : phase === "queststops" ? questStopsPhase() : phase === "itemgates" ? itemGatesPhase() : phase === "pad" ? padPhase() : phase === "details" ? detailsPhase() : phase === "polish" ? polishPhase() : phase === "detailshots" ? detailShots()
    : phase === "merchants" ? merchantsPhase() : phase === "merchantshots" ? merchantShots() : phase === "lookup" ? lookupPhase() : phase === "dungeons" ? dungeonsPhase() : phase === "logbook" ? logbookPhase() : phase === "logbookfix" ? logbookFixPhase() : main());
} catch (e) {
  check("no errors", false, e.stack || String(e));
}
await Promise.race([Promise.all(pictures), sleep(3000)]);
console.log(failures ? `page-test ${phase}: ${failures} failed` : `page-test ${phase}: all passed`);
stop(failures ? 1 : 0);
