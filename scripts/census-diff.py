#!/usr/bin/env python3
"""Compare check-inside JSON files, including each newly missed destination.

Pass --strict-baseline for a separate pre-upgrade strict run. Use --explanations
with a JSON object mapping each printed loss ID to its reviewed reason. A
missing area, changed roster or unexplained loss always fails the check.
"""
import argparse
from collections import Counter
import json
from pathlib import Path


def rows(path):
    data = json.loads(path.read_text())
    by_area = {row["id"]: row for row in data}
    if not data or len(data) != len(by_area):
        raise ValueError(f"{path} has no areas or duplicate area IDs")
    return by_area


def identity(place):
    return (place["kind"], place["name"], place.get("map"), tuple(place["at"]))


def counts(area, field):
    return Counter(map(identity, area[field]))


def compare(before, after, strict, explanations):
    problems = 0
    for key in sorted(before.keys() | after.keys() | strict.keys()):
        if key not in before or key not in after or key not in strict:
            print("MISSING AREA", key)
            problems += 1
            continue
        old, new, base = before[key], after[key], strict[key]
        size = new["places"]
        if any(
            r["places"] != size or r.get("outside") != new.get("outside")
            or r.get("world_state", new.get("world_state")) != new.get("world_state")
            for r in (old, base)
        ):
            print("CHANGED COVERAGE OR STATE", key)
            problems += 1
        if new.get("outside"):
            print(key, new["name"], size, "excluded", new["outside"])
            continue
        roster = counts(new, "destinations")
        if roster.total() != size or any(
            "destinations" in r and counts(r, "destinations") != roster for r in (old, base)
        ):
            print("CHANGED DESTINATIONS", key)
            problems += 1
        if counts(new, "missed") - counts(new, "strict_missed"):
            raise ValueError(f"{key} has a historical miss counted as strict success")
        print(key, new["name"], size, "destinations")
        for source, field in [(old, "missed"), (base, "strict_missed")]:
            previous = counts(source, field if field in source else "missed")
            current = counts(new, field)
            if previous - roster or current - roster:
                print("UNKNOWN DESTINATION", key, field)
                problems += 1
            losses = current - previous
            gains = previous - current
            print(" ", field, size - previous.total(), "->", size - current.total(),
                  "lost", losses.total(), "gained", gains.total())
            for place in new[field]:
                dest = identity(place)
                if not losses[dest]:
                    continue
                loss = json.dumps([key, field, dest, losses[dest]], ensure_ascii=False)
                losses[dest] -= 1
                reason = explanations.get(loss, "").strip()
                print("  LOSS", loss, place["why"], reason or "UNEXPLAINED")
                problems += int(not reason)
    return problems


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--strict-baseline", type=Path)
    parser.add_argument("--explanations", type=Path)
    args = parser.parse_args()
    before = rows(args.before)
    if not args.strict_baseline and any(
        "strict_missed" not in row and not row.get("outside") for row in before.values()
    ):
        parser.error("old format requires --strict-baseline")
    reasons = json.loads(args.explanations.read_text()) if args.explanations else {}
    problems = compare(before, rows(args.after), rows(args.strict_baseline or args.before), reasons)
    print("FAIL" if problems else "PASS", problems, "unexplained losses or coverage changes")
    return int(bool(problems))


if __name__ == "__main__":
    raise SystemExit(main())
