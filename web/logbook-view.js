// Wayfarer’s Codex page: the logbook's view (stage 33b), built from the
// approved design (a full view over the map, the
// summary first, the longer history further down one page). Only the
// drawing: what to show, in which words and order, comes from `lbModel`
// in logbook.js, every action from its functions (showOnMap, setFilter,
// toggleFilter, setSetting, forget, setJourneyKinds, toggleJourneyKind,
// showMore, loadOverview). The look is logbook.css.
//
// Beyond the design: the deaths as a heat map over the map's own picture
// (a fourth chart), the journey markers' kinds in the settings, the
// equipment as item chips whose details open in a dialog (openItem, by
// lot type and id) and as the character card's picture (stage 52). Sections and single figures can be hidden (kept in
// this browser, `wayfarers-codex.logbook-hidden`).
//
// Registers its drawing in `logbookView` (logbook.js). Uses `el` from
// plan.js, `MAP_TITLE`, `mapsInfo`, `MAPS` from app.js, `items`, `iconEl`,
// `itemDetail`, `popupHead`, `CAT_TITLE` from items.js, `factsOf` from
// details.js.
"use strict";

(() => {
  const body = $("logbook-body");
  const view = $("logbook");
  // The view's nodes keep their handlers as properties, so that a patch
  // (below) can hand them to the node that stays.
  const el = (tag, props = {}, ...children) => {
    const on = {}, rest = {};
    for (const [k, v] of Object.entries(props)) (k.startsWith("on") ? on : rest)[k] = v;
    return Object.assign(window.el(tag, rest, ...children), on);
  };

  // --- patched, not built again (stage 59) ---------------------------------------------------

  // A live update comes up to once a second. The page is drawn anew off
  // screen and only what differs is taken over: the nodes stay, and with
  // them the pointer's hover, its tooltip, the focus and the open folds.
  // What tells one row of a list from another:
  const keyOf = (n) => (n.nodeType === 1
    ? n.id || n.getAttribute("data-key") || n.getAttribute("data-row") || n.getAttribute("data-kill") || n.getAttribute("src") || n.getAttribute("href")
    : null);
  // Set by the reader or the page itself, not by the drawing: left alone.
  const LEFT = new Set(["open", "style", "tabindex", "data-col", "data-tip-title", "aria-describedby"]);
  function patch(old, now) {
    if (old.nodeType !== 1) { if (old.data !== now.data) old.data = now.data; return; }
    if (now.hasAttribute("data-own")) return; // drawn by itself (the charts)
    const flowing = old.classList.contains("lb-flowing");
    for (const { name } of [...old.attributes]) if (!now.hasAttribute(name) && !LEFT.has(name)) old.removeAttribute(name);
    for (const { name, value } of now.attributes) {
      if (name === "open") continue;
      // tips.js holds a hovered control's title aside.
      const to = name === "title" && old.hasAttribute("data-tip-title") ? "data-tip-title" : name;
      if (old.getAttribute(to) !== value) old.setAttribute(to, value);
    }
    if (flowing) old.classList.add("lb-flowing");
    for (const h of ["onclick", "onchange", "ontoggle"]) old[h] = now[h];
    put(old, ...now.childNodes);
    if (old.nodeName === "INPUT") old.checked = now.checked;
    if (old.nodeName === "OPTION") old.selected = now.selected;
  }
  // `box`'s children made to be `nodes` (nodes, and strings as their text).
  function put(box, ...nodes) {
    const next = [...nodes].map((n) => (typeof n === "string" ? document.createTextNode(n) : n));
    const wanted = new Set(next.map(keyOf).filter(Boolean));
    const keyed = new Map();
    for (const c of [...box.childNodes]) {
      const k = keyOf(c);
      if (!k) continue;
      if (wanted.has(k) && !keyed.has(k)) keyed.set(k, c); else c.remove();
    }
    let at = box.firstChild;
    for (const n of next) {
      const k = keyOf(n);
      const old = k ? keyed.get(k) : at && !keyOf(at) ? at : null;
      if (old && old.nodeName !== n.nodeName) { // e.g. an empty slot filled
        if (old === at) at = old.nextSibling;
        old.remove();
      }
      if (old && old.nodeName === n.nodeName) {
        keyed.delete(k);
        if (old === at) at = old.nextSibling; else box.insertBefore(old, at);
        patch(old, n);
      } else box.insertBefore(n, at);
    }
    while (at) { const after = at.nextSibling; at.remove(); at = after; }
  }

  // --- what is shown: sections and single figures, kept in this browser ----------------------

  const SECTIONS = { character: "Character", totals: "At a glance", regions: "Regions", bosses: "Boss attempts", kills: "Kills", charts: "In numbers", timeline: "The journey", settings: "Settings" };
  const DETAILS = {
    figure: "Gear picture", attributes: "Eight attributes", equipment: "Equipment list", play_seconds: "Play time", deaths: "Deaths", bosses_defeated: "Bosses defeated",
    graces_lit: "Graces lit", items_picked: "Items picked up", quests_done: "Quests completed", walked_m: "On foot", ridden_m: "On Torrent",
    exploration: "Exploration", level_chart: "Level chart", deaths_chart: "Deaths over time", region_chart: "Deaths by region", heat_chart: "Death heat map",
  };
  // Each way of reading it (stage 52) has its own choice: the full view,
  // the panel beside the map (narrow, it starts with fewer) and the
  // logbook's own window.
  const HIDDEN = {
    full: { key: "wayfarers-codex.logbook-hidden", first: [], title: "Make this page yours",
      text: "Hide what you do not use. These choices only change this view, in this browser." },
    side: { key: "wayfarers-codex.logbook-hidden-side", first: ["regions", "kills", "charts", "settings"], title: "What the side panel shows",
      text: "Choose what is beside the map. The full view keeps its own choice." },
    window: { key: "wayfarers-codex.logbook-hidden-window", first: [], title: "Make this window yours",
      text: "Choose what this window shows. The page with the map keeps its own choice." },
  };
  const hiddenSets = {};
  const hiddenFor = (mode) => hiddenSets[mode] || (hiddenSets[mode] = new Set(lbStore.get(HIDDEN[mode].key, HIDDEN[mode].first)));
  let shownAs = "full";
  let hidden = hiddenFor(shownAs);
  const keepHidden = () => lbStore.set(HIDDEN[shownAs].key, [...hidden]);
  let regionMetric = "play_seconds";
  let regionsAll = false, bossesAll = false, killsAll = false;
  let killSort = "count";

  const markHidden = (root) => {
    for (const n of [root, ...root.querySelectorAll("[data-section], [data-detail]")]) {
      const id = n.dataset.section || n.dataset.detail;
      if (id) n.hidden = hidden.has(id);
    }
  };
  function applyHidden() {
    markHidden(view);
    const nav = $("lb-section-nav");
    put(nav, ...Object.entries(SECTIONS).filter(([id]) => !hidden.has(id)).map(([id, label]) =>
      el("a", { href: `#lb-${id}`, textContent: label, onclick: (e) => {
        e.preventDefault(); // the address keeps #logbook
        const t = $(`lb-${id}`);
        if (t) t.scrollIntoView({ block: "start" });
      } })));
    nav.hidden = !lbModel.ready();
    const allOff = Object.keys(SECTIONS).every((id) => hidden.has(id));
    const quiet = $("lb-all-hidden");
    if (quiet) quiet.hidden = !allOff;
    flow(false);
  }

  // --- the blocks flow into the gaps (stage 59) ----------------------------------------------

  // The half-width blocks (#lb-flow) are one sequence: on a wide logbook
  // each goes into the column that ends highest so far. They are only
  // placed, never moved in the page, so Tab and the reading order stay.
  // Whether there is room for two columns is the stylesheet's to say
  // (--lb-columns); in one column the page's own layout does it all.
  const FLOW_GAP = 18; // as .lb-card's margin
  const twoColumns = (box) => Number(getComputedStyle(box).getPropertyValue("--lb-columns")) > 1
    && [...box.children].filter((c) => !c.hidden).length > 1;
  // `choose`: each block's column anew; else they stay in theirs and only
  // close up.
  function flow(choose) {
    const box = $("lb-flow");
    if (!box || !box.offsetParent) return;
    const two = twoColumns(box);
    box.classList.toggle("lb-flowing", two);
    const ends = [0, 0];
    for (const c of box.children) {
      flowWatch.observe(c);
      if (!two || c.hidden) { c.style.top = ""; delete c.dataset.col; continue; }
      if (choose || !c.dataset.col) c.dataset.col = ends[1] < ends[0] ? "1" : "0";
      const i = Number(c.dataset.col);
      c.style.top = `${ends[i]}px`;
      ends[i] += c.offsetHeight + FLOW_GAP;
    }
    box.style.height = two ? `${Math.max(...ends) - FLOW_GAP}px` : "";
  }
  // The reader's place: what is pointed at, in use or first in sight stays
  // where it is on the screen through a change above it. (Here, not by the
  // browser's scroll anchoring, which the placed blocks would mislead.)
  function keepPlace(change) {
    const v = view.getBoundingClientRect();
    const inView = (n) => { if (!n || !body.contains(n)) return false; const r = n.getBoundingClientRect(); return r.height > 0 && r.top >= v.top && r.top < v.bottom; };
    const rows = view.scrollTop ? [...body.querySelectorAll(".lb-card, .lb-event-row, .lb-kill-list li, tbody tr")].filter(inView)
      .sort((p, q) => p.getBoundingClientRect().top - q.getBoundingClientRect().top) : [];
    const marks = (view.scrollTop ? [[...body.querySelectorAll(":hover")].pop(), document.activeElement, ...rows] : [])
      .filter(inView).map((n) => [n, n.getBoundingClientRect().top]);
    change();
    const mark = marks.find(([n]) => n.isConnected && n.getBoundingClientRect().height > 0);
    const by = mark ? mark[0].getBoundingClientRect().top - mark[1] : 0;
    if (Math.abs(by) >= 1) view.scrollTop += by;
  }
  // A block that grows (live data, a fold, a picture loaded) or a logbook
  // of another width: the blocks close up before the next frame, so none
  // lies over another; once the heights have settled, the columns are
  // chosen again.
  let settleTimer = 0;
  const flowWatch = new ResizeObserver(() => {
    const box = $("lb-flow");
    if (!box) return;
    // From one column to two or back changes the blocks' widths: not
    // within the observer's own turn.
    if (box.classList.contains("lb-flowing") === twoColumns(box)) keepPlace(() => flow(false));
    else requestAnimationFrame(() => keepPlace(() => flow(true)));
    clearTimeout(settleTimer);
    settleTimer = setTimeout(() => keepPlace(() => flow(true)), 250);
  });
  flowWatch.observe(view);

  function customizer() {
    const box = $("lb-customizer");
    const opt = (id, label) => el("label", {}, el("input", { type: "checkbox", "data-visible": id, checked: !hidden.has(id), onchange: (e) => {
      if (e.target.checked) hidden.delete(id); else hidden.add(id);
      keepHidden();
      applyHidden();
      charts();
    } }), ` ${label}`);
    box.textContent = "";
    box.append(
      el("div", { class: "lb-section-heading" }, el("h3", { textContent: HIDDEN[shownAs].title }),
        el("button", { class: "small", id: "lb-reset-layout", textContent: "Show everything", onclick: () => { hidden.clear(); keepHidden(); customizer(); applyHidden(); charts(); } })),
      el("p", { class: "muted", textContent: HIDDEN[shownAs].text }),
      el("div", { class: "lb-option-grid", id: "lb-section-options" }, ...Object.entries(SECTIONS).map(([id, l]) => opt(id, l))),
      el("details", {}, el("summary", { textContent: "Individual stats & character details" }),
        el("div", { class: "lb-option-grid", id: "lb-detail-options" }, ...Object.entries(DETAILS).map(([id, l]) => opt(id, l)))),
      el("button", { id: "lb-done-layout", textContent: "Done", onclick: closeCustomizer }));
  }
  function openCustomizer() {
    customizer();
    $("lb-customizer").hidden = false;
    $("lb-customize").setAttribute("aria-expanded", "true");
    $("lb-customizer").scrollIntoView({ block: "start" });
    $("lb-customizer").querySelector("input").focus({ preventScroll: true });
  }
  function closeCustomizer() {
    $("lb-customizer").hidden = true;
    $("lb-customize").setAttribute("aria-expanded", "false");
    $("lb-customize").focus({ preventScroll: true });
  }
  $("lb-customize").addEventListener("click", () => ($("lb-customizer").hidden ? openCustomizer() : closeCustomizer()));
  $("lb-settings-jump").addEventListener("click", () => {
    hidden.delete("settings");
    keepHidden();
    applyHidden();
    const s = $("lb-settings");
    if (s) { s.scrollIntoView({ block: "start" }); $("lb-record").focus({ preventScroll: true }); }
  });

  // --- the frame -----------------------------------------------------------------------------

  function card(id, eyebrow, title, extra, ...children) {
    return el("section", { class: `lb-card lb-${id}`, id: `lb-${id}`, "data-section": id, "aria-labelledby": `lb-${id}-title` },
      heading(eyebrow, `lb-${id}-title`, title, extra), ...children);
  }
  function heading(eyebrow, id, title, extra) {
    return el("div", { class: "lb-section-heading" },
      el("div", {}, el("span", { class: "eyebrow", textContent: eyebrow }), el("h3", { id, textContent: title })),
      extra || "");
  }
  const part = (id, ...children) => el("div", { id }, ...children);
  const emptyBox = (title, text) => el("div", { class: "lb-empty-box" }, el("h4", { textContent: title }), text ? el("p", { textContent: text }) : "");

  function note() {
    const n = lbModel.note();
    put($("lb-note"), el("span", { class: `pill ${n.on ? "pill-ok" : "pill-wait"}`, id: "lb-recording", textContent: n.pill }),
      el("span", { textContent: n.since }), el("span", { id: "lb-live", class: logbook.disconnected ? "bad" : "", textContent: n.live }),
      ...(n.problem ? [el("span", { class: "bad", id: "lb-problem", textContent: n.problem })] : []));
  }

  // The charts are drawn whole (SVG and the heat map's canvas): a new
  // drawing waits while the reader points at one or has its mark focused,
  // until the pointer moves off or the focus leaves.
  let chartsWait = false;
  function inUse(box) {
    const hovered = [...box.querySelectorAll(":hover")].pop();
    if (hovered && hovered.closest("[title], svg, canvas")) return true;
    const f = document.activeElement;
    return !!f && box.contains(f) && !!f.closest("svg");
  }
  function resumeCharts() {
    if (chartsWait && logbook.open) charts();
  }
  view.addEventListener("pointerover", resumeCharts);
  view.addEventListener("pointerleave", resumeCharts);
  view.addEventListener("focusout", () => setTimeout(resumeCharts, 0));

  // A fold's place: the card it is in and its summary.
  const foldKey = (d) => `${(d.parentElement && d.parentElement.closest("[id]") || {}).id || ""}|${d.id || (d.querySelector("summary") || {}).textContent || ""}`;

  // `live`: an update from the game, which leaves the blocks in their
  // columns until their heights have settled (above).
  function all(live) {
    if (!logbook.open) return;
    note();
    const empty = lbModel.empty();
    $("lb-customize").disabled = !!empty;
    $("lb-settings-jump").disabled = !!empty;
    if (empty) {
      $("lb-customizer").hidden = true;
      $("lb-customize").setAttribute("aria-expanded", "false");
    }
    const nodes = empty ? [emptyPage(empty)] : page(live);
    for (const n of nodes) markHidden(n);
    keepPlace(() => {
      put(body, ...nodes);
      if (!empty) charts();
      applyHidden();
      flow(!live);
    });
  }
  function emptyPage(empty) {
    const box = el("div", { class: `lb-large-empty lb-empty-${empty.kind}`, id: "lb-empty" });
    if (empty.kind === "nochar") box.append(el("span", { class: "lb-empty-mark", "aria-hidden": "true", textContent: "◇" }), el("span", { class: "eyebrow", textContent: "A STORY WAITING TO BE WRITTEN" }));
    box.append(el("h3", { textContent: empty.title }));
    if (empty.text) box.append(el("p", { textContent: empty.text }));
    if (empty.note) box.append(el("p", { class: "muted", textContent: empty.note }));
    if (empty.kind === "error") box.append(el("button", { id: "lb-retry", textContent: "Retry", onclick: () => loadOverview() }));
    if (empty.kind !== "loading") box.append(el("button", { id: "lb-empty-map", textContent: "Return to the map", onclick: closeLogbook }));
    return box;
  }
  function page(live) {
    return [
      el("div", { class: "lb-flow", id: "lb-flow" }, character(), totals(), regions(), card("bosses", "COMBAT", "Boss attempts", null, part("lb-bosses-body", ...bosses()))),
      kills(),
      card("charts", "ACTIVITY", "Playthrough statistics", null, el("div", { id: "lb-charts-body", "data-own": "" })),
      timelineCard(live),
      card("settings", "PREFERENCES", "Recording settings", null, part("lb-settings-body", ...settingsContent())),
      el("div", { class: "lb-empty-box", id: "lb-all-hidden", hidden: true }, el("h3", { textContent: "A quieter page" }),
        el("p", { textContent: "All logbook sections are hidden." }), el("button", { id: "lb-restore-sections", textContent: "Choose sections", onclick: openCustomizer })),
    ];
  }
  // What the game's events change.
  function events() {
    if (!logbook.open || !lbModel.ready() || !$("lb-bosses-body")) return;
    keepPlace(() => {
      put($("lb-bosses-body"), ...bosses());
      charts();
      timeline();
      applyHidden();
    });
  }

  // --- character -------------------------------------------------------------------------------

  function character() {
    const h = lbModel.hero();
    const attrs = lbModel.attributes();
    const groups = lbModel.equipment();
    const backdrop = document.querySelector(".route-banner .landscape").cloneNode(true);
    return el("section", { class: "lb-card lb-character", id: "lb-character", "data-section": "character", "aria-labelledby": "lb-character-title" },
      el("div", { class: "lb-character-intro" }, backdrop,
        el("span", { class: "eyebrow", textContent: "YOUR CHARACTER" }),
        el("div", { class: "lb-hero" },
          el("div", { class: "lb-hero-text" },
            el("div", { class: "lb-character-name" },
              el("div", {}, el("h3", { id: "lb-character-title", textContent: h.name }), el("p", { id: "lb-journey-line", textContent: h.journey }))),
            el("div", { class: "lb-level-runes" },
              el("div", {}, el("strong", { id: "lb-level", textContent: h.level }), el("span", { textContent: "Level" })),
              el("div", {}, el("strong", { id: "lb-runes", textContent: h.runes }), el("span", { textContent: "Runes held" })))),
          figureCard())),
      el("div", { class: "lb-character-details" },
        el("div", { "data-detail": "attributes" }, el("h4", { class: "lb-small-label", textContent: "ATTRIBUTES" }),
          attrs ? el("div", { class: "lb-attributes", id: "lb-attrs" }, ...attrs.map((a) => el("div", { class: "lb-attribute" },
            el("span", { textContent: a.name }), el("strong", { textContent: a.value }))))
            : el("p", { class: "muted", textContent: "Attributes not read yet." })),
        el("details", { class: "lb-equipment", "data-detail": "equipment", id: "lb-equipment", open: !!logbook.equipmentOpen,
          ontoggle: (e) => { logbook.equipmentOpen = e.target.open; } },
        el("summary", {}, "Equipment ", el("span", { class: "muted", textContent: "· Current loadout" })),
        el("dl", { id: "lb-gear" }, ...groups.flatMap((g) => [el("dt", { textContent: g.label }),
          el("dd", {}, g.items == null ? el("span", { class: "muted", textContent: "Not read yet" })
            : g.items.length ? el("div", { class: "lb-chips-row" }, ...g.items.map(itemChip)) : el("span", { class: "muted", textContent: "Nothing equipped" }))])),
        el("p", { class: "muted", textContent: "Click an item for its details. Empty slots are shown as such." }))));
  }

  // The character card (stage 52): the equipped items' icons where they
  // are worn, a button each; an empty place is an outline with its name.
  // The keys go as it reads: right hand, armour from the head down, left
  // hand, talismans.
  function figureCard() {
    const f = lbModel.figure();
    if (!f) return "";
    const column = (cls, caption, ...tiles) => el("div", { class: `lb-fig-col lb-fig-${cls}` },
      el("span", { class: "lb-fig-caption", "aria-hidden": "true", textContent: caption }), ...tiles);
    const hand = (h) => column(h.slot, h.slot === "right" ? "Right" : "Left",
      ...h.tiles.map((t, i) => slot(`${h.slot}-${i}`, t.item, h.label, "Unarmed", t.held)));
    return el("div", { class: "lb-figure", id: "lb-figure", "data-detail": "figure", role: "group", "aria-label": "Equipped gear" },
      hand(f.right),
      column("armour", "Worn", ...f.armour.map((a) => slot(a.slot, a.item, a.label, a.empty))),
      hand(f.left),
      el("div", { class: "lb-fig-talismans" }, ...f.talismans.map((t, i) => slot(`talisman-${i}`, t, "Talisman", "No talisman"))));
  }
  function slot(place, it, label, empty, held) {
    const id = `lb-fig-${place}`;
    const cls = `lb-slot${held ? " held" : ""}`;
    const where = held ? `${label}, held` : label;
    if (!it) {
      return el("div", { class: `${cls} empty`, id, title: `${where}: ${empty.toLowerCase()}` },
        el("span", { class: "sr-only", textContent: `${where}: ` }), el("span", { class: "lb-slot-name", textContent: empty }));
    }
    return el("button", { class: cls, id, type: "button", "data-item": `${it.t}:${it.id}`, title: `${it.name}${held ? " (held)" : ""}: its details`,
      "aria-label": `${where}: ${it.name}`, onclick: () => openItem(it) }, figureIcon(it, place.startsWith("talisman") ? 36 : 46));
  }
  // The game's icon at its full size (128 px, sharp on dense screens);
  // where the game cannot give it, the icon sheet's (at `px`, which fits
  // the smallest tile of its kind); else a mark. One it could not give is
  // not asked again at every live redraw, only after a while (the game may
  // not have been ready), and then off screen: the tile changes only when
  // the icon has come.
  const noSingle = new Map(); // icon id -> when it failed
  function figureIcon(it, px) {
    const other = () => (iconIndex(it.ic) >= 0 && iconOf(it.ic, px, "lb-sheet-icon"))
      || el("span", { class: "lb-slot-mark", "aria-hidden": "true", textContent: "◇" });
    if (!it.ic) return other();
    const src = `/api/icon?id=${it.ic}`;
    if (noSingle.has(it.ic)) {
      if (Date.now() - noSingle.get(it.ic) >= 30000) {
        noSingle.set(it.ic, Date.now());
        Object.assign(new Image(), { onload: () => noSingle.delete(it.ic), src });
      }
      return other();
    }
    const img = el("img", { class: "lb-slot-icon", alt: "", decoding: "sync", "data-icon": String(it.ic), src });
    img.addEventListener("error", () => { noSingle.set(it.ic, Date.now()); img.replaceWith(other()); });
    return img;
  }

  const iconOf = (ic, px, cls) => (ic && items.icons && items.icons.index ? iconEl(ic, px, cls) : null);

  // An equipped item as a chip: its icon (when known), its name; a click
  // opens its details.
  function itemChip(it) {
    return el("button", { class: `lb-item-chip${it.known ? "" : " unknown"}`, type: "button", "data-item": `${it.t}:${it.id}`,
      title: `${it.name}: its details`, onclick: () => openItem(it) },
    iconOf(it.ic, 20, "list-icon") || el("span", { class: "swatch", "aria-hidden": "true" }), el("span", { class: "lb-item-name", textContent: it.name }));
  }

  // The item's details in a dialog over the logbook: the page's own
  // item details (items.js itemBody, details.js facts; stage 36 asks the
  // game for any item by lot type and id, with the real numbers of an
  // upgraded or infused weapon); "‹ Back to the logbook", Escape and a
  // click beside it close it, focus goes back to the chip. When the game
  // cannot say (an older mod), a weapon the list knows at +0 shows those
  // numbers, with a note.
  const CAT_OF_LOT = { 2: "weapons", 3: "armour", 4: "talismans" };
  async function openItem(it) {
    const D = window.codexDetails;
    const box = $("lb-item-body");
    const dlg = $("lb-item-dialog");
    dlg.opener = document.activeElement;
    box.replaceChildren(el("p", { class: "muted small", textContent: "Asking the game about this item…" }));
    if (!dlg.open) dlg.showModal();
    $("lb-item-back").focus();
    const exact = { t: it.t, id: it.id, name: it.name, ic: it.ic, cat: it.cat || (it.known && it.known.cat) || CAT_OF_LOT[it.t] };
    const answer = D && D.asksGame(exact) ? await D.fetchOne(exact) : null;
    let use = exact, note = "";
    if (!answer && !D.factsOf(exact) && it.known) {
      use = { ...it.known, t: it.t, name: it.name, ic: it.ic || it.known.ic };
      if (it.known.id !== it.id) note = "The numbers are the item's own, without its upgrade or affinity.";
    }
    if (!dlg.open) return;
    const body = itemBody(use);
    body.querySelector(".item-name")?.setAttribute("id", "lb-item-title");
    box.replaceChildren(body);
    if (note) box.append(el("p", { class: "muted small", textContent: note }));
    if (!answer && !D.factsOf(use) && !textOf(use)) {
      box.append(el("p", { class: "muted", id: "lb-item-none", textContent: "The game has told nothing more about this item." }));
    }
  }
  $("lb-item-dialog").addEventListener("close", (e) => {
    const o = e.target.opener;
    const back = o && (o.isConnected ? o : o.id && $(o.id));
    if (back) back.focus({ preventScroll: true });
  });
  $("lb-item-dialog").addEventListener("click", (e) => { if (e.target === e.currentTarget) e.currentTarget.close(); });

  // --- totals, regions, bosses -------------------------------------------------------------------

  function totals() {
    const t = lbModel.totals();
    return card("totals", "TOTALS", "At a glance", null,
      el("div", { class: "lb-stats" }, ...t.stats.map((s) => el("div", { class: "lb-stat", id: `lb-stat-${s.id}`, "data-detail": s.id },
        el("strong", { class: s.id === "deaths" ? "deaths" : "", textContent: s.value }), el("span", { textContent: s.label })))),
      el("div", { class: "lb-distance-row" },
        el("span", { "data-detail": "walked_m", id: "lb-walked" }, el("strong", { textContent: t.walked }), " on foot"),
        el("span", { "data-detail": "ridden_m", id: "lb-ridden" }, el("strong", { textContent: t.ridden }), " on Torrent")),
      el("div", { class: "lb-exploration", "data-detail": "exploration" }, el("h4", { class: "lb-small-label", textContent: "EXPLORED" }),
        el("div", { class: "lb-explored-grid", id: "lb-explored" }, ...t.explored.map((m) => el("div", {},
          el("div", { class: "lb-progress-label" }, el("span", { textContent: m.title }), el("strong", { textContent: m.text })),
          m.pct == null ? el("span", { class: "muted", textContent: "Not read yet" })
            : el("span", { class: "lb-progress", role: "img", "aria-label": `${m.title} explored: ${m.text}` }, el("span", { style: `width:${m.pct}%` })))))),
      el("p", { class: "lb-table-note", textContent: "Save: bosses, graces, items & quests. Recorded: deaths & distance. Play time: the game clock when available." }));
  }

  function regions() {
    const rows = lbModel.regions(regionMetric);
    const head = card("regions", "EXPLORATION", "Regions", el("span", { class: "muted", textContent: `${rows.length} ${rows.length === 1 ? "region" : "regions"}` }));
    if (!rows.length) { head.append(emptyBox("No regions recorded yet", "Your first steps will begin this list.")); return head; }
    const sort = el("select", { id: "lb-region-sort", onchange: (e) => { regionMetric = e.target.value; replace("lb-regions", regions()); $("lb-region-sort").focus(); } },
      ...[["play_seconds", "Time spent"], ["deaths", "Deaths"], ["kills", "Kills"], ["items_picked", "Items picked"]].map(([v, l]) => el("option", { value: v, textContent: l, selected: v === regionMetric })));
    const shown = regionsAll ? rows : rows.slice(0, 8);
    head.append(el("div", { class: "lb-region-heading" }, el("span", { class: "muted", textContent: "Time, deaths & kills since recording" }), el("label", {}, "Sort by ", sort)),
      el("div", { class: "lb-table-wrap" }, el("table", { id: "lb-regions-table" }, el("caption", { class: "sr-only", textContent: "Recorded totals by visited region" }),
        el("thead", {}, el("tr", {}, ...["Region / time", "Deaths", "Kills", "Bosses", "Graces", "Items"].map((h) => el("th", { scope: "col", textContent: h })))),
        el("tbody", {}, ...shown.map((r) => el("tr", { "data-row": r.name },
          el("th", { scope: "row", class: "lb-region-name" }, r.name, el("small", { textContent: r.time })),
          el("td", { textContent: r.deaths }), el("td", { class: "lb-kills-cell", textContent: r.kills }), el("td", { textContent: r.bosses }), el("td", { textContent: r.graces }), el("td", { textContent: r.items })))))));
    if (rows.length > 8) {
      head.append(el("button", { class: "small lb-show-more", id: "lb-regions-more", textContent: regionsAll ? "Show fewer regions" : `Show more regions (${rows.length - 8})`,
        onclick: () => { regionsAll = !regionsAll; replace("lb-regions", regions()); } }));
    }
    head.append(el("p", { class: "lb-table-note", textContent: "Only visited regions appear. Discovery counts come from the save." }));
    return head;
  }
  function replace(id, node) {
    const old = $(id);
    if (old) { markHidden(node); patch(old, node); }
    applyHidden();
  }

  function bosses() {
    const list = lbModel.bosses();
    if (!list.length) return [emptyBox("The first challenge awaits", "Encountered bosses will appear here with their recorded attempts.")];
    const shown = bossesAll ? list : list.slice(0, 8);
    return [el("ul", { class: "lb-boss-list", id: "lb-boss-list" }, ...shown.map((b) => el("li", { class: `lb-boss-${b.state}`, "data-row": b.id },
      el("div", { class: "lb-boss-row" },
        b.event && !LOGBOOK_WINDOW ? el("button", { class: "link lb-boss-name", textContent: b.name, onclick: () => showOnMap(b.event) })
          : el("span", { class: "lb-boss-name", textContent: b.name }),
        el("span", { class: "lb-boss-tries" }, el("strong", { textContent: b.tries }), ` ${b.triesWord}`)),
      el("p", { class: "lb-boss-meta" }, el("span", { class: b.state === "open" ? "pending" : "success", textContent: b.status }), ` · ${b.deaths}`)))),
    ...(list.length > 8 ? [el("button", { class: "small lb-show-more", id: "lb-bosses-more", textContent: bossesAll ? "Show fewer" : `Show more (${list.length - 8})`,
      onclick: () => { bossesAll = !bossesAll; put($("lb-bosses-body"), ...bosses()); } })] : []),
    el("p", { class: "lb-table-note", textContent: "Tries = recorded deaths in the encounter + the win. Only encountered bosses." })];
  }

  // --- kills: the normal enemies defeated (stage 35) -----------------------------------------------

  function kills() {
    const k = lbModel.kills(killSort);
    const head = card("kills", "COMBAT", "Enemies defeated",
      el("span", { class: "muted", id: "lb-kills-kinds", textContent: `${k.kinds} ${k.kinds === 1 ? "kind" : "kinds"}` }));
    const sort = el("select", { id: "lb-kill-sort", onchange: (e) => { killSort = e.target.value; replace("lb-kills", kills()); $("lb-kill-sort").focus(); } },
      ...[["count", "Most defeated"], ["name", "Name"]].map(([v, l]) => el("option", { value: v, textContent: l, selected: v === killSort })));
    const shown = killsAll ? k.rows : k.rows.slice(0, 10);
    head.append(el("div", { class: "lb-kills-grid" },
      el("div", { class: "lb-kills-total" },
        el("strong", { id: "lb-kills-total", textContent: k.total }), el("span", { textContent: "Enemies defeated" }),
        el("span", { class: `pill ${k.on ? "pill-ok" : "pill-wait"}`, id: "lb-kills-state", textContent: k.on ? "Counting" : "Counting paused" })),
      el("div", { class: "lb-kills-list-box" },
        ...(k.rows.length ? [
          el("div", { class: "lb-region-heading" }, el("span", { class: "muted", textContent: "By kind · since recording" }), el("label", {}, "Sort by ", sort)),
          el("ul", { class: "lb-kill-list", id: "lb-kill-list" }, ...shown.map((r) => el("li", { "data-kill": r.key },
            el("div", { class: "lb-kill-row" },
              el("span", { class: "lb-kill-name" }, r.name, r.model ? el("small", { textContent: r.model }) : ""),
              el("span", { class: "lb-kill-count" }, el("strong", { textContent: r.count }))),
            el("div", { class: "lb-kill-bar", "aria-hidden": "true" }, el("span", { style: `width:${r.share * 100}%` })),
            r.regions ? el("p", { class: "lb-kill-regions", textContent: r.regions }) : ""))),
          k.rows.length > 10 ? el("button", { class: "small lb-show-more", id: "lb-kills-more", textContent: killsAll ? "Show fewer" : `Show more (${k.rows.length - 10})`,
            onclick: () => { killsAll = !killsAll; replace("lb-kills", kills()); } }) : "",
        ] : [emptyBox(k.on ? "No enemy defeated yet" : "Counting is paused", k.on ? "Enemies you defeat appear here by kind and region." : "Switch it on in Settings to count the enemies you defeat.")]))),
    critterBox(k.critters),
    el("p", { class: "lb-table-note", textContent: "Normal enemies you defeat near you, counted once each time they fall. Bosses are under Boss attempts. Harmless animals are counted apart. An enemy the mod cannot name is listed by its model." }));
    return head;
  }

  // Critters (stage 37): harmless animals, apart from the enemies; one
  // line each, the most first (or by name, with the enemies' sort).
  function critterBox(c) {
    if (!c.rows.length && c.on) return "";
    return el("div", { class: "lb-critters", id: "lb-critters" },
      el("div", { class: "lb-critters-head" },
        el("span", { class: "lb-critters-title", textContent: "Harmless animals" }),
        el("strong", { id: "lb-critters-total", textContent: c.total }),
        el("span", { class: `pill ${c.on ? "pill-ok" : "pill-wait"}`, id: "lb-critters-state", textContent: c.on ? "Counted apart" : "Not counted" })),
      c.rows.length
        ? el("ul", { class: "lb-critter-list", id: "lb-critter-list" }, ...c.rows.map((r) => el("li", { "data-kill": r.key, title: r.regions },
          el("span", { textContent: r.name }), el("strong", { textContent: r.count }))))
        : el("p", { class: "muted", textContent: "Birds, sheep, springhares and other animals that flee are left out. Switch them on in Settings." }));
  }

  // --- charts: plain SVG at each figure's own width, true calendar time --------------------------

  const SVGNS = "http://www.w3.org/2000/svg";
  function svg(tag, attrs = {}, text) {
    const e = document.createElementNS(SVGNS, tag);
    for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
    if (text != null) e.textContent = text;
    return e;
  }
  const CH = 160, PAD = { l: 28, r: 10, t: 14, b: 30 };

  // What the drawing is made of: the figures, what is shown and how wide.
  const chartsData = (box) => JSON.stringify([lbModel.series(), lbModel.deathsByRegion(), lbModel.deaths().list.map((d) => [d.t, d.map, d.x, d.y, d.region, d.by]),
    logbook.heatMap, logbook.complete, logbook.more, box.clientWidth, [...hidden], MAPS.map((m) => mapsInfo[m] && [mapsInfo[m].state, mapsInfo[m].build])]);
  const drawn = new WeakMap(); // the charts' box -> what its drawing was made of
  function charts() {
    const box = $("lb-charts-body");
    if (!box || !lbModel.ready()) return;
    chartsWait = false;
    if (drawn.get(box) === chartsData(box)) return;
    if (inUse(box)) { chartsWait = true; return; }
    const open = new Set([...box.querySelectorAll("details[open]")].map(foldKey));
    const focused = box.contains(document.activeElement) ? document.activeElement.id : "";
    box.style.minHeight = `${box.offsetHeight}px`; // the page keeps its height meanwhile
    box.textContent = "";
    const { level, deaths, since } = lbModel.series();
    const figs = [
      figure("level", "level_chart", "Level over time", "Recorded level · calendar time (local)"),
      figure("deaths", "deaths_chart", "Deaths over time", "Deaths per hour · calendar time (local)"),
      figure("regions", "region_chart", "Where you fell", "Recorded deaths by region"),
    ];
    const heatFig = figure("heat", "heat_chart", "Where you died on the map", "Every death with a place, over the map's own picture");
    heatFig.classList.add("lb-heat");
    box.append(el("div", { class: "lb-chart-grid" }, ...figs, heatFig),
      el("p", { class: "lb-table-note", textContent: `Recording began ${since}. Gaps are not estimated.` }));
    lineChart(figs[0], level);
    barChart(figs[1], deaths);
    regionBars(figs[2]);
    heat(heatFig);
    box.style.minHeight = "";
    for (const d of box.querySelectorAll("details")) if (open.has(foldKey(d))) d.open = true;
    if (focused && $(focused)) $(focused).focus({ preventScroll: true });
    drawn.set(box, chartsData(box));
  }
  function figure(id, detail, title, sub) {
    return el("figure", { class: "lb-chart", id: `lb-chart-${id}`, "data-detail": detail },
      el("figcaption", {}, el("strong", { textContent: title }), el("span", { textContent: sub })));
  }
  const chartEmpty = (text) => el("div", { class: "lb-empty-box lb-chart-empty", textContent: text });

  function frame(fig, pts, yMax, label) {
    const W = Math.max(220, Math.round(fig.clientWidth || 300));
    const s = svg("svg", { viewBox: `0 0 ${W} ${CH}`, width: W, height: CH, role: "img", "aria-label": label });
    s.append(svg("title", {}, label), svg("desc", {}, "Calendar time in this device's time zone. Read every value in the table below."));
    const t0 = Math.min(...pts.map((p) => p[0])), t1 = Math.max(...pts.map((p) => p[0]));
    const x = (t) => PAD.l + ((t - t0) / (t1 - t0 || 1)) * (W - PAD.l - PAD.r);
    const y = (v) => CH - PAD.b - (v / yMax) * (CH - PAD.t - PAD.b);
    for (const f of [0, 0.5, 1]) {
      s.append(svg("line", { class: f ? "lb-grid" : "lb-axis", x1: PAD.l, x2: W - PAD.r, y1: y(yMax * f), y2: y(yMax * f) }));
      s.append(svg("text", { x: PAD.l - 6, y: y(yMax * f) + 3, "text-anchor": "end", class: "lb-tick" }, String(Math.round(yMax * f))));
    }
    s.append(svg("text", { x: PAD.l, y: CH - 8, class: "lb-tick" }, lbDate(t0)));
    if (t1 !== t0) s.append(svg("text", { x: W - PAD.r, y: CH - 8, "text-anchor": "end", class: "lb-tick" }, lbDate(t1)));
    fig.append(s);
    return { s, x, y, W };
  }
  // One readout box per chart (pointer and keyboard focus).
  function readout(wrap) {
    const tip = el("div", { class: "lb-chart-tip", hidden: true });
    wrap.append(tip);
    return {
      show(text, px, py) {
        tip.textContent = text;
        tip.hidden = false;
        const r = wrap.getBoundingClientRect();
        tip.style.left = `${Math.min(Math.max(px - r.left + 10, 0), Math.max(0, r.width - tip.offsetWidth))}px`;
        tip.style.top = `${Math.max(py - r.top - tip.offsetHeight - 8, 0)}px`;
      },
      hide() { tip.hidden = true; },
    };
  }
  const valuesTable = (head, rows) => el("details", { class: "lb-values" }, el("summary", { textContent: "Read values" }),
    el("table", {}, el("thead", {}, el("tr", {}, ...head.map((h) => el("th", { scope: "col", textContent: h })))),
      el("tbody", {}, ...rows.map(([a, b]) => el("tr", {}, el("th", { scope: "row", textContent: a }), el("td", { textContent: b }))))));

  function lineChart(fig, pts) {
    if (!pts.length) { fig.append(chartEmpty("No readings recorded yet.")); return; }
    const yMax = Math.ceil(Math.max(10, ...pts.map((p) => p[1])) / 10) * 10;
    const f = frame(fig, pts, yMax, "Character level over time");
    // Steps: the level holds until the next level up. One point: a mark.
    let d = "";
    pts.forEach(([t, v], i) => { d += i ? `H${f.x(t).toFixed(1)}V${f.y(v).toFixed(1)}` : `M${f.x(t).toFixed(1)},${f.y(v).toFixed(1)}`; });
    if (pts.length > 1) f.s.append(svg("path", { d, class: "lb-line" }));
    for (const [t, v] of pts) {
      const c = svg("circle", { cx: f.x(t), cy: f.y(v), r: 3, class: "lb-mark", tabindex: "0" });
      c.append(svg("title", {}, `${lbWhen(t)}: level ${v}`));
      f.s.append(c);
    }
    const last = pts[pts.length - 1];
    f.s.append(svg("text", { x: Math.min(f.x(last[0]) + 5, f.W - PAD.r - 14), y: f.y(last[1]) - 7, class: "lb-end-label" }, String(last[1])));
    // Crosshair: snaps to the level at the pointer's time.
    const hair = svg("line", { y1: PAD.t, y2: CH - PAD.b, class: "lb-hair", visibility: "hidden" });
    f.s.append(hair);
    const tip = readout(fig);
    f.s.addEventListener("pointermove", (ev) => {
      const r = f.s.getBoundingClientRect();
      const px = ((ev.clientX - r.left) / r.width) * f.W;
      let best = pts[0];
      for (const p of pts) if (f.x(p[0]) <= px) best = p;
      hair.setAttribute("x1", f.x(best[0])); hair.setAttribute("x2", f.x(best[0])); hair.setAttribute("visibility", "visible");
      tip.show(`Level ${best[1]} · ${lbWhen(best[0])}`, ev.clientX, ev.clientY);
    });
    f.s.addEventListener("pointerleave", () => { hair.setAttribute("visibility", "hidden"); tip.hide(); });
    fig.append(valuesTable(["Time (local)", "Level"], pts.map(([t, v]) => [lbWhen(t), String(v)])));
  }

  function barChart(fig, pts) {
    if (!pts.length) { fig.append(chartEmpty("No readings recorded yet.")); return; }
    const max = Math.max(1, ...pts.map((p) => p[1]));
    const yMax = Math.max(2, Math.ceil(max / 2) * 2);
    const f = frame(fig, pts, yMax, "Deaths per hour over time");
    const span = Math.max(...pts.map((p) => p[0])) - Math.min(...pts.map((p) => p[0]));
    // An hour wide on the time axis, between 3 and 12 px, a 2 px gap.
    const w = Math.max(3, Math.min(12, span ? (3600000 / span) * (f.W - PAD.l - PAD.r) - 2 : 12));
    const tip = readout(fig);
    const base = f.y(0);
    for (const [t, v] of pts) {
      const x0 = Math.min(f.x(t), f.W - PAD.r - w), y = v ? f.y(v) : base - 1, r = v ? Math.min(2, w / 2) : 0;
      const text = `${v} ${v === 1 ? "death" : "deaths"} · hour from ${lbWhen(t)}`;
      const bar = svg("path", { class: v ? "lb-bar" : "lb-bar zero", tabindex: "0", "aria-label": text,
        d: `M${x0},${base}V${y + r}Q${x0},${y} ${x0 + r},${y}H${x0 + w - r}Q${x0 + w},${y} ${x0 + w},${y + r}V${base}Z` });
      bar.append(svg("title", {}, text));
      const hit = svg("rect", { x: x0 - 3, y: PAD.t, width: w + 6, height: base - PAD.t, class: "lb-hit" });
      for (const e of [bar, hit]) {
        e.addEventListener("pointermove", (ev) => tip.show(text, ev.clientX, ev.clientY));
        e.addEventListener("pointerleave", () => tip.hide());
      }
      bar.addEventListener("focus", () => { const b = bar.getBoundingClientRect(); tip.show(text, b.left + b.width / 2, b.top); });
      bar.addEventListener("blur", () => tip.hide());
      f.s.append(hit, bar);
    }
    fig.append(valuesTable(["Hour from (local)", "Deaths / hour"], pts.map(([t, v]) => [lbWhen(t), String(v)])));
  }

  function regionBars(fig) {
    const rows = lbModel.deathsByRegion();
    if (!rows.length) { fig.append(chartEmpty("No deaths recorded in a region yet.")); return; }
    fig.append(el("div", { class: "lb-death-bars", id: "lb-death-bars" }, ...rows.map((r) => el("div", {},
      el("div", { class: "lb-death-bar-label" }, el("span", { textContent: r.name }), el("b", { textContent: r.value })),
      el("div", { class: "lb-death-bar" }, el("span", { style: `width:${r.share * 100}%` }))))));
  }

  // --- the deaths on the map: a heat map over the map's own picture ----------------------------

  function heat(fig) {
    const { list, per } = lbModel.deaths();
    const maps = MAPS.filter((m) => !(mapsInfo[m] && mapsInfo[m].state === "absent"));
    if (!per[logbook.heatMap] && list.length) logbook.heatMap = maps.find((m) => per[m]) || logbook.heatMap;
    const redraw = () => { fig.replaceChildren(fig.firstChild); heat(fig); drawn.set($("lb-charts-body"), chartsData($("lb-charts-body"))); };
    const tabs = el("div", { class: "lb-heat-tabs", role: "group", "aria-label": "Which map" }, ...maps.map((m) =>
      el("button", { class: "small", id: `lb-heat-${m}`, "aria-pressed": String(m === logbook.heatMap), textContent: `${MAP_TITLE[m]} ${per[m] || 0}`,
        onclick: () => { logbook.heatMap = m; redraw(); } })));
    const canvas = el("canvas", { id: "lb-heat-canvas", class: "lb-heat-canvas", role: "img",
      "aria-label": `Where you died on the ${MAP_TITLE[logbook.heatMap]} map: ${per[logbook.heatMap] || 0} deaths.${LOGBOOK_WINDOW ? "" : " Click to show the place on the map."}` });
    const noteP = el("p", { class: "muted", id: "lb-heat-note" });
    fig.append(tabs, el("div", { class: "lb-heat-wrap" }, canvas), noteP);
    if (!logbook.complete && logbook.more) noteP.textContent = "Reading the journey…";
    drawHeat(canvas, list.filter((d) => d.map === logbook.heatMap), noteP);
  }

  const ramp = (() => {
    // Transparent at nothing, then ember red, orange and pale gold.
    const c = document.createElement("canvas");
    c.width = 256; c.height = 1;
    const g = c.getContext("2d");
    const grad = g.createLinearGradient(0, 0, 256, 0);
    grad.addColorStop(0, "rgba(120,20,20,0)");
    grad.addColorStop(0.25, "rgba(170,40,30,0.55)");
    grad.addColorStop(0.55, "rgba(230,110,50,0.8)");
    grad.addColorStop(0.85, "rgba(250,200,110,0.92)");
    grad.addColorStop(1, "rgba(255,245,220,1)");
    g.fillStyle = grad;
    g.fillRect(0, 0, 256, 1);
    return g.getImageData(0, 0, 256, 1).data;
  })();
  const tiles = new Map(); // url → Promise<Image|null>
  function tile(url) {
    if (!tiles.has(url)) {
      tiles.set(url, new Promise((resolve) => {
        const img = new Image();
        img.onload = () => resolve(img);
        img.onerror = () => resolve(null);
        img.src = url;
      }));
    }
    return tiles.get(url);
  }

  let heatToken = 0;
  async function drawHeat(canvas, deaths, noteP) {
    const name = logbook.heatMap;
    const info = mapsInfo[name];
    const size = (info && info.image_px) || 10496;
    const cssW = Math.max(240, canvas.parentElement.clientWidth || 480);
    const cssH = Math.round(Math.min(380, cssW * 0.5));
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    canvas.width = Math.round(cssW * dpr);
    canvas.height = Math.round(cssH * dpr);
    canvas.style.height = `${cssH}px`;
    // The area: around the deaths (at least 800 m), else the whole map.
    let x0 = 0, y0, x1 = size, y1;
    if (deaths.length) {
      const xs = deaths.map((d) => d.x), ys = deaths.map((d) => d.y);
      const span = Math.max(800, (Math.max(...xs) - Math.min(...xs)) * 1.25, (Math.max(...ys) - Math.min(...ys)) * 1.25 * (cssW / cssH));
      const cx = (Math.min(...xs) + Math.max(...xs)) / 2, cy = (Math.min(...ys) + Math.max(...ys)) / 2;
      x0 = cx - span / 2; x1 = cx + span / 2;
      y0 = cy - (span * cssH) / cssW / 2; y1 = cy + (span * cssH) / cssW / 2;
    } else {
      y0 = size / 2 - (size * cssH) / cssW / 2; y1 = size / 2 + (size * cssH) / cssW / 2;
    }
    const scale = canvas.width / (x1 - x0); // canvas px per map px
    logbook.heatView = { map: name, x0, y0, x1, y1 };
    const g = canvas.getContext("2d");
    g.fillStyle = "#0b1216";
    g.fillRect(0, 0, canvas.width, canvas.height);
    // The note at once, not after the tiles: the page keeps its height
    // when it is built again.
    if (logbook.complete || !logbook.more) {
      noteP.textContent = deaths.length ? `${deaths.length} ${deaths.length === 1 ? "death" : "deaths"} on this map. Point at a spot for what happened there${LOGBOOK_WINDOW ? "" : "; click it to see the place on the map"}.`
        : "No death on this map.";
    }
    const token = ++heatToken;
    // The map's picture: tiles of the nearest zoom that is sharp enough.
    if (info && info.state === "ready") {
      const z = Math.max(info.min_zoom, Math.min(0, Math.ceil(Math.log2(scale))));
      const span = info.tile_px / Math.pow(2, z);
      const prefix = name === "overworld" ? "/map" : `/map/${name}`;
      const jobs = [];
      for (let tx = Math.max(0, Math.floor(x0 / span)); tx * span < Math.min(x1, size); tx++) {
        for (let ty = Math.max(0, Math.floor(y0 / span)); ty * span < Math.min(y1, size); ty++) {
          jobs.push(tile(`${prefix}/${z}/${tx}_${ty}.jpg?v=${info.build}`).then((img) => ({ img, tx, ty })));
        }
      }
      const got = await Promise.all(jobs);
      if (token !== heatToken) return;
      for (const { img, tx, ty } of got) {
        if (img) g.drawImage(img, (tx * span - x0) * scale, (ty * span - y0) * scale, span * scale + 0.5, span * scale + 0.5);
      }
      g.fillStyle = "rgba(6,9,12,0.35)"; // the picture recedes, the heat leads
      g.fillRect(0, 0, canvas.width, canvas.height);
    }
    // The heat: soft spots added up, then coloured along the ramp.
    if (deaths.length) {
      const off = document.createElement("canvas");
      off.width = canvas.width; off.height = canvas.height;
      const h = off.getContext("2d");
      const r = Math.max(12 * dpr, 45 * scale);
      for (const d of deaths) {
        const px = (d.x - x0) * scale, py = (d.y - y0) * scale;
        const grad = h.createRadialGradient(px, py, 0, px, py, r);
        grad.addColorStop(0, "rgba(0,0,0,0.38)");
        grad.addColorStop(1, "rgba(0,0,0,0)");
        h.fillStyle = grad;
        h.fillRect(px - r, py - r, 2 * r, 2 * r);
      }
      const img = h.getImageData(0, 0, off.width, off.height);
      const px = img.data;
      for (let i = 3; i < px.length; i += 4) {
        const a = px[i];
        if (!a) continue;
        const j = a * 4;
        px[i - 3] = ramp[j]; px[i - 2] = ramp[j + 1]; px[i - 1] = ramp[j + 2]; px[i] = ramp[j + 3];
      }
      h.putImageData(img, 0, 0);
      g.drawImage(off, 0, 0);
      for (const d of deaths) {
        g.beginPath(); g.arc((d.x - x0) * scale, (d.y - y0) * scale, 2.6 * dpr, 0, Math.PI * 2);
        g.lineWidth = 1.6 * dpr; g.strokeStyle = "#15130f"; g.stroke();
        g.fillStyle = "#ffd9b0"; g.fill();
      }
    }
    const near = (ev) => {
      const r = canvas.getBoundingClientRect();
      const mx = x0 + ((ev.clientX - r.left) / r.width) * (x1 - x0), my = y0 + ((ev.clientY - r.top) / r.height) * (y1 - y0);
      const reach = Math.max(30, (14 / r.width) * (x1 - x0));
      const dist = (d) => Math.hypot(d.x - mx, d.y - my);
      return { mx, my, hits: deaths.filter((d) => dist(d) <= reach).sort((p, q) => dist(p) - dist(q)) };
    };
    const tip = readout(canvas.parentElement);
    canvas.onpointermove = (ev) => {
      const { hits } = near(ev);
      if (!hits.length) { tip.hide(); canvas.style.cursor = "default"; return; }
      canvas.style.cursor = LOGBOOK_WINDOW ? "default" : "pointer";
      const by = [...new Set(hits.map((d) => d.by).filter(Boolean))].slice(0, 3).join(", ");
      tip.show(`${hits.length} ${hits.length === 1 ? "death" : "deaths"} here${hits[0].region ? ` · ${hits[0].region}` : ""}${by ? ` · by ${by}` : ""}`, ev.clientX, ev.clientY);
    };
    canvas.onpointerleave = () => tip.hide();
    canvas.onclick = (ev) => {
      const { mx, my, hits } = near(ev);
      if (hits.length) showOnMap(hits[0]);
      else if (deaths.length || (info && info.state === "ready")) showOnMap({ kind: "death", map: name, x: mx, y: my, t: Date.now(), spot: true });
    };
  }

  // --- the timeline ---------------------------------------------------------------------------

  // A live update leaves the rows alone (like the charts): they change
  // through events() and timeline(), which draw them themselves.
  function timelineCard(live) {
    const rows = live && $("lb-timeline-body") ? el("div", { id: "lb-timeline-body", "data-own": "" }) : part("lb-timeline-body", ...timelineContent());
    return card("timeline", "HISTORY", "Journey timeline", el("span", { class: "muted", textContent: "Newest first" }),
      el("p", { class: "lb-section-description", textContent: "The moments that brought you here. Choose a kind to follow its thread." }),
      el("div", { class: "lb-filter-top" }, el("span", { class: "lb-small-label", textContent: "EVENT KINDS" }),
        el("button", { class: "small", id: "lb-kinds-all", textContent: "All", onclick: () => setFilter(LB_KIND_LIST) }),
        el("button", { class: "small", id: "lb-kinds-none", textContent: "None", onclick: () => setFilter([]) })),
      rows);
  }
  function timeline() {
    const box = $("lb-timeline-body");
    if (box) put(box, ...timelineContent());
  }
  function timelineContent() {
    const tl = lbModel.timeline();
    const out = [];
    out.push(el("div", { class: "lb-kind-filters", role: "group", "aria-label": "Filter the timeline by kind" },
      ...tl.kinds.map((k) => el("label", { class: "lb-kind-chip", id: `lb-kind-${k.kind}` },
        el("input", { type: "checkbox", value: k.kind, checked: k.on, onchange: () => toggleFilter(k.kind) }),
        lbGlyph(k.kind), el("span", { textContent: k.label }), el("span", { class: "lb-chip-count", textContent: k.count })))));
    if (tl.empty) {
      out.push(el("div", { class: "lb-empty-box", id: "lb-tl-empty" }, el("h4", { textContent: tl.empty.title }), tl.empty.text ? el("p", { textContent: tl.empty.text }) : "",
        tl.empty.reset ? el("button", { id: "lb-reset-filters", textContent: "Show all kinds", onclick: () => setFilter(LB_KIND_LIST) }) : ""));
      return out;
    }
    out.push(el("p", { class: "muted", id: "lb-events-count", "aria-live": "polite", textContent: tl.shown }));
    const list = el("div", { id: "lb-events", class: "lb-events" });
    let day = "";
    for (const r of tl.rows) {
      if (r.day !== day) { day = r.day; list.append(el("h4", { class: "lb-event-day", "data-row": r.day, textContent: r.day })); }
      list.append(el("div", { class: `lb-event-row lb-ev-${r.kind}`, "data-key": r.key },
        el("time", { dateTime: r.iso, textContent: r.clock }),
        el("span", { class: "lb-event-icon" }, lbGlyph(r.kind)),
        el("div", { class: "lb-event-content" }, el("strong", { textContent: r.title }), el("p", { textContent: r.detail })),
        LOGBOOK_WINDOW ? "" : r.onMap ? el("button", { class: "lb-map-link", "aria-label": `Show ${r.title} on map`, onclick: () => showOnMap(r.event) }, "Show on map ↗")
          : el("span", { class: "lb-no-location", textContent: "No map location" })));
    }
    out.push(list);
    if (tl.more) out.push(el("button", { id: "lb-more", class: "lb-load-more", textContent: "Load older events", onclick: showMore }));
    return out;
  }

  // The event's row: in view, its map button focused (back from the map).
  function focus(e) {
    const row = body.querySelector(`[data-key="${CSS.escape(lbKey(e))}"]`);
    if (!row) { const h = $("lb-timeline-title"); if (h) { h.tabIndex = -1; h.focus(); } return; }
    row.scrollIntoView({ block: "center" });
    (row.querySelector("button") || row).focus({ preventScroll: true });
    row.classList.add("lb-flash");
    setTimeout(() => row.classList.remove("lb-flash"), 2000);
  }

  // --- settings and forget -----------------------------------------------------------------------

  const FORGET = {
    trail: ["Forget the walked trail?", "The recorded path for this character will be removed on every map, with its heights and the suggested ways. Timeline events, charts and totals are kept.", "Forget trail"],
    journey: ["Forget timeline events?", "This character's timeline events and their map markers will be removed. The walked trail, charts and totals are kept.", "Forget events"],
    all: ["Forget this character's logbook?", "The walked trail, timeline, boss attempt history, charts and recorded totals will be cleared for this character. Save-derived totals can appear again when the save is read.", "Forget logbook"],
  };
  let pendingForget = null;
  function askForget(what, opener) {
    pendingForget = { what, opener };
    const [title, text, label] = FORGET[what];
    $("lb-forget-title").textContent = title;
    $("lb-forget-description").textContent = `${text} For ${lbModel.characterName()} only; your game save is unaffected.`;
    $("lb-forget-confirm").textContent = label;
    $("lb-forget-dialog").returnValue = "";
    $("lb-forget-dialog").showModal();
    $("lb-forget-keep").focus();
  }
  $("lb-forget-dialog").addEventListener("close", () => {
    if (!pendingForget) return;
    const { what, opener } = pendingForget;
    pendingForget = null;
    if ($("lb-forget-dialog").returnValue === "confirm") forget(what);
    // The view may be drawn anew meanwhile: the button of the same id.
    const back = opener && (opener.isConnected ? opener : $(opener.id));
    if (back) back.focus({ preventScroll: true });
  });

  function settingsCard() {
    const box = $("lb-settings-body");
    if (box) put(box, ...settingsContent());
  }
  function settingsContent() {
    const s = settings();
    const sw = (id, key, title, sub) => el("label", { class: "lb-setting-label" },
      el("input", { type: "checkbox", id, checked: !!s[key], onchange: (e) => setSetting(key, e.target.checked) }),
      el("span", {}, el("strong", { textContent: title }), el("small", { textContent: sub })));
    return [el("div", { class: "lb-settings-grid" },
      el("div", { class: "lb-settings-list" },
        sw("lb-record", "record", "Record this character's journey", "Pause new entries, movement and charts. Keeps the record you have."),
        sw("lb-trail", "trail", "Show your trail on the map", "Where you walked and rode, and on as you go."),
        sw("lb-journey", "journey", "Show journey markers on the map", "Small marks where things happened, only when zoomed in."),
        sw("lb-kills-switch", "kills", "Count the enemies you defeat", "Normal enemies near you, by kind and region. Off: the game is not watched for them."),
        sw("lb-critters-switch", "critters", "Count harmless animals too", "Birds, sheep, springhares and other animals that flee, shown apart from the enemies. Off: they are left out."),
        sw("lb-walk", "walk", "Record heights, doors, lifts and suggested ways", "Shows how a walk went and helps to correct routes. It stays on this PC unless you share it."),
        el("fieldset", { class: "lb-kinds", id: "lb-journey-kinds", disabled: !s.journey },
          el("legend", { textContent: "Markers of" }),
          el("div", { class: "lb-kind-grid" }, ...lbModel.journey().kinds.map((k) => el("label", {},
            el("input", { type: "checkbox", id: `lb-jk-${k.kind}`, checked: k.on, onchange: (e) => toggleJourneyKind(k.kind, e.target.checked) }),
            lbGlyph(k.kind), el("span", { textContent: k.label })))),
          el("div", { class: "lb-kinds-quick" },
            el("button", { class: "small", id: "lb-jk-deaths", textContent: "Deaths only", onclick: () => setJourneyKinds(["death"]) }),
            el("button", { class: "small", id: "lb-jk-first", textContent: "As at first", onclick: () => setJourneyKinds(JOURNEY_FIRST) }))),
        el("p", { class: "muted", textContent: "Saved per character. The map's Layers box and these switches stay in step." })),
      window.codexWalkRecord?.local() ? el("div", { class: "lb-forget-box lb-share-box" },
        el("h4", { textContent: "Help improve the routes" }),
        el("p", { textContent: "Make a file of your walk and add it to a form on GitHub. You see what is in it first, and nothing is sent by itself." }),
        el("div", { class: "lb-forget-actions" }, el("button", { id: "lb-share-walk", textContent: "Share a walk…", onclick: () => codexWalkRecord.share() }))) : "",
      el("div", { class: "lb-forget-box" },
        el("h4", { textContent: "Forget a part of this record" }),
        el("p", { textContent: `For ${lbModel.characterName()} only. Your game save is unaffected.` }),
        el("div", { class: "lb-forget-actions" },
          el("button", { id: "lb-forget-trail", textContent: "Forget trail…", onclick: (e) => askForget("trail", e.currentTarget) }),
          el("button", { id: "lb-forget-journey", textContent: "Forget events…", onclick: (e) => askForget("journey", e.currentTarget) })),
        el("button", { class: "danger lb-danger-all", id: "lb-forget-all", textContent: "Forget this character's logbook…", onclick: (e) => askForget("all", e.currentTarget) }),
        el("p", { textContent: "All three ask before removing anything." })))];
  }
  function settingsAll() {
    settingsCard();
    if (logbook.open && $("lb-kills")) replace("lb-kills", kills());
    if (logbook.open) note();
  }

  Object.assign(logbookView, {
    all, timeline, focus,
    // New events from the game.
    events,
    settings: settingsAll,
    note: () => { if (logbook.open) note(); },
    resize: charts,
    escape() {
      if (!$("lb-customizer").hidden) { closeCustomizer(); return true; }
      return false;
    },
    mode(mode) {
      $("lb-customizer").hidden = true;
      $("lb-customize").setAttribute("aria-expanded", "false");
      if (!mode) return;
      shownAs = mode;
      hidden = hiddenFor(mode);
    },
    shows: (section) => !hiddenFor("side").has(section),
    openItem,
  });

  lbStart();
})();
