// Wayfarer’s Codex page: "Update available" beside the version at the top,
// and "Check for updates" under the route. Only this page asks, never the
// mod: it reads the newest release's number from GitHub once when the game
// is started, unless the player switched that off (kept in this browser),
// and when the link is pressed. Nothing is downloaded or installed: the
// links open the release's page.
//
// Uses `$` from app.js, which calls `codexUpdate.launch`.
"use strict";

window.codexUpdate = (() => {
  const REPO = "Clodmony/wayfarers-codex";
  const KEY = "wayfarers-codex.update";
  const HOUR = 3600 * 1000;
  const kept = (() => { try { return JSON.parse(localStorage.getItem(KEY)) || {}; } catch { return {}; } })();
  const keep = () => { try { localStorage.setItem(KEY, JSON.stringify(kept)); } catch { /* private mode */ } };

  // "v0.5.9" or "0.5.9" as numbers; null for anything else.
  function numbers(v) {
    const m = /^v?(\d{1,4})\.(\d{1,4})\.(\d{1,4})$/.exec(typeof v === "string" ? v : "");
    return m && m.slice(1).map(Number);
  }
  function newer(a, b) {
    const x = numbers(a), y = numbers(b);
    if (!x || !y) return false;
    const i = x.findIndex((n, k) => n !== y[k]);
    return i >= 0 && x[i] > y[i];
  }

  const running = async () => (await (await fetch("/api/session", { cache: "no-store" })).json()).version;

  function show(text, version = null) {
    $("update-state").textContent = text;
    $("update-state").hidden = !text;
    for (const id of ["update-get", "update-new"]) $(id).hidden = !version;
    if (!version) return;
    // Made here, not taken from the answer.
    const page = `https://github.com/${REPO}/releases/tag/v${numbers(version).join(".")}`;
    $("update-get").href = page;
    $("update-new").href = page;
    $("update-new").title = text;
  }
  const tell = (latest, has) => show(`Version ${latest} is out. You have ${has}.`, latest);

  async function newest() {
    let res;
    try {
      res = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`,
        { cache: "no-store", credentials: "omit", referrerPolicy: "no-referrer", signal: AbortSignal.timeout(10000) });
    } catch {
      throw new Error("GitHub could not be reached. Is this device online?");
    }
    if (res.status === 403 || res.status === 429) throw new Error("GitHub does not answer more requests right now. Try again in an hour.");
    const tag = res.ok ? (await res.json().catch(() => ({}))).tag_name : null;
    if (!numbers(tag)) throw new Error("GitHub gave no usable answer. Try again later.");
    return numbers(tag).join(".");
  }

  let busy = false;
  async function check(asked) {
    if (busy) return;
    busy = true;
    $("update-check").disabled = true;
    if (asked) show("Asking GitHub…");
    kept.asked = Date.now();
    keep();
    try {
      const [has, latest] = [await running(), await newest()];
      kept.latest = latest;
      keep();
      if (newer(latest, has)) tell(latest, has);
      else show(asked ? `You have the newest version (${has}).` : "");
    } catch (e) {
      // The check at the start stays quiet: the next start tries again.
      if (asked) show(e.message);
    }
    busy = false;
    $("update-check").disabled = false;
  }

  // The game was started (or the page opened): app.js calls this when it
  // reaches the mod. Reloading does not ask again within the hour.
  async function launch(has) {
    if (kept.off) return;
    if (newer(kept.latest, has)) tell(kept.latest, has);
    const since = Date.now() - (kept.asked || 0);
    if (since < 0 || since >= HOUR) await check(false);
  }

  $("update-auto").checked = !kept.off;
  $("update-auto").addEventListener("change", () => {
    kept.off = !$("update-auto").checked;
    keep();
    if (kept.off) show(""); else check(true);
  });
  $("update-check").addEventListener("click", () => check(true));
  // app.js heard from the mod before this script was there.
  if (pageVersion) launch(pageVersion);
  return { newer, launch };
})();
