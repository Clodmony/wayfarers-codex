"""Checks a release zip: exactly the expected files, nothing from the game.

    python3 -I scripts/check-release.py <wayfarers-codex-<version>.zip>
    python3 -I scripts/check-release.py <wayfarers-codex-<version>-linux.zip>    # the installer
    python3 -I scripts/check-release.py <wayfarers-codex-<version>-windows.zip>  # tests' zips
    python3 -I scripts/check-release.py --dll <wayfarers_codex.dll>   # its test code only

- The zip holds exactly the files on the allow-list below (anything else,
  such as game art, an extracted map, Seamless Co-op files or files from the
  game folder, fails the check).
- The release zip has one program, the DLL: no script and no .exe, whatever
  its name says (only the installer tests' zips have one).
- No file starts like a FromSoftware or image file (DCX, BND4/BHF4/BDF4,
  TPF, BHD5, DDS, JPEG, PNG, a save file).
- No local paths: nothing names a home folder.
- Unpacked, the mod starts without the installer: both profiles load our DLL
  and everything else by paths relative to themselves, files the zip holds
  (Seamless Co-op's ersc.dll is the player's own).
- No test code: no name of a test flag file, no mark of a test build, and no
  function that presses keys or moves the mouse (the `game-tests` feature of
  codex-dll, which only scripts/run-test.sh turns on).
- The DLL is a 64-bit Windows DLL, install.exe a 64-bit Windows console
  program, and the scripts and profiles are text.
Prints the file list with sizes; exit 1 on any problem.
"""

import os
import re
import sys
import tomllib
import zipfile

COMMON = {
    "wayfarers-codex/",
    "wayfarers-codex/wayfarers_codex.dll",
    "wayfarers-codex/wayfarers-codex.me3",
    "wayfarers-codex/wayfarers-codex-coop.me3",
    "wayfarers-codex/README.md",
    "wayfarers-codex/MANUAL.md",
    "wayfarers-codex/LICENSE-MIT",
    "wayfarers-codex/LICENSE-APACHE",
    "wayfarers-codex/THIRD-PARTY-NOTICES.txt",
}
INSTALLER = {"linux": "wayfarers-codex/install.sh", "windows": "wayfarers-codex/install.exe"}
# File starts of game archives, textures, images and saves.
FORBIDDEN_MAGIC = {
    b"DCX\0": "DCX archive",
    b"BND4": "BND4 binder (game files, saves)",
    b"BHF4": "BHF4 binder header",
    b"BDF4": "BDF4 binder data",
    b"BHD5": "BHD5 archive index",
    b"TPF\0": "TPF texture pack",
    b"DDS ": "DDS texture",
    b"\xff\xd8\xff": "JPEG image",
    b"\x89PNG": "PNG image",
}
# The DLL carries the calculated route network of the whole world: about 22 MB with the south, about 15 MB more with the rest.
MAX_SIZE = {"wayfarers-codex/wayfarers_codex.dll": 48 << 20, "wayfarers-codex/install.exe": 4 << 20}
DEFAULT_MAX = 1 << 20

# What only the scripted tests' code holds: its flag and report files all
# start with the mod's name and an underscore, as does crate::TEST_BUILD.
# (The release's own names: wayfarers_codex.dll, .log and the data folder.)
TEST_NAME = re.compile(rb"wayfarers_codex_[A-Za-z][A-Za-z_.]*")
INPUT_CALLS = [b"SendInput", b"keybd_event", b"mouse_event", b"SetWindowsHookEx"]


def test_code(data):
    """Why a program of ours is not fit for players: what it holds of the tests."""
    found = sorted({m.group().decode()[:48] for m in TEST_NAME.finditer(data)})
    found += [c.decode() for c in INPUT_CALLS if c in data]
    return found


if sys.argv[1] == "--dll":
    with open(sys.argv[2], "rb") as f:
        found = test_code(f.read())
    if found:
        print(f"check-release: FAIL test code in {os.path.basename(sys.argv[2])}: {', '.join(found)}")
        sys.exit(1)
    print(f"check-release: PASS no test code in {os.path.basename(sys.argv[2])}")
    sys.exit(0)

zpath = sys.argv[1]
kind = next((k for k in INSTALLER if zpath.endswith(f"-{k}.zip")), "release")
# Linux also has the Steam launch script (install.sh --steam).
ALLOWED = COMMON | ({INSTALLER[kind]} if kind in INSTALLER else set()) | ({"wayfarers-codex/steam-launch.sh"} if kind == "linux" else set())
problems = []
with zipfile.ZipFile(zpath) as z:
    names = z.namelist()
    if len(names) != len(set(names)):
        problems.append("duplicate entries")
    extra = sorted(set(names) - ALLOWED)
    absent = sorted(ALLOWED - set(names))
    if extra:
        problems.append(f"files not on the allow-list: {', '.join(extra)}")
    if absent:
        problems.append(f"files missing: {', '.join(absent)}")
    home = os.path.expanduser("~").encode()
    for info in z.infolist():
        name = info.filename
        print(f"  {info.file_size:>9}  {name}")
        if name.endswith("/"):
            continue
        data = z.read(name)
        if kind == "release" and name != "wayfarers-codex/wayfarers_codex.dll" and data[:2] in (b"MZ", b"#!"):
            problems.append(f"{name} is a program or a script")
        for magic, what in FORBIDDEN_MAGIC.items():
            if data.startswith(magic):
                problems.append(f"{name} is a {what}")
        if info.file_size > MAX_SIZE.get(name, DEFAULT_MAX):
            problems.append(f"{name} is larger than expected ({info.file_size} bytes)")
        # Also as a symbol name, where the slashes became underscores.
        for needle in [home, home.replace(b"/", b"_"), b"/home/", b"_home_", b"/Users/", b"C:\\Users\\"]:
            if len(needle) > 1 and needle in data:
                problems.append(f"{name} contains a local path ({needle.decode(errors='replace')[:6]}...)")
                break
        if name.endswith((".dll", ".exe")):
            if found := test_code(data):
                problems.append(f"{name} has test code: {', '.join(found)}")
            pe = int.from_bytes(data[0x3C:0x40], "little") if data[:2] == b"MZ" else 0
            if data[pe:pe + 6] != b"PE\0\0\x64\x86":
                problems.append(f"{name} is not a 64-bit Windows program")
            # Characteristics: 0x2000 = DLL. Optional header subsystem: 3 = console.
            is_dll = bool(int.from_bytes(data[pe + 22:pe + 24], "little") & 0x2000)
            subsystem = int.from_bytes(data[pe + 24 + 68:pe + 24 + 70], "little")
            if name.endswith(".dll") != is_dll:
                problems.append(f"{name} is {'a DLL' if is_dll else 'not a DLL'}")
            if name.endswith(".exe") and subsystem != 3:
                problems.append(f"{name} is not a console program (subsystem {subsystem})")
        else:
            try:
                data.decode("utf-8")
            except UnicodeDecodeError:
                problems.append(f"{name} is not UTF-8 text")
        if name.endswith(".sh") and (info.external_attr >> 16) & 0o111 == 0:
            problems.append(f"{name} is not executable")

# Unpack and open: what each profile loads.
with zipfile.ZipFile(zpath) as z:
    for profile, players_own in (("wayfarers-codex.me3", set()), ("wayfarers-codex-coop.me3", {"SeamlessCoop/ersc.dll"})):
        try:
            natives = [n["path"] for n in tomllib.loads(z.read("wayfarers-codex/" + profile).decode())["natives"]]
        except (KeyError, ValueError) as e:
            problems.append(f"{profile} cannot be read ({e})")
            continue
        if "wayfarers_codex.dll" not in natives:
            problems.append(f"{profile} does not load wayfarers_codex.dll from beside itself")
        for path in natives:
            if path not in players_own and "wayfarers-codex/" + path not in names:
                problems.append(f"{profile} loads {path}, which is not in the zip beside it")

if problems:
    for p in problems:
        print(f"check-release: FAIL {p}")
    sys.exit(1)
print(f"check-release: PASS {kind}: {len(names)} entries, all on the allow-list, no game or image files, no local paths, no test code")
