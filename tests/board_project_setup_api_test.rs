//! Tests for project setup API endpoints.

use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, Arc, Mutex},
};

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use tower::ServiceExt;

use symposium::board::{
    api, db::BoardDatabase, events::BoardEventHub, run_control::RunCancellationRegistry, setup,
};
use symposium::http::MockFetch;

fn setup_test_db() -> (tempfile::TempDir, Arc<Mutex<BoardDatabase>>) {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join(".symposium").join("symposium.db");
    let db = BoardDatabase::open_or_init(&db_path, dir.path()).unwrap();
    (dir, Arc::new(Mutex::new(db)))
}

fn test_app(dir: &tempfile::TempDir, db: Arc<Mutex<BoardDatabase>>) -> axum::Router {
    api::router_with_events(
        db,
        BoardEventHub::default(),
        Arc::new(Mutex::new(Vec::new())),
        RunCancellationRegistry::default(),
        PathBuf::from("agents/marketplace"),
        dir.path().to_path_buf(),
        Arc::new(AtomicBool::new(false)),
        Arc::new(MockFetch::new()),
    )
}

#[tokio::test]
async fn setup_status_reports_missing_context_and_agent() {
    let (dir, db) = setup_test_db();
    let app = test_app(&dir, db);

    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/project/setup")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let status: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(status["has_context"], false);
    assert_eq!(status["has_agents_md"], false);
    assert_eq!(status["has_project_manager"], false);
    assert_eq!(status["skipped"], false);
    assert_eq!(status["complete"], false);
}

#[tokio::test]
async fn skip_endpoint_persists_dismissal() {
    let (dir, db) = setup_test_db();
    let app = test_app(&dir, db.clone());

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/project/setup/skip")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    // Verify skipped flag persisted
    let skipped = db.lock().unwrap().setup_skipped().unwrap();
    assert!(skipped);
}

#[tokio::test]
async fn context_generation_creates_files_and_agent() {
    let (dir, db) = setup_test_db();
    let app = test_app(&dir, db.clone());

    let payload = serde_json::json!({
        "goal": "Build a task management application",
        "project_name": "TaskApp"
    });

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/project/setup/context")
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let status: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(status["has_context"], true);
    assert_eq!(status["has_agents_md"], true);
    assert_eq!(status["has_project_manager"], true);
    assert_eq!(status["complete"], true);

    // Verify context files on disk
    assert!(dir.path().join("context/project-overview.md").is_file());
    assert!(dir.path().join("context/architecture.md").is_file());
    assert!(dir.path().join("context/code-standards.md").is_file());
    assert!(dir.path().join("context/ai-workflow-rules.md").is_file());
    assert!(dir.path().join("context/ui-context.md").is_file());
    assert!(dir.path().join("context/progress-tracker.md").is_file());
    assert!(dir.path().join("AGENTS.md").is_file());

    // Verify project manager agent in DB
    assert!(db.lock().unwrap().has_project_manager_agent().unwrap());

    // Verify skip was cleared
    assert!(!db.lock().unwrap().setup_skipped().unwrap());
}

#[tokio::test]
async fn existing_context_files_are_not_overwritten() {
    let (dir, db) = setup_test_db();

    // Pre-create a context file with custom content
    let context_dir = dir.path().join("context");
    std::fs::create_dir_all(&context_dir).unwrap();
    std::fs::write(context_dir.join("project-overview.md"), "custom content").unwrap();

    let app = test_app(&dir, db.clone());

    let payload = serde_json::json!({
        "goal": "Build something new"
    });

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/project/setup/context")
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    // Verify the pre-existing file was not overwritten
    let content = std::fs::read_to_string(context_dir.join("project-overview.md")).unwrap();
    assert_eq!(content, "custom content");
}

#[tokio::test]
async fn project_manager_agent_is_created_as_normal_record() {
    let (dir, db) = setup_test_db();

    // Create the project manager through the DB helper
    db.lock().unwrap().create_project_manager_agent().unwrap();

    // Verify it shows up in the agents list
    let agents = db.lock().unwrap().agents().unwrap();
    let pm = agents.iter().find(|a| a.id == "project-manager");
    assert!(pm.is_some());
    let pm = pm.unwrap();
    assert_eq!(pm.name, "Project Manager");
    assert!(pm.enabled);
    assert!(pm.system_prompt.is_some());

    // Suppress unused dir warning
    drop(dir);
}

#[tokio::test]
async fn setup_with_existing_agent_designates_it_as_project_manager() {
    let (dir, db) = setup_test_db();

    // Create an agent via the API first
    let app = test_app(&dir, db.clone());
    let create_payload = serde_json::json!({
        "name": "My Agent",
        "runner": "codex_app_server",
        "provider": "codex_app_server",
        "command": "codex app-server --full-auto"
    });
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/agents")
                .header("content-type", "application/json")
                .body(Body::from(create_payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);

    let agents = db.lock().unwrap().agents().unwrap();
    let agent_id = agents[0].id.clone();

    // Now run setup specifying that agent as project manager
    let app = test_app(&dir, db.clone());
    let payload = serde_json::json!({
        "goal": "Build something cool",
        "project_manager_id": agent_id
    });
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/project/setup/context")
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let status: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(status["has_project_manager"], true);

    // Verify the existing agent was designated as project manager
    let agents = db.lock().unwrap().agents().unwrap();
    let pm = agents.iter().find(|a| a.id == agent_id);
    assert!(pm.is_some());
    let pm = pm.unwrap();
    assert_eq!(pm.agent_type.as_deref(), Some("project-manager"));
    assert!(pm.system_prompt.is_some());
}

#[tokio::test]
async fn setup_creates_fill_context_ticket() {
    let (dir, db) = setup_test_db();
    let app = test_app(&dir, db.clone());

    let payload = serde_json::json!({
        "goal": "Build a task management application"
    });

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/project/setup/context")
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    // Verify a setup ticket was created
    let tickets = db.lock().unwrap().tickets().unwrap();
    let setup_ticket = tickets
        .iter()
        .find(|t| t.labels.contains(&"setup".to_string()));
    assert!(setup_ticket.is_some());
    let ticket = setup_ticket.unwrap();
    assert_eq!(ticket.title, "Fill in project context files");
    assert_eq!(ticket.state, "Todo");
    assert_eq!(ticket.assigned_agent.as_deref(), Some("project-manager"));
    assert!(ticket
        .description
        .as_ref()
        .unwrap()
        .contains("placeholder content"));
}

#[tokio::test]
async fn setup_does_not_create_duplicate_ticket() {
    let (dir, db) = setup_test_db();

    let payload = serde_json::json!({
        "goal": "Build a task management application"
    });

    // Call setup twice with fresh app instances
    for _ in 0..2 {
        let app = test_app(&dir, db.clone());
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/project/setup/context")
                    .header("content-type", "application/json")
                    .body(Body::from(payload.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    // Only one setup ticket should exist
    let tickets = db.lock().unwrap().tickets().unwrap();
    let setup_tickets: Vec<_> = tickets
        .iter()
        .filter(|t| t.labels.contains(&"setup".to_string()))
        .collect();
    assert_eq!(setup_tickets.len(), 1);
}

#[tokio::test]
async fn setup_with_rich_input_fills_templates() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join(".symposium").join("symposium.db");
    let db = BoardDatabase::open_or_init(&db_path, dir.path()).unwrap();

    let input = setup::ProjectSetupInput {
        goal: "Build a task management application".into(),
        project_name: Some("TaskApp".into()),
        target_audience: Some("Solo developers and small teams".into()),
        tech_stack: Some("Rust with Tokio, SQLite, React".into()),
        constraints: Some("Must work offline".into()),
        project_manager_id: None,
    };

    setup::generate_setup(dir.path(), &db, &input).unwrap();

    // Verify target_audience appears in project-overview.md
    let overview = std::fs::read_to_string(dir.path().join("context/project-overview.md")).unwrap();
    assert!(overview.contains("Solo developers and small teams"));

    // Verify tech_stack appears in architecture.md
    let arch = std::fs::read_to_string(dir.path().join("context/architecture.md")).unwrap();
    assert!(arch.contains("Rust with Tokio, SQLite, React"));

    // Verify constraints appears in architecture.md
    assert!(arch.contains("Must work offline"));

    // Verify ticket description includes all fields
    let tickets = db.tickets().unwrap();
    let setup_ticket = tickets
        .iter()
        .find(|t| t.labels.contains(&"setup".to_string()))
        .unwrap();
    let desc = setup_ticket.description.as_ref().unwrap();
    assert!(desc.contains("Build a task management application"));
    assert!(desc.contains("Solo developers and small teams"));
    assert!(desc.contains("Rust with Tokio, SQLite, React"));
    assert!(desc.contains("Must work offline"));
}
