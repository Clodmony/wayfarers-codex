"""Checks that the supported game versions agree everywhere.

    cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-gnu \
        | python3 -I scripts/check-versions.py <repo root>

The pinned fromsoftware-rs has fixed addresses for some game versions
(`eldenring/src/rva.rs`: `(LANG_ID_EN, "2.7.2.0")`, ...). The DLL's list
(`crates/codex-core/src/game_version.rs`, `SUPPORTED`) must be the same,
and so must install.sh's `SUPPORTED_VERSIONS`. install.sh's
`CODEX_VERSION` must be the crates' version (it names the release in the
copies of the player's profile entries, as the DLL and install.exe do).
"""

import json
import os
import re
import sys

root = sys.argv[1]
meta = json.load(sys.stdin)
crate = next(p for p in meta["packages"] if p["name"] == "eldenring")
rva = open(os.path.join(os.path.dirname(crate["manifest_path"]), "src", "rva.rs")).read()
lang = {"LANG_ID_EN": "LANG_EN", "LANG_ID_JP": "LANG_JP"}
theirs = {(lang.get(l, l), v) for l, v in re.findall(r'\((LANG_ID_\w+),\s*"([\d.]+)"\)\s*=>', rva)}

core = open(os.path.join(root, "crates/codex-core/src/game_version.rs")).read()
table = core[core.index("pub const SUPPORTED"):]
table = table[: table.index("];")]
ours = {(l, v) for v, l in re.findall(r'version:\s*"([\d.]+)",\s*language:\s*(\w+),', table)}

install = open(os.path.join(root, "dist/install.sh")).read()
script = set(re.search(r'^SUPPORTED_VERSIONS="([^"]*)"', install, re.M).group(1).split())

release = next(p["version"] for p in meta["packages"] if p["name"] == "codex-dll")
codex = re.search(r'^CODEX_VERSION=(\S+)$', install, re.M)
codex = codex.group(1) if codex else None

print(f"fromsoftware-rs {crate['version']}: {sorted(theirs)}")
print(f"codex-core SUPPORTED: {sorted(ours)}")
print(f"install.sh SUPPORTED_VERSIONS: {sorted(script)}")
print(f"crates {release}, install.sh CODEX_VERSION {codex}")
ok = bool(theirs) and theirs == ours and script == {v for _, v in ours}
same_release = codex == release
print("check-versions:", "PASS" if ok and same_release else
      "FAIL the lists differ" if not ok else "FAIL install.sh's CODEX_VERSION is not the crates' version")
ok = ok and same_release
sys.exit(0 if ok else 1)
