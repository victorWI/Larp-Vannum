#!/usr/bin/env python3
"""What each switched choice is worth, from a measuring run with LARP_AB_TEST.

Usage: ab_report.py <vannum-measure.log>

The game switches the choices every report (about five seconds). Each report is compared
with the ones around it, after taking out what the number of draws explains.
"""
import re
import statistics
import sys

FRAME = re.compile(r"([\d.]+) fps, ([\d.]+) ms/frame .*?(\d+) draws/frame")
STATE = re.compile(r"a/b test.*?heap_scatter=(true|false) spread_updates=(true|false)")
CARD = re.compile(r"the card's time by what ran .*?graphics queue ([\d.]+) ms")
WANTED = {
    "idle between lists": r"between lists ([\d.]+) \(",
    "behind the copy queue": r"behind a wait for the copy queue ([\d.]+) \(",
    "heap scatter upload": r"layer: heap scatter upload[^\d;]* ([\d.]+) \(",
    "structure updates": r"layer: ray-tracing structure updates[^\d;]* ([\d.]+) \(",
}


def read(path):
    rows, frame, state = [], None, None
    for line in open(path, encoding="utf-8", errors="replace"):
        line = re.sub(r"\x1b\[[0-9;]*m", "", line)
        if m := STATE.search(line):
            state = (m[1] == "true", m[2] == "true")
        elif m := CARD.search(line):
            if state and frame and frame[1] > 2000 and frame[0] < 100:
                row = {"state": state, "frame": frame[0], "draws": frame[1], "card work": float(m[1])}
                for name, pattern in WANTED.items():
                    found = re.search(pattern, line)
                    row[name] = float(found[1]) if found else 0.0
                rows.append(row)
            else:
                rows.append(None)  # a menu or a loading screen: no neighbour across it
            state = None
        elif m := FRAME.search(line):
            frame = (float(m[2]), int(m[3]))
    return rows


def slope(rows, key):
    xs, ys = [r["draws"] for r in rows], [r[key] for r in rows]
    mx, my = statistics.fmean(xs), statistics.fmean(ys)
    var = sum((x - mx) ** 2 for x in xs)
    return sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / var if var else 0.0


def worth(rows, key, which):
    """The change by the choice `which`: every report against its neighbours in the other state."""
    good = [r for r in rows if r]
    per_draw = slope(good, key)
    diffs = []
    step = 1 if which == 0 else 2
    for i, row in enumerate(rows):
        if not row or not row["state"][which]:
            continue
        near = [rows[j] for j in (i - step, i + step) if 0 <= j < len(rows) and rows[j]]
        near = [r for r in near if r["state"][which] != row["state"][which]]
        if near:
            diffs.append(row[key] - statistics.fmean(r[key] + per_draw * (row["draws"] - r["draws"]) for r in near))
    if len(diffs) < 3:
        return None
    q = statistics.quantiles(diffs, n=4)
    # A spread of the median that the few outliers (a dip on one side) do not move.
    return statistics.median(diffs), 1.57 * (q[2] - q[0]) / len(diffs) ** 0.5, len(diffs)


def main():
    rows = read(sys.argv[1])
    good = [r for r in rows if r]
    if len(good) < 12:
        sys.exit(f"{len(good)} reports in the world: too few. Drive for at least five minutes.")
    print(f"{len(good)} reports in the world, median {statistics.median(r['frame'] for r in good):.1f} ms a frame\n")
    for which, name in enumerate(("heap scatter", "spread updates")):
        print(f"{name} on, against off (ms a frame, below 0 is better):")
        for key in ("frame", "card work", *WANTED):
            if found := worth(rows, key, which):
                change, spread, n = found
                sure = "" if abs(change) > spread else "   (within the noise)"
                print(f"  {change:+6.2f} ± {spread:.2f}  {key}  [{n}]{sure}")
        print()


main()
