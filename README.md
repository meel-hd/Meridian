<div align="center">
  <img src="public/meridian.svg" alt="Meridian logo" width="42" height="42" />
  <h1>Meridian · Open weight AI index</h1>
</div>

  Meridian indexes public AI models with moderated BitTorrent download links.
  
  **Meridian does not store, fetch, proxy, or seed model weights.**

<p align="center">
  <img src="docs/assets/meridian-preview.png" alt="Meridian web interface showing the open-weight AI model search page" width="900" />
</p>

## Features

- **Multi-provider catalog:** Indexes public metadata from Hugging Face, ModelScope, and administrator-approved GitHub release repositories, with conservative cross-provider linking based on exact artifact manifests.
- **PostgreSQL-backed search:** Full-text (GIN) and trigram (`pg_trgm`) search with keyset pagination and filters for publisher, architecture, parameter count, quantization, format, license, size, task, category, provider, and torrent availability.
- **Crawlable SSR UI & public API:** Server-rendered React + Inertia pages (model details, revisions, file manifests, publishers, trending/recent feeds, and sitemaps) alongside a read-only JSON API under `/api/v1`.
- **Moderated torrent metadata:** Supports anonymous `.torrent`/magnet submissions validated offline (v1/v2/hybrid digests, paths, and sizes; untrusted tracker/peer hints are discarded), abuse reporting, Turnstile + PostgreSQL rate limiting, and an `/admin` moderation queue.
- **Single-host footprint:** Runs with one application binary, one optional indexing worker, Node for Inertia SSR, Caddy for TLS, and PostgreSQL 17—no separate search engine, queue broker, or object store required.

## Stack & topology

Built with:
- [Laravel Rust](https://crates.io/crates/laravel-rust) `0.3.0` (Rust `1.99.0`)
- React, TypeScript, Inertia v3 (SSR), Tailwind CSS
- PostgreSQL 17, and Caddy.

```mermaid
flowchart LR
    Client["Browser / API Client"] --> Caddy["Caddy (HTTPS / Reverse Proxy)"]
    Caddy --> App["model-index (Web + Inertia SSR)"]
    App --> DB[("PostgreSQL 17")]
    Worker["model-index index:work"] --> DB
    Worker -. "Metadata only" .-> Providers["Hugging Face / ModelScope / GitHub"]
```

## Quickstart (Docker Compose)

See [deployment and backups](docs/DEPLOYMENT.md) for full production setup, host hardening, and backup/restore instructions.

1. Create a private `.env` from `.env.example`
1. Populate the required secrets
  - `POSTGRES_ADMIN_PASSWORD` 
  - `MODEL_INDEX_DB_PASSWORD`, 
  - and `APP_KEY`:

   ```sh
   umask 077
   cp .env.example .env
   chmod 600 .env

   # Generate independent database passwords and add them to .env
   openssl rand -hex 32
   openssl rand -hex 32
   ```

1. Generate `APP_KEY` and set it in `.env` (see [docs/DEPLOYMENT.md](docs/DEPLOYMENT.md) for local vs. production variables):

   ```sh
   APP_KEY=generate-only docker compose run --build --rm --no-deps -T app key:generate --show
   ```

1. Validate the Compose config, start the stack, and run the smoke check:

   ```sh
   docker compose config --quiet
   docker compose up -d --build
   ./scripts/compose-smoke.sh
   ```

1. *(Optional)* Initialize an administrator account for `/admin`:

   ```sh
   ./scripts/init-admin.sh <username> /path/to/password-file
   ```

## Local development (without Docker)

### Prerequisites

- **Rust `1.99.0`** (pinned in [rust-toolchain.toml](rust-toolchain.toml))
- **Node.js** `22.18+` or `24+` (see `engines` in [package.json](package.json))
- **PostgreSQL 17** (use a disposable local database)

### Setup

1. Install dependencies and build the binary:

   ```sh
   npm ci
   cargo build --locked
   ```

2. Export local environment variables (or configure a local `.env` with `APP_ENV=local`, `SESSION_SECURE_COOKIE=false`, a loopback bind, `DATABASE_URL`, and `APP_URL`), then generate `APP_KEY`:

   ```sh
   target/debug/model-index key:generate --show
   ```

3. Run framework and catalog migrations:

   ```sh
   target/debug/model-index migrate --force
   target/debug/model-index db:migrate
   ```

4. *(Optional)* Create an administrator account (`ADMIN_USERNAME` and `ADMIN_PASSWORD_FILE`, 16–72 UTF-8 bytes):

   ```sh
   ADMIN_USERNAME=admin ADMIN_PASSWORD_FILE=/path/to/password-file target/debug/model-index admin:init
   ```

5. Start the application:

   - **With Inertia SSR (matches production rendering):**

     ```sh
     npm run build:ssr
     # In separate shells using the same exported environment:
     npm run ssr
     INERTIA_SSR=true target/debug/model-index
     target/debug/model-index index:work
     ```

   - **With Vite hot-reloading (`dev` script):**

     ```sh
     npm run dev
     ```

> **Notes:**
> - An indexing worker (`index:work`) is not required to browse an existing catalog.
> - GitHub ingestion remains disabled until an administrator configures approved public model-release repositories and enables it.
> - Set both `TURNSTILE_SITE_KEY` and `TURNSTILE_SECRET_KEY` before accepting public torrent submissions or reports.
> - Managed v1 tracker `/scrape` sampling (`PUBLIC_TRACKER_SCRAPE_URL`) is optional; no DHT node or tracker service runs here.

## Testing & verification

Run formatting, lints, typechecks, and tests before submitting changes:

```sh
cargo fmt --check
cargo clippy --all-targets
cargo test --locked
npm run types:check
npm run check
npm run build:ssr
```

Provider, search, and torrent parser crates live under `crates/` and have their own unit/integration suites (see `crates/*/README.md`). Fixture data is local for tests and never loaded by production migrations.

## Project layout

| Path | Purpose |
| --- | --- |
| `src/` | Laravel Rust web handlers, admin moderation, worker loop, and console commands |
| `crates/providers/` | Upstream metadata adapters (Hugging Face, ModelScope, GitHub releases) |
| `crates/search/` | PostgreSQL full-text/trigram search queries, benchmarks, and SQL migrations |
| `crates/torrent/` | Offline `.torrent` / magnet parser and validation |
| `resources/js/` | Inertia v3 + React + TypeScript + Tailwind frontend |
| `database/` | Framework/catalog migrations and local seeders |
| `deploy/` & `scripts/` | Caddy/Postgres bootstrap configs, backup/restore, and smoke-test scripts |
| `tests/` | HTTP feature and route tests (`#[laravel::test]`) |

## Documentation

| Document | Covers |
| --- | --- |
| [Architecture](docs/ARCHITECTURE.md) | Data model, cross-provider linking, ingestion watermarks, security boundaries |
| [Public API](docs/API.md) | `/api/v1` endpoints, search filters, cursor pagination, and rate limits |
| [Deployment](docs/DEPLOYMENT.md) | Production Docker Compose topology, secrets, TLS, and backups |
| [Deployment verification](docs/DEPLOYMENT_VERIFICATION.md) | Component-level Compose, Caddy, SSR, and PostgreSQL verification status |
| [Runtime sizing](docs/INFRASTRUCTURE.md) | Reference VPS sizing notes and caveats |
| [Benchmarks](docs/BENCHMARKS.md) | PostgreSQL 17 query latency benchmarks and candidate-cutoff behavior |
| [Verification](docs/VERIFICATION.md) | Release gates and local verification records |

## Contributing, security & license

- See [Contributing](CONTRIBUTING.md) and the [Code of Conduct](CODE_OF_CONDUCT.md) before opening a PR.
- For private vulnerability reports, follow the [Security Policy](SECURITY.md).
- Original project code is licensed under the [Apache License 2.0](LICENSE.md); see [NOTICE](NOTICE) for third-party and scaffold notices.
