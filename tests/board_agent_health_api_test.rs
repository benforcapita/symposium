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
async fn api_creates_agent_then_fetches_it_with_health() {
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

    // 2. Fetch all agents - should return the created agent
    let list_request = Request::builder()
        .uri("/api/agents")
        .body(Body::empty())
        .unwrap();

    let response = app.clone().oneshot(list_request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let agents: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0]["name"], "test-shell");
    assert_eq!(agents[0]["health_status"], "unknown"); // default health status

    // 3. Run health check on the agent
    let agent_id = agents[0]["id"].as_str().unwrap();
    let health_request = Request::builder()
        .method("PUT")
        .uri(format!("/api/agents/{}/health", agent_id))
        .body(Body::empty())
        .unwrap();

    let response = app.clone().oneshot(health_request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let health: serde_json::Value = serde_json::from_slice(&body).unwrap();

    // Should be healthy since "echo" exists on all systems
    assert_eq!(health["status"], "healthy");
    assert!(health["checked_at"].is_string());

    // 4. Fetch agents again - health status should now be "healthy"
    let list_request = Request::builder()
        .uri("/api/agents")
        .body(Body::empty())
        .unwrap();

    let response = app.oneshot(list_request).await.unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let agents: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(agents[0]["health_status"], "healthy");
}
