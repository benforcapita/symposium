use std::collections::HashMap;

use symposium::{
    agent::select_runtime_for_issue,
    config::{AgentDefinition, AgentRegistryConfig, DispatchConfig},
    domain::Issue,
};

#[test]
fn label_rule_wins_over_state_and_default() {
    let issue = Issue::builder("issue-1", "MT-649", "Build it", "In Progress")
        .labels(vec!["local"])
        .build();
    let dispatch = DispatchConfig {
        default_agent: Some("claude".into()),
        agent_by_label: HashMap::from([("local".into(), "local_ollama".into())]),
        agent_by_state: HashMap::from([("in progress".into(), "codex".into())]),
    };
    let registry = AgentRegistryConfig {
        default: "claude".into(),
        definitions: HashMap::from([
            (
                "claude".into(),
                AgentDefinition::minimal("claude_code", "claude"),
            ),
            (
                "codex".into(),
                AgentDefinition::minimal("codex_app_server", "codex app-server"),
            ),
            (
                "local_ollama".into(),
                AgentDefinition::minimal_ollama("http://localhost:11434", "qwen2.5-coder:32b"),
            ),
        ]),
    };

    assert_eq!(
        select_runtime_for_issue(&issue, &dispatch, &registry).unwrap(),
        "local_ollama"
    );
}

#[test]
fn state_rule_wins_over_default() {
    let issue = Issue::builder("issue-1", "MT-649", "Build it", "In Progress").build();
    let dispatch = DispatchConfig {
        default_agent: Some("claude".into()),
        agent_by_label: HashMap::new(),
        agent_by_state: HashMap::from([("in progress".into(), "codex".into())]),
    };
    let registry = AgentRegistryConfig {
        default: "claude".into(),
        definitions: HashMap::from([
            (
                "claude".into(),
                AgentDefinition::minimal("claude_code", "claude"),
            ),
            (
                "codex".into(),
                AgentDefinition::minimal("codex_app_server", "codex app-server"),
            ),
        ]),
    };

    assert_eq!(
        select_runtime_for_issue(&issue, &dispatch, &registry).unwrap(),
        "codex"
    );
}
