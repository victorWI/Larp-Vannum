#!/usr/bin/env python3
"""Where the processor's time goes, by function, from the processor samples of a measuring run.

Usage: cpu_samples.py <log> [--symbols vodka-symbols.zip | --map vodka.map] [--from MIN] [--to MIN]
                      [--top N] [--kind TEXT]

The log is logs/vannum-measure.log (or any log with LARP_CARD_TIMES on): every 5 s the sampler
(crates/larp-gpu/src/cpusamples.rs) writes one line per thread kind with the cycles it saw by
module, and every 30 s one per kind with the cycles since the start by 16-byte block of
vodka.exe (its heaviest 400). This sums the module lines over the run (or the minutes asked for,
counted from the log's first line), takes the blocks of those minutes from the lines since the
start, and names them with the link map of the same build: vodka.map, in the release's
vodka-symbols.zip. Without a map the blocks are printed as addresses. "Busy code" leaves out the
samples taken in a system call (mostly waits) and rescales the rest.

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

KIND = re.compile(r'cpu samples of "(.*?)" \(Mcycles\): total=([\d.]+); modules (.*)$')
SINCE = re.compile(r'cpu samples since the start of "(.*?)" \(Mcycles\): total=([\d.]+); (\S+)=([\d.]+); blocks ?(.*)$')
IMAGE = re.compile(r"cpu samples: image (\S+) at (0x[0-9a-f]+), size (0x[0-9a-f]+), timestamp ([0-9a-f]{8})")
STAMP = re.compile(r"(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d)")
PAIR = re.compile(r"(\S+)=([\d.]+)")


def new_kind():
    return {"total": 0.0, "modules": collections.Counter(), "since": 0.0, "own": 0.0, "blocks": collections.Counter()}


def read_log(path, start_min=None, end_min=None):
    """Per kind: the 5-s lines summed over the minutes asked for ("total", "modules"), and the
    blocks of vodka.exe from the lines since the start: the last one in those minutes less the
    last one before them ("since": the kind's cycles, "own": those in vodka.exe, "blocks").
    Also the image line's fields (or None) and how many 5-s lines were summed."""
    kinds = collections.defaultdict(new_kind)
    before, after = {}, {}
    image, first, intervals, where = None, None, 0, "in"
    with open(path, encoding="utf-8", errors="replace") as lines:
        text = lines.read().splitlines()
    for line in text:
        line = re.sub(r"\x1b\[[0-9;]*m", "", line)
        if stamp := STAMP.match(line):
            at = datetime.datetime.fromisoformat(stamp.group(1))
            first = first or at
            minute = (at - first).total_seconds() / 60
            where = ("before" if start_min is not None and minute < start_min
                     else "after" if end_min is not None and minute > end_min else "in")
        if found := IMAGE.search(line):
            image = {"name": found.group(1), "base": int(found.group(2), 16), "size": int(found.group(3), 16),
                     "timestamp": found.group(4)}
            continue
        if found := SINCE.search(line):
            if where != "after":
                (before if where == "before" else after)[found.group(1)] = (
                    float(found.group(2)), float(found.group(4)),
                    {int(rva, 16): float(w) for rva, w in PAIR.findall(found.group(5))})
            continue
        if where != "in" or not (found := KIND.search(line)):
            continue
        kind = kinds[found.group(1)]
        kind["total"] += float(found.group(2))
        for name, weight in PAIR.findall(found.group(3)):
            kind["modules"][name] += float(weight)
        intervals += 1
    for name, (total, own, blocks) in after.items():
        old_total, old_own, old_blocks = before.get(name, (0.0, 0.0, {}))
        kind = kinds[name]
        kind["since"], kind["own"] = max(total - old_total, 0.0), max(own - old_own, 0.0)
        for rva, weight in blocks.items():
            if weight > old_blocks.get(rva, 0.0):
                kind["blocks"][rva] = weight - old_blocks.get(rva, 0.0)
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


def busy_code(modules):
    """The modules' weights with the samples in a system call left out."""
    return collections.Counter({m: w for m, w in modules.items() if not m.endswith("[syscall]")})


def shares(modules, total, n=10):
    return ", ".join(f"{m} {100 * w / total:.1f}%" for m, w in modules.most_common(n) if total and w / total >= 0.005)


def report(kinds, symbols=None, top=25, only=None, out=None):
    out = out or sys.stdout
    everything = sum(k["total"] for k in kinds.values())
    since_all = sum(k["since"] for k in kinds.values())
    if everything <= 0 and since_all <= 0:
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

    order = sorted(kinds.items(), key=lambda kv: -max(kv[1]["total"], kv[1]["since"]))
    every = new_kind()
    for _, k in order:
        for field in ("total", "since", "own"):
            every[field] += k[field]
        every["modules"].update(k["modules"])
        every["blocks"].update(k["blocks"])
    for kind, k in [("all thread kinds", every)] + order:
        if only and only not in kind:
            continue
        total = k["total"]
        share = 100 * total / everything if everything else 0.0
        print(f"\n== {kind}: {share:.1f}% of the sampled cycles ({total / 1e3:.1f} Gcycles)", file=out)
        print(f"   modules: {shares(k['modules'], total)}", file=out)
        busy = busy_code(k["modules"])
        running = sum(busy.values())
        if total:
            print(f"   busy code ({100 * running / total:.0f}% of its samples, system calls left out): {shares(busy, running)}",
                  file=out)
        functions = collections.Counter()
        for rva, weight in k["blocks"].items():
            functions[name_of(rva)] += weight
        if not functions or not k["since"]:
            continue
        listed = sum(functions.values())
        print(f"   vodka.exe {100 * k['own'] / k['since']:.1f}% of the kind; its functions (share of the kind, of all; "
              f"the blocks listed hold {100 * listed / max(k['own'], 1e-9):.0f}% of it):", file=out)
        for name, weight in functions.most_common(top):
            print(f"   {100 * weight / k['since']:6.2f}% {100 * weight / since_all:6.2f}%  {name}", file=out)


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("log")
    p.add_argument("--symbols", "--map", dest="symbols", help="vodka-symbols.zip or vodka.map of the same build")
    p.add_argument("--from", dest="start", type=float, help="from this minute of the log (blocks: to the 30 s before)")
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
