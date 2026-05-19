use std::sync::{Arc, Mutex};

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use symposium::board::{db::BoardDatabase, server};
use tempfile::tempdir;
use tower::ServiceExt;

#[test]
fn embedded_frontend_has_board_root() {
    let html = server::embedded_index_html();

    assert!(html.contains("Symposium Board"));
    assert!(html.contains("id=\"root\""));
}

#[tokio::test]
async fn board_server_serves_frontend_at_root() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let app = server::router(Arc::new(Mutex::new(db)));

    let response = app
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let html = String::from_utf8(body.to_vec()).unwrap();
    assert!(html.contains("Symposium Board"));
}
