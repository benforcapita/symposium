use std::{env, fs};

use symposium::{
    config::{ConfigError, EffectiveConfig},
    workflow::load_workflow,
};
use tempfile::tempdir;

#[test]
fn applies_defaults_and_legacy_codex_runtime() {
    env::set_var("LINEAR_API_KEY", "secret");
    let dir = tempdir().unwrap();
    let path = dir.path().join("WORKFLOW.md");
    fs::write(
        &path,
        "---\ntracker:\n  kind: linear\n  api_key: $LINEAR_API_KEY\n  project_slug: core\n---\nPrompt\n",
    )
    .unwrap();
    let workflow = load_workflow(&path).unwrap();

    let config = EffectiveConfig::from_workflow(&workflow).unwrap();

    assert_eq!(config.polling.interval_ms, 30_000);
    assert_eq!(config.tracker.kind, "linear");
    assert_eq!(config.tracker.api_key.unwrap().expose_for_test(), "secret");
    assert_eq!(config.tracker.project_slug.as_deref(), Some("core"));
    assert!(config.tracker.database_path.is_none());
    assert_eq!(config.agents.default, "codex");
    assert_eq!(config.agents.definitions["codex"].kind, "codex_app_server");
}

#[test]
fn parses_multi_agent_registry_and_dispatch_rules() {
    env::set_var("LINEAR_API_KEY", "secret");
    let dir = tempdir().unwrap();
    let path = dir.path().join("WORKFLOW.md");
    fs::write(
        &path,
        r#"---
tracker:
  kind: linear
  api_key: $LINEAR_API_KEY
  project_slug: core
workspace:
  root: ./workspaces
agents:
  default: claude
  definitions:
    claude:
      kind: claude_code
      command: claude
    local_ollama:
      kind: ollama
      endpoint: http://localhost:11434
      model: qwen2.5-coder:32b
dispatch:
  default_agent: claude
  agent_by_label:
    local: local_ollama
agent:
  max_concurrent_agents_by_runtime:
    claude: 2
---
Prompt
"#,
    )
    .unwrap();
    let workflow = load_workflow(&path).unwrap();

    let config = EffectiveConfig::from_workflow(&workflow).unwrap();

    assert_eq!(config.workspace.root, dir.path().join("workspaces"));
    assert_eq!(config.agents.default, "claude");
    assert_eq!(config.dispatch.agent_by_label["local"], "local_ollama");
    assert_eq!(config.agent.max_concurrent_agents_by_runtime["claude"], 2);
}

#[test]
fn missing_project_slug_fails_validation() {
    env::set_var("LINEAR_API_KEY", "secret");
    let dir = tempdir().unwrap();
    let path = dir.path().join("WORKFLOW.md");
    fs::write(
        &path,
        "---\ntracker:\n  kind: linear\n  api_key: $LINEAR_API_KEY\n---\nPrompt\n",
    )
    .unwrap();
    let workflow = load_workflow(&path).unwrap();

    let err = EffectiveConfig::from_workflow(&workflow).unwrap_err();

    assert!(matches!(err, ConfigError::MissingTrackerProjectSlug));
}

#[test]
fn empty_env_secret_is_missing() {
    env::set_var("EMPTY_LINEAR_KEY", "");
    let dir = tempdir().unwrap();
    let path = dir.path().join("WORKFLOW.md");
    fs::write(
        &path,
        "---\ntracker:\n  kind: linear\n  api_key: $EMPTY_LINEAR_KEY\n  project_slug: core\n---\nPrompt\n",
    )
    .unwrap();
    let workflow = load_workflow(&path).unwrap();

    let err = EffectiveConfig::from_workflow(&workflow).unwrap_err();

    assert!(matches!(err, ConfigError::MissingTrackerApiKey));
}

#[test]
fn parses_local_board_tracker_without_api_key() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("WORKFLOW.md");
    fs::write(
        &path,
        "---\ntracker:\n  kind: local_board\n  database_path: ./.symposium/symposium.db\ncodex:\n  command: codex app-server\n---\nPrompt\n",
    )
    .unwrap();
    let workflow = load_workflow(&path).unwrap();

    let config = EffectiveConfig::from_workflow(&workflow).unwrap();

    assert_eq!(config.tracker.kind, "local_board");
    assert_eq!(
        config.tracker.database_path.unwrap(),
        dir.path().join(".symposium/symposium.db")
    );
    assert!(config.tracker.api_key.is_none());
    assert!(config.tracker.project_slug.is_none());
}
