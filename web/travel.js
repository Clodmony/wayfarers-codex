// Wayfarer’s Codex page: travel to a lit Site of Grace (stage 55). The
// popup of a lit grace gets "Travel here": the game then travels the
// character there as its own map does, by the map's rules. The DLL asks
// the game; when the game says no (enemies near, a place without travel,
// multiplayer, a menu open) the button is disabled with the reason.
//
// `GET /api/travel`: { offered, why, button, can, code, reason };
// `POST /api/travel { grace }` travels; `PUT /api/travel { button }` is
// the setting (Places tab) that hides the button.
(() => {
  const T = { view: null, row: null, timer: null, armed: null, busy: false };
  const POLL_MS = 2000;
  const ARM_MS = 6000;

  async function read() {
    try { T.view = await api("GET", "/api/travel"); } catch { /* the server is away: keep the last */ }
    paint();
    setting();
  }

  // The row in the open popup, as the game stands now.
  function paint() {
    const r = T.row;
    if (!r) return;
    if (!r.el.isConnected && r.shown) return stop();
    const v = T.view;
    r.el.hidden = !v || !v.offered || !v.button;
    if (r.el.hidden) return;
    const can = !!v.can && !T.busy;
    r.button.disabled = !can;
    if (!can) disarm();
    r.why.textContent = T.busy ? "Travelling…" : v.can ? (T.armed ? "Press again to travel, as the game’s map asks." : "") : (v.reason || "Not possible right now");
    r.why.hidden = !r.why.textContent;
  }

  function stop() {
    clearInterval(T.timer);
    T.timer = null;
    disarm();
    T.row = null;
  }

  function disarm() {
    clearTimeout(T.armed);
    T.armed = null;
    if (T.row) T.row.button.textContent = "Travel here";
  }

  async function go(p, name) {
    T.busy = true;
    paint();
    try {
      await api("POST", "/api/travel", { grace: p.flags[0] });
      toast(`Travelling to ${name}.`);
      map.closePopup();
      // The page follows the character to where it arrives.
      backToPlayer();
    } catch (e) {
      toast(e.message || "Travel failed");
    }
    T.busy = false;
    read();
  }

  // The popup's row for the grace `p` (lit: its flag is set), or null.
  // Two presses travel: the first asks, as the game's map does.
  function row(p, lit, name) {
    stop();
    if (!p || p.kind !== "grace" || !lit || !p.flags || !p.flags[0]) return null;
    if (T.view && (!T.view.offered || !T.view.button)) return null;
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
    T.row = { el: node, button, why, shown: false };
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
      try { T.view = await api("PUT", "/api/travel", { button: box.checked }); } catch (e) { toast(e.message); }
      setting();
      map.closePopup();
    });
  }
  read();

  window.codexTravel = { row, view: () => T.view, read };
})();
