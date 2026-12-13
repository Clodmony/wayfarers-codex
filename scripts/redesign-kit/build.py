#!/usr/bin/env python3
"""Builds the Wayfarer’s Codex demo site: the page's own files from web/,
the recorded answers (recorded.json) and the stand-in server
(demo-shim.js), the map tiles, icons and place symbols of a game-built data
folder. Opens from disk: index.html.

    python3 -I build.py <repo> <game data folder> <recorded.json> <out folder>
"""
import json, os, re, shutil, sys

repo, game, recorded, out = sys.argv[1:5]
here = os.path.dirname(os.path.abspath(__file__))
web = os.path.join(repo, "web")
shutil.rmtree(out, ignore_errors=True)
os.makedirs(out)

# Absolute addresses of files become relative to index.html; the server's
# (/api, /events) stay and the stand-in answers them.
FILES = r"(map|icons|places/symbol|vendor)"
def relative(text):
    text = re.sub(r'(["\'`(])/' + FILES + r'\b', r"\1\2", text)
    return text

for name in sorted(os.listdir(web)):
    src = os.path.join(web, name)
    if name in ("pair.html", "pair.js"):
        continue
    if name == "vendor":
        os.makedirs(os.path.join(out, "vendor"))
        for f in ("leaflet.js", "leaflet.css"):
            shutil.copy(os.path.join(src, "leaflet", f), os.path.join(out, "vendor", f))
        continue
    if os.path.isdir(src):
        shutil.copytree(src, os.path.join(out, name))
        continue
    text = open(src, encoding="utf-8").read()
    if name.endswith((".js", ".css")):
        text = relative(text)
    if name == "index.html":
        text = re.sub(r'(href|src)="/(?!/)', r'\1="', text)
        first = text.index('<script src="vendor/leaflet.js">')
        text = text[:first] + '<script src="demo-data.js"></script>\n  <script src="demo-shim.js"></script>\n  ' + text[first:]
        # The demo's badge beside the title (as the stage 40 design has it).
        text = text.replace("</h1>", '</h1>\n      <span class="demo-badge" title="Made-up progress; changes last until the page is reloaded">Demo</span>', 1)
        text = text.replace("</head>", '  <style>.demo-badge{background:#292a2f;padding:3px 6px;font-size:9px;font-weight:700;color:#babcc6;'
                            'letter-spacing:.08em;text-transform:uppercase;border-radius:5px}'
                            '@media (max-width:935px){.demo-badge{font-size:8px}}@media (max-width:370px){.demo-badge{display:none}}</style>\n</head>', 1)
    open(os.path.join(out, name), "w", encoding="utf-8").write(text)

# The recorded answers, without this computer's details.
rec = json.load(open(recorded))
answers = rec["answers"]
lan = json.loads(answers["/api/lan"]["body"])
lan.update(addresses=["192.168.0.10"], port=47811, now_ms=None)
answers["/api/lan"]["body"] = json.dumps(lan)
answers.pop("/api/lan/qr.svg", None)
for k in [k for k in answers if k.startswith("/api/icon?")]:
    answers.pop(k)
from PIL import Image
full = json.load(open(os.path.join(game, "icons", "items.json")))
pos = {i: n for n, i in enumerate(full["ids"])}
# The test server's made-up equipment icons are not the game's: a weapon's
# and a shield's of the kept items instead.
items_list = json.loads(answers["/api/items/list"]["body"])
def first_ic(cat):
    return next(i["ic"] for e in items_list["entries"] for i in e["items"] if i["cat"] == cat and i["ic"] in pos)
swap = {700: first_ic("weapons"), 701: first_ic("shields")}
def fix_equipment(ov):
    icons_of = ((ov or {}).get("character") or {}).get("equipment_icons") or {}
    for k, v in icons_of.items():
        if v not in pos:
            icons_of[k] = swap.get(v, swap[700])
    return ov
answers["/api/logbook"]["body"] = json.dumps(fix_equipment(json.loads(answers["/api/logbook"]["body"])))
for e in rec["events"]:
    if e[1] == "logbook":
        e[2] = json.dumps(fix_equipment(json.loads(e[2])))
keep = sorted(set(i for i in rec["icon_ids"] if i in pos) | set(swap.values()))
COLS = 24
icons = dict(full, ids=keep, cols=COLS, missing=[])
sheets = []
for s in full["sheets"]:
    cell = s["cell"]
    big = Image.open(os.path.join(game, "icons", s["file"]))
    rows = -(-len(keep) // COLS)
    small = Image.new("RGBA", (COLS * cell, rows * cell))
    for n, i in enumerate(keep):
        k = pos[i]
        x, y = (k % full["cols"]) * cell, (k // full["cols"]) * cell
        small.paste(big.crop((x, y, x + cell, y + cell)), ((n % COLS) * cell, (n // COLS) * cell))
    sheets.append((s["file"], small))

data = {"answers": answers, "events": rec["events"], "icons": icons}
# The page's own files only (the kit's README tells the rest).
with open(os.path.join(out, "demo-data.js"), "w", encoding="utf-8") as f:
    f.write("// Recorded from a test server with made-up progress (Wayfarer’s Codex demo).\nwindow.DEMO = ")
    json.dump(data, f, separators=(",", ":"))
    f.write(";\n")
shutil.copy(os.path.join(here, "demo-shim.js"), os.path.join(out, "demo-shim.js"))

# The pictures: tiles of the three maps, the icon sheets, the place symbols.
X0, X1, Y0, Y1 = rec["area"]
def tiles(src, dst, whole_to, close):
    for z in sorted(os.listdir(src)):
        if not os.path.isdir(os.path.join(src, z)):
            continue
        zi = int(z)
        span = 256 * 2 ** -zi  # map pixels a tile covers
        os.makedirs(os.path.join(dst, z), exist_ok=True)
        for f in os.listdir(os.path.join(src, z)):
            x, y = map(int, f.split(".")[0].split("_"))
            ok = zi <= whole_to or (close and X0 - span <= x * span <= X1 and Y0 - span <= y * span <= Y1)
            if ok:
                shutil.copy(os.path.join(src, z, f), os.path.join(dst, z, f))
tiles(os.path.join(game, "map"), os.path.join(out, "map"), -3, True)
tiles(os.path.join(game, "map-underground"), os.path.join(out, "map", "underground"), -1, False)
tiles(os.path.join(game, "map-dlc"), os.path.join(out, "map", "dlc"), -1, False)
os.makedirs(os.path.join(out, "icons"))
for f, img in sheets:
    img.save(os.path.join(out, "icons", f), optimize=True)
os.makedirs(os.path.join(out, "places", "symbol"))
for n in rec["symbols"]:
    if os.path.exists(os.path.join(game, "symbols", f"{n}.png")):
            shutil.copy(os.path.join(game, "symbols", f"{n}.png"), os.path.join(out, "places", "symbol", f"{n}.png"))

shutil.copy(os.path.join(here, "kit-readme.md"), os.path.join(out, "README.md"))
print("built", out)
