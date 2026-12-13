"""Render reproducible Markdown from benchmark JSON artifacts."""
import json
from pathlib import Path
import sys

source = Path(sys.argv[1])
baseline = Path(sys.argv[2]) if len(sys.argv) > 2 else None

def get(path):
    return json.loads(path.read_text()) if path.exists() and path.stat().st_size else None

def ms(value):
    return "—" if value is None else f"{value:.1f}"

def result(size, workload):
    return get(source/f"{size}-{workload}.json")

print("""# PostgreSQL catalog benchmark

**Measured December 13, 2026.** Native PostgreSQL 17.12 on a shared AMD EPYC
9V74 test host. The database process tree was pinned to one logical CPU;
64 MiB shared buffers, 4 MiB work memory, JIT off. Four SQLx clients exercised
six query classes with warm-up before timing. The load generator was not pinned.
No container RAM quota was available, so this is **not** a verified 1 GiB or
2 GiB VPS simulation. SQLx timings include acquiring a connection, sending
queries to PostgreSQL and decoding results; they exclude HTTP, templates,
the reverse proxy, provider metadata fetches, and production internet latency.
Dataset sizes are counts of generated models; each has one generated source
row. This dataset does not represent the index volume of millions of revisions
and files, long model cards, or torrent records.
""")
print("| Models | Load | Measured requests / errors | p50 ms | p95 ms | p99 ms | Calls/s | Database MiB | Peak PostgreSQL PSS MiB | DB CPU cores sampled |")
print("|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|")
for size in (100_000,500_000,1_000_000):
    for workload in ("read","indexing"):
        r=result(size,workload)
        if not r:
            print(f"| {size:,} | {workload} | not completed | — | — | — | — | — | — | — |")
            continue
        resources=get(source/f"{size}-{workload}-resources.json") or {}
        # Initial run sampled only the postmaster until /proc parent traversal
        # was added. Do not report isolated postmaster readings as total PSS.
        reliable = "process_tree" in resources or size != 100_000
        pss=resources.get("postgres_peak_pss_kib")
        sampled_cores=resources.get("observed_avg_cpu_cores")
        stats=r["latency_ms"]
        print(f"| {size:,} | {workload} | {r['requests']} / {r['errors']} | {ms(stats['p50'])} | {ms(stats['p95'])} | {ms(stats['p99'])} | {r['requests_s']:.1f} | {r['db_bytes']/1048576:.1f} | {ms(pss/1024 if reliable and pss else None)} | {f'{sampled_cores:.2f}' if reliable and sampled_cores is not None else '—'} |")
print("""
PSS excludes operating-system page cache and non-database processes. CPU is
estimated from sampled process ticks and may miss short-lived backends.
Dashes mean no reliable reading was available.
""")
print("## Search latency by query class")
print()
print("| Models | Load | Exact p95 ms | Typo p95 ms | Recent browsing p95 ms | Filtered p95 ms | Broad p95 ms | Autocomplete p95 ms |")
print("|---:|---|---:|---:|---:|---:|---:|---:|")
for size in (100_000,500_000,1_000_000):
    for workload in ("read","indexing"):
        r=result(size,workload)
        if not r:continue
        vals=[ms(r['cases'][key]['p95_ms']) for key in ('specific','typo','browse','filtered','broad','autocomplete')]
        print(f"| {size:,} | {workload} | {' | '.join(vals)} |")
print()
print("The workload evenly includes an intentionally broad common query and a typo-only")
print("autocomplete query. Per-class sample counts are small, so these are illustrative")
print("tail timings rather than stable production SLO estimates. Limit expensive common")
print("queries with search-level rate limits and remeasure real traffic before launch.")
print()
print("## Indexing and startup")
print()
print("| Catalog target | Inserted model/source pairs | Seed wall time s | Model/source pairs per second | Concurrent metadata inserts/s | First DB connection ms |")
print("|---:|---:|---:|---:|---:|---:|")
for size in (100_000,500_000,1_000_000):
    seed=get(source/f"{size}-seed.json")
    reading=result(size,"read")
    writing=result(size,"indexing")
    if seed:
        count=seed['inserted_models']; seconds=seed['elapsed_ms']/1000
        print(f"| {size:,} | {count:,} | {seconds:.2f} | {count/seconds:,.0f} | {ms(writing and writing['concurrent_indexing_rows_s'])} | {ms(reading and reading['first_db_connection_ms'])} |")
startup=source/"postgres-startup-ms"
if startup.exists():
    print(f"\nLocal PostgreSQL boot until the launcher reports readiness: {startup.read_text().strip()} ms. "
          "That does not measure the Laravel app startup or Docker image cold start.")
print("""
Seed throughput is bulk synthetic SQL with indexes already in place. The
concurrent writer inserts 32 metadata rows, waits 40 ms, and repeats; this is a
bounded indexing workload, not the maximum rate or an upstream API rate.
""")
if baseline:
    r=get(baseline/"100000-read.json")
    cur=result(100_000,"read")
    if r and cur:
        print("## Optimization result")
        print()
        print(f"At 100,000 models, switching from unbounded trigram OR conditions to indexed FTS/prefix "
              f"plus a bounded GiST nearest-neighbor pass changed mixed throughput "
              f"from {r['requests_s']:.1f} to {cur['requests_s']:.1f} DB calls/s. Exact-query p95 went from "
              f"{r['cases']['specific']['p95_ms']:.1f} to {cur['cases']['specific']['p95_ms']:.1f} ms, and typo p95 from "
              f"{r['cases']['typo']['p95_ms']:.1f} to {cur['cases']['typo']['p95_ms']:.1f} ms. "
              "Runs used the same fixture family and concurrency, but different sample counts and background host load.")
        print()
print("""## VPS sizing and price examples

- Prefer **2 vCPUs / 4 GB RAM** for the first real staging run. This gives the
  database, application, worker and OS cache room and leaves CPU headroom for
  indexing. It is a test recommendation, not a proven capacity guarantee.
- A **1 vCPU / 1–2 GB** VPS may be useful for a smaller pilot and controlled
  traffic, but the common-term tail measurements do not support calling it
  sufficient for a million models with concurrent use.
- [DigitalOcean Basic](https://www.digitalocean.com/pricing/droplets) lists
  US$6/month for 1 vCPU / 1 GiB, US$12/month for 1 vCPU / 2 GiB, and US$24/month
  for 2 vCPUs / 4 GiB.
- [OVHcloud VPS](https://us.ovhcloud.com/vps/) advertises 2 vCores / 4 GB from
  US$4.54/month. That is a starting price, not a verified quote for a particular
  customer, region, commitment term, or renewal. No server was purchased.
- Prices checked December 13, 2026. Taxes, domains and independently stored
  backups are extra where applicable. There is no infrastructure bill for
  serving model weight bytes because the app does not serve or relay them.

Before launch, load-test the exact Docker Compose stack with real cgroup CPU
and RAM limits. Measure application cold start, Caddy/TLS, memory including
kernel cache, repeatable HTTP latency and saturation, and database growth
including provider revisions and files. Do not infer those metrics here.
""")
