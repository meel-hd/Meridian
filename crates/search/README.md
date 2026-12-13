# Model Index search

PostgreSQL-only catalog access. No dedicated search server, Redis, or object storage.

- `migrations/0001_catalog.sql`: canonical models, provider provenance, immutable revisions, individual files, and checkpoints.
- `search`: bounded inputs, typed filters, relevance/popularity/size/publication/update sorting, and keyset cursors. Null sort values come last; the unique row ID breaks ties. Changes to a live catalog between pages are visible; cursors do not promise a frozen snapshot.
- Weighted PostgreSQL full-text search favors names and publishers over descriptions. Prefix matches use B-tree indexes. The 96 nearest name-typo candidates use GiST `pg_trgm`. For 2–4-word, unfiltered relevance queries, the full-text lane ranks up to 2,500 popularity-first candidates. The response exposes `matches_limited` when that lane was cut; consumers should suggest refining the query. Literal prefixes remain exhaustive, as do filtered or explicitly sorted full-text matches. Phrases rely on full text/prefix rather than fuzzy matching the whole phrase. Fuzzy-only ordering ties reflect the bounded nearest-neighbor candidates, and a common short name can still be refined by exact text and filters.
- Facets support exact-normalized publisher, architecture and license; inclusive byte-size and parameter ranges; quantization, format, task and category arrays; provider; and under-moderation torrent availability projection.
- `autocomplete` uses bounded prefix and fuzzy candidates. `publishers` uses prefix/trigram matching and bounded publisher grouping; it intentionally returns no matches for prefixes shorter than two characters.
- `model_detail`, `revisions`, `files`, and `model_card` limit output and keep revision ownership checks on all detail lookups. The raw Markdown returned by `model_card` is untrusted; callers must sanitize when rendering it, and the raw Markdown field does not serialize in revision responses.
- The schema supports assigning multiple provider sources to one canonical model, while the ingestion service owns evidence-based association. Do not merge based on a name alone.
- An upstream download URL is a link; the platform never follows it as part of search.

## Testing

`cargo test` runs unit tests. Native end-to-end database test against a fresh, disposable PostgreSQL database:

```sh
SEARCH_TEST_DATABASE_URL=postgresql://localhost/search_test cargo test --test postgres -- --ignored
```

The test applies migrations and inserts fixtures. It refuses database names other than `search_test`. The optional no-network SQL smoke runner uses PGlite with the bundled pg_trgm extension.

## Benchmarks

From this crate:

```sh
cargo build --release --example search_bench
PG_BIN=/usr/lib/postgresql/17/bin \
PG_SHARE=/usr/share/postgresql/17 \
SEARCH_BENCH_BIN="$PWD/target/release/examples/search_bench" \
BENCH_OUTPUT="$PWD/bench/results/raw/local" \
BENCH_CPUS=0 bash bench/run-local.sh
```

The runner creates and then removes its own temporary PostgreSQL cluster. Restrict `BENCH_CPUS` to CPUs available on your machine; use `BENCH_SHARED_BUFFERS` or `BENCH_PORT` to override defaults. Run from an unprivileged user and leave room for the database and WAL. Both client and SQL seed check the disposable database name `search_bench`. Synthetic rows are never installed by application migrations.
