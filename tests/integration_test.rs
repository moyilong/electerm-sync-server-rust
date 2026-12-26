use actix_web::{
    body::to_bytes, http::StatusCode, test, web, App, HttpMessage, HttpRequest, HttpResponse,
};
use aws_sdk_s3::{
    config::{
        retry::RetryConfig, BehaviorVersion, Credentials, Region, RequestChecksumCalculation,
    },
    Client,
};
use electerm_sync_rust_server::{
    configure_routes,
    file_store::{self, S3Store},
};
use serde_json::{json, Value};
use std::{collections::HashMap, sync::Mutex};

fn client(endpoint: &str) -> Client {
    Client::from_conf(
        aws_sdk_s3::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new("us-east-1"))
            .credentials_provider(Credentials::new(
                "test-key",
                "test-secret",
                None,
                None,
                "test",
            ))
            .endpoint_url(endpoint)
            .force_path_style(true)
            .retry_config(RetryConfig::standard().with_max_attempts(1))
            .request_checksum_calculation(RequestChecksumCalculation::WhenRequired)
            .build(),
    )
}

fn request(id: Option<&str>) -> HttpRequest {
    let req = test::TestRequest::default().to_http_request();
    if let Some(id) = id {
        req.extensions_mut().insert(id.to_string());
    }
    req
}

fn s3_error(status: StatusCode, code: &str) -> HttpResponse {
    HttpResponse::build(status)
        .content_type("application/xml")
        .body(format!(
            "<Error><Code>{code}</Code><Message>storage error</Message></Error>"
        ))
}

#[actix_rt::test]
async fn s3_round_trip_overwrite_isolation_and_prefix() {
    let objects = web::Data::new(Mutex::new(HashMap::<String, Vec<u8>>::new()));
    let captured = objects.clone();
    let server = actix_test::start(move || {
        App::new()
            .app_data(captured.clone())
            .default_service(web::to(
                |req: HttpRequest,
                 body: web::Bytes,
                 objects: web::Data<Mutex<HashMap<String, Vec<u8>>>>| async move {
                    assert!(req
                        .headers()
                        .get("authorization")
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .starts_with("AWS4-HMAC-SHA256 "));
                    assert!(req.path().starts_with("/sync/"));
                    let mut objects = objects.lock().unwrap();
                    if req.method() == "PUT" {
                        assert_eq!(
                            req.headers().get("content-type").unwrap(),
                            "application/json"
                        );
                        objects.insert(req.path().to_string(), body.to_vec());
                        HttpResponse::Ok().finish()
                    } else {
                        match objects.get(req.path()) {
                            Some(value) => HttpResponse::Ok()
                                .content_type("application/json")
                                .body(value.clone()),
                            None => s3_error(StatusCode::NOT_FOUND, "NoSuchKey"),
                        }
                    }
                },
            ))
    });
    let store = web::Data::new(S3Store::new(
        client(&server.url("")),
        "sync".into(),
        "/nested/electerm/".into(),
    ));
    let missing = file_store::read(request(Some("alice")), store.clone()).await;
    assert_eq!(missing.status(), 404);
    assert_eq!(
        to_bytes(missing.into_body()).await.unwrap(),
        "Data not found"
    );
    for value in [
        json!({"unicode": "中文 😀", "nested": [1, null, true]}),
        json!({"updated": "x".repeat(100_000)}),
    ] {
        let written = file_store::write(
            request(Some("alice")),
            web::Json(value.clone()),
            store.clone(),
        )
        .await;
        assert_eq!(written.status(), 200);
        assert_eq!(to_bytes(written.into_body()).await.unwrap(), "ok");
        // A new store/client still sees the same object.
        let reopened = web::Data::new(S3Store::new(
            client(&server.url("")),
            "sync".into(),
            "nested/electerm".into(),
        ));
        let read = file_store::read(request(Some("alice")), reopened).await;
        assert_eq!(read.status(), 200);
        let actual: Value =
            serde_json::from_slice(&to_bytes(read.into_body()).await.unwrap()).unwrap();
        assert_eq!(actual, value);
    }
    assert_eq!(
        file_store::read(request(Some("bob")), store.clone())
            .await
            .status(),
        404
    );
    assert!(objects
        .lock()
        .unwrap()
        .contains_key("/sync/nested/electerm/alice.json"));
    let root = web::Data::new(S3Store::new(
        client(&server.url("")),
        "sync".into(),
        "".into(),
    ));
    assert_eq!(
        file_store::write(request(Some("bob")), web::Json(json!({})), root)
            .await
            .status(),
        200
    );
    assert!(objects.lock().unwrap().contains_key("/sync/bob.json"));
    let count = objects.lock().unwrap().len();
    for (id, status, body) in [
        (None, 401, "User ID not found"),
        (
            Some("../alice"),
            400,
            "Invalid user ID: Invalid user_id characters",
        ),
        (Some(""), 400, "Invalid user ID: Invalid user_id length"),
    ] {
        let read = file_store::read(request(id), store.clone()).await;
        assert_eq!(read.status(), status);
        assert_eq!(to_bytes(read.into_body()).await.unwrap(), body);
        let written = file_store::write(request(id), web::Json(json!({})), store.clone()).await;
        assert_eq!(written.status(), status);
        assert_eq!(to_bytes(written.into_body()).await.unwrap(), body);
    }
    assert_eq!(objects.lock().unwrap().len(), count);
}

#[actix_rt::test]
async fn storage_failures_are_not_reported_as_missing_data() {
    for (status, code) in [
        (StatusCode::FORBIDDEN, "AccessDenied"),
        (StatusCode::NOT_FOUND, "NoSuchBucket"),
        (StatusCode::INTERNAL_SERVER_ERROR, "InternalError"),
    ] {
        let server = actix_test::start(move || {
            App::new().default_service(web::to(move || async move { s3_error(status, code) }))
        });
        let store = web::Data::new(S3Store::new(
            client(&server.url("")),
            "sync".into(),
            "".into(),
        ));
        let read = file_store::read(request(Some("alice")), store.clone()).await;
        assert_eq!(read.status(), 500, "{code}");
        assert_eq!(
            to_bytes(read.into_body()).await.unwrap(),
            "Unable to read data"
        );
        assert_eq!(
            file_store::write(request(Some("alice")), web::Json(json!({})), store)
                .await
                .status(),
            500
        );
    }
    let server = actix_test::start(|| {
        App::new().default_service(web::to(|| async { HttpResponse::Ok().body("not JSON") }))
    });
    let store = web::Data::new(S3Store::new(
        client(&server.url("")),
        "sync".into(),
        "".into(),
    ));
    assert_eq!(
        file_store::read(request(Some("alice")), store)
            .await
            .status(),
        500
    );
}

#[actix_rt::test]
async fn health_and_jwt_routes() {
    // Only this test in this process changes JWT configuration.
    std::env::set_var("JWT_SECRET", "test-secret");
    std::env::set_var("JWT_USERS", "alice,bob");
    let app = test::init_service(App::new().configure(configure_routes)).await;
    let health = test::call_service(&app, test::TestRequest::get().uri("/test").to_request()).await;
    assert_eq!(health.status(), 200);
    assert_eq!(test::read_body(health).await, "ok");
    for token in [None, Some("invalid.jwt.token".to_string())] {
        let mut req = test::TestRequest::get().uri("/api/sync");
        if let Some(token) = token {
            req = req.insert_header(("Authorization", format!("Bearer {token}")));
        }
        assert_eq!(
            test::call_service(&app, req.to_request()).await.status(),
            401
        );
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    for (id, exp, status) in [
        ("alice", now + 3600, 200),
        ("outsider", now + 3600, 401),
        ("alice", now - 3600, 401),
    ] {
        let token = jsonwebtoken::encode(
            &jsonwebtoken::Header::default(),
            &json!({"id": id, "exp": exp}),
            &jsonwebtoken::EncodingKey::from_secret(b"test-secret").unwrap(),
        )
        .unwrap();
        let response = test::call_service(
            &app,
            test::TestRequest::post()
                .uri("/api/sync")
                .insert_header(("Authorization", format!("Bearer {token}")))
                .to_request(),
        )
        .await;
        assert_eq!(response.status(), status);
        if status == 200 {
            assert_eq!(test::read_body(response).await, "alice");
        }
    }
}
