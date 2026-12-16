use crate::catalog;
use laravel::{
    head::{self, Head, Robots},
    inertia::{self, Page},
    prelude::*,
};
use model_index_search::{self as search, ModelHit, SearchParams, Sort};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

pub fn fail(error: impl std::fmt::Display) -> laravel::Error {
    tracing::warn!(class=%error,"internal operation failed");
    laravel::abort(503)
}
fn search_error(error: search::SearchError) -> laravel::Error {
    match error {
        search::SearchError::Invalid(_) => laravel::abort(422),
        _ => fail(error),
    }
}
fn public_link(value: &str, github_only: bool) -> Option<String> {
    let u = url::Url::parse(value.trim()).ok()?;
    if u.scheme() != "https" || !u.has_host() || !u.username().is_empty() || u.password().is_some() {
        return None;
    }
    if github_only && (u.host_str() != Some("github.com") || u.path().trim_matches('/').split('/').count() < 2) {
        return None;
    }
    Some(u.into())
}

fn public_links() -> Value {
    let mut result = serde_json::Map::new();
    for (prop, env_name) in [
        ("donate", "DONATE_URL"),
        ("sponsor", "SPONSOR_URL"),
        ("github", "GITHUB_URL"),
    ] {
        if let Ok(raw) = std::env::var(env_name)
            && let Some(link) = public_link(&raw, prop == "github")
        {
            result.insert(prop.to_owned(), json!(link));
        }
    }
    Value::Object(result)
}

pub fn page(view: &str, title: &str, mut data: Value) -> Page {
    let head = Head::new().title(title).canonical();
    let head = if matches!(view, "search" | "admin" | "login" | "submit" | "report") {
        head.robots([Robots::NoIndex, Robots::Follow])
    } else {
        head
    };
    head::merge(head);
    data["view"] = json!(view);
    data["publicLinks"] = public_links();
    inertia::render("index", data)
}

pub async fn limited(req: &Request, domain: &str, max: i32) -> laravel::Result<()> {
    let salt = std::env::var("APP_KEY").unwrap_or_default();
    let key = format!("{:x}", Sha256::digest(format!("{salt}:{domain}:{}", req.ip())));
    let count:i32=sqlx::query_scalar("INSERT INTO rate_buckets(bucket,minute_bucket,count) VALUES($1,floor(extract(epoch FROM now())/60)::bigint,1) ON CONFLICT(bucket,minute_bucket) DO UPDATE SET count=rate_buckets.count+1 WHERE rate_buckets.count<$2 RETURNING count")
        .bind(key).bind(max).fetch_optional(catalog::pool().map_err(fail)?).await.map_err(fail)?.unwrap_or(max+1);
    if count > max {
        return Err(laravel::abort(429));
    }
    Ok(())
}

fn params<T: serde::de::DeserializeOwned>(req: &Request) -> laravel::Result<T> {
    let raw = req.uri().query().unwrap_or_default();
    if raw.len() > 4096 {
        return Err(laravel::abort(414));
    }
    let safe = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(url::form_urlencoded::parse(raw.as_bytes()).filter(|(_, v)| !v.trim().is_empty()))
        .finish();
    serde_urlencoded::from_str(&safe).map_err(|_| laravel::abort(422))
}
type Cached = VecDeque<(Instant, String, Value)>;
static SEARCH_CACHE: OnceLock<Mutex<Cached>> = OnceLock::new();
fn cached_results(key: &str) -> Option<Value> {
    let cache = SEARCH_CACHE.get_or_init(|| Mutex::new(VecDeque::with_capacity(64)));
    let mut entries = cache.lock().ok()?;
    while entries
        .front()
        .is_some_and(|(at, _, _)| at.elapsed() > Duration::from_secs(12))
    {
        entries.pop_front();
    }
    entries
        .iter()
        .rev()
        .find(|(_, k, _)| k == key)
        .map(|(_, _, value)| value.clone())
}
fn cache_result(key: String, value: &Value) {
    let cache = SEARCH_CACHE.get_or_init(|| Mutex::new(VecDeque::with_capacity(64)));
    if let Ok(mut entries) = cache.lock() {
        if entries.len() >= 64 {
            entries.pop_front();
        }
        entries.push_back((Instant::now(), key, value.clone()));
    }
}
fn model_value(m: &ModelHit) -> Value {
    let mut v = serde_json::to_value(m).unwrap_or_default();
    v["id"] = json!(m.id.to_string());
    v["href"] = json!(format!("/models/{}", m.id));
    v["downloads"] = json!(m.popularity);
    v["parameter_count"] = json!(m.parameters);
    v["task"] = json!(m.tasks.first());
    v
}
/// Totals shown beneath the trending section on the landing page.
async fn landing_stats() -> laravel::Result<Value> {
    sqlx::query_scalar(
        "SELECT jsonb_build_object(
            'models',(SELECT count(*) FROM model_catalog WHERE available),
            'torrents',(SELECT count(*) FROM torrent_submissions WHERE state='approved'))",
    )
    .fetch_one(catalog::pool().map_err(fail)?)
    .await
    .map_err(fail)
}

async fn search_page(view: &str, params: SearchParams, publisher: Option<String>) -> laravel::Result<Page> {
    let (results, stats) = tokio::try_join!(
        async {
            search::search(catalog::pool().map_err(fail)?, &params)
                .await
                .map_err(search_error)
        },
        async {
            if view == "home" {
                landing_stats().await
            } else {
                Ok(Value::Null)
            }
        },
    )?;
    let mut filters = serde_json::Map::new();
    if let Value::Object(obj) = serde_json::to_value(&params).unwrap_or_default() {
        for (key, v) in obj {
            if !v.is_null() && !matches!(key.as_str(), "q" | "cursor" | "limit") {
                filters.insert(
                    key,
                    Value::String(v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string())),
                );
            }
        }
    }
    let title = match view {
        "search" => "Search models",
        "publisher" => publisher.as_deref().unwrap_or("Publisher"),
        "trending" => "Trending models",
        "recent" => "Recently published",
        "home" => "Open model search",
        _ => "Model search",
    };
    let mut data = json!({"models":results.results.iter().map(model_value).collect::<Vec<_>>(),"query":params.q,"filters":filters,"next":results.next_cursor,"matchesLimited":results.matches_limited,"publisher":publisher});
    if !stats.is_null() {
        data["stats"] = stats;
    }
    Ok(page(view, title, data))
}
pub async fn home() -> laravel::Result<Page> {
    search_page(
        "home",
        SearchParams {
            limit: Some(8),
            sort: Sort::Popularity,
            ..Default::default()
        },
        None,
    )
    .await
}
pub async fn browse(req: Request) -> laravel::Result<Page> {
    limited(&req, "browse", 120).await?;
    search_page("search", params(&req)?, None).await
}
pub async fn trending(req: Request) -> laravel::Result<Page> {
    let mut p: SearchParams = params(&req)?;
    p.sort = Sort::Popularity;
    search_page("trending", p, None).await
}
pub async fn recent(req: Request) -> laravel::Result<Page> {
    let mut p: SearchParams = params(&req)?;
    p.sort = Sort::Published;
    search_page("recent", p, None).await
}
pub async fn publisher(Params(name): Params<String>, req: Request) -> laravel::Result<Page> {
    let mut p: SearchParams = params(&req)?;
    p.publisher = Some(name.clone());
    search_page("publisher", p, Some(name)).await
}
pub async fn about() -> Page {
    page("about", "About", json!({}))
}
const DOCS_GUIDES: [(&str, &str); 5] = [
    ("index-usage", "Using the index"),
    ("submission", "Submitting a torrent"),
    ("torrent-preparation", "Preparing a torrent"),
    ("verification", "Verifying downloads"),
    ("api", "Public API"),
];

pub async fn docs() -> Page {
    page("docs", "Documentation", json!({}))
}
pub async fn docs_guide(Params(guide): Params<String>) -> laravel::Result<Page> {
    let (_, title) = DOCS_GUIDES
        .iter()
        .find(|(slug, _)| *slug == guide)
        .ok_or_else(|| laravel::abort(404))?;
    Ok(page("docs", title, json!({"docsGuide": guide})))
}
pub async fn privacy() -> Page {
    page("privacy", "Privacy", json!({}))
}
pub async fn terms() -> Page {
    page("terms", "Terms", json!({}))
}

async fn detail(id: i64) -> laravel::Result<Value> {
    if id < 1 {
        return Err(laravel::abort(404));
    }
    let pg = catalog::pool().map_err(fail)?;
    let key = sqlx::query_scalar::<_, String>("SELECT canonical_key FROM model_catalog WHERE id=$1 AND available")
        .bind(id)
        .fetch_optional(pg)
        .await
        .map_err(fail)?
        .ok_or_else(|| laravel::abort(404))?;
    let d = search::model_detail(pg, &key)
        .await
        .map_err(search_error)?
        .ok_or_else(|| laravel::abort(404))?;
    let torrents = public_torrents(id, None, 30).await?;
    let mut v = model_value(&d.model);
    v["sources"]=json!(d.sources.iter().map(|s|json!({"label":s.provider,"provider":s.provider,"name":s.external_id,"url":s.repository_url,"revision":s.latest_revision})).collect::<Vec<_>>());
    v["provider"] = json!(d.sources.first().map(|s| &s.provider));
    v["upstream_url"] = json!(d.sources.first().map(|s| &s.repository_url));
    v["revision"] = json!(d.revisions.first().map(|r| &r.revision));
    v["revisions"] = json!(
        d.revisions
            .iter()
            .map(|r| json!({"id":r.revision,"revision_id":r.id,"provider":r.provider}))
            .collect::<Vec<_>>()
    );
    v["torrents"] = json!(torrents);
    v["variants"] = json!(variants(id, None, 12).await?);
    if let Some(rev) = d.revisions.first() {
        let (files, card) = tokio::try_join!(
            search::files(pg, id, rev.id, None, 100),
            search::model_card(pg, id, rev.id)
        )
        .map_err(search_error)?;
        v["model_card_text"] = json!(card);
        let estimate = files
            .iter()
            .filter(|f| f.format.as_deref() == Some("gguf") && !f.path.contains("-of-"))
            .filter_map(|f| f.size_bytes)
            .min();
        v["estimated_vram_bytes"] = json!(estimate);
        v["files"]=json!(files.iter().map(|f|json!({"name":f.path,"path":f.path,"bytes":f.size_bytes,"size_bytes":f.size_bytes,
            "format":f.format,"quantization":f.quantization,"sha256":f.sha256,"checksum":f.sha256,"url":f.download_url,"download_url":f.download_url})).collect::<Vec<_>>());
    }
    Ok(v)
}
pub async fn model(Params(id): Params<i64>) -> laravel::Result<Page> {
    let data = detail(id).await?;
    let title = data["name"].as_str().unwrap_or("Model");
    let desc = data["description"]
        .as_str()
        .unwrap_or_default()
        .chars()
        .take(155)
        .collect::<String>();
    let rendered = page("model", title, json!({"model":data.clone()}));
    head::merge(Head::new().description(desc));
    Ok(rendered)
}

async fn public_torrents(id: i64, after: Option<i64>, limit: i64) -> laravel::Result<Vec<Value>> {
    let pg = catalog::pool().map_err(fail)?;
    sqlx::query_scalar("SELECT jsonb_build_object('id',id::text,'name',name,'magnet',magnet,'metadata_url','/torrents/'||id||'.torrent','state',CASE WHEN metadata_matched THEN 'metadata-validated' ELSE 'approved' END,'bytes',total_bytes,'seeders',CASE WHEN sampled_at>now()-interval '1 day' THEN seeders ELSE NULL END,'leechers',CASE WHEN sampled_at>now()-interval '1 day' THEN leechers ELSE NULL END) FROM torrent_submissions WHERE model_id=$1 AND state='approved' AND id>coalesce($2,0) ORDER BY id LIMIT $3")
        .bind(id).bind(after).bind(limit).fetch_all(pg).await.map_err(fail)
}

pub async fn health() -> laravel::Result<Json<Value>> {
    let ready: bool = sqlx::query_scalar("SELECT to_regclass('model_catalog') IS NOT NULL")
        .fetch_one(catalog::pool().map_err(fail)?)
        .await
        .map_err(fail)?;
    if !ready {
        return Err(laravel::abort(503));
    }
    Ok(Json(json!({"status":"ready"})))
}
pub async fn api_search(req: Request) -> laravel::Result<Json<Value>> {
    let p = params(&req)?;
    api_search_inner(&req, p).await
}
async fn api_search_inner(req: &Request, p: SearchParams) -> laravel::Result<Json<Value>> {
    limited(req, "read", 120).await?;
    let cache_key = if p.cursor.is_none() && p.q.len() <= 80 && p.limit.unwrap_or(24) <= 24 {
        serde_json::to_string(&p).ok().filter(|k| k.len() <= 1024)
    } else {
        None
    };
    if let Some(value) = cache_key.as_deref().and_then(cached_results) {
        return Ok(Json(value));
    }
    let results = search::search(catalog::pool().map_err(fail)?, &p)
        .await
        .map_err(search_error)?;
    let value = json!({"results":results.results.iter().map(model_value).collect::<Vec<_>>(),"next_cursor":results.next_cursor,"matches_limited":results.matches_limited});
    if let Some(key) = cache_key {
        cache_result(key, &value);
    }
    Ok(Json(value))
}
pub async fn api_model(Params(id): Params<i64>, req: Request) -> laravel::Result<Json<Value>> {
    limited(&req, "read", 120).await?;
    Ok(Json(detail(id).await?))
}
#[derive(Deserialize, Default)]
pub struct PageParams {
    pub cursor: Option<i64>,
    pub limit: Option<u8>,
    pub q: Option<String>,
}
pub async fn api_revisions(Params(id): Params<i64>, req: Request) -> laravel::Result<Json<Value>> {
    let p: PageParams = params(&req)?;
    limited(&req, "read", 120).await?;
    let limit = p.limit.unwrap_or(24).clamp(1, 59);
    let mut rows = search::revisions(catalog::pool().map_err(fail)?, id, p.cursor, limit + 1)
        .await
        .map_err(search_error)?;
    let more = rows.len() > limit as usize;
    rows.truncate(limit as usize);
    Ok(Json(
        json!({"results":rows,"next_cursor":more.then(||rows.last().map(|r|r.id)).flatten()}),
    ))
}
async fn variants(id: i64, after: Option<i64>, limit: i64) -> laravel::Result<Vec<Value>> {
    sqlx::query_scalar(
        "SELECT jsonb_build_object('id',m.id::text,'href','/models/'||m.id,'name',m.name,'publisher',m.publisher,'description',m.description,'license',m.license,'size_bytes',m.size_bytes,'formats',m.formats,'quantizations',m.quantizations)
        FROM model_catalog m JOIN (SELECT DISTINCT s.model_id FROM model_sources base JOIN model_sources s ON s.provider=base.provider
        AND lower(s.metadata->>'base_model')=lower(base.external_id) AND s.metadata ? 'base_model' AND s.available
        WHERE base.model_id=$1 AND base.available AND s.model_id<>$1 AND s.model_id>coalesce($2,0) ORDER BY s.model_id LIMIT $3) v ON v.model_id=m.id WHERE m.available ORDER BY m.id")
        .bind(id).bind(after).bind(limit).fetch_all(catalog::pool().map_err(fail)?).await.map_err(fail)
}

pub async fn api_variants(Params(id): Params<i64>, req: Request) -> laravel::Result<Json<Value>> {
    let p: PageParams = params(&req)?;
    limited(&req, "read", 120).await?;
    let limit = p.limit.unwrap_or(24).clamp(1, 59) as i64;
    let mut rows = variants(id, p.cursor, limit + 1).await?;
    let more = rows.len() > limit as usize;
    rows.truncate(limit as usize);
    Ok(Json(
        json!({"results":rows,"next_cursor":more.then(||rows.last().and_then(|v|v["id"].as_str())).flatten()}),
    ))
}

pub async fn api_files(Params((id, revision)): Params<(i64, i64)>, req: Request) -> laravel::Result<Json<Value>> {
    let p: PageParams = params(&req)?;
    limited(&req, "read", 120).await?;
    let limit = p.limit.unwrap_or(24).clamp(1, 90);
    let mut rows = search::files(catalog::pool().map_err(fail)?, id, revision, p.cursor, limit + 1)
        .await
        .map_err(search_error)?;
    let more = rows.len() > limit as usize;
    rows.truncate(limit as usize);
    Ok(Json(
        json!({"results":rows,"next_cursor":more.then(||rows.last().map(|v|v.id)).flatten()}),
    ))
}
pub async fn api_torrents(Params(id): Params<i64>, req: Request) -> laravel::Result<Json<Value>> {
    let p: PageParams = params(&req)?;
    limited(&req, "read", 120).await?;
    let limit = p.limit.unwrap_or(24).clamp(1, 59) as i64;
    let mut rows = public_torrents(id, p.cursor, limit + 1).await?;
    let more = rows.len() > limit as usize;
    rows.truncate(limit as usize);
    Ok(Json(
        json!({"results":rows,"next_cursor":more.then(||rows.last().and_then(|v|v["id"].as_str())).flatten()}),
    ))
}
pub async fn api_autocomplete(req: Request) -> laravel::Result<Json<Value>> {
    let p: PageParams = params(&req)?;
    limited(&req, "read", 120).await?;
    let rows = search::autocomplete(
        catalog::pool().map_err(fail)?,
        p.q.as_deref().unwrap_or_default(),
        p.limit.unwrap_or(8).clamp(1, 12),
    )
    .await
    .map_err(search_error)?;
    Ok(Json(json!({"results":rows})))
}
pub async fn api_publishers(req: Request) -> laravel::Result<Json<Value>> {
    let p: PageParams = params(&req)?;
    limited(&req, "read", 120).await?;
    let rows = search::publishers(
        catalog::pool().map_err(fail)?,
        p.q.as_deref().unwrap_or_default(),
        p.limit.unwrap_or(12).clamp(1, 20),
    )
    .await
    .map_err(search_error)?;
    Ok(Json(json!({"results":rows})))
}
pub async fn api_trending(req: Request) -> laravel::Result<Json<Value>> {
    let mut p: SearchParams = params(&req)?;
    p.sort = Sort::Popularity;
    api_search_inner(&req, p).await
}
pub async fn api_recent(req: Request) -> laravel::Result<Json<Value>> {
    let mut p: SearchParams = params(&req)?;
    p.sort = Sort::Published;
    api_search_inner(&req, p).await
}
pub async fn api_providers() -> Json<Value> {
    Json(
        json!({"results":[{"id":"hugging-face","name":"Hugging Face"},{"id":"model-scope","name":"ModelScope"},{"id":"github","name":"GitHub"}]}),
    )
}

const SITEMAP_CHUNK: i64 = 10_000;
fn origin() -> String {
    std::env::var("APP_URL")
        .ok()
        .and_then(|s| url::Url::parse(&s).ok())
        .filter(|u| matches!(u.scheme(), "https" | "http") && u.has_host())
        .map(|u| u.origin().ascii_serialization())
        .unwrap_or_else(|| "http://localhost:8000".into())
}
pub async fn robots() -> String {
    format!(
        "User-agent: *\nAllow: /\nDisallow: /admin\nDisallow: /api/\nSitemap: {}/sitemap.xml\n",
        origin()
    )
}
pub async fn sitemap() -> laravel::Result<Response> {
    let pg = catalog::pool().map_err(fail)?;
    let last: i64 = sqlx::query_scalar("SELECT coalesce(max(id),0) FROM model_catalog")
        .fetch_one(pg)
        .await
        .map_err(fail)?;
    let o = origin();
    let idx = (0..=(last / SITEMAP_CHUNK))
        .take(49_999)
        .map(|n| format!("<sitemap><loc>{o}/sitemaps/{n}.xml</loc></sitemap>"))
        .collect::<String>();
    Ok(([(laravel::http::header::CONTENT_TYPE,"application/xml; charset=utf-8")],format!(r#"<?xml version="1.0" encoding="UTF-8"?><sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">{idx}</sitemapindex>"#)).into_response())
}
pub async fn sitemap_page(Params(file): Params<String>) -> laravel::Result<Response> {
    let i = file
        .strip_suffix(".xml")
        .and_then(|n| n.parse::<i64>().ok())
        .filter(|n| (0..49_999).contains(n))
        .ok_or_else(|| laravel::abort(404))?;
    let lo = i * SITEMAP_CHUNK;
    let pg = catalog::pool().map_err(fail)?;
    let models: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM model_catalog WHERE available AND id>$1 AND id<=$2 ORDER BY id")
            .bind(lo)
            .bind(lo + SITEMAP_CHUNK)
            .fetch_all(pg)
            .await
            .map_err(fail)?;
    let o = origin();
    let mut items = if i == 0 {
        ["", "/about", "/docs", "/trending", "/recent"]
            .iter()
            .map(|p| format!("<url><loc>{o}{p}</loc></url>"))
            .collect()
    } else {
        String::new()
    };
    if i == 0 {
        for (guide, _) in DOCS_GUIDES {
            items.push_str(&format!("<url><loc>{o}/docs/{guide}</loc></url>"));
        }
    }
    for id in models {
        items.push_str(&format!("<url><loc>{o}/models/{id}</loc></url>"));
    }
    Ok(([(laravel::http::header::CONTENT_TYPE,"application/xml; charset=utf-8")],format!(r#"<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">{items}</urlset>"#)).into_response())
}

#[cfg(test)]
mod public_link_tests {
    use super::public_link;

    #[test]
    fn rejects_unsafe_links_and_unrelated_github_destinations() {
        assert!(public_link("https://opencollective.com/example", false).is_some());
        assert!(public_link("https://github.com/example/project", true).is_some());
        assert!(public_link("https://github.com/example", true).is_none());
        assert!(public_link("https://github.com.invalid/example/project", true).is_none());
        assert!(public_link("https://user:pass@example.org", false).is_none());
        assert!(public_link("http://example.org", false).is_none());
        assert!(public_link("javascript:alert(1)", false).is_none());
    }
}
