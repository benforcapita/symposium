use chrono::{TimeZone, Utc};
use std::collections::HashSet;
use symposium::{
    domain::{BlockerRef, Issue},
    orchestrator::{should_dispatch, sort_for_dispatch, DispatchContext},
};

#[test]
fn sorts_by_priority_created_at_then_identifier() {
    let old = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
    let new = Utc.with_ymd_and_hms(2026, 1, 2, 0, 0, 0).unwrap();
    let a = Issue::builder("a", "MT-2", "A", "Todo")
        .created_at(new)
        .build();
    let b = Issue::builder("b", "MT-1", "B", "Todo")
        .created_at(old)
        .build();
    let mut c = Issue::builder("c", "MT-3", "C", "Todo")
        .created_at(new)
        .build();
    c.priority = Some(1);

    let sorted = sort_for_dispatch(vec![a, b, c]);

    assert_eq!(
        sorted
            .iter()
            .map(|i| i.identifier.as_str())
            .collect::<Vec<_>>(),
        vec!["MT-3", "MT-1", "MT-2"]
    );
}

#[test]
fn todo_with_non_terminal_blocker_is_not_dispatchable() {
    let issue = Issue::builder("issue-1", "MT-649", "Build it", "Todo")
        .blocked_by(vec![BlockerRef {
            id: None,
            identifier: Some("MT-1".into()),
            state: Some("In Progress".into()),
        }])
        .build();
    let context = DispatchContext::for_test(vec!["Todo"], vec!["Done"], 10);

    assert!(!should_dispatch(&issue, &context));
}

#[test]
fn claimed_issue_is_not_dispatchable() {
    let issue = Issue::builder("issue-1", "MT-649", "Build it", "Todo").build();
    let mut context = DispatchContext::for_test(vec!["Todo"], vec!["Done"], 10);
    context.claimed = HashSet::from(["issue-1".into()]);

    assert!(!should_dispatch(&issue, &context));
}
