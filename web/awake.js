// Wayfarer’s Codex page: "Keep screen on", for phones and tablets that lie
// beside the game. Where the browser offers its screen wake lock (a secure
// page: localhost) it asks for that; over the home network (plain http)
// browsers do not offer it, so the page plays a tiny silent video in a
// loop instead, which phones and tablets also stay awake for. The video is
// our own (black, 16×16 px, 2 s), made with ffmpeg; its bytes are below.
//
// The switch shows on touch devices only (a computer beside the game does
// not sleep while it is played on). The choice is remembered; after a
// reload the browser needs one touch before a video may play, so the page
// resumes on the first touch. Leaving the tab releases the lock; coming
// back takes it again.
"use strict";

(() => {
  const KEY = "wayfarers-codex.keep-awake";
  const WEBM = "data:video/webm;base64,GkXfo59ChoEBQveBAULygQRC84EIQoKEd2VibUKHgQJChYECGFOAZwEAAAAAAAITEU2bdLpNu4tTq4QVSalmU6yBoU27i1OrhBZUrmtTrIHYTbuMU6uEElTDZ1OsggE0TbuMU6uEHFO7a1OsggH97AEAAAAAAABZAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAVSalmsirXsYMPQkBNgI1MYXZmNjMuMTYuMTAwV0GNTGF2ZjYzLjE2LjEwMESJiECfQAAAAAAAFlSua9euAQAAAAAAAE7XgQFzxYiixS+BxR0k+pyBACK1nIN1bmSIgQCGhVZfVlA4g4EBI+ODhDuaygDgkLCBELqBEJqBAlWwhFW5gQFV7oEA7AEAAAAAAAACAAASVMNn/HNzoGPAgGfImkWjh0VOQ09ERVJEh41MYXZmNjMuMTYuMTAwc3PWY8CLY8WIosUvgcUdJPpnyKFFo4dFTkNPREVSRIeUTGF2YzYzLjI0LjEwMCBsaWJ2cHhnyKFFo4hEVVJBVElPTkSHkzAwOjAwOjAyLjAwMDAwMDAwMAAfQ7Z1w+eBAKOjgQAAgBACAJ0BKhAAEAAARwiFhYiZhIgCAgAMDWAA/v+rUICjmYED6ACxAQABEBAAGAAwP/QMAAAA/v+rUIAcU7trkbuPs4EAt4r3gQHxggG18IED";
  const MP4 = "data:video/mp4;base64,AAAAIGZ0eXBpc29tAAACAGlzb21pc28yYXZjMW1wNDEAAAMrbW9vdgAAAGxtdmhkAAAAAAAAAAAAAAAAAAAD6AAAB9AAAQAAAQAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAAABAAAAAAAAAAAAAAAAAABAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAgAAAlV0cmFrAAAAXHRraGQAAAADAAAAAAAAAAAAAAABAAAAAAAAB9AAAAAAAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAAABAAAAAAAAAAAAAAAAAABAAAAAABAAAAAQAAAAAAAkZWR0cwAAABxlbHN0AAAAAAAAAAEAAAfQAAAAAAABAAAAAAHNbWRpYQAAACBtZGhkAAAAAAAAAAAAAAAAAABAAAAAgABVxAAAAAAALWhkbHIAAAAAAAAAAHZpZGUAAAAAAAAAAAAAAABWaWRlb0hhbmRsZXIAAAABeG1pbmYAAAAUdm1oZAAAAAEAAAAAAAAAAAAAACRkaW5mAAAAHGRyZWYAAAAAAAAAAQAAAAx1cmwgAAAAAQAAAThzdGJsAAAAuHN0c2QAAAAAAAAAAQAAAKhhdmMxAAAAAAAAAAEAAAAAAAAAAAAAAAAAAAAAABAAEABIAAAASAAAAAAAAAABFUxhdmM2My4yNC4xMDAgbGlieDI2NAAAAAAAAAAAAAAAGP//AAAALmF2Y0MBQsAe/+EAFmdCwB7ZHsBEAAADAAQAAAMACDxYuSABAAVoy4PEyAAAABBwYXNwAAAAAQAAAAEAAAAUYnRydAAAAAAAAApQAAAAAAAAABhzdHRzAAAAAAAAAAEAAAACAABAAAAAABRzdHNzAAAAAAAAAAEAAAABAAAAHHN0c2MAAAAAAAAAAQAAAAEAAAACAAAAAQAAABxzdHN6AAAAAAAAAAAAAAACAAACiQAAAAsAAAAUc3RjbwAAAAAAAAABAAADWwAAAGJ1ZHRhAAAAWm1ldGEAAAAAAAAAIWhkbHIAAAAAAAAAAG1kaXJhcHBsAAAAAAAAAAAAAAAALWlsc3QAAAAlqXRvbwAAAB1kYXRhAAAAAQAAAABMYXZmNjMuMTYuMTAwAAAACGZyZWUAAAKcbWRhdAAAAnIGBf//btxF6b3m2Ui3lizYINkj7u94MjY0IC0gY29yZSAxNjUgcjMyMjIgYjM1NjA1YSAtIEguMjY0L01QRUctNCBBVkMgY29kZWMgLSBDb3B5bGVmdCAyMDAzLTIwMjUgLSBodHRwOi8vd3d3LnZpZGVvbGFuLm9yZy94MjY0Lmh0bWwgLSBvcHRpb25zOiBjYWJhYz0wIHJlZj0zIGRlYmxvY2s9MTotMzotMyBhbmFseXNlPTB4MToweDExMSBtZT1oZXggc3VibWU9NyBwc3k9MSBwc3lfcmQ9Mi4wMDowLjcwIG1peGVkX3JlZj0xIG1lX3JhbmdlPTE2IGNocm9tYV9tZT0xIHRyZWxsaXM9MSA4eDhkY3Q9MCBjcW09MCBkZWFkem9uZT0yMSwxMSBmYXN0X3Bza2lwPTEgY2hyb21hX3FwX29mZnNldD0tNCB0aHJlYWRzPTEgbG9va2FoZWFkX3RocmVhZHM9MSBzbGljZWRfdGhyZWFkcz0wIG5yPTAgZGVjaW1hdGU9MSBpbnRlcmxhY2VkPTAgYmx1cmF5X2NvbXBhdD0wIGNvbnN0cmFpbmVkX2ludHJhPTAgYmZyYW1lcz0wIHdlaWdodHA9MCBrZXlpbnQ9MjUwIGtleWludF9taW49MSBzY2VuZWN1dD00MCBpbnRyYV9yZWZyZXNoPTAgcmNfbG9va2FoZWFkPTQwIHJjPWNyZiBtYnRyZWU9MSBjcmY9MjMuMCBxY29tcD0wLjYwIHFwbWluPTAgcXBtYXg9NjkgcXBzdGVwPTQgaXBfcmF0aW89MS40MCBhcT0xOjEuMjAAgAAAAA9liIQF85///w9FAAFXn4AAAAAHQZo4C+c6gA==";
  const box = document.getElementById("keep-awake");
  const label = document.getElementById("keep-awake-label");
  if (!box || !label) return;
  const touch = matchMedia("(hover: none) and (pointer: coarse)").matches;
  label.hidden = !touch;
  if (!touch) return;

  let lock = null;   // the browser's wake lock, when it offers one
  let video = null;  // else the silent video
  const want = () => box.checked;
  const save = () => { try { localStorage.setItem(KEY, want() ? "1" : "0"); } catch { /* no storage */ } };

  function makeVideo() {
    const v = document.createElement("video");
    v.id = "keep-awake-video";
    v.muted = true; v.defaultMuted = true; v.loop = true; v.playsInline = true;
    for (const a of ["muted", "loop", "playsinline", "webkit-playsinline"]) v.setAttribute(a, "");
    v.setAttribute("aria-hidden", "true");
    v.tabIndex = -1;
    // Over the whole window but invisible, behind everything. Chrome's engine
    // (Chrome, Android's WebView and the browsers built on it) keeps the
    // screen on for a muted video only when it covers enough of the window:
    // a 1 px one plays but does not count (seen on a LineageOS tablet in
    // 0.5.1; checked on this PC, where the browser then asks the desktop for
    // a "Video Wake Lock"). The size is measured, not what shows, so it can
    // be fully transparent. Muted, it never takes the sound from other apps.
    v.style.cssText = "position:fixed;inset:0;width:100vw;height:100vh;object-fit:fill;opacity:0;pointer-events:none;z-index:-1";
    for (const [src, type] of [[WEBM, "video/webm"], [MP4, "video/mp4"]]) {
      const s = document.createElement("source");
      s.src = src; s.type = type; v.append(s);
    }
    document.body.append(v);
    return v;
  }

  // Returns whether the screen is now kept on.
  async function hold() {
    if (document.visibilityState !== "visible") return false;
    if ("wakeLock" in navigator && window.isSecureContext) {
      if (lock && !lock.released) return true;
      try {
        lock = await navigator.wakeLock.request("screen");
        lock.addEventListener("release", () => { lock = null; });
        return true;
      } catch { /* refused (battery saver, policy): try the video */ }
    }
    video ??= makeVideo();
    try { await video.play(); return true; } catch { return false; }
  }

  function release() {
    if (lock) { lock.release().catch(() => {}); lock = null; }
    if (video) video.pause();
  }

  let waiting = false; // a touch is needed before the video may play
  function waitForTouch() {
    if (waiting) return;
    waiting = true;
    const go = async () => {
      document.removeEventListener("pointerdown", go, true);
      waiting = false;
      if (want() && !(await hold())) waitForTouch();
    };
    document.addEventListener("pointerdown", go, true);
  }

  async function apply() {
    if (!want()) { release(); return; }
    if (!(await hold())) waitForTouch();
  }

  box.addEventListener("change", () => { save(); apply(); });
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible" && want()) apply();
  });

  let stored = null;
  try { stored = localStorage.getItem(KEY); } catch { /* no storage */ }
  box.checked = stored === "1";
  if (box.checked) apply();

  window.codexAwake = { held: () => !!(lock && !lock.released) || !!(video && !video.paused), video: () => video };
})();
