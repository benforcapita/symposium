use std::process::Command;

use std::collections::HashMap;

use symposium::{
    agent::shell::ShellRunner,
    board::{db::BoardDatabase, models::LocalTicket, tracker::LocalBoardTracker},
    config::{AgentDefinition, AgentRegistryConfig, DispatchConfig},
    orchestrator::{Orchestrator, OrchestratorConfig},
};
use tempfile::tempdir;

#[test]
fn local_board_init_creates_database_without_linear() {
    let dir = tempdir().unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_symposium"))
        .current_dir(dir.path())
        .args(["board", "--init"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(dir.path().join(".symposium/symposium.db").exists());
}

#[tokio::test]
async fn local_board_ticket_dispatches_to_shell_runner() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join(".symposium/symposium.db");
    let output_path = dir.path().join("output.txt");
    let db = BoardDatabase::open_or_init(&db_path, dir.path()).unwrap();
    db.upsert_ticket(&LocalTicket::new("LOCAL-1", "Run local ticket", "Todo"))
        .unwrap();

    let tracker = LocalBoardTracker::open(&db_path).unwrap();
    let runner = ShellRunner::default();
    let registry = AgentRegistryConfig {
        default: "shell".into(),
        definitions: HashMap::from([(
            "shell".into(),
            AgentDefinition::minimal("shell", &format!("cat > {}", output_path.to_string_lossy())),
        )]),
    };
    let dispatch = DispatchConfig {
        default_agent: Some("shell".into()),
        agent_by_label: HashMap::new(),
        agent_by_state: HashMap::new(),
    };
    let mut orchestrator = Orchestrator::new(
        tracker,
        runner,
        OrchestratorConfig {
            workspace_root: None,
            before_run: None,
            after_run: None,
            active_states: vec!["Todo".into(), "In Progress".into()],
            terminal_states: vec!["Done".into()],
            global_slots: 1,
            max_by_state: HashMap::new(),
            max_by_runtime: HashMap::new(),
            auto_progress: Some(symposium::orchestrator::AutoProgressConfig {
                from: "Todo".into(),
                to: "In Progress".into(),
                done: "Done".into(),
            }),
            registry,
            dispatch,
            prompt_template: "{{ issue.identifier }}".into(),
            flat_workspace: false,
        },
    );

    // tick_once dispatches the run as a background task (PF-8 concurrent
    // dispatch). Call it once to dispatch, then poll until the completion
    // is drained and the output file appears.
    orchestrator.tick_once().await.unwrap();

    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        // Drain completions by calling tick_once again.
        orchestrator.tick_once().await.unwrap();

        if output_path.exists() {
            break;
        }

        if tokio::time::Instant::now() >= deadline {
            panic!(
                "output file not created within 5s: {}",
                output_path.display()
            );
        }

        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    assert_eq!(std::fs::read_to_string(&output_path).unwrap(), "LOCAL-1");

    // Verify ticket auto-progressed through states
    let db = BoardDatabase::open_existing(&db_path).unwrap();
    let tickets = db.tickets().unwrap();
    assert_eq!(tickets[0].state, "Done");
}
