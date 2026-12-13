#!/bin/sh
# Safely restore into an empty, initialized model_index database of a fresh project.
set -eu
if [ "$#" -ne 2 ] || [ "$1" != "--empty-database" ] || [ ! -f "$2" ]; then
  echo "Usage: $0 --empty-database backup.dump" >&2; exit 2
fi
archive=$2
docker compose exec -T db pg_restore --list < "$archive" >/dev/null
existing=$(docker compose exec -T db sh -ec '
  export PGPASSWORD="$MODEL_INDEX_DB_PASSWORD"
  exec psql -X -A -t --host 127.0.0.1 --username model_index --dbname model_index \
    -v ON_ERROR_STOP=1 -c "SELECT count(*) FROM pg_catalog.pg_tables WHERE schemaname = '\''public'\''"
')
if [ "$existing" != 0 ]; then
  echo "Refusing restore: target already contains public tables. Use a fresh Compose project and database volume." >&2
  exit 1
fi
docker compose exec -T db sh -ec '
  export PGPASSWORD="$MODEL_INDEX_DB_PASSWORD"
  exec pg_restore --host 127.0.0.1 --username model_index --dbname model_index \
    --no-owner --no-privileges --single-transaction --exit-on-error
' < "$archive"
printf 'Restored %s. Run migrations before starting the app and worker.\n' "$archive"
