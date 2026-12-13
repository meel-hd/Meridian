# Upstream metadata adapters

This crate makes read-only, JSON-only requests to fixed public API hosts. It never follows redirects, contacts submission-supplied endpoints, fetches weights, opens trackers, or proxies an artifact. Download links are constructed from validated provider identifiers and file paths for the *client* to follow. Filenames and hashes are untrusted metadata; a filename/byte-size match is not proof of authenticity. Display any text it returns escaped; in particular, do not reinterpret `model_card_text` as Markdown or HTML.

| Provider | Catalog | Hydration for exact submissions | Known limitations |
| --- | --- | --- | --- |
| Hugging Face | Official `/api/models`, sorted by last modification, with Link cursors | Official revision-specific model info and bounded paginated file-tree metadata | The info API does not consistently return the Markdown README, only structured card information; never fetch an arbitrary raw artifact as a substitute. |
| ModelScope | Official `/openapi/v1/models`, sorted by last modification, optionally filtered by configured owner | Official OpenAPI detail plus official SDK's legacy revision-specific file tree | The OpenAPI maximum is 3,000 rows per query; use curated owner partitions in addition to the newest global slice. A capped result is marked incomplete. The legacy files endpoint silently truncates very large trees; metadata then remains incomplete. |
| GitHub | REST release metadata from a configured repository, plus release-asset metadata | Exact release tag and separate paginated asset metadata | Use canonical repository name; GitHub's rename redirects are intentionally not followed. Only releases with recognized model file extensions are indexed; archives alone do not prove model payloads. GitHub tag references may be mutable. The repository code license does not necessarily license its model weights. |

## Running and persistence

- `ProviderClient::page` returns one bounded page with an opaque next cursor. Persist a cursor only after a successful durable upsert of all rows on that page. An HF/GitHub cursor is not valid for a different API path or provider; a ModelScope page counter must be bound to the specific owner partition by the caller.
- Keep the last completed timestamp as a separate high-water mark for providers that publish updates. Start incremental scans from the first page; include a small overlap and continue scanning the guard interval to avoid skipping entries indexed late at tied timestamps. Do not advance the high-water mark on a failure. Github currently has no compatible sort or incremental update cursor: scan the configured repo with stable release keys and a periodic reconciliation rather than treating release publication time as update time.
- Short retries are internal for transport errors and 5xx (maximum 3 attempts). Persist rate-limit delays from `Error::RateLimited` and schedule retry after the delay, with jitter. Keep per-provider/partition concurrency bounded and avoid retry storms.
- Do not mark a row unavailable merely because it did not appear in a capped, changed, or incomplete list. Use a scheduled point lookup with `present` and only tombstone after confirmed repeat absence. Transient and authentication errors are not proof of deletion.
- GitHub requests are anonymous and constrained by official limits. Restrict the configured repositories and queue throughput. Configure only known canonical repositories. GitHub's reported asset SHA256 is a provider checksum, not proof that a torrent maps to that asset.
- `revision` permits only canonical top-level repository URLs with a fixed provider domain. HF references resolve to a commit. ModelScope requires a full 40-hex commit. GitHub uses exact release tags; pin release and asset evidence in moderation rather than treating a tag as cryptographic verification.

## Tests

`cargo test` uses offline fixtures. `cargo run --example check_live` checks live read-only API access; no model bytes are downloaded.

## References

- [Hugging Face Hub API](https://huggingface.co/docs/hub/api)
- [ModelScope official SDK API](https://github.com/modelscope/modelscope_hub/blob/main/src/modelscope_hub/_openapi.py)
- [ModelScope OpenAPI contract](https://github.com/modelscope/modelscope_hub/blob/main/tests/data/openapi.json)
- [GitHub REST releases](https://docs.github.com/en/rest/releases/releases)
