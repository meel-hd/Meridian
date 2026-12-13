use laravel::testing::prelude::*;

#[laravel::test]
async fn documentation_has_public_deep_links(app: Application) {
    for path in [
        "/docs",
        "/docs/index-usage",
        "/docs/submission",
        "/docs/torrent-preparation",
        "/docs/verification",
        "/docs/api",
    ] {
        app.get(path).await.assert_ok();
    }
    app.get("/docs/not-a-guide").await.assert_not_found();
}
