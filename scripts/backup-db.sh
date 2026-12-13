#!/bin/sh
# Run in the deployment directory so Docker Compose finds compose.yaml and .env.
set -eu
umask 077
if [ "$#" -gt 1 ]; then
  echo "Usage: $0 [destination.dump]" >&2; exit 2
fi
if [ "$#" -eq 0 ]; then
  mkdir -p backups
  set -- "backups/model-index-$(date -u +%Y%m%dT%H%M%SZ).dump"
fi
destination=$1
parent=$(dirname -- "$destination")
mkdir -p -- "$parent"
tmp=$(mktemp "$parent/.model-index-dump.XXXXXX")
trap 'rm -f -- "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
docker compose exec -T db sh -ec '
  export PGPASSWORD="$MODEL_INDEX_DB_PASSWORD"
  exec pg_dump --host 127.0.0.1 --username model_index --dbname model_index \
    --format custom --no-owner --no-privileges
' > "$tmp"
# Check the archive table of contents before atomically creating the destination.
docker compose exec -T db pg_restore --list < "$tmp" >/dev/null
ln -- "$tmp" "$destination"
printf 'Created %s\n' "$destination"
