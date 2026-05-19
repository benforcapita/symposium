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
async fn api_ask_ticket_question_returns_answer_or_fallback() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    // Create a ticket first
    let create = Request::builder()
        .method("POST")
        .uri("/api/tickets")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"title":"Test ticket","state":"Todo","description":"A test description"})
                .to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(create).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let ticket: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let ticket_id = ticket["id"].as_str().unwrap().to_string();

    // Ask a question — no Ollama agent configured, so should return fallback
    let ask = Request::builder()
        .method("POST")
        .uri(format!("/api/tickets/{}/ask", ticket_id))
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"question":"What is this ticket about?"}).to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(ask).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let ask_body = response.into_body().collect().await.unwrap().to_bytes();
    let ask_json: serde_json::Value = serde_json::from_slice(&ask_body).unwrap();
    // Should return an answer field (fallback message since no Ollama agent)
    assert!(ask_json["answer"]
        .as_str()
        .unwrap()
        .contains("No Ollama agent"));
}

#[tokio::test]
async fn api_ask_ticket_question_rejects_empty_question() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    // Create a ticket
    let create = Request::builder()
        .method("POST")
        .uri("/api/tickets")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"title":"Test","state":"Todo"}).to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(create).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let ticket: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let ticket_id = ticket["id"].as_str().unwrap().to_string();

    // Ask with empty question
    let ask = Request::builder()
        .method("POST")
        .uri(format!("/api/tickets/{}/ask", ticket_id))
        .header("content-type", "application/json")
        .body(Body::from(json!({"question":"   "}).to_string()))
        .unwrap();
    let response = app.clone().oneshot(ask).await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn api_ask_ticket_question_rejects_unknown_ticket() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    // Ask about a ticket that doesn't exist
    let ask = Request::builder()
        .method("POST")
        .uri("/api/tickets/nonexistent/ask")
        .header("content-type", "application/json")
        .body(Body::from(json!({"question":"What is this?"}).to_string()))
        .unwrap();
    let response = app.clone().oneshot(ask).await.unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
