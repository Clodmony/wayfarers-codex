// Opens the demo site from disk (file://) and checks it works: no script
// errors, no failed loads, every server request answered, the page live.
// Usage: node check.mjs <site dir> <profile dir> <shots dir>
import { mkdirSync, writeFileSync } from "node:fs";
import { launchBrowser } from "../headless-browser.mjs";

const [site, profile, shots] = process.argv.slice(2);
mkdirSync(shots, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const { proc, kill } = launchBrowser(process.env.PAGE_BROWSER || "brave", profile, ["--headless=new", "--disable-gpu", "--no-first-run", "--disable-extensions",
  `--user-data-dir=${profile}`, "--window-size=1440,900", "--remote-debugging-port=0", "about:blank"]);
let fails = 0;
const check = (name, ok, detail = "") => { console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? `  (${detail})` : ""}`); if (!ok) fails++; };
const stop = (code) => { kill(); process.exit(code); };
setTimeout(() => { console.log("FAIL  timed out"); stop(1); }, 240000).unref();
const port = await new Promise((resolve) => {
  let buf = "";
  proc.stderr.on("data", (d) => { buf += d; const m = buf.match(/DevTools listening on ws:\/\/[^:]+:(\d+)\//); if (m) resolve(m[1]); });
});
const t = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: "PUT" })).json();
const ws = new WebSocket(t.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener("open", r, { once: true }));
let next = 1;
const pending = new Map();
const errors = [], failed = [], warnings = [];
const reqUrl = new Map();
ws.addEventListener("message", (e) => {
  const msg = JSON.parse(e.data);
  if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id); return; }
  const p = msg.params;
  if (msg.method === "Runtime.exceptionThrown") errors.push(p.exceptionDetails.exception?.description || p.exceptionDetails.text);
  if (msg.method === "Runtime.consoleAPICalled" && ["error", "warning"].includes(p.type)) warnings.push(p.args.map((a) => a.value ?? a.description).join(" "));
  if (msg.method === "Network.requestWillBeSent") reqUrl.set(p.requestId, p.request.url);
  if (msg.method === "Network.loadingFailed" && !/\/map\//.test(reqUrl.get(p.requestId) || "")) failed.push(`${reqUrl.get(p.requestId)}: ${p.errorText}`);
});
const call = (method, params = {}) => new Promise((resolve) => { const id = next++; pending.set(id, resolve); ws.send(JSON.stringify({ id, method, params })); });
const ev = async (expr) => {
  const r = await call("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true });
  if (r.result?.exceptionDetails) throw new Error(`${expr}: ${r.result.exceptionDetails.exception?.description}`);
  return r.result?.result?.value;
};
const waitFor = async (expr, ms = 10000) => { const end = Date.now() + ms; while (Date.now() < end) { try { if (await ev(expr)) return true; } catch { /* loading */ } await sleep(200); } return false; };
const shot = async (name) => { const r = await call("Page.captureScreenshot", { format: "jpeg", quality: 70 }); writeFileSync(`${shots}/${name}.jpg`, Buffer.from(r.result.data, "base64")); };
const click = (sel) => ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (e) e.click(); return !!e; })()`);
await call("Network.enable");
await call("Page.enable");
await call("Runtime.enable");
// Counts what the stand-in could not answer.
await call("Page.addScriptToEvaluateOnNewDocument", { source: `window.__misses = []; window.addEventListener("load", () => {
  const f = window.fetch; window.fetch = async (...a) => { const r = await f(...a); if (r.status === 404) __misses.push(String(a[0])); return r; }; });` });
await call("Page.navigate", { url: `file://${site}/index.html` });

const started = Date.now();
check("the page is live: the walk plays (status tracking)", await waitFor(`document.getElementById("status").textContent === "Tracking"`, 15000));
check("the player's dot is on the map", await waitFor(`map.hasLayer(marker)`, 5000));
check("map tiles load from disk", await waitFor(`[...document.querySelectorAll(".leaflet-tile-container img")].filter((i) => i.complete && i.naturalWidth > 0).length > 4`, 10000));
check("the item list and icons are loaded", await waitFor(`!!items.file && !!items.icons && items.file.entries.length > 100`, 15000));
check("the places are loaded", await waitFor(`!!window.codexPlaces && document.querySelectorAll("#pane-places *").length > 5`, 10000));
check("the route is shown", await waitFor(`plan.data && plan.data.routes.length === 1 && plan.data.active === "limgrave-loop"`, 5000));
await sleep(2000);
// The kit's screenshots, of the demo as it starts.
await shot("01-map-route");
const tabs = ["route", "markers", "items", "places", "quests", "guide", "devices", "position"];
for (const [n, tab] of tabs.entries()) {
  await click(`#tab-${tab}`);
  await sleep(800);
  await shot(`${String(n + 2).padStart(2, "0")}-tab-${tab}`);
}
check("the quests tab lists questlines", await waitFor(`document.querySelectorAll(".quest-line").length >= 5`, 5000));
await click("#tab-quests");
await sleep(500);
await click(".quest-line .quest-head");
await sleep(800);
await shot("10-quest-open");
const chip = await click(".quest-line.open .quest-reward");
await sleep(1000);
check("a quest reward opens its details", !chip || await waitFor(`!!document.querySelector(".item-popup .item-title")`, 3000));
await shot("11-item-details");
await ev(`map.closePopup()`);
// A boss's popup (Margit's).
if (await ev(`!!(codexPlaces.places.file && codexPlaces.places.file.places.find((p) => p.kind === "boss" && /Margit/.test(p.name || "")))`)) {
  await ev(`codexPlaces.goTo(codexPlaces.places.file.places.find((p) => p.kind === "boss" && /Margit/.test(p.name || "")))`);
  await sleep(1500);
  await shot("12-place-boss");
  await ev(`map.closePopup()`);
}
for (const [n, m] of ["underground", "dlc"].entries()) {
  await click(`#maptab-${m}`);
  await sleep(2500);
  check(`the ${m} map's tiles load`, await waitFor(`[...document.querySelectorAll(".leaflet-tile-container img")].filter((i) => i.complete && i.naturalWidth > 0 && i.src.includes("/${m}/")).length > 2`, 6000));
  await shot(`${13 + n}-map-${m}`);
}
await click("#where-show");
await sleep(1000);
await click("#logbook-open");
check("the logbook opens with the made-up character", await waitFor(`!!document.getElementById("lb-character-title") && document.getElementById("lb-character-title").textContent.length > 0`, 8000),
  await ev(`document.getElementById("lb-character-title")?.textContent`));
await sleep(2500);
await shot("15-logbook-top");
for (const [n, id] of ["lb-regions", "lb-charts", "lb-timeline"].entries()) {
  await ev(`document.getElementById("${id}")?.scrollIntoView({ block: "start" })`);
  await sleep(1500);
  await shot(`${16 + n}-logbook-${id.slice(3)}`);
}
check("the logbook's timeline has events", await waitFor(`document.querySelectorAll("#lb-events .lb-event-row").length > 10`, 5000));
await click("#logbook-close");
// On a phone.
await call("Emulation.setDeviceMetricsOverride", { width: 390, height: 844, deviceScaleFactor: 2, mobile: true });
await sleep(1500);
await shot("20-phone-map");
await ev(`document.body.classList.contains("panel-closed") && document.getElementById("panel-toggle").click()`);
await click("#tab-quests");
await sleep(800);
await shot("21-phone-panel-quests");
await click("#logbook-open");
await sleep(2500);
await shot("22-phone-logbook");
await click("#logbook-close");
await call("Emulation.clearDeviceMetricsOverride");
await sleep(1000);
// Changes, in memory.
await ev(`(async () => { const r = await api("POST", "/api/routes", { name: "Demo test" }); await api("POST", "/api/active", { route: r.id }); await fetchData(); })()`);
check("a new route can be made and picked", await waitFor(`plan.data.routes.length === 2 && plan.data.active === "demo-test"`, 3000));
await ev(`(async () => { const r = activeRoute(); await putRoute(r, { name: r.name, radius_m: 30, waypoints: [{ name: "A", x: 3700, y: 7100, map: "overworld" }, { name: "B", x: 3800, y: 7000, map: "overworld" }] }); })()`);
check("waypoints can be added", await waitFor(`activeRoute().waypoints.length === 2 && activeRoute().next === 0`, 3000));
await ev(`progress({ action: "toggle", waypoint: activeRoute().waypoints[0].id })`);
check("a waypoint can be ticked off", await waitFor(`activeRoute().next === 1`, 3000));
check("the line to the next waypoint follows", await waitFor(`!!document.querySelector(".leaflet-overlay-pane path")`, 4000));
await ev(`(async () => { await api("POST", "/api/markers", { label: "Test", x: 3650, y: 7150, map: "overworld", color: "gold" }); await fetchData(); })()`);
check("a marker can be added", await waitFor(`plan.data.markers.length === 3`, 3000));
// The walk loops: still live after the recording's end.
await sleep(Math.max(0, 100000 - (Date.now() - started)));
check("the walk is still live after the recording loops", await waitFor(`!!latest && Date.now() - latest.unix_ms < 3000`, 5000));
const misses = await ev(`window.__misses`);
check("every server request answered", misses.length === 0, [...new Set(misses)].join(", "));
check("no script errors", errors.length === 0, errors.slice(0, 5).join(" | "));
check("no failed loads", failed.length === 0, [...new Set(failed)].slice(0, 8).join(" | "));
if (warnings.length) console.log("console:", [...new Set(warnings)].slice(0, 8).join(" | "));
console.log(fails ? `demo check: ${fails} failed` : "demo check: all passed");
stop(fails ? 1 : 0);
