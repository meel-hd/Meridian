# Torrent metainfo validation

This library only accepts bytes or a magnet URI in memory. It cannot perform network requests,
read from the filesystem, join a swarm, or download any artifacts.

- Enforce `MAX_METAINFO_BYTES` before buffering uploads; this is in addition to the parser limit.
- Parse magnet URIs with `parse_magnet`; this obtains a hash claim, not metainfo or proof of provenance.
  If no exact matching metainfo can be provided, keep the submission unapproved. Use
  `meta.hashes.matches_claim(&claimed_hashes)` when both forms are provided.
- Parse an upload with `parse_metainfo`; surface its safe, root-relative file paths and lengths. Treat even
  mathematically valid v2 piece trees as **metadata validated**, not upstream artifact verification.
  A v2 pieces root is not a plain whole-file SHA-256 digest.
- Deduplicate each hash separately (including when a standalone v1/v2 record and a hybrid share a topic).
  Use `magnet_uri()` and `sanitized_bytes` for public output, not the untrusted input. Rebuilt metainfo
  preserves the exact encoded info dictionary and validated piece layers while dropping top-level
  trackers, web seeds, and arbitrary hints. Published magnets use client-side DHT by default; any
  optional tracker selection should come from administrator-configured endpoints, not submissions.
- The application separately verifies upstream URL, exact revision, file names/sizes, redistributable
  license and moderation approval. It must not infer that matching names and sizes prove authenticity.

Protocol references: [BEP 3](https://www.bittorrent.org/beps/bep_0003.html),
[BEP 9](https://www.bittorrent.org/beps/bep_0009.html), [BEP 52](https://www.bittorrent.org/beps/bep_0052.html).
We intentionally reject noncanonical encoding, private torrents, symlinks, ambiguous or unsafe paths,
and files exceeding bounded metadata or file-count limits.

The small binary fixtures are generated using the
[BEP 52 reference creator](https://github.com/bittorrent/bittorrent.org/blob/master/beps/bep_0052_torrent_creator.py)
against deterministic dummy bytes (no downloaded or actual model weights). They exercise a hybrid
case, exact terminal padding, empty files, a 32 KiB piece size, and the v2-only form.
