use laravel::testing::prelude::*;

#[laravel::test]
async fn about_is_public(app: Application) {
    app.get("/about").await.assert_ok();
}
