"""Logs which files in the game's save folder are opened or written.

    python3 -I scripts/watch-saves.py <out file> <save folder>...

Read only: inotify reports opens, writes, creations and renames in the given
folders; one line per event, "<seconds since start> <event> <file name>",
flushed at once. Only file names are written, never the folders (their names
hold the player's account id). Runs until killed. Used by run-test.sh to see
which save the game opens before it lets the autoload continue.
"""

import ctypes
import os
import struct
import sys
import time

IN_OPEN, IN_MODIFY, IN_CLOSE_WRITE = 0x20, 0x02, 0x08
IN_CREATE, IN_MOVED_TO, IN_DELETE = 0x100, 0x80, 0x200
MASK = IN_OPEN | IN_MODIFY | IN_CLOSE_WRITE | IN_CREATE | IN_MOVED_TO | IN_DELETE
NAMES = {IN_OPEN: "open", IN_MODIFY: "modify", IN_CLOSE_WRITE: "close_write",
         IN_CREATE: "create", IN_MOVED_TO: "moved_to", IN_DELETE: "delete"}

out_path, folders = sys.argv[1], sys.argv[2:]
libc = ctypes.CDLL("libc.so.6", use_errno=True)
fd = libc.inotify_init1(0)
if fd < 0:
    sys.exit("watch-saves: inotify_init1 failed")
for d in folders:
    if libc.inotify_add_watch(fd, os.fsencode(d), MASK) < 0:
        sys.exit("watch-saves: cannot watch a save folder")
start = time.monotonic()
with open(out_path, "a", buffering=1) as out:
    out.write("0.0 watching\n")
    while True:
        buf = os.read(fd, 65536)
        i = 0
        while i + 16 <= len(buf):
            _, mask, _, length = struct.unpack_from("iIII", buf, i)
            name = buf[i + 16:i + 16 + length].rstrip(b"\0").decode(errors="replace")
            i += 16 + length
            for bit, what in NAMES.items():
                if mask & bit and name:
                    out.write(f"{time.monotonic() - start:.1f} {what} {name}\n")
