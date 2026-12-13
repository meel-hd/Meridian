#!/bin/sh
# Exercise a fresh PostgreSQL volume and production Host rules without public DNS.
set -eu
cd "$(dirname "$0")/.."
umask 077
scratch=$(mktemp -d)
project=model-index-smoke-$(basename "$scratch" | tr '[:upper:]' '[:lower:]' | tr -cd 'a-z0-9')
port=${MERIDIAN_SMOKE_PORT:-18080}
tls_port=${MERIDIAN_SMOKE_TLS_PORT:-18443}
host=meridian.test
base=http://$host:$port

# An empty project-specific environment prevents a production .env from being read.
export APP_DOMAIN=$host CADDY_SITE_ADDRESS=http://$host APP_URL=$base
export HTTP_BIND=127.0.0.1 HTTP_PORT=$port HTTPS_BIND=127.0.0.1 HTTPS_PORT=$tls_port
export INERTIA_SSR=true SESSION_SECURE_COOKIE=false
export COMPOSE_DISABLE_ENV_FILE=1
export TURNSTILE_SITE_KEY='' TURNSTILE_SECRET_KEY='' GITHUB_TOKEN='' PUBLIC_TRACKER_SCRAPE_URL=''
# Tag test images separately. Use a separate subnet on a host already running Meridian.
export IMAGE_TAG=$project
export FRONTEND_NETWORK_SUBNET=172.30.241.0/24 FRONTEND_NETWORK_IP_RANGE=172.30.241.128/26
export CADDY_FRONTEND_IP=172.30.241.2
POSTGRES_ADMIN_PASSWORD=$(openssl rand -hex 32)
MODEL_INDEX_DB_PASSWORD=$(openssl rand -hex 32)
export POSTGRES_ADMIN_PASSWORD MODEL_INDEX_DB_PASSWORD
export APP_KEY=generate-only

compose() {
    docker compose --env-file "$scratch/empty.env" -f compose.yaml -p "$project" "$@"
}

cleanup() {
    rc=$?
    trap - EXIT
    if [ "$rc" -ne 0 ]; then
        compose ps -a >&2 || true
        compose logs --tail=60 db migrate app caddy >&2 || true
    fi
    compose down --volumes --remove-orphans --rmi local >/dev/null 2>&1 || true
    rm -f "$scratch/empty.env"
    rmdir "$scratch"
    exit "$rc"
}
: > "$scratch/empty.env"
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

compose config --quiet
compose run --rm --no-deps -T --entrypoint sh db /docker-entrypoint-initdb.d/10-bootstrap.sh --check-only
compose build app migrate
APP_KEY=$(compose run --rm --no-deps -T app key:generate --show)
export APP_KEY
case "$APP_KEY" in
    base64:*) ;;
    *) echo 'Laravel did not return a base64 application key' >&2; exit 1 ;;
esac
compose up -d --no-build --wait --wait-timeout 120

# Repeat after Caddy has run an active probe; a mismatched Host can otherwise go unnoticed.
for pass in 1 2; do
    [ "$pass" -eq 1 ] || sleep 17
    for path in /healthz / '/search?q=open' /api/v1/providers /robots.txt /sitemap.xml; do
        curl --noproxy '*' --resolve "$host:$port:127.0.0.1" \
            --fail --silent --show-error --max-time 10 "$base$path" >/dev/null
    done
done
printf '%s\n' 'Fresh Compose smoke passed: migrations, SSR, proxy health, search, API, and SEO routes.'
