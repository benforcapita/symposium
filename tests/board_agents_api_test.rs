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
async fn api_rejects_ollama_agent_without_endpoint() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    let request = Request::builder()
        .method("POST")
        .uri("/api/agents")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"name":"local","runner":"ollama","provider":"ollama","model":"qwen2.5-coder"})
                .to_string(),
        ))
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn api_can_toggle_agent_enabled() {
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
                "name": "toggle-shell",
                "runner": "shell",
                "provider": "none",
                "command": "echo"
            })
            .to_string(),
        ))
        .unwrap();

    let response = app.clone().oneshot(create_request).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    // 2. Verify initially enabled
    let list_request = Request::builder()
        .uri("/api/agents")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(list_request).await.unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let agents: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(agents[0]["enabled"], true);

    // 3. Disable the agent
    let patch_request = Request::builder()
        .method("PATCH")
        .uri("/api/agents/toggle-shell")
        .header("content-type", "application/json")
        .body(Body::from(json!({"enabled": false}).to_string()))
        .unwrap();
    let response = app.clone().oneshot(patch_request).await.unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    // 4. Verify disabled
    let list_request = Request::builder()
        .uri("/api/agents")
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(list_request).await.unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let agents: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(agents[0]["enabled"], false);
}

#[tokio::test]
async fn api_accepts_claude_agent_with_matching_provider_and_model() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    let request = Request::builder()
        .method("POST")
        .uri("/api/agents")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "name": "claude",
                "runner": "claude_code",
                "provider": "claude_code",
                "command": "claude",
                "model": "claude-sonnet-4-5"
            })
            .to_string(),
        ))
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let payload: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(payload["runner"], "claude_code");
    assert_eq!(payload["provider"], "claude_code");
    assert_eq!(payload["model"], "claude-sonnet-4-5");
}

#[tokio::test]
async fn api_delete_agent_is_idempotent() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    // Deleting a non-existent agent returns 204 (idempotent)
    let delete_request = Request::builder()
        .method("DELETE")
        .uri("/api/agents/nonexistent")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(delete_request).await.unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    // Create and then delete
    let create_request = Request::builder()
        .method("POST")
        .uri("/api/agents")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({
                "name": "temp-shell",
                "runner": "shell",
                "provider": "none",
                "command": "echo"
            })
            .to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(create_request).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    let delete_request = Request::builder()
        .method("DELETE")
        .uri("/api/agents/temp-shell")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(delete_request).await.unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    // Delete again — returns 204 (idempotent)
    let delete_request = Request::builder()
        .method("DELETE")
        .uri("/api/agents/temp-shell")
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(delete_request).await.unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn api_delete_agent_removes_from_list() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    // Create an agent
    let create = Request::builder()
        .method("POST")
        .uri("/api/agents")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"name":"frontend","runner":"shell","provider":"none","command":"echo"})
                .to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(create).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    // Verify agent appears in list
    let list = Request::builder()
        .uri("/api/agents")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(list).await.unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let agents: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0]["id"], "frontend");

    // Delete the agent
    let delete = Request::builder()
        .method("DELETE")
        .uri("/api/agents/frontend")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(delete).await.unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    // Verify agent is gone from list
    let list = Request::builder()
        .uri("/api/agents")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(list).await.unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let agents: Vec<serde_json::Value> = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        agents.len(),
        0,
        "agent should be removed from list after deletion"
    );

    // Verify PATCH on deleted agent returns 404
    let patch = Request::builder()
        .method("PATCH")
        .uri("/api/agents/frontend")
        .header("content-type", "application/json")
        .body(Body::from(json!({"enabled": false}).to_string()))
        .unwrap();
    let response = app.clone().oneshot(patch).await.unwrap();
    assert_eq!(
        response.status(),
        StatusCode::NOT_FOUND,
        "PATCH on deleted agent should return 404"
    );

    // Verify DELETE on already-deleted agent returns 404
    let delete_again = Request::builder()
        .method("DELETE")
        .uri("/api/agents/frontend")
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(delete_again).await.unwrap();
    assert_eq!(
        response.status(),
        StatusCode::NO_CONTENT,
        "DELETE on non-existent agent is idempotent (204)"
    );
}
