//! Metadata adapters with fixed TLS destinations. Never follows download URLs.
use chrono::{DateTime, Utc};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};
use reqwest::{Client, Response, StatusCode, header};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fmt, time::Duration};
use url::Url;

const HF: &str = "huggingface.co";
const MS: &str = "modelscope.cn";
const GH: &str = "github.com";
const GH_API: &str = "api.github.com";
const MAX_BYTES: usize = 4 * 1024 * 1024;
const MS_PAGE: u64 = 50;
const MS_CAP: u64 = 3000;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Provider {
    HuggingFace,
    ModelScope,
    Github,
}

impl Provider {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::HuggingFace => "hugging-face",
            Self::ModelScope => "model-scope",
            Self::Github => "github",
        }
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct File {
    pub path: String,
    pub size_bytes: Option<u64>,
    pub sha256: Option<String>,
    pub download_url: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Model {
    pub provider: Provider,
    pub id: String,
    pub publisher: String,
    pub name: String,
    pub upstream_url: String,
    pub revision: Option<String>,
    pub description: Option<String>,
    /// Plain text only. Do not reparse it as HTML or Markdown.
    pub model_card_text: Option<String>,
    pub license: Option<String>,
    pub architecture: Option<String>,
    pub parameter_count: Option<u64>,
    pub size_bytes: Option<u64>,
    pub downloads: Option<u64>,
    pub tasks: Vec<String>,
    pub tags: Vec<String>,
    pub published_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub files: Vec<File>,
    pub files_complete: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Page {
    pub models: Vec<Model>,
    pub next_cursor: Option<String>,
    /// True when the service caps/limits this listing. Absence is not a deletion signal.
    pub incomplete: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unsupported repository, revision, cursor, or URL")]
    Invalid,
    #[error("repository or revision is unavailable")]
    Unavailable,
    #[error("upstream rate limit; wait at least {seconds} seconds")]
    RateLimited { seconds: u64 },
    #[error("upstream response exceeds size or pagination limits")]
    Limit,
    #[error("upstream returned unexpected metadata")]
    Shape,
    #[error("upstream HTTP status {0}")]
    Status(u16),
    #[error("metadata HTTP transport error")]
    Transport,
}

impl Error {
    pub fn transient(&self) -> bool {
        matches!(
            self,
            Self::Transport | Self::RateLimited { .. } | Self::Status(500..=599)
        )
    }
}

#[derive(Clone)]
pub struct ProviderClient(Client);

fn text(v: &Value, key: &str, max: usize) -> Option<String> {
    let s = v.get(key)?.as_str()?.trim();
    if s.is_empty() {
        return None;
    }
    Some(
        s.chars()
            .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
            .take(max)
            .collect(),
    )
}
fn date(v: &Value, key: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(v.get(key)?.as_str()?)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}
fn list(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= 150 && !s.chars().any(char::is_control))
        .take(128)
        .map(str::to_owned)
        .collect()
}
fn decimal(v: &Value, key: &str) -> Option<u64> {
    v.get(key)?.as_u64()
}

fn word(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && !matches!(s, "." | "..")
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

fn split_id(s: &str) -> Result<(&str, &str), Error> {
    let (a, b) = s.split_once('/').ok_or(Error::Invalid)?;
    if word(a) && word(b) {
        Ok((a, b))
    } else {
        Err(Error::Invalid)
    }
}

fn commit(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn filename(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 1024
        && !s.contains('\\')
        && s.split('/').all(|part| {
            !part.is_empty() && !matches!(part, "." | "..") && !part.chars().any(char::is_control)
        })
}

fn endpoint(host: &str, segments: &[&str]) -> Url {
    let mut result = Url::parse(&format!("https://{host}/")).expect("fixed valid domain");
    result
        .path_segments_mut()
        .expect("fixed hierarchical URL")
        .pop_if_empty()
        .extend(segments);
    result
}

fn trusted(u: &Url, hostname: &str) -> bool {
    u.scheme() == "https"
        && u.host_str() == Some(hostname)
        && u.port().is_none()
        && u.username().is_empty()
        && u.password().is_none()
        && u.fragment().is_none()
}

/// Parse browser repository URLs, not API URLs or arbitrary URLs. Does not perform I/O.
pub fn repository_from_url(raw: &str) -> Result<(Provider, String), Error> {
    if raw.len() > 512
        || raw.contains('%')
        || raw.contains('\\')
        || raw.chars().any(char::is_whitespace)
    {
        return Err(Error::Invalid);
    }
    let u = Url::parse(raw).map_err(|_| Error::Invalid)?;
    let (p, host) = match u.host_str() {
        Some(HF) => (Provider::HuggingFace, HF),
        Some(MS) => (Provider::ModelScope, MS),
        Some(GH) => (Provider::Github, GH),
        _ => return Err(Error::Invalid),
    };
    if !trusted(&u, host) || u.query().is_some() {
        return Err(Error::Invalid);
    }
    let path = u.path().trim_start_matches('/').trim_end_matches('/');
    let id = if p == Provider::ModelScope {
        path.strip_prefix("models/").ok_or(Error::Invalid)?
    } else {
        path
    };
    split_id(id)?;
    // A normalized alias (including dot segments) must not select a different model.
    let c = match p {
        Provider::ModelScope => format!("https://{host}/models/{id}"),
        _ => format!("https://{host}/{id}"),
    };
    if raw.trim_end_matches('/') != c {
        return Err(Error::Invalid);
    }
    Ok((p, id.to_owned()))
}

fn plain_markdown(source: &str) -> Option<String> {
    let mut out = String::new();
    // Render semantic text only: links/images aren't fetched; raw HTML is discarded.
    for e in Parser::new(source.get(..source.floor_char_boundary(source.len().min(160_000)))?) {
        match e {
            Event::Text(t) | Event::Code(t) => out.push_str(&t),
            Event::SoftBreak
            | Event::HardBreak
            | Event::End(TagEnd::Paragraph | TagEnd::Item | TagEnd::Heading(_)) => out.push('\n'),
            Event::Start(Tag::Item) => out.push_str("• "),
            _ => {}
        }
        if out.len() >= 64_000 {
            break;
        }
    }
    let s = out.trim();
    (!s.is_empty()).then(|| {
        s.get(..s.floor_char_boundary(s.len().min(64_000)))
            .unwrap_or_default()
            .to_owned()
    })
}

fn base(p: Provider, id: &str) -> Result<Model, Error> {
    let (owner, name) = split_id(id)?;
    let site = match p {
        Provider::HuggingFace => endpoint(HF, &[owner, name]),
        Provider::ModelScope => endpoint(MS, &["models", owner, name]),
        Provider::Github => endpoint(GH, &[owner, name]),
    };
    Ok(Model {
        provider: p,
        id: id.to_owned(),
        publisher: owner.to_owned(),
        name: name.to_owned(),
        upstream_url: site.into(),
        revision: None,
        description: None,
        model_card_text: None,
        license: None,
        architecture: None,
        parameter_count: None,
        size_bytes: None,
        downloads: None,
        tasks: vec![],
        tags: vec![],
        published_at: None,
        updated_at: None,
        files: vec![],
        files_complete: false,
    })
}

fn hf_model(v: &Value) -> Result<Model, Error> {
    let id = v
        .get("id")
        .or_else(|| v.get("modelId"))
        .and_then(Value::as_str)
        .ok_or(Error::Shape)?;
    let mut m = base(Provider::HuggingFace, id)?;
    m.revision = text(v, "sha", 40).filter(|x| commit(x));
    let card = &v["cardData"];
    m.description = text(card, "description", 1_500);
    m.license = text(card, "license", 120);
    m.architecture = list(&v["config"], "architectures").into_iter().next();
    m.parameter_count = decimal(&v["safetensors"], "total");
    m.downloads = decimal(v, "downloads");
    m.tasks = text(v, "pipeline_tag", 150).into_iter().collect();
    m.tags = list(v, "tags");
    if m.license.is_none() {
        m.license = m
            .tags
            .iter()
            .find_map(|s| s.strip_prefix("license:").map(str::to_owned));
    }
    m.published_at = date(v, "createdAt");
    m.updated_at = date(v, "lastModified");
    Ok(m)
}

fn visible_hf(v: &Value) -> bool {
    v.get("private").and_then(Value::as_bool) == Some(false)
        && !v.get("disabled").and_then(Value::as_bool).unwrap_or(false)
}

fn ms_model(v: &Value) -> Result<Model, Error> {
    let id = v.get("id").and_then(Value::as_str).ok_or(Error::Shape)?;
    let mut m = base(Provider::ModelScope, id)?;
    m.description = text(v, "description", 1500);
    m.model_card_text = v
        .get("readme")
        .and_then(Value::as_str)
        .and_then(plain_markdown);
    m.license = text(v, "license", 120);
    m.architecture = text(v, "base_model_architecture_type", 120);
    m.parameter_count = decimal(v, "params").filter(|n| *n > 0);
    m.size_bytes = decimal(v, "file_size").filter(|n| *n > 0);
    m.downloads = decimal(v, "downloads");
    m.tasks = list(v, "tasks");
    m.tags = list(v, "tags");
    if m.architecture.is_none() {
        m.architecture = m
            .tags
            .iter()
            .find_map(|s| s.strip_prefix("model_type:").map(str::to_owned));
    }
    m.published_at = date(v, "created_at");
    m.updated_at = date(v, "last_modified");
    Ok(m)
}

fn openapi(v: &Value) -> Result<&Value, Error> {
    if v["success"].as_bool() != Some(true) {
        return Err(Error::Shape);
    }
    v.get("data").ok_or(Error::Shape)
}

fn legacy_data(v: &Value) -> Result<&Value, Error> {
    if v["Success"].as_bool() == Some(false) {
        return Err(Error::Shape);
    }
    v.get("Data").ok_or(Error::Shape)
}

fn sha(s: &str) -> Option<String> {
    let s = s.strip_prefix("sha256:").unwrap_or(s);
    (s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| s.to_ascii_lowercase())
}

fn recognized_asset(s: &str) -> bool {
    const FORMATS: &[&str] = &[
        ".safetensors",
        ".gguf",
        ".ggml",
        ".onnx",
        ".pte",
        ".tflite",
        ".pb",
        ".pt",
        ".pth",
        ".bin",
        ".ckpt",
        ".npz",
        ".h5",
        ".mlmodel",
    ];
    let s = s.to_ascii_lowercase();
    FORMATS.iter().any(|suffix| s.ends_with(suffix))
}

fn release_model(
    id: &str,
    repo: &Value,
    release: &Value,
    files: Vec<File>,
) -> Result<Model, Error> {
    let mut m = base(Provider::Github, id)?;
    let tag = text(release, "tag_name", 150).ok_or(Error::Shape)?;
    let (owner, name) = split_id(id)?;
    m.upstream_url = endpoint(GH, &[owner, name, "releases", "tag", &tag]).into();
    m.revision = Some(tag);
    m.description = text(repo, "description", 1500);
    m.model_card_text = release
        .get("body")
        .and_then(Value::as_str)
        .and_then(plain_markdown);
    m.published_at = date(release, "published_at");
    m.updated_at = date(release, "updated_at");
    m.files = files;
    m.files_complete = true;
    // A license attached to the code repository does not establish a release-weight license.
    Ok(m)
}

fn next_link(headers: &header::HeaderMap) -> Result<Option<Url>, Error> {
    for h in headers.get_all(header::LINK) {
        let s = h.to_str().map_err(|_| Error::Shape)?;
        if s.len() > 8192 {
            return Err(Error::Limit);
        }
        for entry in s.split(',') {
            let Some((first, attributes)) = entry.trim().split_once('>') else {
                continue;
            };
            if !attributes
                .split(';')
                .map(str::trim)
                .any(|a| matches!(a, "rel=\"next\"" | "rel=next"))
            {
                continue;
            }
            let raw = first.strip_prefix('<').ok_or(Error::Shape)?;
            if raw.len() > 4096 {
                return Err(Error::Limit);
            }
            return Url::parse(raw).map(Some).map_err(|_| Error::Shape);
        }
    }
    Ok(None)
}

fn allowed_next(next: &Url, origin: &Url) -> bool {
    let Some(host) = origin.host_str() else {
        return false;
    };
    trusted(next, host) && next.path() == origin.path() && next.as_str().len() <= 4096
}

fn rate_limit(h: &header::HeaderMap) -> u64 {
    let retry = h
        .get(header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| {
            s.parse::<u64>().ok().or_else(|| {
                DateTime::parse_from_rfc2822(s)
                    .ok()
                    .map(|d| (d.timestamp() - Utc::now().timestamp()).max(1) as u64)
            })
        });
    let reset = h
        .get("x-ratelimit-reset")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<i64>().ok())
        .map(|epoch| epoch.saturating_sub(Utc::now().timestamp()).max(1) as u64);
    retry.or(reset).unwrap_or(60).clamp(1, 86_400)
}

impl ProviderClient {
    pub fn new() -> Result<Self, Error> {
        Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(18))
            .pool_idle_timeout(Duration::from_secs(45))
            .pool_max_idle_per_host(2)
            .user_agent("ModelIndex/0.1 (metadata-only)")
            .build()
            .map(Self)
            .map_err(|_| Error::Transport)
    }

    /// Pagination and remote rate-limit response are caller-controlled. On error, retain the checkpoint.
    async fn request(&self, url: &Url) -> Result<(Value, Option<Url>), Error> {
        let host = url.host_str().ok_or(Error::Invalid)?;
        if !matches!(host, HF | MS | GH_API) || !trusted(url, host) {
            return Err(Error::Invalid);
        }
        for attempt in 0..3 {
            let mut builder = self
                .0
                .get(url.clone())
                .header(header::ACCEPT, "application/json");
            if host == GH_API {
                builder = builder.header("x-github-api-version", "2022-11-28");
                if let Ok(token)=std::env::var("GITHUB_TOKEN") && !token.is_empty(){
                    builder=builder.bearer_auth(token);
                }
            }
            let result = match builder.send().await {
                Ok(r) => read_response(r).await,
                Err(_) => Err(Error::Transport),
            };
            if attempt < 2 && matches!(result, Err(Error::Transport | Error::Status(500..=599))) {
                tokio::time::sleep(Duration::from_millis(350 * (1 << attempt))).await;
            } else {
                return result;
            }
        }
        Err(Error::Transport)
    }

    /// Return one bounded catalog page. GitHub requires an explicit allowlisted owner/repo in `repo`.
    /// ModelScope uses `repo` as an optional owner partition. Cursor scope is one provider/partition.
    pub async fn page(
        &self,
        provider: Provider,
        cursor: Option<&str>,
        repo: Option<&str>,
    ) -> Result<Page, Error> {
        match provider {
            Provider::HuggingFace => self.hf_page(cursor).await,
            Provider::ModelScope => self.ms_page(cursor, repo).await,
            Provider::Github => self.github_page(cursor, repo.ok_or(Error::Invalid)?).await,
        }
    }

    async fn hf_page(&self, cursor: Option<&str>) -> Result<Page, Error> {
        let mut u = endpoint(HF, &["api", "models"]);
        if let Some(c) = cursor {
            if c.len() > 4096 {
                return Err(Error::Limit);
            }
            let next = Url::parse(c).map_err(|_| Error::Invalid)?;
            if !allowed_next(&next, &u) {
                return Err(Error::Invalid);
            }
            u = next;
        } else {
            u.query_pairs_mut()
                .append_pair("limit", "100")
                .append_pair("sort", "lastModified")
                .append_pair("direction", "-1")
                .append_pair("expand[]", "author")
                .append_pair("expand[]", "private")
                .append_pair("expand[]", "lastModified")
                .append_pair("expand[]", "createdAt")
                .append_pair("expand[]", "sha")
                .append_pair("expand[]", "downloads")
                .append_pair("expand[]", "pipeline_tag")
                .append_pair("expand[]", "tags");
        }
        let (json, next) = self.request(&u).await?;
        if next
            .as_ref()
            .is_some_and(|n| !allowed_next(n, &u) || n == &u)
        {
            return Err(Error::Shape);
        }
        let source = json.as_array().ok_or(Error::Shape)?;
        if source.len() > 100 {
            return Err(Error::Limit);
        }
        let models = source
            .iter()
            .filter(|v| visible_hf(v))
            .map(hf_model)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Page {
            models,
            next_cursor: next.map(Into::into),
            incomplete: false,
        })
    }

    async fn ms_page(&self, cursor: Option<&str>, owner: Option<&str>) -> Result<Page, Error> {
        let page = cursor
            .unwrap_or("1")
            .parse::<u64>()
            .map_err(|_| Error::Invalid)?;
        if page == 0 || page > MS_CAP / MS_PAGE || owner.is_some_and(|o| !word(o)) {
            return Err(Error::Invalid);
        }
        let mut u = endpoint(MS, &["openapi", "v1", "models"]);
        u.query_pairs_mut()
            .append_pair("page_number", &page.to_string())
            .append_pair("page_size", &MS_PAGE.to_string())
            .append_pair("sort", "last_modified");
        if let Some(o) = owner {
            u.query_pairs_mut().append_pair("owner", o);
        }
        let (json, _) = self.request(&u).await?;
        let d = openapi(&json)?;
        let rows = d["models"].as_array().ok_or(Error::Shape)?;
        if rows.len() as u64 > MS_PAGE || d["page_number"].as_u64() != Some(page) {
            return Err(Error::Shape);
        }
        let total = d["total_count"].as_u64().ok_or(Error::Shape)?;
        let end = page * MS_PAGE;
        let next_cursor =
            (!rows.is_empty() && end < MS_CAP.min(total)).then(|| (page + 1).to_string());
        let models = rows
            .iter()
            .filter(|v| v["private"].as_bool() == Some(false))
            .map(ms_model)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Page {
            models,
            next_cursor,
            incomplete: total > MS_CAP,
        })
    }

    async fn github_repo(&self, id: &str) -> Result<Value, Error> {
        let (owner, name) = split_id(id)?;
        let (v, _) = self
            .request(&endpoint(GH_API, &["repos", owner, name]))
            .await?;
        if v["private"].as_bool() != Some(false)
            || !v["full_name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(id))
        {
            return Err(Error::Unavailable);
        }
        Ok(v)
    }

    async fn github_assets(
        &self,
        id: &str,
        repo_id: u64,
        release_id: u64,
        tag: &str,
    ) -> Result<Vec<File>, Error> {
        let (owner, name) = split_id(id)?;
        let release_id = release_id.to_string();
        let repo_id = repo_id.to_string();
        let mut u = endpoint(
            GH_API,
            &["repositories", &repo_id, "releases", &release_id, "assets"],
        );
        u.query_pairs_mut().append_pair("per_page", "100");
        let mut out = Vec::new();
        for _ in 0..20 {
            let (v, next) = self.request(&u).await?;
            for a in v.as_array().ok_or(Error::Shape)? {
                if a["state"].as_str() != Some("uploaded") {
                    continue;
                }
                let Some(asset) = a["name"]
                    .as_str()
                    .filter(|p| filename(p) && !p.contains('/'))
                else {
                    continue;
                };
                let url = endpoint(GH, &[owner, name, "releases", "download", tag, asset]);
                out.push(File {
                    path: asset.to_owned(),
                    size_bytes: decimal(a, "size"),
                    sha256: a["digest"].as_str().and_then(sha),
                    download_url: Some(url.into()),
                });
            }
            if let Some(n) = next {
                if !allowed_next(&n, &u) || u == n {
                    return Err(Error::Shape);
                }
                u = n;
            } else {
                return Ok(out);
            }
        }
        Err(Error::Limit)
    }

    async fn github_page(&self, cursor: Option<&str>, id: &str) -> Result<Page, Error> {
        let repo = self.github_repo(id).await?;
        let canonical_id = repo["full_name"].as_str().ok_or(Error::Shape)?;
        let repo_id = decimal(&repo, "id").ok_or(Error::Shape)?;
        let repo_key = repo_id.to_string();
        let mut u = endpoint(GH_API, &["repositories", &repo_key, "releases"]);
        u.query_pairs_mut().append_pair("per_page", "8");
        if let Some(c) = cursor {
            if c.len() > 4096 {
                return Err(Error::Limit);
            }
            let n = Url::parse(c).map_err(|_| Error::Invalid)?;
            if !allowed_next(&n, &u) {
                return Err(Error::Invalid);
            }
            u = n;
        }
        let (v, next) = self.request(&u).await?;
        if next
            .as_ref()
            .is_some_and(|n| !allowed_next(n, &u) || n == &u)
        {
            return Err(Error::Shape);
        }
        let mut models = Vec::new();
        for release in v.as_array().ok_or(Error::Shape)? {
            if release["draft"].as_bool() != Some(false) {
                continue;
            }
            let tag = text(release, "tag_name", 150).ok_or(Error::Shape)?;
            let release_id = decimal(release, "id").ok_or(Error::Shape)?;
            let files = self
                .github_assets(canonical_id, repo_id, release_id, &tag)
                .await?;
            // No model-bearing asset recognized. Do not infer model content from archive names alone.
            if !files.iter().any(|f| recognized_asset(&f.path)) {
                continue;
            }
            models.push(release_model(canonical_id, &repo, release, files)?);
        }
        Ok(Page {
            models,
            next_cursor: next.map(Into::into),
            incomplete: false,
        })
    }

    /// Check an existing active repository. Only confirmed unavailable responses return false;
    /// transient or auth errors stay distinct. No global disappearance is inferred from a scan.
    pub async fn present(&self, provider: Provider, id: &str) -> Result<bool, Error> {
        let (owner, name) = split_id(id)?;
        let result = match provider {
            Provider::HuggingFace => self
                .request(&endpoint(HF, &["api", "models", owner, name]))
                .await
                .map(|(v, _)| visible_hf(&v)),
            Provider::ModelScope => match self
                .request(&endpoint(MS, &["openapi", "v1", "models", owner, name]))
                .await
            {
                Ok((v, _)) => Ok(openapi(&v)?["private"].as_bool() == Some(false)),
                Err(e) => Err(e),
            },
            Provider::Github => self.github_repo(id).await.map(|_| true),
        };
        match result {
            Err(Error::Unavailable) => Ok(false),
            x => x,
        }
    }

    /// Resolve an exact submission to public metadata, never retrieving a file payload.
    /// HF branch/tag input resolves to a commit; ModelScope accepts a 40-hex commit only.
    /// GitHub requires an exact tag, and only recognizes releases with model file extensions.
    pub async fn revision(&self, upstream: &str, revision: &str) -> Result<Model, Error> {
        let (p, id) = repository_from_url(upstream)?;
        let (owner, name) = split_id(&id)?;
        if revision.is_empty()
            || revision.len() > 150
            || revision.contains('\\')
            || revision.chars().any(char::is_control)
            || revision
                .split('/')
                .any(|s| s.is_empty() || matches!(s, "." | ".."))
        {
            return Err(Error::Invalid);
        }
        match p {
            Provider::HuggingFace => {
                let (v, _) = self
                    .request(&endpoint(
                        HF,
                        &["api", "models", owner, name, "revision", revision],
                    ))
                    .await?;
                if !visible_hf(&v) {
                    return Err(Error::Unavailable);
                }
                let mut m = hf_model(&v)?;
                if !m.id.eq_ignore_ascii_case(&id) {
                    return Err(Error::Shape);
                }
                let resolved = m.revision.clone().ok_or(Error::Shape)?;
                if commit(revision) && !revision.eq_ignore_ascii_case(&resolved) {
                    return Err(Error::Shape);
                }
                self.hf_files(owner, name, &resolved, &mut m).await?;
                if m.files.iter().any(|f|f.path=="README.md"&&f.sha256.is_none()&&f.size_bytes.is_some_and(|n|n<=131_072)){
                    m.model_card_text=self.hf_model_card(owner,name,&resolved).await;
                }
                Ok(m)
            }
            Provider::ModelScope => {
                if !commit(revision) {
                    return Err(Error::Invalid);
                }
                let (v, _) = self
                    .request(&endpoint(MS, &["openapi", "v1", "models", owner, name]))
                    .await?;
                let d = openapi(&v)?;
                if d["private"].as_bool() != Some(false) {
                    return Err(Error::Unavailable);
                }
                let mut m = ms_model(d)?;
                if !m.id.eq_ignore_ascii_case(&id) {
                    return Err(Error::Shape);
                }
                let mut u = endpoint(MS, &["api", "v1", "models", owner, name, "repo", "files"]);
                u.query_pairs_mut()
                    .append_pair("Revision", revision)
                    .append_pair("Recursive", "true");
                let (f, _) = self.request(&u).await?;
                let data = legacy_data(&f)?;
                let files = data
                    .as_array()
                    .or_else(|| data["Files"].as_array())
                    .or_else(|| data["files"].as_array())
                    .ok_or(Error::Shape)?;
                m.revision = Some(revision.to_ascii_lowercase());
                m.files = files
                    .iter()
                    .filter_map(|f| {
                        if !matches!(f["Type"].as_str(), Some("blob" | "file")) {
                            return None;
                        }
                        let path = f["Path"].as_str().filter(|p| filename(p))?;
                        let mut u = endpoint(MS, &["models", owner, name, "resolve", revision]);
                        u.path_segments_mut().ok()?.extend(path.split('/'));
                        Some(File {
                            path: path.to_owned(),
                            size_bytes: decimal(f, "Size"),
                            sha256: f["Sha256"].as_str().and_then(sha),
                            download_url: Some(u.into()),
                        })
                    })
                    .collect();
                // The SDK documents silent tree truncation; cannot claim complete at the server ceiling.
                m.files_complete = files.len() < 3000;
                Ok(m)
            }
            Provider::Github => {
                let repo = self.github_repo(&id).await?;
                let canonical_id = repo["full_name"].as_str().ok_or(Error::Shape)?;
                let (release, _) = self
                    .request(&endpoint(
                        GH_API,
                        &["repos", owner, name, "releases", "tags", revision],
                    ))
                    .await?;
                if release["draft"].as_bool() != Some(false)
                    || release["tag_name"].as_str() != Some(revision)
                {
                    return Err(Error::Unavailable);
                }
                let files = self
                    .github_assets(
                        canonical_id,
                        decimal(&repo, "id").ok_or(Error::Shape)?,
                        decimal(&release, "id").ok_or(Error::Shape)?,
                        revision,
                    )
                    .await?;
                if !files.iter().any(|f| recognized_asset(&f.path)) {
                    return Err(Error::Unavailable);
                }
                release_model(canonical_id, &repo, &release, files)
            }
        }
    }

    async fn hf_model_card(&self,owner:&str,name:&str,revision:&str)->Option<String>{
        let url=endpoint(HF,&[owner,name,"raw",revision,"README.md"]);
        let mut res=self.0.get(url).header(header::ACCEPT,"text/plain").send().await.ok()?;
        if !res.status().is_success(){return None;}
        let mut bytes=Vec::new();
        while let Some(chunk)=res.chunk().await.ok()?{
            if bytes.len()+chunk.len()>131_072{return None;}
            bytes.extend_from_slice(&chunk);
        }
        plain_markdown(std::str::from_utf8(&bytes).ok()?)
    }

    async fn hf_files(
        &self,
        owner: &str,
        name: &str,
        revision: &str,
        m: &mut Model,
    ) -> Result<(), Error> {
        let mut u = endpoint(HF, &["api", "models", owner, name, "tree", revision]);
        u.query_pairs_mut()
            .append_pair("recursive", "true")
            .append_pair("expand", "false");
        for _ in 0..20 {
            let (v, next) = self.request(&u).await?;
            for f in v.as_array().ok_or(Error::Shape)? {
                if f["type"].as_str() != Some("file") {
                    continue;
                }
                let Some(path) = f["path"].as_str().filter(|p| filename(p)) else {
                    continue;
                };
                let mut u = endpoint(HF, &[owner, name, "resolve", revision]);
                u.path_segments_mut()
                    .map_err(|_| Error::Shape)?
                    .extend(path.split('/'));
                m.files.push(File {
                    path: path.to_owned(),
                    size_bytes: decimal(f, "size"),
                    sha256: f["lfs"]["oid"].as_str().and_then(sha),
                    download_url: Some(u.into()),
                });
            }
            if let Some(n) = next {
                if !allowed_next(&n, &u) || u == n {
                    return Err(Error::Shape);
                }
                u = n;
            } else {
                m.files_complete = true;
                return Ok(());
            }
        }
        Ok(()) // explicit partial tree; never claim a full file-set association
    }
}

async fn read_response(mut resp: Response) -> Result<(Value, Option<Url>), Error> {
    let status = resp.status();
    let h = resp.headers();
    if status == StatusCode::TOO_MANY_REQUESTS
        || status == StatusCode::FORBIDDEN
            && (h.contains_key(header::RETRY_AFTER)
                || h.get("x-ratelimit-remaining")
                    .is_some_and(|v| v.as_bytes() == b"0"))
    {
        return Err(Error::RateLimited {
            seconds: rate_limit(h),
        });
    }
    if matches!(status, StatusCode::NOT_FOUND | StatusCode::GONE) {
        return Err(Error::Unavailable);
    }
    if !status.is_success() {
        return Err(Error::Status(status.as_u16()));
    }
    if !h
        .get(header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .is_some_and(|s| {
            let s = s.split(';').next().unwrap_or_default().trim();
            s == "application/json" || s.starts_with("application/") && s.ends_with("+json")
        })
    {
        return Err(Error::Shape);
    }
    if resp.content_length().is_some_and(|l| l > MAX_BYTES as u64) {
        return Err(Error::Limit);
    }
    let next = next_link(h)?;
    let mut bytes = Vec::new();
    while let Some(chunk) = resp.chunk().await.map_err(|_| Error::Transport)? {
        if bytes.len().saturating_add(chunk.len()) > MAX_BYTES {
            return Err(Error::Limit);
        }
        bytes.extend_from_slice(&chunk);
    }
    let v = serde_json::from_slice(&bytes).map_err(|_| Error::Shape)?;
    Ok((v, next))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn canonical_model_urls_only() {
        let ok = [
            (
                "https://huggingface.co/Qwen/Qwen3-8B",
                Provider::HuggingFace,
            ),
            (
                "https://modelscope.cn/models/Qwen/Qwen3-8B",
                Provider::ModelScope,
            ),
            ("https://github.com/acme/weights/", Provider::Github),
        ];
        for (url, p) in ok {
            assert_eq!(repository_from_url(url).unwrap().0, p);
        }
        for url in [
            "http://huggingface.co/Qwen/Qwen3-8B",
            "https://huggingface.co.example.test/Qwen/Qwen3-8B",
            "https://example.test@huggingface.co/Qwen/Qwen3-8B",
            "https://github.com:444/acme/weights",
            "https://github.com/acme/elsewhere/../weights",
            "https://github.com/acme/weights?x=y",
            "https://github.com/acme/weights#readme",
            "https://github.com/acme/weights/releases",
            "https://modelscope.cn/datasets/acme/weights",
            "https://huggingface.co/acme/%2E%2E",
        ] {
            assert!(repository_from_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn pagination_cannot_change_origin_or_route() {
        let original = endpoint(HF, &["api", "models"]);
        let mut h = header::HeaderMap::new();
        h.insert(header::LINK, header::HeaderValue::from_static("<https://huggingface.co/api/models?cursor=opaque>; rel=\"next\", <https://huggingface.co/api/models>; rel=\"first\""));
        let parsed = next_link(&h).unwrap().unwrap();
        assert!(allowed_next(&parsed, &original));
        assert!(!allowed_next(
            &endpoint(HF, &["not-an-api-download"]),
            &original
        ));
        assert!(!allowed_next(&endpoint(MS, &["api", "models"]), &original));
    }

    #[test]
    fn normalizes_without_inventing_hashes_counts_or_sizes() {
        let model = hf_model(
            &json!({"id":"acme/alpha","private":false,"tags":["license:apache-2.0"],
            "downloads":700,"createdAt":"2026-11-13T10:00:15Z","pipeline_tag":"text-generation"}),
        )
        .unwrap();
        assert_eq!(model.license.as_deref(), Some("apache-2.0"));
        assert_eq!(model.downloads, Some(700));
        assert_eq!(model.tasks, ["text-generation"]);
        assert_eq!(model.parameter_count, None);
        assert_eq!(model.revision, None);
        assert_eq!(model.size_bytes, None);
        assert!(!model.files_complete);
        assert!(sha("sha256:xyz").is_none());
        assert_eq!(
            sha(&format!("sha256:{}", "A".repeat(64))),
            Some("a".repeat(64))
        );
    }

    #[test]
    fn modelscope_openapi_normalization() {
        let open = json!({"success":true,"data":{"id":"Qwen/Qwen3-8B","description":"A model",
            "tags":["model_type:qwen3"],"tasks":["text-generation"],"params":8200000000_u64,"private":false,
            "readme":"## Example\n\n[Learn more](https://example.test)"}});
        let m = ms_model(openapi(&open).unwrap()).unwrap();
        assert_eq!(m.upstream_url, "https://modelscope.cn/models/Qwen/Qwen3-8B");
        assert_eq!(m.architecture.as_deref(), Some("qwen3"));
        assert_eq!(m.parameter_count, Some(8200000000));
        assert_eq!(m.model_card_text.as_deref(), Some("Example\nLearn more"));
        assert!(openapi(&json!({"success":false,"data":{}})).is_err());
    }

    #[test]
    fn markdown_has_no_remote_media_or_html() {
        let plain=plain_markdown("Title\n\n<script>example</script>\n\n[Docs](https://example.test) ![alt](https://example.test/x.png)").unwrap();
        assert_eq!(plain, "Title\nDocs alt");
    }

    #[test]
    fn storage_paths_and_artifact_detection() {
        assert!(filename("nested/weights-01.gguf"));
        assert!(!filename("../weights.gguf"));
        assert!(!filename("nested//weights.gguf"));
        assert!(!filename("nested\\weights.gguf"));
        assert!(!filename("weights\n.gguf"));
        assert!(recognized_asset("qwen-Q6_K.GGUF"));
        assert!(!recognized_asset("source.zip"));
        let m = release_model(
            "acme/alpha",
            &json!({"license":{"spdx_id":"MIT"}}),
            &json!({"tag_name":"test/v1","body":"Release notes"}),
            vec![],
        )
        .unwrap();
        assert_eq!(m.license, None);
        assert_eq!(
            m.upstream_url,
            "https://github.com/acme/alpha/releases/tag/test%2Fv1"
        );
    }

    #[test]
    fn rate_limits_use_reported_delay() {
        let mut headers = header::HeaderMap::new();
        headers.insert(header::RETRY_AFTER, header::HeaderValue::from_static("81"));
        assert_eq!(rate_limit(&headers), 81);
        assert!(Error::RateLimited { seconds: 81 }.transient());
        assert!(!Error::Unavailable.transient());
    }
}
