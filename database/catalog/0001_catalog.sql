CREATE EXTENSION IF NOT EXISTS pg_trgm;

-- A model is the editorial identity, not a provider listing, revision, or file.
CREATE TABLE model_catalog (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  canonical_key text NOT NULL UNIQUE CHECK (length(canonical_key) BETWEEN 1 AND 384),
  publisher text NOT NULL CHECK (length(publisher) BETWEEN 1 AND 192),
  name text NOT NULL CHECK (length(name) BETWEEN 1 AND 256),
  description text NOT NULL DEFAULT '' CHECK (length(description) <= 8192),
  architecture text CHECK (length(architecture) <= 128),
  parameters bigint CHECK (parameters >= 0),
  license text CHECK (length(license) <= 160),
  size_bytes bigint CHECK (size_bytes >= 0),
  tasks text[] NOT NULL DEFAULT '{}' CHECK (cardinality(tasks) <= 64),
  categories text[] NOT NULL DEFAULT '{}' CHECK (cardinality(categories) <= 64),
  formats text[] NOT NULL DEFAULT '{}' CHECK (cardinality(formats) <= 64),
  quantizations text[] NOT NULL DEFAULT '{}' CHECK (cardinality(quantizations) <= 64),
  published_at timestamptz,
  updated_at timestamptz,
  popularity bigint CHECK (popularity >= 0),
  has_torrents boolean NOT NULL DEFAULT false,
  available boolean NOT NULL DEFAULT true,
  created_at timestamptz NOT NULL DEFAULT now(),
  search_vector tsvector GENERATED ALWAYS AS (
    setweight(to_tsvector('simple'::regconfig, name), 'A') ||
    setweight(to_tsvector('simple'::regconfig, publisher), 'B') ||
    setweight(to_tsvector('simple'::regconfig, coalesce(architecture, '')), 'B') ||
    setweight(to_tsvector('simple'::regconfig, description), 'D')
  ) STORED
);

-- Provenance is retained when a source disappears. Underlying records should
-- be soft-disabled only on explicit deletion or a completed reconciliation.
CREATE TABLE model_sources (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  model_id bigint NOT NULL REFERENCES model_catalog(id) ON DELETE CASCADE,
  provider text NOT NULL CHECK (length(provider) BETWEEN 1 AND 64),
  external_id text NOT NULL CHECK (length(external_id) BETWEEN 1 AND 384),
  repository_url text NOT NULL CHECK (length(repository_url) <= 2048),
  available boolean NOT NULL DEFAULT true,
  latest_revision text CHECK (length(latest_revision) <= 256),
  upstream_updated_at timestamptz,
  last_seen_at timestamptz NOT NULL DEFAULT now(),
  metadata jsonb NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(metadata) = 'object'),
  UNIQUE(provider, external_id)
);

CREATE TABLE model_revisions (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  source_id bigint NOT NULL REFERENCES model_sources(id) ON DELETE CASCADE,
  revision text NOT NULL CHECK (length(revision) BETWEEN 1 AND 256),
  variant text CHECK (length(variant) <= 160),
  model_card text CHECK (length(model_card) <= 131072),
  published_at timestamptz,
  metadata jsonb NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(metadata) = 'object'),
  UNIQUE(source_id, revision)
);

CREATE TABLE model_files (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  revision_id bigint NOT NULL REFERENCES model_revisions(id) ON DELETE CASCADE,
  path text NOT NULL CHECK (length(path) BETWEEN 1 AND 2048),
  size_bytes bigint CHECK (size_bytes >= 0),
  format text CHECK (length(format) <= 128),
  quantization text CHECK (length(quantization) <= 128),
  sha256 text CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  download_url text CHECK (length(download_url) <= 4096),
  UNIQUE(revision_id, path)
);

CREATE TABLE provider_state (
  provider text PRIMARY KEY CHECK (length(provider) BETWEEN 1 AND 64),
  enabled boolean NOT NULL DEFAULT true,
  frequency_seconds integer NOT NULL DEFAULT 900 CHECK (frequency_seconds BETWEEN 60 AND 1209600),
  cursor text,
  checkpoint jsonb NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(checkpoint) = 'object'),
  last_success_at timestamptz,
  next_run_at timestamptz NOT NULL DEFAULT now(),
  failure_count integer NOT NULL DEFAULT 0 CHECK (failure_count >= 0),
  last_error text CHECK (length(last_error) <= 1024)
);

CREATE INDEX model_catalog_fts_idx ON model_catalog USING gin(search_vector) WHERE available;
CREATE INDEX model_catalog_name_trgm_idx ON model_catalog USING gist(lower(name) gist_trgm_ops(siglen=32)) WHERE available;
CREATE INDEX model_catalog_publisher_trgm_idx ON model_catalog USING gin(lower(publisher) gin_trgm_ops) WHERE available;
CREATE INDEX model_catalog_name_prefix_idx ON model_catalog(lower(name) COLLATE "C",id) WHERE available;
CREATE INDEX model_catalog_publisher_prefix_idx ON model_catalog(lower(publisher) COLLATE "C",id) WHERE available;
CREATE INDEX model_catalog_publisher_idx ON model_catalog(lower(publisher),id) WHERE available;
CREATE INDEX model_catalog_architecture_idx ON model_catalog(lower(architecture),id) WHERE available;
CREATE INDEX model_catalog_license_idx ON model_catalog(lower(license),id) WHERE available;
CREATE INDEX model_catalog_parameters_idx ON model_catalog(parameters,id) WHERE available;
CREATE INDEX model_catalog_size_idx ON model_catalog(size_bytes ASC NULLS LAST,id) WHERE available;
CREATE INDEX model_catalog_popularity_idx ON model_catalog(popularity DESC NULLS LAST,id) WHERE available;
CREATE INDEX model_catalog_published_idx ON model_catalog(published_at DESC NULLS LAST,id) WHERE available;
CREATE INDEX model_catalog_updated_idx ON model_catalog(updated_at DESC NULLS LAST,id) WHERE available;
CREATE INDEX model_catalog_tasks_idx ON model_catalog USING gin(tasks) WHERE available;
CREATE INDEX model_catalog_categories_idx ON model_catalog USING gin(categories) WHERE available;
CREATE INDEX model_catalog_formats_idx ON model_catalog USING gin(formats) WHERE available;
CREATE INDEX model_catalog_quantizations_idx ON model_catalog USING gin(quantizations) WHERE available;
CREATE INDEX model_catalog_torrent_idx ON model_catalog(id) WHERE available AND has_torrents;
CREATE INDEX model_sources_active_model_provider_idx ON model_sources(model_id,provider) WHERE available;
CREATE INDEX model_sources_active_provider_model_idx ON model_sources(provider,model_id) WHERE available;
CREATE INDEX model_sources_model_idx ON model_sources(model_id);
CREATE INDEX model_revisions_keyset_idx ON model_revisions(source_id,id DESC);
CREATE INDEX model_files_keyset_idx ON model_files(revision_id,id);
CREATE INDEX provider_state_due_idx ON provider_state(next_run_at) WHERE enabled;

COMMENT ON COLUMN model_catalog.popularity IS 'Nullable provider-derived count; do not add provider counts together or represent unknown as zero.';
COMMENT ON COLUMN model_catalog.has_torrents IS 'Projection updated in the same transaction as published/removed/approved torrent state.';
COMMENT ON COLUMN model_revisions.model_card IS 'Untrusted upstream markdown; sanitize before any HTML rendering.';
