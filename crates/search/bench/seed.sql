-- Run with psql -v from_id=1 -v to_id=100000 against a dedicated search_bench database.
\set ON_ERROR_STOP on
DO $guard$
BEGIN
  IF current_database() <> 'search_bench' THEN
    RAISE EXCEPTION 'synthetic data may only be written to search_bench';
  END IF;
END
$guard$;
\timing on
WITH input AS (
  SELECT i, 1+(i%12) AS f,
    (ARRAY['Nebula','Sirocco','Aspen','Orion','Quartz','Aurora','Zephyr','Cobalt','Atlas','Iris','Talus','Lynx'])[1+(i%12)] AS family,
    (ARRAY[0.5,1.5,3,7,8,12,14,32,70])[1+(i%9)] AS param_billions,
    (ARRAY['chat','embed','vision','asr','rerank','base'])[1+(i%6)] AS variant,
    (ARRAY['text-generation','feature-extraction','image-text-to-text','automatic-speech-recognition',
            'text-ranking','text-generation'])[1+(i%6)] AS task,
    (ARRAY['language','language','multimodal','audio','language','language'])[1+(i%6)] AS category,
    (ARRAY['llama','mistral','qwen2','whisper','bert','deberta-v3','vit','falcon'])[1+(i%8)] AS arch,
    (ARRAY['mit','apache-2.0','cc-by-4.0','bsd-3-clause',null])[1+(i%5)] AS lic,
    (ARRAY['gguf','safetensors','onnx'])[1+(i%3)] AS fmt,
    power((i%20000+1)::numeric/20000,3) AS pop_factor
  FROM generate_series(:from_id::bigint,:to_id::bigint) AS s(i)
), inserted AS (
  INSERT INTO model_catalog
    (canonical_key,publisher,name,description,architecture,parameters,license,size_bytes,
      tasks,categories,formats,quantizations,published_at,updated_at,popularity,has_torrents,available)
  SELECT 'synthetic-model-'||i,'lab-'||(1+(power((i%9973)::numeric/9973,2)*900)::int),
    family || '-' || param_billions || 'B-' || variant || '-' || i,
    concat_ws(' ', family, variant, 'research version for', task, 'and', CASE WHEN (i%19)=0 THEN 'legal vocabulary retrieval' WHEN (i%33)=0 THEN 'multilingual semantic retrieval' ELSE 'model evaluation' END),
    arch,CASE WHEN i%17<>0 THEN (param_billions*1000000000)::bigint END,lic,
    CASE WHEN i%13<>0 THEN (param_billions*1000000000*(CASE WHEN fmt='gguf' THEN 0.63 ELSE 2.01 END))::bigint END,
    ARRAY[task],ARRAY[category],ARRAY[fmt],CASE WHEN fmt='gguf' THEN ARRAY['q4_k_m'] WHEN fmt='safetensors' THEN ARRAY['fp16'] ELSE '{}' END,
    timestamptz '2024-01-01 00:00:00Z' + (i%1050)*interval '1 day',
    timestamptz '2024-02-01 00:00:00Z' + (i%1050)*interval '1 day' + (i%999)*interval '1 minute',
    CASE WHEN i%11<>0 THEN (pop_factor*65000)::bigint END,
    (i%113=0),(i%31<>0)
  FROM input
  RETURNING id,canonical_key,available
)
INSERT INTO model_sources (model_id,provider,external_id,repository_url,available)
SELECT id,(ARRAY['hugging-face','hugging-face','model-scope','github'])[1+id%4],canonical_key,
  'https://example.invalid/catalog/'||canonical_key,available
FROM inserted;
ANALYZE model_catalog;
ANALYZE model_sources;
