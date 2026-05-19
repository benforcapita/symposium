use std::sync::{Arc, Mutex};

use symposium::{
    agent::{AgentRunRequest, AgentRunner},
    board::{
        db::BoardDatabase,
        events::BoardEventHub,
        models::{AgentConfigRecord, LocalTicket},
        poll::PersistingRunner,
        run_control::RunCancellationRegistry,
    },
    config::AgentDefinition,
    domain::Issue,
};
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

#[test]
fn run_status_updates_are_persisted() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();
    let ticket = LocalTicket::new("LOCAL-1", "Run me", "Todo");
    let agent = AgentConfigRecord::shell("shell", "cat");
    db.upsert_ticket(&ticket).unwrap();
    db.upsert_agent(&agent).unwrap();
    let run = db
        .create_run(&ticket.id, Some(&agent.id), "running", 1)
        .unwrap();

    db.update_run_status(&run.id, "completed").unwrap();

    assert_eq!(db.runs().unwrap()[0].status, "completed");
}

#[tokio::test]
async fn completed_agent_run_adds_ticket_comment_with_work_summary() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join(".symposium/symposium.db");
    let db = BoardDatabase::open_or_init(&db_path, dir.path()).unwrap();
    let ticket = LocalTicket::new("LOCAL-1", "Run me", "Todo");
    let agent =
        AgentConfigRecord::shell("shell", "printf 'created src/main.rs\\nupdated tests\\n'");
    db.upsert_ticket(&ticket).unwrap();
    db.upsert_agent(&agent).unwrap();

    let db = Arc::new(Mutex::new(db));
    let runner = PersistingRunner::new(
        db.clone(),
        BoardEventHub::default(),
        RunCancellationRegistry::default(),
    );
    let (events_tx, _events_rx) = tokio::sync::mpsc::unbounded_channel();
    let request = AgentRunRequest::new(
        agent.id.clone(),
        AgentDefinition::minimal("shell", agent.command.as_deref().unwrap()),
        Issue::builder(
            ticket.id.clone(),
            ticket.identifier.clone(),
            ticket.title.clone(),
            ticket.state.clone(),
        )
        .build(),
        1,
        dir.path().to_path_buf(),
        "work on ticket".into(),
    );

    runner
        .run(request, events_tx, CancellationToken::new())
        .await
        .unwrap();

    let comments = db.lock().unwrap().ticket_comments(&ticket.id).unwrap();
    assert_eq!(comments.len(), 1);
    assert_eq!(comments[0].author, "shell");
    assert!(comments[0].body.contains("completed attempt #1"));
    assert!(comments[0].body.contains("created src/main.rs"));
    assert!(comments[0].body.contains("updated tests"));
}
