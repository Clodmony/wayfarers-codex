// Layout only. Map, routes, discovery layers and game settings keep their
// own state; opening the explorer never changes what the map is showing.
"use strict";

(() => {
  const panel = $("panel");
  const toggle = $("panel-toggle");
  const content = panel.querySelector(".panel-content");
  const compact = matchMedia("(max-width: 780px)");
  const tabs = panel.querySelector(".tabs");
  const currentTab = () => tabs.querySelector('[aria-selected="true"]');
  // Open or closed is remembered in this browser.
  const KEY = "wayfarers-codex.panel";
  function setPanel(open, focusTo = currentTab(), remember = true) {
    if (!open && panel.contains(document.activeElement)) focusTo.focus();
    document.body.classList.toggle("panel-closed", !open);
    toggle.setAttribute("aria-expanded", String(open));
    panel.querySelector(".drawer").inert = !open;
    if (!remember) return;
    try { localStorage.setItem(KEY + (compact.matches ? ".compact" : ""), open ? "open" : "closed"); } catch { /* private mode */ }
  }
  toggle.addEventListener("click", () => setPanel(toggle.getAttribute("aria-expanded") !== "true"));
  function layout() {
    tabs.setAttribute("aria-orientation", compact.matches ? "horizontal" : "vertical");
    let open = !compact.matches;
    try {
      const saved = localStorage.getItem(KEY + (compact.matches ? ".compact" : ""));
      if (saved) open = saved === "open";
    } catch {}
    setPanel(open || options.has("tab") || options.get("items") === "1", currentTab(), false);
  }
  layout();
  compact.addEventListener("change", layout);
  window.codexPanel = { open: () => setPanel(true), map: () => {
    if (compact.matches) setPanel(false, currentTab(), false);
  }};
  for (const id of ["mode-wp","mode-marker"]) $(id).addEventListener("click", () => {
    if (plan.mode) window.codexPanel.map();
  });
  map.on("popupopen dragstart", () => window.codexPanel.map());
  document.addEventListener("click", event => {
    if (event.target.closest("#maptabs,#layers-toggle,#locate,#quick-route")) window.codexPanel.map();
  }, true);
  tabs.addEventListener("click", () => {
    window.codexLayers?.setOpen(false, false);
    if (compact.matches) map.closePopup();
  });
  // Refit the controls when the browser changes size or orientation.
  map.on("resize", () => { if (compact.matches) window.codexLayers?.setOpen(false, false); });
  document.addEventListener("keydown", (event) => {
    // Escape first leaves waypoint/marker placement (handled by plan.js).
    // Within the explorer it then offers a quick return to the map.
    if (event.key === "Escape" && !event.defaultPrevented && panel.contains(event.target)) setPanel(false);
  });
  panel.querySelector(".tabs").addEventListener("click", (event) => {
    const tab = event.target.closest('[role="tab"]');
    if (!tab) return;
    content.scrollTop = 0;
    tab.scrollIntoView({ block: "nearest", inline: "nearest" });
  });
  // Leaflet must learn the new map size after a drawer or viewport change.
  new ResizeObserver(() => map.invalidateSize({ pan: false })).observe($("mapwrap"));

  // Both sets of tabs work with the keyboard, including tabs added by
  // discovery layers. Hidden tabs (Devices on a phone, or absent DLC) skip.
  document.querySelectorAll('[role="tablist"]').forEach((nav) => {
    const tabs = () => [...nav.querySelectorAll('[role="tab"]')].filter((tab) => !tab.hidden);
    const sync = () => tabs().forEach((tab) => { tab.tabIndex = tab.getAttribute("aria-selected") === "true" ? 0 : -1; });
    sync();
    new MutationObserver(sync).observe(nav, { subtree: true, attributes: true, attributeFilter: ["aria-selected", "hidden"] });
    nav.addEventListener("keydown", (event) => {
      if (!["ArrowLeft", "ArrowRight", "Home", "End", ...(nav.getAttribute("aria-orientation") === "vertical" ? ["ArrowUp","ArrowDown"] : [])].includes(event.key)) return;
      const list = tabs(), current = list.indexOf(document.activeElement);
      if (current < 0) return;
      event.preventDefault();
      const index = event.key === "Home" ? 0 : event.key === "End" ? list.length - 1
        : (current + (["ArrowRight","ArrowDown"].includes(event.key) ? 1 : -1) + list.length) % list.length;
      list[index].focus();
      list[index].click();
    });
  });
})();
