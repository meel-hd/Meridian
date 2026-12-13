WITH prefix_models AS MATERIALIZED (
  SELECT id,canonical_key,name,publisher,popularity,0.0::real AS distance
  FROM model_catalog
  WHERE available AND lower(name) COLLATE "C" LIKE $2::text ESCAPE '\'
  ORDER BY lower(name) COLLATE "C", id LIMIT 32
), fuzzy_models AS MATERIALIZED (
  SELECT id,canonical_key,name,publisher,popularity,distance FROM (
    SELECT id,canonical_key,name,publisher,popularity,lower(name) <->> lower($1) AS distance
    FROM model_catalog WHERE available AND length($1::text) >= 3
      AND NOT (lower(name) COLLATE "C" LIKE $2::text ESCAPE '\')
    ORDER BY distance LIMIT 24
  ) nearest WHERE distance < 0.60
)
SELECT canonical_key,name,publisher FROM (
  SELECT *,0 AS bucket FROM prefix_models UNION ALL SELECT *,1 AS bucket FROM fuzzy_models
) picks
ORDER BY bucket,distance,popularity DESC NULLS LAST,id
LIMIT $3::bigint
