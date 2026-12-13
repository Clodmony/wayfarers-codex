// Wayfarer’s Codex pairing screen: what a phone or tablet on the home
// network sees until it is paired. It loads nothing else and gets no data:
// the server answers everything but this screen and /api/pair with 403.
//
// The QR code on the PC opens http://<PC>:<port>/#code=123456. The code is
// in the fragment, which the browser never sends to the server (neither in
// the address nor in a Referer); this script reads it and pairs at once.
"use strict";

const $ = (id) => document.getElementById(id);

// A name for this device from its user agent; the player can change it.
function guessName() {
  const ua = navigator.userAgent;
  if (/iPad/.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1)) return "iPad";
  if (/iPhone/.test(ua)) return "iPhone";
  if (/Android/.test(ua)) return /Mobile/.test(ua) ? "Android phone" : "Android tablet";
  if (/CrOS/.test(ua)) return "Chromebook";
  if (/Windows/.test(ua)) return "Windows PC";
  if (/Macintosh/.test(ua)) return "Mac";
  if (/Linux/.test(ua)) return "Linux PC";
  return "Phone";
}

function say(text, bad = false) {
  const m = $("pair-msg");
  m.textContent = text;
  m.className = bad ? "bad" : "";
}

async function pair() {
  const code = $("pair-code").value.replace(/\s/g, "");
  const name = $("pair-name").value.trim();
  if (!/^\d{6}$/.test(code)) {
    say("The code has 6 digits.", true);
    return;
  }
  if (!name) {
    say("Give this device a name.", true);
    return;
  }
  $("pair-go").disabled = true;
  say("Pairing…");
  try {
    const res = await fetch("/api/pair", {
      method: "POST",
      cache: "no-store",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ code, name }),
    });
    let json = {};
    try { json = await res.json(); } catch { /* no body */ }
    if (res.ok) {
      say(`Paired as “${json.device}”. Opening the map…`);
      location.replace("/");
      return;
    }
    say(json.error || `${res.status} ${res.statusText}`, true);
    if (!json.paused) $("pair-code").select();
  } catch {
    say("The PC does not answer: is the game running and LAN access on?", true);
  } finally {
    $("pair-go").disabled = false;
  }
}

$("pair-form").addEventListener("submit", (e) => {
  e.preventDefault();
  pair();
});
$("pair-name").value = guessName();

// From the QR code: fill in the code, take it out of the address bar (and
// the history), and pair.
function codeFromAddress() {
  const m = /(?:^#|&)code=(\d{6})(?:&|$)/.exec(location.hash);
  if (!m) return false;
  $("pair-code").value = m[1];
  history.replaceState(null, "", location.pathname + location.search);
  pair();
  return true;
}
const fromQr = codeFromAddress();
window.addEventListener("hashchange", codeFromAddress);

// Paired already (another tab paired it), or pairing paused on the PC.
fetch("/api/session", { cache: "no-store" })
  .then((r) => r.json())
  .then((s) => {
    if (s.access) location.replace("/");
    else if (!s.pairing && !fromQr) {
      say("Pairing is paused on the PC. Press “New code” in its Devices tab.", true);
    }
  })
  .catch(() => {});
