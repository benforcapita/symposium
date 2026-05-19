use std::time::Duration;

use symposium::{
    agent::{claude_code::ClaudeCodeRunner, AgentRunRequest, AgentRunner},
    config::AgentDefinition,
    domain::Issue,
};
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

#[cfg(unix)]
fn make_executable(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(path, permissions).unwrap();
}

#[tokio::test]
async fn claude_runner_passes_selected_model_to_command() {
    let workspace = tempdir().unwrap();
    let script = workspace.path().join("fake-claude");
    let output = workspace.path().join("args.txt");
    std::fs::write(
        &script,
        format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > {}\n", output.display()),
    )
    .unwrap();
    #[cfg(unix)]
    make_executable(&script);

    let mut definition = AgentDefinition::minimal("claude_code", &script.to_string_lossy());
    definition.model = Some("claude-sonnet-4-5".into());
    let request = AgentRunRequest::for_test(
        "claude",
        definition,
        Issue::builder("issue-1", "MT-649", "Build it", "Todo").build(),
        workspace.path().to_path_buf(),
        "hello claude".into(),
        Duration::from_secs(2),
    );

    ClaudeCodeRunner::default()
        .run(
            request,
            tokio::sync::mpsc::unbounded_channel().0,
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "--print\n--dangerously-skip-permissions\n--model\nclaude-sonnet-4-5\n"
    );
}
