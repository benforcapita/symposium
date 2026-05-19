use std::time::Duration;
use symposium::{
    agent::{codex_app_server::CodexAppServerRunner, AgentRunRequest, AgentRunner},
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
async fn codex_runner_rejects_empty_command_before_launch() {
    let workspace = tempdir().unwrap();
    let mut definition = AgentDefinition::minimal("codex_app_server", "");
    definition.command = Some("".into());
    let request = AgentRunRequest::for_test(
        "codex",
        definition,
        Issue::builder("issue-1", "MT-649", "Build it", "Todo").build(),
        workspace.path().to_path_buf(),
        "hello codex".into(),
        Duration::from_secs(2),
    );

    let err = CodexAppServerRunner::default()
        .run(
            request,
            tokio::sync::mpsc::unbounded_channel().0,
            CancellationToken::new(),
        )
        .await
        .unwrap_err();

    assert!(err.to_string().contains("missing codex command"));
}

#[tokio::test]
async fn codex_runner_passes_selected_model_to_command() {
    let workspace = tempdir().unwrap();
    let script = workspace.path().join("fake-codex");
    let output = workspace.path().join("args.txt");
    std::fs::write(
        &script,
        format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > {}\n", output.display()),
    )
    .unwrap();
    #[cfg(unix)]
    make_executable(&script);

    let mut definition = AgentDefinition::minimal("codex_app_server", &script.to_string_lossy());
    definition.model = Some("gpt-5.3-codex".into());
    let request = AgentRunRequest::for_test(
        "codex",
        definition,
        Issue::builder("issue-1", "MT-649", "Build it", "Todo").build(),
        workspace.path().to_path_buf(),
        "hello codex".into(),
        Duration::from_secs(2),
    );

    CodexAppServerRunner::default()
        .run(
            request,
            tokio::sync::mpsc::unbounded_channel().0,
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(
        std::fs::read_to_string(output).unwrap(),
        "--dangerously-bypass-approvals-and-sandbox\n--model\ngpt-5.3-codex\n"
    );
}
