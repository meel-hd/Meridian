-- Broad unfiltered relevance searches use a popularity-first candidate window.
-- The extra FTS hit tells clients to offer a filter rather than promise recall.
text_hits AS MATERIALIZED (
  SELECT id, popularity
  FROM model_catalog
  WHERE available AND querytree(plainto_tsquery('simple', $1)) <> 'T'
    AND search_vector @@ plainto_tsquery('simple', $1)
  ORDER BY popularity DESC NULLS LAST, id
  LIMIT 2501
),
matches AS MATERIALIZED (
  (SELECT id FROM text_hits ORDER BY popularity DESC NULLS LAST,id LIMIT 2500)
  UNION
  SELECT id FROM model_catalog
  WHERE available AND lower(name) COLLATE "C" LIKE $18::text ESCAPE '\'
  UNION
  SELECT id FROM model_catalog
  WHERE available AND lower(publisher) COLLATE "C" LIKE $18::text ESCAPE '\'
),
