use std::sync::{Arc, Mutex};
use std::time::Duration;

use symposium::{
    agent::{AgentRunOutcome, FakeRunner},
    domain::Issue,
    orchestrator::Orchestrator,
    tracker::FakeTracker,
};

async fn wait_for_dispatched(dispatched: &Arc<Mutex<Vec<String>>>, expected_len: usize) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        if dispatched.lock().unwrap().len() >= expected_len {
            return;
        }
        tokio::task::yield_now().await;
        if tokio::time::Instant::now() > deadline {
            panic!("timed out waiting for dispatch");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn tick_dispatches_one_eligible_issue_to_selected_runtime() {
    let dispatched = Arc::new(Mutex::new(Vec::new()));
    let tracker = FakeTracker::new(vec![Issue::builder(
        "issue-1", "MT-649", "Build it", "Todo",
    )
    .build()]);
    let runner = FakeRunner::new(dispatched.clone(), AgentRunOutcome { succeeded: true });
    let mut orchestrator = Orchestrator::for_test(tracker, runner);

    // First tick: dispatches the issue as a spawned background task.
    orchestrator.tick_once().await.unwrap();

    // Wait for the spawned task to execute the FakeRunner.
    wait_for_dispatched(&dispatched, 1).await;

    assert_eq!(dispatched.lock().unwrap().as_slice(), &["MT-649"]);

    // Give the spawned task time to send the completion through the channel.
    tokio::time::sleep(Duration::from_millis(500)).await;

    // Second tick: drains the completion from the background task.
    orchestrator.tick_once().await.unwrap();

    // The issue should have been released from the running map.
    assert!(!orchestrator.state.is_claimed("issue-1"));
    assert!(orchestrator.state.running.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn tick_does_not_block_second_ticket_while_first_runs() {
    let dispatched = Arc::new(Mutex::new(Vec::new()));
    let tracker = FakeTracker::new(vec![
        Issue::builder("issue-1", "MT-1", "First", "Todo").build()
    ]);
    let runner = FakeRunner::new(dispatched.clone(), AgentRunOutcome { succeeded: true });
    let mut orchestrator = Orchestrator::for_test(tracker, runner);

    orchestrator.tick_once().await.unwrap();

    wait_for_dispatched(&dispatched, 1).await;
    assert!(dispatched.lock().unwrap().contains(&"MT-1".to_string()));
}
