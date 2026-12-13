// Run ONLY against a disposable search_bench database. No production data used.
use model_index_search::{SearchParams, Sort, autocomplete, search};
use serde_json::json;
use sqlx::{PgPool, postgres::PgPoolOptions};
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const CASES: &[&str] = &[
    "specific",
    "typo",
    "browse",
    "filtered",
    "broad",
    "autocomplete",
];

#[derive(Default)]
struct Samples {
    times: Vec<f64>,
    errors: usize,
}

fn spec(case: usize, i: usize, records: u64) -> SearchParams {
    let n = (i as u64 * 129_724 % (records - 12)) + 2;
    let id = n - n % 12 + 1;
    let p = ["0.5", "1.5", "3", "7", "8", "12", "14", "32", "70"][(id % 9) as usize];
    match case {
        0 => SearchParams {
            q: format!("Sirocco-{p}B-embed-{id}"),
            ..Default::default()
        },
        1 => SearchParams {
            q: format!("Siroco-{p}B-embed-{id}"),
            ..Default::default()
        },
        2 => SearchParams {
            sort: Sort::Updated,
            ..Default::default()
        },
        3 => SearchParams {
            architecture: Some("mistral".into()),
            format: Some("safetensors".into()),
            provider: Some("hugging-face".into()),
            task: Some("feature-extraction".into()),
            sort: Sort::Popularity,
            min_parameters: Some(2_000_000_000),
            ..Default::default()
        },
        _ => SearchParams {
            q: "text generation".to_string(),
            ..Default::default()
        },
    }
}

async fn writes(pool: PgPool, stop: Arc<AtomicBool>) -> (usize, f64) {
    let mut count = 0;
    let started = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        let batch=sqlx::query(
            "INSERT INTO model_catalog(canonical_key,publisher,name,description,architecture,license,formats,tasks,updated_at,popularity)
             SELECT 'synthetic-write-'||$1::bigint||'-'||i, 'test-ingest', 'Synthetic catalog write '||i,
                    'Concurrent metadata indexing fixture', 'llama','apache-2.0',ARRAY['gguf'],ARRAY['text-generation'],now(),16
             FROM generate_series(1,32) AS g(i)
             ON CONFLICT (canonical_key) DO UPDATE SET updated_at=now()"
        ).bind(count as i64).execute(&pool).await.expect("bounded catalog write");
        count += batch.rows_affected() as usize;
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    (count, started.elapsed().as_secs_f64())
}

fn percentile(sorted: &[f64], p: f64) -> Option<f64> {
    if sorted.is_empty() {
        None
    } else {
        Some(sorted[((p * sorted.len() as f64).ceil() as usize).saturating_sub(1)])
    }
}

#[tokio::main]
async fn main() {
    let started = Instant::now();
    let url = std::env::var("BENCH_DATABASE_URL").expect("set BENCH_DATABASE_URL");
    assert!(url.split('?').next().unwrap().ends_with("/search_bench"));
    let args: Vec<String> = std::env::args().collect();
    let records: u64 = args[1].parse().unwrap();
    let clients: usize = args[2].parse().unwrap();
    let steps: usize = args[3].parse().unwrap();
    let concurrent = args.get(4).is_some_and(|value| value == "indexing");
    assert!(matches!(records, 100000 | 500000 | 1000000));
    assert!((1..=16).contains(&clients) && (12..=2400).contains(&steps));
    let pool = PgPoolOptions::new()
        .max_connections((clients + 2) as u32)
        .connect(&url)
        .await
        .unwrap();
    let first_connection_ms = started.elapsed().as_secs_f64() * 1000.0;
    let observed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM model_catalog WHERE canonical_key LIKE 'synthetic-model-%'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(observed as u64, records);
    for case in 0..CASES.len() {
        if case == 5 {
            autocomplete(&pool, "siroco", 10).await.unwrap();
        } else {
            search(&pool, &spec(case, 1, records)).await.unwrap();
        }
    }
    let stop = Arc::new(AtomicBool::new(false));
    let since = Instant::now();
    let writer = concurrent.then(|| tokio::spawn(writes(pool.clone(), stop.clone())));
    let mut jobs = Vec::new();
    for client in 0..clients {
        let pool = pool.clone();
        jobs.push(tokio::spawn(async move {
            let mut buckets: BTreeMap<&str, Samples> = BTreeMap::new();
            for i in 0..steps {
                let case = (i + client) % CASES.len();
                let t = Instant::now();
                let ok = if case == 5 {
                    autocomplete(&pool, "siroco", 10).await.is_ok()
                } else {
                    search(&pool, &spec(case, i + client * steps, records))
                        .await
                        .is_ok()
                };
                let bucket = buckets.entry(CASES[case]).or_default();
                if ok {
                    bucket.times.push(t.elapsed().as_secs_f64() * 1000.0)
                } else {
                    bucket.errors += 1
                }
            }
            buckets
        }));
    }
    let mut buckets: BTreeMap<&str, Samples> = BTreeMap::new();
    for job in jobs {
        for (name, rows) in job.await.unwrap() {
            let dst = buckets.entry(name).or_default();
            dst.times.extend(rows.times);
            dst.errors += rows.errors;
        }
    }
    let seconds = since.elapsed().as_secs_f64();
    stop.store(true, Ordering::Relaxed);
    let writer_result = if let Some(task) = writer {
        Some(task.await.unwrap())
    } else {
        None
    };
    let (mut all, mut errors) = (vec![], 0);
    let mut cases = BTreeMap::new();
    for (name, mut samples) in buckets {
        samples.times.sort_by(f64::total_cmp);
        cases.insert(name,json!({"measured":samples.times.len(),"errors":samples.errors,"p50_ms":percentile(&samples.times,0.5),"p95_ms":percentile(&samples.times,0.95),"p99_ms":percentile(&samples.times,0.99)}));
        all.extend(samples.times);
        errors += samples.errors;
    }
    all.sort_by(f64::total_cmp);
    let bytes: i64 = sqlx::query_scalar("SELECT pg_database_size(current_database())")
        .fetch_one(&pool)
        .await
        .unwrap();
    println!("{}",serde_json::to_string_pretty(&json!({
        "records":records, "clients":clients,"indexing":concurrent,"seconds":seconds,
        "requests_s":all.len() as f64/seconds,"requests":all.len(), "errors":errors,
        "latency_ms":{"p50":percentile(&all,0.5),"p95":percentile(&all,0.95),"p99":percentile(&all,0.99)},
        "cases":cases,"db_bytes":bytes,"first_db_connection_ms":first_connection_ms,
        "concurrent_indexing_rows":writer_result.map(|r|r.0),"concurrent_indexing_rows_s":writer_result.map(|r|r.0 as f64 / r.1),
        "scope":"SQLx-to-PostgreSQL catalog queries; excludes HTTP, rendering, and provider I/O"
    })).unwrap());
    assert_eq!(errors, 0);
}
