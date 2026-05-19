use symposium::{
    board::{db::BoardDatabase, models::LocalTicket, tracker::LocalBoardTracker},
    tracker::IssueTracker,
};
use tempfile::tempdir;

#[tokio::test]
async fn local_tracker_returns_only_active_candidate_tickets() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join(".symposium/symposium.db");
    let db = BoardDatabase::open_or_init(&db_path, dir.path()).unwrap();
    db.upsert_ticket(&LocalTicket::new("LOCAL-1", "Ready", "Todo"))
        .unwrap();
    db.upsert_ticket(&LocalTicket::new("LOCAL-2", "Finished", "Done"))
        .unwrap();

    let tracker = LocalBoardTracker::open(&db_path).unwrap();
    let issues = tracker.fetch_candidate_issues().await.unwrap();

    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].identifier, "LOCAL-1");
    assert_eq!(issues[0].state, "Todo");
}

#[tokio::test]
async fn local_tracker_maps_blocker_state_for_candidate_tickets() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join(".symposium/symposium.db");
    let db = BoardDatabase::open_or_init(&db_path, dir.path()).unwrap();
    let blocker = LocalTicket::new("LOCAL-1", "Blocker", "Todo");
    let mut blocked = LocalTicket::new("LOCAL-2", "Blocked", "Todo");
    blocked.blocked_by = vec![blocker.id.clone()];
    db.upsert_ticket(&blocker).unwrap();
    db.upsert_ticket(&blocked).unwrap();

    let tracker = LocalBoardTracker::open(&db_path).unwrap();
    let issues = tracker.fetch_candidate_issues().await.unwrap();
    let blocked_issue = issues
        .iter()
        .find(|issue| issue.identifier == "LOCAL-2")
        .unwrap();

    assert_eq!(blocked_issue.blocked_by.len(), 1);
    assert_eq!(
        blocked_issue.blocked_by[0].identifier.as_deref(),
        Some("LOCAL-1")
    );
    assert_eq!(blocked_issue.blocked_by[0].state.as_deref(), Some("Todo"));
}
