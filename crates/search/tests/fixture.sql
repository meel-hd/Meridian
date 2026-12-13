INSERT INTO model_catalog(canonical_key,publisher,name,description,architecture,parameters,license,size_bytes,tasks,categories,formats,quantizations,published_at,updated_at,popularity,has_torrents,available) VALUES
    ('alpha','Open Lab','Nebula','Text generation for research','nebula',7000000000,'apache-2.0',4100,'{text-generation}','{language}','{gguf}','{q4_k_m}','2026-12-12T10:00:00.123456Z','2026-12-13T01:00:00.123456Z',120,true,true),
    ('beta','Open Lab','Nebula Lite','Text generation distilled','nebula',1000000000,'mit',1300,'{text-generation}','{language}','{safetensors}','{fp16}','2026-12-11','2026-12-12',60,false,true),
    ('gamma','Image Co','Aurora-Vision','Vision model for image segmentation','vit',null,'apache-2.0',null,'{image-segmentation}','{vision}','{safetensors}','{}',null,null,null,false,true),
    ('hidden','Open Lab','Nebula Security','Text generation for robots','nebula',null,null,null,'{}','{}','{}','{}',null,null,18000,true,false),
    ('tie','Outro','Phoenix','Independent speech model','whisper',null,null,1300,'{audio-to-text}','{speech}','{bin}','{}','2026-12-12T10:00:00.123456Z','2026-12-13T01:00:00.123456Z',120,false,true);
  INSERT INTO model_sources(model_id,provider,external_id,repository_url,available)
    VALUES (1,'hugging-face','alpha','https://huggingface.co/open/alpha',true),
      (1,'github','alpha','https://github.com/open/alpha',true),
      (2,'model-scope','beta','https://modelscope.cn/models/open/beta',true),
      (3,'github','gamma','https://github.com/image/gamma',false);
INSERT INTO model_revisions(source_id,revision,variant,model_card,published_at)
VALUES (1,'abcdef012345','fp16','# A model card','2026-12-12'),
       (2,'v1.0.0','q4_k_m','Metadata only','2026-12-13'),
       (3,'111abe','lite','Other model','2026-12-13');
INSERT INTO model_files(revision_id,path,size_bytes,format,quantization,sha256,download_url)
VALUES (1,'model.safetensors',2000,'safetensors','fp16',repeat('a',64),'https://huggingface.co/open/alpha/resolve/abcdef012345/model.safetensors'),
       (2,'model.gguf',1000,'gguf','q4_k_m',repeat('b',64),'https://github.com/open/alpha/releases/download/v1.0.0/model.gguf');
