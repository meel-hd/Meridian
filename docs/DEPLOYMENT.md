# Docker Compose deployment

The production layout is a resource-efficient single-host topology. Caddy terminates HTTPS, the web process serves HTTP, one indexing process processes bounded work, and PostgreSQL stores the catalog, jobs, and moderation records. Caddy is the only service with host ports. Rust runs both application entry points from the same source; Node is included only in the web image for Inertia server-side rendering. Model weights are never part of a build, backup, or volume.

## Prepare the host

- Use a Linux host with Docker Engine and the Docker Compose v2 plugin. Keep the host patched. Reserve disk space for PostgreSQL, backups, Docker images, and build caches. Build capacity and runtime memory are not interchangeable; on a small host, build the image on a separate machine if release compilation does not fit.
- Point the intended domain's A record at the VPS. Publish an AAAA record only if the VPS is reachable over IPv6. Enable inbound TCP 80 and 443; keep SSH access restricted to your administration network. Do not publish PostgreSQL.
- Run from the repository root. Pin and deliberately update base image versions or digests as part of your release process.

Copy the environment template, make it private, and edit it. Use a different random value for each secret.

```sh
umask 077
cp .env.example .env
chmod 600 .env

# Generate the two independent database passwords; don't share the output.
openssl rand -hex 32      # POSTGRES_ADMIN_PASSWORD
openssl rand -hex 32      # MODEL_INDEX_DB_PASSWORD
```

Set `APP_DOMAIN` to the bare public hostname and `APP_URL` to the corresponding HTTPS origin, with no trailing path. Configure a Turnstile widget for that hostname before opening anonymous submissions or reports, and set both Turnstile keys. Without both keys, public submission/report writes remain disabled. A GitHub API token is optional and should have the minimum scope needed for indexing the configured public sources. Do not put administrator passwords or real secrets in the repository or a Compose build argument.

Check the database password format and generate the application key with Laravel after setting the two database passwords and the public URL. If `APP_KEY` is still empty, the placeholder below applies only to the disposable command container, not the deployed service:

```sh
APP_KEY=generate-only docker compose run --rm --no-deps -T --entrypoint sh db \
  /docker-entrypoint-initdb.d/10-bootstrap.sh --check-only
APP_KEY=generate-only docker compose run --build --rm --no-deps -T app key:generate --show
```

Copy the value as printed into `.env`, including its single `base64:` prefix. Do not use the placeholder or encode the output again. Use the hex password format above before starting PostgreSQL the first time: its bootstrap script only runs automatically on an empty database volume.

Start, then inspect service state and the migration result:

```sh
docker compose config --quiet
docker compose up -d --build
docker compose ps -a
docker compose logs --tail 70 migrate
```

The one-shot migration container applies the framework schema followed by catalog migrations. The app and indexing process wait for it to finish successfully. The application connects with a database-specific role, not the bootstrap superuser. Caddy waits for app readiness. The app container checks database readiness at `/healthz` and, when enabled, the loopback-only SSR process. The app registers `/up` as application liveness, but Caddy answers it with a `404` so liveness is never advertised publicly; Caddy's own health check uses `/healthz` and the container health check uses the loopback-only `:8081/health`. The first public request requires DNS to have reached the VPS before Caddy can complete certificate issuance.

## Initialize an administrator

Generate a high-entropy password and store it in your password manager. The initializer reads the password file on standard input, not from a command-line argument or the running app container's environment.

```sh
umask 077
mkdir -p secrets
openssl rand -hex 24 > secrets/admin-password
# Save the password securely before deleting the temporary file.
./scripts/init-admin.sh ops secrets/admin-password
rm -f secrets/admin-password
```

There is no public registration or default administrator password. Open the admin sign-in only after HTTPS works, and start with bounded provider schedules. Revoke access to any bootstrap material once it is no longer needed.

## Local-only smoke test

Use a separate checkout or Compose project and separate test credentials. Before starting, set the following non-secret overrides in its `.env`:

```dotenv
APP_DOMAIN=localhost
CADDY_SITE_ADDRESS=http://localhost
APP_URL=http://localhost:8080
HTTP_BIND=127.0.0.1
HTTP_PORT=8080
HTTPS_BIND=127.0.0.1
HTTPS_PORT=8443
SESSION_SECURE_COOKIE=false
```

Never deploy these local-only overrides to a public host. Start the local stack, then run `./scripts/compose-smoke.sh`. That script checks readiness and anonymous routes. Submit only test metadata when verifying moderation; do not load synthetic records into the production catalog. The application should trust forwarded headers only from the Caddy address on the frontend network. If that private subnet overlaps an existing Docker network, set `FRONTEND_NETWORK_SUBNET`, `FRONTEND_NETWORK_IP_RANGE`, and `CADDY_FRONTEND_IP` together. The allocation range and proxy address must both be within the subnet, with the proxy address outside the allocation range. If adding an external proxy, validate the entire forwarding chain and preserve HTTPS outside the Compose network as well.

### Fresh-volume regression check

On a Docker host, run `sh scripts/test-compose-deployment.sh` to build the images and check the initial migration, app readiness, and Caddy proxy with a non-localhost hostname. It binds to loopback, uses a temporary Compose project and database, and deletes only its own test volumes. It does not verify public DNS, certificates, or Turnstile.

## Backups and restore

Use `./scripts/backup-db.sh` for a PostgreSQL custom-format archive, or pass an explicit destination path. The script verifies the archive's table of contents before exposing its final filename, uses private permissions, and refuses to overwrite an existing destination. Keep encrypted, access-controlled backups off host, including separate secure records of `APP_KEY` and secrets. A backup may contain moderation reports, stored torrent metadata, and administrator account hashes. Keep policy-aligned backup retention and periodically test restore.

To restore onto another VPS or test a recovery, use a fresh project name and fresh database volume. Add only the required environment and rotate bootstrap/database passwords if appropriate. Never point this process at a running, populated database.

```sh
export COMPOSE_PROJECT_NAME=model-index-recovery
docker compose up -d db
# Wait for db health before restoring. Do not start web, worker, or migrations first.
docker compose ps
./scripts/restore-db.sh --empty-database /secure/location/model-index.dump
docker compose up -d --build
docker compose ps -a
```

The restore stops on error, restores transactionally, and refuses a target containing existing application tables. Use the same PostgreSQL major version or a version supported by the target `pg_restore`. Verify counts, search, moderation, and sign-in against the restored stack before redirecting traffic. Keep the source database available until verification is complete. Back up Caddy's `/data` volume separately if needed to avoid repeated ACME issuance; it contains private TLS keys. Do not transfer backup archives or secrets without encryption.

## Upgrade and tune

1. Take a verified logical backup and note the previous release and image tag. Use backward-compatible, additive migrations first; use a maintenance window for destructive or incompatible changes.
2. Build both image targets without stopping the existing stack: `docker compose build app migrate`. Drain/pause indexing for incompatible schema changes. Recreate the one-shot migration service from the new image before replacing the running app and worker:
   ```sh
   docker compose up --no-deps --force-recreate --abort-on-container-exit --exit-code-from migrate migrate
   docker compose up -d --no-build
   docker compose ps -a
   ```
   Single-instance app replacements can cause a short interruption. Roll back application images only if the updated schema remains compatible; otherwise restore to a separate database and validate it before cutover.
   If adopting this release on an existing install, recreate the frontend network during a maintenance window so Docker picks up the new IP allocation range. Remove the temporary VPS-only health-check override if present, back up the database, and run `docker compose down` (never `down -v`) followed by `docker compose up -d --build`. An existing proxy IP outside the new allocation range can stay in `.env`.

3. Use `docker compose stats --no-stream` (or `docker stats --no-stream` if your Compose version lacks the subcommand), container logs, the admin dashboard, and PostgreSQL metrics to tune based on actual workload. Inspect memory pressure, query latency during indexing, job lag, and disk growth. Current resource values are configurable initial limits, not measured requirements.
4. Keep concurrency, database pools, and log rotation bounded. Increasing PostgreSQL work memory affects potentially many simultaneous operations, not just a single allocation.
5. Docker's database network is private, but application egress remains available for approved providers and Turnstile. Do not treat Docker network isolation as SSRF protection: keep application host allowlists, public IP validation, and redirect controls in place. Where possible also apply a host/network policy allowing established provider endpoints and denying internal and metadata network destinations.

See the official [Laravel Rust deployment](https://laravel.com/rust/docs/deployment) and [Caddy automatic HTTPS](https://caddyserver.com/docs/automatic-https) docs for platform prerequisites.

## Optional public links

Set `DONATE_URL` and/or `SPONSOR_URL` to enable the corresponding HTTPS links in the landing page support section. With neither link, that section asks visitors to share the site instead. Set `GITHUB_URL` to the public project repository on github.com to show the Open source section and footer link. Treat these settings as public URLs; never put credentials or private tokens in them. Apply environment changes by recreating the application container.
