use std::time::{Duration, Instant};
use symposium::{
    domain::Issue,
    orchestrator::{OrchestratorState, WorkerExitReason},
};

#[test]
fn normal_worker_exit_schedules_one_second_continuation_retry() {
    let issue = Issue::builder("issue-1", "MT-649", "Build it", "Todo").build();
    let mut state = OrchestratorState::for_test();
    state.mark_running(issue.clone(), "claude");

    state.on_worker_exit("issue-1", WorkerExitReason::Normal, Instant::now());

    let retry = state.retry_attempts.get("issue-1").unwrap();
    assert_eq!(retry.attempt, 1);
    assert_eq!(retry.delay, Duration::from_millis(1000));
}

#[test]
fn abnormal_worker_exit_uses_capped_exponential_backoff() {
    let issue = Issue::builder("issue-1", "MT-649", "Build it", "Todo").build();
    let mut state = OrchestratorState::for_test();
    state.max_retry_backoff = Duration::from_millis(25_000);
    state.mark_running_with_retry_attempt(issue, "claude", 2);

    state.on_worker_exit(
        "issue-1",
        WorkerExitReason::Failed("boom".into()),
        Instant::now(),
    );

    let retry = state.retry_attempts.get("issue-1").unwrap();
    assert_eq!(retry.attempt, 3);
    assert_eq!(retry.delay, Duration::from_millis(25_000));
}
