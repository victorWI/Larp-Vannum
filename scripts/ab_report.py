#!/usr/bin/env python3
"""What each switched choice is worth, from a measuring run.

Usage: ab_report.py <vannum-measure.log>

Two tests share the reports of the card's times (one about every five seconds):
- the A/B test, always on in a measuring run: two choices by turns. Each report is compared
  with the ones around it, after taking out what the number of draws explains.
- the settings test, F12: one of the title's settings at its lowest, between two reports as
  it was. Each is compared with those two.
- the program test, F10 > Vannum: the heaviest compute programs, each sort of translation
  between two reports as it was, compared by each program's own card time.
"""
import re
import statistics
import sys

FRAME = re.compile(r"([\d.]+) fps, ([\d.]+) ms/frame .*?(\d+) draws/frame")
STATE = re.compile(r"a/b test.*?ran with (.*)")
PAIR = re.compile(r"(\w+)=(true|false)")
NAMES = {
    "finer_direct": "finer direct writes",
    "object_direct": "buffers written directly",
    "heap_direct": "direct writes",
    "spread_updates": "spread updates",
    "more_translators": "12 list translators (against 8)",
    "frame_pacing": "smooth frame pacing",
    "more_lists": "384 lists in flight (against 256)",
    "record_priority": "recording threads at highest priority",
    "primary_cores": "the frame's threads on one hardware thread per core",
    "object_direct": "buffer objects written straight to the card",
}
NUM = re.compile(r"\b(p95_ms|p99_ms|jitter_ms|zigzag|hitches|max_ms)=([\d.]+)")
# How even the frames were, from 0.5.11 on (none before).
SPACING = ("jitter_ms", "zigzag", "p99_ms", "hitches")
TRIED = re.compile(r'(?:settings|light|program) test \(F1[02]\): the frames.*?setting="([^"]+)"')
PROGRAM_TURN = re.compile(r'program test \(F10\): this report\'s programs.*?turn=(\d+) setting="([^"]+)" programs="([^"]*)"')
PROGRAM_START = re.compile(r'program test \(F10\): starts.*?programs="([^"]*)"')
PROGRAM_RESULT = re.compile(r'program test \(F10\): result (.*)')
PROGRAM_SAVED = re.compile(r'program test \(F10\): (picks saved.*|no sort was clearly faster.*|stopped before its end.*'
                           r'|the picks together.*|not begun.*|the graphics queue took longer.*|the builds took too long.*'
                           r'|no other build.*|not run since the test began.*|turns with programs being built.*'
                           r'|programs were being built.*|too few turns.*|not begun in time.*)')
# The same rule as the game's (`larp_gpu::tuning`): faster every round, in two rounds or more,
# by 0.03 ms, 5 percent and twice the drift of "as it was".
MIN_ROUNDS, MIN_GAIN_MS, MIN_SHARE, NOISE_TIMES = 2, 0.03, 0.05, 2.0
# Programs were being built in that report (0.5.17): its frames are not like the others'.
BUILDING = re.compile(r"\bbuilding=true\b")
CARD = re.compile(r"the card's time by what ran .*?graphics queue ([\d.]+) ms")
ENTRY = re.compile(r"([^;]+?) (\d+\.\d{3}) \((\d+\.\d), (\d+\.\d{3})\)(?:; |$)")
GROUPS = {
    "idle between lists": r"^between lists$",
    "behind the copy queue": r"behind a wait for the copy queue",
    "bounced light": r"a53a7977fe762268|2fe078146e7045ff|be14e72d86362031|IrradianceCache",
    "screen volumes": r"5a51983c7d66607b|b80cd30e37e3fa05|ba8d7e9186d13c60",
    "structure updates": r"structure updates",
}


# 0.5.17: reports that a slow stretch clouds are left out of every comparison: before the
# game's programs are built after a start, while any program is still being made, and for a
# while after a setting is changed in the game or in F10 > Vannum (programs rebuild, memory
# refills). Two starts then compare like with like.
SETTLE_S = 30
STAMP = re.compile(r"^(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d(?:\.\d+)?)Z")
BEING_MADE = re.compile(r"\((\d+) being made\)")
BUILT = re.compile(r"render phases are built|startup queue drained")
CHANGED = re.compile(r"settings: changed in game|F10, Vannum: picked")
LEFT_OUT = {"before the programs were built": 0, "programs being made": 0, "right after a change": 0}


def stamp(line):
    m = STAMP.match(line)
    if not m:
        return None
    from datetime import datetime
    return datetime.fromisoformat(m[1] + "+00:00").timestamp()


def read(path):
    rows, frame, state, spacing = [], None, None, {}
    building = False
    names = ["", ""]
    built_at, quiet_from, making = None, 0.0, 0
    for line in open(path, encoding="utf-8", errors="replace"):
        line = re.sub(r"\x1b\[[0-9;]*m", "", line)
        t = stamp(line)
        if BUILT.search(line) and t is not None and built_at is None:
            built_at = t
        if CHANGED.search(line) and t is not None:
            quiet_from = max(quiet_from, t + SETTLE_S)
        if m := STATE.search(line):
            pairs = PAIR.findall(m[1])
            names = [NAMES.get(k, k) for k, _ in pairs]
            state = tuple(v == "true" for _, v in pairs)
            spacing = {k: float(v) for k, v in NUM.findall(m[1])}
        elif m := TRIED.search(line):
            state = m[1]
            building = bool(BUILDING.search(line))
        elif m := CARD.search(line):
            row = None  # a menu or a loading screen: no neighbour across it
            clouded = None
            if t is not None and (built_at is None or t < built_at + SETTLE_S):
                clouded = "before the programs were built"
            elif making or building:
                clouded = "programs being made"
            elif t is not None and t < quiet_from:
                clouded = "right after a change"
            if state is not None and frame and frame[1] > 2000 and frame[0] < 250:
                if clouded:
                    LEFT_OUT[clouded] += 1
                else:
                    row = {"state": state, "frame": frame[0], "draws": frame[1], "card work": float(m[1]), **spacing}
                    body = line.split("longest stretch in ms): ", 1)[1].split("; the draws of all")[0]
                    row["work"] = {n.strip(): float(ms) for n, ms, _, _ in ENTRY.findall(body)}
                    for name, pattern in GROUPS.items():
                        row[name] = sum(ms for n, ms in row["work"].items() if re.search(pattern, n))
            rows.append(row)
            state, spacing, building = None, {}, False
        elif m := FRAME.search(line):
            frame = (float(m[2]), int(m[3]))
            made = BEING_MADE.search(line)
            making = int(made[1]) if made else 0
    return rows, names


def slope(rows, key):
    xs, ys = [r["draws"] for r in rows], [r[key] for r in rows]
    mx, my = statistics.fmean(xs), statistics.fmean(ys)
    var = sum((x - mx) ** 2 for x in xs)
    return sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / var if var else 0.0


def worth(rows, key, which):
    """The change by the choice `which`: every report against its neighbours in the other state."""
    per_draw = slope([r for r in rows if r], key)
    diffs = []
    step = 2 ** which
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


def ab(rows, names):
    rows = [r if r and isinstance(r["state"], tuple) else None for r in rows]
    good = [r for r in rows if r]
    print(f"A/B test: {len(good)} reports in the world")
    if len(good) < 12:
        print("  too few, drive for at least five minutes\n")
        return
    print(f"  median {statistics.median(r['frame'] for r in good):.1f} ms a frame\n")
    for which, name in enumerate(names):
        if all(r["state"][which] for r in good):
            print(f"{name}: on all the time, nothing to compare\n")
            continue
        if not any(r["state"][which] for r in good):
            print(f"{name}: never on in this run, nothing to compare\n")
            continue
        print(f"{name} on, against off (ms a frame or counts, below 0 is better):")
        keys = ("frame", *[k for k in SPACING if all(k in r for r in good)], "card work", *GROUPS)
        for key in keys:
            if found := worth(rows, key, which):
                change, spread, n = found
                sure = "" if abs(change) > spread else "   (within the noise)"
                print(f"  {change:+6.2f} ± {spread:.2f}  {key}  [{n}]{sure}")
        print()


def settings(rows):
    # A run of reports with one label is one phase; of a longer one the first has the title's
    # stop in it.
    phases = []
    for row in rows:
        if not row or not isinstance(row["state"], str):
            phases.append(None)
        elif phases and phases[-1] and phases[-1][0]["state"] == row["state"]:
            phases[-1].append(row)
        else:
            phases.append([row])
    phases = [p and (p[1:] if len(p) > 1 else p) for p in phases]
    tried = []
    for i, phase in enumerate(phases):
        if not phase or phase[0]["state"] == "as it was":
            continue
        around = [r for j in (i - 1, i + 1) if 0 <= j < len(phases) and phases[j] for r in phases[j] if r["state"] == "as it was"]
        if around:
            mean = lambda rs, key: statistics.fmean(r[key] for r in rs)
            noise = max(r["frame"] for r in around) - min(r["frame"] for r in around)
            change = mean(phase, "frame") - mean(around, "frame")
            names = {n for r in phase + around for n in r["work"] if not n.startswith("between")}
            by = {n: statistics.fmean(r["work"].get(n, 0) for r in phase) - statistics.fmean(r["work"].get(n, 0) for r in around) for n in names}
            most = sorted(by.items(), key=lambda kv: kv[1])[:3]
            tried.append((change, noise, phase[0]["state"], mean(around, "frame"), most))
    if not tried:
        print("Settings test: not run (F12 in a measuring run, standing still)")
        return
    print("Settings test, each at its lowest (ms a frame, below 0 is faster):")
    for change, noise, name, before, most in sorted(tried, key=lambda t: t[0]):
        saves = ", ".join(f"{n[:60]} {ms:+.2f}" for n, ms in most if ms < -0.1)
        print(f"  {change:+6.2f} ± {noise:.2f} of {before:.1f}  {name}   {saves}")


def programs(path):
    """Each program's own card time in each sort against the reports as it was around it.
    "programs=picks" is the winners together, at the end, before the game keeps them."""
    tests, turns, names, notes = [], {}, {}, []
    for line in open(path, encoding="utf-8", errors="replace"):
        line = re.sub(r"\x1b\[[0-9;]*m", "", line)
        if m := PROGRAM_START.search(line):
            turns = {}
            tests.append(turns)
            for entry in m[1].split("; "):
                hash_, _, rest = entry.partition(" ")
                names[hash_] = rest.split(" ", 1)[1].strip("()") if " " in rest else hash_
        elif m := PROGRAM_TURN.search(line):
            times = {h: float(ms) for h, _, ms in (e.partition("=") for e in m[3].split())}
            # A turn with programs being built is left out, as the game leaves it out.
            turns[int(m[1])] = (m[2], {} if BUILDING.search(line) else times)
        elif m := PROGRAM_RESULT.search(line):
            notes.append(m[1])
        elif m := PROGRAM_SAVED.search(line):
            notes.append(m[1])
    if not tests:
        print("Program test: not run (F10 > Vannum > Program test in a measuring run, standing still)")
        return
    for n, turns in enumerate(tests, 1):
        if not turns:
            continue
        last = max(turns)
        hashes = sorted({h for _, times in turns.values() for h in times})
        print(f"Program test {n}, each program's own card time (ms a frame, below 0 is faster):")
        for h in hashes:
            found = {}
            for i in range(1, last):
                here, before, after = turns.get(i), turns.get(i - 1), turns.get(i + 1)
                if not (here and before and after) or here[0] == "as it was":
                    continue
                if before[0] != "as it was" or after[0] != "as it was":
                    continue
                v, b1, b2 = here[1].get(h, 0), before[1].get(h, 0), after[1].get(h, 0)
                if v <= 0 or b1 <= 0 or b2 <= 0:
                    continue
                found.setdefault(here[0], []).append((v - (b1 + b2) / 2, (b1 + b2) / 2, abs(b1 - b2)))
            if not found:
                continue
            print(f"  {h} {names.get(h, '')[:70]}")
            for sort, rows in sorted(found.items(), key=lambda kv: statistics.fmean(d for d, _, _ in kv[1])):
                change = statistics.fmean(d for d, _, _ in rows)
                base = statistics.fmean(b for _, b, _ in rows)
                drift = statistics.fmean(n for _, _, n in rows)
                clear = (len(rows) >= MIN_ROUNDS and all(d < 0 for d, _, _ in rows)
                         and -change >= max(MIN_GAIN_MS, MIN_SHARE * base, NOISE_TIMES * drift))
                mark = "   clearly faster" if clear else ""
                print(f"    {change:+6.3f} of {base:.3f}, drift {drift:.3f}  {sort}  [{len(rows)}]{mark}")
    for note in notes:
        print(f"  game: {note}")
    print()


def rounds(paths):
    """0.5.14: one log per start of a test run (rounds A, B, C). The world's reports of each,
    side by side: what can only be chosen at a start is compared here."""
    print("Rounds, the world's reports of each start (ms a frame; card busy = its work, idle = its waits):")
    for path in paths:
        rows, _ = read(path)
        good = [r for r in rows if r]
        if len(good) < 6:
            print(f"  {path}: too few reports ({len(good)})")
            continue
        frame = statistics.median(r["frame"] for r in good)
        work = statistics.median(r["card work"] for r in good)
        idle = statistics.median(r["idle between lists"] for r in good)
        p99 = statistics.median(r["p99_ms"] for r in good if "p99_ms" in r) if any("p99_ms" in r for r in good) else float("nan")
        draws = statistics.median(r["draws"] for r in good)
        print(f"  {path}: {len(good)} reports, frame {frame:.1f} ms ({1000 / frame:.0f} fps), p99 {p99:.1f}, "
              f"card queue {work:.1f} ms, {idle:.1f} of it idle between lists, {draws:.0f} draws")
    print()


def took_effect(path):
    """0.5.19: whether a round's own setting was really at work, from the log's own lines, so a
    round with no difference is told apart from a round whose setting did nothing."""
    import statistics as stats
    forced, said, compute_ms, overlap, copy_done, uploads, copy_wait = None, [], [], [], [], [], []
    subrender_off = queue_on = submit_ahead = False
    for line in open(path, encoding="utf-8", errors="replace"):
        if forced is None and "preset read" in line:
            m = re.search(r'test_round="([A-Z])"', line)
            forced = (m[1] if m else "?", re.findall(r'"(LARP_[A-Z_]+=[^"]*)"', line))
        if "larp_gpu::submitahead" in line:
            submit_ahead = True
        if "async compute queue enabled" in line:
            queue_on = True
        if "recording threads:" in line and "async compute off" in line:
            subrender_off = True
        if (m := re.search(r"compute queue ([\d.]+) ms in (\d+) kinds", line)) and "graphics queue" in line:
            compute_ms.append(float(m[1]))
        if (m := re.search(r"LARP_FRAME_OVERLAP on.*?ran the frame before ([\d.]+) %", line)):
            overlap.append(float(m[1]))
        if (m := re.search(r"copy waits on the processor \(LARP_COPY_WAIT_ON_CPU\), per frame: ([\d.]+) copies done", line)):
            copy_done.append(float(m[1]))
        if (m := re.search(r"layer: uploads ahead of the lists ([\d.]+)", line)):
            uploads.append(float(m[1]))
        if (m := re.search(r"behind a wait for the copy queue ([\d.]+)", line)):
            copy_wait.append(float(m[1]))
    med = lambda v: stats.median(v) if v else 0.0
    if not forced:
        return
    round_, vars_ = forced
    for v in vars_:
        key = v.split("=", 1)[0]
        if key == "LARP_SUBMIT_AHEAD":
            said.append("submissions handed to our thread: " + ("yes, its reports are in the log" if submit_ahead else "NO report of it, it did not run"))
        elif key == "LARP_ASYNC_COMPUTE":
            work = med(compute_ms)
            why = " (the game's own async compute was off: the extra recording threads turn it off)" if subrender_off and work == 0 else ""
            said.append(f"async compute: queue {'made' if queue_on else 'NOT made'}, {work:.2f} ms of the game's work on it a frame{why}"
                        + ("" if work > 0 else " -> NO EFFECT"))
        elif key == "LARP_FRAME_OVERLAP":
            share = med(overlap)
            said.append(f"frame overlap: {share:.1f} % of presents while the card still ran the frame before"
                        + (" -> NO EFFECT, the game itself never ran ahead" if share < 5 else ""))
        elif key == "LARP_COPY_WAIT_ON_CPU":
            said.append(f"copy waits on the processor: {med(copy_done):.1f} queue waits taken off a frame"
                        + (" -> NO EFFECT" if not copy_done or med(copy_done) < 0.5 else ""))
        elif key == "LARP_PRELUDE_UPLOADS":
            said.append(f"uploads in the frame's lists: {med(uploads):.2f} ms a frame of them on the graphics queue"
                        + (" -> NO EFFECT" if not uploads else ""))
        elif key == "LARP_SUBRENDER_WORKERS":
            said.append(f"recording threads: {v.split('=', 1)[1]} asked, the extra ones {'still ON' if subrender_off else 'off'}")
    said.append(f"the card's wait for the copy queue: {med(copy_wait):.2f} ms a frame")
    print(f"  round {round_}: " + ("; ".join(said) if said else "as you have it"))


def left_out():
    """Says what [`read`] left out of the log read last, and starts the count again."""
    if any(LEFT_OUT.values()):
        print("Left out as clouded: " + ", ".join(f"{n} {k}" for k, n in LEFT_OUT.items() if n) + "\n")
    for k in LEFT_OUT:
        LEFT_OUT[k] = 0


def main():
    if len(sys.argv) > 2:
        rounds(sys.argv[1:])
        print("Did each round's setting work? (from its own log lines)")
        for path in sys.argv[1:]:
            took_effect(path)
        print()
        for k in LEFT_OUT:  # counted again below, for each log
            LEFT_OUT[k] = 0
    for path in sys.argv[1:]:
        if len(sys.argv) > 2:
            print(f"== {path}")
        rows, names = read(path)
        ab(rows, names)
        settings(rows)
        programs(path)
        left_out()


main()
