// Wayfarer’s Codex page: travel to a lit Site of Grace (stage 55). The
// popup of a lit grace gets "Travel here": the game then travels the
// character there as its own map does, by the map's rules. The DLL asks
// the game; when the game says no (enemies near, a place without travel,
// multiplayer, a menu open) the button is disabled with the reason.
//
// The same row opens under the travel hint of the bar and of the route's
// list (plan.js). One offer is live at a time: another one, or the travel
// itself, takes the one before away.
//
// `GET /api/travel`: { offered, why, button, can, code, reason };
// `POST /api/travel { grace }` travels; `PUT /api/travel { button }` is
// the setting (Places tab) that hides the button.
(() => {
  const T = { view: null, row: null, timer: null, armed: null, busy: false, readAt: 0 };
  const POLL_MS = 2000;
  const ARM_MS = 6000;
  const FRESH_MS = 10000;

  // Offered and not switched off, as last read.
  const usable = () => !!(T.view && T.view.offered && T.view.button);

  // For a hint on show (called with every redraw of the bar): whether it
  // can be a button, asked again now and then. The game may not have been
  // read yet when the page opened; another device may switch it off.
  function ready() {
    if (Date.now() - T.readAt > FRESH_MS) read();
    return usable();
  }

  // A new answer: the hints become buttons or text.
  function took(view) {
    const was = usable();
    T.view = view;
    if (usable() !== was) updateGuide();
  }

  // A read that was on its way when the switch was set tells of the time
  // before it: its answer is dropped, or the travel would be back on until
  // the next read.
  let reads = 0, stale = 0, saving = 0;
  async function read() {
    T.readAt = Date.now();
    const n = ++reads;
    try {
      const view = await api("GET", "/api/travel");
      if (!saving && n > stale) took(view);
    } catch { /* the server is away: keep the last */ }
    paint();
    if (!saving) setting();
  }
  async function save(button) {
    saving++;
    try {
      const view = await api("PUT", "/api/travel", { button });
      stale = reads;
      took(view);
    } catch (e) { toast(e.message); }
    saving--;
  }

  // The live offer, as the game stands now.
  function paint() {
    const r = T.row;
    if (!r) return;
    if (!r.el.isConnected && r.shown) return stop();
    const v = T.view;
    r.el.hidden = !v || !v.offered || !v.button;
    if (r.el.hidden) return;
    const can = !!v.can && !T.busy;
    // A disabled button loses the focus: given back when it is possible
    // again, unless the focus went elsewhere.
    if (!can && document.activeElement === r.button) r.held = true;
    r.button.disabled = !can;
    if (can && r.held) {
      if (document.activeElement === document.body) r.button.focus({ preventScroll: true });
      r.held = false;
    }
    if (!can) disarm();
    r.why.textContent = T.busy ? "Travelling…" : v.can ? (T.armed ? "Press again to travel, as the game’s map asks." : "") : (v.reason || "Not possible right now");
    r.why.hidden = !r.why.textContent;
  }

  function stop() {
    clearInterval(T.timer);
    T.timer = null;
    disarm();
    const r = T.row;
    T.row = null;
    if (!r) return;
    const a = document.activeElement;
    if (r.ended) r.ended(r.el.contains(a) || (!!r.held && a === document.body));
    r.el.remove();
  }

  // Takes the offer `node` away, if it is still the live one.
  function close(node) {
    if (node && T.row && T.row.el === node) stop();
  }

  function disarm() {
    clearTimeout(T.armed);
    T.armed = null;
    if (T.row) T.row.button.textContent = "Travel here";
  }

  async function go(p, name) {
    const from = T.row;
    T.busy = true;
    paint();
    try {
      await api("POST", "/api/travel", { grace: p.flags[0] });
      toast(`Travelling to ${name}.`);
      map.closePopup();
      if (T.row === from) stop();
      // The page follows the character to where it arrives.
      backToPlayer();
    } catch (e) {
      toast(e.message || "Travel failed");
    }
    T.busy = false;
    read();
  }

  // The offer for the grace `p` (lit: its flag is set), or null. Two
  // presses travel: the first asks, as the game's map does. `ended` is
  // called just before the row is taken away, with whether it had the focus.
  function row(p, lit, name, ended) {
    stop();
    if (!p || p.kind !== "grace" || !lit || !p.flags || !p.flags[0]) return null;
    if (T.view && !usable()) return null;
    const button = el("button", { class: "travel-here", type: "button", textContent: "Travel here" });
    const why = el("p", { class: "muted small travel-why", hidden: true });
    why.setAttribute("aria-live", "polite");
    button.addEventListener("click", () => {
      if (T.busy || button.disabled) return;
      if (!T.armed) {
        button.textContent = `Travel to ${name}?`;
        T.armed = setTimeout(() => { disarm(); paint(); }, ARM_MS);
        paint();
        return;
      }
      disarm();
      go(p, name);
    });
    const node = el("div", { class: "travel-row", hidden: true }, button, why);
    T.row = { el: node, button, why, shown: false, ended };
    // Read now and while the popup is open (the game's answer changes
    // with the fight, the place, the menus).
    setTimeout(() => { if (T.row && T.row.el === node) T.row.shown = true; }, 500);
    T.timer = setInterval(read, POLL_MS);
    read();
    return node;
  }

  // The setting on the Places tab.
  const box = $("travel-button");
  const note = $("travel-note");
  function setting() {
    const v = T.view;
    if (!box || !v) return;
    box.checked = !!v.button;
    box.disabled = !v.offered;
    if (note) {
      note.hidden = !!v.offered;
      note.textContent = v.offered ? "" : (v.why ? `Travel from the page is not available: ${v.why}.` : "Travel from the page is not available.");
    }
  }
  if (box) {
    box.addEventListener("change", async () => {
      await save(box.checked);
      setting();
      map.closePopup();
    });
  }
  hooks.open.push(read);
  hooks.picked.push(() => updateGuide()); // a grace was lit

  window.codexTravel = { row, close, ready, view: () => T.view, read };
  read();
})();
