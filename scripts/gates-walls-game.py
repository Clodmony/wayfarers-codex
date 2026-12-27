#!/usr/bin/env python3
"""The item gates, the open-world walls and the drop stops in one game (stage 73).

    gates-walls-game.py <port> <run folder>

Started by run-test.sh with WALK=1 GUIDE=1 and a line `script
gates-walls-game.py` in GUIDE_SPIKES; `gates-walls-game.py --spikes` prints
those lines. The DLL's `lift` phases put the character on a map point and set
a flag off, then on (600 frames each); in each phase this script follows a
route of its own there, records what the server says (gates-trace.jsonl),
takes game pictures (gates_*.png) and prints PASS, FAIL, INFO and NOT SHOWN
lines. In the pause phases it travels to the next place (the grace lit in the
save's copy, the game's own travel: the debug warp lands only in some blocks
and not at the grace). A point is judged only when the character stands on its
spot. Ends with the phases, after CAP_S, or when the manor cannot be reached.
"""
import json
import math
import os
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request

UP, LOW = (2022.5, 3757, 406.5), (1995, 3800, 353)
UP_BANK, LOW_BANK = (2012, 3771.25, 406.75), (2003.25, 3786.5, 357.75)
SHAFT = (2008.6, 3777.6)
LIFT, SWORD_DOOR, LORETTA, TOWER = 1035500510, 1035500560, 1035500800, 1034500739
DOOR_OUT, SWORD = (1948, 3755.75, 316.75), (1958.1, 3755.4, 317.8)
HAND, JAR = (1925.6, 3755, 327.7), (1946.4, 3694.9, 365.4)
WALLS = [((2014.25, 3653.75, 408), (2019.75, 3645, 407.75)), ((2010.75, 3646, 414.5), (2010.5, 3641, 414.5))]
# (A stop is reached at 5 m, the least a route takes: this one lies further.)
BEHIND_2 = (2010.4, 3639, 414.5)
CRYSTAL, EGG, EGG_END = (1815, 3731, 357.5), (1846.6, 3784, 344.6), (1839, 3752.75, 349)
CROWN = ((1779, 4967.75, 431.5), (1770.5, 4965, 426.25))
MORNE = [((4060.5, 8587, 14.25), (4054, 8589, 14.5)), ((4009.25, 8689.25, 109.75), (4012.25, 8674.25, 109.75))]
GROUNDS, FROZEN, TOWER_CHEST = (1888.1, 3611.5, 430.9), (2018.5, 3606.5, 407.7), (1731.7, 3802.5, 438.9)
# The places: the grace's row, its lit flag, and where a travel there arrives.
MORNE_LIFT, MANOR, MOONGAZING, ROAD = (61433100, 76158, (4072.4, 8578.9, 14.3)), (62355000, 76230, (2022.2, 3755.3, 406.4)), \
    (62355002, 76232, (1888.1, 3611.5, 430.9)), (62344900, 76213, (1716.1, 4036.6, 272.9))
RIDES = ["walk road%d grace %g %g 25 900 day h=%g speed=30" % (n, *(UP_BANK if n % 2 else UP)) for n in (1, 2, 3, 4)]
# What the run does, the surest first. A tuple of a label, a flag (0: none), from and to is a
# `lift` phase; ("go", place, back) travels there by the game's own travel in a pause (back: the
# debug warp's row if the travel is refused), ("else", place, back) is that warp alone, only if the
# travel before did not land.
# Then the rides along the way, over at once for a character already there.
PLAN = [
    "time 12 hold",
    ("free_crown", 0, *CROWN),
    ("go", MORNE_LIFT, 61433100),
    ("free_m1", 0, *MORNE[0]), ("free_m2", 0, *MORNE[1]),
    ("go", MANOR, None), ("else", ROAD, 62344900), *RIDES,
    ("down_near", LIFT, UP_BANK, LOW), ("up_near", LIFT, LOW_BANK, UP),
    ("sword", SWORD_DOOR, DOOR_OUT, SWORD),
    ("free_hand_way", 0, DOOR_OUT, HAND), ("free_hand_look", 0, (1935, 3756, 316.75), HAND),
    ("seal_a", LORETTA, UP, TOWER_CHEST), ("seal_b", TOWER, UP, TOWER_CHEST),
    ("free_jar_look", 0, (1940.5, 3692.25, 365.5), JAR),
    ("go", MOONGAZING, None),
    ("free_grounds", 0, GROUNDS, FROZEN), ("free_stop1", 0, *WALLS[0]), ("free_stop2", 0, *WALLS[1]),
    ("free_egg", 0, CRYSTAL, EGG),
    ("free_jar_way", 0, (1923.75, 3692.5, 365), JAR),
]
IN_MANOR = PLAN.index(("go", MANOR, None))
MANOR_AT, MANOR_FAR, ROAD_FAR = (1920, 3700), 300, 800  # metres from its middle: in it, on the way to it
MANOR_S = 180  # no longer than this to get there
LATE = 1155  # the last look of a lift phase: the report comes every 15 frames, the phase ends at 1200
SPEED = float(os.environ.get("GAME_SPEED", 1))  # a dry run's, faster than the game
CAP_S = float(os.environ.get("CAP_S", 900))


def phases():
    """The plan with the DLL's line and its name for each phase."""
    out, count = [], {"pause": 0, "time": 0}
    for p in PLAN:
        line = p if isinstance(p, str) else "pause" if p[0] == "go" else "time 12 hold" if p[0] == "else" else \
            "lift %s 0 %s %s" % (p[0], p[1], " ".join("%g" % v for q in p[2:] for v in q))
        w = line.split()
        if w[0] in count:
            count[w[0]] += 1
            name = f"pause{count['pause']}" if w[0] == "pause" else f"time{count['time']}_{w[1]}_{w[2]}"
        else:
            name = f"{w[0]}_{w[1]}"
        out.append((name, line, p))
    return out


def spikes():
    return "\n".join(["script gates-walls-game.py", "health"] + [line for _, line, _ in phases()])


if sys.argv[1:] == ["--spikes"]:
    print(spikes())
    sys.exit()

PORT, RUN = int(sys.argv[1]), sys.argv[2]
BASE = f"http://127.0.0.1:{PORT}"
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LOG, CMD = f"{RUN}/wayfarers_codex.log", f"{RUN}/wayfarers_codex_travel_cmd.txt"
STARTED = time.time()


def call(path, body=None):
    data = None if body is None else json.dumps(body).encode()
    q = urllib.request.Request(BASE + path, data, {"Content-Type": "application/json", "Origin": BASE})
    with urllib.request.urlopen(q, timeout=20) as r:
        text = r.read()
    return json.loads(text) if text else None


def get(path):
    try:
        return call(path) or {}
    except (OSError, ValueError):
        return {}


spot = None  # where the character has to stand for a verdict


def say(ok, text):
    if ok in (True, False) and spot and not on_spot():
        ok, text = "?", f"{text} (the character had left {spot}: at {now.at})"
    print({True: "PASS", False: "FAIL", None: "INFO", "?": "NOT SHOWN"}[ok] + "  " + text, flush=True)


def flat(a, b):
    return math.hypot(a[0] - b[0], a[1] - b[1])


def off_line(p, a, b):
    """Metres from the point p to the straight line a-b."""
    d = [b[i] - a[i] for i in range(3)]
    n = sum(v * v for v in d)
    t = 0 if n == 0 else max(0, min(1, sum((p[i] - a[i]) * d[i] for i in range(3)) / n))
    return math.dist(p, [a[i] + t * d[i] for i in range(3)])


def through(points, wall):
    mid = [(wall[0][i] + wall[1][i]) / 2 for i in range(3)]
    return any(off_line(mid, a, b) < 1.5 for a, b in zip(points, points[1:]))


def command(text):
    """For the DLL's travel test step (read four times a second)."""
    with open(CMD + ".new", "w") as f:
        f.write(text + "\n")
    os.replace(CMD + ".new", CMD)


def face(a, b):
    command("face %d" % (round(math.degrees(math.atan2(b[0] - a[0], a[1] - b[1]))) % 360))


# --- pictures -----------------------------------------------------------------------------

display = None
shooting = threading.Lock()


def find_display():
    """The Wayland display of our own gamescope, from its children."""
    kids, todo = {}, [os.environ.get("GS_PID", "")]
    for p in filter(str.isdigit, os.listdir("/proc")):
        try:
            kids.setdefault(open(f"/proc/{p}/stat").read().rsplit(")", 1)[1].split()[1], []).append(p)
        except OSError:
            pass
    while todo:
        for p in kids.get(todo.pop(), []):
            todo.append(p)
            try:
                env = open(f"/proc/{p}/environ", "rb").read().split(b"\0")
            except OSError:
                continue
            for v in env:
                if v.startswith(b"GAMESCOPE_WAYLAND_DISPLAY="):
                    return v.split(b"=", 1)[1].decode()
    return None


def shot(name):
    def take():
        global display
        with shooting:
            display = display or find_display()
            if not display:
                return
            out = f"{RUN}/gates_{name}.png"
            env = {**os.environ, "GAMESCOPE_WAYLAND_DISPLAY": display}
            try:
                subprocess.run(["gamescopectl", "screenshot", out], env=env, capture_output=True, timeout=10)
            except (OSError, subprocess.TimeoutExpired):
                return
            for _ in range(20):
                if os.path.exists(out) and os.path.getsize(out):
                    return
                time.sleep(0.25)
    threading.Thread(target=take, daemon=True).start()


pages, opened = {}, []


def page(name):
    """The page's own picture and text; closed again within seconds."""
    def take():
        try:
            subprocess.run(["node", f"{ROOT}/scripts/page-shot.mjs", os.environ.get("PAGE_BROWSER") or "brave", f"{os.path.dirname(os.path.abspath(RUN))}/brave-profile-gates", f"http://localhost:{PORT}/?zoom=1",
                            f"{RUN}/page-gates-{name}.png", "3000", f"{RUN}/page-gates-{name}.txt"], capture_output=True, timeout=45)
        except (OSError, subprocess.TimeoutExpired):
            pass
        pages[name] = time.time()
    opened.append(name)
    threading.Thread(target=take, daemon=True).start()


def page_text(name):
    try:
        return open(f"{RUN}/page-gates-{name}.txt").read()
    except OSError:
        return ""


# --- what the game and the server say now ---------------------------------------------------

class Now:
    phase, frames, report = "", 0, {}
    at, target, way, gates = None, {}, {}, {}
    banners, seen, status = [], [], ""


now, trace = Now(), open(f"{RUN}/gates-trace.jsonl", "w")
log_at = 0


def tick():
    """One look at everything; the banner's lines come from the DLL log."""
    global log_at
    r = get("/api/guidetest")
    phase = r.get("phase") or ""
    if phase != now.phase:
        now.seen, now.banners = [], []
    now.phase, now.frames, now.report = phase, r.get("frames") or 0, r
    p = get("/api/position")
    m = p.get("map") or {}
    now.status = p.get("status") or ""
    ok = now.status == "tracking" and not p.get("settling") and m.get("name") == "overworld"
    now.at = (m["x"], m["y"], (p.get("global") or {}).get("y") or 0) if ok else None
    now.way = get("/api/path").get("path") or {}
    now.target = get("/api/guide").get("target") or {}
    try:
        with open(LOG, errors="replace") as f:
            f.seek(log_at)
            new = f.read()
            log_at = f.tell()
    except OSError:
        new = ""
    for line in new.splitlines():
        if "guide notice: queued" in line:
            now.banners.append(line.split(") ", 1)[-1])
            shot(f"{phase}_banner{len(now.banners)}")
    line = {"t": round(time.time() - STARTED, 2), "phase": phase, "f": now.frames, "at": now.at, "route": (now.way.get("target") or {}).get("route"),
            "seq": now.way.get("seq"), "last": (now.way.get("points") or [None])[-1], "found": now.way.get("found"), "m": now.way.get("length_m"),
            "short": now.way.get("ends_short"), "no_way_in": now.way.get("no_way_in"), "look": now.target.get("look"),
            "gate": (now.target.get("gate") or {}).get("says"), "cue": now.target.get("hand_lift"), "guide_last": (now.target.get("path_local") or [None])[-1]}
    now.seen.append(line)
    trace.write(json.dumps({**line, "banners": now.banners}) + "\n")
    trace.flush()


def follow(name, to, items=()):
    """A route of one stop, made the active one: its id."""
    w = {"id": 0, "name": name, "map": "overworld", "x": to[0], "y": to[1], "h": to[2], "items": list(items)}
    made = call("/api/routes", {"name": name, "radius_m": 5, "waypoints": [w]})
    call("/api/active", {"route": made["id"]})
    return made["id"]


def until(test, frames):
    """Waits (a generator) for the test, at most to that frame of the phase."""
    while not test() and now.frames < frames:
        yield
    return bool(test())


def mine(route):
    """The way asked for `route` is there, and the guide has its stop."""
    return lambda: (now.way.get("target") or {}).get("route") == route and now.target.get("route") == route


def points():
    return now.way.get("points") or []


def end():
    return points()[-1] if points() else None


def told(text):
    return any(text.lower() in b.lower() for b in now.banners)


def on_spot():
    return now.at is not None and flat(now.at, spot) < 4 and abs(now.at[2] - spot[2]) < 3


def placed(name, want):
    """Whether the character came to stand where the phase put it: near it, its height at rest."""
    global spot
    spot, last, rest = None, None, 0
    yield from until(lambda: now.frames >= 80, 80)
    while now.frames < 330:
        h = now.at[2] if now.at and flat(now.at, want) < 3 and abs(now.at[2] - want[2]) < 2.5 else None
        rest = rest + 1 if h is not None and last is not None and abs(h - last) < 0.1 else 0
        last = h
        if rest >= (5 if now.frames < 270 else 1):
            say(None, f"{name}: put at {want}, stands at {tuple(round(v, 2) for v in now.at)}")
            spot = want
            return True
        yield
    say("?", f"{name}: put at {want}, does not stand there: at {now.at}; not judged, on to the next point")
    return False


def ends_seen(route, first, last):
    s = [x for x in now.seen if x["route"] == route and first <= x["f"] <= last and x["last"]]
    return s, {tuple(round(v, 1) for v in x["last"]) for x in s}


# --- the phases ----------------------------------------------------------------------------

def lift(name, start, to, up):
    bank = "lower" if up else "upper"
    route = follow(name, to)
    yield from until(mine(route), 400)
    yield from until(lambda: now.frames >= 150, 150)
    face(start, SHAFT)
    for state, at, limit in (("away", 470, 580), ("there", 1080, LATE)):
        yield from until(lambda: now.frames >= at, at)
        shot(f"{name}_{state}")
        if state == "away" and name.endswith("near"):
            page(name)
        e, via = end(), now.way.get("via") or []
        rides = [v for v in via if v.get("kind") == "lift"]
        ok = bool(now.way.get("found")) and mine(route)() and e is not None and flat(e, SHAFT) >= 3.5 and abs(e[2] - start[2]) < 12
        say(ok, f"{name}, platform {state}: the way ends at {e}, {flat(e, SHAFT) if e else 0:.1f} m from the shaft's centre ({bank} bank)")
        say([v.get("dir") for v in rides] == ["up" if up else "down"], f"{name}, platform {state}: over the lift ({[v.get('dir') for v in rides]})")
        yield from until(lambda: now.frames >= limit, limit)
    s, ends = ends_seen(route, 200, 1200)
    span = (s[-1]["t"] - s[0]["t"]) * SPEED if s else 0
    say(len(ends) == 1 and span >= 10, f"{name}: standing {span:.1f} s, {len(s)} looks: {len(ends)} last point(s) {sorted(ends)}")
    g = {tuple(round(v, 1) for v in x["guide_last"]) for x in s if x["guide_last"]}
    say(len(g) <= 1, f"{name}: the guide's own last point in that time: {len(g)}")
    words = "To the lift " + ("up" if up else "down")
    say(any(b.startswith(words + " · ") for b in now.banners), f"{name}: the game's banner says {words!r}: {now.banners}")
    if name.endswith("near"):
        bar = [l for l in page_text(name).splitlines() if "take the lift" in l]
        say(bool(bar), f"{name}: the page names the lift: {bar}")


def seal(name, before, after):
    route = follow(name, TOWER_CHEST, [60430])
    yield from until(mine(route), 400)
    yield from until(lambda: bool(now.target.get("gate")), 500)
    if name == "seal_a":
        page(name)
    yield from until(lambda: now.frames >= 560, 560)
    says = (now.target.get("gate") or {}).get("says")
    say(says == before, f"{name}: the stop of the sealed tower says {says!r}; banner {now.banners}")
    yield from until(lambda: now.frames >= 600, 600)
    t0 = time.time()
    done = yield from until(lambda: (now.target.get("gate") or {}).get("says") == after and mine(route)(), 1150)
    says = (now.target.get("gate") or {}).get("says")
    if after:
        say(done, f"{name}: flag on: now {says!r} ({time.time() - t0:.1f} s)")
        yield from until(lambda: name in pages, LATE)
        text = page_text(name)
        said = [l for l in text.splitlines() if l == "locked" or l.startswith(("Locked: ", "Sealed: "))]
        say("locked" in said and len(said) > 1, f"{name}: the page says on the stop {said}")
    else:
        open_now = [n for n in opened if pages.get(n, time.time()) > now_start]
        say(done, f"{name}: flag on: no mark ({time.time() - t0:.1f} s), {'no page open' if not open_now else f'pages open: {open_now}'}")
        yield from until(lambda: now.frames >= 1100, 1100)
        say(not now.target.get("gate"), f"{name}: still no mark; banner {now.banners}")


def sword(name):
    route = follow(name, SWORD, [1035507900])
    yield from until(mine(route), 400)
    yield from until(lambda: now.frames >= 150, 150)
    face(DOOR_OUT, SWORD)
    yield from until(lambda: now.frames >= 420, 420)
    shot("sword_closed")
    kinds = [n.get("kind") for n in now.way.get("notes") or []]
    top = max((p[2] for p in points()), default=0)
    e = end()
    say(bool(now.way.get("found")) and (now.way.get("length_m") or 0) > 200 and "ladder" in kinds and top > 326 and e is not None and flat(e, SWORD) < 5,
        f"sword, door closed: {now.way.get('length_m') or 0:.0f} m, highest {top:.1f}, {kinds}, ends at {e}")
    gate = now.target.get("gate") or {}
    say(gate.get("kind") == "door", f"sword, door closed: the mark {gate}; banner {now.banners}")
    yield from until(lambda: now.frames >= 600, 600)
    done = yield from until(lambda: 0 < (now.way.get("length_m") or 0) < 25 and mine(route)(), 1100)
    say(done, f"sword, door open: {now.way.get('length_m') or 0:.0f} m straight through, ends at {end()}")
    yield from until(lambda: not now.target.get("gate"), 1100)
    say(not now.target.get("gate"), f"sword, door open: the mark {now.target.get('gate')}")
    shot("sword_open")


def drop_way(name, start, enemy, flag):
    route = follow(name, enemy, [flag])
    yield from until(mine(route), 400)
    yield from until(lambda: now.frames >= 200, 200)
    if points():
        face(start, end())
    yield from until(lambda: now.frames >= 420, 420)
    shot(name)
    e = end()
    ok = bool(now.way.get("found")) and e is not None and flat(e, enemy) <= 15 and -15 <= e[2] - enemy[2] <= 4 and not now.target.get("look")
    say(ok, f"{name}: a way of {now.way.get('length_m') or 0:.0f} m to {e}, {flat(e, enemy) if e else 0:.1f} m from the enemy's spot, "
            f"{(e or enemy)[2] - enemy[2]:+.1f} m in height; look {now.target.get('look')}; banner {now.banners}")


def drop_look(name, start, enemy, flag, height):
    route = follow(name, enemy, [flag])
    yield from until(lambda: now.target.get("route") == route and bool(now.target.get("look")), 500)
    face(start, enemy)
    look, began = now.target.get("look") or "", time.time()
    say(look.startswith("Dropped by an enemy here") and (not height or "above you" in look), f"{name}: the guide says {look!r}")
    say(not points() and not now.target.get("path") and not now.target.get("fast_travel"), f"{name}: no way drawn ({len(points())} points), no travel offered")
    page(name)
    yield from until(lambda: now.frames >= 420, 420)
    shot(name)
    yield from until(lambda: now.frames >= 1080, 1080)
    s = [x for x in now.seen if x["t"] >= began - STARTED]
    gone = [x["f"] for x in s if not (x["look"] or "").startswith("Dropped by an enemy here")]
    say(not gone, f"{name}: still there after {(time.time() - began) * SPEED:.0f} s ({len(s)} looks, gone in {len(gone)})")
    say(told("Dropped by an enemy here"), f"{name}: the game's banner {now.banners}")
    text = page_text(name)
    say("Dropped by an enemy here" in text, f"{name}: the page says so too" + (": " + next((l for l in text.splitlines() if "Dropped by an enemy" in l), "") if text else " (no page text)"))


def grounds(name):
    for label, to in (("Frozen Armament", FROZEN), ("behind wall 1", WALLS[0][1]), ("behind wall 2", WALLS[1][1])):
        route = follow(f"{name} {label}", to)
        yield from until(mine(route), min(now.frames + 330, LATE))
        p = [now.at or GROUNDS] + points()
        cut = [i + 1 for i, w in enumerate(WALLS) if through(p, w)]
        shut = (now.way.get("blocked") or {}).get("says")
        say("?" if shut else mine(route)() and len(p) > 1 and not cut, f"{name} to {label}: {now.way.get('length_m') or 0:.0f} m, {len(p)} points, through walls {cut}, "
            f"ends at {end()}, short {bool(now.way.get('ends_short'))}, no way in {bool(now.way.get('no_way_in'))}, closed {shut!r}")


def ends_there(name, start, to, want, items=()):
    route = follow(name, to, items)
    yield from until(mine(route), 400)
    yield from until(lambda: now.frames >= 200, 200)
    face(start, to)
    yield from until(lambda: now.frames >= 480, 480)
    shot(name)
    e = end()
    say(e is not None and math.dist(e, want) < 1.5 and bool(now.way.get("no_way_in")),
        f"{name}: the way ends at {e} (wanted {want}), no way in {bool(now.way.get('no_way_in'))}, notes {[n.get('kind') for n in now.way.get('notes') or []]}")
    yield from until(lambda: told("No way in is known"), 1100)
    say(told("No way in is known"), f"{name}: the game's banner {now.banners}")


def crown(name):
    route = follow(name, CROWN[1])
    yield from until(mine(route), 400)
    yield from until(lambda: now.frames >= 200, 200)
    face(CROWN[0], CROWN[1])
    jumps = [n for n in now.way.get("notes") or [] if n.get("kind") == "jump"]
    say(any("running jump" in (n.get("text") or "") for n in jumps), f"crown: the note {jumps}")
    page(name)
    for f in (420, 700, 1000):
        yield from until(lambda: now.frames >= f, f)
        shot(f"crown_{f}")
    say(told("Jump ahead") and not told("deadly"), f"crown: the game's banner {now.banners}")


def crossing(name, a, b):
    """Across by the W key, a short press at a time, turned to the far side before each."""
    global spot
    route = follow(name, b)
    yield from until(mine(route), 400)
    say(None, f"{name}: the way {now.way.get('length_m') or 0:.0f} m: {points()}")
    face(a, b)
    yield from until(lambda: now.frames >= 300, 300)
    shot(f"{name}_before")
    begin, long, spot, walk = now.at, flat(a, b), None, []
    if not begin:
        say("?", f"{name}: no position to start from")
        return
    d = [(b[i] - a[i]) / long for i in (0, 1)]
    ahead = lambda p: (p[0] - begin[0]) * d[0] + (p[1] - begin[1]) * d[1]
    while now.at and now.frames < 1050 and flat(now.at, b) > 1.2 and ahead(now.at) < long:
        face(now.at, b)
        f0 = now.frames
        yield from until(lambda: now.frames >= f0 + 15, f0 + 15)
        command(f"hold 87 {max(150, min(350, int(flat(now.at or a, b) / 5.5 * 1000)))}")
        yield from until(lambda: now.frames >= f0 + 45, f0 + 45)
        if now.at:
            walk.append(tuple(round(v, 1) for v in now.at))
        if len(walk) == 3:
            shot(f"{name}_way")
        if len(walk) >= 6 and max(map(ahead, walk[-4:])) - ahead(walk[-5]) < 0.3:
            break  # four presses without a gain
    yield from until(lambda: now.frames >= f0 + 75, LATE)
    shot(f"{name}_after")
    if not now.at or not walk:
        say("?", f"{name}: no position after {len(walk)} steps")
        return
    far = max(map(ahead, walk + [now.at]))
    side = max(abs((p[0] - begin[0]) * d[1] - (p[1] - begin[1]) * d[0]) for p in walk)
    word = "passes" if far >= long - 1.5 and abs(now.at[2] - b[2]) < 2 else "does not move (no proof)" if far < 1 else "is stopped or turned off (no proof of a wall)"
    say(True if word == "passes" else "?", f"{name}: {len(walk)} presses of W towards {b}: the character {word}: {far:.1f} of {long:.1f} m ahead, "
        f"{side:.1f} m to the side, from {[round(v, 1) for v in begin]} to {[round(v, 1) for v in now.at]}; steps {walk}")


def there(place, near):
    return now.at is not None and flat(now.at, place[2]) < near


def go(place, back, looked=False, travel=True):
    """A pause: the grace lit in the save's copy, the game's own travel there, and whether it landed."""
    global landed
    row, flag, _ = place
    landed, before, asked, told_no = None, now.target.get("look"), False, set()
    if travel and flag not in set((get("/api/items/picked") or {}).get("flags") or []):
        command(f"light {flag}")
        yield from until(lambda: not os.path.exists(CMD), 45)
    while travel and not asked and now.frames < 210:
        try:
            a = call("/api/travel", {"grace": flag}) or {}
            asked = bool(a.get("ok"))
        except urllib.error.HTTPError as e:
            a = json.loads(e.read() or b"{}")
        except (OSError, ValueError) as e:
            a = {"reason": str(e)}
        if not asked:
            told_no.add(str(a.get("reason") or a.get("code")))
            f0 = now.frames
            yield from until(lambda: now.frames >= f0 + 20, f0 + 20)
    how = "the game's travel"
    if told_no:
        say(None, f"travel to {row}: the game said no: {sorted(told_no)}")
    if not asked and back:
        command(f"warp {back}")
        asked, how = True, "the debug warp"
    if not asked:
        landed = False
        say("?", f"travel to {row}: not possible")
        return
    # The phase's frames stand still in the loading screen, and for 240 frames after it.
    yield from until(lambda: now.at is None, 345)
    yield from until(lambda: now.at is not None, 345)
    near = 25 if how == "the game's travel" else 250  # the debug warp may land elsewhere in the block
    yield from until(lambda: there(place, near), min(now.frames + 90, 345))
    landed = there(place, near)
    say(None if landed else "?", f"{how} to {row}: " + ("landed" if landed else "did not land there") + f", at {now.at}")
    if looked and landed:
        # (Not the way still held from the loading screen, over kilometres.)
        gone = lambda: not now.target.get("look") and 45 < (now.way.get("length_m") or 0) < 1000
        yield from until(gone, 345)
        say(bool(before) and gone(),
            f"drop stop after the travel: before it {before!r}, now the guide says {now.target.get('look')!r}, a way of {now.way.get('length_m') or 0:.0f} m")


def ride(name):
    """The DLL carries the character along the way; only its end counts here."""
    while True:
        yield


now_start, landed, misses = 0, None, 0


def handler(p):
    if isinstance(p, str):
        return ride(p) if p.startswith("walk") else None
    if p[0] == "go":
        return go(p[1], p[2], looked=p[1] == MOONGAZING)
    if p[0] == "else":
        return None if landed else go(p[1], p[2], travel=False)
    name, _, start, to = p
    locked = "Locked: beat the boss of Caria Manor first"
    sealed = "Sealed: a quest in the middle tower nearby opens it"
    return point(name.removeprefix("free_"), start, {
        "down_near": lambda n: lift(n, start, to, False), "up_near": lambda n: lift(n, start, to, True),
        "seal_a": lambda n: seal(n, locked, sealed), "seal_b": lambda n: seal(n, sealed, None),
        "sword": sword,
        "free_hand_way": lambda n: drop_way(n, start, HAND, 1035507650),
        "free_hand_look": lambda n: drop_look(n, start, HAND, 1035507650, True),
        "free_jar_way": lambda n: drop_way(n, start, JAR, 1035507610),
        "free_jar_look": lambda n: drop_look(n, start, JAR, 1035507610, False),
        "free_grounds": grounds,
        "free_stop1": lambda n: ends_there(n, start, to, start), "free_stop2": lambda n: ends_there(n, start, BEHIND_2, start),
        "free_egg": lambda n: ends_there(n, start, to, EGG_END, [1035507030]),
        "free_crown": crown,
        "free_m1": lambda n: crossing(n, start, to), "free_m2": lambda n: crossing(n, start, to),
    }[name])


def point(name, start, rest):
    """A point is judged only from its own spot."""
    global misses
    ok = yield from placed(name, start)
    misses = 0 if ok else misses + 1
    if ok:
        yield from rest(name)


def started():
    """Point 1: the builds, errors and frame times, from the DLL log."""
    lines = open(LOG, errors="replace").read().splitlines()
    text = [l.split("] ", 1)[-1] for l in lines]
    try:
        form = json.load(open(f"{RUN}/wayfarers_codex/items.json")).get("format")
    except (OSError, ValueError):
        form = None
    say(form == 19, f"start: items.json has the format {form}")
    for what in ("items ready", "quests ready", "paths ready", "places ready", "details ready"):
        got = [l for l in text if l.startswith(what)]
        say(bool(got), f"start: {got[-1][:170] if got else what + ': not in the log'}")
    bad = [l for l in text if any(w in l.lower() for w in ("panic", "crashed", "error", "failed", "not read:")) and "0 failed" not in l]
    say(not bad, f"start: {len(bad)} error lines in the DLL log" + "".join("\n      " + l[:200] for l in bad[:12]))
    ph = now.report.get("phases") or []
    if ph:
        worst = sorted(ph, key=lambda p: -p.get("frame_ms_max", 0))[:4]
        say(None, "start: longest frames " + ", ".join(f"{p['name']} {p.get('frame_ms_max', 0):.0f} ms" for p in worst)
            + f"; mean {sum(p.get('frame_ms', 0) for p in ph) / len(ph):.1f} ms; the guide's part at most {max(p.get('guide_us_mean', 0) for p in ph):.0f} us in the mean")
    for l in [l for l in text if l.startswith("guide test: ") and " took " in l][:12] + [l for l in text if "cost of 40 polls" in l][-1:]:
        say(None, "start: " + l[:200])


def give_up(at, since):
    """Why the rest cannot be shown, or None: the manor was not reached, or the character falls each time."""
    if at <= IN_MANOR + 1 or since is None:
        return None
    if misses >= 3:
        return "three points in a row where the character did not stand"
    d = flat(now.at, MANOR_AT) if now.at else None
    if at <= IN_MANOR + 1 + len(RIDES):
        if landed is False and d is not None:
            return "neither the travel nor the warp landed at the manor or on its road"
        if d is not None and d > ROAD_FAR:
            return f"the character is not on the manor's road, at {now.at}"
        if d is None or d > MANOR_FAR:
            late = (time.time() - since) * SPEED
            return f"not in the manor after {late:.0f} s, at {now.at}" if late > MANOR_S else None
    return None


def main():
    global now_start, spot, misses
    names = [n for n, _, _ in phases()]
    phase, run, at, since, seen, why = None, None, 0, None, [], None
    while time.time() - STARTED < CAP_S:
        old = now.at
        tick()
        if now.phase != phase:
            # Straight from the ride's end: a placement from far away only falls.
            if now.phase in names and names.index(now.phase) == IN_MANOR + 2 + len(RIDES) and since and not (old and flat(old, MANOR_AT) < MANOR_FAR):
                why = f"not in the manor after the rides, at {old}"
                break
            phase, now_start, spot, run = now.phase, time.time(), None, None
            if phase in names:
                at = names.index(phase)
                seen.append(phase)
                run = handler(PLAN[at])
                if at == IN_MANOR:
                    since, misses = time.time(), 0
        why = give_up(at, since)
        if why:
            break
        if run:
            try:
                next(run)
            except StopIteration:
                run = None
            except Exception as e:  # one phase's trouble is not the run's
                say(False, f"{phase}: this script failed: {type(e).__name__}: {e}")
                run = None
        if now.report.get("done"):
            break
        time.sleep(0.12)
    else:
        why = f"{CAP_S:.0f} s are over, in the phase {phase}"
    spot = None
    if why:
        say("?", f"the run ends early: {why}")
        left = [n for n, line, _ in phases() if n not in seen and line.startswith("lift ")]
        say("?", f"not reached: {', '.join(left) or 'nothing'}")
    started()
    with shooting:
        pass
    say(None, f"the script ran {time.time() - STARTED:.0f} s")


if __name__ == "__main__":
    main()
