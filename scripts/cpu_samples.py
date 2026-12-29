#!/usr/bin/env python3
"""Where the processor's time goes, by function, from the processor samples of a measuring run.

Usage: cpu_samples.py <log> [--symbols vodka-symbols.zip | --map vodka.map] [--from MIN] [--to MIN]
                      [--top N] [--kind TEXT]

The log is logs/vannum-measure.log (or any log with LARP_CARD_TIMES on): every 5 s the sampler
(crates/larp-gpu/src/cpusamples.rs) writes one line per thread kind with the cycles it saw by
module and by 16-byte block of vodka.exe. This sums those lines over the run (or the minutes
asked for, counted from the log's first line) and names vodka.exe's blocks with the link map of
the same build: vodka.map, in the release's vodka-symbols.zip. Without a map the blocks are
printed as addresses.

The map names the function a block starts in as the linker saw it: code the optimiser inlined
counts for the function it was inlined into.
"""
import argparse
import bisect
import collections
import datetime
import io
import re
import shutil
import subprocess
import sys
import zipfile

KIND = re.compile(r'cpu samples of "(.*?)" \(Mcycles\): total=([\d.]+); modules (.*?); own blocks ?(.*)$')
IMAGE = re.compile(r"cpu samples: image (\S+) at (0x[0-9a-f]+), size (0x[0-9a-f]+), timestamp ([0-9a-f]{8})")
STAMP = re.compile(r"(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)")
PAIR = re.compile(r"(\S+)=([\d.]+)")


def read_log(path, start_min=None, end_min=None):
    """Sums the per-kind lines: {kind: {"total", "modules": Counter, "blocks": Counter}}, and the
    image line's fields (or None)."""
    kinds = collections.defaultdict(lambda: {"total": 0.0, "modules": collections.Counter(), "blocks": collections.Counter()})
    image, first, intervals, inside = None, None, 0, True
    with open(path, encoding="utf-8", errors="replace") as lines:
        text = lines.read().splitlines()
    for line in text:
        line = re.sub(r"\x1b\[[0-9;]*m", "", line)
        if stamp := STAMP.match(line):
            at = datetime.datetime.fromisoformat(stamp.group(1))
            first = first or at
            minute = (at - first).total_seconds() / 60
            inside = not ((start_min is not None and minute < start_min) or (end_min is not None and minute > end_min))
        if found := IMAGE.search(line):
            image = {"name": found.group(1), "base": int(found.group(2), 16), "size": int(found.group(3), 16),
                     "timestamp": found.group(4)}
            continue
        if not inside:
            continue
        found = KIND.search(line)
        if not found:
            continue
        kind = kinds[found.group(1)]
        kind["total"] += float(found.group(2))
        for name, weight in PAIR.findall(found.group(3)):
            kind["modules"][name] += float(weight)
        for rva, weight in PAIR.findall(found.group(4)):
            kind["blocks"][int(rva, 16)] += float(weight)
        intervals += 1
    return dict(kinds), image, intervals


SYMBOL = re.compile(r"^\s*([0-9a-fA-F]{4}):([0-9a-fA-F]{8})\s+(\S+)\s+([0-9a-fA-F]{8,16})\b")
SECTION = re.compile(r"^\s*([0-9a-fA-F]{4}):([0-9a-fA-F]{8})\s+([0-9a-fA-F]{8})H\s+(\S+)\s+(\S+)\s*$")


def read_map(text):
    """The link map's functions: (sorted RVAs, names at them, timestamp or None)."""
    preferred, stamp, code, symbols = None, None, set(), {}
    for line in text.splitlines():
        if m := re.match(r"^\s*Timestamp is ([0-9a-fA-F]{8})", line):
            stamp = m.group(1).lower()
        elif m := re.match(r"^\s*Preferred load address is ([0-9a-fA-F]+)", line):
            preferred = int(m.group(1), 16)
        elif m := SECTION.match(line):
            if m.group(5).upper() == "CODE":
                code.add(int(m.group(1), 16))
        elif (m := SYMBOL.match(line)) and preferred is not None:
            section, va = int(m.group(1), 16), int(m.group(4), 16)
            if section == 0 or va < preferred or (code and section not in code):
                continue
            symbols.setdefault(va - preferred, m.group(3))
    rvas = sorted(symbols)
    return rvas, [symbols[r] for r in rvas], stamp


def map_text(path):
    if path.lower().endswith(".zip"):
        with zipfile.ZipFile(path) as z:
            name = next((n for n in z.namelist() if n.lower().endswith(".map")), None)
            if name is None:
                sys.exit(f"{path} holds no .map")
            return io.TextIOWrapper(z.open(name), encoding="utf-8", errors="replace").read()
    with open(path, encoding="utf-8", errors="replace") as f:
        return f.read()


ESCAPES = {"$LT$": "<", "$GT$": ">", "$RF$": "&", "$BP$": "*", "$C$": ",", "$SP$": "@"}


def demangle_legacy(name):
    """A Rust legacy symbol (`_ZN...E`) as a path, without its hash; anything else unchanged."""
    s = name[1:] if name.startswith("__ZN") else name
    if not s.startswith("_ZN") or not s.endswith("E"):
        return name
    s, parts = s[3:-1], []
    while s:
        m = re.match(r"(\d+)", s)
        if not m:
            return name
        n = int(m.group(1))
        part, s = s[len(m.group(1)):len(m.group(1)) + n], s[len(m.group(1)) + n:]
        parts.append(part)
    if parts and re.fullmatch(r"h[0-9a-f]{16}", parts[-1]):
        parts.pop()

    def unescape(part):
        if part.startswith("_$"):
            part = part[1:]
        part = re.sub(r"\$u([0-9a-f]+)\$", lambda m: chr(int(m.group(1), 16)), part)
        for escape, text in ESCAPES.items():
            part = part.replace(escape, text)
        return part.replace("..", "::")
    return "::".join(unescape(p) for p in parts)


def demangle_all(names):
    """Names for people: legacy Rust symbols here, v0 ones (`_R`) through rustfilt or c++filt if
    either is installed."""
    out = {n: demangle_legacy(n) for n in names}
    v0 = [n for n in names if n.startswith("_R")]
    tool = shutil.which("rustfilt") or shutil.which("c++filt")
    if v0 and tool:
        try:
            done = subprocess.run([tool], input="\n".join(v0), capture_output=True, text=True, timeout=60).stdout.splitlines()
            if len(done) == len(v0):
                out.update(zip(v0, (re.sub(r"::h[0-9a-f]{16}$", "", d) for d in done)))
        except (OSError, subprocess.SubprocessError):
            pass
    return out


def function_of(rvas, names, rva):
    i = bisect.bisect_right(rvas, rva) - 1
    return names[i] if i >= 0 else None


def report(kinds, symbols=None, top=25, only=None, out=None):
    out = out or sys.stdout
    everything = sum(k["total"] for k in kinds.values())
    if everything <= 0:
        print("No processor samples in this log (LARP_CARD_TIMES on, LARP_CPU_SAMPLES not 0?).", file=out)
        return
    named = {}
    if symbols:
        rvas, names, _ = symbols
        used = {function_of(rvas, names, rva) for k in kinds.values() for rva in k["blocks"]} - {None}
        named = demangle_all(sorted(used))

    def name_of(rva):
        if not symbols:
            return f"vodka.exe+{rva:#x}"
        found = function_of(symbols[0], symbols[1], rva)
        return named.get(found, found) if found else f"vodka.exe+{rva:#x}"

    order = sorted(kinds.items(), key=lambda kv: -kv[1]["total"])
    every = {"total": everything, "modules": collections.Counter(), "blocks": collections.Counter()}
    for _, k in order:
        every["modules"].update(k["modules"])
        every["blocks"].update(k["blocks"])
    for kind, k in [("all thread kinds", every)] + order:
        if only and only not in kind:
            continue
        total = k["total"]
        print(f"\n== {kind}: {100 * total / everything:.1f}% of the sampled cycles ({total / 1e3:.1f} Gcycles)", file=out)
        modules = ", ".join(f"{m} {100 * w / total:.1f}%" for m, w in k["modules"].most_common(10) if w / total >= 0.005)
        print(f"   modules: {modules}", file=out)
        functions = collections.Counter()
        for rva, weight in k["blocks"].items():
            functions[name_of(rva)] += weight
        own = sum(functions.values())
        if not own:
            continue
        print("   vodka.exe's functions (share of the kind, of all):", file=out)
        for name, weight in functions.most_common(top):
            print(f"   {100 * weight / total:6.2f}% {100 * weight / everything:6.2f}%  {name}", file=out)


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("log")
    p.add_argument("--symbols", "--map", dest="symbols", help="vodka-symbols.zip or vodka.map of the same build")
    p.add_argument("--from", dest="start", type=float, help="from this minute of the log")
    p.add_argument("--to", dest="end", type=float, help="to this minute of the log")
    p.add_argument("--top", type=int, default=25, help="functions per kind")
    p.add_argument("--kind", help="only kinds whose name has this text")
    a = p.parse_args(argv)
    kinds, image, intervals = read_log(a.log, a.start, a.end)
    symbols = None
    if a.symbols:
        symbols = read_map(map_text(a.symbols))
        if image and symbols[2] and image["timestamp"] != symbols[2]:
            print(f"warning: the map is of another vodka.exe (map {symbols[2]}, log {image['timestamp']}): names will be wrong",
                  file=sys.stderr)
    if image:
        print(f"{image['name']} at {image['base']:#x}, timestamp {image['timestamp']}; {intervals} kind lines summed")
    report(kinds, symbols, a.top, a.kind)


if __name__ == "__main__":
    main()
