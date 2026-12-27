// Records the page's answers from a running page-preview (the demo site's
// data): every GET the page makes on a tour of its tabs, and the event
// stream for a while. Usage: node record.mjs <base url> <profile dir> <out.json>
import { writeFileSync } from "node:fs";
import { launchBrowser } from "../headless-browser.mjs";

const [base, profile, outFile] = process.argv.slice(2);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const { proc, kill } = launchBrowser(process.env.PAGE_BROWSER || "brave", profile, ["--headless=new", "--disable-gpu", "--no-first-run", "--disable-extensions",
  `--user-data-dir=${profile}`, "--window-size=1440,900", "--remote-debugging-port=0", "about:blank"]);
const stop = (code) => { kill(); process.exit(code); };
setTimeout(() => { console.log("timed out"); stop(1); }, 300000).unref();
const port = await new Promise((resolve) => {
  let buf = "";
  proc.stderr.on("data", (d) => { buf += d; const m = buf.match(/DevTools listening on ws:\/\/[^:]+:(\d+)\//); if (m) resolve(m[1]); });
});
const t = await (await fetch(`http://127.0.0.1:${port}/json/new?about:blank`, { method: "PUT" })).json();
const ws = new WebSocket(t.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener("open", r, { once: true }));
let next = 1;
const pending = new Map();
const reqs = new Map();
const answers = {};
const events = [];
let t0 = null;
const call = (method, params = {}) => new Promise((resolve) => { const id = next++; pending.set(id, resolve); ws.send(JSON.stringify({ id, method, params })); });
const bodies = [];
ws.addEventListener("message", (e) => {
  const msg = JSON.parse(e.data);
  if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id); return; }
  const p = msg.params;
  if (msg.method === "Network.requestWillBeSent") reqs.set(p.requestId, { url: p.request.url, method: p.request.method });
  if (msg.method === "Network.responseReceived") { const r = reqs.get(p.requestId); if (r) { r.status = p.response.status; r.mime = p.response.mimeType; } }
  if (msg.method === "Network.loadingFinished") {
    const r = reqs.get(p.requestId);
    if (!r || r.method !== "GET" || !r.url.startsWith(base)) return;
    const path = r.url.slice(base.length);
    // Pictures (tiles, icons, symbols) are copied as files; pages and scripts come from web/.
    if (/^\/(map|icons)\//.test(path) || /^\/api\/places\/symbols\/./.test(path) || !path.startsWith("/api/")) return;
    bodies.push(call("Network.getResponseBody", { requestId: p.requestId }).then((b) => {
      if (b.result) answers[path] = { status: r.status, mime: r.mime, body: b.result.base64Encoded ? null : b.result.body };
    }));
  }
  if (msg.method === "Network.eventSourceMessageReceived") {
    if (t0 == null) t0 = p.timestamp;
    events.push([Math.round((p.timestamp - t0) * 1000), p.eventName, p.data]);
  }
});
const ev = async (expr) => {
  const r = await call("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true });
  return r.result && r.result.result ? r.result.result.value : undefined;
};
await call("Network.enable", { maxTotalBufferSize: 200e6, maxResourceBufferSize: 50e6 });
await call("Page.enable");
await call("Runtime.enable");
await call("Page.navigate", { url: `${base}/` });
const started = Date.now();
await sleep(6000);
const click = (sel) => ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (e) e.click(); return !!e; })()`);
for (const tab of ["route", "markers", "items", "places", "quests", "guide", "devices", "position"]) {
  await click(`#tab-${tab}`);
  await sleep(1500);
}
// Every layer on, so their lists load.
for (const id of ["items-show", "places-show", "quests-show", "items-merchants-show"]) {
  await ev(`(() => { const b = document.getElementById("${id}"); if (b && !b.checked) b.click(); })()`);
  await sleep(800);
}
await click("#tab-quests");
await sleep(1000);
await click(".quest-line .quest-head");
await sleep(1000);
await click("#tab-items");
await sleep(1000);
for (const m of ["underground", "dlc", "overworld"]) { await click(`#maptab-${m}`); await sleep(2500); }
await click("#where-show");
await click("#logbook-open");
await sleep(3000);
await ev(`document.getElementById("logbook").scrollTop = 1e6`);
await sleep(2000);
for (const m of ["underground", "dlc", "overworld"]) { await click(`#lb-heat-${m}`); await sleep(800); }
await click("#logbook-close");
// The answers a tour may not reach.
const routes = await ev(`fetch("/api/data").then((r) => r.json()).then((d) => d.routes.map((r) => r.id))`);
const extra = ["/api/logbook/events?limit=1000", "/api/lan/qr.svg", ...["overworld", "underground", "dlc"].map((m) => `/api/logbook/trail?map=${m}`),
  ...(routes || []).map((id) => `/api/routes/${id}/export`)];
await ev(`Promise.all(${JSON.stringify(extra)}.map((u) => fetch(u).then((r) => r.text()))).then(() => 1)`);
// The event stream: 90 s in all.
while (Date.now() - started < 90000) await sleep(1000);
await Promise.all(bodies);
writeFileSync(outFile, JSON.stringify({ base, recorded: new Date().toISOString(), answers, events }));
console.log(`${Object.keys(answers).length} answers, ${events.length} events (${[...new Set(events.map((e) => e[1]))].join(", ")})`);

stop(0);
