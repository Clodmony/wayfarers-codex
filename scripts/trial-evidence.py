#!/usr/bin/env python3
"""Audit protected one-way WALK trials. A failed trial never proves a wall.

Pass the case file followed by the corresponding WALK JSON. The first
and last trials must be distinct positive controls. A row can confirm
only the exact tested direction, never its reverse or a nearby descent.
"""
import argparse
import json
import math
import re
from pathlib import Path


def distance(p, q):
    return math.dist(p[:2], q[:2])


def supported(sample):
    contact = sample["contacts"]
    body = contact.get("controller")
    centre = contact["heights"][0]
    return (
        body and body["standing"] and body["grounded"] and body["touching"]
        and not body["sliding_surface"] and not body["falling"]
        and body["normal"][2] > 0 and 0.98 <= math.hypot(*body["normal"]) <= 1.02
        and centre is not None and abs(sample["at"][2] - centre) < 0.22
    )


def reason(trial, start, end, block):
    if not trial:
        return "no trial"
    if trial["from"] != start or trial["to"] != end:
        return "different test coordinates"
    if trial.get("checkpoints") or ("legs" in trial and trial["legs"] != [
            {"from": start, "to": end, "jump_at": None}]):
        return "different movement"
    if trial["outcome"] != "crossed":
        return trial["outcome"]
    if not trial.get("protected") or trial.get("clamped") or trial.get("hp_lost") != 0:
        return "unprotected or damaged"
    if not 3 <= start[2] - end[2] <= 15.5:
        return "outside the short descent range"
    samples = trial["samples"]
    drive = next((i for i, sample in enumerate(samples) if any(sample["keys"])), None)
    if drive is None or drive < 29 or len(samples) < drive + 31:
        return "missing setup, input or landing"
    first = samples[drive]
    state = first["contacts"]["state"]
    if not state["known"] or first["block"] != block:
        return "wrong block or unknown state"
    for sample in samples[drive - 29:drive + 1]:
        if (not supported(sample) or distance(sample["at"], start) >= 0.35
                or abs(sample["at"][2] - start[2]) >= 0.5):
            return "unsupported setup"
    fall_start = None
    fall_distance = 0.0
    previous = None
    for sample in samples:
        if not all(math.isfinite(x) for x in sample["at"]):
            return "bad position"
        if sample["hp"] <= 1 or sample["hp"] != trial["max_hp"]:
            return "invalid HP"
        c = sample["contacts"]
        if (sample["block"] != first["block"] or sample["frame"] != first["frame"]
                or c["mounted"] or c["state"] != state):
            return "changed world"
        if previous:
            if (c["frame_number"] != previous["contacts"]["frame_number"] + 1
                    or distance(sample["at"], previous["at"]) > 1
                    or abs(sample["at"][2] - previous["at"][2]) > 2.5):
                return "discontinuous"
        previous = sample
        if sample.get("jump"):
            return "requires a jump"
        if c["frame_number"] >= first["contacts"]["frame_number"]:
            if c.get("controller") and c["controller"]["falling"]:
                if fall_start is None:
                    fall_start = sample["at"][2]
                fall_distance = max(fall_distance, fall_start - sample["at"][2])
            else:
                fall_start = None
        if any(sample["keys"]):
            camera = sample.get("camera")
            if not camera or not 0.98 <= math.hypot(*camera) <= 1.02:
                return "unknown camera"
    # A flicker of the falling bit on a stair is not a drop. Require
    # a continuous airborne descent longer than a normal step.
    for sample in samples[-10:]:
        if (not supported(sample) or distance(sample["at"], end) >= 0.8
                or abs(sample["at"][2] - end[2]) >= 0.5
                or distance(sample["at"], samples[-1]["at"]) >= 0.1):
            return "unsupported landing"
    # For a rounded graph step on the damage boundary, require even
    # the largest observed separation of supported feet and ray hits
    # to clear the conservative 15 m limit. Never infer this from HP.
    heights = [a["at"][2] for a in samples[drive:]]
    heights.extend(a["contacts"]["heights"][0] for a in samples[drive:] if supported(a))
    high, low = max(heights), min(heights)
    if high - low >= 15:
        return "inside the damage margin"
    if fall_distance < 1:
        # A continuous slope has no lip and needs no drop instruction.
        # Require the controller plus the centre and all four offset
        # probes for the entire walk, including the turns at its ends.
        if all(supported(sample)
               and sample["contacts"]["controller"]["normal"][2] >= 0.75
               and len(sample["contacts"]["heights"]) == 5
               and all(h is not None and abs(h - sample["at"][2]) < 0.22
                       for h in sample["contacts"]["heights"])
               for sample in samples[drive:]) and all(
                   abs(a["at"][2] - b["at"][2]) < 0.17
                   for a, b in zip(samples[drive:], samples[drive + 1:])):
            return "supported slope"
        return "no measured fall"
    return None


def audit(lines, report):
    spec = {}
    for line in lines:
        words = line.split()
        if not words or words[0].startswith("#"):
            continue
        if (sum(w.startswith("trial=") for w in words) != 1
                or any(w.startswith(("jump=", "then=")) for w in words)):
            raise ValueError("expected a single walking descent")
        pair = next(w[6:] for w in words if w.startswith("trial="))
        points = [float(x) for x in pair.split(",")]
        if len(points) != 6 or words[0] in spec:
            raise ValueError("bad or duplicate case")
        # Older Stormveil cases predate per-case block IDs. Check the
        # actual loaded block throughout every trial. A change at a
        # seam remains inconclusive until the other frame is calibrated.
        blocks = [w[6:] for w in words if w.startswith("block=")]
        block = blocks[0] if blocks else "m10_00_00_00"
        if len(blocks) > 1 or not re.fullmatch(r"m[0-9]{2}(?:_[0-9]{2}){3}", block):
            raise ValueError("bad or duplicate trial block")
        spec[words[0]] = points[:3], points[3:], block
    cases = report["cases"]
    if not report["finished"] or list(spec) != [c["label"] for c in cases]:
        raise ValueError("incomplete batch or changed roster")
    controls = [cases[i]["label"] for i in (0, -1)]
    if not all(k.startswith("control-") for k in controls) or spec[controls[0]][:2] == spec[controls[1]][:2]:
        raise ValueError("need two distinct positive controls")
    verdict = {c["label"]: reason(c.get("trial"), *spec[c["label"]]) for c in cases}
    valid = all(verdict[k] is None for k in controls)
    confirmed = {k: v[:2] for k, v in spec.items()
                 if valid and k.startswith("edge-") and verdict[k] is None}
    slopes = {k: v[:2] for k, v in spec.items()
              if valid and k.startswith("edge-") and verdict[k] == "supported slope"}
    return {"controls_passed": valid, "confirmed": confirmed,
            "slopes": slopes, "reasons": verdict}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cases", type=Path)
    parser.add_argument("report", type=Path)
    args = parser.parse_args()
    result = audit(args.cases.read_text().splitlines(), json.loads(args.report.read_text()))
    print(json.dumps(result, indent=2))
    return int(not result["controls_passed"])


if __name__ == "__main__":
    raise SystemExit(main())
