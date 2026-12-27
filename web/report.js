// Wayfarer’s Codex page: "Report a problem", under the route. The server
// makes the text (GET /api/report) when the dialog opens, so it tells of
// the moment the player saw the problem, and saves it as a file (POST).
// Nothing is sent from here: the link opens the project's form with the
// version and the place filled in, and the player attaches the file.
//
// Uses `$` from app.js, `api` from plan.js.
"use strict";

(() => {
  const FORM = "https://github.com/Clodmony/wayfarers-codex/issues/new";
  const box = $("report");
  let made = null;

  // Only on the PC the game runs on: the log is there.
  fetch("/api/session", { cache: "no-store" }).then((r) => r.json())
    .then((s) => { $("report-open").hidden = !s.local; }).catch(() => {});

  function say(text, bad = false) {
    const p = $("report-state");
    p.textContent = text;
    p.className = bad ? "bad" : "";
    p.hidden = !text;
  }

  $("report-open").addEventListener("click", async () => {
    made = null;
    say("");
    $("report-text").textContent = "";
    $("report-form").hidden = true;
    $("report-save").disabled = true;
    box.showModal();
    try {
      made = await api("GET", "/api/report");
      $("report-text").textContent = made.text;
      $("report-save").disabled = false;
      $("report-save").focus();
    } catch (e) {
      say(`The report could not be made: ${e.message}`, true);
    }
  });

  $("report-save").addEventListener("click", async () => {
    if (!made) return;
    $("report-save").disabled = true;
    try {
      const { file } = await api("POST", "/api/report", { note: $("report-note").value });
      say(`Saved: ${file}`);
      const q = new URLSearchParams({ template: "bug_report.yml", version: made.version, where: made.place });
      const note = $("report-note").value.trim();
      if (note) q.set("what", note.slice(0, 1500));
      $("report-form").href = `${FORM}?${q}`;
      $("report-form").hidden = false;
      $("report-form").focus();
      $("report-note").value = "";
    } catch (e) {
      say(e.message, true);
    }
    $("report-save").disabled = false;
  });
})();
