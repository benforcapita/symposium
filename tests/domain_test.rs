use chrono::{DateTime, Utc};
use symposium::domain::{BlockerRef, Issue, NormalizedState};

#[test]
fn labels_are_normalized_to_lowercase() {
    let issue = Issue::builder("issue-1", "MT-649", "Build it", "Todo")
        .labels(vec!["Codex", "LOCAL"])
        .build();

    assert_eq!(issue.labels, vec!["codex", "local"]);
}

#[test]
fn state_comparisons_are_case_insensitive() {
    assert_eq!(
        NormalizedState::new("In Progress"),
        NormalizedState::new("in progress")
    );
}

#[test]
fn todo_blocker_is_active_when_blocker_state_is_not_terminal() {
    let issue = Issue::builder("issue-1", "MT-649", "Build it", "Todo")
        .blocked_by(vec![BlockerRef {
            id: Some("issue-0".into()),
            identifier: Some("MT-648".into()),
            state: Some("In Progress".into()),
        }])
        .build();

    assert!(issue.has_non_terminal_blocker(&["done", "closed"]));
}

#[test]
fn created_at_accepts_utc_timestamp() {
    let created_at: DateTime<Utc> = "2026-02-24T20:15:30Z".parse().unwrap();
    let issue = Issue::builder("issue-1", "MT-649", "Build it", "Todo")
        .created_at(created_at)
        .build();

    assert_eq!(issue.created_at.unwrap(), created_at);
}
