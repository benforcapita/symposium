use std::sync::{Arc, Mutex};

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use serde_json::json;
use symposium::board::{api::router, db::BoardDatabase};
use tempfile::tempdir;
use tower::ServiceExt;

#[tokio::test]
async fn api_rejects_template_with_unknown_field_type() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = router(Arc::new(Mutex::new(db)));

    let request = Request::builder()
        .method("POST")
        .uri("/api/templates")
        .header("content-type", "application/json")
        .body(Body::from(
            json!({"name":"Bad","fields":[{"name":"x","type":"mystery"}]}).to_string(),
        ))
        .unwrap();

    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}
