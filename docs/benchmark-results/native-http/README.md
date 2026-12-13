# Native HTTP comparison

December 13, 2026. Laravel Rust debug binary and PostgreSQL 17.12 shared one pinned logical CPU on a shared host. Both runs used 100,000 synthetic models, 80 loopback calls from four clients, and the same mixture of search filters and query types. API cache was deliberately bypassed with a 25-result page. No TLS, Caddy, SSR, or concurrent indexer was included in these particular runs. Results are approximate, not a production capacity claim or a controlled hosting comparison. Concurrent background host activity was not held constant.

| Query plan | p50 | p95 | p99 | requests/s |
|---|---:|---:|---:|---:|
| Complete full-text candidate path | 387 ms | 1,544 ms | 1,722 ms | 7.7 |
| Bounded broad-search path | 161 ms | 688 ms | 835 ms | 17.4 |

The measured startup interval from process launch to the first successful readiness response was 186 ms and 90 ms respectively. Idle web-process PSS was about 42 and 60 MiB. These values exclude PostgreSQL, page cache, Node SSR, and any container overhead. Repeat on the target VPS with the actual production Compose stack before setting a performance target.
