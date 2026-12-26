use actix_web::{test, web, App};
use aws_config::BehaviorVersion;
use aws_sdk_s3::{config::Region, Client};
use electerm_sync_rust_server::{configure_routes, file_store::S3Store};
use serde_json::{json, Value};
use std::{
    env,
    time::{SystemTime, UNIX_EPOCH},
};

// Uses a disposable bucket, never the configured production bucket.
#[actix_rt::test]
#[ignore = "requires a running RustFS and AWS_ACCESS_KEY_ID/AWS_SECRET_ACCESS_KEY"]
async fn rustfs_sync_round_trip() {
    let endpoint = env::var("RUSTFS_TEST_ENDPOINT").expect("RUSTFS_TEST_ENDPOINT is required");
    let shared = aws_config::defaults(BehaviorVersion::latest())
        .region(Region::new("us-east-1"))
        .load()
        .await;
    let client = Client::from_conf(
        aws_sdk_s3::config::Builder::from(&shared)
            .endpoint_url(&endpoint)
            .force_path_style(true)
            .build(),
    );
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let bucket = format!("electerm-test-{unique}");
    client.create_bucket().bucket(&bucket).send().await.unwrap();
    env::set_var("S3_BUCKET", &bucket);
    env::set_var("S3_ENDPOINT", &endpoint);
    env::set_var("S3_REGION", "us-east-1");
    env::set_var("S3_PREFIX", "integration/");
    env::set_var("S3_FORCE_PATH_STYLE", "true");
    env::set_var("JWT_SECRET", "rustfs-test-secret");
    env::set_var("JWT_USERS", "alice,bob");
    let app = test::init_service(
        App::new()
            .app_data(web::Data::new(S3Store::from_env().await.unwrap()))
            .configure(configure_routes),
    )
    .await;
    let auth = |id: &str| {
        let exp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 3600;
        format!(
            "Bearer {}",
            jsonwebtoken::encode(
                &jsonwebtoken::Header::default(),
                &json!({"id": id, "exp": exp}),
                &jsonwebtoken::EncodingKey::from_secret(b"rustfs-test-secret").unwrap()
            )
            .unwrap()
        )
    };
    for value in [
        json!({"unicode": "中文 😀", "bookmarks": [1, 2]}),
        json!({"updated": "x".repeat(100_000)}),
    ] {
        let response = test::call_service(
            &app,
            test::TestRequest::put()
                .uri("/api/sync")
                .insert_header(("Authorization", auth("alice")))
                .set_json(&value)
                .to_request(),
        )
        .await;
        assert_eq!(response.status(), 200);
        assert_eq!(test::read_body(response).await, "ok");
        let response = test::call_service(
            &app,
            test::TestRequest::get()
                .uri("/api/sync")
                .insert_header(("Authorization", auth("alice")))
                .to_request(),
        )
        .await;
        assert_eq!(response.status(), 200);
        assert_eq!(test::read_body_json::<Value, _>(response).await, value);
    }
    let response = test::call_service(
        &app,
        test::TestRequest::get()
            .uri("/api/sync")
            .insert_header(("Authorization", auth("bob")))
            .to_request(),
    )
    .await;
    assert_eq!(response.status(), 404);
    let object = client
        .get_object()
        .bucket(&bucket)
        .key("integration/alice.json")
        .send()
        .await
        .unwrap();
    assert_eq!(object.content_type(), Some("application/json"));
    client
        .delete_object()
        .bucket(&bucket)
        .key("integration/alice.json")
        .send()
        .await
        .unwrap();
    client.delete_bucket().bucket(&bucket).send().await.unwrap();
}
