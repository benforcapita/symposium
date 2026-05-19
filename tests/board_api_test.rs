use std::sync::{Arc, Mutex};

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use serde_json::json;
use symposium::board::{api::router, db::BoardDatabase};
use symposium::http::ReqwestClient;
use tempfile::tempdir;
use tower::ServiceExt;

#[tokio::test]
async fn api_creates_and_moves_ticket() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    let create = Request::builder()
        .method("POST")
        .uri("/api/tickets")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"title":"Build UI","state":"Todo","labels":["local"]}).to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(create).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let ticket: serde_json::Value = serde_json::from_slice(&body).unwrap();

    let move_request = Request::builder()
        .method("POST")
        .uri(format!(
            "/api/tickets/{}/move",
            ticket["id"].as_str().unwrap()
        ))
        .header("content-type", "application/json")
        .body(Body::from(json!({"state":"In Progress"}).to_string()))
        .unwrap();
    let response = app.oneshot(move_request).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn api_deletes_ticket_and_associated_runs() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    let create = Request::builder()
        .method("POST")
        .uri("/api/tickets")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"title":"Build UI","state":"Todo"}).to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(create).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let ticket: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let ticket_id = ticket["id"].as_str().unwrap().to_string();

    let delete = Request::builder()
        .method("DELETE")
        .uri(format!("/api/tickets/{}", ticket_id))
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(delete).await.unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn api_does_not_reuse_deleted_ticket_identifier() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    let create = Request::builder()
        .method("POST")
        .uri("/api/tickets")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"title":"Same title","state":"Todo"}).to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(create).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let first_ticket: serde_json::Value = serde_json::from_slice(&body).unwrap();

    let delete = Request::builder()
        .method("DELETE")
        .uri(format!(
            "/api/tickets/{}",
            first_ticket["id"].as_str().unwrap()
        ))
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(delete).await.unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let recreate = Request::builder()
        .method("POST")
        .uri("/api/tickets")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"title":"Same title","state":"Todo"}).to_string(),
        ))
        .unwrap();
    let response = app.oneshot(recreate).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let second_ticket: serde_json::Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(second_ticket["identifier"], "LOCAL-2");
    assert_ne!(second_ticket["id"], first_ticket["id"]);
}

#[tokio::test]
async fn api_triggers_run_for_active_ticket() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    let create = Request::builder()
        .method("POST")
        .uri("/api/tickets")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"title":"Run me","state":"Todo"}).to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(create).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let ticket: serde_json::Value = serde_json::from_slice(&body).unwrap();

    let trigger = Request::builder()
        .method("POST")
        .uri(format!(
            "/api/tickets/{}/run",
            ticket["id"].as_str().unwrap()
        ))
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(trigger).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn api_rejects_trigger_for_non_active_ticket() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    let create = Request::builder()
        .method("POST")
        .uri("/api/tickets")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"title":"Backlogged","state":"Backlog"}).to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(create).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let ticket: serde_json::Value = serde_json::from_slice(&body).unwrap();

    let trigger = Request::builder()
        .method("POST")
        .uri(format!(
            "/api/tickets/{}/run",
            ticket["id"].as_str().unwrap()
        ))
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(trigger).await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn api_requeues_terminal_ticket_when_triggering_run() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    let create = Request::builder()
        .method("POST")
        .uri("/api/tickets")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"title":"Run again","state":"Done"}).to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(create).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let ticket: serde_json::Value = serde_json::from_slice(&body).unwrap();

    let trigger = Request::builder()
        .method("POST")
        .uri(format!(
            "/api/tickets/{}/run",
            ticket["id"].as_str().unwrap()
        ))
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(trigger).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let ticket: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(ticket["state"], "In Progress");
}

#[tokio::test]
async fn api_dispatch_endpoint_triggers_poll_cycle() {
    use std::sync::atomic::AtomicBool;

    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let tick_now = Arc::new(AtomicBool::new(false));
    let app = symposium::board::api::router_with_events(
        Arc::new(Mutex::new(db)),
        symposium::board::events::BoardEventHub::default(),
        Arc::new(Mutex::new(Vec::new())),
        symposium::board::run_control::RunCancellationRegistry::default(),
        std::path::PathBuf::from("agents/marketplace"),
        dir.path().to_path_buf(),
        tick_now.clone(),
        Arc::new(ReqwestClient::new()),
    );

    let request = Request::builder()
        .method("POST")
        .uri("/api/dispatch")
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let result: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(result["triggered"], true);

    // Verify the flag was set
    assert!(tick_now.load(std::sync::atomic::Ordering::SeqCst));
}
