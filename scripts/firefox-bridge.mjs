// The page test in Firefox: answers the few DevTools calls page-test.mjs
// makes with WebDriver BiDi, which is what Firefox speaks. No dependencies.
// Firefox runs on a profile and a home folder of its own; the user's are not
// looked at.
//
// Not the same as in Chromium: Firefox has no `mobile` screen (a phone is
// only its size) and touch comes as WebDriver touch.
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { launchBrowser } from "./headless-browser.mjs";

const PREFS = {
  "app.update.disabledForTesting": true, "app.normandy.enabled": false, "browser.shell.checkDefaultBrowser": false,
  "browser.startup.homepage_override.mstone": "ignore", "browser.startup.page": 0, "browser.aboutwelcome.enabled": false,
  "browser.sessionstore.resume_from_crash": false, "browser.newtabpage.enabled": false, "browser.safebrowsing.update.enabled": false,
  "datareporting.policy.dataSubmissionEnabled": false, "datareporting.healthreport.uploadEnabled": false,
  "toolkit.telemetry.unified": false, "toolkit.telemetry.server": "", "extensions.update.enabled": false,
  "extensions.getAddons.cache.enabled": false, "extensions.systemAddon.update.enabled": false,
  "network.captive-portal-service.enabled": false, "network.connectivity-service.enabled": false,
  "services.settings.server": "data:,#remote-settings-dummy/v1", "dom.w3c_touch_events.enabled": 1,
  "ui.prefersReducedMotion": 0,
  // web/update.js asks GitHub: never from a test.
  "network.dns.localDomains": "api.github.com",
};
const KEYS = { Enter: "\uE007", Escape: "\uE00C", Tab: "\uE004", PageUp: "\uE00E", PageDown: "\uE00F", End: "\uE010", Home: "\uE011",
  ArrowLeft: "\uE012", ArrowUp: "\uE013", ArrowRight: "\uE014", ArrowDown: "\uE015", Backspace: "\uE003", Delete: "\uE017" };
const BUTTON = { left: 0, middle: 1, right: 2 };

// A BiDi value as the plain one it stands for.
function plain(v) {
  switch (v.type) {
    case "undefined": return undefined;
    case "null": return null;
    case "number": return typeof v.value === "string" ? Number(v.value) : v.value;
    case "string": case "boolean": return v.value;
    case "array": return (v.value || []).map(plain);
    case "object": return Object.fromEntries((v.value || []).map(([k, x]) => [typeof k === "string" ? k : plain(k), plain(x)]));
    default: return {};
  }
}

export async function launchFirefox(browser, profile) {
  const home = join(profile, "home");
  mkdirSync(home, { recursive: true });
  writeFileSync(join(profile, "user.js"), Object.entries(PREFS).map(([k, v]) => `user_pref(${JSON.stringify(k)}, ${JSON.stringify(v)});\n`).join(""));
  const { proc, kill } = launchBrowser(browser, profile,
    ["--headless", "--no-remote", "--profile", profile, "--remote-debugging-port=0", "about:blank"],
    { ...process.env, HOME: home, XDG_CONFIG_HOME: join(home, "config"), XDG_CACHE_HOME: join(home, "cache"), XDG_DATA_HOME: join(home, "data"),
      MOZ_CRASHREPORTER_DISABLE: "1", DBUS_SESSION_BUS_ADDRESS: "disabled:" });
  const address = await new Promise((resolve) => {
    let buf = "";
    proc.stderr.on("data", (d) => {
      buf += d;
      const m = buf.match(/WebDriver BiDi listening on (ws:\/\/\S+)/);
      if (m) resolve(m[1]);
    });
  });
  const ws = new WebSocket(`${address}/session`);
  await new Promise((r) => ws.addEventListener("open", r, { once: true }));
  let next = 1;
  const pending = new Map();
  const onEvent = new Set();
  ws.addEventListener("message", (e) => {
    const msg = JSON.parse(e.data);
    if (msg.id && pending.has(msg.id)) { pending.get(msg.id)(msg); pending.delete(msg.id); }
    else if (msg.type === "event") for (const f of onEvent) f(msg);
  });
  // The answer, or an Error (its text) for the caller to pass on.
  const bidi = (method, params = {}) => new Promise((resolve, reject) => {
    const id = next++;
    pending.set(id, (m) => (m.type === "error" ? reject(new Error(`${method}: ${m.error}: ${m.message}`)) : resolve(m.result)));
    ws.send(JSON.stringify({ id, method, params }));
  });
  const { capabilities } = await bidi("session.new", { capabilities: {} });
  await bidi("session.subscribe", { events: ["log.entryAdded", "network.beforeRequestSent"] });

  let front = null; // the tab last opened or brought to the front
  const tabs = {
    async list() {
      const { contexts } = await bidi("browsingContext.getTree", { maxDepth: 0 });
      return contexts.map((c) => ({ type: "page", id: c.context, url: c.url, webSocketDebuggerUrl: c.context }));
    },
    async open(url, userContext) {
      const { context } = await bidi("browsingContext.create", { type: "tab", ...(userContext ? { userContext } : {}) });
      front = context;
      if (url !== "about:blank") await bidi("browsingContext.navigate", { context, url, wait: "none" });
      return { type: "page", id: context, url, webSocketDebuggerUrl: context };
    },
    close: (id) => { if (front === id) front = null; return bidi("browsingContext.close", { context: id }).catch(() => {}); },
    activate: (id) => { front = id; return bidi("browsingContext.activate", { context: id }); },
    version: async () => ({ Browser: `Firefox/${capabilities.browserVersion}` }),
  };

  // What page-test.mjs calls a session: `call` with DevTools names, and `ws`
  // whose "message" events carry the DevTools events it listens to.
  async function session(context) {
    const events = new EventTarget();
    const emit = (method, params) => events.dispatchEvent(new MessageEvent("message", { data: JSON.stringify({ method, params }) }));
    const intercepts = [];
    let wanted = [];
    // What a request sends, from the collector Fetch.enable sets up.
    const body = async (request, method) => {
      if (method === "GET") return undefined;
      try { return (await bidi("network.getData", { dataType: "request", request })).bytes.value; } catch { return undefined; }
    };
    const hear = ({ method, params }) => {
      if (method === "log.entryAdded" && params.type === "javascript" && params.level === "error" && params.source?.context === context) {
        emit("Runtime.exceptionThrown", { exceptionDetails: { text: params.text, exception: { description: params.text } } });
      } else if (method === "network.beforeRequestSent" && params.isBlocked && params.intercepts?.some((i) => intercepts.includes(i))) {
        const { request: id, url, method: how } = params.request;
        if (!wanted.some((w) => w.test(url))) bidi("network.continueRequest", { request: id }).catch(() => {});
        else body(id, how).then((postData) => emit("Fetch.requestPaused", { requestId: id, request: { url, method: how, postData } }));
      }
    };
    onEvent.add(hear);
    // Keys and presses go to the tab in front, as a person's do: one behind
    // another gets no focus here.
    const act = async (type, id, actions, parameters) => {
      if (front !== context) await tabs.activate(context);
      return bidi("input.performActions", { context, actions: [{ type, id, actions, ...(parameters ? { parameters } : {}) }] });
    };
    const evaluate = (expression) => bidi("script.evaluate", { expression, target: { context }, awaitPromise: true, userActivation: false });
    let touching = false;
    const METHODS = {
      "Page.enable": () => {}, "Runtime.enable": () => {}, "DOM.enable": () => {}, "DOM.getDocument": () => ({ root: { nodeId: 1 } }),
      "Emulation.setTouchEmulationEnabled": () => {},
      async "Runtime.evaluate"({ expression }) {
        const r = await evaluate(expression);
        if (r.type === "exception") return { exceptionDetails: { exception: { description: r.exceptionDetails.text } } };
        return { result: { value: plain(r.result) } };
      },
      "Page.addScriptToEvaluateOnNewDocument": ({ source }) => bidi("script.addPreloadScript", { functionDeclaration: `() => { ${source}\n}`, contexts: [context] }),
      "Emulation.setDeviceMetricsOverride": ({ width, height, deviceScaleFactor }) =>
        bidi("browsingContext.setViewport", { context, viewport: { width, height }, devicePixelRatio: deviceScaleFactor || 1 }),
      "Page.reload": () => bidi("browsingContext.reload", { context, wait: "none" }),
      "Page.navigate": ({ url }) => bidi("browsingContext.navigate", { context, url, wait: "none" }),
      "Page.captureScreenshot": ({ format = "png", quality }) =>
        bidi("browsingContext.captureScreenshot", { context, format: { type: `image/${format}`, ...(quality ? { quality: quality / 100 } : {}) } }),
      "Input.insertText": ({ text }) => act("key", "keys", [...(text ? [...text] : [KEYS.Delete])] // (nothing in the selection's place)
        .flatMap((value) => [{ type: "keyDown", value }, { type: "keyUp", value }])),
      "Input.dispatchKeyEvent": ({ type, key }) => act("key", "keys", [{ type: type === "keyUp" ? "keyUp" : "keyDown", value: KEYS[key] || key }]),
      "Input.dispatchMouseEvent"({ type, x, y, button, deltaX = 0, deltaY = 0 }) {
        [x, y] = [Math.round(x), Math.round(y)];
        if (type === "mouseWheel") return act("wheel", "wheel", [{ type: "scroll", x, y, deltaX: Math.round(deltaX), deltaY: Math.round(deltaY) }]);
        const move = { type: "pointerMove", x, y };
        return act("pointer", "mouse", type === "mouseMoved" ? [move]
          : [move, { type: type === "mousePressed" ? "pointerDown" : "pointerUp", button: BUTTON[button] ?? 0 }], { pointerType: "mouse" });
      },
      "Input.dispatchTouchEvent"({ type, touchPoints }) {
        const [p] = touchPoints;
        const actions = p ? [{ type: "pointerMove", x: Math.round(p.x), y: Math.round(p.y) }] : [];
        if (type === "touchStart") { actions.push({ type: "pointerDown", button: 0 }); touching = true; }
        else if (/^touch(End|Cancel)$/.test(type) && touching) { actions.push({ type: "pointerUp", button: 0 }); touching = false; }
        return actions.length ? act("pointer", "finger", actions, { pointerType: "touch" }) : {};
      },
      async "DOM.querySelector"({ selector }) {
        return { nodeId: (await evaluate(`document.querySelector(${JSON.stringify(selector)})`)).result.sharedId };
      },
      "DOM.setFileInputFiles": ({ nodeId, files }) => bidi("input.setFiles", { context, element: { sharedId: nodeId }, files }),
      async "Fetch.enable"({ patterns }) {
        // (BiDi's own patterns know no "*": all is stopped, the rest let go.)
        wanted = patterns.map(({ urlPattern }) => new RegExp(`^${urlPattern.split("*").map((x) => x.replace(/[\\^$.|?+()[\]{}]/g, "\\$&")).join(".*")}$`));
        await bidi("network.addDataCollector", { dataTypes: ["request"], maxEncodedDataSize: 1000000, contexts: [context] });
        intercepts.push((await bidi("network.addIntercept", { phases: ["beforeRequestSent"], contexts: [context] })).intercept);
      },
      "Fetch.continueRequest": ({ requestId }) => bidi("network.continueRequest", { request: requestId }),
      "Fetch.fulfillRequest": ({ requestId, responseCode, responseHeaders = [], body = "" }) => bidi("network.provideResponse", { request: requestId,
        statusCode: responseCode, reasonPhrase: "OK", headers: responseHeaders.map((h) => ({ name: h.name, value: { type: "string", value: h.value } })),
        body: { type: "base64", value: body } }),
      "Target.createBrowserContext": async () => ({ browserContextId: (await bidi("browser.createUserContext")).userContext }),
      "Target.createTarget": async ({ url, browserContextId }) => ({ targetId: (await tabs.open(url, browserContextId)).id }),
      async "Storage.getCookies"() { return cookies({}); },
      async "Network.getAllCookies"() { return cookies({ partition: { type: "context", context } }); },
    };
    const cookies = async (params) => ({ cookies: (await bidi("storage.getCookies", params)).cookies
      .map((c) => ({ ...c, value: c.value.value, sameSite: c.sameSite && c.sameSite[0].toUpperCase() + c.sameSite.slice(1) })) });
    const call = async (method, params = {}) => {
      const f = METHODS[method];
      if (!f) return { error: { message: `${method} is not bridged to Firefox` } };
      try { return { result: (await f(params)) || {} }; } catch (e) { return { error: { message: e.message } }; }
    };
    events.close = () => onEvent.delete(hear);
    return { ws: events, call };
  }
  return { proc, kill, tabs, session };
}
