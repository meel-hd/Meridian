use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool, types::Json};

static SEARCH_SQL: &str = include_str!("../sql/search.sql");
static BOUNDED_MATCHES_SQL: &str = include_str!("../sql/matches-bounded.sql");
static MATCHES_SQL: &str = include_str!("../sql/matches.sql");
static AUTOCOMPLETE_SQL: &str = include_str!("../sql/autocomplete.sql");
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!();

#[derive(Debug, thiserror::Error)]
pub enum SearchError {
    #[error("invalid search parameter: {0}")]
    Invalid(&'static str),
    #[error("catalog database operation failed")]
    Database(#[from] sqlx::Error),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    #[default]
    Relevance,
    Popularity,
    Size,
    Published,
    Updated,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SearchParams {
    #[serde(default)]
    pub q: String,
    pub publisher: Option<String>,
    pub architecture: Option<String>,
    pub min_parameters: Option<i64>,
    pub max_parameters: Option<i64>,
    pub quantization: Option<String>,
    pub format: Option<String>,
    pub license: Option<String>,
    pub min_size: Option<i64>,
    pub max_size: Option<i64>,
    pub task: Option<String>,
    pub category: Option<String>,
    pub provider: Option<String>,
    pub torrent: Option<bool>,
    #[serde(default)]
    pub sort: Sort,
    pub cursor: Option<String>,
    pub limit: Option<u8>,
}

#[derive(Clone, Debug, FromRow, Serialize, Deserialize)]
pub struct ModelHit {
    pub id: i64,
    pub canonical_key: String,
    pub publisher: String,
    pub name: String,
    pub description: String,
    pub architecture: Option<String>,
    pub parameters: Option<i64>,
    pub license: Option<String>,
    pub size_bytes: Option<i64>,
    pub tasks: Vec<String>,
    pub categories: Vec<String>,
    pub formats: Vec<String>,
    pub quantizations: Vec<String>,
    pub published_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub popularity: Option<i64>,
    pub has_torrents: bool,
}

#[derive(Debug, FromRow)]
struct Scored {
    #[sqlx(flatten)]
    hit: ModelHit,
    sort_value: Option<String>,
    matches_limited: bool,
}

#[derive(Debug, Serialize)]
pub struct SearchPage {
    pub results: Vec<ModelHit>,
    pub next_cursor: Option<String>,
    pub matches_limited: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct Cursor {
    version: u8,
    sort: Sort,
    value: Option<String>,
    id: i64,
}

impl Cursor {
    fn decode(input: &str, sort: Sort, kind: &str) -> Result<Self, SearchError> {
        if input.len() > 512 {
            return Err(SearchError::Invalid("cursor"));
        }
        let data = URL_SAFE_NO_PAD
            .decode(input)
            .map_err(|_| SearchError::Invalid("cursor"))?;
        let cursor: Self =
            serde_json::from_slice(&data).map_err(|_| SearchError::Invalid("cursor"))?;
        if cursor.version != 1 || cursor.id <= 0 || cursor.sort != sort {
            return Err(SearchError::Invalid("cursor"));
        }
        if let Some(value) = &cursor.value {
            let valid = if kind == "bigint" {
                value.parse::<i64>().is_ok()
            } else {
                value.len() <= 48 && DateTime::parse_from_rfc3339(value).is_ok()
            };
            if !valid {
                return Err(SearchError::Invalid("cursor"));
            }
        }
        Ok(cursor)
    }

    fn encode(&self) -> Result<String, SearchError> {
        serde_json::to_vec(self)
            .map(|bytes| URL_SAFE_NO_PAD.encode(bytes))
            .map_err(|_| SearchError::Invalid("cursor"))
    }
}

fn term(s: &str, max: usize) -> Result<&str, SearchError> {
    let s = s.trim();
    if s.len() > max || s.chars().any(char::is_control) {
        return Err(SearchError::Invalid("text"));
    }
    Ok(s)
}

fn facet(s: &Option<String>, max: usize) -> Result<Option<String>, SearchError> {
    s.as_deref()
        .map(|value| term(value, max).map(str::to_lowercase))
        .transpose()
        .map(|value| value.filter(|v| !v.is_empty()))
}

fn range(min: Option<i64>, max: Option<i64>) -> Result<(), SearchError> {
    if min.is_some_and(|n| n < 0)
        || max.is_some_and(|n| n < 0)
        || matches!((min, max), (Some(a), Some(b)) if a > b)
    {
        return Err(SearchError::Invalid("range"));
    }
    Ok(())
}

fn prefix(q: &str) -> String {
    let mut result = String::with_capacity(q.len() + 1);
    for c in q.to_lowercase().chars() {
        if matches!(c, '%' | '_' | '\\') {
            result.push('\\');
        }
        result.push(c);
    }
    result.push('%');
    result
}

// Configure the PostgreSQL operator within a transaction, not a session, so
// this applies to every pooled connection and cannot leak into other requests.
async fn fuzzy_transaction(
    pool: &PgPool,
) -> Result<sqlx::Transaction<'_, sqlx::Postgres>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL pg_trgm.word_similarity_threshold = '0.40'")
        .execute(&mut *tx)
        .await?;
    Ok(tx)
}

pub async fn search(pool: &PgPool, filters: &SearchParams) -> Result<SearchPage, SearchError> {
    let q = term(&filters.q, 256)?;
    range(filters.min_parameters, filters.max_parameters)?;
    range(filters.min_size, filters.max_size)?;
    let limit = filters.limit.unwrap_or(24);
    if !(1..=60).contains(&limit) {
        return Err(SearchError::Invalid("limit"));
    }

    // Values are closed enum branches. Only query values from callers are bound.
    let (key, kind, order, cmp) = match filters.sort {
        Sort::Relevance if q.is_empty() => ("popularity", "bigint", "DESC", "<"),
        Sort::Relevance => ("score", "bigint", "DESC", "<"),
        Sort::Popularity => ("popularity", "bigint", "DESC", "<"),
        Sort::Size => ("size_bytes", "bigint", "ASC", ">"),
        Sort::Published => ("published_at", "timestamptz", "DESC", "<"),
        Sort::Updated => ("updated_at", "timestamptz", "DESC", "<"),
    };
    let cursor = filters
        .cursor
        .as_deref()
        .map(|value| Cursor::decode(value, filters.sort, kind))
        .transpose()?;
    let template = if kind == "timestamptz" {
        SEARCH_SQL.replace("__KEY__::text AS sort_value",
            "to_char(__KEY__ AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS sort_value")
    } else {
        SEARCH_SQL.to_owned()
    };
    let bounded = filters.sort == Sort::Relevance
        && q.split_whitespace().nth(1).is_some()
        && q.split_whitespace().nth(4).is_none()
        && filters.publisher.is_none()
        && filters.architecture.is_none()
        && filters.min_parameters.is_none()
        && filters.max_parameters.is_none()
        && filters.quantization.is_none()
        && filters.format.is_none()
        && filters.license.is_none()
        && filters.min_size.is_none()
        && filters.max_size.is_none()
        && filters.task.is_none()
        && filters.category.is_none()
        && filters.provider.is_none()
        && filters.torrent.is_none();
    let statement = template
        .replace(
            "__MATCHES__",
            if q.is_empty() {
                ""
            } else if bounded {
                BOUNDED_MATCHES_SQL
            } else {
                MATCHES_SQL
            },
        )
        .replace(
            "__JOIN__",
            if q.is_empty() {
                ""
            } else {
                "JOIN matches USING(id)"
            },
        )
        .replace(
            "__LIMITED__",
            if bounded {
                "(SELECT count(*) = 2501 FROM text_hits)"
            } else {
                "false"
            },
        )
        .replace("__KEY__", key)
        .replace("__TYPE__", kind)
        .replace("__ORDER__", order)
        .replace("__COMPARE__", cmp);

    let query = sqlx::query_as::<_, Scored>(&statement)
        .bind(q)
        .bind(facet(&filters.publisher, 192)?)
        .bind(facet(&filters.architecture, 128)?)
        .bind(filters.min_parameters)
        .bind(filters.max_parameters)
        .bind(facet(&filters.quantization, 128)?)
        .bind(facet(&filters.format, 128)?)
        .bind(facet(&filters.license, 160)?)
        .bind(filters.min_size)
        .bind(filters.max_size)
        .bind(facet(&filters.task, 128)?)
        .bind(facet(&filters.category, 128)?)
        .bind(facet(&filters.provider, 64)?)
        .bind(filters.torrent)
        .bind(cursor.as_ref().and_then(|c| c.value.as_deref()))
        .bind(cursor.as_ref().map(|c| c.id))
        .bind(i64::from(limit) + 1)
        .bind(prefix(q));
    let mut rows = query.fetch_all(pool).await?;
    let matches_limited = rows.first().is_some_and(|row| row.matches_limited);
    let more = rows.len() > usize::from(limit);
    rows.truncate(usize::from(limit));
    let next_cursor = if more {
        rows.last()
            .map(|r| {
                Cursor {
                    version: 1,
                    sort: filters.sort,
                    value: r.sort_value.clone(),
                    id: r.hit.id,
                }
                .encode()
            })
            .transpose()?
    } else {
        None
    };
    Ok(SearchPage {
        results: rows.into_iter().map(|r| r.hit).collect(),
        next_cursor,
        matches_limited,
    })
}

#[derive(Debug, FromRow, Serialize)]
pub struct Suggestion {
    pub canonical_key: String,
    pub name: String,
    pub publisher: String,
}

pub async fn autocomplete(
    pool: &PgPool,
    q: &str,
    limit: u8,
) -> Result<Vec<Suggestion>, SearchError> {
    let q = term(q, 96)?;
    if !(1..=12).contains(&limit) {
        return Err(SearchError::Invalid("limit"));
    }
    if q.chars().count() < 2 {
        return Ok(Vec::new());
    }
    Ok(sqlx::query_as(AUTOCOMPLETE_SQL)
        .bind(q)
        .bind(prefix(q))
        .bind(i64::from(limit))
        .fetch_all(pool)
        .await?)
}

#[derive(Debug, FromRow, Serialize)]
pub struct Publisher {
    pub name: String,
    pub model_count: i64,
}

pub async fn publishers(pool: &PgPool, q: &str, limit: u8) -> Result<Vec<Publisher>, SearchError> {
    let q = term(q, 96)?;
    if !(1..=24).contains(&limit) {
        return Err(SearchError::Invalid("limit"));
    }
    // Never group the entire model catalog just to render suggestions.
    if q.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let mut tx = fuzzy_transaction(pool).await?;
    let publishers = sqlx::query_as(
        "WITH names AS MATERIALIZED (
           SELECT DISTINCT lower(publisher) AS key FROM model_catalog
           WHERE available AND (lower(publisher) LIKE $2 ESCAPE '\\' OR
             (length($1::text) >= 3 AND lower(publisher) %> lower($1)))
           ORDER BY key LIMIT 128
         ) SELECT min(m.publisher) AS name, count(*) AS model_count
           FROM names n JOIN model_catalog m ON lower(m.publisher)=n.key AND m.available
           GROUP BY n.key ORDER BY word_similarity(lower($1),n.key) DESC, model_count DESC, n.key LIMIT $3",
    ).bind(q).bind(prefix(q)).bind(i64::from(limit)).fetch_all(&mut *tx).await?;
    tx.commit().await?;
    Ok(publishers)
}

#[derive(Debug, FromRow, Serialize)]
pub struct Source {
    pub id: i64,
    pub provider: String,
    pub external_id: String,
    pub repository_url: String,
    pub latest_revision: Option<String>,
    pub upstream_updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, FromRow, Serialize)]
pub struct Revision {
    pub id: i64,
    pub source_id: i64,
    pub provider: String,
    pub revision: String,
    pub variant: Option<String>,
    pub published_at: Option<DateTime<Utc>>,
    #[serde(skip)]
    pub model_card: Option<String>,
    pub metadata: Json<serde_json::Value>,
}

#[derive(Debug, FromRow, Serialize)]
pub struct ModelFile {
    pub id: i64,
    pub path: String,
    pub size_bytes: Option<i64>,
    pub format: Option<String>,
    pub quantization: Option<String>,
    pub sha256: Option<String>,
    pub download_url: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ModelDetail {
    pub model: ModelHit,
    pub sources: Vec<Source>,
    pub revisions: Vec<Revision>,
}

pub async fn model_detail(pool: &PgPool, key: &str) -> Result<Option<ModelDetail>, SearchError> {
    let key = term(key, 384)?;
    let Some(model) = sqlx::query_as::<_, ModelHit>(
        "SELECT id,canonical_key,publisher,name,description,architecture,parameters,license,
                size_bytes,tasks,categories,formats,quantizations,published_at,updated_at,popularity,has_torrents
         FROM model_catalog WHERE available AND canonical_key = $1",
    ).bind(key).fetch_optional(pool).await? else { return Ok(None) };
    let sources: Vec<Source> = sqlx::query_as(
        "SELECT id,provider,external_id,repository_url,latest_revision,upstream_updated_at
         FROM model_sources WHERE model_id=$1 AND available ORDER BY provider,id LIMIT 32",
    )
    .bind(model.id)
    .fetch_all(pool)
    .await?;
    let revisions = revisions(pool, model.id, None, 24).await?;
    Ok(Some(ModelDetail {
        model,
        sources,
        revisions,
    }))
}

pub async fn revisions(
    pool: &PgPool,
    model_id: i64,
    before_id: Option<i64>,
    limit: u8,
) -> Result<Vec<Revision>, SearchError> {
    if model_id <= 0 || before_id.is_some_and(|v| v <= 0) || !(1..=60).contains(&limit) {
        return Err(SearchError::Invalid("revision pagination"));
    }
    // Public lists do not expose raw cards or provider metadata.
    Ok(sqlx::query_as(
        "SELECT r.id,r.source_id,s.provider,r.revision,r.variant,r.published_at,
                NULL::text AS model_card,'{}'::jsonb AS metadata
         FROM model_revisions r JOIN model_sources s ON s.id=r.source_id
         JOIN model_catalog m ON m.id=s.model_id AND m.available
         WHERE s.available AND s.model_id=$1 AND ($2::bigint IS NULL OR r.id<$2)
         ORDER BY r.id DESC LIMIT $3",
    )
    .bind(model_id)
    .bind(before_id)
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?)
}

pub async fn model_card(
    pool: &PgPool,
    model_id: i64,
    revision_id: i64,
) -> Result<Option<String>, SearchError> {
    // The returned text is untrusted Markdown. Do not render it as raw HTML.
    let card: Option<Option<String>> = sqlx::query_scalar(
        "SELECT r.model_card FROM model_revisions r
         JOIN model_sources s ON s.id=r.source_id
         JOIN model_catalog m ON m.id=s.model_id AND m.available
         WHERE r.id=$1 AND s.model_id=$2 AND s.available",
    )
    .bind(revision_id)
    .bind(model_id)
    .fetch_optional(pool)
    .await?;
    Ok(card.flatten())
}

pub async fn files(
    pool: &PgPool,
    model_id: i64,
    revision_id: i64,
    after_id: Option<i64>,
    limit: u8,
) -> Result<Vec<ModelFile>, SearchError> {
    if model_id <= 0
        || revision_id <= 0
        || after_id.is_some_and(|v| v <= 0)
        || !(1..=100).contains(&limit)
    {
        return Err(SearchError::Invalid("file pagination"));
    }
    Ok(sqlx::query_as(
        "SELECT f.id,f.path,f.size_bytes,f.format,f.quantization,f.sha256,f.download_url
         FROM model_files f JOIN model_revisions r ON r.id=f.revision_id
         JOIN model_sources s ON s.id=r.source_id
         JOIN model_catalog m ON m.id=s.model_id AND m.available
         WHERE f.revision_id=$1 AND s.model_id=$2 AND s.available AND ($3::bigint IS NULL OR f.id>$3)
         ORDER BY f.id LIMIT $4",
    ).bind(revision_id).bind(model_id).bind(after_id).bind(i64::from(limit)).fetch_all(pool).await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_prefix_literals_and_preserves_only_final_wildcard() {
        assert_eq!(prefix(r"A%b_c\d"), r"a\%b\_c\\d%");
    }

    #[test]
    fn only_accepts_valid_typed_cursors() {
        let c = Cursor {
            version: 1,
            sort: Sort::Updated,
            value: Some("2026-12-13T00:00:00.123456Z".into()),
            id: 9,
        };
        let encoded = c.encode().unwrap();
        assert!(Cursor::decode(&encoded, Sort::Updated, "timestamptz").is_ok());
        assert!(Cursor::decode(&encoded, Sort::Updated, "bigint").is_err());
        assert!(Cursor::decode(&encoded, Sort::Published, "timestamptz").is_err());
        assert!(Cursor::decode(&"a".repeat(513), Sort::Updated, "timestamptz").is_err());
        let null = Cursor {
            version: 1,
            sort: Sort::Size,
            value: None,
            id: 9,
        }
        .encode()
        .unwrap();
        assert!(Cursor::decode(&null, Sort::Size, "bigint").is_ok());
    }
}
