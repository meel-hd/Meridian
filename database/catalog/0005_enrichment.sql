ALTER TABLE model_sources ADD COLUMN last_enrichment_at timestamptz;
CREATE INDEX model_sources_enrichment ON model_sources(provider,last_enrichment_at NULLS FIRST,id) WHERE available;
