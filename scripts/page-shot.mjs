// Screenshot of a page after it has run for a while, through a headless
// Chromium-family browser's DevTools protocol (no dependencies).
//
//   node scripts/page-shot.mjs <browser> <profile dir> <url> <out.png> [wait ms] [text.txt]
//
// With a text file it also saves the page's visible text there.
//
// With PAGE_SHOT_PROBE=<expression> (returning a JSON string) the page
// evaluates it once a second for PAGE_SHOT_PROBE_S seconds (default 30)
// after the wait, each answer a line of <out.png>.probe.jsonl; the
// screenshot is taken after.
//
// Starts its own headless browser with its own profile and stops it again.
import { spawn } from "node:child_process";
import { appendFileSync, writeFileSync } from "node:fs";

const [browser, profile, url, out, waitArg, textOut] = process.argv.slice(2);
const wait = Number(waitArg ?? 4000);
const probe = process.env.PAGE_SHOT_PROBE || "";
const probeS = probe ? Number(process.env.PAGE_SHOT_PROBE_S || 30) : 0;
if (!out) {
  console.error("usage: page-shot.mjs <browser> <profile dir> <url> <out.png> [wait ms] [text.txt]");
  process.exit(2);
}

const proc = spawn(browser, [
  "--headless=new", "--disable-gpu", "--no-first-run", "--disable-extensions",
  `--user-data-dir=${profile}`, "--window-size=1280,800",
  "--remote-debugging-port=0", "about:blank",
], { stdio: ["ignore", "ignore", "pipe"] });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const fail = (msg) => { console.error(`page-shot: ${msg}`); proc.kill(); process.exit(1); };
setTimeout(() => fail("timed out"), 30000 + wait + probeS * 1500).unref();

// The browser prints "DevTools listening on ws://127.0.0.1:<port>/..." on stderr.
const port = await new Promise((resolve) => {
  let buf = "";
  proc.stderr.on("data", (d) => {
    buf += d;
    const m = buf.match(/DevTools listening on ws:\/\/[^:]+:(\d+)\//);
    if (m) resolve(m[1]);
  });
});

const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const page = targets.find((t) => t.type === "page");
if (!page) fail("no page target");

const ws = new WebSocket(page.webSocketDebuggerUrl);
await new Promise((r) => ws.addEventListener("open", r, { once: true }));
let next = 1;
const pending = new Map();
ws.addEventListener("message", (e) => {
  const msg = JSON.parse(e.data);
  if (msg.id && pending.has(msg.id)) {
    pending.get(msg.id)(msg);
    pending.delete(msg.id);
  }
});
const call = (method, params = {}) => new Promise((resolve) => {
  const id = next++;
  pending.set(id, resolve);
  ws.send(JSON.stringify({ id, method, params }));
});

await call("Page.enable");
await call("Page.navigate", { url });
await sleep(wait);
for (let i = 0; i < probeS; i++) {
  const r = await call("Runtime.evaluate", { expression: probe, returnByValue: true });
  const v = r.result?.result?.value;
  appendFileSync(`${out}.probe.jsonl`, `${typeof v === "string" ? v : JSON.stringify({ error: r.result?.exceptionDetails?.text || "no value" })}\n`);
  await sleep(1000);
}
const shot = await call("Page.captureScreenshot", { format: "png" });
if (!shot.result) fail(`capture failed: ${JSON.stringify(shot.error)}`);
writeFileSync(out, Buffer.from(shot.result.data, "base64"));
if (textOut) {
  const text = await call("Runtime.evaluate", { expression: "document.body.innerText", returnByValue: true });
  writeFileSync(textOut, String(text.result?.result?.value ?? ""));
}
ws.close();
proc.kill();
console.log(`page-shot: ${out}`);
process.exit(0);
