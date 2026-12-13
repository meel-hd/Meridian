# Contributing to Meridian

Meridian indexes open-weight model metadata. It does not download, host, proxy, or seed model weights. Contributions should preserve that boundary.

## Getting started

1. Read the [README](README.md) for local setup and [architecture notes](docs/ARCHITECTURE.md) for how the app fits together. Use a disposable PostgreSQL 17 database.
2. For a bug, check existing issues and include the affected version, what you expected, and what you observed. For a larger change, open an issue to discuss the approach before starting.
3. Open a focused pull request against `main`. Explain what changed, how you tested it, and any migration or configuration impact. Include screenshots for visible changes. Use the [security policy](SECURITY.md) instead of an issue or PR for vulnerabilities.

## Checks

Run the checks relevant to your change:

```sh
cargo fmt --check
cargo test --locked
npm ci
npm run types:check
npm run check
npm run build:ssr
```

See [verification](docs/VERIFICATION.md) for database and deployment checks. Don't commit secrets, real submission data, or model weights. Use synthetic fixtures or public metadata you have permission to use. Keep provider requests within upstream limits and use small, bounded batches.

Follow the [code of conduct](CODE_OF_CONDUCT.md). Submit only work you have the right to contribute; retain attribution and license notices for third-party material.
