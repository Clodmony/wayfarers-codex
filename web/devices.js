// Wayfarer’s Codex page: the Devices tab, shown only on the gaming PC (the
// server answers /api/lan to loopback connections only). LAN access on and
// off, the pairing code with its QR code, and the paired devices.
//
// Uses `$` and `hooks` from app.js, `api`, `el`, `enqueue` and `toast`
// from plan.js. Device names come from the devices: set as text only.
"use strict";

const lanUi = {
  view: null,
  addr: null, // the address shown in the QR code
  offset: 0, // server clock minus this clock, for the code's countdown
  qrRev: 0,
};

const PAUSED_TEXT = {
  wrong_codes: "Pairing is paused: 5 wrong codes were entered. Press “New code” to allow pairing again.",
  no_random: "Pairing is off: the system's random source failed. Press “New code” to try again.",
  devices_file: "Pairing is off: devices.json could not be read (see below). Fix or remove it, then restart the game.",
};

async function lanLoad() {
  let v;
  try {
    v = await api("GET", "/api/lan");
  } catch {
    return; // another device: no Devices tab
  }
  lanShow(v);
}

function lanShow(v) {
  lanUi.view = v;
  lanUi.offset = v.now_ms - Date.now();
  $("tab-devices").hidden = false;
  renderLan();
}

const lanUrl = (a, v) => `http://${a.includes(":") ? `[${a}]` : a}:${v.port}/`;

function renderLan() {
  const v = lanUi.view;
  if (!v) return;
  $("lan-on").checked = v.enabled;
  $("lan-error").hidden = !v.listen_error;
  $("lan-error").textContent = v.listen_error ? `Not reachable from the LAN: ${v.listen_error}` : "";
  $("lan-off-text").hidden = v.enabled;
  // Windows Defender Firewall on Windows; Linux's firewall under Proton.
  $("lan-firewall").hidden = v.platform === "windows";
  $("lan-firewall-windows").hidden = v.platform !== "windows";
  $("lan-pair").hidden = !v.enabled;
  if (v.enabled) {
    if (!v.addresses.includes(lanUi.addr)) lanUi.addr = v.addresses[0] || null;
    const list = $("lan-addrs");
    if (!v.addresses.length) {
      list.replaceChildren(el("li", { class: "muted", textContent: "No network address found: is this PC connected to the home network?" }));
    } else {
      list.replaceChildren(...v.addresses.map((a) => el("li", {},
        v.addresses.length > 1
          ? el("button", {
            class: "link addr", textContent: lanUrl(a, v), title: "Show this address in the QR code",
            "aria-pressed": String(a === lanUi.addr),
            onclick: () => { lanUi.addr = a; renderLan(); },
          })
          : el("span", { class: "addr", textContent: lanUrl(a, v) }))));
    }
    const qr = $("lan-qr");
    if (v.code && lanUi.addr) {
      const src = `/api/lan/qr.svg?addr=${encodeURIComponent(lanUi.addr)}&v=${v.code_expires_ms}`;
      if (qr.getAttribute("src") !== src) qr.src = src;
      qr.hidden = false;
    } else {
      qr.hidden = true;
      qr.removeAttribute("src");
    }
    $("lan-code").textContent = v.code ? `${v.code.slice(0, 3)} ${v.code.slice(3)}` : "––– –––";
    $("lan-code").classList.toggle("void", !v.code);
    $("lan-paused").hidden = !v.paused;
    $("lan-paused").textContent = v.paused ? PAUSED_TEXT[v.paused] || v.paused : "";
    $("lan-tries").hidden = !v.wrong_tries || !!v.paused;
    $("lan-tries").textContent = `Wrong codes entered: ${v.wrong_tries} of ${v.max_tries}.`;
    tickExpiry();
  }
  const fmtTime = (ms) => new Date(ms).toLocaleString([], { dateStyle: "short", timeStyle: "short" });
  $("devices").replaceChildren(...v.devices.map((d) => el("li", { class: "device-row", "data-id": d.id },
    el("div", { class: "device-info" },
      el("span", { class: "device-name", textContent: d.name }),
      el("span", { class: "muted small", textContent: `paired ${fmtTime(d.paired_ms)} · last seen ${fmtTime(d.last_seen_ms)}` })),
    askTwice(el("button", { class: "small danger device-remove", textContent: "Remove", "aria-label": `Remove ${d.name}` }),
      "Remove", "Really?", () => enqueue(async () => {
        lanShow(await api("DELETE", `/api/lan/devices/${encodeURIComponent(d.id)}`));
        toast(`Removed “${d.name}”.`);
      })))));
  $("devices-empty").hidden = v.devices.length > 0;
  $("devices-remove-all").hidden = v.devices.length === 0;
  const probs = $("lan-problems");
  probs.hidden = !v.problems.length;
  probs.replaceChildren(el("strong", { textContent: "Settings files with problems:" }),
    ...v.problems.map((p) => el("div", { textContent: p })));
}

// The code's countdown; at the end the server has a new code.
function tickExpiry() {
  const v = lanUi.view;
  const e = $("lan-expiry");
  if (!v || !v.enabled || !v.code_expires_ms) {
    e.textContent = "";
    return;
  }
  const left = Math.max(0, Math.round((v.code_expires_ms - (Date.now() + lanUi.offset)) / 1000));
  e.textContent = `new code in ${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`;
  if (left === 0 && !tickExpiry.loading) {
    tickExpiry.loading = true;
    lanLoad().finally(() => { tickExpiry.loading = false; });
  }
}
setInterval(tickExpiry, 1000);

// A button that acts on the second press within 4 s.
function askTwice(b, label, armedLabel, action) {
  b.addEventListener("click", () => {
    if (!b.classList.contains("armed")) {
      b.classList.add("armed");
      b.textContent = armedLabel;
      clearTimeout(b.timer);
      b.timer = setTimeout(() => { b.classList.remove("armed"); b.textContent = label; }, 4000);
      return;
    }
    clearTimeout(b.timer);
    b.classList.remove("armed");
    b.textContent = label;
    action();
  });
  return b;
}

$("lan-on").addEventListener("change", (e) => {
  const on = e.target.checked;
  enqueue(async () => {
    try {
      lanShow(await api("POST", "/api/lan", { enabled: on }));
    } catch (err) {
      await lanLoad();
      throw err;
    }
  });
});
$("lan-new-code").addEventListener("click", () => enqueue(async () => {
  lanShow(await api("POST", "/api/lan/code", {}));
}));
askTwice($("devices-remove-all"), "Remove all", "Really remove all?", () => enqueue(async () => {
  lanShow(await api("DELETE", "/api/lan/devices"));
  toast("Removed all devices.");
}));

hooks.lan.push(lanLoad);
hooks.open.push(lanLoad);

// For scripted page tests.
window.codexLan = lanUi;
