#!/usr/bin/env python3
"""Ways asked of the running mod, with their times and the game's memory.

    WALK=1 GUIDE=1 WALK_CASES="elleh 61423600 overworld 3732 6950" \\
        GUIDE_SPIKES="script draw-ways.py" scripts/run-test.sh

Runs in place of walk-guide.py (run-test.sh gives port and run folder, and
gamescope's PID in GS_PID). After the walk case it asks `/api/path/plan`
for the ways of WAYS, each twice (the first search and the next one), and
reads the frames the game made meanwhile and its memory. Prints
PASS/FAIL/INFO lines and writes ways.json into the run folder. Asks only:
the character stays where it is, nothing is saved.
"""
import json
import os
import re
import sys
import time
import urllib.request

PORT, RUN = int(sys.argv[1]), sys.argv[2]
BASE = f"http://127.0.0.1:{PORT}"
# name, from (x, y, height, map), to. Sites of Grace.
STEP = (3699.2, 7350.5, 90.7, "overworld")
ELLEH = (3671.3, 7216.7, 91.0, "overworld")
GATEFRONT = (3725.6, 6929.8, 110.7, "overworld")
SHACK = (3472.8, 6767.0, 204.6, "overworld")
WAYS = [
    ("south: The First Step to the Church of Elleh", STEP, ELLEH),
    ("south: Church of Elleh to Gatefront", ELLEH, GATEFRONT),
    ("south: Gatefront to Stormhill Shack", GATEFRONT, SHACK),
    ("south: Stormhill Shack to Margit", SHACK, (3302.8, 6828.9, 271.8, "overworld")),
    ("south: Stormveil's main gate to Rampart Tower", (3235.3, 6790.1, 295.0, "overworld"), (3069.1, 6697.4, 372.1, "overworld")),
    ("south: Agheel Lake North to Fort Haight West", (3888.0, 6983.9, 88.8, "overworld"), (4599.6, 7340.0, 20.8, "overworld")),
    ("south: The First Step to Murkwater Cave", STEP, (4010.5, 6986.0, 52.2, "overworld")),
    ("south: The First Step to the Church of Pilgrimage", STEP, (3857.3, 7695.9, 88.8, "overworld")),
    ("south: Church of Pilgrimage to Castle Morne Rampart", (3857.3, 7695.9, 88.8, "overworld"), (4305.3, 8158.8, 43.3, "overworld")),
    ("south: Castle Morne Lift to Morne Moangrave", (4072.4, 8578.9, 14.3, "overworld"), (3936.9, 8844.6, 0.5, "overworld")),
    ("edge: Lake-Facing Cliffs to Liurnia Lake Shore", (2960.2, 6343.1, 337.7, "overworld"), (2732.1, 6156.8, 238.2, "overworld")),
    ("edge: Godrick the Grafted to Laskyar Ruins", (3098.6, 6465.2, 347.7, "overworld"), (2609.0, 5939.5, 237.4, "overworld")),
    ("edge: Third Church of Marika to Rotview Balcony", (4634.4, 6712.2, 3.5, "overworld"), (4841.4, 6337.2, 171.0, "overworld")),
    ("underground: Mistwood Outskirts to Siofra River Bank", (4346.2, 6931.8, 26.2, "overworld"), (4939.9, 6928.3, -405.0, "underground")),
]
# How near its goal a way must end, metres on the ground.
NEAR_M = 15.0


def say(ok, text):
    print(f"{'PASS' if ok else 'FAIL'}  ways: {text}", flush=True)


def get(path, wait=60):
    with urllib.request.urlopen(BASE + path, timeout=wait) as r:
        return json.load(r)


def game():
    """The game's process: the largest one named eldenring.exe under this gamescope."""
    parents, names = {}, {}
    for d in os.listdir("/proc"):
        if d.isdigit():
            try:
                s = open(f"/proc/{d}/stat").read()
                parents[int(d)] = int(s[s.rindex(")") + 2:].split()[1])
                names[int(d)] = open(f"/proc/{d}/cmdline", "rb").read()
            except (OSError, ValueError):
                pass
    top, best = int(os.environ.get("GS_PID", "0")), (0, None)
    for p, name in names.items():
        q = p
        while q in parents and q != top:
            q = parents[q]
        if q == top and b"eldenring.exe" in name.lower():
            best = max(best, (memory(p).get("VmRSS", 0), p))
    return best[1]


def memory(pid):
    try:
        t = open(f"/proc/{pid}/status").read()
        return {k: int(v) // 1024 for k, v in re.findall(r"(VmRSS|VmHWM):\s+(\d+) kB", t)}
    except (OSError, TypeError):
        return {}


def frames(seconds):
    a, t = get("/api/position")["frame"], time.time()
    time.sleep(seconds)
    return (get("/api/position")["frame"] - a) / (time.time() - t)


end = time.time() + 1500
while time.time() < end:
    try:
        if get("/api/walk").get("finished"):
            break
    except (OSError, ValueError):
        pass
    time.sleep(2)
else:
    say(False, "the walk case did not finish")
    sys.exit(1)

pid, said, out = game(), [], []
for f in os.listdir(RUN):
    if f.endswith(".log"):
        said += [l.strip() for l in open(os.path.join(RUN, f), errors="replace") if "graph read" in l or "calculated network" in l]
say(any("calculated network in" in l for l in said), "the calculated network is in")
for l in said:
    print("INFO  " + l[-220:])
print(f"INFO  memory before (MB): {memory(pid)}; frames per second at rest: {frames(10):.1f}", flush=True)
start, first = time.time(), get("/api/position")["frame"]
for name, a, b in WAYS:
    at = lambda p: f"{p[0]},{p[1]},{p[2]},{p[3]}"
    ms = []
    for _ in range(2):
        t = time.time()
        try:
            legs = get(f"/api/path/plan?map={a[3]}&points={at(a)};{at(b)}")["legs"]
        except (OSError, ValueError) as e:
            legs = []
            print(f"INFO  {name}: {e}")
        ms.append(round((time.time() - t) * 1000))
    last = legs[-1]["points"][-1] if legs and legs[-1].get("points") else None
    found = bool(last) and all(l["found"] for l in legs) and legs[-1]["map"] == b[3]
    off = ((last[0] - b[0]) ** 2 + (last[1] - b[1]) ** 2) ** 0.5 if last else None
    then = [l["then"]["kind"] for l in legs if l.get("then")]
    m = sum(l.get("length_m") or 0 for l in legs)
    say(found and off <= NEAR_M, f"{name}: " + (f"{m:.0f} m, {', '.join(then) or 'no ride'}, ends {off:.1f} m from it, {ms[0]} ms then {ms[1]} ms" if last else "no way"))
    out.append({"name": name, "found": found, "length_m": m, "rides": then, "off_m": off, "ms": ms, "legs": legs})
rate = (get("/api/position")["frame"] - first) / (time.time() - start)
print(f"INFO  memory after (MB): {memory(pid)}; frames per second while searching: {rate:.1f}")
json.dump(out, open(os.path.join(RUN, "ways.json"), "w"))
