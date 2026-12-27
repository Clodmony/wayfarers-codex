"""The death inside a dungeon, against a running test game (stage 50c).

    python3 -I scripts/death-in.py setup <port> <run folder> <DLL log> <grace flag> <x> <y> <h> [dungeon] [warp=<grace row>]
    python3 -I scripts/death-in.py check <port> <run folder> <DLL log> <grace flag> <x> <y> <h> [dungeon] [warp=<grace row>]

Called by `DEATH=1 DEATH_IN="<grace flag> <x> <y> <h> [dungeon]"
scripts/run-test.sh` after the self-test (the DLL's death test waits for
the go). Prints PASS/FAIL/INFO lines.

- setup: lights the grace in the run's copy of the test save (the travel
  test's `light` command), travels there from the page's API (the game's
  own travel, so the respawn is there), with warp=<row> then the debug
  warp to that grace (inside a dungeon; no rest, the respawn stays), then
  writes the go file with the
  overworld map point (pixels and height; inside a small dungeon its real
  place) where the DLL puts the character and lets it die.
- check (after the respawn, the bloodstain being the route's next
  waypoint): the bloodstain is the point, on its floor; the character
  stands at the grace again; the walking path from there leads to the
  bloodstain and ends on its floor (inside a small dungeon: through its
  mouth, or within it); the in-game guide's target is it; with a small
  dungeon's id, the page shows that dungeon's plan, on the player's floor.

Changes only the run's copy of the test save: the grace lit, where the
character stands, its death.
"""

import json
import math
import os
import subprocess
import sys
import time
import urllib.error
import urllib.request

mode, port, run, dll_log = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4]
flag = int(sys.argv[5])
point = [float(v) for v in sys.argv[6:9]]
rest = sys.argv[9:]
dungeon = next((w for w in rest if not w.startswith("warp=")), None)
# warp=<grace row>: after the travel to the respawn's grace, the debug warp
# to this grace (inside the dungeon); it rests nowhere, so the respawn
# stays at the grace travelled to (the respawn-outside case).
warp = next((int(w[5:]) for w in rest if w.startswith("warp=")), None)
HOST = f"localhost:{port}"
BASE = f"http://127.0.0.1:{port}"
CMD = os.path.join(run, "wayfarers_codex_travel_cmd.txt")
GO = os.path.join(run, "wayfarers_codex_death.go")
# How near the grace the respawn must be, and the bloodstain the point
# (metres across; and of height for "its floor").
NEAR_GRACE_M = 40.0
NEAR_POINT_M = 6.0
FLOOR_M = 4.0


def check(ok, text):
    print(("PASS" if ok else "FAIL") + "  " + text, flush=True)
    return bool(ok)


def info(text):
    print("INFO  " + text, flush=True)


def call(method, path, body=None, timeout=10):
    """(status, JSON or None), as the page asks (same origin, JSON)."""
    headers = {"Host": HOST}
    data = None
    if body is not None:
        data = json.dumps(body).encode()
        headers["Content-Type"] = "application/json"
        headers["Origin"] = f"http://{HOST}"
    req = urllib.request.Request(BASE + path, data=data, method=method, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            status, raw = r.status, r.read()
    except urllib.error.HTTPError as e:
        status, raw = e.code, e.read()
    except Exception as e:  # the server is gone, a timeout
        return 0, {"error": str(e)}
    try:
        return status, json.loads(raw)
    except Exception:
        return status, None


def get(path):
    return call("GET", path)[1] or {}


def wait_for(what, seconds, step=1.0):
    end = time.time() + seconds
    while True:
        v = what()
        if v or time.time() >= end:
            return v
        time.sleep(step)


def command(text):
    """A command for the DLL's travel test step (taken within a quarter second)."""
    wait_for(lambda: not os.path.exists(CMD), 5, 0.1)
    with open(CMD + ".new", "w") as f:
        f.write(text + "\n")
    os.replace(CMD + ".new", CMD)
    wait_for(lambda: not os.path.exists(CMD), 5, 0.1)


def the_grace():
    places = wait_for(lambda: (lambda s, b: b if s == 200 and b else None)(*call("GET", "/api/places/list", timeout=30)), 900, 5)
    plist = places if isinstance(places, list) else (places or {}).get("places") or []
    return next((p for p in plist if p.get("kind") == "grace" and flag in (p.get("flags") or [])), None)


def setup():
    g = the_grace()
    if not check(g is not None, f"the grace with flag {flag} is in the places"):
        return
    info(f"respawn at {g.get('name')} ({g['map']} {g['x']:.0f}, {g['y']:.0f}"
         + (f", inside {g.get('dungeon')} at {g['inner']}" if g.get("inner") else "") + f"); the death at {point}"
         + (f" in {dungeon}" if dungeon else ""))
    picked = lambda: flag in set(get("/api/items/picked").get("flags") or [])
    if not picked():
        command(f"light {flag}")
    check(wait_for(picked, 20, 0.5), f"{g.get('name')} lit in the test save's copy")
    view = wait_for(lambda: (lambda v: v if v.get("can") else None)(get("/api/travel")), 120) or get("/api/travel")
    check(view.get("can") is True, f"/api/travel: possible ({view.get('code')}: {view.get('reason')})")
    s, a = call("POST", "/api/travel", {"grace": flag})
    a = a or {}
    if not check(s == 200 and a.get("ok") is True, f"travel to {g.get('name')} asked: {s} {a.get('code') or 'ok'} {a.get('reason') or ''}"):
        return
    r = wait_for(lambda: (lambda r: r if r.get("grace") == flag and r.get("state") in ("arrived", "not started", "not arrived") else None)(get("/api/traveltest")), 240, 0.5) or {}
    check(r.get("state") == "arrived", f"the game travelled to {g.get('name')}: {r.get('state')} after {r.get('frames')} frames")
    # The position settles a moment after the loading screen.
    wait_for(lambda: get("/api/position").get("status") == "tracking", 60, 0.5)
    time.sleep(5)
    if warp is not None:
        command(f"warp {warp}")
        info(f"debug warp to the grace row {warp} asked (no rest: the respawn stays)")

        def inside():
            p = get("/api/position")
            block = str(p.get("block") or "")
            return p if p.get("status") == "tracking" and not p.get("settling") and (dungeon is None or block.startswith(dungeon)) else None
        time.sleep(3)
        p = wait_for(inside, 120, 0.5) or get("/api/position")
        check(dungeon is None or str(p.get("block") or "").startswith(dungeon),
              f"the warp landed in {dungeon}: block {p.get('block')}, status {p.get('status')}")
        time.sleep(5)
    with open(GO + ".new", "w") as f:
        f.write(" ".join(f"{v:.2f}" for v in point) + "\n")
    os.replace(GO + ".new", GO)
    info("go written: the character is put on the point and dies there")


def end_of(path):
    """The path's last point (pixel x, y, height), on its last part."""
    if path.get("parts"):
        pts = path["parts"][-1]["points"]
    else:
        pts = path.get("points") or []
    return pts[-1] if pts else None


PLAN_PROBE = """JSON.stringify((() => { const D = window.codexDungeon, s = D && D.shown();
  const at = D ? D.playerAt() : null;
  return { t: Date.now(), shown: s ? { id: s.id, floor: s.floor, floors: s.plan.floors.length } : null,
    at: at ? { floor: at.floor, h: at.h } : null,
    stain: s ? D.floorAt(s.plan, %f, %f, %f) : null }; })())"""


def page_plan(death):
    """The page's plan, watched for a while in a headless browser."""
    browser = next((b for b in (os.environ.get("PAGE_BROWSER"), "brave", "brave-browser", "chromium") if b and subprocess.run(["sh", "-c", f"command -v {b}"], capture_output=True).returncode == 0), None)
    if browser is None:
        info("no headless browser here: the page's plan not looked at")
        return
    out = os.path.join(run, "death_in_plan.png")
    env = dict(os.environ, PAGE_SHOT_PROBE=PLAN_PROBE % (death["x"], death["y"], death.get("h") or 0.0), PAGE_SHOT_PROBE_S="20")
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    subprocess.run(["node", os.path.join(root, "scripts", "page-shot.mjs"), browser, os.path.join(run, "brave-death-in"),
                    f"http://localhost:{port}/?zoom=1", out, "4000"], env=env, capture_output=True, timeout=120)
    try:
        lines = [json.loads(json.loads(l)) if l.strip().startswith('"') else json.loads(l) for l in open(out + ".probe.jsonl")]
    except (OSError, ValueError):
        lines = []
    last = next((l for l in reversed(lines) if l.get("shown")), lines[-1] if lines else {})
    shown, at = last.get("shown") or {}, last.get("at") or {}
    check(shown.get("id") == dungeon,
          f"the page shows {dungeon}'s plan: {shown.get('id')} (floor {shown.get('floor')} of {shown.get('floors')}; the player's {at.get('floor')}, the bloodstain's {last.get('stain')})")
    if at:
        check(shown.get("floor") == at.get("floor"), f"the plan is on the player's floor ({shown.get('floor')}, the player's {at.get('floor')})")


def checks():
    g = the_grace() or {}
    data = get("/api/data")
    r = next((r for r in data.get("routes") or [] if r["id"] == "death-check"), None) or {}
    death = next((w for w in r.get("waypoints") or [] if w.get("death")), None)
    if not check(death is not None, "the route holds the death waypoint"):
        return
    off = math.hypot(death["x"] - point[0], death["y"] - point[1])
    dh = (death.get("h") if death.get("h") is not None else float("nan")) - point[2]
    check(off <= NEAR_POINT_M and abs(dh) <= FLOOR_M,
          f"the bloodstain is the point: {off:.1f} m off, {dh:+.1f} m of height ({death['map']} {death['x']:.1f}, {death['y']:.1f}, height {death.get('h')}"
          + (f", in {death.get('dungeon')}" if death.get("dungeon") else "") + ")")
    if dungeon:
        check(death.get("dungeon") == dungeon, f"the death waypoint is in {dungeon}: {death.get('dungeon')}")
    # The respawn: at the grace travelled to.
    p = wait_for(lambda: (lambda p: p if p.get("status") == "tracking" and not p.get("settling") else None)(get("/api/position")), 90, 1) or get("/api/position")
    m, ins = p.get("map") or {}, p.get("inside") or {}
    if g.get("inner") and ins:
        d = math.hypot(ins.get("x", 0) - g["inner"][0], ins.get("y", 0) - g["inner"][1])
        where = f"inside, {d:.0f} m from {g.get('name')}"
    elif m:
        d = math.hypot(m.get("x", 0) - g.get("x", 0), m.get("y", 0) - g.get("y", 0))
        where = f"on the {m.get('name')} map at {m.get('x', 0):.0f}, {m.get('y', 0):.0f}, {d:.0f} m from {g.get('name')}"
    else:
        d, where = None, f"nowhere known (status {p.get('status')})"
    check(d is not None and d <= NEAR_GRACE_M, f"the respawn is at the grace: {where}")
    # The walking path to the bloodstain.
    pv = wait_for(lambda: (lambda v: v if (v.get("path") or {}).get("target", {}).get("waypoint") == death["id"] else None)(get("/api/path")), 90, 1) or get("/api/path")
    path = pv.get("path") or {}
    end = end_of(path)
    via = [v.get("kind") for v in path.get("via") or []]
    length = sum(x.get("length_m", 0) for x in path.get("parts") or []) or None
    info(f"path: found {path.get('found')}, reason {path.get('reason')}, {len(path.get('points') or [])} points"
         + (f", {len(path['parts'])} parts via {via}" if path.get("parts") else "")
         + (f", {length:.0f} m" if length else "") + f", ends at {end}, ends off {path.get('ends_off_m')}, entrance {path.get('entrance')}")
    check(path.get("found") is True and path.get("reason") is None, "the walking path to the bloodstain is found")
    check(path.get("entrance") is None, "it leads to the bloodstain itself, not to a dungeon's entrance")
    if end:
        e_off = math.hypot(end[0] - death["x"], end[1] - death["y"])
        e_dh = end[2] - (death.get("h") or 0.0) if len(end) > 2 else float("nan")
        check(e_off <= NEAR_POINT_M and abs(e_dh) <= FLOOR_M and path.get("ends_off_m") is None,
              f"it ends at the bloodstain, on its floor ({e_off:.1f} m off, {e_dh:+.1f} m of height)")
    else:
        check(False, "the path has no points")
    t = get("/api/guide").get("target") or {}
    check(t.get("waypoint") == death["id"], f"the in-game guide's target is the bloodstain ({t.get('name')!r}, {t.get('distance_m')} m)")
    if dungeon and warp is None:
        page_plan(death)
    elif dungeon:
        # The respawn is outside: the path goes in by the dungeon's mouth
        # (its mark on the map, where the grace's outer place is).
        places = call("GET", "/api/places/list", timeout=30)[1] or []
        plist = places if isinstance(places, list) else places.get("places") or []
        mark = next((p for p in plist if p.get("dungeon") == dungeon and p.get("kind") != "grace"), None)
        pts = [q for part in (path.get("parts") or [{"points": path.get("points") or []}]) for q in part["points"]]
        if mark and pts:
            d = min(math.hypot(q[0] - mark["x"], q[1] - mark["y"]) for q in pts)
            check(d <= 20.0, f"the path passes the entrance of {mark.get('name')} ({d:.1f} m from its mark)")
        else:
            check(False, f"no mark of {dungeon} in the places, or no path points")


if mode == "setup":
    setup()
else:
    checks()
