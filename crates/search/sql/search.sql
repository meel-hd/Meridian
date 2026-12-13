WITH __MATCHES__ candidates AS NOT MATERIALIZED (
  SELECT m.id, m.canonical_key, m.publisher, m.name, m.description,
         m.architecture, m.parameters, m.license, m.size_bytes, m.tasks, m.categories,
         m.formats, m.quantizations, m.published_at, m.updated_at, m.popularity, m.has_torrents,
         CASE WHEN $1::text = '' THEN 0::bigint ELSE (
             CASE WHEN lower(m.name) = lower($1) THEN 900000
                  WHEN lower(m.name) LIKE $18::text ESCAPE '\' THEN 500000 ELSE 0 END
             + CASE WHEN lower(m.publisher) = lower($1) THEN 300000 ELSE 0 END
             + round(150000.0 * ts_rank_cd(m.search_vector, plainto_tsquery('simple', $1), 32))
             + CASE WHEN $1 !~ '[[:space:]]' THEN
                 round(100000.0 * word_similarity(lower($1), lower(m.name))) ELSE 0 END
         )::bigint END AS score
  FROM model_catalog m __JOIN__
  WHERE m.available
    AND ($2::text IS NULL OR lower(m.publisher) = $2)
    AND ($3::text IS NULL OR lower(m.architecture) = $3)
    AND ($4::bigint IS NULL OR m.parameters >= $4)
    AND ($5::bigint IS NULL OR m.parameters <= $5)
    AND ($6::text IS NULL OR m.quantizations @> ARRAY[$6])
    AND ($7::text IS NULL OR m.formats @> ARRAY[$7])
    AND ($8::text IS NULL OR lower(m.license) = $8)
    AND ($9::bigint IS NULL OR m.size_bytes >= $9)
    AND ($10::bigint IS NULL OR m.size_bytes <= $10)
    AND ($11::text IS NULL OR m.tasks @> ARRAY[$11])
    AND ($12::text IS NULL OR m.categories @> ARRAY[$12])
    AND ($13::text IS NULL OR EXISTS (
      SELECT 1 FROM model_sources source WHERE source.model_id = m.id
        AND source.available AND source.provider = $13
    ))
    AND ($14::boolean IS NULL OR m.has_torrents = $14)
)
SELECT candidates.*, __KEY__::text AS sort_value, __LIMITED__ AS matches_limited
FROM candidates
WHERE $16::bigint IS NULL
   OR (__KEY__ __COMPARE__ $15::__TYPE__)
   OR (__KEY__ IS NULL AND $15::__TYPE__ IS NOT NULL)
   OR (__KEY__ IS NOT DISTINCT FROM $15::__TYPE__ AND id > $16)
ORDER BY __KEY__ __ORDER__ NULLS LAST, id ASC
LIMIT $17::bigint
