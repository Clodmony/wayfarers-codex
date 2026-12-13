"""Writes THIRD-PARTY-NOTICES.txt for the release.

    python3 -I scripts/notices.py <cargo metadata JSON> <repo root> <out file>

Lists every crate linked into wayfarers_codex.dll and the Windows release's
install.exe (the normal dependencies of codex-dll and codex-install for the
Windows target, as Cargo.lock pins them; proc-macro crates
run only at build time and are left out) with its licence and the licence
texts it ships, then the other things in the release that are not ours:
Leaflet (embedded in the DLL's page), the fromsoftware-rs non-AI terms, the
Rust standard library and the MinGW-w64 runtime. Identical licence texts are
printed once. Paths are never printed, only crate names and versions.
"""

import hashlib
import json
import os
import re
import sys

meta_path, root, out_path = sys.argv[1:4]
meta = json.load(open(meta_path))
packages = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
OURS = {"codex-dll", "codex-core", "codex-map", "codex-items", "codex-install"}

roots = [p["id"] for p in meta["packages"] if p["name"] in ("codex-dll", "codex-install")]
linked, stack = set(), list(roots)
while stack:
    pid = stack.pop()
    if pid in linked:
        continue
    linked.add(pid)
    for dep in nodes[pid]["deps"]:
        if not any(k["kind"] is None for k in dep["dep_kinds"]):
            continue
        p = packages[dep["pkg"]]
        if any("proc-macro" in t["kind"] for t in p["targets"]):
            continue
        stack.append(dep["pkg"])

LICENCE_FILE = re.compile(r"^(licen[cs]e|copying|unlicense|notice)", re.I)


def licence_files(crate_dir, stop_at_git_root):
    """Licence files of a crate; for a crate inside a git checkout with none
    of its own, those at the top of the checkout."""
    d = crate_dir
    while True:
        found = sorted(f for f in os.listdir(d) if LICENCE_FILE.match(f) and os.path.isfile(os.path.join(d, f)))
        if found:
            return [os.path.join(d, f) for f in found]
        parent = os.path.dirname(d)
        if not stop_at_git_root or parent == d or os.path.exists(os.path.join(d, ".git")) \
                or os.path.exists(os.path.join(d, "Cargo.lock")):
            return []
        d = parent


def copyright_lines(crate_dir):
    """Copyright lines from a crate's sources, for crates without a licence
    file."""
    lines = []
    for base, _, files in os.walk(crate_dir):
        for f in sorted(files):
            if not f.endswith(".rs"):
                continue
            try:
                head = open(os.path.join(base, f), encoding="utf-8", errors="replace").read(4000)
            except OSError:
                continue
            for line in head.splitlines():
                m = re.search(r"(Copyright\b.*)", line)
                if m and m.group(1).strip() not in lines:
                    lines.append(m.group(1).strip().rstrip("*/ ").strip())
    return lines[:5]


texts = {}  # sha256 -> (title, text)
uses = {}  # sha256 -> [crate names]
rows = []
for pid in sorted(linked, key=lambda i: (packages[i]["name"], packages[i]["version"])):
    p = packages[pid]
    if p["name"] in OURS:
        continue
    crate_dir = os.path.dirname(p["manifest_path"])
    from_git = (p.get("source") or "").startswith("git+")
    files = licence_files(crate_dir, from_git)
    label = f"{p['name']} {p['version']}"
    source = "git: " + re.sub(r"[?#].*", "", p["source"][4:]) if from_git else "crates.io"
    note = ""
    if not files:
        cr = copyright_lines(crate_dir)
        note = "no licence file in the package; " + ("; ".join(cr) if cr else "see the licence named")
    rows.append((label, p["license"] or "?", source, note))
    for f in files:
        text = open(f, encoding="utf-8", errors="replace").read().strip() + "\n"
        h = hashlib.sha256(text.encode()).hexdigest()
        texts.setdefault(h, (os.path.basename(f), text))
        uses.setdefault(h, []).append(label)

out = []
w = out.append
w("Wayfarer’s Codex: third-party notices")
w("=" * 36)
w("")
w("Wayfarer’s Codex itself is licensed under MIT OR Apache-2.0 (LICENSE-MIT,")
w("LICENSE-APACHE). wayfarers_codex.dll (and install.exe in the Windows")
w("release) also contain the software listed below; each part keeps its own")
w("licence, reproduced in this file.")
w("")
w("wayfarers_codex.dll is based in part on the work of the Independent JPEG")
w("Group (through the jpeg-encoder crate).")
w("")
w("No FromSoftware files are part of this release. The map is built on the")
w("player's PC from the player's own game files. me3 (the mod loader) and")
w("Seamless Co-op are not included; players install them themselves.")
w("")
w("1. Leaflet 1.9.4 (map library, embedded in the DLL's web page)")
w("   BSD-2-Clause, https://leafletjs.com")
w("")
w(open(os.path.join(root, "web/vendor/leaflet/LICENSE"), encoding="utf-8").read().strip())
w("")
w("2. fromsoftware-rs (game structures; crates eldenring, fromsoftware-shared,")
w("   fromsoftware-shared-stl), https://github.com/vswarte/fromsoftware-rs")
w("   The crates declare MIT OR Apache-2.0. The repository's licence files add")
w("   terms on the use of the code for AI training; they are reproduced in")
w("   section 5 under LICENSE-MIT-NON-AI and LICENSE-ASL2-NON-AI and apply to")
w("   that code as part of this release.")
w("")
w("3. The Rust standard library (MIT OR Apache-2.0, https://www.rust-lang.org)")
w("   and the MinGW-w64 runtime start-up code linked by the Rust toolchain")
w("   (mostly ZPL-2.1 and public domain; libgcc under GPL-3.0 with the GCC")
w("   Runtime Library Exception), https://www.mingw-w64.org")
w("")
w("4. Rust crates linked into wayfarers_codex.dll and install.exe (from Cargo.lock)")
w("")
width = max(len(r[0]) for r in rows)
for label, lic, source, note in rows:
    w(f"   {label.ljust(width)}  {lic}  ({source})")
    if note:
        w(f"   {''.ljust(width)}  {note}")
w("")
w("5. Licence texts shipped by these crates")
w("")
for h, (title, text) in sorted(texts.items(), key=lambda kv: (kv[1][0].lower(), uses[kv[0]][0])):
    names = ", ".join(sorted(set(uses[h])))
    w("-" * 78)
    w(f"{title}: {names}")
    w("-" * 78)
    w(text)
w("-" * 78)
w("Crates marked \"no licence file in the package\" are under the licence they")
w("name; the MIT and Apache-2.0 texts are in LICENSE-MIT and LICENSE-APACHE")
w("(with the copyright lines given above for those crates).")

result = "\n".join(out) + "\n"
home = os.path.expanduser("~")
if home and home != "/" and home in result:
    sys.exit("notices: a local path slipped into the notices")
with open(out_path, "w", encoding="utf-8") as f:
    f.write(result)
print(f"notices: {len(rows)} crates, {len(texts)} distinct licence texts")
