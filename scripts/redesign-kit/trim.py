#!/usr/bin/env python3
"""Cuts the recorded answers down to a small part of the game for the
redesign kit: central Limgrave (the walk, the route), ten questlines, the
items, merchants and places there, and every second position of the walk.
Writes the small recording and the icon ids and place symbols it still
uses.

    python3 -I trim.py <recorded.json> <out.json>
"""
import json, sys

src, out = sys.argv[1:3]
rec = json.load(open(src))
A = rec["answers"]
X0, X1, Y0, Y1 = 3000, 4700, 6300, 7800  # overworld pixels
LINES = ["ranni", "blaidd", "boc", "patches", "roderika", "gostoc", "irina", "kenneth", "varre", "alexander"]

def inside(p):
    return p.get("map") == "overworld" and p.get("x") is not None and X0 <= p["x"] <= X1 and Y0 <= p["y"] <= Y1

def load(k):
    return json.loads(A[k]["body"])

def store(k, v):
    A[k]["body"] = json.dumps(v, separators=(",", ":"))

icon_ids = set()
def icons_in(o):
    if isinstance(o, dict):
        for k, v in o.items():
            if k in ("ic", "pic") and isinstance(v, int):
                icon_ids.add(v)
            else:
                icons_in(v)
    elif isinstance(o, list):
        for v in o:
            icons_in(v)

# Quests: the chosen lines and their NPCs.
q = load("/api/quests/list")
q["lines"] = [l for l in q["lines"] if l["id"] in LINES]
npc_ids = {n for l in q["lines"] for n in l["npcs"]} | {s.get("npc") for l in q["lines"] for s in l["steps"]}
q["npcs"] = [n for n in q["npcs"] if n["id"] in npc_ids]
reward_flags = {r["flag"] for l in q["lines"] for r in l.get("rewards", [])}
store("/api/quests/list", q)
icons_in(q["lines"])

# Items: in the area, in its dungeons, or a kept line's reward.
it = load("/api/items/list")
dungeons = {d["id"] for d in it["dungeons"] if inside(d)}
it["dungeons"] = [d for d in it["dungeons"] if d["id"] in dungeons]
it["entries"] = [e for e in it["entries"]
                 if e["flag"] in reward_flags or any(inside(p) or p.get("dungeon") in dungeons for p in e.get("places", []))]
it["merchants"] = [m for m in it["merchants"] if any(inside(p) for p in m.get("places", []))]
shops = {s["shop"] for m in it["merchants"] for s in m.get("sells", [])}
it["shops"] = [s for s in it["shops"] if s["id"] in shops]
keys = {f"{i['t']}:{i['id']}" for e in it["entries"] for i in e["items"]} | \
       {f"{w['t']}:{w['id']}" for s in it["shops"] for w in s["wares"]} | \
       {f"{i['t']}:{i['id']}" for l in q["lines"] for r in l.get("rewards", []) for i in r["items"]}
it["texts"] = {k: v for k, v in it["texts"].items() if k in keys}
it["graces_inside"] = {k: v for k, v in it["graces_inside"].items() if any(k.startswith(d.replace("m", "").replace("_", "")) for d in dungeons)} or it["graces_inside"]
store("/api/items/list", it)
icons_in(it["entries"]); icons_in(it["shops"])
icon_ids |= set(it["category_icons"].values())

# The details of those items (the bosses' and skills' stay: small).
dk = next(k for k in A if k.startswith("/api/details?"))
de = load(dk)
de["items"] = {k: v for k, v in de["items"].items() if k in keys}
store(dk, de)
icons_in(de["bosses"])

# Places: the area's, and the other maps' graces.
pl = load("/api/places/list")
pl["places"] = [p for p in pl["places"] if inside(p) or (p["map"] != "overworld" and p["kind"] == "grace")]
store("/api/places/list", pl)
symbols = {p["icon"] for p in pl["places"] if isinstance(p.get("icon"), int)}

# The logbook's own icons (equipment).
icons_in(load("/api/logbook"))
for e in rec["events"]:
    if e[1] == "logbook":
        icons_in(json.loads(e[2]))

# The walk: every second position.
n = 0
events = []
for e in rec["events"]:
    if e[1] == "position":
        n += 1
        if n % 2:
            continue
    events.append(e)
rec["events"] = events
rec["icon_ids"] = sorted(icon_ids)
rec["symbols"] = sorted(symbols)
rec["area"] = [X0, X1, Y0, Y1]
json.dump(rec, open(out, "w"))
print(f"{len(q['lines'])} lines, {len(it['entries'])} item entries, {len(it['merchants'])} merchants, {len(pl['places'])} places, "
      f"{len(icon_ids)} icons, {len(symbols)} symbols, {len(events)} events")
