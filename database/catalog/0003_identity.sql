CREATE TABLE artifact_identities (
  manifest_sha256 text PRIMARY KEY CHECK (manifest_sha256 ~ '^[0-9a-f]{64}$'),
  model_id bigint NOT NULL REFERENCES model_catalog(id) ON DELETE CASCADE
);
