#!/usr/bin/env python3
"""Ranks what the card's time goes to, from logs/vannum-measure.log.

Usage: measure_report.py <log> [--from MIN] [--to MIN]
Minutes count from the first line of the log.
"""
import argparse
import collections
import datetime
import re
import statistics

# First match wins. Draws are sorted by their last program.
GROUPS = [
    ("Between work, waiting", r"^between|^the card idle|read-backs of their timestamps"),
    ("Drawing shadow maps", r"^draws.*Shadow"),
    ("Depth of field, blur", r"^draws.*(DOF|CoC|Blur|Prefilter|Composite|Classification)"),
    ("Objects and scenery (draws)", r"^draws"),
    ("Bounced light (probes, irradiance cache)", r"ScreenProbe|IrradianceCache|Irradiance"),
    ("Ray-traced sun shadows", r"RTShadowTrace|RTDistantShadow"),
    ("Ray-traced lamp shadows", r"TraceShadowRays|LaserLight|RaytraceShadows"),
    ("Reflections", r"RaytraceVBuffer|PPR_|GatherVBuffer|GatherAlphaVBuffer|DeferredGather|Reflection|TemporalResolve|SpatialFilter"),
    ("Ray tracing upkeep", r"ray-tracing|position copies for the builds|CollisionRaytraced"),
    ("Screen-space shading", r"ScreenSpace|BentCones"),
    ("Fog, smoke, clouds", r"Raymarch|Cloud|DensityField|VolumePortals|Volumetric"),
    ("Lights on surfaces", r"Gather_Classified|GatherDensity|Transmission|Lighting|Deferred"),
    ("Classic shadow maps", r"ShadowRender|ShadowMask|Shadow"),
    ("Depth of field, blur", r"DOF|CoC|Blur|Prefilter|Composite|Autofocus|LensParam|NearPlane|Bokeh"),
    ("Upscaler and sharpening", r"upscale|DLSS|FSR|XeSS|RCAS|sharpen"),
    ("Water", r"Water|Wave"),
    ("Layer's own copies", r"^layer|upload|cop(y|ies)"),
]
ENTRY = re.compile(r"(.+?) (\d+\.\d{3}) \((\d+\.\d), (\d+\.\d{3})\)(?:; |$)")
TIMES = re.compile(
    r"per frame over (\d+) frames: graphics queue ([\d.]+) ms in \d+ kinds, compute queue ([\d.]+) ms.*?"
    r"longest stretch in ms\): (.*?); the draws of all pipelines", re.S)
FRAME = re.compile(r"([\d.]+) fps, ([\d.]+) ms/frame .*?(\d+) draws/frame")


def group(name):
    return next((title for title, pattern in GROUPS if re.search(pattern, name)), "Not named yet")


def read(path):
    start, frame, samples = None, None, []
    for line in open(path, encoding="utf-8", errors="replace"):
        line = re.sub(r"\x1b\[[0-9;]*m", "", line)
        stamp = re.match(r"(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)", line)
        if not stamp:
            continue
        at = datetime.datetime.fromisoformat(stamp.group(1))
        start = start or at
        if found := FRAME.search(line):
            frame = (float(found.group(1)), float(found.group(2)), int(found.group(3)))
        elif frame and (found := TIMES.search(line)):
            work = [(n, float(ms), float(count)) for n, ms, count, _ in ENTRY.findall(found.group(4))]
            samples.append({"minute": (at - start).total_seconds() / 60, "fps": frame[0], "ms": frame[1], "draws": frame[2],
                            "frames": int(found.group(1)), "graphics": float(found.group(2)),
                            "compute": float(found.group(3)), "work": work})
    return samples


def main():
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument("log")
    args.add_argument("--from", dest="first", type=float, default=0)
    args.add_argument("--to", dest="last", type=float, default=1e9)
    args = args.parse_args()
    samples = [s for s in read(args.log) if args.first <= s["minute"] <= args.last]
    # Reports that mix gameplay with a menu or loading screen would hide the cost.
    world = [s for s in samples if s["draws"] >= 1000 and s["graphics"] > 0.6 * 1000 / s["fps"]]
    if not world:
        raise SystemExit(f"No measured frames in the world ({len(samples)} reports in all). Was measuring on?")
    frames = sum(s["frames"] for s in world)
    total = sum(s["graphics"] * s["frames"] for s in world) / frames
    print(f"{len(world)} reports in the world, minute {world[0]['minute']:.1f} to {world[-1]['minute']:.1f}; "
          f"median {statistics.median(s['fps'] for s in world):.1f} fps, {statistics.median(s['draws'] for s in world):.0f} draws")
    print(f"Card, graphics queue: {total:.1f} ms a frame\n")
    by_group, by_name = collections.Counter(), collections.Counter()
    for s in world:
        for name, ms, _ in s["work"]:
            # "between lists" holds the whole; the ones with a reason are parts of it.
            if name.startswith("between lists:"):
                continue
            by_group[group(name)] += ms * s["frames"] / frames
            by_name[name] += ms * s["frames"] / frames
    print(f"{'ms':>6} {'part':>5}  what")
    for title, ms in by_group.most_common():
        print(f"{ms:6.2f} {100 * ms / total:4.0f}%  {title}")
    rest = total - sum(ms for title, ms in by_group.items() if title != "Between work, waiting")
    print(f"{max(rest, 0):6.2f} {100 * max(rest, 0) / total:4.0f}%  smaller things the log leaves out\n\nThe 25 heaviest:")
    for name, ms in by_name.most_common(25):
        print(f"{ms:6.2f}  {name[:150]}   [{group(name)}]")


if __name__ == "__main__":
    main()
