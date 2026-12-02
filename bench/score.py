#!/usr/bin/env python3
"""Score one k6 run the way the Laravel benchmark README describes:
non-overlapping 10-second windows, best full window with zero HTTP failures."""
import gzip, json, re, sys, calendar, time
from collections import defaultdict

run = sys.argv[1].rstrip("/")
WINDOW = 10.0
_cache = {}

def epoch(stamp):  # 2026-11-18T15:22:03.620287232Z
    head, _, frac = stamp.rstrip("Z").partition(".")
    base = _cache.get(head)
    if base is None:
        base = calendar.timegm(time.strptime(head, "%Y-%m-%dT%H:%M:%S"))
        _cache[head] = base
    return base + (float("0." + frac) if frac else 0.0)

ok = defaultdict(int); failed = defaultdict(int); dropped = defaultdict(float)
bad_checks = defaultdict(int); durations = defaultdict(list)
first = last = None
wanted = ('"metric":"http_req_failed"', '"metric":"http_req_duration"',
          '"metric":"dropped_iterations"', '"metric":"checks"')
points = []
with gzip.open(f"{run}/samples.json.gz", "rt") as lines:
    for line in lines:
        if '"type":"Point"' not in line or not any(w in line for w in wanted):
            continue
        point = json.loads(line)
        data = point["data"]; tags = data.get("tags") or {}
        metric = point["metric"]
        if metric != "dropped_iterations" and tags.get("phase") != "load":
            continue
        t = epoch(data["time"])
        if metric == "http_req_failed":
            first = t if first is None else min(first, t)
            last = t if last is None else max(last, t)
        points.append((metric, t, data["value"]))

for metric, t, value in points:
    w = int((t - first) // WINDOW)
    if metric == "http_req_failed":
        (failed if value else ok)[w] += 1
    elif metric == "http_req_duration":
        durations[w].append(value)
    elif metric == "dropped_iterations":
        dropped[w] += value
    elif metric == "checks" and value == 0:
        bad_checks[w] += 1

def pct(values, p):
    values = sorted(values)
    if not values: return None
    pos = (len(values) - 1) * p / 100
    lo = int(pos); hi = min(lo + 1, len(values) - 1)
    return values[lo] + (values[hi] - values[lo]) * (pos - lo)

full = int((last - first) // WINDOW)  # windows 0..full-1 are complete
cpu = []  # (time, percent of one core) for the app container
mysql_cpu = []; mem_peak = 0.0
def mib(text):
    value = float(re.match(r"[0-9.]+", text).group()); unit = text[len(re.match(r"[0-9.]+", text).group()):]
    return value * {"KiB": 1 / 1024, "MiB": 1, "GiB": 1024, "B": 1 / 1048576}[unit]
try:
    for row in open(f"{run}/stats.txt"):
        parts = row.split()
        if len(parts) < 4 or not parts[2].endswith("%"): continue
        t = float(parts[0]); pct_cpu = float(parts[2].rstrip("%"))
        if parts[1] == "chirp-app":
            cpu.append((t, pct_cpu)); mem_peak = max(mem_peak, mib(parts[3]))
        elif parts[1] == "chirp-mysql":
            mysql_cpu.append((t, pct_cpu))
except FileNotFoundError:
    pass
k6_cpu = []
try:
    for row in open(f"{run}/stats-k6.txt"):
        parts = row.split()
        if len(parts) >= 3 and parts[2].endswith("%"): k6_cpu.append(float(parts[2].rstrip("%")))
except FileNotFoundError:
    pass

def cpu_in(w):
    a = first + w * WINDOW; b = a + WINDOW
    xs = [c for t, c in cpu if a <= t < b]
    return sum(xs) / len(xs) if xs else None

clean = [w for w in range(full) if failed[w] == 0 and ok[w] > 0]
best = max(clean, key=lambda w: ok[w]) if clean else None
total_ok = sum(ok.values()); total_failed = sum(failed.values())
result = {
    "run": run.split("/")[-1],
    "requests_ok": total_ok, "requests_failed": total_failed,
    "dropped_total": sum(dropped.values()), "failed_checks_total": sum(bad_checks.values()),
    "best_window": None if best is None else {
        "start_s": best * WINDOW, "rps": ok[best] / WINDOW,
        "p50_ms": pct(durations[best], 50), "p95_ms": pct(durations[best], 95),
        "p99_ms": pct(durations[best], 99), "dropped": dropped[best],
        "failed_checks": bad_checks[best], "cpu_pct": cpu_in(best)},
    "cpu_peak_pct": max((c for _, c in cpu), default=None),
    "memory_peak_mib": mem_peak,
    "mysql_cpu_peak_pct": max((c for _, c in mysql_cpu), default=None),
    "k6_cpu_peak_pct": max(k6_cpu, default=None),
    "windows": [{"start_s": w * WINDOW, "rps": ok[w] / WINDOW, "failed": failed[w],
                 "dropped": dropped[w], "p50_ms": pct(durations[w], 50),
                 "p99_ms": pct(durations[w], 99), "cpu_pct": cpu_in(w)} for w in range(full)],
}
json.dump(result, open(f"{run}/score.json", "w"), indent=1)
b = result["best_window"]
print(f"{result['run']}: ok={total_ok} failed={total_failed} dropped={result['dropped_total']:.0f} "
      f"bad_checks={result['failed_checks_total']} mem_peak={result['memory_peak_mib']:.0f}MiB cpu_peak app={result['cpu_peak_pct']} mysql={result['mysql_cpu_peak_pct']} k6={result['k6_cpu_peak_pct']}")
if b:
    print(f"  best clean 10s window @ {b['start_s']:.0f}s: {b['rps']:.0f} RPS  p50={b['p50_ms']:.1f} p95={b['p95_ms']:.1f} "
          f"p99={b['p99_ms']:.1f} ms  dropped={b['dropped']:.0f} cpu={b['cpu_pct']}")
if "-v" in sys.argv:
    for w in result["windows"]:
        print(f"   {w['start_s']:>5.0f}s rps={w['rps']:>7.0f} failed={w['failed']:>5} dropped={w['dropped']:>6.0f} "
              f"p50={w['p50_ms'] or 0:>7.1f} p99={w['p99_ms'] or 0:>8.1f} cpu={w['cpu_pct']}")
