# PostgreSQL catalog benchmark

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

## Complete-FTS baseline (before the broad candidate cutoff)

| Models | Load | Measured requests / errors | p50 ms | p95 ms | p99 ms | Calls/s | Database MiB | Peak PostgreSQL PSS MiB | DB CPU cores sampled |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 100,000 | read | 72 / 0 | 77.2 | 1049.5 | 1129.6 | 19.0 | 203.3 | — | — |
| 100,000 | indexing | 72 / 0 | 93.4 | 797.3 | 880.1 | 20.9 | 205.3 | — | — |
| 500,000 | read | 72 / 0 | 509.3 | 3754.5 | 3955.3 | 3.9 | 904.2 | 429.8 | 0.97 |
| 500,000 | indexing | 72 / 0 | 561.9 | 4205.8 | 4436.1 | 3.7 | 916.1 | 316.1 | 0.98 |
| 1,000,000 | read | 72 / 0 | 1124.2 | 9764.7 | 10140.6 | 1.6 | 1784.1 | 749.9 | 0.88 |
| 1,000,000 | indexing | 72 / 0 | 1261.2 | 9160.2 | 9410.4 | 1.7 | 1836.5 | 534.1 | 0.98 |

PSS excludes operating-system page cache and non-database processes. CPU is
estimated from sampled process ticks and may miss short-lived backends.
Dashes mean no reliable reading was available.

## Search latency by query class

| Models | Load | Exact p95 ms | Typo p95 ms | Recent browsing p95 ms | Filtered p95 ms | Broad p95 ms | Autocomplete p95 ms |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 100,000 | read | 30.6 | 142.5 | 16.6 | 151.4 | 1129.6 | 437.2 |
| 100,000 | indexing | 58.4 | 132.7 | 20.1 | 381.3 | 880.1 | 455.5 |
| 500,000 | read | 725.3 | 942.9 | 26.7 | 1042.0 | 3955.3 | 1835.0 |
| 500,000 | indexing | 271.1 | 561.9 | 16.4 | 1083.7 | 4436.1 | 1363.1 |
| 1,000,000 | read | 325.4 | 1124.2 | 18.1 | 2211.3 | 10140.6 | 4083.7 |
| 1,000,000 | indexing | 343.1 | 1261.2 | 30.0 | 2462.0 | 9410.4 | 3520.6 |

The workload evenly includes an intentionally broad common query and a typo-only
autocomplete query. Per-class sample counts are small, so these are illustrative
tail timings rather than stable production SLO estimates. Limit expensive common
queries with search-level rate limits and remeasure real traffic before launch.

## Indexing and startup

| Catalog target | Inserted model/source pairs | Seed wall time s | Model/source pairs per second | Concurrent metadata inserts/s | First DB connection ms |
|---:|---:|---:|---:|---:|---:|
| 100,000 | 100,000 | 10.79 | 9,266 | 517.9 | 2.0 |
| 500,000 | 400,000 | 50.83 | 7,869 | 544.4 | 2.5 |
| 1,000,000 | 500,000 | 62.16 | 8,044 | 548.4 | 2.4 |

Local PostgreSQL boot until the launcher reports readiness: 113 ms. That does not measure the Laravel app startup or Docker image cold start.

Seed throughput is bulk synthetic SQL with indexes already in place. The
concurrent writer inserts 32 metadata rows, waits 40 ms, and repeats; this is a
bounded indexing workload, not the maximum rate or an upstream API rate.

## Optimization result

At 100,000 models, switching from unbounded trigram OR conditions to indexed FTS/prefix plus a bounded GiST nearest-neighbor pass changed mixed throughput from 7.1 to 19.0 DB calls/s. Exact-query p95 went from 1526.5 to 30.6 ms, and typo p95 from 1513.2 to 142.5 ms. Runs used the same fixture family and concurrency, but different sample counts and background host load.

## Bounded broad-relevance policy (current implementation)

For unfiltered 2–4-word relevance searches, rank up to 2,500 popularity-first
full-text candidates and expose the cutoff in the result. Literal prefixes
stay exhaustive; adding a facet or choosing a sort preserves exhaustive
full-text matching. The same corpus, indexes and query mix were used.

| Models | Load | Complete mixed p95 ms | Capped mixed p50 / p95 / p99 ms | Complete broad p95 ms | Capped broad p95 ms | Capped calls/s | Capped write rows/s | Capped DB PSS MiB |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 100,000 | read | 1049.5 | 91.0 / 296.8 / 316.5 | 1129.6 | 306.4 | 37.6 | — | 145.7 |
| 100,000 | indexing | 797.3 | 89.3 / 204.2 / 215.3 | 880.1 | 215.3 | 41.6 | 560.5 | 141.3 |
| 1,000,000 | read | 9764.7 | 172.0 / 2801.1 / 3029.3 | 10140.6 | 77.3 | 4.5 | — | 583.5 |
| 1,000,000 | indexing | 9160.2 | 278.3 / 2641.5 / 3235.4 | 9410.4 | 486.6 | 4.4 | 515.7 | 474.7 |

The million-row capped rerun reuses the same indexed corpus after deleting
temporary concurrent writes and running VACUUM ANALYZE. Buffer warmth and
physical bloat may vary across test phases. The cutoff was not rerun at 500,000.
Fuzzy autocomplete is unaffected by this cutoff; it remains a separate
large-catalog bottleneck to profile before production.

## VPS sizing and price examples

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


## Native HTTP appendix

A distinct 100,000-model comparison exercised the actual Laravel JSON endpoint on loopback. The bounded path measured **161 ms p50, 688 ms p95, 835 ms p99, and 17.4 requests/second** across 80 calls at concurrency four, with the first-page API cache bypassed. This run pinned both the web process and PostgreSQL to the same logical CPU. It excluded SSR, TLS, Caddy, and the background indexer. See [method and raw output](benchmark-results/native-http/README.md).
