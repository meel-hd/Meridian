use crate::catalog;
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use model_index_providers::{Error as ProviderError, Provider, ProviderClient};
use serde_json::{Value, json};
use sqlx::{PgPool, Row};
use std::time::Duration;

pub async fn run() -> Result<()> {
    let pg = catalog::pool()?;
    let client = ProviderClient::new()?;
    let mut tick = tokio::time::interval(Duration::from_secs(8));
    let mut scrape = tokio::time::interval(Duration::from_secs(300));
    scrape.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut stop = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    loop {
        tokio::select! {
            _=stop.recv()=>break,
            _=tokio::signal::ctrl_c()=>break,
            _=scrape.tick()=>{ if crate::availability::sample(pg).await.is_err(){tracing::debug!("tracker scrape unavailable");} },
            _=tick.tick()=>{
                if let Err(error)=cycle(pg,&client).await { tracing::warn!(error=%error,"index cycle incomplete"); }
            }
        }
    }
    Ok(())
}

async fn cycle(pg: &PgPool, client: &ProviderClient) -> Result<()> {
    let slot=sqlx::query(
        "WITH candidate AS (SELECT provider FROM provider_state WHERE enabled AND next_run_at<=now()
         ORDER BY next_run_at,provider FOR UPDATE SKIP LOCKED LIMIT 1)
         UPDATE provider_state s SET next_run_at=now()+interval '3 minutes' FROM candidate
         WHERE s.provider=candidate.provider RETURNING s.provider,s.cursor,s.checkpoint,s.frequency_seconds,s.failure_count,s.next_run_at")
        .fetch_optional(pg).await?;
    let Some(slot) = slot else {
        return Ok(());
    };
    let name = slot.get::<String, _>("provider");
    let lease = slot.get::<DateTime<Utc>, _>("next_run_at");
    let frequency = slot.get::<i32, _>("frequency_seconds");
    let count = slot.get::<i32, _>("failure_count");
    let mut cursor = slot.get::<Option<String>, _>("cursor");
    let mut checkpoint = slot.get::<Value, _>("checkpoint");
    let provider = match name.as_str() {
        "hugging-face" => Provider::HuggingFace,
        "model-scope" => Provider::ModelScope,
        "github" => Provider::Github,
        _ => anyhow::bail!("unsupported provider state"),
    };
    let repositories: Vec<String> = if matches!(provider, Provider::Github | Provider::ModelScope) {
        sqlx::query_scalar(
            "SELECT repository FROM provider_repositories WHERE provider=$1 ORDER BY repository LIMIT 1000",
        )
        .bind(&name)
        .fetch_all(pg)
        .await?
    } else {
        Vec::new()
    };
    let repo_index = checkpoint.get("repo_index").and_then(Value::as_u64).unwrap_or(0) as usize;
    let repo = repositories
        .get(repo_index)
        .or_else(|| repositories.first())
        .map(String::as_str);
    if provider == Provider::Github && repo.is_none() {
        sqlx::query("UPDATE provider_state SET next_run_at=now()+make_interval(secs=>$1),last_error='No GitHub model repositories are configured' WHERE provider=$2 AND next_run_at=$3")
            .bind(frequency as f64).bind(name).bind(lease).execute(pg).await?;
        return Ok(());
    }
    if matches!(provider, Provider::Github | Provider::ModelScope)
        && checkpoint.get("repository").and_then(Value::as_str) != repo
    {
        cursor = None;
    }
    let res = tokio::time::timeout(Duration::from_secs(75), client.page(provider, cursor.as_deref(), repo)).await;
    let page = match res {
        Ok(Ok(value)) => value,
        failure => {
            let (error, delay) = match failure {
                Ok(Err(ProviderError::RateLimited { seconds })) => {
                    ("Upstream rate limited", seconds.clamp(15, 86_400) as f64)
                }
                Ok(Err(_)) => ("Upstream returned invalid or unavailable metadata", backoff(count)),
                Err(_) => ("Upstream metadata request timed out", backoff(count)),
                Ok(Ok(_)) => unreachable!(),
            };
            sqlx::query("UPDATE provider_state SET next_run_at=now()+make_interval(secs=>$1),failure_count=least(failure_count+1,100000),last_error=$2 WHERE provider=$3 AND next_run_at=$4")
                .bind(delay).bind(error).bind(name).bind(lease).execute(pg).await?;
            return Ok(());
        }
    };
    let mut tx = pg.begin().await?;
    let active = sqlx::query_scalar::<_, bool>(
        "SELECT true FROM provider_state WHERE provider=$1 AND enabled AND next_run_at=$2 FOR UPDATE",
    )
    .bind(&name)
    .bind(lease)
    .fetch_optional(&mut *tx)
    .await?;
    if active.is_none() {
        return Ok(());
    }
    let date = |key: &str| {
        checkpoint
            .get(key)
            .and_then(Value::as_str)
            .and_then(|s| s.parse::<DateTime<Utc>>().ok())
    };
    let watermark = date("watermark");
    let max = page
        .models
        .iter()
        .filter_map(|m| m.updated_at)
        .max()
        .into_iter()
        .chain(date("current_max"))
        .max();
    let old_page = matches!(provider, Provider::HuggingFace | Provider::ModelScope)
        && repositories.is_empty()
        && !page.models.is_empty()
        && watermark.is_some_and(|w| page.models.iter().all(|m| m.updated_at.is_some_and(|d| d < w)));
    if !old_page {
        for model in &page.models {
            catalog::upsert(&mut tx, model).await?;
        }
    }
    let next = if old_page { None } else { page.next_cursor.as_ref() };
    if !repositories.is_empty() {
        checkpoint = json!({"repo_index":if next.is_none(){(repo_index+1)%repositories.len()}else{repo_index},"repository":repo,"incomplete":page.incomplete});
    } else {
        checkpoint = json!({"watermark":if next.is_none(){max.or(watermark)}else{watermark},"current_max":if next.is_none(){None}else{max},"incomplete":page.incomplete});
    }
    let wait = if next.is_some() { 8.0 } else { frequency as f64 };
    let last_error = page
        .incomplete
        .then_some("Provider listing is bounded; absence is not deletion");
    sqlx::query("UPDATE provider_state SET cursor=$1,checkpoint=$2,last_success_at=now(),next_run_at=now()+make_interval(secs=>$3),failure_count=0,last_error=$4 WHERE provider=$5")
        .bind(next).bind(checkpoint).bind(wait).bind(last_error).bind(&name).execute(&mut *tx).await?;
    tx.commit().await?;
    prune_and_recheck(pg, client, provider)
        .await
        .context("provider maintenance")?;
    if cursor.is_none() || next.is_none() {
        enrich(pg, client, provider)
            .await
            .context("provider detail enrichment")?;
    }
    Ok(())
}

async fn prune_and_recheck(pg: &PgPool, client: &ProviderClient, provider: Provider) -> Result<()> {
    sqlx::query("DELETE FROM rate_buckets WHERE minute_bucket < (extract(epoch FROM now())/60)::bigint-1440")
        .execute(pg)
        .await?;
    let days = std::env::var("RESOLVED_REPORT_RETENTION_DAYS")
        .ok()
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(90)
        .clamp(7, 730);
    sqlx::query("DELETE FROM torrent_reports WHERE id IN (SELECT id FROM torrent_reports WHERE resolved AND created_at<now()-make_interval(days=>$1) ORDER BY id LIMIT 200)").bind(days).execute(pg).await?;
    let old=sqlx::query("SELECT id,model_id,external_id FROM model_sources WHERE provider=$1 AND available AND last_seen_at<now()-interval '7 days' ORDER BY last_seen_at,id LIMIT 1")
        .bind(provider.as_str()).fetch_optional(pg).await?;
    if let Some(row) = old {
        let id = row.get::<i64, _>("id");
        let model = row.get::<i64, _>("model_id");
        let external = row.get::<String, _>("external_id");
        if let Ok(Ok(found)) = tokio::time::timeout(Duration::from_secs(12), client.present(provider, &external)).await
        {
            let mut tx = pg.begin().await?;
            sqlx::query("UPDATE model_sources SET last_seen_at=now(),available=$1 WHERE id=$2 AND last_seen_at<now()-interval '7 days'").bind(found).bind(id).execute(&mut *tx).await?;
            sqlx::query("UPDATE model_catalog SET available=EXISTS(SELECT 1 FROM model_sources WHERE model_id=$1 AND available) WHERE id=$1")
                .bind(model).execute(&mut *tx).await?;
            tx.commit().await?;
        }
    }
    Ok(())
}

async fn enrich(pg: &PgPool, client: &ProviderClient, provider: Provider) -> Result<()> {
    if provider != Provider::HuggingFace {
        return Ok(());
    }
    let candidate=sqlx::query_as::<_,(i64,String,String)>(
        "SELECT id,repository_url,latest_revision FROM model_sources WHERE provider=$1 AND available AND latest_revision IS NOT NULL
        AND (last_enrichment_at IS NULL OR last_enrichment_at < now()-interval '7 days')
        ORDER BY last_enrichment_at NULLS FIRST,id LIMIT 1").bind(provider.as_str()).fetch_optional(pg).await?;
    if let Some((id, url, revision)) = candidate {
        sqlx::query("UPDATE model_sources SET last_enrichment_at=now() WHERE id=$1")
            .bind(id)
            .execute(pg)
            .await?;
        if let Ok(Ok(model)) = tokio::time::timeout(Duration::from_secs(20), client.revision(&url, &revision)).await {
            let mut tx = pg.begin().await?;
            catalog::upsert(&mut tx, &model).await?;
            tx.commit().await?;
        }
    }
    Ok(())
}
fn backoff(count: i32) -> f64 {
    (15_u64 * 2_u64.pow(count.clamp(0, 8) as u32)).min(3600) as f64
}
