use std::sync::{Arc, Mutex};

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use serde_json::json;
use symposium::board::{api::router, db::BoardDatabase};
use symposium::http::{HttpFetch, HttpResponse, MockFetch};
use tempfile::tempdir;
use tower::ServiceExt;

#[tokio::test]
async fn api_fetches_ollama_models_from_endpoint() {
    let mock = MockFetch::new();
    mock.push(
        "/api/tags",
        HttpResponse {
            status: 200,
            body: json!({
                "models": [
                    { "name": "qwen2.5-coder:32b" },
                    { "name": "llama3.1:8b" }
                ]
            })
            .to_string(),
        },
    );

    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router_with_mock(Arc::new(Mutex::new(db)), Arc::new(mock));
    let endpoint = "http%3A%2F%2Follama.test%3A11434";

    let response = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/models?runner=ollama&endpoint={endpoint}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let payload: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(payload["models"][0], "qwen2.5-coder:32b");
    assert_eq!(payload["models"][1], "llama3.1:8b");
}

#[tokio::test]
async fn api_lists_codex_and_claude_models_without_ollama_endpoint() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    let codex_response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/models?runner=codex_app_server&provider=codex_app_server")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(codex_response.status(), StatusCode::OK);
    let codex_body = codex_response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes();
    let codex_payload: serde_json::Value = serde_json::from_slice(&codex_body).unwrap();
    assert!(codex_payload["models"].as_array().unwrap().len() > 1);

    let claude_response = app
        .oneshot(
            Request::builder()
                .uri("/api/models?runner=claude_code&provider=claude_code")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(claude_response.status(), StatusCode::OK);
    let claude_body = claude_response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes();
    let claude_payload: serde_json::Value = serde_json::from_slice(&claude_body).unwrap();
    assert!(claude_payload["models"].as_array().unwrap().len() > 1);
}

/// Helper to build a router with a mock HTTP client for testing.
fn router_with_mock(db: Arc<Mutex<BoardDatabase>>, http: Arc<dyn HttpFetch>) -> axum::Router {
    symposium::board::api::router_with_events(
        db,
        symposium::board::events::BoardEventHub::default(),
        Arc::new(Mutex::new(Vec::new())),
        symposium::board::run_control::RunCancellationRegistry::default(),
        symposium::board::agent_types::default_marketplace_path(),
        std::path::PathBuf::new(),
        Arc::new(std::sync::atomic::AtomicBool::new(false)),
        http,
    )
}
