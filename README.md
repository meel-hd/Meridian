# Meridian · Open model index

Meridian indexes public AI model metadata and optional, moderated BitTorrent metadata. Search and upstream downloads work without torrents. Meridian does not store, fetch, proxy, or seed model weights.

## Stack

Official Laravel Rust 0.3.0 (Rust 1.99), React, TypeScript, Inertia SSR, Tailwind, PostgreSQL 17, and Caddy. A single application and PostgreSQL with one bounded indexing worker keep the deployment resource-efficient; there is no separate search, queue, or storage service.

## Run and verify

See [deployment and backups](docs/DEPLOYMENT.md) for production configuration. After creating a private `.env` using `.env.example`:

```sh
docker compose config --quiet
docker compose up -d --build
./scripts/compose-smoke.sh
```

For local development without Docker: provision a disposable PostgreSQL 17 database, install Rust 1.99 and Node 24, and export `DATABASE_URL`, `APP_KEY`, and a matching `APP_URL`. Set `APP_ENV=local`, `SESSION_SECURE_COOKIE=false`, and a loopback bind. Then run:

```sh
npm ci
cargo build --locked
target/debug/model-index migrate --force
target/debug/model-index db:migrate
npm run build:ssr
# In separate shells using the same exported environment:
npm run ssr
INERTIA_SSR=true target/debug/model-index
target/debug/model-index index:work
```

A worker is not required to browse an existing catalog. GitHub ingestion is disabled until an administrator adds approved public model-release repositories and enables it. Set both Turnstile keys before accepting public submissions. For direct API requests see [API](docs/API.md).

## Verification and release

See [architecture](docs/ARCHITECTURE.md), [benchmarks](docs/BENCHMARKS.md), and [verification](docs/VERIFICATION.md). Provider and search tests live in `crates/`; fixture data is local for tests and never loaded by production migrations. Managed tracker sampling is optional; no DHT process or tracker service runs here.

## Contributing and security

See [Contributing](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md). For private vulnerability reports, follow the [Security Policy](SECURITY.md).
