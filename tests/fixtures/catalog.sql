INSERT INTO model_catalog (canonical_key,publisher,name,description,architecture,parameters,license,size_bytes,tasks,formats,quantizations,popularity,published_at,updated_at) VALUES
('fixture:cedar','Meridian Labs','Cedar 8B','Instruction-tuned language model for structured text tasks.','CedarForCausalLM',8000000000,'apache-2.0',4850000000,ARRAY['text-generation'],ARRAY['gguf'],ARRAY['q4_k_m'],18000,now()-interval '30 days',now()-interval '1 day'),
('fixture:iris','Meridian Labs','Iris Vision 3B','Compact model for captioning and document images.','IrisForVision',3000000000,'mit',3500000000,ARRAY['image-to-text'],ARRAY['safetensors'],'{}',7600,now()-interval '2 days',now()),
('fixture:sable','Open Workshop','Sable Embed','Text embedding model with multilingual retrieval checkpoints.','SableEncoder',110000000,'apache-2.0',210000000,ARRAY['feature-extraction'],ARRAY['onnx'],'{}',11500,now()-interval '40 days',now());
INSERT INTO model_sources(model_id,provider,external_id,repository_url,latest_revision)
SELECT id,'hugging-face','example/'||split_part(canonical_key,':',2),'https://huggingface.co/example/'||split_part(canonical_key,':',2),'0123456789abcdef0123456789abcdef01234567' FROM model_catalog;
INSERT INTO model_revisions(source_id,revision,model_card)
SELECT id,latest_revision,'This is a synthetic integration fixture, not a real upstream model.' FROM model_sources;
INSERT INTO model_files(revision_id,path,size_bytes,format,quantization,sha256)
SELECT r.id,'cedar-Q4_K_M.gguf',4850000000,'gguf','q4_k_m',repeat('a',64)
FROM model_revisions r JOIN model_sources s ON s.id=r.source_id WHERE s.external_id='example/cedar';
INSERT INTO torrent_submissions(model_id,revision_id,v1,name,magnet,metainfo,file_count,total_bytes,source_url,license,metadata_matched)
SELECT s.model_id,r.id,'1a2b3c4d5e6f0011223344556677889900aabbcc',
       'Cedar test torrent','magnet:?xt=urn:btih:1a2b3c4d5e6f0011223344556677889900aabbcc',decode('646565','hex'),1,0,
       s.repository_url,'apache-2.0',false
FROM model_revisions r JOIN model_sources s ON s.id=r.source_id WHERE s.external_id='example/cedar';
