"""Summary of a scripted run: map, position, tour and self-test results.

    python3 -I scripts/run-test-summary.py <run folder>

Reads the *.out files scripts/run-test.sh saved from the DLL's server.
"""
import json
import os
import sys

run = sys.argv[1]


def load(name):
    try:
        with open(os.path.join(run, name)) as f:
            return json.load(f)
    except (OSError, ValueError):
        return None


m = load("map.out") or {}
for name, st in (m.get("maps") or {"overworld": m}).items():
    print(
        f"map {name}: {st.get('state', 'no answer')} build={st.get('build')} tiles {st.get('done')}/{st.get('total')}"
        f" image={st.get('image_px')}px min_zoom={st.get('min_zoom')} error={st.get('error')}"
    )
for name, path in (("0/14_28", "tile.out"), ("underground/0/19_24", "tile-underground.out"),
                   ("dlc/0/17_23", "tile-dlc.out")):
    try:
        with open(os.path.join(run, path), "rb") as f:
            tile = f.read()
    except OSError:
        tile = b""
    kind = "JPEG" if tile[:2] == b"\xff\xd8" else "not a JPEG"
    print(f"tile {name}: {kind} ({len(tile)} bytes)")

p = load("position.out")
if p:
    print(f"position: {p['status']} {p['layer']} block {p['block']} map {p.get('map')}")
else:
    print("position: no answer")


def pair(v):
    return "-" if v is None else f"({v[0]:.1f}, {v[1]:.1f})"


tour = load("tour.out")
if tour:
    print(f"tour: passed={tour['passed']} finished={tour['finished']} places={len(tour['places'])}")
    for t in tour["places"]:
        err = "-" if t["error_px"] is None else f"{t['error_px']:.2f}"
        print(
            f"  {t['grace']:>9} {t['grace_block']} frame {t['frame']} block {t['block']}"
            f" found {t.get('map_name') or '-'} {pair(t['map'])}"
            f" expected {t.get('expected_map_name') or '-'} {pair(t['expected_map'])} err {err} m"
            f" {'PASS' if t['passed'] else 'FAIL'} {t['note']}"
        )

# The walking paths: their state, and at each tour place the path from
# there to the route's next waypoint against the straight line.
pv = load("path.out")
if pv:
    st = pv["status"]
    print(f"paths: {st['state']} maps {','.join(st.get('maps') or [])}"
          + (f" error {st['error']}" if st.get("error") else ""))
try:
    with open(os.path.join(run, "paths.out")) as f:
        lines = [ln for ln in f.read().splitlines() if ln.strip()]
except OSError:
    lines = []
for ln in lines:
    v = json.loads(ln)
    p = v.get("path")
    if not p:
        print(f"  place {v['place']:>2}: no path ({v['status']['state']})")
        continue
    t = p["target"]
    how = (f"{p['length_m']:.0f} m on foot, {p['straight_m']:.0f} m straight"
           f" ({p['length_m'] / max(p['straight_m'], 1):.2f}x), {len(p['points'])} points, {p['millis']:.1f} ms"
           if p["found"] else f"none ({p['reason']}), {p['straight_m']:.0f} m straight")
    print(f"  place {v['place']:>2} -> waypoint {t['waypoint']} {t['name']!r} on {t['map']}: {how}")

# The walk test: per case the path, the points checked and those failed.
walk = load("walk.out")
if walk:
    print(f"walk: finished={walk['finished']} points checked {walk['checked']}, failed {walk['failed']}"
          f", held back or sent back by the game {walk.get('held', 0)}")
    st = walk.get("stray")
    if st and st["note"]:
        print(f"  leaving the path: not measured: {st['note']}")
    elif st:
        sec = lambda v: "never" if v is None else f"{v:.1f} s"
        m = lambda v: "?" if v is None else f"{v:.1f} m"
        print(f"  leaving the path: {st['along_m']:.0f} m along it: {st['searches_along']} searches"
              f" (farthest off it {st['off_along_m']:.1f} m); then aside: more than 7 m off after"
              f" {sec(st['left_after_s'])}, a new path {sec(st['found_again_after_s'])} later"
              f" ({m(st['off_then_m'])} off the old one by then, {m(st['off_new_m'])} off the new one"
              f" half a second on); in {st['aside_s']:.1f} s beside it {st['searches_aside']} searches,"
              f" {st['new_paths_aside']} new paths, {st['kept_same_aside']} dropped as the old way again")
    for c in walk["cases"]:
        if c["note"] and not c["points"]:
            print(f"  {c['label']:<20} grace {c['grace']}: {c['note']}")
            continue
        if c["note"]:
            print(f"  {c['label']:<20} grace {c['grace']}: {c['note']}")
        print(f"  {c['label']:<20} grace {c['grace']} on {c['map']}: {c['length_m']:.0f} m on foot"
              f" ({c['straight_m']:.0f} m straight), {c['checked']} points checked, {c['failed']} failed"
              + (f", {c['held']} held back or sent back by the game" if c.get("held") else "")
              + (f", {c['unchecked']} not checked" if c.get("unchecked") else "")
              + (f", steep climbs at {', '.join(f'{a:.0f} m (+{r:.1f} m)' for a, r in c['steep'])}" if c["steep"] else ""))
        hits = [p for p in c["points"] if p["passed"] and "HP" in p["note"]]
        if hits:
            print(f"      {len(hits)} points passed but the character was hit there (enemies)")
        for p in c["points"]:
            if not p["passed"]:
                f = p["found"]
                where = f"found ({f[0]:.0f}, {f[1]:.0f}) h {f[2]:.1f}" if f else "not found"
                ground = f", ground h {p['ground']:.1f}" if p.get("ground") is not None else ""
                print(f"      at {p['along_m']:.0f} m ({p['at'][0]:.0f}, {p['at'][1]:.0f}) h {p['at'][2]:.1f}{ground}: {p['note']}; {where}")

data = load("data.out")
if data:
    active = next((x for x in data["routes"] if x["id"] == data["active"]), None)
    print(f"data: {len(data['routes'])} routes, {len(data['markers'])} markers, active {data['active']},"
          f" problems {data['problems']}")
    if active:
        done = {d["waypoint"]: d["state"] for d in active["progress"]}
        marks = "".join({"reached": "R", "skipped": "S"}.get(done.get(w["id"]), ".") for w in active["waypoints"])
        print(f"route {active['id']}: {marks} (R reached, S skipped, . pending) next {active['next']}")
        for w in active["waypoints"]:
            print(f"  {w['id']:>3} {done.get(w['id'], 'pending'):<8} {w.get('map', 'overworld'):<11}"
                  f" ({w['x']:.0f}, {w['y']:.0f}) {w['name']}")

r = load("selftest.out")
if r:
    print(f"self-test: passed={r['passed']} finished={r['finished']} note={r['note']} start={r['start_block']}")
    for h in r["hops"]:
        req = ",".join(f"{v:g}" for v in h["requested"])
        mea = ",".join(f"{v:.1f}" for v in h["measured"])
        print(
            f"  hop ({req}) measured ({mea}) err {h['horizontal_error_m']:.2f} m"
            f" {'PASS' if h['passed'] else 'FAIL'}  block {h['block_before']} -> {h['block_after']}"
            f"  frame {h['frame_after']}"
            f"  chunk {[round(v) for v in h['chunk_before']]} -> {[round(v) for v in h['chunk_after']]}"
        )
