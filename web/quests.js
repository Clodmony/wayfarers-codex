// The Quests tab (stage 25): the questlines with their NPC, where each
// stands and which step is next, read live from the save's flags.
//
// `/api/quests/list` is `quests.json` as the game built it: every quest
// NPC's characters (one per place it can stand) with the flags that show
// each one, read from the game's layouts and event scripts, and the
// questlines: ordered steps, each with the flags that mark it done. The
// flags that are set come with the items' (`/api/items/picked` and the
// event stream), so the tab and the NPC markers follow the game as it is
// played. The rules here are the ones of `QuestLine::state` in
// crates/codex-items/src/quests.rs:
//
// - a step is done when its flags say so, or when a later step that is
//   not optional is done;
// - the current step is the first that is neither done nor optional;
// - the first end whose flags hold decides done, failed or locked; a dead
//   NPC without an end is failed.
//
// Spoiler-free (this tab's switch, the Items tab's or the Places tab's):
// only NPCs already met are listed and drawn, with their place and the
// steps up to the next one; later steps, outcomes and NPCs not met stay
// hidden.
//
// Rewards (stage 34): each line's `rewards` say what doing it gives,
// read from the item list at build time: an NPC's gifts, what lies on
// its body, what a step or an end gives, shop stock the line unlocks,
// the bell bearings and the stock they open. Each is tied to the step
// (`step`) or the end (`end`) that gives it, or to the NPC's death
// (`dead`); an end's rewards are locked by the other ends (`locked_by`).
// A reward is ticked once its flag is set (picked up; a ware: sold out);
// a click opens the item's details (items.js, merchants.js). Spoiler-free:
// only the rewards of steps reached (and those picked up) are named, the
// rest are counted.
"use strict";

(() => {
  const STORE_KEY = "wayfarers-codex-quests";
  const STATE = {
    not_met: { label: "Not met", cls: "quest-notmet" },
    active: { label: "In progress", cls: "quest-active" },
    done: { label: "Done", cls: "quest-done" },
    failed: { label: "Failed", cls: "quest-failed" },
    locked: { label: "Locked", cls: "quest-locked" },
  };
  // The order of the tab's groups.
  const GROUPS = [
    ["active", "In progress"],
    ["not_met", "Not met yet"],
    ["done", "Done"],
    ["failed", "Failed or locked"],
  ];

  const quests = {
    status: { state: "off" },
    file: null,
    loading: null,
    npcs: new Map(), // name id → NPC
    found: new Set(), // the flags that are set
    known: false, // flags read from the game
    open: null, // the id of the line whose steps are shown
    settings: Object.assign(
      { show: true, spoiler: false },
      (() => { try { return JSON.parse(localStorage.getItem(STORE_KEY)) || {}; } catch { return {}; } })(),
    ),
    query: "",
  };
  const save = () => {
    try { localStorage.setItem(STORE_KEY, JSON.stringify(quests.settings)); } catch { /* private mode */ }
  };
  if (options.get("npcs") === "1") quests.settings.show = true;
  if (options.get("npcs") === "0") quests.settings.show = false;
  if (options.get("spoiler") === "1") quests.settings.spoiler = true;
  if (options.get("spoiler") === "0") quests.settings.spoiler = false;

  const boxOn = (id) => !!($(id) && $(id).checked);
  const spoilerFree = () => quests.settings.spoiler || boxOn("items-spoiler") || boxOn("places-spoiler");

  // --- flags to steps ------------------------------------------------------------

  const on = (f) => quests.found.has(f);
  // One condition of a list: a flag (negative: must be off) or a range of
  // flags with the state wanted (0 all off, 1 all on, 2 any on, 3 any off).
  function litHolds(l) {
    if (typeof l === "number") return l < 0 ? !on(-l) : on(l);
    const [lo, hi] = l.r;
    let any = false, all = true;
    for (let f = lo; f <= hi; f++) { if (on(f)) any = true; else all = false; }
    return l.s === 0 ? !any : l.s === 1 ? all : l.s === 2 ? any : !all;
  }
  // Any of the lists, each with all of its conditions.
  const holds = (cond) => (cond || []).some((all) => all.every(litHolds));

  function stateOf(line) {
    const done = line.steps.map((s) => holds(s.done));
    let later = false;
    for (let i = line.steps.length - 1; i >= 0; i--) {
      if (line.steps[i].kind === "optional") continue;
      done[i] = done[i] || later;
      later = later || done[i];
    }
    let step = line.steps.findIndex((s, i) => !done[i] && s.kind !== "optional");
    const end = line.ends.findIndex((e) => holds(e.when));
    const dead = (line.dead || []).some(on);
    const progress = end >= 0 ? line.ends[end].kind
      : dead ? "failed"
        : step < 0 && line.steps.length ? "done"
          : done.some(Boolean) || holds(line.met) ? "active" : "not_met";
    if (progress !== "active" && progress !== "not_met") step = -1;
    return { progress, done, step, end, dead };
  }

  // Where the line's NPCs stand now: `[{ npc, place }]`.
  function standing(line) {
    const out = [];
    for (const id of line.npcs) {
      const npc = quests.npcs.get(id);
      const here = ((npc && npc.places) || []).filter((place) => !place.always && holds(place.when));
      // Of several places at once, those the game's scripts are sure of.
      const sure = here.some((place) => !place.unsure);
      for (const place of here) if (!(sure && place.unsure)) out.push({ npc, place });
    }
    return out;
  }

  const met = (st) => st.progress !== "not_met";
  const listed = (line, st) => !spoilerFree() || met(st);
  const placeName = (p) => p.near || (p.dungeon ? "a dungeon" : "a place off the map");
  const placeLine = (p) => (p.x == null ? `${placeName(p)} (not on the map)`
    : p.dungeon ? `${placeName(p)} (shown at its entrance)` : placeName(p));

  // Where "Go here" for a step leads: the step's own spot, else where its
  // NPC stands now.
  function stepSpot(line, step) {
    if (step.at) return { ...step.at, name: step.near || line.name };
    if (step.npc == null) return null;
    const here = standing(line).find((s) => s.npc.id === step.npc && s.place.x != null);
    return here ? { map: here.place.map, x: here.place.x, y: here.place.y, h: here.place.h, name: here.place.near || here.npc.name } : null;
  }

  // --- the list ------------------------------------------------------------------

  let pollTimer = null;
  function onStatus(st) {
    quests.status = st;
    if (st.state === "ready" && st.build && (!quests.file || quests.file.build !== st.build)) loadList(st.build);
    clearTimeout(pollTimer);
    // No event tells of the quests: ask again until they are built.
    if (st.state === "off" || st.state === "building" || st.state === "waiting") {
      pollTimer = setTimeout(fetchQuests, st.state === "off" ? 5000 : 1500);
    }
    renderPanel();
  }

  async function loadList(build) {
    if (quests.loading === build) return;
    quests.loading = build;
    try {
      const res = await fetch("/api/quests/list", { cache: "no-store" });
      if (!res.ok) throw new Error(res.status);
      const file = await res.json();
      quests.npcs = new Map(file.npcs.map((n) => [n.id, n]));
      quests.file = file;
    } catch {
      clearTimeout(pollTimer);
      pollTimer = setTimeout(fetchQuests, 3000);
    }
    quests.loading = null;
    redraw();
  }

  async function fetchQuests() {
    try {
      onStatus(await fetch("/api/quests", { cache: "no-store" }).then((r) => r.json()));
    } catch {
      clearTimeout(pollTimer);
      pollTimer = setTimeout(fetchQuests, 5000);
    }
  }

  async function fetchFound() {
    try {
      const picked = await fetch("/api/items/picked", { cache: "no-store" }).then((r) => r.json());
      if (picked.known) onPicked({ all: picked.flags });
    } catch { /* the event stream brings it */ }
  }

  function onPicked(msg) {
    if (msg.all) quests.found = new Set(msg.all);
    for (const f of msg.add || []) quests.found.add(f);
    for (const f of msg.remove || []) quests.found.delete(f);
    quests.known = true;
    redraw();
  }

  // --- the map layer ---------------------------------------------------------------

  // Over the places (595), under waypoints and markers (600).
  map.createPane("npcs").style.zIndex = 597;
  const layer = L.layerGroup().addTo(map);
  const popup = L.popup({ minWidth: 280, maxWidth: 340, className: "place-popup quest-popup" });

  const npcIcon = (st) => L.divIcon({
    className: `quest-npc ${STATE[st.progress].cls}`,
    html: '<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><circle cx="12" cy="12" r="11" class="quest-npc-disc"/>'
      + '<circle cx="12" cy="9" r="3.6" class="quest-npc-mark"/><path d="M5 19.5c1-4 4-5.5 7-5.5s6 1.500 7 5.500" class="quest-npc-mark"/></svg>',
    iconSize: [22, 22],
  });

  // The NPCs drawn now: `[{ line, st, npc, place }]` on the shown map.
  function markers() {
    const out = [];
    if (!quests.file || !quests.known) return out;
    for (const line of quests.file.lines) {
      const st = stateOf(line);
      if (!listed(line, st)) continue;
      for (const s of standing(line)) {
        if (s.place.x != null && s.place.map === shownMap) out.push({ line, st, ...s });
      }
    }
    return out;
  }

  function redraw() {
    layer.clearLayers();
    renderPanel();
    // The route's stops that wait on a quest follow the flags (plan.js).
    if (typeof questStopsChanged === "function") questStopsChanged();
    if (!quests.settings.show) return;
    for (const m of markers()) {
      const mk = L.marker(ll(m.place.x, m.place.y), { icon: npcIcon(m.st), pane: "npcs", keyboard: false,
        title: m.npc.name, zIndexOffset: m.st.progress === "active" ? 100 : 0 });
      mk.on("click", () => openNpc(m));
      mk.on("contextmenu", () => openNpc(m));
      mk.addTo(layer);
    }
  }

  function badge(st) {
    const s = STATE[st.progress];
    const text = st.progress === "active" && st.step >= 0 ? `${s.label}: step ${st.step + 1}` : s.label;
    return el("span", { class: `quest-badge ${s.cls}`, textContent: text });
  }

  function wikiLink(line) {
    return el("p", { class: "small quest-wiki" }, el("a", { href: wikiUrl(line.wiki), target: "_blank",
      rel: "noopener noreferrer", textContent: "More on the wiki", title: "Open the NPC's page on the Elden Ring wiki (eldenring.wiki.gg)" }));
  }

  // The popup of an NPC's marker: who, where, the next step.
  function openNpc(m) {
    const parts = [
      el("div", { class: "quest-popup-head" }, el("strong", { class: "item-title quest-npc-name", textContent: m.npc.name }), badge(m.st)),
      el("p", { class: "muted quest-where", textContent: `Now at ${placeLine(m.place)}` }),
    ];
    if (m.npc.name !== m.line.name) parts.push(el("p", { class: "muted small", textContent: `Questline: ${m.line.name}` }));
    const step = m.st.step >= 0 ? m.line.steps[m.st.step] : null;
    if (step) parts.push(el("p", { class: "quest-next" }, el("span", { class: "quest-next-label", textContent: "Next: " }), step.text));
    parts.push(el("button", { class: "link small quest-open", type: "button", textContent: "Show the questline",
      onclick: later(() => { map.closePopup(); openLine(m.line.id); }) }));
    parts.push(wikiLink(m.line));
    parts.push(routeButtons({ name: m.npc.name, x: m.place.x, y: m.place.y, h: m.place.h, map: m.place.map }, "quest"));
    fitPopup(popup).setLatLng(ll(m.place.x, m.place.y))
      .setContent(el("div", { class: "item-popup-body place-popup-body detail-body quest-popup-body" }, ...parts)).openOn(map);
  }

  // Shows a spot on the map (a step's or an NPC's).
  function showSpot(spot) {
    followBox.checked = false;
    if (spot.map !== shownMap) pickMap(spot.map);
    map.setView(ll(spot.x, spot.y), Math.max(map.getZoom(), 0));
  }

  // --- rewards (stage 34) ---------------------------------------------------------

  // How many reward chips a closed line shows before "+N more".
  const REWARDS_CLOSED = 6;
  const HOW = { gift: "Given by", pickup: "Picked up", body: "Dropped by", boss: "Reward for defeating", shop: "Sold by" };

  const rewardsOf = (line) => line.rewards || [];
  const got = (r) => !!r.flag && on(r.flag);
  // The last step spoiler-free mode shows (as `details` does).
  const lastShown = (line, st) => (st.step >= 0 ? st.step : line.steps.length - 1);
  // Whether the reward may be named: always, or in spoiler-free mode once
  // picked up or once the step, end or death that gives it is reached.
  function rewardShown(line, st, r) {
    if (!spoilerFree() || got(r)) return true;
    if (r.step != null) return r.step <= lastShown(line, st) || st.done[r.step];
    if (r.end != null) return st.end === r.end;
    if (r.dead) return st.dead;
    return false;
  }
  // Out of reach in this playthrough: an end that locks it was reached
  // (`locked_by`: since stage 72 a body reward of an NPC who dies at
  // several ends is locked only by the others), or the line failed
  // before its step.
  const endLocks = (st, r) => st.end >= 0 && st.end !== r.end && (r.locked_by || []).includes(st.end);
  function rewardLocked(line, st, r) {
    if (got(r) || (r.from && holds(r.from))) return false;
    if (r.end != null) return endLocks(st, r);
    if (r.step != null) return (st.progress === "failed" || st.progress === "locked") && !st.done[r.step];
    // Dropped only where the NPC dies (`from`): they died elsewhere.
    return !!r.dead && !!r.from && st.dead;
  }
  const rewardName = (r) => {
    const first = itemLabel(r.items[0]);
    return r.items.length > 1 ? `${first} +${r.items.length - 1}` : first;
  };
  // What the hover says: every item, who gives it, the stock it opens.
  function rewardTitle(line, st, r) {
    const parts = [r.items.map(itemLabel).join(", ")];
    const who = r.how === "body" && !r.who && !r.from ? line.name : r.who;
    if (r.how === "shop") parts.push(`${HOW.shop} ${who || "a merchant"}${r.runes ? ` for ${r.runes.toLocaleString("en-US")} runes` : ""}`);
    else if (who && HOW[r.how]) parts.push(`${HOW[r.how]} ${who}`);
    if (r.opens) parts.push(`Opens ${r.opens.n} wares at ${r.opens.by || "the Twin Maiden Husks"}`);
    parts.push(got(r) ? (r.how === "shop" ? "Bought out" : "Picked up") : rewardLocked(line, st, r) ? "Out of reach in this playthrough" : "Click for its details");
    return parts.join(" · ");
  }

  function rewardChip(line, st, r) {
    const have = got(r);
    const locked = rewardLocked(line, st, r);
    const b = el("button", { class: `quest-reward${have ? " got" : ""}${locked ? " locked" : ""}${r.how === "shop" ? " shop" : ""}`,
      type: "button", title: rewardTitle(line, st, r), onclick: later(() => openReward(line, r)) });
    b.dataset.flag = String(r.flag);
    const i = r.items[0];
    b.append(iconEl(i.ic, 20, "list-icon") || el("span", { class: "swatch", style: `background:${CAT_COLOR[i.cat] || CAT_COLOR.other}` }));
    if (have) b.append(el("span", { class: "quest-reward-tick", "aria-label": "picked up", textContent: "✓" }));
    b.append(el("span", { class: "quest-reward-name", textContent: rewardName(r) }));
    if (r.how === "shop") b.append(el("span", { class: "quest-reward-how", textContent: "shop" }));
    if (r.opens) b.append(el("span", { class: "quest-reward-how", textContent: `+${r.opens.n} wares` }));
    return b;
  }

  const hiddenNote = (n) => el("p", { class: "muted small quest-rewards-hidden",
    textContent: `${n} more reward${n === 1 ? "" : "s"} (hidden: spoiler-free mode)` });

  // A closed line: one compact row of chips.
  function rewardsRow(line, st) {
    const all = rewardsOf(line);
    if (!all.length) return null;
    const shown = all.filter((r) => rewardShown(line, st, r));
    const row = el("div", { class: "quest-rewards closed" }, el("span", { class: "quest-rewards-label", textContent: "Rewards" }));
    shown.slice(0, REWARDS_CLOSED).forEach((r) => row.append(rewardChip(line, st, r)));
    const more = shown.length - REWARDS_CLOSED;
    if (more > 0) {
      row.append(el("button", { class: "link small quest-rewards-more", type: "button", textContent: `+${more} more`,
        onclick: () => { quests.open = line.id; renderPanel(); } }));
    }
    const hidden = all.length - shown.length;
    if (hidden) row.append(el("span", { class: "muted small quest-rewards-hidden", textContent: `${shown.length ? "+" : ""}${hidden} more reward${hidden === 1 ? "" : "s"}` }));
    return row;
  }

  // An opened line: the rewards grouped by step, by end, on the body and
  // by the line as a whole.
  function rewardsBox(line, st) {
    const all = rewardsOf(line);
    if (!all.length) return null;
    const groups = new Map();
    let hidden = 0;
    for (const r of all) {
      if (!rewardShown(line, st, r)) { hidden++; continue; }
      const key = r.step != null ? `s${r.step}` : r.end != null ? `e${r.end}` : r.dead ? "dead" : "line";
      if (!groups.has(key)) groups.set(key, []);
      groups.get(key).push(r);
    }
    const box = el("div", { class: "quest-rewards open" });
    for (const [key, rs] of groups) {
      const g = el("div", { class: "quest-reward-group" });
      g.dataset.group = key;
      const r0 = rs[0];
      let label, locks = null;
      if (r0.step != null) {
        label = `Step ${r0.step + 1}`;
        g.title = line.steps[r0.step].text;
      } else if (r0.end != null) {
        const e = line.ends[r0.end];
        label = e.kind === "done" ? "Outcome" : e.kind === "failed" ? "If it fails" : "If locked";
        g.append(el("p", { class: "small quest-reward-end", textContent: e.text }));
        const by = (r0.locked_by || []).filter((j) => line.ends[j]);
        if (by.length && !spoilerFree()) {
          locks = el("p", { class: "muted small quest-reward-locks" }, el("span", { class: "quest-tag warn", textContent: "Locked by" }),
            " ", by.map((j) => line.ends[j].text).join(" · "));
        }
      } else if (r0.dead) label = `If ${line.name} dies`;
      else label = `From ${line.name}`;
      g.prepend(el("span", { class: "quest-reward-label", textContent: label }));
      if (locks) g.append(locks);
      g.append(el("div", { class: "quest-reward-chips" }, ...rs.map((r) => rewardChip(line, st, r))));
      box.append(g);
    }
    if (hidden) box.append(hiddenNote(hidden));
    return box;
  }

  // Where an item's popup opens: where it lies, else where the NPC
  // stands, else the middle of the map shown.
  function spotOf(line, places) {
    const p = (places || []).find((q) => q.x != null && q.map);
    if (p) return { x: p.x, y: p.y, h: p.h, map: p.map };
    const d = (places || []).find((q) => q.dungeon);
    const dg = d && items.file && (items.file.dungeons || []).find((x) => x.id === d.dungeon);
    if (dg && dg.x != null) return { x: dg.x, y: dg.y, h: dg.h, map: dg.map };
    const here = standing(line).find((s) => s.place.x != null);
    if (here) return { x: here.place.x, y: here.place.y, h: here.place.h, map: here.place.map };
    const c = map.getCenter();
    return { x: c.lng, y: -c.lat, map: shownMap };
  }

  // Opens the reward's details: the item list's entry (or the ware in its
  // shop), with the way back to the line. Following the player stops, as
  // for any spot shown: the next position would pan the map back to them
  // and the details out of view.
  function openReward(line, r) {
    const back = { label: line.name, go: () => { map.closePopup(); openLine(line.id); } };
    const I = window.codexItems;
    if (!I) return;
    followBox.checked = false;
    const f = items.file;
    let at;
    if (r.how === "shop" && f && window.codexMerchants && window.codexMerchants.showWare) {
      const i = r.items[0];
      for (const m of f.merchants || []) {
        for (const s of m.sells) {
          const shop = (f.shops || []).find((x) => x.id === s.shop);
          const w = shop && shop.wares.find((x) => x.rel === r.rel && x.id === i.id && x.t === i.t);
          if (!w || (r.who && m.name !== r.who)) continue;
          at = spotOf(line, m.places);
          if (at.map !== shownMap) pickMap(at.map);
          window.codexMerchants.showWare(m, s, w, at, back);
          return;
        }
      }
    }
    const e = (f && f.entries.find((x) => x.flag === r.flag && r.how !== "shop"))
      || { flag: r.flag, kind: "reward", source: r.how === "body" ? "enemy" : r.how === "pickup" ? "treasure" : r.how === "shop" ? "npc" : r.how,
        who: r.who || null, items: r.items, places: [] };
    at = spotOf(line, e.places);
    if (at.map !== shownMap) pickMap(at.map);
    I.showEntry(e, at, back);
  }

  // The icons come with the item list, maybe after the quests: draw again
  // once they are there.
  let iconWait = null;
  function waitForIcons() {
    if (iconWait || (items.icons && items.icons.sheets)) return;
    iconWait = setTimeout(() => { iconWait = null; if (items.icons) renderPanel(); else if (items.file || items.iconsLoading) waitForIcons(); }, 1500);
  }

  // --- route stops that wait on a quest (stage 72) ------------------------------------

  // A route stop whose items are quest rewards (the item flags of its
  // `items`) waits on the quest while each of them that is not picked up
  // is tied to a step, an end or a death not reached yet. One item that
  // is not a quest reward (shop stock and merchants' bell bearings are
  // not), or one whose tie is reached, makes the stop worth the walk.
  // Ready, for a reward tied to:
  // - step i: a gift, a pickup or a boss's reward once the steps before i
  //   are done (step i is getting it: a chest opened with the key of the
  //   step before); what lies on a body once step i is done;
  // - end e: when that end holds (another end: out of reach);
  // - the NPC's death: when the NPC is dead;
  // - the line as a whole: once the line is met.
  // One with a condition of its own (`from`: its step is done by nothing
  // but the pickup itself) is ready while that holds, and only then.
  // A reward out of reach this playthrough (rewardLocked) is "lost".
  let byFlag = null, byFlagOf = null;
  function rewardsByFlag() {
    if (byFlagOf !== quests.file) {
      byFlagOf = quests.file;
      byFlag = new Map();
      for (const line of quests.file.lines) {
        for (const r of rewardsOf(line)) {
          if (r.how === "shop" || !r.flag) continue;
          if (!byFlag.has(r.flag)) byFlag.set(r.flag, []);
          byFlag.get(r.flag).push({ line, r });
        }
      }
    }
    return byFlag;
  }
  function rewardReady(line, st, r) {
    if (got(r)) return "ready";
    if (r.from && holds(r.from)) return "ready";
    if (rewardLocked(line, st, r)) return "lost";
    if (r.from) return "wait";
    if (r.step != null) return st.done[r.step] || (r.how !== "body" && missingBefore(line, st, r.step) < 0) ? "ready" : "wait";
    if (r.end != null) return st.end >= 0 && !endLocks(st, r) ? "ready" : "wait";
    if (r.dead) return st.dead ? "ready" : "wait";
    return st.progress !== "not_met" ? "ready" : "wait";
  }
  const questName = (line) => `${line.name}'s quest`;
  // The first step before step `i` that is not done (optional ones
  // aside), or -1.
  const missingBefore = (line, st, i) => line.steps.findIndex((s, k) => k < i && s.kind !== "optional" && !st.done[k]);
  // What the page says of the tie: "dropped by Sorcerer Thops, step 3 of 4".
  // What the stop waits for, after "Needs <quest>: ": what the step
  // still missing gives ("the Discarded Palace Key"), else that step;
  // what lies on a body: the step, end or death that leaves it.
  function tieText(line, st, r) {
    const who = r.who || line.name;
    const how = !r.who && r.from ? "" : r.how === "body" ? ` (dropped by ${who})` : r.how === "gift" ? ` (given by ${who})`
      : r.how === "boss" ? ` (for defeating ${who})` : "";
    const steps = line.steps.length;
    const k = r.step != null && (r.how !== "body" || r.from) ? missingBefore(line, st, r.step) : -1;
    if (k >= 0) {
      const gives = rewardsOf(line).filter((x) => x.step === k && x.how !== "shop" && x.items.length);
      return (gives.length ? `the ${gives.map((x) => itemLabel(x.items[0])).join(", the ")}` : `step ${k + 1} of ${steps} first`) + how;
    }
    const when = r.step != null ? `step ${r.step + 1} of ${steps}`
      : r.end != null ? `its end “${line.ends[r.end].text}”`
        : r.dead ? `${line.name}'s death` : "meeting them";
    return when + how;
  }
  // What the route stop `w` waits on: null when nothing (or no quest
  // reward), undefined while the quests, their flags or an older stop's
  // items (gates.js `stopFlags`) are not known;
  // else `{ line, r, lost, quest, needs, text }`. `needs` is what the
  // page writes on the waypoint for the game's banner (plan.js).
  function stopNeeds(w) {
    if (!quests.file || !quests.known) return undefined;
    const all = window.codexGates ? window.codexGates.stopFlags(w) : w.items || [];
    if (!all) return undefined;
    const flags = all.filter((f) => !on(f));
    if (!flags.length) return null;
    const index = rewardsByFlag();
    let wait = null, lost = null;
    for (const f of flags) {
      const ties = index.get(f);
      if (!ties) return null;
      let mine = null;
      for (const t of ties) {
        const k = rewardReady(t.line, stateOf(t.line), t.r);
        if (k === "ready") return null;
        if (k === "wait" || !mine) mine = { ...t, lost: k === "lost" };
      }
      if (!mine.lost) wait = wait || mine;
      else lost = lost || mine;
    }
    const t = wait || lost;
    const quest = questName(t.line);
    // The NPC is named once the line is met; before that the game's
    // banner says "a quest" (the same on every device, so pages agree),
    // and so does the page in spoiler-free mode (as the Quests tab).
    const met = stateOf(t.line).progress !== "not_met";
    const said = met ? quest : "a quest";
    const shown = met || !spoilerFree() ? quest : "a quest";
    return {
      line: t.line, r: t.r, lost: t.lost, quest,
      // As the server keeps it (at most 80 characters, trimmed).
      needs: (t.lost ? `${said}, now out of reach` : said).slice(0, 80).trim(),
      text: t.lost ? (shown === quest ? `Out of reach: ${quest} went another way in this playthrough` : "Out of reach in this playthrough")
        : shown === quest ? `Needs ${quest}: ${tieText(t.line, stateOf(t.line), t.r)}` : "Needs a quest",
    };
  }
  // The line's steps still ahead with a spot, as "Go here" would put
  // them: `[{ name, x, y, h, map }]`, in the line's order.
  function stepsAhead(line) {
    const st = stateOf(line);
    const from = Math.max(st.step, 0);
    const out = [];
    line.steps.forEach((step, i) => {
      if (i < from || st.done[i]) return;
      const spot = stepSpot(line, step);
      if (!spot || spot.x == null) return;
      if (out.some((o) => o.map === spot.map && Math.abs(o.x - spot.x) <= 0.5 && Math.abs(o.y - spot.y) <= 0.5)) return;
      out.push({ name: `Step ${i + 1} · ${spot.name}`.slice(0, 80), x: spot.x, y: spot.y, h: spot.h, map: spot.map });
    });
    return out;
  }

  // --- the tab ---------------------------------------------------------------------

  function stepRow(line, st, i) {
    const step = line.steps[i];
    const current = i === st.step;
    const cls = ["quest-step", st.done[i] ? "done" : "", current ? "current" : "", `kind-${step.kind}`].filter(Boolean).join(" ");
    const li = el("li", { class: cls });
    li.dataset.step = String(i + 1);
    const mark = el("span", { class: "quest-tick", "aria-hidden": "true", textContent: st.done[i] ? "✓" : current ? "➤" : "" });
    const body = el("div", { class: "quest-step-body" });
    const text = el("p", { class: "quest-step-text", textContent: step.text });
    if (st.done[i]) text.prepend(el("span", { class: "sr-only", textContent: "Done: " }));
    if (current) text.prepend(el("span", { class: "sr-only", textContent: "Next: " }));
    body.append(text);
    const tags = [];
    if (step.kind === "optional") tags.push(el("span", { class: "quest-tag", textContent: "Optional" }));
    if (step.kind === "no_return") tags.push(el("span", { class: "quest-tag warn", textContent: "Point of no return" }));
    if (step.near) tags.push(el("span", { class: "quest-tag place", textContent: step.near }));
    if (tags.length) body.append(el("p", { class: "quest-tags" }, ...tags));
    if (step.note) body.append(el("p", { class: "muted small quest-note", textContent: step.note }));
    const spot = stepSpot(line, step);
    if (spot && (current || !st.done[i])) {
      const row = routeButtons({ name: spot.name, x: spot.x, y: spot.y, h: spot.h, map: spot.map }, "quest");
      row.classList.add("quest-go");
      row.append(el("button", { class: "small quest-show", type: "button", textContent: "Show on map", onclick: () => showSpot(spot) }));
      if (current) body.append(row);
      else body.append(el("button", { class: "link small quest-show", type: "button", textContent: "Show on map", onclick: () => showSpot(spot) }));
    } else if (current) {
      body.append(el("p", { class: "muted small quest-nospot", textContent: "No map position for this step." }));
    }
    li.append(mark, body);
    return li;
  }

  function details(line, st) {
    const box = el("div", { class: "quest-detail" });
    const hide = spoilerFree();
    // Where the NPCs are now.
    const here = standing(line);
    const where = el("ul", { class: "quest-places" });
    for (const s of here) {
      const li = el("li", {}, el("span", { class: "quest-place-npc", textContent: `${s.npc.name}: ` }), placeLine(s.place));
      if (s.place.unsure) li.append(el("span", { class: "muted small", textContent: " (not sure)" }));
      if (s.place.x != null) {
        li.append(" ", el("button", { class: "link small quest-npc-show", type: "button", textContent: "Show on map",
          onclick: () => showSpot(s.place) }));
      }
      where.append(li);
    }
    if (here.length) box.append(el("h3", { textContent: "Now" }), where);
    else if (quests.known && (st.progress === "active" || st.progress === "not_met")) {
      box.append(el("p", { class: "muted small quest-nowhere", textContent: "Not standing anywhere right now (or the game's script for the place is not understood)." }));
    }
    // The steps: all of them, or up to the next one.
    const last = hide ? (st.step >= 0 ? st.step : line.steps.length - 1) : line.steps.length - 1;
    const list = el("ol", { class: "quest-steps" });
    let hidden = 0;
    line.steps.forEach((step, i) => {
      if (i <= last || (hide && st.done[i])) list.append(stepRow(line, st, i));
      else hidden++;
    });
    box.append(el("h3", { textContent: "Steps" }), list);
    if (hidden) {
      box.append(el("p", { class: "muted small quest-hidden", textContent:
        `${hidden} later step${hidden === 1 ? "" : "s"} hidden: spoiler-free mode` }));
    }
    // What the line gives.
    const rewards = rewardsBox(line, st);
    if (rewards) box.append(el("h3", { class: "quest-rewards-head", textContent: "Rewards" }), rewards);
    // The outcomes: all, or only the one reached.
    const ends = line.ends.map((e, i) => ({ e, i })).filter(({ i }) => !hide || i === st.end);
    if (ends.length) {
      const ul = el("ul", { class: "quest-ends" });
      for (const { e, i } of ends) {
        ul.append(el("li", { class: `quest-end kind-${e.kind}${i === st.end ? " reached" : ""}` },
          el("span", { class: `quest-tag ${e.kind === "done" ? "ok" : "warn"}`, textContent: e.kind === "done" ? "Outcome" : e.kind === "failed" ? "Fails" : "Locks" }),
          " ", e.text, i === st.end ? el("span", { class: "quest-reached", textContent: " (reached)" }) : ""));
      }
      box.append(el("h3", { textContent: hide ? "Outcome" : "Outcomes" }), ul);
    }
    if (st.dead && st.end < 0) box.append(el("p", { class: "quest-dead", textContent: "The NPC is dead: the questline cannot go on." }));
    if (!hide && line.sure) box.append(el("p", { class: "muted small quest-sure", textContent: `How sure: ${line.sure}` }));
    box.append(wikiLink(line));
    return box;
  }

  function lineRow(line, st) {
    const open = quests.open === line.id;
    const li = el("li", { class: `quest-line ${STATE[st.progress].cls}${open ? " open" : ""}` });
    li.dataset.quest = line.id;
    const head = el("button", { class: "quest-head", type: "button", "aria-expanded": String(open),
      onclick: () => { quests.open = open ? null : line.id; renderPanel(); } });
    head.append(el("span", { class: "quest-name", textContent: line.name }), badge(st));
    if (line.dlc) head.append(el("span", { class: "quest-tag dlc", textContent: "DLC" }));
    li.append(head);
    if (!open) {
      const here = standing(line)[0];
      const step = st.step >= 0 ? line.steps[st.step] : null;
      const end = st.end >= 0 ? line.ends[st.end] : null;
      const sum = el("div", { class: "quest-summary" });
      if (here && met(st)) sum.append(el("p", { class: "muted small quest-at", textContent: `${here.npc.name === line.name ? "Now" : here.npc.name} at ${placeLine(here.place)}` }));
      if (step) sum.append(el("p", { class: "small quest-current", textContent: step.text }));
      else if (end) sum.append(el("p", { class: "small quest-current", textContent: end.text }));
      const rewards = rewardsRow(line, st);
      if (rewards) sum.append(rewards);
      li.append(sum);
    } else li.append(details(line, st));
    return li;
  }

  function renderPanel() {
    const st = quests.status;
    const state = $("quests-state");
    if (!state) return;
    $("quests-show").checked = quests.settings.show;
    $("quests-spoiler").checked = quests.settings.spoiler;
    const ready = !!quests.file;
    $("quests-body").hidden = !ready;
    if (!ready) {
      state.textContent = st.state === "failed" ? `The quests could not be read: ${st.error || "unknown error"}`
        : st.state === "building" ? "Reading the quests from your game files…"
          : st.state === "unsupported" ? "Quests need a supported game version."
            : "No quests yet: they are read from your game files once the game runs.";
      return;
    }
    const all = quests.file.lines.map((line) => ({ line, st: stateOf(line) }));
    if (all.some(({ line }) => rewardsOf(line).length)) waitForIcons();
    const count = (p) => all.filter((x) => x.st.progress === p).length;
    state.textContent = quests.known
      ? `${all.length} questlines: ${count("active")} in progress, ${count("done")} done, ${count("failed") + count("locked")} failed, ${count("not_met")} not met.`
      : `${all.length} questlines. Waiting for the game: the save's flags are not read yet.`;
    const q = quests.query;
    const shown = all.filter(({ line, st: s }) => listed(line, s)
      && (!q || line.name.toLowerCase().includes(q) || line.npcs.some((id) => ((quests.npcs.get(id) || {}).name || "").toLowerCase().includes(q))));
    const lists = $("quests-lists");
    lists.replaceChildren();
    for (const [key, heading] of GROUPS) {
      const rows = shown.filter(({ st: s }) => (key === "failed" ? s.progress === "failed" || s.progress === "locked" : s.progress === key));
      if (!rows.length) continue;
      const ul = el("ul", { class: "quest-list" });
      rows.forEach(({ line, st: s }) => ul.append(lineRow(line, s)));
      const h = el("h2", { class: "quest-group" }, heading, el("span", { class: "count", textContent: String(rows.length) }));
      h.dataset.group = key;
      lists.append(h, ul);
    }
    const hiddenLines = all.length - all.filter(({ line, st: s }) => listed(line, s)).length;
    const note = $("quests-note");
    note.hidden = !(hiddenLines || (!shown.length && q));
    note.textContent = hiddenLines
      ? `${hiddenLines} questline${hiddenLines === 1 ? "" : "s"} of NPCs you have not met ${hiddenLines === 1 ? "is" : "are"} hidden: spoiler-free mode.`
      : "No questline with that name.";
  }

  // Opens a questline in the tab.
  function openLine(id) {
    quests.open = id;
    showTab("quests");
    renderPanel();
    const row = document.querySelector(`.quest-line[data-quest="${id}"]`);
    if (row) row.scrollIntoView({ block: "nearest" });
  }

  $("quests-show").addEventListener("change", (e) => { quests.settings.show = e.target.checked; save(); redraw(); });
  $("quests-spoiler").addEventListener("change", (e) => { quests.settings.spoiler = e.target.checked; save(); redraw(); });
  $("quests-search").addEventListener("input", (e) => { quests.query = e.target.value.trim().toLowerCase(); renderPanel(); });
  // The other tabs' spoiler switches count here too.
  for (const id of ["items-spoiler", "places-spoiler"]) if ($(id)) $(id).addEventListener("change", redraw);

  hooks.shown.push(redraw);
  hooks.items.push(fetchQuests);
  hooks.picked.push(onPicked);
  hooks.open.push(() => { fetchQuests(); fetchFound(); });
  if (options.get("tab") === "quests") showTab("quests");
  if (options.get("quest")) quests.open = options.get("quest");
  renderPanel();
  fetchQuests();
  fetchFound();

  // A waypoint on an NPC (its Go here or Add to route) opens the NPC;
  // before the places, items and dungeons.
  waypointFinders.unshift((w) => {
    if (!quests.settings.show) return null;
    const m = markers().find((x) => mapOf(w) === x.place.map && Math.abs(x.place.x - w.x) <= 0.5 && Math.abs(x.place.y - w.y) <= 0.5);
    return m ? () => openNpc(m) : null;
  });

  // For the page test.
  window.codexQuests = { quests, layer, stateOf, standing, markers, openLine, spoilerFree, openReward, rewardShown, stopNeeds, stepsAhead };
})();
