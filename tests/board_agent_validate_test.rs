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
async fn api_validates_shell_agent_without_saving() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    // Validate a shell agent with "echo" command (should be healthy)
    let validate_request = Request::builder()
        .method("POST")
        .uri("/api/agents/validate")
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

    let response = app.clone().oneshot(validate_request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let health: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(health["status"], "healthy");

    // Verify NO agent was saved
    let list_request = Request::builder()
        .uri("/api/agents")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(list_request).await.unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let agents: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(agents.len(), 0);
}
