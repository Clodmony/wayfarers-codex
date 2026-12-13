#!/usr/bin/env python3
"""Builds the test mod package of stage 22 from files of the player's own
game (unpacked into the scratch folder by `codex-extract`): a folder in the
game's layout that me3 loads as a package. Nothing of it belongs in the
repository or a release; `scripts/mod-test-package.sh` runs this.

    mod-test-package.py <unpacked game files> <package folder>

What the package changes (all at the Church of Elleh, block m60_42_36):

- map layout: the corpse with the Silver-Pickled Fowl Foot (flag
  1042367010) is moved from behind the waterfall to the church, and the
  treasure in the pit south-east (flag 1042367050, a Smithing Stone [1])
  gives the lot of a quest reward the unmodded list has without a place
  (lot 101590, flag 400159, the Discarded Palace Key): an item added to
  the world;
- texts: the Fowl Foot's name and description are changed, and goods 310
  (listed, but without a name in the game) gets a name;
- menu pictures: the layout file names a new place in the icon atlas for
  the Fowl Foot's icon, and the texture has a new picture there (four
  coloured quarters). Only with both of the mod's files is the icon the
  new picture.

`expect.json` in the package says what the page's data must show;
`pickup.txt` where the test picks the moved item up.
"""
import json
import os
import re
import struct
import sys
import zlib

MOVED_LOT, MOVED_FLAG = 1042360010, 1042367010
MOVED_TO = (-60.0, 92.4, 85.0)  # block metres: beside the church's anvil
RETARGET_LOT, RETARGET_FLAG = 1042360050, 1042367050
ADDED_LOT, ADDED_FLAG = 101590, 400159
ADDED_AT = (3811.3, 7381.7)  # the pit's pixel on the map (stage 8)
GOODS, NEW_GOODS = 1190, 310
NEW_NAME = "Codex Test Fowl Foot"
NEW_CAPTION = "A text of the Wayfarer’s Codex test package.\nIt replaces the game's own."
NEW_ITEM_NAME = "Codex Test Item"
ICON = 60  # the Fowl Foot's icon id
QUARTERS = [(230, 30, 200), (40, 220, 60), (40, 80, 240), (250, 220, 30)]  # TL TR BL BR
# The block's origin on the map, 1 pixel a metre (the alignment of stage 2).
ORIGIN = (3712.0, 7296.0)


def u32(b, at):
    return struct.unpack_from("<I", b, at)[0]


def u64(b, at):
    return struct.unpack_from("<Q", b, at)[0]


def utf16(b, at):
    end = at
    while b[end:end + 2] != b"\0\0":
        end += 2
    return b[at:end].decode("utf-16-le")


def dcx(data):
    """A DCX file with Deflate (the kind every game of the engine reads)."""
    comp = zlib.compress(data, 6)
    head = b"DCX\0" + struct.pack(">IIIII", 0x11000, 0x18, 0x24, 0x44, 0x4C)
    head += b"DCS\0" + struct.pack(">II", len(data), len(comp))
    head += b"DCP\0DFLT" + struct.pack(">I", 0x20) + bytes([9, 0, 0, 0]) + bytes(4)
    head += bytes(4) + bytes(4) + struct.pack(">I", 0x00010100)
    head += b"DCA\0" + struct.pack(">I", 8)
    assert len(head) == 0x4C
    return head + comp


# --- the map layout -------------------------------------------------------

def msb_lists(b):
    out, at = {}, 0x10
    while at:
        n = u32(b, at + 4)
        name = utf16(b, u64(b, at + 8))
        entries = [u64(b, at + 0x10 + 8 * i) for i in range(n)]
        at = entries.pop()
        out[name] = entries
    return out


def edit_msb(b):
    b = bytearray(b)
    lists = msb_lists(b)
    parts = lists["PARTS_PARAM_ST"]
    done = set()
    for o in lists["EVENT_PARAM_ST"]:
        if struct.unpack_from("<i", b, o + 0x0C)[0] != 4:
            continue
        t = o + u64(b, o + 0x20)
        part, lot = struct.unpack_from("<i", b, t + 0x08)[0], struct.unpack_from("<i", b, t + 0x10)[0]
        if lot == MOVED_LOT:
            struct.pack_into("<3f", b, parts[part] + 0x20, *MOVED_TO)
            done.add("moved")
        elif lot == RETARGET_LOT:
            struct.pack_into("<i", b, t + 0x10, ADDED_LOT)
            done.add("added")
    assert done == {"moved", "added"}, done
    return bytes(b)


# --- binders (BND4) -------------------------------------------------------

def bnd_files(b):
    assert b[:4] == b"BND4"
    out = []
    for i in range(u32(b, 0x0C)):
        e = 0x40 + i * 0x24
        flags, _, csize, usize, off, fid, name = struct.unpack_from("<IiQQIII", b, e)
        assert not flags & 0x01 or csize == usize  # files not packed one by one
        out.append({"entry": e, "id": fid, "name": utf16(b, name), "data": bytes(b[off:off + csize])})
    return out


def bnd_rebuild(b, files):
    """The binder with its files' new contents: same header and names."""
    start = min(u32(b, f["entry"] + 0x18) for f in files)
    out = bytearray(b[:start])
    for f in files:
        while len(out) % 16:
            out.append(0)
        struct.pack_into("<QQI", out, f["entry"] + 8, len(f["data"]), len(f["data"]), len(out))
        out += f["data"]
    return bytes(out)


# --- texts (FMG) ----------------------------------------------------------

def fmg_read(b):
    groups, table = u32(b, 0x0C), u64(b, 0x18)
    out = {}
    for g in range(groups):
        index, first, last = struct.unpack_from("<iii", b, 0x28 + 16 * g)
        for k in range(last - first + 1):
            s = u64(b, table + 8 * (index + k))
            out[first + k] = utf16(b, s) if s else None
    return out


def fmg_write(header, texts):
    ids = sorted(texts)
    groups = []
    for i, n in enumerate(ids):
        if groups and groups[-1][2] + 1 == n:
            groups[-1][2] = n
        else:
            groups.append([i, n, n])
    out = bytearray(header[:0x28])
    for g in groups:
        out += struct.pack("<iiii", g[0], g[1], g[2], 0)
    table = len(out)
    out += bytes(8 * len(ids))
    for i, n in enumerate(ids):
        if texts[n] is not None:
            struct.pack_into("<Q", out, table + 8 * i, len(out))
            out += texts[n].encode("utf-16-le") + b"\0\0"
    while len(out) % 8:
        out.append(0)
    struct.pack_into("<I", out, 0x04, len(out))
    struct.pack_into("<II", out, 0x0C, len(groups), len(ids))
    struct.pack_into("<Q", out, 0x18, table)
    return bytes(out)


def edit_texts(b):
    files = bnd_files(b)
    seen = {}
    for f in files:
        if f["id"] == 10:  # GoodsName
            t = fmg_read(f["data"])
            seen["old_name"] = t[GOODS]
            assert t.get(NEW_GOODS) is None
            t[GOODS], t[NEW_GOODS] = NEW_NAME, NEW_ITEM_NAME
            f["data"] = fmg_write(f["data"], t)
        elif f["id"] == 24:  # GoodsCaption
            t = fmg_read(f["data"])
            assert t[GOODS]
            t[GOODS] = NEW_CAPTION
            f["data"] = fmg_write(f["data"], t)
            seen["caption"] = True
    assert seen.get("old_name") and seen.get("caption"), seen
    return bnd_rebuild(b, files), seen["old_name"]


# --- menu pictures --------------------------------------------------------

def solid_bc7(r, g, b):
    """A BC7 block of one opaque colour (mode 5: 7-bit colours, 8-bit alpha)."""
    v, at = 0, 0
    for value, bits in ((1 << 5, 6), (0, 2), (r >> 1, 7), (r >> 1, 7), (g >> 1, 7), (g >> 1, 7),
                        (b >> 1, 7), (b >> 1, 7), (255, 8), (255, 8)):
        v |= value << at
        at += bits
    return v.to_bytes(16, "little")


def edit_icons(layouts, tpf, used):
    """Moves the icon's entry in its layout to the place of an icon no
    listed item uses, and paints the new picture there."""
    files = bnd_files(layouts)
    tag = re.compile(rb'<SubTexture name="MENU_ItemIcon_(\d{5})\.png" x="(\d+)" y="(\d+)" width="160" height="160" half="0"/>')
    for f in files:
        mine = next((m for m in tag.finditer(f["data"]) if int(m.group(1)) == ICON), None)
        if mine:
            break
    else:
        raise SystemExit(f"icon {ICON} is in no layout")
    free = next(m for m in tag.finditer(f["data"])
                if int(m.group(1)) not in used and int(m.group(2)) % 4 == 0 and int(m.group(3)) % 4 == 0
                and len(m.group(2)) + len(m.group(3)) <= len(mine.group(2)) + len(mine.group(3)))
    x, y = int(free.group(2)), int(free.group(3))
    new = b'<SubTexture name="MENU_ItemIcon_%05d.png" x="%d" y="%d" width="160" height="160" half="0"' % (ICON, x, y)
    new += b" " * (len(mine.group(0)) - len(new) - 2) + b"/>"
    data = f["data"]
    f["data"] = data[:mine.start()] + new + data[mine.end():]
    atlas = re.search(rb'imagePath="([^"]+)\.png"', data).group(1).decode()
    layouts = bnd_rebuild(layouts, files)
    # The texture of that atlas in the pack: uncompressed BC7 behind a
    # 148-byte DDS header.
    tpf = bytearray(tpf)
    assert tpf[:4] == b"TPF\0"
    for i in range(u32(tpf, 8)):
        e = 0x10 + 20 * i
        off, size = u32(tpf, e), u32(tpf, e + 4)
        if utf16(tpf, u32(tpf, e + 12)) == atlas:
            break
    else:
        raise SystemExit(f"no texture {atlas} in the pack")
    assert tpf[off:off + 4] == b"DDS " and tpf[off + 84:off + 88] == b"DX10" and u32(tpf, off + 128) in (98, 99)
    width = u32(tpf, off + 16)
    pixels = off + 148
    for by in range(40):
        for bx in range(40):
            colour = QUARTERS[(by >= 20) * 2 + (bx >= 20)]
            at = pixels + ((y // 4 + by) * (width // 4) + x // 4 + bx) * 16
            assert at + 16 <= off + size
            tpf[at:at + 16] = solid_bc7(*colour)
    return layouts, bytes(tpf), {"atlas": atlas, "x": x, "y": y, "instead_of": int(free.group(1))}


def main():
    src, out = sys.argv[1], sys.argv[2]
    used = set(json.load(open(sys.argv[3]))) if len(sys.argv) > 3 else set()

    def read(path):
        return open(os.path.join(src, path), "rb").read()

    def write(path, data):
        full = os.path.join(out, path)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        open(full, "wb").write(data)
        print(f"  {path}: {len(data)} bytes")

    write("map/mapstudio/m60_42_36_00.msb.dcx", dcx(edit_msb(read("map/mapstudio/m60_42_36_00.msb"))))
    texts, old_name = edit_texts(read("msg/engus/item_dlc02.msgbnd"))
    write("msg/engus/item_dlc02.msgbnd.dcx", dcx(texts))
    layouts, tpf, where = edit_icons(read("menu/low/01_common.sblytbnd"), read("menu/low/01_common.tpf"), used)
    write("menu/low/01_common.sblytbnd.dcx", dcx(layouts))
    write("menu/low/01_common.tpf.dcx", dcx(tpf))
    expect = {
        "moved": {"flag": MOVED_FLAG, "block": "m60_42_36",
                  "x": round(ORIGIN[0] + MOVED_TO[0], 1), "y": round(ORIGIN[1] - MOVED_TO[2], 1)},
        "added": {"flag": ADDED_FLAG, "lot": ADDED_LOT, "block": "m60_42_36", "x": ADDED_AT[0], "y": ADDED_AT[1],
                  "instead_of": RETARGET_FLAG},
        "renamed": {"t": 1, "id": GOODS, "name": NEW_NAME, "caption": NEW_CAPTION, "was": old_name},
        "named": {"t": 1, "id": NEW_GOODS, "name": NEW_ITEM_NAME},
        "icon": {"id": ICON, "quarters": QUARTERS, **where},
        "files": {"map_layouts": 1, "texts": 1, "menu": 2},
    }
    json.dump(expect, open(os.path.join(out, "expect.json"), "w"), indent=1)
    open(os.path.join(out, "pickup.txt"), "w").write("m60_42_36 %d %s %s %s\n" % (MOVED_FLAG, *MOVED_TO))
    print(f"  expect.json, pickup.txt; icon {ICON} at {where}")


if __name__ == "__main__":
    main()
