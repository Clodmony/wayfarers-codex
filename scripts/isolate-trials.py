#!/usr/bin/env python3
"""Write separate drive-survey inputs for fresh, independently guarded runs.

Use on a batch that risks timing out or carrying damage between cases.
Run each resulting stem separately through the existing protected driver.
Never splice the results or reuse controls from another run.
"""
import argparse
from pathlib import Path


def isolate(lines, selected):
    opening, *edges, closing = lines
    labels = [line.split()[0] for line in lines]
    if (not edges or not labels[0].startswith("control-")
            or not labels[-1].startswith("control-")
            or len(set(labels)) != len(lines)
            or any(not label.startswith("edge-") for label in labels[1:-1])
            or any(sum(w.startswith("trial=") for w in line.split()) != 1 for line in lines)):
        raise ValueError("expected a drive-survey roster with two distinct controls")
    if set(selected) - set(labels[1:-1]):
        raise ValueError("requested edge absent from roster")
    return {i: [opening, edge, closing] for i, edge in enumerate(edges, 1)
            if not selected or labels[i] in selected}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("roster", type=Path)
    parser.add_argument("output", type=Path, help="new directory for isolated rosters")
    parser.add_argument("edges", nargs="*", help="edge labels, defaults to all")
    args = parser.parse_args()
    plans = isolate(args.roster.read_text().splitlines(), args.edges)
    args.output.mkdir()
    for index, plan in plans.items():
        path = args.output / f"{args.roster.stem}-solo-{index:02}.txt"
        with path.open("x") as out:
            print(*plan, sep="\n", file=out)
