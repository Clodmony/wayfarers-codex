#!/usr/bin/env python3
"""Watches a run with walk cases and guide phases in one game (stage 71).

    walk-guide.py <port> <run folder>

Started by run-test.sh with WALK=1 GUIDE=1. Once the guide's phases begin:
asks for the order of a quick route in the Academy of Raya Lucaria, keeps
the route's notes and the player's place in guide-trace.jsonl, and after the
`routeoff` phase follows a route whose stops the run's pickup ticks off (one
of them) or must leave open. Prints PASS, FAIL and INFO lines.
"""
import json
import sys
import time
import urllib.request

PORT, RUN = int(sys.argv[1]), sys.argv[2]
BASE = f"http://127.0.0.1:{PORT}"

# Stops inside the academy: name, map pixel, height, the item's flag.
START = (1962.7, 5020.1, 420.8)
STOPS = [
    ("Olivinus Glintstone Crown", 1941.1, 4959.8, 403.9, 14007015),
    ("Schoolhouse Classroom", 1942.2, 4982.7, 404.6, None),
    ("Glintstone Craftsman's Cookbook", 1966.0, 5007.2, 405.4, 67420),
    ("Conspectus Scroll", 1968.9, 4999.4, 405.4, 14007360),
    ("Ritual Pot", 1902.3, 5037.5, 410.1, 66410),
    ("Comet", 1917.1, 5006.9, 421.1, 14007880),
    ("Crystal Dart x8", 1986.8, 4908.9, 424.9, 14007520),
    ("Smithing Stone [5]", 1982.5, 4941.5, 417.2, 14007480),
    ("Stonesword Key", 1948.9, 4941.7, 426.5, 14007420),
    ("Glintstone Whetblade", 1927.9, 4937.3, 430.3, 65680),
]
# The pickup's stops: an item is done when its flag comes on, a plain stop
# when the player is there. One plain stop lies on the floor above.
TICKS = [
    ("Conspectus Scroll", 1968.9, 4999.4, 405.4, [14007360]),
    ("Smithing Stone [4]", 1977.8, 5004.4, 405.4, [14007370]),
    ("Glintstone Craftsman's Cookbook", 1966.0, 5007.2, 405.4, [67420]),
    ("plain stop on the floor above", 1962.9, 4998.4, 430.1, []),
]


def call(path, body=None):
    data = None if body is None else json.dumps(body).encode()
    q = urllib.request.Request(BASE + path, data, {"Content-Type": "application/json", "Origin": BASE})
    with urllib.request.urlopen(q, timeout=60) as r:
        text = r.read()
    return json.loads(text) if text else None


def get(path):
    try:
        return call(path) or {}
    except (OSError, ValueError):
        return {}


def say(ok, text):
    print(("INFO" if ok is None else "PASS" if ok else "FAIL") + "  " + text, flush=True)


def point(name, x, y, h, *_):
    return {"name": name, "map": "overworld", "x": x, "y": y, "h": h}


def order():
    points = [point(*s) for s in STOPS]
    began = time.time()
    try:
        r = call("/api/path/order", {"from": point("start", *START), "points": points, "travel": False})
    except (OSError, ValueError) as e:
        say(False, f"order: no answer: {e}")
        return
    json.dump(r, open(f"{RUN}/walk-guide-order.json", "w"), indent=1)
    say('"budget"' not in json.dumps(r), f"order: no stop given up as \"budget\" ({time.time() - began:.2f} s)")
    say(None, "order: " + json.dumps({k: v for k, v in r.items() if k != "legs"})[:1500])


def progress(route):
    for r in get("/api/data").get("routes") or []:
        if r.get("id") == route:
            return {p["waypoint"]: p["state"] for p in r.get("progress") or []}
    return None


def main():
    trace = open(f"{RUN}/guide-trace.jsonl", "w")
    asked, route, ids, seq, done_at = False, None, {}, None, None
    while True:
        g = get("/api/guidetest")
        phase = g.get("phase")
        if not phase:
            time.sleep(2)
            continue
        if not asked:
            asked = True
            order()
        v = get("/api/path")
        p = v.get("path") or {}
        at = get("/api/position")
        line = {"t": round(time.time(), 2), "phase": phase, "shot": g.get("shot"), "frames": g.get("frames"),
                "at": at.get("map"), "height": (at.get("global") or {}).get("y"), "seq": p.get("seq")}
        if p.get("seq") != seq:
            seq = p.get("seq")
            line["path"] = p
        trace.write(json.dumps(line) + "\n")
        trace.flush()
        if phase.startswith("routeoff") and route is None:
            new = {"name": "Pickup check", "radius_m": 30, "waypoints": [
                {**point(*t[:4]), "id": 0, "items": t[4]} for t in TICKS]}
            made = call("/api/routes", new)
            route = made["id"]
            ids = {w["id"]: w["name"] for w in made["waypoints"]}
            call("/api/active", {"route": route})
            say(None, f"ticks: route {route} followed, before the pickup: {progress(route)}")
        if g.get("done"):
            done_at = done_at or time.time()
            k = get("/api/pickup")
            if k.get("finished") or time.time() - done_at > 90:
                time.sleep(6)
                break
        time.sleep(0.4)
    k = get("/api/pickup")
    say(None, f"pickup: {json.dumps(k)}")
    if route is None:
        say(False, "ticks: the routeoff phase was not seen, no route followed")
        return
    state = progress(route)
    if state is None:
        say(False, "ticks: the route is gone")
        return
    taken = {t[0] for t in TICKS if k.get("passed") and k.get("flag") in t[4]}
    say(bool(taken), f"ticks: picked up in the run: {sorted(taken)}")
    picked = set(k.get("already_picked") or [])
    for i, name in ids.items():
        flags = next(t[4] for t in TICKS if t[0] == name)
        if picked & set(flags):
            say(None, f"ticks: {name}: picked up before the run, {state.get(i)}")
        else:
            say((state.get(i) == "reached") == (name in taken), f"ticks: {name}: {state.get(i) or 'open'}")


if __name__ == "__main__":
    main()
