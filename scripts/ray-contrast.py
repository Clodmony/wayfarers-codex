#!/usr/bin/env python3
"""How visible the grace light is in the screenshots of a guide run.

    scripts/ray-contrast.py <run folder> [block size, default 4]

For the `look` phases of a GUIDE=1 run (guide_look<n>_<label>_s<k>.png,
five screenshots each, from the same place with the clock held): every look
is compared with the nearest `off` look (the same picture without any
light).

The rays are thin, golden and pulse; grass, leaves and clouds move all the
time and change far more pixels than the rays do. So the pictures are not
compared pixel by pixel:

- only golden light counts: (red + green) / 2 - blue, which a cloud that
  got brighter or darker hardly changes;
- the five screenshots of a look are averaged, and the picture is pooled
  into blocks (4 x 4 pixels): grass that sways moves light around inside
  a block, a ray adds light to it;
- what the `off` looks of the run differ by among themselves is the noise:
  a block counts as lit only above the 99.9th percentile of that ("lit
  from", in steps of golden light).

The character (who moves), the compass, the frame counter and the status
bars are left out.

Per look:
  area      part of the picture the rays light up (per mille of blocks)
  gain      how much more golden those blocks are (steps of 255)
  contrast  the same against the brightness behind them (gain / luminance)
  light     area x gain: the golden light added to the whole picture; the
            one number to compare looks by
An `off` look's own row is what it shows against another `off`: the noise
that is left.
"""
import glob
import os
import re
import sys

import numpy as np
from PIL import Image


def load(path):
    """(gold, luminance) of a screenshot."""
    a = np.asarray(Image.open(path).convert("RGB"), dtype=np.float32)
    return (a[..., 0] + a[..., 1]) / 2 - a[..., 2], a @ np.array([0.299, 0.587, 0.114], dtype=np.float32)


def blocks(x, b):
    h, w = x.shape
    h -= h % b
    w -= w % b
    return x[:h, :w].reshape(h // b, b, w // b, b).mean((1, 3))


def mask(shape, b):
    """The blocks without the character and the HUD."""
    h, w = shape
    m = np.ones(shape, dtype=np.float32)
    m[int(h * 0.38):, int(w * 0.36):int(w * 0.64)] = 0  # character
    m[:int(h * 0.04), :int(w * 0.08)] = 0  # frame counter
    m[int(h * 0.08):int(h * 0.17), int(w * 0.38):int(w * 0.62)] = 0  # compass
    m[int(h * 0.80):, :] = 0  # status bars and item slots
    return blocks(m, b) > 0.99


def main():
    run = sys.argv[1]
    b = int(sys.argv[2]) if len(sys.argv) > 2 else 4
    shots = {}
    for path in sorted(glob.glob(os.path.join(run, "guide_look*_s[0-9].png"))):
        name = re.sub(r"_s\d\.png$", "", os.path.basename(path))[len("guide_"):]
        shots.setdefault(name, []).append(path)
    order = sorted(shots, key=lambda n: int(re.match(r"look(\d+)", n).group(1)))
    if not order:
        sys.exit(f"no look screenshots in {run}")
    data = {}
    for name in order:
        frames = [load(p) for p in shots[name]]
        data[name] = (blocks(np.mean([f[0] for f in frames], 0), b), blocks(np.mean([f[1] for f in frames], 0), b))
    offs = [n for n in order if n.split("_", 1)[-1].startswith("off")]
    if len(offs) < 2:
        sys.exit("two `off` looks are needed (one gives the noise of the other)")
    m = mask(load(shots[order[0]][0])[0].shape, b)
    print(f"{run}: blocks of {b} px")
    print(f"{'look':24} {'against':14} {'lit from':>8} {'area':>6} {'gain':>6} {'contrast':>8} {'light':>7}")
    for name in order:
        by_distance = sorted((o for o in offs if o != name), key=lambda o: abs(order.index(o) - order.index(name)))
        near = by_distance[0]
        # The noise: what the nearest `off` look differs by from the other
        # `off` looks.
        others = [o for o in offs if o not in (name, near)] or [o for o in offs if o != near]
        noise = np.concatenate([(data[near][0] - data[o][0])[m] for o in others[:2]])
        limit = max(float(np.percentile(np.abs(noise), 99.9)), 2.0)
        d = data[name][0] - data[near][0]
        lit = (d > limit) & m
        n = int(lit.sum())
        area = 1000.0 * n / int(m.sum())
        gain = float(d[lit].mean()) if n else 0.0
        contrast = float((d[lit] / np.maximum(data[near][1][lit], 1.0)).mean()) if n else 0.0
        print(f"{name:24} {near:14} {limit:8.1f} {area:6.2f} {gain:6.2f} {contrast:8.3f} {area * gain:7.1f}")


if __name__ == "__main__":
    main()
