"""What in the player's real save folder stops or fails a test run.

    python3 -I scripts/save-gate.py events <watch file> <owner 0|1>
        the save files of scripts/watch-saves.py's log that the run must
        stop for, one name per line
    python3 -I scripts/save-gate.py listing <before> <after> <owner 0|1> [<test save>...]
        compares two listings ("<name> <size> <mtime>" per line) taken
        before and after the run; prints INFO and one PASS or FAIL line.
        The <test save> names (and their .bak) are the ones the run is
        meant to write; none when the game ran in a prefix of its own.

owner=1: the player's own game ran meanwhile (or the run was allowed beside
it). Its game and Steam write ER0000.sl2, ER0000.sl2.bak and
steam_autocloud.vdf there, and read what they like, so those are not the
run's doing. Everything else stays guarded: the co-op names (ER0000.co2, the
test's ER0000.codextest), the test save itself and any new or removed file.
Without the player's game, any use of a save file counts.
"""

import re
import sys

OWNERS_OWN = {"ER0000.sl2", "ER0000.sl2.bak", "steam_autocloud.vdf"}
SAVE_NAME = re.compile(r"\.(sl2|co2|bak|codextest)$")
WRITES = {"modify", "close_write", "create", "moved_to", "delete"}


def events(lines, owner):
    """The names the run must stop for, in the order first seen."""
    out = []
    for line in lines:
        parts = line.rstrip("\n").split(" ", 2)
        if len(parts) != 3:
            continue
        _, event, name = parts
        if not SAVE_NAME.search(name) or name in out:
            continue
        if owner and (event not in WRITES or name in OWNERS_OWN):
            continue
        out.append(name)
    return out


def load(lines):
    out = {}
    for line in lines:
        name, size, mtime = line.rstrip("\n").rsplit(" ", 2)
        out[name] = (size, mtime)
    return out


def listing(before, after, owner, test_saves):
    """The report lines; the last one starts with PASS or FAIL."""
    changed = sorted(n for n in after if before.get(n) != after[n])
    gone = sorted(n for n in before if n not in after)
    ours = {n + b for n in test_saves for b in ("", ".bak")}
    bad = [n for n in changed + gone if n not in ours]
    report = []
    if owner:
        # A removed file is never left out: neither the game nor Steam
        # removes a save.
        theirs = [n for n in bad if n in OWNERS_OWN and n in after]
        bad = [n for n in bad if n not in theirs]
        if theirs:
            report.append(f"INFO  written while the owner's game ran: {', '.join(theirs)}")
    report.append(f"files written by the run: {', '.join(changed) or 'none'}; removed: {', '.join(gone) or 'none'}")
    report.append(("PASS" if not bad else "FAIL")
                  + f"  no save file other than the test saves ({', '.join(sorted(ours)) or 'none in this folder'}) was written or removed"
                  + (f" (other: {', '.join(bad)})" if bad else ""))
    return report


def main(argv):
    if len(argv) == 3 and argv[0] == "events":
        with open(argv[1]) as f:
            print("".join(n + "\n" for n in events(f, argv[2] == "1")), end="")
    elif len(argv) >= 4 and argv[0] == "listing":
        with open(argv[1]) as b, open(argv[2]) as a:
            print("\n".join(listing(load(b), load(a), argv[3] == "1", argv[4:])))
    else:
        sys.exit("usage: save-gate.py events <watch> <owner> | listing <before> <after> <owner> [test save...]")


if __name__ == "__main__":
    main(sys.argv[1:])
