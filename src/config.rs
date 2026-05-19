use std::{
    collections::HashMap,
    env, fmt,
    path::{Path, PathBuf},
};

use serde_yaml::{Mapping, Value};
use thiserror::Error;

use crate::workflow::WorkflowDefinition;

#[derive(Debug, Clone)]
pub struct EffectiveConfig {
    pub tracker: TrackerConfig,
    pub polling: PollingConfig,
    pub workspace: WorkspaceConfig,
    pub hooks: HooksConfig,
    pub agent: AgentConfig,
    pub agents: AgentRegistryConfig,
    pub dispatch: DispatchConfig,
}

#[derive(Debug, Clone)]
pub struct TrackerConfig {
    pub kind: String,
    pub endpoint: Option<String>,
    pub api_key: Option<SecretString>,
    pub project_slug: Option<String>,
    pub database_path: Option<PathBuf>,
    pub active_states: Vec<String>,
    pub terminal_states: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct PollingConfig {
    pub interval_ms: u64,
}

#[derive(Debug, Clone)]
pub struct WorkspaceConfig {
    pub root: PathBuf,
}

#[derive(Debug, Clone)]
pub struct HooksConfig {
    pub after_create: Vec<String>,
    pub before_run: Vec<String>,
    pub after_run: Vec<String>,
    pub before_remove: Vec<String>,
    pub timeout_ms: u64,
}

#[derive(Debug, Clone)]
pub struct AgentConfig {
    pub max_concurrent_agents: u64,
    pub max_turns: u64,
    pub max_retry_backoff_ms: u64,
    pub max_concurrent_agents_by_state: HashMap<String, u64>,
    pub max_concurrent_agents_by_runtime: HashMap<String, u64>,
}

#[derive(Debug, Clone)]
pub struct AgentRegistryConfig {
    pub default: String,
    pub definitions: HashMap<String, AgentDefinition>,
}

#[derive(Debug, Clone)]
pub struct AgentDefinition {
    pub kind: String,
    pub command: Option<String>,
    pub endpoint: Option<String>,
    pub model: Option<String>,
    pub max_turns: Option<u64>,
    pub turn_timeout_ms: Option<u64>,
    pub read_timeout_ms: Option<u64>,
    pub stall_timeout_ms: Option<u64>,
    pub system_prompt: Option<String>,
    pub extra: HashMap<String, Value>,
}

#[derive(Debug, Clone)]
pub struct DispatchConfig {
    pub default_agent: Option<String>,
    pub agent_by_label: HashMap<String, String>,
    pub agent_by_state: HashMap<String, String>,
}

#[derive(Clone)]
pub struct SecretString(String);

impl SecretString {
    pub fn new(value: String) -> Self {
        Self(value)
    }

    pub fn expose_for_test(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SecretString(***)")
    }
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("missing_tracker_kind")]
    MissingTrackerKind,
    #[error("unsupported_tracker_kind")]
    UnsupportedTrackerKind,
    #[error("missing_tracker_api_key")]
    MissingTrackerApiKey,
    #[error("missing_tracker_project_slug")]
    MissingTrackerProjectSlug,
    #[error("missing_tracker_database_path")]
    MissingTrackerDatabasePath,
    #[error("missing_codex_command")]
    MissingCodexCommand,
    #[error("invalid_config {0}")]
    InvalidConfig(String),
}

impl EffectiveConfig {
    pub fn from_workflow(workflow: &WorkflowDefinition) -> Result<Self, ConfigError> {
        let root = workflow
            .config
            .as_mapping()
            .ok_or_else(|| ConfigError::InvalidConfig("workflow config must be a map".into()))?;

        let tracker = parse_tracker(root, &workflow.path)?;
        let polling = parse_polling(root);
        let workspace = parse_workspace(root, &workflow.path)?;
        let hooks = parse_hooks(root);
        let agent = parse_agent(root);
        let agents = parse_agent_registry(root, agent.max_turns)?;
        let dispatch = parse_dispatch(root);

        Ok(Self {
            tracker,
            polling,
            workspace,
            hooks,
            agent,
            agents,
            dispatch,
        })
    }
}

impl AgentDefinition {
    pub fn minimal(kind: impl Into<String>, command: &str) -> Self {
        Self {
            kind: kind.into(),
            command: Some(command.into()),
            endpoint: None,
            model: None,
            max_turns: None,
            turn_timeout_ms: None,
            read_timeout_ms: None,
            stall_timeout_ms: None,
            system_prompt: None,
            extra: HashMap::new(),
        }
    }

    pub fn minimal_ollama(endpoint: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            kind: "ollama".into(),
            command: None,
            endpoint: Some(endpoint.into()),
            model: Some(model.into()),
            max_turns: None,
            turn_timeout_ms: None,
            read_timeout_ms: None,
            stall_timeout_ms: None,
            system_prompt: None,
            extra: HashMap::new(),
        }
    }
}

fn parse_tracker(root: &Mapping, workflow_path: &Path) -> Result<TrackerConfig, ConfigError> {
    let tracker = optional_mapping(root, "tracker");
    let kind = tracker
        .and_then(|mapping| string_at(mapping, "kind"))
        .and_then(non_empty)
        .ok_or(ConfigError::MissingTrackerKind)?
        .to_lowercase();

    if kind == "local_board" {
        let database_path = tracker
            .and_then(|mapping| string_at(mapping, "database_path"))
            .and_then(resolve_env_exact)
            .and_then(non_empty)
            .map(|path| resolve_workspace_path(&path, workflow_path))
            .ok_or(ConfigError::MissingTrackerDatabasePath)?;

        return Ok(TrackerConfig {
            kind,
            endpoint: None,
            api_key: None,
            project_slug: None,
            database_path: Some(database_path),
            active_states: tracker
                .and_then(|mapping| string_vec_at(mapping, "active_states"))
                .filter(|states| !states.is_empty())
                .unwrap_or_else(|| vec!["Todo".into(), "In Progress".into(), "Review".into()]),
            terminal_states: tracker
                .and_then(|mapping| string_vec_at(mapping, "terminal_states"))
                .filter(|states| !states.is_empty())
                .unwrap_or_else(|| vec!["Done".into()]),
        });
    }

    if kind != "linear" {
        return Err(ConfigError::UnsupportedTrackerKind);
    }

    let endpoint = tracker
        .and_then(|mapping| string_at(mapping, "endpoint"))
        .and_then(resolve_env_exact)
        .and_then(non_empty)
        .unwrap_or_else(|| "https://api.linear.app/graphql".into());

    let api_key = tracker
        .and_then(|mapping| string_at(mapping, "api_key"))
        .and_then(resolve_env_exact)
        .and_then(non_empty)
        .ok_or(ConfigError::MissingTrackerApiKey)?;

    let project_slug = tracker
        .and_then(|mapping| string_at(mapping, "project_slug"))
        .and_then(resolve_env_exact)
        .and_then(non_empty)
        .ok_or(ConfigError::MissingTrackerProjectSlug)?;

    let active_states = tracker
        .and_then(|mapping| string_vec_at(mapping, "active_states"))
        .filter(|states| !states.is_empty())
        .unwrap_or_else(|| vec!["Todo".into(), "In Progress".into()]);
    let terminal_states = tracker
        .and_then(|mapping| string_vec_at(mapping, "terminal_states"))
        .filter(|states| !states.is_empty())
        .unwrap_or_else(|| {
            vec![
                "Closed".into(),
                "Cancelled".into(),
                "Canceled".into(),
                "Duplicate".into(),
                "Done".into(),
            ]
        });

    Ok(TrackerConfig {
        kind,
        endpoint: Some(endpoint),
        api_key: Some(SecretString::new(api_key)),
        project_slug: Some(project_slug),
        database_path: None,
        active_states,
        terminal_states,
    })
}

fn parse_polling(root: &Mapping) -> PollingConfig {
    let interval_ms = optional_mapping(root, "polling")
        .and_then(|mapping| positive_u64_at(mapping, "interval_ms"))
        .unwrap_or(30_000);

    PollingConfig { interval_ms }
}

fn parse_workspace(root: &Mapping, workflow_path: &Path) -> Result<WorkspaceConfig, ConfigError> {
    let root_path = optional_mapping(root, "workspace")
        .and_then(|mapping| string_at(mapping, "root"))
        .and_then(resolve_env_exact)
        .and_then(non_empty)
        .map(|path| resolve_workspace_path(&path, workflow_path))
        .unwrap_or_else(|| env::temp_dir().join("symposium_workspaces"));

    Ok(WorkspaceConfig { root: root_path })
}

fn parse_hooks(root: &Mapping) -> HooksConfig {
    let hooks = optional_mapping(root, "hooks");

    HooksConfig {
        after_create: hooks
            .and_then(|mapping| string_vec_at(mapping, "after_create"))
            .unwrap_or_default(),
        before_run: hooks
            .and_then(|mapping| string_vec_at(mapping, "before_run"))
            .unwrap_or_default(),
        after_run: hooks
            .and_then(|mapping| string_vec_at(mapping, "after_run"))
            .unwrap_or_default(),
        before_remove: hooks
            .and_then(|mapping| string_vec_at(mapping, "before_remove"))
            .unwrap_or_default(),
        timeout_ms: hooks
            .and_then(|mapping| positive_u64_at(mapping, "timeout_ms"))
            .unwrap_or(60_000),
    }
}

fn parse_agent(root: &Mapping) -> AgentConfig {
    let agent = optional_mapping(root, "agent");

    AgentConfig {
        max_concurrent_agents: agent
            .and_then(|mapping| positive_u64_at(mapping, "max_concurrent_agents"))
            .unwrap_or(10),
        max_turns: agent
            .and_then(|mapping| positive_u64_at(mapping, "max_turns"))
            .unwrap_or(20),
        max_retry_backoff_ms: agent
            .and_then(|mapping| positive_u64_at(mapping, "max_retry_backoff_ms"))
            .unwrap_or(300_000),
        max_concurrent_agents_by_state: agent
            .and_then(|mapping| normalized_limit_map_at(mapping, "max_concurrent_agents_by_state"))
            .unwrap_or_default(),
        max_concurrent_agents_by_runtime: agent
            .and_then(|mapping| {
                normalized_limit_map_at(mapping, "max_concurrent_agents_by_runtime")
            })
            .unwrap_or_default(),
    }
}

fn parse_agent_registry(
    root: &Mapping,
    default_max_turns: u64,
) -> Result<AgentRegistryConfig, ConfigError> {
    let agents = optional_mapping(root, "agents");
    let definitions = agents.and_then(|mapping| optional_mapping(mapping, "definitions"));

    if let Some(definitions) = definitions {
        let mut parsed = HashMap::new();
        for (key, value) in definitions {
            let name = key.as_str().and_then(non_empty).ok_or_else(|| {
                ConfigError::InvalidConfig("agent definition keys must be strings".into())
            })?;
            let mapping = value.as_mapping().ok_or_else(|| {
                ConfigError::InvalidConfig(format!("agent definition {name} must be a map"))
            })?;
            parsed.insert(name.clone(), parse_agent_definition(mapping, &name)?);
        }

        let default = agents
            .and_then(|mapping| string_at(mapping, "default"))
            .and_then(non_empty)
            .or_else(|| single_key(&parsed))
            .ok_or_else(|| ConfigError::InvalidConfig("agents.default is required".into()))?;

        if !parsed.contains_key(&default) {
            return Err(ConfigError::InvalidConfig(format!(
                "default agent {default} is not defined"
            )));
        }

        return Ok(AgentRegistryConfig {
            default,
            definitions: parsed,
        });
    }

    let codex = parse_legacy_codex(root, default_max_turns)?;
    Ok(AgentRegistryConfig {
        default: "codex".into(),
        definitions: HashMap::from([("codex".into(), codex)]),
    })
}

fn parse_agent_definition(mapping: &Mapping, name: &str) -> Result<AgentDefinition, ConfigError> {
    let kind = string_at(mapping, "kind")
        .and_then(non_empty)
        .ok_or_else(|| {
            ConfigError::InvalidConfig(format!("agent definition {name} missing kind"))
        })?;

    let mut extra = HashMap::new();
    for (key, value) in mapping {
        if let Some(key) = key.as_str() {
            if !matches!(
                key,
                "kind"
                    | "command"
                    | "endpoint"
                    | "model"
                    | "max_turns"
                    | "turn_timeout_ms"
                    | "read_timeout_ms"
                    | "stall_timeout_ms"
            ) {
                extra.insert(key.to_string(), value.clone());
            }
        }
    }

    Ok(AgentDefinition {
        kind,
        command: string_at(mapping, "command")
            .and_then(resolve_env_exact)
            .and_then(non_empty),
        endpoint: string_at(mapping, "endpoint")
            .and_then(resolve_env_exact)
            .and_then(non_empty),
        model: string_at(mapping, "model")
            .and_then(resolve_env_exact)
            .and_then(non_empty),
        max_turns: positive_u64_at(mapping, "max_turns"),
        turn_timeout_ms: positive_u64_at(mapping, "turn_timeout_ms"),
        read_timeout_ms: positive_u64_at(mapping, "read_timeout_ms"),
        stall_timeout_ms: positive_u64_at(mapping, "stall_timeout_ms"),
        system_prompt: None,
        extra,
    })
}

fn parse_legacy_codex(
    root: &Mapping,
    default_max_turns: u64,
) -> Result<AgentDefinition, ConfigError> {
    let codex = optional_mapping(root, "codex");
    let command = match codex.and_then(|mapping| value_at(mapping, "command")) {
        Some(value) => value
            .as_str()
            .map(ToOwned::to_owned)
            .and_then(resolve_env_exact)
            .and_then(non_empty)
            .ok_or(ConfigError::MissingCodexCommand)?,
        None => "codex app-server".into(),
    };

    Ok(AgentDefinition {
        kind: "codex_app_server".into(),
        command: Some(command),
        endpoint: None,
        model: None,
        max_turns: codex
            .and_then(|mapping| positive_u64_at(mapping, "max_turns"))
            .or(Some(default_max_turns)),
        turn_timeout_ms: codex.and_then(|mapping| positive_u64_at(mapping, "turn_timeout_ms")),
        read_timeout_ms: codex.and_then(|mapping| positive_u64_at(mapping, "read_timeout_ms")),
        stall_timeout_ms: codex.and_then(|mapping| positive_u64_at(mapping, "stall_timeout_ms")),
        system_prompt: None,
        extra: HashMap::new(),
    })
}

fn parse_dispatch(root: &Mapping) -> DispatchConfig {
    let dispatch = optional_mapping(root, "dispatch");

    DispatchConfig {
        default_agent: dispatch
            .and_then(|mapping| string_at(mapping, "default_agent"))
            .and_then(non_empty),
        agent_by_label: dispatch
            .and_then(|mapping| normalized_string_map_at(mapping, "agent_by_label"))
            .unwrap_or_default(),
        agent_by_state: dispatch
            .and_then(|mapping| normalized_string_map_at(mapping, "agent_by_state"))
            .unwrap_or_default(),
    }
}

fn optional_mapping<'a>(mapping: &'a Mapping, key: &str) -> Option<&'a Mapping> {
    mapping
        .get(Value::String(key.to_string()))
        .and_then(Value::as_mapping)
}

fn value_at<'a>(mapping: &'a Mapping, key: &str) -> Option<&'a Value> {
    mapping.get(Value::String(key.to_string()))
}

fn string_at(mapping: &Mapping, key: &str) -> Option<String> {
    value_at(mapping, key)
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
}

fn string_vec_at(mapping: &Mapping, key: &str) -> Option<Vec<String>> {
    match value_at(mapping, key)? {
        Value::Sequence(values) => Some(
            values
                .iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect(),
        ),
        Value::String(value) => Some(vec![value.clone()]),
        _ => None,
    }
}

fn positive_u64_at(mapping: &Mapping, key: &str) -> Option<u64> {
    positive_u64(value_at(mapping, key)?)
}

fn positive_u64(value: &Value) -> Option<u64> {
    let parsed = match value {
        Value::Number(number) => number.as_i64().and_then(|value| u64::try_from(value).ok()),
        Value::String(value) => value.parse::<u64>().ok(),
        _ => None,
    }?;

    (parsed > 0).then_some(parsed)
}

fn normalized_limit_map_at(mapping: &Mapping, key: &str) -> Option<HashMap<String, u64>> {
    let limits = value_at(mapping, key)?.as_mapping()?;
    let mut parsed = HashMap::new();
    for (key, value) in limits {
        let Some(key) = key.as_str().and_then(non_empty) else {
            continue;
        };
        let Some(limit) = positive_u64(value) else {
            continue;
        };
        parsed.insert(key.to_lowercase(), limit);
    }
    Some(parsed)
}

fn normalized_string_map_at(mapping: &Mapping, key: &str) -> Option<HashMap<String, String>> {
    let values = value_at(mapping, key)?.as_mapping()?;
    let mut parsed = HashMap::new();
    for (key, value) in values {
        let Some(key) = key.as_str().and_then(non_empty) else {
            continue;
        };
        let Some(value) = value.as_str().and_then(non_empty) else {
            continue;
        };
        parsed.insert(key.to_lowercase(), value);
    }
    Some(parsed)
}

fn resolve_env_exact(value: String) -> Option<String> {
    let Some(variable) = value.strip_prefix('$') else {
        return Some(value);
    };
    if variable.is_empty()
        || !variable
            .chars()
            .all(|character| character == '_' || character.is_ascii_alphanumeric())
    {
        return Some(value);
    }

    env::var(variable).ok()
}

fn non_empty(value: impl AsRef<str>) -> Option<String> {
    let value = value.as_ref().trim();
    (!value.is_empty()).then(|| value.to_string())
}

fn resolve_workspace_path(path: &str, workflow_path: &Path) -> PathBuf {
    let expanded = expand_home(path);
    if expanded.is_absolute() {
        return expanded;
    }

    workflow_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(expanded)
}

fn expand_home(path: &str) -> PathBuf {
    if path == "~" {
        return env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| path.into());
    }

    if let Some(rest) = path.strip_prefix("~/") {
        if let Some(home) = env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }

    PathBuf::from(path)
}

fn single_key(map: &HashMap<String, AgentDefinition>) -> Option<String> {
    if map.len() == 1 {
        map.keys().next().cloned()
    } else {
        None
    }
}
