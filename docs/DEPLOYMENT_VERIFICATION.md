# Deployment verification

This records verification of individual deployment components. It is not a claim that the complete Docker Compose stack has been started.

| Check | Result |
| --- | --- |
| Compose 2.39.4 | Production and local environment configurations parsed with `config --quiet`. Parsed graph had migrations gated on database health, app gated on completed migrations, and only Caddy exposing host ports. |
| Caddy 2.10.2 | Config validates for local HTTP and automatic HTTPS. A loopback proxy test confirmed the readiness endpoint, security headers, query forwarding, and replacement of untrusted forwarded client headers. No public deployment or certificate was requested. |
| Vite and Inertia SSR | Initial assets and SSR bundle built successfully. The SSR bundle rendered the homepage using Node without `node_modules`; a loopback-only listener was verified with Inertia's SSR host option. Whole-app HTTP verification is separate from this bundle test. |
| PostgreSQL 17.12 | A native local test against two independent databases verified SCRAM, the non-superuser application role, `pg_trgm`, an actual custom-format dump/restore, permissions on the archive, and refusal to restore into a populated target. The Docker invocation wrapper was simulated; PostgreSQL tools and payloads were real. |
| Shell checks | Shell syntax passes. Admin initializer passed a test secret on stdin without putting it in the arguments. |
| Docker image references | Rust 1.99 Bookworm, Node 24 Bookworm Slim, PostgreSQL 17 Bookworm, and Caddy 2.10 Alpine tags resolved in the official registry. |

## Remaining deployment gate

The verification environment had no Docker daemon or container socket, and its unprivileged namespace mapped only one UID/GID. It could not run the requested multi-container stack or enforce containers' resource limits. Before relying on the Compose deployment, run the following on a Docker-enabled Linux test host with the local-only values in [DEPLOYMENT.md](DEPLOYMENT.md):

```sh
docker compose config --quiet
docker compose up -d --build
docker compose ps -a
./scripts/compose-smoke.sh
```

Then verify administrator sign-in, submit and moderate a known-permitted test torrent from a real test upstream, confirm approval appears in search and the public API, and run a fresh-volume restore drill. Test offline provider and worker failure recovery before launch. Validate resource consumption with the actual runtime limits and workload; this component check does not measure VPS capacity.
