use std::sync::{Arc, Mutex};

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use serde_json::json;
use symposium::board::{api::router, db::BoardDatabase};
use tempfile::tempdir;
use tower::ServiceExt;

#[tokio::test]
async fn api_lists_agents_after_creation() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    // 1. Create a shell agent
    let create_request = Request::builder()
        .method("POST")
        .uri("/api/agents")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "name": "test-shell",
                "runner": "shell",
                "provider": "none",
                "command": "echo"
            })
            .to_string(),
        ))
        .unwrap();

    let response = app.clone().oneshot(create_request).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    // 2. GET /api/agents
    let list_request = Request::builder()
        .uri("/api/agents")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(list_request).await.unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8_lossy(&body);
    assert_eq!(status, StatusCode::OK, "body: {}", text);
    let agents: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0]["name"], "test-shell");
}
