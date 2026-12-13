// Wayfarer’s Codex demo: stands in for the mod's server inside the page, so
// the page runs from disk (index.html opened directly). The answers were
// recorded from a test server with made-up progress (window.DEMO, from
// demo-data.js); the walk and the logbook's updates are replayed in a loop.
// Changes (routes, markers, settings) are kept in memory until the page is
// reloaded.
"use strict";
(() => {
  const D = window.DEMO;
  const answers = D.answers;
  const parse = (k) => (answers[k] && answers[k].body != null ? JSON.parse(answers[k].body) : null);
  const state = {
    data: parse("/api/data"),
    itemsSettings: parse("/api/items/settings") || { hidden: null, follow_mods: null },
    guide: parse("/api/guide"),
    logbook: parse("/api/logbook"),
    explored: null,
    pos: null,
  };
  const ev = D.events.find((e) => e[1] === "explored");
  if (ev) state.explored = JSON.parse(ev[2]).all;

  const reply = (obj, status = 200) => new Response(obj == null ? "" : JSON.stringify(obj),
    { status, headers: { "Content-Type": "application/json" } });
  const notHere = () => reply({ error: "not in the demo" }, 404);
  const clone = (x) => JSON.parse(JSON.stringify(x));

  // --- routes and markers, as the mod's store keeps them ---------------------
  const isDone = (r, id) => r.progress.some((d) => d.waypoint === id);
  const view = (r) => {
    const i = r.waypoints.findIndex((w) => !isDone(r, w.id));
    r.next = i < 0 ? null : i;
    return clone(r);
  };
  const route = (id) => state.data.routes.find((r) => r.id === id);
  const slug = (name) => {
    const base = (name || "route").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "route";
    let id = base;
    for (let n = 2; route(id); n++) id = `${base}-${n}`;
    return id;
  };
  const withIds = (wps) => {
    let top = Math.max(0, ...wps.map((w) => w.id || 0));
    return wps.map((w) => ({ ...w, id: w.id || ++top }));
  };

  function write(method, path, body) {
    const p = path.split("/").filter(Boolean); // ["api", ...]
    const d = state.data;
    if (p[1] === "routes" && method === "POST" && p.length === 2) {
      const r = { id: slug(body.name), rev: 1, name: body.name || "Route", radius_m: body.radius_m || d.radius_default_m,
        waypoints: withIds(body.waypoints || []), progress: [], next: null };
      d.routes.push(r);
      return reply(view(r));
    }
    if (p[1] === "routes" && p[2]) {
      const r = route(decodeURIComponent(p[2]));
      if (!r) return notHere();
      if (method === "PUT") {
        if (body.rev != null && body.rev !== r.rev) return reply({ error: "the route changed" }, 409);
        r.name = body.name ?? r.name;
        r.radius_m = body.radius_m ?? r.radius_m;
        if (body.waypoints) {
          r.waypoints = withIds(body.waypoints);
          r.progress = r.progress.filter((x) => r.waypoints.some((w) => w.id === x.waypoint));
        }
        r.rev++;
        return reply(view(r));
      }
      if (method === "DELETE") {
        d.routes = d.routes.filter((x) => x !== r);
        if (d.active === r.id) d.active = null;
        return reply({});
      }
      if (method === "POST" && p[3] === "progress") {
        const now = Date.now();
        if (body.action === "reset") r.progress = [];
        else if (body.action === "set_next") {
          const at = r.waypoints.findIndex((w) => w.id === body.waypoint);
          if (at < 0) return notHere();
          const later = r.waypoints.slice(at).map((w) => w.id);
          r.progress = r.progress.filter((x) => !later.includes(x.waypoint));
          for (const w of r.waypoints.slice(0, at)) {
            if (!isDone(r, w.id)) r.progress.push({ waypoint: w.id, state: "skipped", unix_ms: now });
          }
        } else if (body.action === "toggle") {
          if (isDone(r, body.waypoint)) r.progress = r.progress.filter((x) => x.waypoint !== body.waypoint);
          else r.progress.push({ waypoint: body.waypoint, state: "reached", unix_ms: now });
        }
        r.rev++;
        return reply(view(r));
      }
    }
    if (path === "/api/active" && method === "POST") {
      d.active = body.route || null;
      return reply({ active: d.active });
    }
    if (p[1] === "markers") {
      if (method === "POST") {
        const mk = { id: Math.max(0, ...d.markers.map((m) => m.id)) + 1, label: body.label, x: body.x, y: body.y,
          map: body.map || "overworld", color: body.color || "gold" };
        d.markers.push(mk);
        return reply(clone(mk));
      }
      const mk = d.markers.find((m) => String(m.id) === p[2]);
      if (!mk) return notHere();
      if (method === "PUT") { Object.assign(mk, body); return reply(clone(mk)); }
      if (method === "DELETE") { d.markers = d.markers.filter((m) => m !== mk); return reply({}); }
    }
    if (path === "/api/items/settings" && method === "PUT") {
      Object.assign(state.itemsSettings, body);
      return reply(clone(state.itemsSettings));
    }
    if (path === "/api/guide" && method === "PUT") {
      Object.assign(state.guide.settings, body);
      return reply(clone(state.guide));
    }
    if (path === "/api/explored" && state.explored) {
      if (method === "PUT") state.explored.recording = !!body.record;
      if (method === "DELETE") state.explored.maps = {};
      return reply(clone(state.explored));
    }
    if (path === "/api/logbook/settings" && method === "POST") {
      Object.assign(state.logbook.settings, body);
      return reply(clone(state.logbook));
    }
    if (path === "/api/logbook/forget") return reply(clone(state.logbook));
    if (p[1] === "lan") return reply(parse("/api/lan"));
    return notHere();
  }

  function read(path, query) {
    if (path === "/api/data") return reply(clone(state.data));
    if (path === "/api/items/settings") return reply(clone(state.itemsSettings));
    if (path === "/api/guide") return reply(clone(state.guide));
    if (path === "/api/icons/items.json" || path === "/icons/items.json") return reply(D.icons);
    const m = path.match(/^\/api\/routes\/([^/]+)\/export$/);
    if (m) {
      const r = route(decodeURIComponent(m[1]));
      return r ? new Response(JSON.stringify({ format: "wayfarers-codex-route", version: 1, name: r.name, radius_m: r.radius_m, waypoints: r.waypoints }, null, 2), { status: 200, headers: { "Content-Type": "application/json" } }) : notHere();
    }
    const exact = answers[path + query];
    if (exact && exact.body != null) return new Response(exact.body, { status: exact.status, headers: { "Content-Type": exact.mime || "application/json" } });
    // The live trail since a moment: the replayed walk draws it.
    if (path === "/api/logbook/trail") {
      const map = new URLSearchParams(query).get("map");
      if (new URLSearchParams(query).has("since")) return reply({ map, pieces: [] });
    }
    // The events: the recorded page sizes, else the largest.
    if (path === "/api/logbook/events") {
      const all = answers["/api/logbook/events?limit=1000"];
      if (all) return new Response(all.body, { status: 200, headers: { "Content-Type": "application/json" } });
    }
    const plain = answers[path];
    if (plain && plain.body != null) return new Response(plain.body, { status: plain.status, headers: { "Content-Type": plain.mime || "application/json" } });
    return notHere();
  }

  const realFetch = window.fetch.bind(window);
  window.fetch = async (input, init = {}) => {
    const raw = typeof input === "string" ? input : input.url;
    const u = new URL(raw, "http://demo.invalid/");
    // Files beside the page (relative), and anything not the server's.
    const local = u.origin === "http://demo.invalid" || u.protocol === "file:";
    const path = u.protocol === "file:" ? u.pathname.slice(u.pathname.lastIndexOf("/icons/")) : u.pathname;
    if (!local || !(path.startsWith("/api/") || path === "/icons/items.json")) return realFetch(input, init);
    const method = (init.method || "GET").toUpperCase();
    if (method === "GET") return read(path, u.search);
    let body = {};
    try { body = init.body ? JSON.parse(init.body) : {}; } catch { /* none */ }
    return write(method, path, body);
  };

  // --- the event stream: the recorded walk and logbook in a loop ------------
  const once = D.events.filter((e) => !["position", "logbook", "path"].includes(e[1]));
  const loop = D.events.filter((e) => e[1] === "position" || e[1] === "logbook");
  const loopMs = loop.length ? loop[loop.length - 1][0] + 1000 : 1000;

  // The line to the active route's next waypoint, straight (the demo has no
  // walking paths).
  function pathEvent() {
    const r = route(state.data.active);
    const p = state.pos && state.pos.map;
    if (!r || !p) return null;
    const i = r.waypoints.findIndex((w) => !isDone(r, w.id));
    const w = r.waypoints[i];
    if (!w) return null;
    const len = Math.hypot(w.x - p.x, w.y - p.y);
    return { status: { state: "off", done: 0, total: 0, error: null, waiting: false, maps: [] },
      path: { target: { route: r.id, waypoint: w.id, name: w.name, map: w.map, x: w.x, y: w.y, h: w.h },
        map: p.name, from: [p.x, p.y], found: false, reason: "no_graph",
        points: [[p.x, p.y, 100], [w.x, w.y, w.h ?? 100]], length_m: len, straight_m: len, millis: 0, seq: Date.now() },
      searches: 0, kept_same: 0 };
  }

  class DemoEventSource {
    constructor(url) {
      this.url = url;
      this.readyState = 0;
      this.listeners = {};
      this.timers = [];
      this.onopen = null; this.onerror = null; this.onmessage = null;
      setTimeout(() => {
        this.readyState = 1;
        if (this.onopen) this.onopen({ type: "open" });
        for (const [, name, data] of once) this.emit(name, data);
        this.play(0);
        this.ticker = setInterval(() => { const pe = pathEvent(); if (pe) this.emit("path", JSON.stringify(pe)); }, 1000);
      }, 50);
    }
    play(start) {
      this.timers = [];
      for (const [t, name, data] of loop) {
        this.timers.push(setTimeout(() => {
          if (name === "position") {
            const p = JSON.parse(data);
            p.unix_ms = Date.now();
            state.pos = p;
            this.emit(name, JSON.stringify(p));
          } else {
            const o = JSON.parse(data);
            if (o && o.format) { state.logbook = { ...o, settings: state.logbook.settings }; this.emit(name, JSON.stringify(state.logbook)); }
            else this.emit(name, data);
          }
        }, start + t));
      }
      this.timers.push(setTimeout(() => this.play(0), start + loopMs));
    }
    emit(name, data) {
      const e = new MessageEvent(name, { data });
      for (const f of this.listeners[name] || []) f(e);
      if (name === "message" && this.onmessage) this.onmessage(e);
    }
    addEventListener(name, f) { (this.listeners[name] ||= []).push(f); }
    removeEventListener(name, f) { this.listeners[name] = (this.listeners[name] || []).filter((x) => x !== f); }
    close() { this.readyState = 2; clearInterval(this.ticker); for (const t of this.timers) clearTimeout(t); this.timers = []; }
  }
  DemoEventSource.CONNECTING = 0; DemoEventSource.OPEN = 1; DemoEventSource.CLOSED = 2;
  window.EventSource = DemoEventSource;
})();
