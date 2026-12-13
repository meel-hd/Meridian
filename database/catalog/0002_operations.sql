CREATE TABLE torrent_submissions (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  model_id bigint NOT NULL REFERENCES model_catalog(id),
  revision_id bigint NOT NULL REFERENCES model_revisions(id),
  v1 text UNIQUE CHECK (v1 ~ '^[a-f0-9]{40}$'),
  v2 text UNIQUE CHECK (v2 ~ '^[a-f0-9]{64}$'),
  name text NOT NULL CHECK (length(name) <= 255),
  magnet text NOT NULL CHECK (length(magnet) <= 4096),
  metainfo bytea NOT NULL CHECK (octet_length(metainfo) <= 2097152),
  file_count integer NOT NULL CHECK (file_count > 0),
  total_bytes bigint NOT NULL CHECK (total_bytes >= 0),
  source_url text NOT NULL,
  license text,
  metadata_matched boolean NOT NULL DEFAULT false,
  state text NOT NULL DEFAULT 'pending' CHECK (state IN ('pending','approved','rejected','removed')),
  reason text,
  seeders integer,
  leechers integer,
  sampled_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now(),
  CHECK (v1 IS NOT NULL OR v2 IS NOT NULL)
);
CREATE INDEX torrent_model_approved ON torrent_submissions(model_id,id) WHERE state='approved';
CREATE INDEX torrent_mod_queue ON torrent_submissions(state,id DESC);
CREATE TABLE torrent_reports (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  torrent_id bigint NOT NULL REFERENCES torrent_submissions(id),
  reason text NOT NULL CHECK (length(reason) BETWEEN 4 AND 2000),
  resolved boolean NOT NULL DEFAULT false,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX reports_queue ON torrent_reports(id DESC) WHERE NOT resolved;
CREATE TABLE admin_audit (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  actor bigint NOT NULL,
  action text NOT NULL,
  target text NOT NULL,
  reason text,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE rate_buckets (
  bucket text NOT NULL,
  minute_bucket bigint NOT NULL,
  count integer NOT NULL,
  PRIMARY KEY(bucket,minute_bucket)
);
CREATE INDEX rate_buckets_window ON rate_buckets(minute_bucket);
CREATE TABLE provider_repositories (
  provider text NOT NULL REFERENCES provider_state(provider),
  repository text NOT NULL,
  cursor text,
  PRIMARY KEY(provider,repository)
);
INSERT INTO provider_state(provider,enabled,frequency_seconds) VALUES
  ('hugging-face',true,600),('model-scope',true,900),('github',false,1800);
