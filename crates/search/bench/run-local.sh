#!/usr/bin/env bash
# Uses only an explicitly chosen local, disposable PostgreSQL installation.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${PG_BIN:?set directory containing initdb, pg_ctl, psql and postgres}"
: "${PG_SHARE:?set PostgreSQL share directory (e.g. /usr/share/postgresql/17)}"
: "${SEARCH_BENCH_BIN:?set path to release search_bench binary}"
: "${BENCH_OUTPUT:?set disposable output directory}"
BENCH_OUTPUT="$(realpath -m "$BENCH_OUTPUT")"
mkdir -p "$BENCH_OUTPUT"
DATA="$(mktemp -d "$BENCH_OUTPUT/pgdata.XXXXXX")"
PORT="${BENCH_PORT:-5449}"
BUF="${BENCH_SHARED_BUFFERS:-64MB}"
CPUS="${BENCH_CPUS:-0}"
STEPS="${BENCH_STEPS:-36}"
SIZES="${BENCH_SIZES:-100000 500000 1000000}"
trap '"$PG_BIN/pg_ctl" -D "$DATA" -m fast stop >/dev/null 2>&1 || true; rm -rf "$DATA"' EXIT
"$PG_BIN/initdb" -D "$DATA" -L "$PG_SHARE" --locale=C.UTF-8 -A trust -U modeltest >/dev/null
START="$(date +%s%N)"
taskset -c "$CPUS" "$PG_BIN/pg_ctl" -D "$DATA" -l "$BENCH_OUTPUT/postgres.log" -o "-p $PORT -h 127.0.0.1 -c unix_socket_directories='' -c shared_buffers=$BUF -c work_mem=4MB -c max_connections=24 -c jit=off -c max_wal_size=256MB -c min_wal_size=80MB" start
printf '%s\n' "$(( ($(date +%s%N) - START)/1000000 ))" > "$BENCH_OUTPUT/postgres-startup-ms"
BASE="postgresql://modeltest@127.0.0.1:$PORT"
export BENCH_DATABASE_URL="$BASE/search_bench"
pgw() { "$PG_BIN/psql" -X -v ON_ERROR_STOP=1 "$BENCH_DATABASE_URL" "$@"; }
"$PG_BIN/psql" -X -v ON_ERROR_STOP=1 "$BASE/postgres" -c 'CREATE DATABASE search_bench'
pgw -f migrations/0001_catalog.sql > "$BENCH_OUTPUT/migration.log"
from=1
for size in $SIZES; do
  echo "Loading through $size models"
  START="$(date +%s%N)"
  pgw -v from_id="$from" -v to_id="$size" -f bench/seed.sql > "$BENCH_OUTPUT/$size-seed.log"
  elapsed="$(( ($(date +%s%N) - START)/1000000 ))"
  printf '{"inserted_models":%d,"inserted_sources":%d,"elapsed_ms":%d}\n' "$((size - from + 1))" "$((size - from + 1))" "$elapsed" > "$BENCH_OUTPUT/$size-seed.json"
  pgw -c 'VACUUM ANALYZE model_catalog' -c 'VACUUM ANALYZE model_sources' > "$BENCH_OUTPUT/$size-vacuum.log"
  for workload in read indexing; do
    tag="$BENCH_OUTPUT/$size-$workload"
    stop="$tag.stop"
    rm -f "$stop"
    python3 bench/monitor.py "$(head -1 "$DATA/postmaster.pid")" "$stop" > "$tag-resources.json" &
    monitor_pid=$!
    if "$SEARCH_BENCH_BIN" "$size" 4 "$STEPS" "$workload" > "$tag.json"; then rc=0; else rc=$?; fi
    touch "$stop"
    wait "$monitor_pid"
    rm -f "$stop"
    [[ "$rc" -eq 0 ]]
    echo "Finished $size $workload"
    if [[ "$workload" == indexing ]]; then
      pgw -c "DELETE FROM model_catalog WHERE canonical_key LIKE 'synthetic-write-%'" > "$BENCH_OUTPUT/$size-clean.log";
    fi
  done
  from="$((size + 1))"
done
