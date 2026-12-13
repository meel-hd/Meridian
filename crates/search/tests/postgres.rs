// Run only against a fresh, disposable database named search_test.
use std::collections::HashSet;

use model_index_search::{
    MIGRATOR, SearchParams, Sort, autocomplete, files, model_card, model_detail, publishers,
    revisions, search,
};
use sqlx::postgres::PgPoolOptions;

#[tokio::test]
#[ignore = "requires a fresh PostgreSQL database named search_test"]
async fn catalog_search_and_metadata_paths() {
    let url = std::env::var("SEARCH_TEST_DATABASE_URL").expect("set SEARCH_TEST_DATABASE_URL");
    assert!(url.split('?').next().unwrap().ends_with("/search_test"));
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect(&url)
        .await
        .unwrap();
    MIGRATOR.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("fixture.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let mut params = SearchParams {
        q: "Nebula".into(),
        limit: Some(1),
        ..Default::default()
    };
    let top = search(&pool, &params).await.unwrap();
    assert_eq!(top.results[0].canonical_key, "alpha");
    params.cursor = top.next_cursor;
    assert_eq!(
        search(&pool, &params).await.unwrap().results[0].canonical_key,
        "beta"
    );

    let typo = search(
        &pool,
        &SearchParams {
            q: "Neblua".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(typo.results[0].canonical_key, "alpha");
    assert_eq!(
        autocomplete(&pool, "Neblua", 5).await.unwrap()[0].canonical_key,
        "alpha"
    );
    assert_eq!(
        publishers(&pool, "Open Lab", 5).await.unwrap()[0].model_count,
        2
    );
    assert!(
        search(
            &pool,
            &SearchParams {
                q: "%".into(),
                ..Default::default()
            }
        )
        .await
        .unwrap()
        .results
        .is_empty()
    );

    let result = search(
        &pool,
        &SearchParams {
            publisher: Some("OPEN LAB".into()),
            architecture: Some("nebula".into()),
            min_parameters: Some(6_000_000_000),
            max_parameters: Some(8_000_000_000),
            quantization: Some("q4_k_m".into()),
            format: Some("gguf".into()),
            license: Some("apache-2.0".into()),
            min_size: Some(4000),
            max_size: Some(5000),
            task: Some("text-generation".into()),
            category: Some("language".into()),
            provider: Some("github".into()),
            torrent: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(result.results.iter().map(|r| r.id).collect::<Vec<_>>(), [1]);
    let github = search(
        &pool,
        &SearchParams {
            provider: Some("github".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(github.results.iter().map(|r| r.id).collect::<Vec<_>>(), [1]);

    for sort in [
        Sort::Relevance,
        Sort::Size,
        Sort::Popularity,
        Sort::Published,
        Sort::Updated,
    ] {
        let expected = search(
            &pool,
            &SearchParams {
                sort,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let mut found = Vec::new();
        let mut cursor = None;
        for _ in 0..expected.results.len() + 1 {
            let page = search(
                &pool,
                &SearchParams {
                    sort,
                    cursor,
                    limit: Some(1),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
            found.extend(page.results.into_iter().map(|r| r.id));
            cursor = page.next_cursor;
            if cursor.is_none() {
                break;
            }
        }
        assert_eq!(
            found,
            expected.results.iter().map(|r| r.id).collect::<Vec<_>>()
        );
        assert_eq!(found.iter().copied().collect::<HashSet<_>>().len(), 4);
    }

    let model = model_detail(&pool, "alpha").await.unwrap().unwrap();
    assert_eq!(model.sources.len(), 2);
    assert_eq!(model.revisions.len(), 2);
    assert!(model_detail(&pool, "hidden").await.unwrap().is_none());
    assert_eq!(
        revisions(&pool, model.model.id, Some(model.revisions[0].id), 1)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(model_card(&pool, 2, 1).await.unwrap().is_none());
    assert_eq!(
        model_card(&pool, 1, 1).await.unwrap().as_deref(),
        Some("# A model card")
    );
    assert!(files(&pool, 2, 1, None, 10).await.unwrap().is_empty());
    assert_eq!(
        files(&pool, 1, 1, None, 10).await.unwrap()[0]
            .sha256
            .as_deref(),
        Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    sqlx::raw_sql(
        "INSERT INTO model_catalog(canonical_key,publisher,name,description,popularity)
        SELECT 'bulk-'||i, 'Bulk Lab', 'Ordinary '||i, 'text generation', 100000+i
        FROM generate_series(1,2700)i;
        INSERT INTO model_catalog(canonical_key,publisher,name,description,popularity)
        VALUES ('standout','Open Lab','Text Generation Standout','text generation',1);",
    )
    .execute(&pool)
    .await
    .unwrap();
    let broad = search(
        &pool,
        &SearchParams {
            q: "text generation".into(),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(broad.matches_limited);
    assert_eq!(
        broad.results[0].canonical_key, "standout",
        "exact prefix must beat bounded FTS"
    );
    let focused = search(
        &pool,
        &SearchParams {
            q: "text generation".into(),
            publisher: Some("Open Lab".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(!focused.matches_limited);
    assert!(
        focused.results.iter().any(|x| x.canonical_key == "beta"),
        "filter fully searches lower-popularity matches"
    );
}
