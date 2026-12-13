# Public API

Use HTTP GET under `/api/v1`. No accounts or API keys are required. Requests share a bounded per-client rate limit; retry after the current minute when a 429 is returned. Unknown metadata is null or omitted. Published torrents are not necessarily cryptographically verified.

| Route | Purpose |
|---|---|
| `/search` | Search and filter the model catalog |
| `/autocomplete` | Name/organization suggestions for `q` |
| `/models/{id}` | Model, sources, first revision/file page, and torrents |
| `/models/{id}/revisions` | Revisions; add the returned numeric cursor for older records |
| `/models/{id}/variants` | Variants explicitly identified by upstream metadata |
| `/models/{id}/revisions/{revision}/files` | File metadata by numeric revision ID |
| `/models/{id}/torrents` | Approved torrents; add the returned numeric cursor for the next page |
| `/publishers` | Publisher lookup by `q` |
| `/trending` | Provider-reported popularity; does not add cross-provider counts |
| `/recent` | Recent publication |
| `/providers` | Supported repository providers |

Search accepts `q`, `publisher`, `architecture`, `min_parameters`, `max_parameters`, `quantization`, `format`, `license`, `min_size`, `max_size`, `task`, `category`, `provider`, `torrent`, `sort`, `limit`, and `cursor`. Size is in bytes. `torrent` accepts `true` or `false`; sort accepts `relevance`, `popularity`, `size`, `published`, or `updated`. Query values and filter names are case-insensitive where applicable. Pass the opaque `next_cursor` unchanged and preserve the filters and sort. A true `matches_limited` means a broad unfiltered query used a bounded full-text candidate set. Refine the query or add a filter. Do not assume provider popularity windows are comparable.

Upstream URLs point at the source. Available SHA-256 values are provider-supplied file metadata, not proof that a torrent contains those bytes. User-submitted tracker, web-seed, and peer hints are not relayed by the service.
