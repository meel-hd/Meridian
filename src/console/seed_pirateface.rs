//! Attach Pirate Face torrents to models the catalog knows about.

use crate::{catalog, web::fail};
use laravel::console::{Console, command};
use model_index_torrent::{self as bt, Metainfo};
use serde::Deserialize;
use sqlx::{PgPool, Postgres, Transaction};
use std::{collections::BTreeSet, time::Duration};

const FEED: &str = "https://pirateface.co/api/feeds/new-torrents.xml";
const PROVIDER: &str = "hugging-face";
const AGENT: &str = concat!("meridian/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Deserialize)]
struct Feed {
    channel: Channel,
}

#[derive(Debug, Deserialize)]
struct Channel {
    #[serde(rename = "item", default)]
    items: Vec<Item>,
}

#[derive(Debug, Deserialize)]
struct Item {
    #[serde(default)]
    repo: String,
    #[serde(default)]
    magnet: String,
    #[serde(default)]
    infohash: String,
    #[serde(default)]
    seeders: Option<i32>,
    #[serde(default)]
    enclosure: Option<Enclosure>,
}

#[derive(Debug, Deserialize)]
struct Enclosure {
    #[serde(rename = "@url", default)]
    url: String,
}

enum Outcome {
    Attached,
    AttachedToStub,
    Duplicate,
    Rejected(&'static str),
}

fn parse_feed(xml: &str) -> laravel::Result<Vec<Item>> {
    quick_xml::de::from_str::<Feed>(xml)
        .map(|feed| feed.channel.items)
        .map_err(fail)
}

/// Give an unseen repository the smallest row the schema accepts, so its torrent has a home.
/// Provider sync owns the descriptive fields and fills them in on its next pass.
async fn create_stub(
    tx: &mut Transaction<'_, Postgres>,
    publisher: &str,
    name: &str,
    repo: &str,
    infohash: &str,
    meta: &Metainfo,
    total_bytes: i64,
) -> laravel::Result<(i64, Option<String>, String, i64)> {
    let key = format!("{PROVIDER}:{}", repo.to_ascii_lowercase());
    let repository_url = format!("https://huggingface.co/{repo}");
    let distinct = |pick: fn(&str) -> Option<String>| {
        meta.files
            .iter()
            .filter_map(|file| pick(&file.path))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
    };
    let model: i64 = sqlx::query_scalar(
        "INSERT INTO model_catalog(canonical_key,publisher,name,size_bytes,formats,quantizations)
         VALUES($1,$2,$3,$4,$5,$6)
         ON CONFLICT(canonical_key) DO UPDATE SET canonical_key = EXCLUDED.canonical_key
         RETURNING id",
    )
    .bind(&key)
    .bind(publisher.chars().take(192).collect::<String>())
    .bind(name.chars().take(256).collect::<String>())
    .bind(total_bytes)
    .bind(distinct(catalog::format_of))
    .bind(distinct(catalog::quant_of))
    .fetch_one(&mut **tx)
    .await
    .map_err(fail)?;
    let source: i64 = sqlx::query_scalar(
        "INSERT INTO model_sources(model_id,provider,external_id,repository_url)
         VALUES($1,$2,$3,$4)
         ON CONFLICT(provider,external_id) DO UPDATE SET available = true,last_seen_at = now()
         RETURNING id",
    )
    .bind(model)
    .bind(PROVIDER)
    .bind(repo)
    .bind(&repository_url)
    .fetch_one(&mut **tx)
    .await
    .map_err(fail)?;
    // No upstream commit is known for a magnet, so the revision names its own evidence.
    let revision: i64 = sqlx::query_scalar(
        "INSERT INTO model_revisions(source_id,revision) VALUES($1,$2)
         ON CONFLICT(source_id,revision) DO UPDATE SET revision = EXCLUDED.revision
         RETURNING id",
    )
    .bind(source)
    .bind(format!("pirateface:{infohash}"))
    .fetch_one(&mut **tx)
    .await
    .map_err(fail)?;
    Ok((model, None, repository_url, revision))
}

/// Pair one feed item with a model, creating a stub when the provider sync has not seen it.
async fn ingest(client: &reqwest::Client, pool: &PgPool, item: &Item, dry_run: bool) -> laravel::Result<Outcome> {
    if item.repo.is_empty() || item.magnet.is_empty() {
        return Ok(Outcome::Rejected("feed item is missing fields"));
    }
    if item.repo.len() > 370 {
        return Ok(Outcome::Rejected("repository key is too long"));
    }
    if item.magnet.len() > 4096 {
        return Ok(Outcome::Rejected("magnet is too long"));
    }
    let Some(torrent) = item
        .enclosure
        .as_ref()
        .map(|enclosure| enclosure.url.as_str())
        .filter(|url| !url.is_empty())
    else {
        return Ok(Outcome::Rejected("no .torrent link"));
    };
    // The feed's infohash is the v1 key, so known torrents never cost a download.
    let seen: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM torrent_submissions WHERE v1=$1)")
        .bind(&item.infohash)
        .fetch_one(pool)
        .await
        .map_err(fail)?;
    if seen {
        return Ok(Outcome::Duplicate);
    }
    let bytes = client
        .get(torrent)
        .send()
        .await
        .map_err(fail)?
        .error_for_status()
        .map_err(fail)?
        .bytes()
        .await
        .map_err(fail)?;
    if bytes.len() > bt::MAX_METAINFO_BYTES {
        return Ok(Outcome::Rejected("metainfo exceeds the size limit"));
    }
    let meta = match bt::parse_metainfo(&bytes) {
        Ok(meta) => meta,
        Err(error) => return Ok(Outcome::Rejected(error.0)),
    };
    let claim = match bt::parse_magnet(&item.magnet) {
        Ok(claim) => claim,
        Err(_) => return Ok(Outcome::Rejected("magnet could not be read")),
    };
    if !meta.hashes.matches_claim(&claim) {
        return Ok(Outcome::Rejected("magnet does not match the metainfo"));
    }
    if !item.infohash.is_empty() && meta.hashes.v1.as_deref() != Some(item.infohash.as_str()) {
        return Ok(Outcome::Rejected("feed hash does not match the metainfo"));
    }
    let Ok(total_bytes) = i64::try_from(meta.total_bytes) else {
        return Ok(Outcome::Rejected("size does not fit the catalog"));
    };
    let mut tx = pool.begin().await.map_err(fail)?;
    let target = sqlx::query_as::<_, (i64, Option<String>, String, i64)>(
        "SELECT m.id, m.license, s.repository_url, r.id
         FROM model_sources s
         JOIN model_catalog m ON m.id = s.model_id
         JOIN model_revisions r ON r.source_id = s.id
         WHERE lower(s.external_id) = lower($1)
         ORDER BY (s.provider = $2) DESC,
                  (s.latest_revision IS NOT NULL AND r.revision = s.latest_revision) DESC,
                  r.id DESC
         LIMIT 1",
    )
    .bind(&item.repo)
    .bind(PROVIDER)
    .fetch_optional(&mut *tx)
    .await
    .map_err(fail)?;
    let (model_id, license, source_url, revision_id) = match target {
        Some(found) => {
            if dry_run {
                return Ok(Outcome::Attached);
            }
            found
        }
        None => {
            let Some((publisher, name)) = item
                .repo
                .split_once('/')
                .filter(|(publisher, name)| !publisher.is_empty() && !name.is_empty())
            else {
                return Ok(Outcome::Rejected("repository has no owner and name"));
            };
            if dry_run {
                return Ok(Outcome::AttachedToStub);
            }
            create_stub(&mut tx, publisher, name, &item.repo, &item.infohash, &meta, total_bytes).await?
        }
    };
    let inserted = sqlx::query(
        "INSERT INTO torrent_submissions(model_id,revision_id,v1,v2,name,magnet,metainfo,file_count,total_bytes,source_url,license,metadata_matched,state,seeders,sampled_at)
         VALUES($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,'approved',$13,now())
         ON CONFLICT DO NOTHING",
    )
    .bind(model_id)
    .bind(revision_id)
    .bind(&meta.hashes.v1)
    .bind(&meta.hashes.v2)
    .bind(meta.name.chars().take(255).collect::<String>())
    .bind(&item.magnet)
    .bind(&meta.sanitized_bytes)
    .bind(meta.files.len() as i32)
    .bind(total_bytes)
    .bind(source_url)
    .bind(license)
    .bind(false)
    .bind(item.seeders)
    .execute(&mut *tx)
    .await
    .map_err(fail)?;
    if inserted.rows_affected() == 0 {
        return Ok(Outcome::Duplicate);
    }
    sqlx::query(
        "UPDATE model_catalog SET has_torrents = EXISTS(SELECT 1 FROM torrent_submissions WHERE model_id=$1 AND state='approved') WHERE id=$1",
    )
    .bind(model_id)
    .execute(&mut *tx)
    .await
    .map_err(fail)?;
    tx.commit().await.map_err(fail)?;
    Ok(Outcome::Attached)
}

/// Attach new Pirate Face torrents to the catalog, creating model stubs for unseen repositories.
#[command("seed:pirateface")]
pub async fn seed_pirateface(
    /// Stop after this many feed items.
    #[arg(long, default_value_t = 50)]
    limit: usize,
    /// Validate the feed without writing anything.
    #[arg(long)]
    dry_run: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let client = reqwest::Client::builder()
        .user_agent(AGENT)
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(fail)?;
    let xml = client
        .get(FEED)
        .send()
        .await
        .map_err(fail)?
        .error_for_status()
        .map_err(fail)?
        .text()
        .await
        .map_err(fail)?;
    let items = parse_feed(&xml)?;
    if items.is_empty() {
        console.warn("The Pirate Face feed returned no items.");
        return Ok(0);
    }
    let pool = catalog::pool().map_err(fail)?;
    let (mut attached, mut stubs, mut duplicate, mut rejected) = (0u32, 0u32, 0u32, 0u32);
    for item in items.iter().take(limit) {
        match ingest(&client, pool, item, dry_run).await? {
            Outcome::Attached => {
                attached += 1;
                let verb = if dry_run { "would attach" } else { "attached" };
                console.line(format!("{verb} {}", item.repo));
            }
            Outcome::AttachedToStub => {
                attached += 1;
                stubs += 1;
                let verb = if dry_run { "would create" } else { "created" };
                console.line(format!("{verb} a model for {}", item.repo));
            }
            Outcome::Duplicate => duplicate += 1,
            Outcome::Rejected(reason) => {
                rejected += 1;
                console.warn(format!("{}: {reason}", item.repo));
            }
        }
    }
    console.success(format!(
        "{attached} attached ({stubs} new models), {duplicate} already present, {rejected} rejected"
    ));
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:pf="https://pirateface.co/pf"><channel>
<title>Pirate Face: new torrents that need seeders</title>
<item>
<title>org/Model</title>
<link>https://pirateface.co/org/Model</link>
<guid isPermaLink="false">a1bdc47c1da96f5b406b3f53e6312d2100350739</guid>
<enclosure url="https://pirateface.co/api/torrents/a1bdc47c.torrent" length="88958" type="application/x-bittorrent"/>
<pf:repo>org/Model</pf:repo>
<pf:infohash>a1bdc47c1da96f5b406b3f53e6312d2100350739</pf:infohash>
<pf:magnet>magnet:?xt=urn:btih:a1bdc47c1da96f5b406b3f53e6312d2100350739&#38;tr=udp%3A%2F%2Ftracker%3A6969%2Fannounce</pf:magnet>
<pf:sizeBytes>440407432</pf:sizeBytes>
<pf:seeders>3</pf:seeders>
</item>
</channel></rss>"#;

    #[test]
    fn feed_items_keep_repo_hash_magnet_and_torrent_link() {
        let items = match parse_feed(SAMPLE) {
            Ok(items) => items,
            Err(_) => panic!("the sample feed should parse"),
        };
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.repo, "org/Model");
        assert_eq!(item.infohash, "a1bdc47c1da96f5b406b3f53e6312d2100350739");
        assert_eq!(item.seeders, Some(3));
        assert!(
            item.magnet.contains("&tr=udp%3A%2F%2Ftracker%3A6969%2Fannounce"),
            "the escaped ampersand must come back decoded: {}",
            item.magnet
        );
        assert_eq!(
            item.enclosure.as_ref().map(|entry| entry.url.as_str()),
            Some("https://pirateface.co/api/torrents/a1bdc47c.torrent")
        );
    }
}
