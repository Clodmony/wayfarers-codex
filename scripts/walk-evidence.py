#!/usr/bin/env python3
"""Compare first WALK placements with stock collision columns.

Run once with --points to generate local input for collision-pilot. Run that
command with CODEX_CONTACT_AUDIT=1, then pass its log via --pilot. Agreement
is diagnostic only. Teleport placements never certify controller traversal.
"""
import argparse
from collections import Counter, defaultdict
import hashlib
import json
import math
import struct
from pathlib import Path


def distance(a, b):
    return math.dist(a, b) if a and b else math.inf


def controller_status(samples, tolerance):
    """Keep old ray-only surveys readable, but identify them explicitly."""
    if not any(s["contacts"].get("controller") for s in samples):
        return "rays only"
    settled = [s for s in samples if s["frames"] >= 60]
    if len(settled) < 2:
        return "no settled pair"
    left, right = settled[-2:]
    if left["contacts"]["frame_number"] >= right["contacts"]["frame_number"]:
        return "repeated frame"
    if any(left[k] != right[k] for k in ("block", "frame", "chunk")):
        return "changed frame"
    if distance(left["actual"], right["actual"]) > tolerance:
        return "changed support"
    before = None
    for sample in (left, right):
        c = sample["contacts"].get("controller")
        if not c or sample["uncertain"] or sample["contacts"]["mounted"]:
            return "missing controller"
        if c["falling"] or not c["grounded"]:
            return "airborne"
        if c["sliding_surface"]:
            return "slippery"
        if any(x is None or not math.isfinite(x) for x in c["normal"]):
            return "invalid normal"
        if not 0.98 <= math.hypot(*c["normal"]) <= 1.02 or c["normal"][2] <= 0:
            return "invalid normal"
        if not c["standing"] or not c["touching"]:
            return "inconsistent ground flags"
        if any(x is None or not math.isfinite(x) or x <= 0 for x in c["hit"]):
            return "unknown dimensions"
        key = (c["hit_material"], c["material_param"], c["no_fall_damage"], c["hit"])
        if before and before != key:
            return "changed contact"
        before = key
    return "settled"


def classify(point, samples, tolerance):
    first = [s for s in samples if not s["retry"]]
    if not first:
        return "no first observation"
    if point["held"]:
        return "held"
    if any(s["hp_lost"] for s in samples):
        return "interrupted"
    if any(s["retry"] for s in samples):
        return "retried"
    if not point["passed"]:
        return "failed"
    last = first[-1]
    if last["frames"] < 89 or last["uncertain"] or not last["actual"]:
        return "unsettled"
    contacts = last["contacts"]
    if not contacts["state"]["known"]:
        return "unknown state"
    if contacts["mounted"]:
        return "mounted"
    if not all(math.isfinite(x) for at in (last["actual"],point["at"],point["found"] or []) for x in at):
        return "invalid sample"
    if distance(last["actual"], point["found"]) > tolerance:
        return "moved after sample"
    if distance(last["actual"], point["at"]) > tolerance:
        return "displaced"
    heights = contacts["heights"]
    if len(heights) != 5 or any(h is None for h in heights):
        return "missing contact"
    if any(not math.isfinite(h) or abs(h - last["actual"][2]) > tolerance for h in heights):
        return "uneven contact"
    return "contact"


def observations(report, tolerance):
    for case in report["cases"]:
        samples = defaultdict(list)
        for s in case.get("probes", []):
            samples[s["index"]].append(s)
        for i, point in enumerate(case["points"]):
            group = samples[i]
            outcome = classify(point, group, tolerance)
            evidence = {"case": case["label"], "index": i, "outcome": outcome,
                        "target": point["at"], "found": point["found"]}
            first = [s for s in group if not s["retry"]]
            if first:
                last = first[-1]
                evidence["controller_status"] = controller_status(first, tolerance)
                if "controller" in last["contacts"]:
                    evidence["controller"] = last["contacts"]["controller"]
                evidence.update(block=last["block"], frame=last["frame"],
                                actual=last["actual"], heights=last["contacts"]["heights"],
                                frame_number=last["contacts"]["frame_number"])
            yield evidence


def columns(path):
    by_point = defaultdict(dict)
    if path:
        with path.open() as f:
            for line in f:
                if not line.startswith("CONTACT "):
                    continue
                row = json.loads(line[8:])
                # Both inputs are serialized f32 values in map metres.
                key = (row["block"], struct.pack("<3f", *row["point"]))
                by_point[key][row["layer"]] = row["hits"]
        if not by_point:
            raise ValueError("no CONTACT rows in pilot output")
    return by_point


def footprint(row):
    # The DLL casts in Havok X,Z. Map Y points opposite global Z.
    x, y, h = struct.unpack("<3f", struct.pack("<3f", *row["actual"]))
    return [[x + dx, y + dy, h] for dx, dy in
            [(0., 0.), (.25, 0.), (-.25, 0.), (0., .25), (0., -.25)]]


def compare(row, data, tolerance):
    if row["outcome"] != "contact":
        return

    def body(hit):
        return hit["member"], hit["body"], hit["part"]

    stacks = [data.get((row["block"], struct.pack("<3f", *point)), {})
              for point in footprint(row)]
    matches = {}
    for layer, hits in stacks[0].items():
        if layer == "nav":
            continue
        # Never stitch five observations together from different bodies.
        # Distinct triangles on the same body are expected at seams.
        def agrees(hit, height):
            return hit["up"] > 0 and abs(hit["height"] - height) <= tolerance

        # A single body may have stacked faces or different materials
        # meeting under the centre ray. Keep every plausible centre hit.
        candidates = [hit for hit in hits if agrees(hit, row["heights"][0])]
        for stack, height in zip(stacks[1:], row["heights"][1:], strict=True):
            seen = {body(hit) for hit in stack.get(layer, []) if agrees(hit, height)}
            candidates = [hit for hit in candidates if body(hit) in seen]
        if candidates:
            matches[layer] = candidates
    if row.get("controller_status") == "settled":
        c = row["controller"]
        for layer, candidates in matches.items():
            # Keep disagreement visible, never pick a layer by its name,
            # or infer the active shape by material number alone.
            matches[layer] = [
                h | dict(up_error=abs(h["up"] - c["normal"][2]),
                         material_matches_hit=h.get("material") == c["hit_material"],
                         material_matches_param=h.get("material") == c["material_param"])
                for h in candidates
            ]
    row["matches"] = matches
    row["comparison"] = ("outside pilot" if not all(stacks) else "no agreement" if not matches
                         else "multiple" if sum(map(len, matches.values())) > 1 else "single")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("walk", type=Path)
    parser.add_argument("--points", type=Path)
    parser.add_argument("--pilot", type=Path)
    parser.add_argument("--report", type=Path)
    parser.add_argument("--tolerance", required=True, type=float, help="metres")
    parser.add_argument("--contact-error", type=float,
                        help="maximum ray residual in metres, defaults to placement tolerance")
    args = parser.parse_args()
    if args.contact_error is None:
        args.contact_error = args.tolerance
    if not 0 < args.contact_error < math.inf:
        parser.error("a finite positive contact error is required")
    if not 0 < args.tolerance < math.inf:
        parser.error("a finite positive tolerance is required")
    source = args.walk.read_bytes()
    walk = json.loads(source)
    if not walk["finished"]:
        parser.error("incomplete WALK report")
    rows = list(observations(walk, args.tolerance))
    if len(rows) != walk["checked"]:
        parser.error("WALK count disagrees with point records")
    points = defaultdict(list)
    data = columns(args.pilot)
    for row in rows:
        if row["outcome"] == "contact":
            points[row["block"]].extend(footprint(row))
        if args.pilot:
            compare(row, data, args.contact_error)
    counts = Counter(row["outcome"] for row in rows)
    matches = Counter(row["comparison"] for row in rows if "comparison" in row)
    controllers = Counter(row.get("controller_status", "missing") for row in rows)
    # These are correlations, never a proposed material mapping. A body can
    # have several face materials. Report the centre face and its provenance.
    materials = Counter()
    for row in rows:
        if row.get("controller_status") != "settled" or row.get("comparison") != "single":
            continue
        c = row["controller"]
        layer, hits = next(iter(row["matches"].items()))
        materials[(layer, hits[0].get("material"), c["hit_material"], c["material_param"])] += 1
    skipped = [c["label"] for c in walk["cases"] if not c["points"]]
    unchecked = sum(c["unchecked"] for c in walk["cases"])

    def write(path, value):
        path.write_text(json.dumps(value, indent=2, allow_nan=False) + "\n")

    if args.points:
        write(args.points, points)
    summary = dict(sha256=hashlib.sha256(source).hexdigest(), tolerance=args.tolerance, contact_error=args.contact_error,
                   outcomes=counts, comparisons=matches, skipped=skipped, unchecked=unchecked,
                   controllers=controllers, material_pairs=[
                       dict(layer=k[0], mesh=k[1], hit=k[2], param=k[3], count=n)
                       for k, n in materials.most_common()])
    if args.report:
        write(args.report, dict(**summary, observations=rows))
    print(json.dumps(summary, sort_keys=True))
    return int(not points or bool(args.pilot and not (matches["single"] or matches["multiple"])))


if __name__ == "__main__":
    raise SystemExit(main())
