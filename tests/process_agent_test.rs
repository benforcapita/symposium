use std::time::Duration;

use symposium::{
    agent::{shell::ShellRunner, AgentRunRequest, AgentRunner},
    config::AgentDefinition,
    domain::Issue,
};
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn shell_runner_sends_prompt_to_stdin_and_uses_workspace_cwd() {
    let workspace = tempdir().unwrap();
    let output = workspace.path().join("prompt.txt");
    let definition = AgentDefinition::minimal("shell", &format!("cat > {}", output.display()));
    let request = AgentRunRequest::for_test(
        "opencode",
        definition,
        Issue::builder("issue-1", "MT-649", "Build it", "Todo").build(),
        workspace.path().to_path_buf(),
        "hello agent".into(),
        Duration::from_secs(2),
    );

    let outcome = ShellRunner::default()
        .run(
            request,
            tokio::sync::mpsc::unbounded_channel().0,
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert!(outcome.succeeded);
    assert_eq!(std::fs::read_to_string(output).unwrap(), "hello agent");
}

#[tokio::test]
async fn shell_runner_maps_nonzero_exit_to_error() {
    let workspace = tempdir().unwrap();
    let definition = AgentDefinition::minimal("shell", "exit 7");
    let request = AgentRunRequest::for_test(
        "opencode",
        definition,
        Issue::builder("issue-1", "MT-649", "Build it", "Todo").build(),
        workspace.path().to_path_buf(),
        "hello".into(),
        Duration::from_secs(2),
    );

    let err = ShellRunner::default()
        .run(
            request,
            tokio::sync::mpsc::unbounded_channel().0,
            CancellationToken::new(),
        )
        .await
        .unwrap_err();

    assert!(err.to_string().contains("exit status"));
}
