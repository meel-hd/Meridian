use crate::{
    catalog,
    web::{fail, limited, page},
};
use laravel::{http::UploadedFile, inertia::Page, prelude::*};
use model_index_providers::ProviderClient;
use model_index_torrent::{self as bt, Metainfo};
use serde_json::{Value, json};
use std::{sync::OnceLock, time::Duration};

fn site_key() -> String {
    std::env::var("TURNSTILE_SITE_KEY").unwrap_or_default()
}
pub async fn submit_page() -> Page {
    page("submit", "Submit a torrent", json!({"turnstileKey":site_key()}))
}
pub async fn report_page() -> Page {
    page("report", "Report a torrent", json!({"turnstileKey":site_key()}))
}

async fn challenge(token: &str, action: &str) -> laravel::Result<()> {
    let secret = std::env::var("TURNSTILE_SECRET_KEY").unwrap_or_default();
    if secret.is_empty() || site_key().is_empty() {
        return Err(laravel::abort(503));
    }
    if token.is_empty() || token.len() > 2048 {
        return Err(laravel::abort(422));
    }
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    let client = CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("known HTTP settings")
    });
    let mut r = client
        .post("https://challenges.cloudflare.com/turnstile/v0/siteverify")
        .form(&[("secret", secret.as_str()), ("response", token)])
        .send()
        .await
        .map_err(|_| laravel::abort(503))?;
    if !r.status().is_success() {
        return Err(laravel::abort(503));
    }
    let mut bytes = Vec::with_capacity(1024);
    while let Some(data) = r.chunk().await.map_err(|_| laravel::abort(503))? {
        if bytes.len() + data.len() > 16384 {
            return Err(laravel::abort(503));
        }
        bytes.extend_from_slice(&data);
    }
    let v: Value = serde_json::from_slice(&bytes).map_err(|_| laravel::abort(503))?;
    let app_url = std::env::var("APP_URL").ok().and_then(|s| url::Url::parse(&s).ok());
    let host = app_url.as_ref().and_then(|u| u.host_str());
    if v["success"] != true || v["action"].as_str() != Some(action) || host.is_none() || v["hostname"].as_str() != host
    {
        return Err(laravel::abort(422));
    }
    Ok(())
}
#[laravel::input]
#[validate(anyone)]
pub struct Submission {
    #[validate(required, max_length(512))]
    source_url: String,
    #[validate(required, max_length(150))]
    revision: String,
    #[validate(max_length(4096))]
    magnet: Option<String>,
    #[validate(max_kilobytes(2048))]
    torrent: Option<UploadedFile>,
    #[serde(default)]
    license_confirmed: Option<String>,
    #[serde(default)]
    seed_confirmed: Option<String>,
    #[serde(rename = "cf-turnstile-response", default)]
    token: Option<String>,
}

fn checked(s: &Option<String>) -> bool {
    matches!(s.as_deref(), Some("on" | "1" | "true" | "yes"))
}
fn immutable_revision(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn validate_match(meta: &Metainfo, model: &model_index_providers::Model) -> Result<bool, ()> {
    let known = model
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.size_bytes))
        .collect::<std::collections::HashMap<_, _>>();
    let mut complete = model.files_complete && !known.is_empty();
    for file in &meta.files {
        match known.get(file.path.as_str()) {
            Some(Some(size)) if *size == file.length => (),
            Some(Some(_)) => return Err(()),
            None if model.files_complete => return Err(()),
            _ => complete = false,
        }
    }
    Ok(complete)
}
fn form_error(s: &str) -> Redirect {
    Redirect::to("/submit").with("error", s)
}

pub async fn submit(req: Request) -> laravel::Result<Redirect> {
    limited(&req, "submit", 4).await?;
    let form: Submission = req.validate().await?;
    if !checked(&form.license_confirmed) || !checked(&form.seed_confirmed) {
        return Ok(form_error("Confirm redistribution rights and initial seeding."));
    }
    let Some(upload) = form.torrent else {
        return Ok(form_error(
            "Add the matching .torrent metadata file. This index does not fetch metadata from peers.",
        ));
    };
    if upload.size() > bt::MAX_METAINFO_BYTES as u64 {
        return Err(laravel::abort(413));
    }
    let bytes = upload.bytes().await.map_err(fail)?;
    let meta = match bt::parse_metainfo(&bytes) {
        Ok(m) => m,
        Err(_) => return Ok(form_error("This torrent metadata is invalid or unsupported.")),
    };
    if let Some(magnet) = form.magnet.as_deref().filter(|s| !s.is_empty())
        && !bt::parse_magnet(magnet).is_ok_and(|h| meta.hashes.matches_claim(&h))
    {
        return Ok(form_error("The magnet and .torrent do not match."));
    }
    let allowed_source = url::Url::parse(&form.source_url).ok().filter(|u| {
        u.scheme() == "https"
            && matches!(
                u.host_str(),
                Some("huggingface.co" | "modelscope.cn" | "www.modelscope.cn" | "github.com")
            )
    });
    let Some(source) = allowed_source else {
        return Ok(form_error("Use an official upstream repository URL."));
    };
    if source.host_str() != Some("github.com") && !immutable_revision(&form.revision) {
        return Ok(form_error("Use the full, exact 40-character upstream commit hash."));
    }
    challenge(form.token.as_deref().unwrap_or_default(), "submit").await?;
    let model = match tokio::time::timeout(
        Duration::from_secs(25),
        ProviderClient::new()
            .map_err(fail)?
            .revision(&form.source_url, &form.revision),
    )
    .await
    {
        Ok(Ok(m)) => m,
        _ => {
            return Ok(form_error(
                "The exact upstream revision could not be verified. Check the repository and revision and try again.",
            ));
        }
    };
    if !model.license.as_deref().is_some_and(catalog::redistributable) {
        return Ok(form_error(
            "This revision does not declare a supported redistribution license.",
        ));
    }
    let matched = match validate_match(&meta, &model) {
        Ok(v) => v,
        Err(()) => {
            return Ok(form_error(
                "A torrent file name or size conflicts with upstream metadata.",
            ));
        }
    };
    let mut tx = catalog::pool().map_err(fail)?.begin().await.map_err(fail)?;
    let (model_id, revision) = catalog::upsert(&mut tx, &model).await.map_err(fail)?;
    let Some(revision_id) = revision else {
        return Ok(form_error("No immutable upstream revision was available."));
    };
    let n=sqlx::query("INSERT INTO torrent_submissions(model_id,revision_id,v1,v2,name,magnet,metainfo,file_count,total_bytes,source_url,license,metadata_matched) VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) ON CONFLICT DO NOTHING")
        .bind(model_id).bind(revision_id).bind(&meta.hashes.v1).bind(&meta.hashes.v2)
        .bind(meta.name.chars().take(255).collect::<String>()).bind(meta.hashes.magnet_uri()).bind(meta.sanitized_bytes)
        .bind(meta.files.len() as i32).bind(i64::try_from(meta.total_bytes).map_err(|_|laravel::abort(422))?)
        .bind(model.upstream_url).bind(model.license).bind(matched).execute(&mut *tx).await.map_err(fail)?.rows_affected();
    if n == 0 {
        return Ok(form_error("This torrent has already been submitted."));
    }
    tx.commit().await.map_err(fail)?;
    Ok(Redirect::to("/submit").with("notice", "Submission received for moderation."))
}

#[laravel::input]
#[validate(anyone)]
pub struct Report {
    #[validate(required, max_length(30))]
    torrent_id: String,
    #[validate(required, min_length(4), max_length(2000))]
    reason: String,
    #[serde(rename = "cf-turnstile-response", default)]
    token: Option<String>,
}
pub async fn report(req: Request) -> laravel::Result<Redirect> {
    limited(&req, "report", 5).await?;
    let form: Report = req.validate().await?;
    challenge(form.token.as_deref().unwrap_or_default(), "report").await?;
    let id = form
        .torrent_id
        .parse::<i64>()
        .ok()
        .filter(|v| *v > 0)
        .ok_or_else(|| laravel::abort(422))?;
    let result=sqlx::query("INSERT INTO torrent_reports (torrent_id,reason) SELECT id,$1 FROM torrent_submissions WHERE id=$2 AND state='approved'")
        .bind(form.reason).bind(id).execute(catalog::pool().map_err(fail)?).await.map_err(fail)?;
    if result.rows_affected() == 0 {
        return Err(laravel::abort(404));
    }
    Ok(Redirect::to("/report").with("notice", "Report received."))
}
pub async fn download(Params(file): Params<String>, req: Request) -> laravel::Result<Response> {
    limited(&req, "torrent", 30).await?;
    let id = file
        .strip_suffix(".torrent")
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|v| *v > 0)
        .ok_or_else(|| laravel::abort(404))?;
    let meta =
        sqlx::query_scalar::<_, Vec<u8>>("SELECT metainfo FROM torrent_submissions WHERE id=$1 AND state='approved'")
            .bind(id)
            .fetch_optional(catalog::pool().map_err(fail)?)
            .await
            .map_err(fail)?
            .ok_or_else(|| laravel::abort(404))?;
    let headers = [
        (laravel::http::header::CONTENT_TYPE, "application/x-bittorrent"),
        (
            laravel::http::header::CONTENT_DISPOSITION,
            "attachment; filename=metadata.torrent",
        ),
        (laravel::http::header::CACHE_CONTROL, "no-store"),
    ];
    Ok((headers, meta).into_response())
}
