-- Match all full-text and prefix rows; consider only the nearest name typo
-- candidates. The GiST KNN cap keeps short-word fuzziness from scanning every
-- popular family variant. No cap applies to literal/FTS matches.
matches AS MATERIALIZED (
  SELECT id FROM model_catalog
  WHERE available
    AND querytree(plainto_tsquery('simple', $1)) <> 'T'
    AND search_vector @@ plainto_tsquery('simple', $1)
  UNION
  SELECT id FROM model_catalog
  WHERE available AND lower(name) COLLATE "C" LIKE $18::text ESCAPE '\'
  UNION
  SELECT id FROM model_catalog
  WHERE available AND lower(publisher) COLLATE "C" LIKE $18::text ESCAPE '\'
  UNION
  SELECT id FROM (
    SELECT id, lower(name) <->> lower($1) AS distance
    FROM model_catalog
    WHERE available AND length($1::text) BETWEEN 3 AND 96
      AND $1 !~ '[[:space:]]'
    ORDER BY distance LIMIT 96
  ) nearest WHERE distance < 0.60
),
