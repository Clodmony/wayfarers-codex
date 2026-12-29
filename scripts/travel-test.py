"""Travel to a grace from the page, against a running test game (stage 55).

    python3 -I scripts/travel-test.py <port> <run folder> <DLL log>

Called by `TRAVEL=1 scripts/run-test.sh` after the self-test, with the
character standing in the world. Asks the server as the page does
(`/api/travel`) and prints PASS/FAIL/INFO lines:

- the refusals: an unlit grace, a grace the game does not have, a request
  from another origin, a bad body;
- the setting (`PUT /api/travel`), kept in `config.toml`;
- travel to a lit grace of the test save on the overworld far from the
  character, then to one on another map (underground, the DLC) if the
  save has one lit, then back to the overworld: each time the game must
  show its loading screen and the character must stand at the grace
  (`/api/position` against the grace's place on the map);
- a second request while the first travel is under way is refused;
- from a rest: the character sits down at the Stranded Graveyard's grace
  (the DLL's test step presses the interact key) and travels from there:
  it must arrive standing with the normal HUD (`TRAVEL_SUBMENU=1`: with
  the grace menu's first entry open);
- with the game's map open (the map key): the map is known as such, the
  travel starts from it and nothing of it is left after the arrival;
  with the pause menu open the travel is still refused;
- another map: a grace of the underground and one of the DLC are lit in
  this run's copy of the test save (the DLL's test step sets the flag),
  then travelled to.

TRAVEL_DUNGEON=1 (stage 62): after the first travel only, the grace inside
a small dungeon whose boss is alive (TRAVEL_DUNGEON_GRACE, default
Stormfoot Catacombs 73002) is lit and travelled to from the overworld; the
line "GAME RESULT" says whether the game allowed it. Then the run ends.

Changes only the run's copy of the test save: where the character stands,
and the two graces lit.
"""

import json
import math
import os
import sys
import time
import urllib.error
import urllib.request

port, run, dll_log = int(sys.argv[1]), sys.argv[2], sys.argv[3]
HOST = f"localhost:{port}"
BASE = f"http://127.0.0.1:{port}"
# How near the grace the character must stand after a travel (metres; the
# game's arrival point is a few steps from the grace).
NEAR_M = 40.0
ARRIVE_S = 240


def check(ok, text):
    print(("PASS" if ok else "FAIL") + "  " + text, flush=True)
    return bool(ok)


def info(text):
    print("INFO  " + text, flush=True)


def call(method, path, body=None, origin=None, timeout=10):
    """(status, JSON or None), as the page asks (same origin, JSON)."""
    headers = {"Host": HOST}
    data = None
    if body is not None:
        data = body if isinstance(body, bytes) else json.dumps(body).encode()
        headers["Content-Type"] = "application/json"
        headers["Origin"] = origin or f"http://{HOST}"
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


def wait_for(what, seconds, step=1.0):
    end = time.time() + seconds
    while True:
        v = what()
        if v or time.time() >= end:
            return v
        time.sleep(step)


def position():
    return call("GET", "/api/position")[1] or {}


def standing():
    """The character's place on a map: (map, x, y), outside a dungeon."""
    p = position()
    m = p.get("map") or {}
    if p.get("status") != "tracking" or p.get("settling") or not m.get("live"):
        return None
    return m.get("name"), m.get("x"), m.get("y")


def log_text():
    try:
        return open(dll_log, errors="replace").read()
    except OSError:
        return ""


# --- what the test save has ---------------------------------------------------------

places = wait_for(lambda: (lambda s, b: b if s == 200 and b else None)(*call("GET", "/api/places/list", timeout=30)), 900, 5)
if not places:
    check(False, "the places were not built: no graces to travel to")
    sys.exit()
plist = places if isinstance(places, list) else places.get("places") or places.get("entries") or []
picked = set((call("GET", "/api/items/picked")[1] or {}).get("flags") or [])
graces = [p for p in plist if p.get("kind") == "grace" and p.get("flags")]
lit = [p for p in graces if p["flags"][0] in picked]
unlit = [p for p in graces if p["flags"][0] not in picked]
info(f"{len(graces)} graces in the places, {len(lit)} lit in the test save: "
     + ", ".join(f"{p.get('name')} ({p['map']}, flag {p['flags'][0]})" for p in lit[:12]) + (" ..." if len(lit) > 12 else ""))

view = wait_for(lambda: (lambda v: v if v.get("can") else None)(call("GET", "/api/travel")[1] or {}), 60) or call("GET", "/api/travel")[1] or {}
check(view.get("offered") is True, f"/api/travel: offered {view.get('offered')} (why not: {view.get('why')})")
check(view.get("button") is True, f"/api/travel: the button is shown by default ({view.get('button')})")
check(view.get("can") is True, f"/api/travel: possible now {view.get('can')} ({view.get('code')}: {view.get('reason')})")
for pat in ("travel: the game's travel function", "travel: ", "graces in the game's table", "special effects that forbid travel"):
    line = next((l for l in log_text().splitlines() if pat in l), None)
    if pat != "travel: ":
        info(line.split("] ", 1)[-1] if line else f"(no log line: {pat})")
for line in log_text().splitlines():
    if "travel: the game's text 21100" in line:
        info(line.split("] ", 1)[-1])
if not view.get("offered"):
    sys.exit()

# --- the refusals ---------------------------------------------------------------------

if unlit:
    g = unlit[0]
    s, a = call("POST", "/api/travel", {"grace": g["flags"][0]})
    a = a or {}
    check(s == 409 and a.get("ok") is False and a.get("code") == "not_lit" and a.get("reason") == "This grace is not lit yet",
          f"an unlit grace ({g.get('name')}, flag {g['flags'][0]}): {s} {a.get('code')}: {a.get('reason')}")
else:
    info("no unlit grace in the test save: that refusal is not tried")
# Every grace of the places is one the game's table has, on every map
# (an unlit one is refused as not lit, not as unknown).
from collections import Counter
answers = Counter()
strange = []
for g in unlit:
    s, a = call("POST", "/api/travel", {"grace": g["flags"][0]})
    code = (a or {}).get("code")
    answers[(g["map"], code)] += 1
    if code != "not_lit":
        strange.append(f"{g.get('name')} ({g['map']}, flag {g['flags'][0]}): {s} {code}")
per_map = ", ".join(f"{m} {n}" for (m, c), n in sorted(answers.items()) if c == "not_lit")
check(not strange and len(unlit) > 0, f"all {len(unlit)} unlit graces of the places are known to the game's table and refused as not lit ({per_map})"
      + (": " + "; ".join(strange[:6]) if strange else ""))
s, a = call("POST", "/api/travel", {"grace": 1})
check(s == 404 and (a or {}).get("code") == "unknown_grace", f"a grace the game does not have: {s} {(a or {}).get('code')}: {(a or {}).get('reason')}")
s, a = call("POST", "/api/travel", {"grace": lit[0]["flags"][0] if lit else 1}, origin="http://example.invalid")
check(s == 403, f"a request from another origin: {s}")
s, a = call("POST", "/api/travel", b'{"grace": "x"}')
check(s == 400, f"a bad body: {s}")
s, a = call("POST", "/api/travel", {"grace": 76101, "now": True})
check(s == 400, f"an unknown field: {s}")
s, a = call("DELETE", "/api/travel")
check(s == 405, f"DELETE: {s}")
before = standing()
check(before is not None, f"after the refusals the character still stands in the world ({before})")

# --- the setting ----------------------------------------------------------------------

config = os.path.join(run, "wayfarers_codex", "config.toml")


def config_text():
    try:
        return open(config).read()
    except OSError:
        return ""


s, a = call("PUT", "/api/travel", {"button": False})
off = (a or {}).get("button")
saved = "[travel]" in config_text() and "button = false" in config_text()
s2, a2 = call("PUT", "/api/travel", {"button": True})
check(s == 200 and off is False and saved and s2 == 200 and (a2 or {}).get("button") is True and "button = true" in config_text(),
      f"the setting: hidden ({s}, button {off}, in config.toml {saved}), shown again ({s2}, button {(a2 or {}).get('button')})")

# --- travels ------------------------------------------------------------------------------


def travel(g, label, also_second=False):
    """Travels to the grace `g` and checks the arrival. True if it worked."""
    flag = g["flags"][0]
    was = (call("GET", "/api/traveltest")[1] or {})
    started = time.time()
    s, a = call("POST", "/api/travel", {"grace": flag})
    a = a or {}
    if not check(s == 200 and a.get("ok") is True, f"{label}: travel to {g.get('name')} ({g['map']}, flag {flag}) asked: {s} {a.get('code') or 'ok'} {a.get('reason') or ''}"):
        return False
    if also_second:
        s2, a2 = call("POST", "/api/travel", {"grace": flag})
        a2 = a2 or {}
        check(s2 == 409 and a2.get("code") == "travelling", f"{label}: a second request during the travel: {s2} {a2.get('code')}: {a2.get('reason')}")
    seen = set()

    def arrived():
        r = call("GET", "/api/traveltest")[1] or {}
        seen.add(r.get("state"))
        return r if r.get("grace") == flag and r.get("state") in ("arrived", "not started", "not arrived") else None

    r = wait_for(arrived, ARRIVE_S, 0.5) or (call("GET", "/api/traveltest")[1] or {})
    took = time.time() - started
    # "arrived" is only said after the character left the world (the
    # loading screen) and stood in it again.
    ok = check(r.get("state") == "arrived",
               f"{label}: the game travelled: {r.get('state')} after {r.get('frames')} frames ({took:.0f} s; entity {r.get('entity')}; states seen {sorted(x for x in seen if x)})")
    if not ok:
        return False
    # The position settles a moment after the loading screen.
    at = wait_for(standing, 60, 0.5)
    inner = g.get("inner")
    if at is None:
        p = position()
        ins = p.get("inside") or {}
        if inner and ins:
            d = math.hypot(ins.get("x", 0) - inner[0], ins.get("y", 0) - inner[1])
            return check(d <= NEAR_M, f"{label}: the character is in the dungeon, {d:.0f} m from the grace")
        return check(False, f"{label}: no position after the travel (status {p.get('status')})")
    d = math.hypot(at[1] - g["x"], at[2] - g["y"]) if at[0] == g["map"] else None
    return check(d is not None and d <= NEAR_M,
                 f"{label}: the character stands on the {at[0]} map at {at[1]:.0f}, {at[2]:.0f}: "
                 + (f"{d:.1f} m from the grace ({g['x']:.0f}, {g['y']:.0f})" if d is not None else f"the grace is on the {g['map']} map"))


def far_first(cands, at):
    return sorted(cands, key=lambda p: -math.hypot(p["x"] - at[1], p["y"] - at[2]) if at and p["map"] == at[0] else -1e9)


# Graces that stand on a map themselves (not inside a small dungeon).
open_lit = [p for p in lit if not p.get("dungeon") and not p.get("inner")]
over = [p for p in open_lit if p["map"] == "overworld"]
other = [p for p in open_lit if p["map"] != "overworld"]
here = standing()
if not over:
    check(False, "no lit grace on the overworld in the test save")
    sys.exit()
first = far_first(over, here)[0]
d0 = math.hypot(first["x"] - here[1], first["y"] - here[2]) if here and here[0] == "overworld" else None
info(f"the character stands at {here}; the first travel goes {d0:.0f} m" if d0 is not None else f"the character stands at {here}")
done = travel(first, "overworld", also_second=True)


def dungeon_check():
    """TRAVEL_DUNGEON=1 (stage 62): from the overworld, travel to the grace
    inside a small dungeon whose boss is alive (lit in this run's copy of
    the test save). Records whether the game allows it, then ends the run.
    """
    picked_now = set((call("GET", "/api/items/picked")[1] or {}).get("flags") or [])
    bosses = {p.get("dungeon"): p for p in plist if p.get("kind") == "boss" and p.get("dungeon") and p.get("flags")}
    small = ("m30_", "m31_", "m32_", "m39_")
    cands = [p for p in graces if (p.get("dungeon") or "").startswith(small) and p.get("inner")
             and p["dungeon"] in bosses and bosses[p["dungeon"]]["flags"][0] not in picked_now]
    want = int(os.environ.get("TRAVEL_DUNGEON_GRACE") or 73002)
    g = next((p for p in cands if p["flags"][0] == want), cands[0] if cands else None)
    if g is None:
        check(False, "dungeon: no small-dungeon grace with a living boss in the places")
        return
    boss = bosses[g["dungeon"]]
    info(f"dungeon: {g.get('name')} ({g['dungeon']}, flag {g['flags'][0]}), boss {boss.get('name')} (flag {boss['flags'][0]}) alive")
    if g["flags"][0] not in picked_now:
        command(f"light {g['flags'][0]}")
        lit_now = wait_for(lambda: g["flags"][0] in set((call("GET", "/api/items/picked")[1] or {}).get("flags") or []), 20, 0.5)
        if not check(lit_now, f"dungeon: {g.get('name')} (flag {g['flags'][0]}) lit in the test save's copy"):
            return
    v = call("GET", "/api/travel")[1] or {}
    info(f"dungeon: before, on the {(standing() or ['?'])[0]} map: /api/travel can {v.get('can')} ({v.get('code')})")
    ok = travel(g, "dungeon (boss alive)")
    time.sleep(4)
    v = call("GET", "/api/travel")[1] or {}
    p = position()
    info(f"dungeon: GAME RESULT travel to a small-dungeon grace with its boss alive: {'ALLOWED' if ok else 'REFUSED or failed'}; "
         f"now inside {p.get('inside')}; /api/travel can {v.get('can')} ({v.get('code')}: {v.get('reason')})")
    still = boss["flags"][0] not in set((call("GET", "/api/items/picked")[1] or {}).get("flags") or [])
    check(still, f"dungeon: the boss flag {boss['flags'][0]} is still unset (boss alive)")


if os.environ.get("TRAVEL_DUNGEON") and done:
    CMD = os.path.join(run, "wayfarers_codex_travel_cmd.txt")

    def command(text):
        wait_for(lambda: not os.path.exists(CMD), 5, 0.1)
        with open(CMD + ".new", "w") as f:
            f.write(text + "\n")
        os.replace(CMD + ".new", CMD)
        wait_for(lambda: not os.path.exists(CMD), 5, 0.1)

    dungeon_check()
    log = log_text()
    check("crashed (caught)" not in log and "panic" not in log.lower(), "DLL log: no panic")
    sys.exit()
if done and other:
    travel(other[0], other[0]["map"])
elif done:
    info("no lit grace on the underground or DLC map in the test save: travel to another map is not tried")
if done and len(over) > 1:
    here = standing()
    back = [p for p in far_first(over, here) if p is not first] or over
    travel(back[0], "overworld again")

# --- from a rest at a grace, and to another map --------------------------------------------

CMD = os.path.join(run, "wayfarers_codex_travel_cmd.txt")


def command(text):
    """A command for the DLL's test step (taken within a quarter second)."""
    wait_for(lambda: not os.path.exists(CMD), 5, 0.1)
    with open(CMD + ".new", "w") as f:
        f.write(text + "\n")
    os.replace(CMD + ".new", CMD)
    wait_for(lambda: not os.path.exists(CMD), 5, 0.1)


def shot(name):
    """A picture of the game (run-test.sh takes it): travel_<name>.png."""
    ask = os.path.join(run, "travel-shot.req")
    with open(ask + ".new", "w") as f:
        f.write(f"travel_{name}.png")
    os.replace(ask + ".new", ask)
    wait_for(lambda: not os.path.exists(ask), 8, 0.2)


def seen():
    return (call("GET", "/api/traveltest")[1] or {}).get("seen") or {}


def rest(label):
    """Sits down at the grace the character stands at. True if it sits."""
    for n in range(8):
        if seen().get("resting"):
            break
        command("interact")
        wait_for(lambda: seen().get("resting"), 4, 0.25)
    time.sleep(2)
    s = seen()
    v = call("GET", "/api/travel")[1] or {}
    return check(s.get("resting") is True, f"{label}: the character rests at the grace (HUD state {s.get('hud')}, the game's flags {s.get('lua_flags'):#x}); "
                 f"/api/travel: can {v.get('can')} ({v.get('code')})") and check(v.get("can") is True, f"{label}: travel is possible while resting")


def after(label):
    """After a travel from a rest: standing, the normal HUD, no menu left."""
    time.sleep(6)
    s = seen()
    v = call("GET", "/api/travel")[1] or {}
    check(s.get("resting") is False and s.get("hud") == 3 and v.get("can") is True,
          f"{label}: after the travel the character stands, the normal HUD is back and travel is possible "
          f"(resting {s.get('resting')}, HUD state {s.get('hud')}, flags {s.get('lua_flags'):#x}, can {v.get('can')} {v.get('code')})")


sg = next((p for p in over if p["flags"][0] == 71801), None)
elleh = next((p for p in over if p["flags"][0] == 76100), None)
if done and sg and elleh:
    if (call("GET", "/api/traveltest")[1] or {}).get("grace") != 71801:
        travel(sg, "to the grace to rest at")
    if rest("rest"):
        # TRAVEL_SUBMENU=1: with the grace menu's first entry open.
        if os.environ.get("TRAVEL_SUBMENU"):
            command("interact")
            time.sleep(2.5)
            b = seen()
            info(f"with the grace menu's first entry open: resting {b.get('resting')}, HUD state {b.get('hud')}, a menu window {b.get('popup')}")
        if travel(elleh, "from a rest"):
            after("from a rest")
    # The game's map open (its key M), then the pause menu (Escape).
    time.sleep(3)
    shot("before")
    info(f"map: the game's flag for showing its map: {seen().get('map_allowed')}")

    def open_map(tries):
        """Opens the map; the way (keys, set a flag first) that worked."""
        for name, before, keys in tries:
            for c in before + keys:
                command(c)
                time.sleep(1.5)
            up = wait_for(lambda: seen().get("map"), 6, 0.25)
            time.sleep(2)
            shot("open-" + name)
            info(f"map: way '{name}': {seen()}")
            if up:
                return (name, [], keys)
            # Out of whatever opened instead.
            for _ in range(3):
                if seen().get("hud") == 3:
                    break
                command("escape")
                time.sleep(1.5)
        return None

    # M is the map key of the test save; the flag first if that fails.
    way = open_map([("key", [], ["hold 77 200"]), ("flag", ["light 62000", "light 62001"], ["hold 77 200"])])
    opened = way is not None
    s, v = seen(), call("GET", "/api/travel")[1] or {}
    check(bool(opened) and s.get("map") is True and s.get("hud") != 3, f"map: the game's map is open (map {s.get('map')}, HUD state {s.get('hud')}, a menu window {s.get('popup')})")
    check(opened and v.get("can") is True, f"map: travel is possible with the map open (can {v.get('can')} {v.get('code')})")
    if opened:
        command("escape")
        closed = wait_for(lambda: seen().get("map") is False and seen().get("hud") == 3, 10, 0.25)
        check(closed, f"map: closed by hand it counts as closed (map {seen().get('map')}, HUD state {seen().get('hud')})")
        time.sleep(1)
        check(open_map([way]), "map: opened a second time")
        if travel(sg, "from the open map"):
            after("from the open map")
            shot("after")
            check(seen().get("map") is False, f"from the open map: no map is left (map {seen().get('map')})")
    command("escape")
    wait_for(lambda: seen().get("hud") != 3, 10, 0.25)
    time.sleep(1)
    s, v = seen(), call("GET", "/api/travel")[1] or {}
    r, a = call("POST", "/api/travel", {"grace": 76100})
    check(s.get("map") is False and s.get("hud") != 3 and v.get("code") == "menu" and r == 409 and (a or {}).get("code") == "menu",
          f"pause menu: no map (map {s.get('map')}, HUD state {s.get('hud')}), travel refused: {r} {(a or {}).get('code')}")
    command("escape")
    back = wait_for(lambda: seen().get("hud") == 3 and (call("GET", "/api/travel")[1] or {}).get("can"), 10, 0.5)
    check(back, f"pause menu closed: travel is possible again (HUD state {seen().get('hud')})")
    # Another map: an unlit grace there is lit in this run's copy of the
    # test save only.
    for m in ("underground", "dlc"):
        cands = [p for p in unlit if p["map"] == m and not p.get("dungeon") and not p.get("inner")]
        if not cands:
            info(f"no open grace on the {m} map in the places")
            continue
        g = cands[0]
        command(f"light {g['flags'][0]}")
        lit_now = wait_for(lambda: g["flags"][0] in set((call("GET", "/api/items/picked")[1] or {}).get("flags") or []), 20, 0.5)
        check(lit_now, f"{m}: {g.get('name')} (flag {g['flags'][0]}) lit in the test save's copy")
        if lit_now:
            travel(g, m)
else:
    info("the rest and other-map travels need the Stranded Graveyard and the Church of Elleh lit")

log = log_text()
check("crashed (caught)" not in log and "panic" not in log.lower(), "DLL log: no panic")
v = call("GET", "/api/travel")[1] or {}
info(f"/api/travel at the end: can {v.get('can')} ({v.get('code')}: {v.get('reason')})")
