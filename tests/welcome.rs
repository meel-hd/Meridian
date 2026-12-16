use laravel::testing::prelude::*;

#[laravel::test]
async fn about_is_public(app: Application) {
    app.get("/about").await.assert_ok();
}

#[laravel::test]
async fn home_reports_index_stats(app: Application) {
    // Catalog tables come from the application's own migrator, not the framework's migrations.
    app::catalog::MIGRATOR
        .run(app::catalog::pool().expect("catalog database"))
        .await
        .expect("catalog migrations");

    app.get("/").await.assert_ok().assert_see("stats");
}
