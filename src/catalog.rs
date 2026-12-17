use anyhow::{Context, Result};
use model_index_providers::Model;
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Transaction, postgres::PgPoolOptions};
use std::{collections::BTreeSet, sync::OnceLock, time::Duration};

pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("database/catalog");
static POOL: OnceLock<PgPool> = OnceLock::new();

pub fn pool() -> Result<&'static PgPool> {
    if let Some(value) = POOL.get() {
        return Ok(value);
    }
    let url = std::env::var("DATABASE_URL").context("DATABASE_URL required")?;
    let max = std::env::var("CATALOG_POOL_SIZE")
        .or_else(|_| std::env::var("DB_MAX_CONNECTIONS"))
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(6)
        .clamp(2, 24);
    let value = PgPoolOptions::new()
        .max_connections(max)
        .acquire_timeout(Duration::from_secs(3))
        .after_connect(|c, _| {
            Box::pin(async move {
                sqlx::query("SET statement_timeout='8s'").execute(c).await?;
                Ok(())
            })
        })
        .connect_lazy(&url)?;
    Ok(POOL.get_or_init(|| value))
}

fn bounded(s: &str, max: usize) -> String {
    s.chars().filter(|c| *c != '\0').take(max).collect()
}

pub(crate) fn format_of(path: &str) -> Option<String> {
    let f = path.rsplit_once('.')?.1.to_ascii_lowercase();
    matches!(
        f.as_str(),
        "safetensors" | "gguf" | "onnx" | "bin" | "pth" | "pt" | "tflite" | "mlpackage"
    )
    .then_some(f)
}

pub(crate) fn quant_of(path: &str) -> Option<String> {
    let lower = path.to_ascii_lowercase();
    let tokens: Vec<_> = lower.split(['.', '-', '/']).collect();
    tokens
        .into_iter()
        .find(|s| {
            matches!(
                *s,
                "q2_k"
                    | "q3_k_m"
                    | "q4_0"
                    | "q4_k_m"
                    | "q4_k_s"
                    | "q5_k_m"
                    | "q6_k"
                    | "q8_0"
                    | "f16"
                    | "bf16"
                    | "f32"
                    | "int4"
                    | "int8"
            )
        })
        .map(str::to_owned)
}

pub async fn upsert(tx: &mut Transaction<'_, Postgres>, m: &Model) -> Result<(i64, Option<i64>)> {
    anyhow::ensure!(
        !m.id.is_empty() && !m.publisher.is_empty() && !m.name.is_empty(),
        "missing source identity"
    );
    let provider = m.provider.as_str();
    let default_key = format!("{provider}:{}", m.id.to_ascii_lowercase());
    let fingerprint = artifact_identity(m);
    if let Some(digest) = fingerprint.as_ref() {
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1,53))")
            .bind(digest)
            .execute(&mut **tx)
            .await?;
    }
    let prior=sqlx::query_scalar::<_,String>("SELECT m.canonical_key FROM model_sources s JOIN model_catalog m ON m.id=s.model_id WHERE s.provider=$1 AND s.external_id=$2")
        .bind(provider).bind(&m.id).fetch_optional(&mut **tx).await?;
    let key = if let (None, Some(digest)) = (&prior, &fingerprint) {
        sqlx::query_scalar::<_,String>("SELECT m.canonical_key FROM artifact_identities a JOIN model_catalog m ON m.id=a.model_id WHERE a.manifest_sha256=$1")
            .bind(digest).fetch_optional(&mut **tx).await?.unwrap_or(default_key)
    } else {
        prior.unwrap_or(default_key)
    };
    let filters = |items: &[String]| {
        items
            .iter()
            .filter(|s| !s.is_empty())
            .map(|v| bounded(&v.to_lowercase(), 100))
            .take(64)
            .collect::<Vec<_>>()
    };
    let formats = m
        .files
        .iter()
        .filter_map(|f| format_of(&f.path))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let quants = m
        .files
        .iter()
        .filter_map(|f| quant_of(&f.path))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    let number = |v: Option<u64>| v.and_then(|n| i64::try_from(n).ok());
    let id: i64=sqlx::query_scalar(
        "INSERT INTO model_catalog(canonical_key,publisher,name,description,architecture,parameters,license,size_bytes,tasks,categories,formats,quantizations,published_at,updated_at,popularity)
         VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)
         ON CONFLICT(canonical_key) DO UPDATE SET publisher=EXCLUDED.publisher,name=EXCLUDED.name,available=true,
         description=coalesce(nullif(EXCLUDED.description,''),model_catalog.description),architecture=coalesce(EXCLUDED.architecture,model_catalog.architecture),
         parameters=coalesce(EXCLUDED.parameters,model_catalog.parameters), license=coalesce(EXCLUDED.license,model_catalog.license),
         size_bytes=coalesce(EXCLUDED.size_bytes,model_catalog.size_bytes),tasks=CASE WHEN cardinality(EXCLUDED.tasks)>0 THEN EXCLUDED.tasks ELSE model_catalog.tasks END,
         categories=CASE WHEN cardinality(EXCLUDED.categories)>0 THEN EXCLUDED.categories ELSE model_catalog.categories END,
         formats=CASE WHEN cardinality(EXCLUDED.formats)>0 THEN EXCLUDED.formats ELSE model_catalog.formats END,
         quantizations=CASE WHEN cardinality(EXCLUDED.quantizations)>0 THEN EXCLUDED.quantizations ELSE model_catalog.quantizations END,
         published_at=coalesce(EXCLUDED.published_at,model_catalog.published_at),updated_at=greatest(EXCLUDED.updated_at,model_catalog.updated_at),
         popularity=coalesce(EXCLUDED.popularity,model_catalog.popularity) RETURNING id")
        .bind(key).bind(bounded(&m.publisher,192)).bind(bounded(&m.name,256)).bind(bounded(m.description.as_deref().unwrap_or_default(),8192))
        .bind(m.architecture.as_deref().map(|s|bounded(s,128))).bind(number(m.parameter_count)).bind(m.license.as_deref().map(|s|bounded(s,160)))
        .bind(number(m.size_bytes)).bind(filters(&m.tasks)).bind(filters(&m.tags)).bind(formats).bind(quants)
        .bind(m.published_at).bind(m.updated_at).bind(number(m.downloads)).fetch_one(&mut **tx).await?;
    if let Some(digest) = fingerprint {
        sqlx::query("INSERT INTO artifact_identities(manifest_sha256,model_id) VALUES($1,$2) ON CONFLICT DO NOTHING")
            .bind(digest)
            .bind(id)
            .execute(&mut **tx)
            .await?;
    }
    let base = m.tags.iter().find_map(|t| {
        let raw = t.strip_prefix("base_model:")?.rsplit(':').next()?;
        let mut parts = raw.split('/');
        let good = |p: &str| {
            !p.is_empty()
                && p.len() <= 96
                && p.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
        };
        let (x, y) = (parts.next()?, parts.next()?);
        (parts.next().is_none() && good(x) && good(y)).then(|| raw.to_ascii_lowercase())
    });
    let metadata = base
        .map(|b| serde_json::json!({"base_model":b}))
        .unwrap_or_else(|| serde_json::json!({}));
    let source: i64=sqlx::query_scalar(
        "INSERT INTO model_sources(model_id,provider,external_id,repository_url,latest_revision,upstream_updated_at,metadata) VALUES($1,$2,$3,$4,$5,$6,$7)
        ON CONFLICT(provider,external_id) DO UPDATE SET available=true,last_seen_at=now(),repository_url=EXCLUDED.repository_url,
        latest_revision=CASE WHEN EXCLUDED.upstream_updated_at >= model_sources.upstream_updated_at THEN coalesce(EXCLUDED.latest_revision,model_sources.latest_revision)
          ELSE coalesce(model_sources.latest_revision,EXCLUDED.latest_revision) END,
        upstream_updated_at=greatest(EXCLUDED.upstream_updated_at,model_sources.upstream_updated_at),metadata=model_sources.metadata||EXCLUDED.metadata RETURNING id")
        .bind(id).bind(provider).bind(bounded(&m.id,384)).bind(&m.upstream_url).bind(&m.revision).bind(m.updated_at).bind(metadata).fetch_one(&mut **tx).await?;
    let Some(rev) = m.revision.as_deref() else {
        return Ok((id, None));
    };
    let rid:i64=sqlx::query_scalar("INSERT INTO model_revisions(source_id,revision,model_card) VALUES($1,$2,$3) ON CONFLICT(source_id,revision) DO UPDATE SET model_card=coalesce(EXCLUDED.model_card,model_revisions.model_card) RETURNING id")
        .bind(source).bind(rev).bind(m.model_card_text.as_deref().map(|v|bounded(v,131072))).fetch_one(&mut **tx).await?;
    for batch in m.files.chunks(400) {
        let mut q = sqlx::QueryBuilder::new(
            "INSERT INTO model_files(revision_id,path,size_bytes,format,quantization,sha256,download_url) ",
        );
        q.push_values(batch, |mut b, f| {
            b.push_bind(rid)
                .push_bind(&f.path)
                .push_bind(number(f.size_bytes))
                .push_bind(format_of(&f.path))
                .push_bind(quant_of(&f.path))
                .push_bind(&f.sha256)
                .push_bind(&f.download_url);
        });
        q.push(" ON CONFLICT(revision_id,path) DO UPDATE SET size_bytes=coalesce(EXCLUDED.size_bytes,model_files.size_bytes),sha256=coalesce(EXCLUDED.sha256,model_files.sha256),download_url=coalesce(EXCLUDED.download_url,model_files.download_url)");
        q.build().execute(&mut **tx).await?;
    }
    Ok((id, Some(rid)))
}

fn artifact_identity(m: &Model) -> Option<String> {
    if !m.files_complete {
        return None;
    }
    let mut rows = Vec::new();
    for f in m.files.iter().filter(|f| format_of(&f.path).is_some()) {
        rows.push((f.path.as_str(), f.size_bytes?, f.sha256.as_deref()?));
    }
    if rows.is_empty() {
        return None;
    }
    rows.sort_unstable();
    let payload = serde_json::to_vec(&(m.publisher.to_lowercase(), m.name.to_lowercase(), rows)).ok()?;
    Some(format!("{:x}", Sha256::digest(payload)))
}

pub fn redistributable(license: &str) -> bool {
    matches!(
        license.to_ascii_lowercase().as_str(),
        "apache-2.0" | "mit" | "bsd-2-clause" | "bsd-3-clause" | "isc" | "cc0-1.0" | "unlicense"
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn policy_explicitly_denies_unknown_or_custom() {
        assert!(super::redistributable("Apache-2.0"));
        assert!(!super::redistributable("other"));
        assert!(!super::redistributable("llama3"));
        assert_eq!(super::quant_of("model.Q4_K_M.gguf").as_deref(), Some("q4_k_m"));
    }
}
