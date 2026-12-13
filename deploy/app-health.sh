#!/bin/sh
set -eu
authority=${APP_URL#*://}
[ -n "$authority" ]
curl --fail --silent --max-time 2 -H "Host: $authority" http://127.0.0.1:8000/healthz >/dev/null
if [ "${INERTIA_SSR:-false}" = true ]; then
  curl --fail --silent --max-time 1 http://127.0.0.1:13714/health >/dev/null
fi
