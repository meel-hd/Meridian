#!/bin/bash
# Launch only the HTTP listener and (when enabled) its loopback SSR companion.
set -eu
if [ "$#" -gt 0 ]; then exec model-index "$@"; fi
if [ "${INERTIA_SSR:-false}" != true ]; then exec model-index; fi
test -f bootstrap/ssr/app.js || { echo 'SSR enabled, but its bundle was not built.' >&2; exit 1; }
node bootstrap/ssr/app.js &
ssr=$!
model-index &
web=$!
clean() {
  trap - TERM INT
  # Keep SSR available until the HTTP server has drained in-flight requests.
  kill -TERM "$web" 2>/dev/null || true
  wait "$web" 2>/dev/null || true
  kill -TERM "$ssr" 2>/dev/null || true
  wait "$ssr" 2>/dev/null || true
}
trap 'clean; exit 0' TERM INT
rc=0
wait -n "$web" "$ssr" || rc=$?
clean
# An exited child makes the container unhealthy even if it reported success.
if [ "$rc" -eq 0 ]; then rc=1; fi
exit "$rc"
