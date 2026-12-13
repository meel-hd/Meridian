#!/bin/sh
# Run against your local-only Compose URL. Requires Docker Compose and curl.
set -eu
base=${1:-http://localhost:8080}
case "$base" in
  http://localhost:*|https://localhost:*|http://127.0.0.1:*|https://127.0.0.1:*) ;;
  *) echo 'Use the local Compose URL (localhost or 127.0.0.1 and an explicit port).' >&2; exit 2 ;;
esac
if ! docker compose ps --status running --services | grep -qx app; then
  echo 'App is not running; start the local Compose stack first.' >&2; exit 1
fi
docker compose config --quiet
curl --fail --show-error --silent --max-time 10 "$base/healthz" >/dev/null
curl --fail --show-error --silent --max-time 10 "$base/" >/dev/null
curl --fail --show-error --silent --max-time 10 "$base/robots.txt" >/dev/null
curl --fail --show-error --silent --max-time 10 "$base/sitemap.xml" >/dev/null
curl --fail --show-error --silent --max-time 10 "$base/search?q=open" >/dev/null
curl --fail --show-error --silent --max-time 10 "$base/api/v1/providers" >/dev/null
printf 'Local Compose smoke: readiness, homepage, search, provider API, and SEO routes passed.\n'
