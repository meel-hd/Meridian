CREATE INDEX model_sources_base_model ON model_sources(provider,lower(metadata->>'base_model'),model_id) WHERE available AND metadata ? 'base_model';
