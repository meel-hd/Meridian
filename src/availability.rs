use anyhow::Result;
use sqlx::PgPool;
use std::{
    net::{IpAddr, Ipv4Addr},
    time::Duration,
};

fn public_v4(a: Ipv4Addr) -> bool {
    let [x, y, z, _] = a.octets();
    !a.is_private()
        && !a.is_loopback()
        && !a.is_link_local()
        && !a.is_multicast()
        && !a.is_broadcast()
        && !a.is_documentation()
        && x != 0
        && x < 224
        && !(x == 100 && (64..=127).contains(&y))
        && !(x == 192 && y == 0 && z == 0)
        && !(x == 192 && y == 88 && z == 99)
        && !(x == 198 && (y == 18 || y == 19))
}

pub async fn sample(pg: &PgPool) -> Result<()> {
    let Ok(endpoint) = std::env::var("PUBLIC_TRACKER_SCRAPE_URL") else {
        return Ok(());
    };
    if endpoint.is_empty() {
        return Ok(());
    }
    let Ok(mut target) = url::Url::parse(&endpoint) else {
        return Ok(());
    };
    let Some(url::Host::Domain(host)) = target.host() else {
        return Ok(());
    };
    if target.scheme() != "https"
        || target.port_or_known_default() != Some(443)
        || !target.username().is_empty()
        || target.password().is_some()
        || target.query().is_some()
        || target.fragment().is_some()
        || !target.path().ends_with("/scrape")
    {
        return Ok(());
    }
    let host = host.to_owned();
    let sample=sqlx::query_as::<_,(i64,String)>("SELECT id,v1 FROM torrent_submissions WHERE state='approved' AND v1 IS NOT NULL AND (sampled_at IS NULL OR sampled_at<now()-interval '24 hours') AND (scrape_attempted_at IS NULL OR scrape_attempted_at<now()-interval '24 hours') ORDER BY sampled_at NULLS FIRST,id LIMIT 1")
        .fetch_optional(pg).await?;
    let Some((id, hash)) = sample else { return Ok(()) };
    let n=sqlx::query("UPDATE torrent_submissions SET scrape_attempted_at=now() WHERE id=$1 AND state='approved' AND (scrape_attempted_at IS NULL OR scrape_attempted_at<now()-interval '24 hours')")
        .bind(id).execute(pg).await?.rows_affected();
    if n == 0 {
        return Ok(());
    }
    let mut binary = [0u8; 20];
    for (i, b) in binary.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hash[2 * i..2 * i + 2], 16)?;
    }
    let qs = binary.iter().map(|b| format!("%{b:02X}")).collect::<String>();
    target.set_query(Some(&format!("info_hash={qs}")));
    let peers = tokio::time::timeout(Duration::from_secs(3), tokio::net::lookup_host((host.as_str(), 443))).await??;
    let addresses = peers.take(16).collect::<Vec<_>>();
    if addresses.is_empty()
        || addresses
            .iter()
            .any(|a| !matches!(a.ip(),IpAddr::V4(v) if public_v4(v)))
    {
        return Ok(());
    }
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve_to_addrs(&host, &addresses)
        .timeout(Duration::from_secs(6))
        .build()?;
    let mut response = client.get(target).send().await?;
    if !response.status().is_success() {
        return Ok(());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len() + chunk.len() > 16384 {
            return Ok(());
        }
        bytes.extend_from_slice(&chunk);
    }
    if let Ok((seeders, leechers)) = model_index_torrent::parse_v1_scrape(&bytes, &binary)
        && let (Ok(s), Ok(l)) = (i32::try_from(seeders), i32::try_from(leechers))
    {
        sqlx::query(
            "UPDATE torrent_submissions SET seeders=$1,leechers=$2,sampled_at=now() WHERE id=$3 AND state='approved'",
        )
        .bind(s)
        .bind(l)
        .bind(id)
        .execute(pg)
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn address_policy() {
        for addr in [
            "127.0.0.1",
            "169.254.169.254",
            "10.0.0.2",
            "192.0.2.1",
            "100.100.100.200",
            "198.19.0.17",
        ] {
            assert!(!super::public_v4(addr.parse().unwrap()));
        }
        assert!(super::public_v4("8.8.8.8".parse().unwrap()));
    }
}
