#!/usr/bin/env python3
"""In-game checks of stage 18 (run-test.sh DEPTH=1), against the DLL's page server.

  depth-check.py <port> <out file> doors    the doors at walls and cliffs
  depth-check.py <port> <out file> cross    a route to the underground
  depth-check.py <port> <out file> joined   the places stage 21 joined
  depth-check.py <port> <out file> back     the ways back to Limgrave
  depth-check.py <port> <out file> inside   the small dungeons (stage 23c)
  depth-check.py <port> <out file> shadow   the Realm of Shadow's ways (stage 23b)
  depth-check.py <port> <out file> follow <grace>   a route to it (screenshots)
  depth-check.py <port> <out file> done     removes the check's routes

`doors`: for each named Site of Grace of a catacomb, cave or tunnel at the
foot of a wall or cliff, the walking path from where the character stands
to it as a waypoint with the place's height (from the places list) must
end at that height, or say how far over or under it ends; the same
waypoint without the height is found too, to show what the height
changes. The last door reached stays the route followed (for a page
screenshot). `cross`: a route to a Site of Grace on the underground map
must come as a path to a connection (a well's lift) and on below, and the
in-game guide must lead to the connection. Appends PASS/FAIL lines to the
`joined`: Highroad Cave's path ends at its door, and the routes from where
the character stands (the Church of Elleh) to the places no path reached
before stage 21 are walking paths through the connections named for them.
The last one stays followed. `back`: the paths from Liurnia, Altus,
Leyndell and the underground back to the Church of Elleh are found
(route planning, `/api/path/plan`), and a route from Liurnia back stays
followed, for a page screenshot. Appends PASS/FAIL lines to the
out file; the routes it makes are named "Depth check …". `shadow`: the
paths between Sites of Grace of the Realm of Shadow (route planning) take
the connections named for them, the way in from the Mohgwyn Palace's
cocoon comes in a part on each map and says what it needs, and the ways
back to the Gravesite Plain are found; a route from the cocoon to the
Shadow Keep stays followed, for page screenshots of both maps. `inside`: for
every small dungeon (cave, catacomb, tunnel, hero's grave, gaol, forge)
the walking paths from its mark on the map to its Sites of Grace, its
bosses and its items, each at the place it really is inside
(`inner`): how many dungeons are reached whole, which not and what is
missing (the stage's report, also written to `<out file>.inside.json`);
then a route from where the character stands to the boss of Stormfoot
Catacombs, which must be a walking path through the door, and the
in-game guide must lead along it.
"""
import json
import sys
import time
import urllib.request

PORT, OUT, PHASE = int(sys.argv[1]), sys.argv[2], sys.argv[3]
BASE = f"http://127.0.0.1:{PORT}"
# Catacombs, caves and tunnels of Limgrave, the Weeping Peninsula and
# Caelid whose door lies at the foot of a wall or cliff.
DOORS = ["Stormfoot Catacombs", "Murkwater Cave", "Murkwater Catacombs", "Limgrave Tunnels",
         "Groveside Cave", "Coastal Cave", "Tombsward Catacombs", "Tombsward Cave",
         "Highroad Cave", "Gael Tunnel", "Sellia Hideaway", "Impaler's Catacombs"]
BELOW = ["Siofra River Well Depths", "Siofra River Bank"]
# The places stage 21 joined: the grace, and the kinds of connection its
# path from the Church of Elleh must take, in this order among others.
JOINED = [
    ("Night's Sacred Ground", ["descent", "descent"]),
    ("Lake of Rot Shoreside", ["descent", "coffin"]),
    ("Grand Cloister", ["descent", "coffin"]),
    ("Astel, Naturalborn of the Void", ["descent", "coffin", "descent", "coffin"]),
    ("Altus Highway Junction", ["lift"]),
    ("Erdtree Sanctuary", ["lift"]),
    ("Forbidden Lands", ["lift", "lift", "lift"]),
    # Stage 23a: the regions no path reached.
    ("Consecrated Snowfield", ["lift", "dungeon"]),
    ("Ordina, Liturgical Town", ["lift", "dungeon"]),
    ("Dynasty Mausoleum Entrance", ["warp"]),
    ("Cocoon of the Empyrean", ["warp", "lift"]),
    ("Forge of the Giants", ["lift", "descent"]),
    ("Crumbling Beast Grave", ["descent", "warp"]),
    ("Maliketh, the Black Blade", ["warp", "descent", "descent", "lift"]),
    ("Dragonlord Placidusax", ["warp", "descent", "descent", "lift", "descent", "warp"]),
    ("Haligtree Canopy", ["dungeon", "portal"]),
    ("Malenia, Goddess of Rot", ["dungeon", "portal", "descent", "lift", "descent"]),
    ("Volcano Manor", ["lift"]),
    ("Temple of Eiglay", ["lift"]),
    ("Rykard, Lord of Blasphemy", ["lift", "portal"]),
    # Stage 39: up Mt. Gelmir by the spiritspring under the rope bridge.
    ("Ninth Mt. Gelmir Campsite", ["lift", "spring"]),
    # Stage 39: a spiritspring that saves a walk around (both ends are
    # joined on foot too): out of the Murkwater's gorge up to Stormhill.
    ("Saintsbridge", ["spring"]),
]
# Stage 23a: what a route's path may need, at most (a way with fewer
# needs is taken before a shorter one with more; one without any before
# all others). Leyndell over the Grand Lift of Dectus, not through
# Nokron and Deeproot (Radahn, then Fia's champions).
NEEDS_AT_MOST = {
    "Altus Highway Junction": ["the Dectus Medallion (both halves)"],
    "Erdtree Sanctuary": ["the Dectus Medallion (both halves)"],
    "Volcano Manor": ["the Dectus Medallion (both halves)"],
    "Forbidden Lands": ["the Dectus Medallion (both halves)"],
}
# Stage 23a: no part of these routes' paths lies on the underground map.
ON_THE_SURFACE = ["Altus Highway Junction", "Erdtree Sanctuary", "Forbidden Lands", "Volcano Manor"]
# From where a way back to the Church of Elleh must be found.
BACK = ["Lake-Facing Cliffs", "Main Academy Gate", "Altus Highway Junction", "Erdtree Sanctuary",
        "Forbidden Lands", "Ainsel River Well Depths", "Prince of Death's Throne",
        # Stage 23a.
        "Liurnia Lake Shore", "Consecrated Snowfield", "Volcano Manor", "Ninth Mt. Gelmir Campsite",
        "Fire Giant", "Freezing Lake"]
HOME = "Church of Elleh"
# The Realm of Shadow (stage 23b): from, to, the kinds of connection the
# path must take in this order among others, a word of what it needs.
SHADOW_HOME = "Gravesite Plain"
COCOON = "Cocoon of the Empyrean"
SHADOW = [
    (COCOON, SHADOW_HOME, ["warp"], "Mohg"),
    (COCOON, "Shadow Keep Main Gate", ["warp", "lift", "lift"], "Mohg"),
    # From the Lands Between (with stage 23a's ways to the Mohgwyn Palace).
    ("Church of Elleh", SHADOW_HOME, ["portal", "warp", "lift", "warp"], "Mohg"),
    (SHADOW_HOME, "Belurat, Tower Settlement", [], None),
    (SHADOW_HOME, "Bonny Village", ["lift"], None),
    (SHADOW_HOME, "Castle Watering Hole", ["lift", "unmapped", "coffin"], None),
    (SHADOW_HOME, "Abyssal Woods", ["unmapped", "coffin", "dungeon"], "Jori"),
    (SHADOW_HOME, "Hinterland", ["lift", "lift", "lift"], None),
    (SHADOW_HOME, "Scadutree Base", ["lift", "lift"], "drained"),
    (SHADOW_HOME, "Rauh Ancient Ruins, East", ["lift", "lift"], None),
    (SHADOW_HOME, "Gate of Divinity", ["lift", "warp", "lift"], "Kindling"),
    # Needs are weighed (stage 23a): not through the Dragon's Pit and its
    # boss, but along the low land and up the spiritspring at the Jagged
    # Peak's foot (stage 39: the springs are the layouts' own).
    (SHADOW_HOME, "Jagged Peak Summit", ["spring", "unmapped", "unmapped"], None),
    (SHADOW_HOME, "Garden of Deep Purple", ["unmapped"], None),
    ("Shadow Keep Main Gate", SHADOW_HOME, ["lift"], None),
    ("Bonny Village", SHADOW_HOME, ["lift"], None),
    ("Hinterland", SHADOW_HOME, ["lift"], None),
]
# A path ends "at the door" within this of the place's height (a grace
# inside a cave's mouth lies a few metres under the ground before it).
AT_M = 8.0


def call(method, path, body=None):
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(BASE + path, data=data, method=method,
                                 headers={"Host": f"localhost:{PORT}", "Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=10) as r:
        text = r.read()
        return json.loads(text) if text else None


def say(ok, what, detail=""):
    line = f"{'PASS' if ok else 'FAIL'}  {what}" + (f"  ({detail})" if detail else "")
    print(line)
    with open(OUT, "a") as f:
        f.write(line + "\n")


def note(text):
    print(text)
    with open(OUT, "a") as f:
        f.write(f"      {text}\n")


def follow(name, waypoint):
    """Makes a route with this one waypoint, follows it, returns the path found for it."""
    r = call("POST", "/api/routes", {"name": f"Depth check {name}"[:60], "radius_m": 5, "waypoints": [waypoint]})
    call("POST", "/api/active", {"route": r["id"]})
    end = time.time() + 30
    while time.time() < end:
        p = (call("GET", "/api/path") or {}).get("path")
        if p and p["target"]["route"] == r["id"]:
            return r, p
        time.sleep(0.3)
    return r, None


def clean():
    data = call("GET", "/api/data")
    for r in data["routes"]:
        if r["name"].startswith("Depth check"):
            call("DELETE", f"/api/routes/{r['id']}")


def graces():
    places = call("GET", "/api/places/list")["places"]
    return places, {p.get("name"): p for p in places if p["kind"] == "grace"}


def doors():
    clean()
    places, by_name = graces()
    with_h = sum(1 for p in places if isinstance(p.get("h"), (int, float)))
    say(with_h == len(places) and len(places) > 300,
        "every place of the places list has its height (graces, map points, bosses)",
        f"{with_h} of {len(places)} places with a height")
    pos = call("GET", "/api/position")
    note(f"the character: {json.dumps((pos or {}).get('map') or pos)[:200]}")
    at_door = said = changed = 0
    shown = []
    for name in DOORS:
        p = by_name.get(name)
        if not p:
            say(False, f"{name}: in the places list")
            continue
        wp = {"name": name, "x": p["x"], "y": p["y"], "map": p["map"]}
        r0, plain = follow(name + " plain", wp)
        r1, path = follow(name, {**wp, "h": p["h"]})
        if not path or not path["found"]:
            say(False, f"{name}: a walking path", json.dumps(path and path.get("reason")))
            continue
        end = path["points"][-1][2] if not path.get("parts") else path["parts"][-1]["points"][-1][2]
        off = path.get("ends_off_m")
        plain_end = plain["points"][-1][2] if plain and plain["found"] else None
        ok = abs(end - p["h"]) <= AT_M or off is not None
        at_door += abs(end - p["h"]) <= AT_M
        said += off is not None
        differs = plain_end is not None and abs(plain_end - end) > AT_M
        changed += differs
        say(ok, f"{name} (height {p['h']:.0f}): the path ends at {end:.0f}"
            + (f", {abs(off):.0f} m {'above' if off > 0 else 'below'} it, and says so" if off is not None else ", at the door"),
            f"{path['length_m']:.0f} m on foot; without the height it ends at "
            + (f"{plain_end:.0f}" if plain_end is not None else "no path") + (": the height changed it" if differs else ""))
        if abs(end - p["h"]) <= AT_M:
            shown.append((not differs, path["length_m"], name, {**wp, "h": p["h"]}))
    say(at_door >= len(DOORS) - 3, "the paths end at the door", f"{at_door} of {len(DOORS)} at the door, {said} say they end over or under it, the height changed {changed}")
    # The route left followed, for the page screenshot: the nearest door
    # the height changed the path to.
    last = min(shown, key=lambda s: s[:2])[2:] if shown else None
    if last:
        r, _ = follow(last[0], last[1])
        note(f"followed for the screenshot: {last[0]} at {last[1]['x']:.0f},{last[1]['y']:.0f}")
        with open(OUT + ".door", "w") as f:
            f.write(f"{last[1]['x']:.0f} {last[1]['y']:.0f}\n")


def cross():
    _, by_name = graces()
    for name in BELOW:
        p = by_name.get(name)
        if not p:
            say(False, f"{name}: in the places list")
            continue
        r, path = follow(name, {"name": name, "x": p["x"], "y": p["y"], "map": p["map"], "h": p["h"]})
        parts, via = (path or {}).get("parts") or [], (path or {}).get("via") or []
        ok = bool(path and path["found"] and via and via[0]["kind"] == "lift" and via[0]["dir"] == "down"
                  and parts[0]["map"] == "overworld" and parts[-1]["map"] == "underground"
                  and abs(parts[-1]["points"][-1][2] - p["h"]) <= AT_M)
        say(ok, f"a route to {name} (underground): a path to the well's lift and on below",
            "; ".join(f"{q['map']} {q['length_m']:.0f} m" for q in parts) + f"; {len(via)} connections: "
            + ", ".join(f"{v['kind']} {v['dir']} at {v['from']['at'][0]:.0f},{v['from']['at'][1]:.0f}" for v in via)
            + (f"; found in {path['millis']:.1f} ms" if path else "no path"))
        # The in-game guide leads to the connection.
        time.sleep(1.5)
        t = (call("GET", "/api/guide") or {}).get("target") or {}
        lift = via[0]["from"]["at"] if via else [0, 0, 0]
        px = t.get("px") or [0, 0]
        say(bool(t.get("via_connection")) and t.get("map") == "overworld" and t.get("on_player_map") is True
            and abs(px[0] - lift[0]) < 2 and abs(px[1] - lift[1]) < 2 and bool(t.get("path")),
            f"the in-game guide leads to the lift while {name} is on the other map",
            json.dumps({k: t.get(k) for k in ("name", "map", "px", "via_connection", "distance_m")})
            + f", {len(t.get('path') or [])} path points")


def in_order(kinds, want):
    it = iter(kinds)
    return all(k in it for k in want)


def joined():
    _, by_name = graces()
    p = by_name["Highroad Cave"]
    r, path = follow("Highroad Cave", {"name": p["name"], "x": p["x"], "y": p["y"], "map": p["map"], "h": p["h"]})
    end = path["points"][-1][2] if path and path["found"] else None
    say(end is not None and abs(end - p["h"]) <= AT_M and path.get("ends_off_m") is None,
        f"Highroad Cave (height {p['h']:.0f}): the path ends at its door, in the pit",
        f"ends at {end}, {path['length_m']:.0f} m on foot" if path else "no path")
    slowest = 0
    for name, want in JOINED:
        p = by_name.get(name)
        if not p:
            say(False, f"{name}: in the places list")
            continue
        r, path = follow(name, {"name": name, "x": p["x"], "y": p["y"], "map": p["map"], "h": p["h"]})
        parts, via = (path or {}).get("parts") or [], (path or {}).get("via") or []
        kinds = [v["kind"] for v in via]
        ok = bool(path and path["found"] and parts and parts[-1]["map"] == p["map"]
                  and abs(parts[-1]["points"][-1][2] - p["h"]) <= AT_M and in_order(kinds, want))
        needs = sorted({v["needs"] for v in via if v.get("needs")})
        slowest = max(slowest, path["millis"] if path else 0)
        if name in NEEDS_AT_MOST and path:
            say(set(needs) <= set(NEEDS_AT_MOST[name]), f"the route to {name} needs no more than {'; '.join(NEEDS_AT_MOST[name])}",
                "; ".join(needs) or "nothing")
        if name in ON_THE_SURFACE and path:
            say(all(q["map"] == "overworld" for q in parts), f"the route to {name} stays on the surface",
                ", ".join(f"{q['map']} {q['length_m']:.0f} m" for q in parts))
        named = [v for v in via if v["kind"] in ("dungeon", "warp")]
        if named:
            say(all(v.get("name") for v in named), f"the route to {name}: its dungeon ways and warps have their names",
                "; ".join(f"{v['kind']}: {v.get('name')}" for v in named))
        say(ok, f"a route to {name} ({p['map']}): a walking path through {', '.join(want)}",
            (f"{path['length_m']:.0f} m on foot in {len(parts)} parts; " + ", ".join(f"{v['kind']} {v['dir']}" for v in via)
             + f"; needs: {'; '.join(needs) or 'nothing'}; found in {path['millis']:.1f} ms") if path else "no path")
    say(slowest < 400, "the searches across the maps are quick", f"slowest {slowest:.1f} ms")


def back():
    _, by_name = graces()
    home = by_name[HOME]
    pt = lambda p: f"{p['x']:.1f},{p['y']:.1f},{p['h']:.1f},{p['map']}"
    for name in BACK:
        p = by_name.get(name)
        if not p:
            say(False, f"{name}: in the places list")
            continue
        t = time.time()
        legs = call("GET", f"/api/path/plan?map={p['map']}&points={pt(p)};{pt(home)}")["legs"]
        ms = (time.time() - t) * 1000
        ok = bool(legs) and all(l["found"] for l in legs) and legs[-1]["map"] == "overworld"
        end = legs[-1]["points"][-1] if legs else [0, 0]
        ok = ok and abs(end[0] - home["x"]) < 30 and abs(end[1] - home["y"]) < 30
        say(ok, f"a way back from {name} ({p['map']}) to the {HOME}",
            (f"{sum(l['length_m'] for l in legs):.0f} m on foot in {len(legs)} parts; "
             + (", ".join(f"{l['then']['kind']} {l['then']['dir']}" for l in legs if l.get("then")) or "no connection")
             + f"; answered in {ms:.0f} ms") if legs else "no path")
    # For the screenshot: a route from Liurnia back, its paths drawn.
    a = by_name["Lake-Facing Cliffs"]
    wp = lambda p: {"name": p["name"], "x": p["x"], "y": p["y"], "map": p["map"], "h": p["h"]}
    r = call("POST", "/api/routes", {"name": "Depth check back to Limgrave", "radius_m": 5, "waypoints": [wp(a), wp(home)]})
    call("POST", "/api/active", {"route": r["id"]})


# A path reaches a place inside within this of its height, and this near
# on the map (a chest in an alcove lies a few metres off the mesh).
INSIDE_AT_M = 4.0
INSIDE_NEAR_M = 20.0
# What the first run of stage 23c reached, less a little, as a floor
# against losing it (not a goal: 46 of 60 dungeons with every grace and
# boss reached, 24 of them with every item too, 547 of 706 places).
INSIDE_MAIN = 44
INSIDE_WHOLE = 22
INSIDE_SHARE = 0.75
INSIDE_BOSS = "m30_02"


def reach(a, b):
    """A planned walk from a to b (x, y, h, map): (reached, why not, length)."""
    pt = lambda p: f"{p[0]:.1f},{p[1]:.1f},{p[2]:.1f},{p[3]}"
    legs = call("GET", f"/api/path/plan?map={a[3]}&points={pt(a)};{pt(b)}")["legs"]
    if not legs or not all(l["found"] for l in legs):
        return False, (legs[-1].get("reason") if legs else None) or "no path", 0
    end, end_h = legs[-1]["points"][-1], legs[-1].get("end_h")
    length = sum(l["length_m"] for l in legs)
    if end_h is None or abs(end_h - b[2]) > INSIDE_AT_M:
        return False, f"ends {0 if end_h is None else end_h - b[2]:+.0f} m off its floor", length
    far = ((end[0] - b[0]) ** 2 + (end[1] - b[1]) ** 2) ** 0.5
    if far > INSIDE_NEAR_M:
        return False, f"ends {far:.0f} m from it", length
    return True, "", length


def inside():
    clean()
    places = call("GET", "/api/places/list")["places"]
    items = call("GET", "/api/items/list")
    names = {d["id"]: d["name"] for d in items["dungeons"]}
    marks = {p["dungeon"]: p for p in places if p.get("dungeon") and p["kind"] not in ("grace", "boss")}
    want = {}  # dungeon -> [(what, x, y, h)]
    for p in places:
        if p.get("dungeon") and p.get("inner") and p["kind"] in ("grace", "boss"):
            want.setdefault(p["dungeon"], []).append((p["kind"], *p["inner"]))
    n_items = 0
    for e in items["entries"]:
        for q in e["places"]:
            if q.get("dungeon") and q.get("inner"):
                want.setdefault(q["dungeon"], []).append(("item", *q["inner"]))
                n_items += 1
    graces = sum(1 for v in want.values() for w in v if w[0] == "grace")
    bosses = sum(1 for v in want.values() for w in v if w[0] == "boss")
    say(len(want) >= 55 and graces >= 55 and bosses >= 40 and n_items >= 550,
        "the small dungeons' graces, bosses and items carry where they are inside",
        f"{len(want)} dungeons: {graces} graces, {bosses} bosses, {n_items} items with a place inside")
    whole, report, slowest = [], [], 0
    for d in sorted(want):
        m = marks.get(d)
        name = (m or {}).get("name") or names.get(d) or d
        if not m:
            report.append({"id": d, "name": name, "whole": False, "why": "no mark on the map"})
            continue
        a = (m["x"], m["y"], m["h"], m["map"])
        missed, longest = [], 0
        for what, x, y, h in want[d]:
            t = time.time()
            ok, why, length = reach(a, (x, y, h, m["map"]))
            slowest = max(slowest, (time.time() - t) * 1000)
            longest = max(longest, length)
            if not ok:
                missed.append(f"{what} at {x:.0f},{y:.0f} h {h:.0f}: {why}")
        report.append({"id": d, "name": name, "map": m["map"], "places": len(want[d]), "missed": missed,
                       "whole": not missed, "longest_m": round(longest)})
        if not missed:
            whole.append(d)
    with open(OUT + ".inside.json", "w") as f:
        json.dump(report, f, indent=1)
    main = sum(1 for r in report if "missed" in r and not any(m.startswith(("grace", "boss")) for m in r["missed"]))
    total = sum(r.get("places", 0) for r in report)
    reached = total - sum(len(r.get("missed", [])) for r in report)
    say(main >= INSIDE_MAIN, "small dungeons whose graces and bosses are all reached from their mark on the map",
        f"{main} of {len(report)}")
    say(len(whole) >= INSIDE_WHOLE and reached >= INSIDE_SHARE * total,
        "small dungeons reached whole (every item too), and the places reached in all",
        f"{len(whole)} of {len(report)} whole; {reached} of {total} graces, bosses and items reached; slowest answer {slowest:.0f} ms")
    for r in report:
        if not r["whole"]:
            missed = r.get("missed") or [r.get("why", "")]
            note(f"not whole: {r['name']} ({r['id']}): {len(missed)} of {r.get('places', 0)} not reached; "
                 + "; ".join(missed[:3]) + (" …" if len(missed) > 3 else ""))
    # From where the character stands to a boss inside, followed: the
    # path, and the in-game guide along it.
    boss = next((p for p in places if p["kind"] == "boss" and p.get("dungeon") == INSIDE_BOSS and p.get("inner")), None)
    if not boss:
        say(False, f"the boss of {INSIDE_BOSS} with its place inside")
        return
    x, y, h = boss["inner"]
    r, path = follow("inside boss", {"name": boss.get("name") or "Boss", "x": x, "y": y, "h": h, "map": boss["map"]})
    end = path["points"][-1] if path and path["found"] and not path.get("via") else None
    say(bool(end) and abs(end[2] - h) <= INSIDE_AT_M and path.get("ends_off_m") is None,
        f"a route to the boss of {boss.get('in') or INSIDE_BOSS} ({boss.get('name')}): a walking path through the door to it",
        (f"{path['length_m']:.0f} m on foot against {path['straight_m']:.0f} m straight, ends at height {end[2]:.0f} (the boss: {h:.0f})"
         if end else json.dumps(path and (path.get("reason") or path.get("via")))))
    time.sleep(1.5)
    t = (call("GET", "/api/guide") or {}).get("target") or {}
    say(t.get("on_player_map") is True and len(t.get("path") or []) > 3 and bool(t.get("path_heights")),
        "the in-game guide leads along that path, with its heights",
        json.dumps({k: t.get(k) for k in ("name", "map", "on_player_map", "path_heights", "distance_m")})
        + f", {len(t.get('path') or [])} path points")
    with open(OUT + ".inside", "w") as f:
        f.write(f"{x:.0f} {y:.0f}\n")
def shadow():
    _, by_name = graces()
    pt = lambda p: f"{p['x']:.1f},{p['y']:.1f},{p['h']:.1f},{p['map']}"
    slowest = 0
    for a_name, b_name, want, needs in SHADOW:
        a, b = by_name.get(a_name), by_name.get(b_name)
        if not a or not b:
            say(False, f"{a_name} and {b_name}: in the places list")
            continue
        t = time.time()
        legs = call("GET", f"/api/path/plan?map={a['map']}&points={pt(a)};{pt(b)}")["legs"]
        ms = (time.time() - t) * 1000
        slowest = max(slowest, ms)
        then = [l["then"] for l in legs if l.get("then")]
        asked = "; ".join(sorted({v["needs"] for v in then if v.get("needs")}))
        end = legs[-1]["points"][-1] if legs and legs[-1].get("points") else [0, 0, 0]
        ok = (bool(legs) and all(l["found"] for l in legs) and legs[0]["map"] == a["map"] and legs[-1]["map"] == b["map"]
              and abs(end[0] - b["x"]) < 40 and abs(end[1] - b["y"]) < 40
              and (len(end) < 3 or abs(end[2] - b["h"]) <= 12)
              and in_order([v["kind"] for v in then], want) and (needs is None or needs in asked))
        say(ok, f"{a_name} ({a['map']}) to {b_name} ({b['map']}): a walking path"
            + (f" through {', '.join(want)}" if want else " on foot alone") + (f", needing {needs}" if needs else ""),
            (f"{sum(l['length_m'] for l in legs):.0f} m on foot in {len(legs)} parts; "
             + (", ".join(f"{v['kind']} {v['dir']}" for v in then) or "no connection")
             + f"; needs: {asked or 'nothing'}; answered in {ms:.0f} ms") if legs else "no path")
    say(slowest < 1500, "the searches in the Realm of Shadow are answered quickly", f"slowest {slowest:.0f} ms")
    # For the screenshots: a route from the cocoon into the Realm of
    # Shadow, its paths drawn on both maps.
    wp = lambda p: {"name": p["name"], "x": p["x"], "y": p["y"], "map": p["map"], "h": p["h"]}
    stops = [by_name[n] for n in (COCOON, SHADOW_HOME, "Shadow Keep Main Gate", "Castle Watering Hole")]
    r = call("POST", "/api/routes", {"name": "Depth check into the Realm of Shadow", "radius_m": 5,
                                     "waypoints": [wp(p) for p in stops]})
    call("POST", "/api/active", {"route": r["id"]})


if PHASE == "doors":
    doors()
elif PHASE == "inside":
    inside()
elif PHASE == "shadow":
    shadow()
elif PHASE == "joined":
    joined()
elif PHASE == "back":
    back()
elif PHASE == "follow":
    # A route to one grace from where the character stands, for a screenshot.
    p = graces()[1][sys.argv[4]]
    follow(p["name"], {"name": p["name"], "x": p["x"], "y": p["y"], "map": p["map"], "h": p["h"]})
elif PHASE == "cross":
    cross()
else:
    clean()
