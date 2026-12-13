"""Read Linux /proc metrics for the test postgres tree; no cgroup limit imposed."""
import json
import os
import sys
import time

postgres = int(sys.argv[1])
stop_file = sys.argv[2]
clk_tck = os.sysconf("SC_CLK_TCK")
started = time.monotonic()
first = {}
latest = {}
peak_pss_kib = 0
samples = 0
while True:
    tree = {postgres}
    # Some container runtimes omit /proc/PID/task/PID/children. Read the
    # parent relation from each visible stat row instead.
    for entry in os.scandir("/proc"):
        if not entry.name.isdecimal():
            continue
        try:
            with open(f"/proc/{entry.name}/stat", encoding="utf-8") as f:
                if int(f.read().rsplit(")", 1)[1].split()[1]) == postgres:
                    tree.add(int(entry.name))
        except (FileNotFoundError, PermissionError, ProcessLookupError):
            continue
    pss_kib = 0
    for pid in tree:
        try:
            with open(f"/proc/{pid}/stat", encoding="utf-8") as f:
                stats = f.read().rsplit(")",1)[1].split()
                ticks = int(stats[11])+int(stats[12])
                first.setdefault(pid,ticks)
                latest[pid]=ticks
            with open(f"/proc/{pid}/smaps_rollup", encoding="utf-8") as f:
                for line in f:
                    if line.startswith("Pss:"):
                        pss_kib += int(line.split()[1])
                        break
        except (FileNotFoundError, PermissionError, ProcessLookupError):
            continue
    peak_pss_kib=max(peak_pss_kib,pss_kib)
    samples+=1
    if os.path.exists(stop_file):
        break
    time.sleep(0.10)
seconds=max(.001,time.monotonic()-started)
cpu_seconds=sum(ticks-first[pid] for pid,ticks in latest.items())/clk_tck
print(json.dumps(dict(process_tree=True, samples=samples, elapsed_s=seconds, observed_cpu_seconds=cpu_seconds, observed_avg_cpu_cores=cpu_seconds/seconds, postgres_peak_pss_kib=peak_pss_kib or None, notes="Sampled process tree. CPU for backends that start/exit between samples can be missed. PSS excludes kernel page cache, HTTP app, Caddy, and load client.")))
