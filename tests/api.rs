use laravel::testing::prelude::*;

#[laravel::test]
async fn providers_are_public_and_named(app: Application) {
    app.get("/api/v1/providers")
        .await
        .assert_ok()
        .assert_json(json!({"results":[
            {"id":"hugging-face","name":"Hugging Face"},
            {"id":"model-scope","name":"ModelScope"},
            {"id":"github","name":"GitHub"}
        ]}));
}
