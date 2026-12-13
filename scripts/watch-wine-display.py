"""Notes Wine processes of a test run that are on the desktop's display.

    watch-wine-display.py <out file> <pid>   # watches while <pid> lives
    watch-wine-display.py <out file> once    # one look

A process is of the run if its environment carries CODEX_WINE_RUN, and on
the desktop if its DISPLAY or WAYLAND_DISPLAY is the desktop's
(CODEX_DESKTOP_DISPLAY, CODEX_DESKTOP_WAYLAND). Wine's processes (Proton's
too, the Windows programs included) all run Wine's loader or server. Each
find is appended to the out file. Started by desktop-guard.sh.
"""
import os
import sys
import time


def display(value):
    """":0.0" and ":0" are the same display; a socket path is its name."""
    value = os.path.basename(value)
    return value.rsplit(".", 1)[0] if value.startswith(":") else value


def look(out, seen):
    run = os.environ["CODEX_WINE_RUN"]
    desktop = {
        name: display(os.environ.get(var, ""))
        for name, var in (("DISPLAY", "CODEX_DESKTOP_DISPLAY"), ("WAYLAND_DISPLAY", "CODEX_DESKTOP_WAYLAND"))
    }
    for pid in os.listdir("/proc"):
        if not pid.isdigit() or pid in seen:
            continue
        try:
            if not os.path.basename(os.readlink(f"/proc/{pid}/exe")).startswith("wine"):
                continue
            with open(f"/proc/{pid}/environ", "rb") as f:
                env = dict(e.split("=", 1) for e in f.read().decode(errors="replace").split("\0") if "=" in e)
            if env.get("CODEX_WINE_RUN") != run:
                continue
            found = [f"{n}={env[n]}" for n, v in desktop.items() if v and display(env.get(n, "")) == v]
            if not found:
                continue
            with open(f"/proc/{pid}/comm") as f:
                comm = f.read().strip()
        except OSError:
            continue  # gone meanwhile, or another user's
        seen.add(pid)
        with open(out, "a") as f:
            f.write(f"{comm} (pid {pid}): {' '.join(found)}\n")


def main():
    out, mode = sys.argv[1], sys.argv[2]
    seen = set()
    if mode == "once":
        look(out, seen)
        return
    while os.path.exists(f"/proc/{mode}"):
        look(out, seen)
        time.sleep(0.1)


main()
