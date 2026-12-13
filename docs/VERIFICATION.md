# Verification and release gates

Verification is intentionally separated into compilation, transport-level provider checks, PostgreSQL queries, browser screens, and Docker lifecycle. A successful check in one layer does not establish readiness in the others.

- Run `cargo test --locked` and component unit tests. For search integration use the disposable PostgreSQL recipe in `crates/search`.
- Run `npm run types:check` and `npm run build:ssr`; check initial HTML without JavaScript as well as JavaScript navigation.
- The official Compose schema and Caddy configuration are checked separately from a full daemon-backed Docker launch.
- Before a public release, verify Compose startup and rollback on a clean Linux host, then test real Turnstile and a moderator-approved license-compliant submission using synthetic metadata in an isolated staging catalog. Confirm contact and legal notices before opening submissions.
- When the repository goes public, enable GitHub's private vulnerability reporting and verify that **Report a vulnerability** is available on the Security advisories page. See the [security policy](../SECURITY.md).
- No model weights, public account sign-ups, seedboxes, deploys or repository publication are part of the local validation.

## Local verification on December 13, 2026

- Rust checked on pinned 1.99.0; application tests and PostgreSQL integration smoke passed. Clippy ran with warnings treated as errors. Inertia client and SSR bundles built; frontend type, lint, and formatting checks passed.
- Native HTTP verified indexing search, typo handling, filter results, server-rendered model details, sitemap output, revisions, login/logout, protected moderation, approve/remove visibility, and metadata download. Anonymous submit/report rejected writes when Turnstile keys were absent. A positive live Turnstile submission and report remain unverified.
- The Hugging Face worker ingested 100 genuine metadata records and persisted its next-page checkpoint in a disposable local catalog. ModelScope and GitHub adapters were exercised separately with public metadata. No model weights were retrieved. GitHub release code licenses are not assumed to apply to attached model artifacts.
- Desktop and mobile Chromium screenshots cover 14 pages and both home themes using local fixtures. The review harness can repeat these checks without writing to the application database.
- Actual PostgreSQL 17.12 backup and restore were checked across two local clusters. Compose parsed and Caddy configuration and reverse-proxy behavior were validated. This environment has no usable Docker Engine/daemon; deployment images and the complete Compose lifecycle are unverified. No external repository or deployment was created.
