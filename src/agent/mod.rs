use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use thiserror::Error;
use tokio_util::sync::CancellationToken;

use crate::{
    config::{AgentDefinition, AgentRegistryConfig, DispatchConfig},
    domain::{Issue, TokenTotals},
};

pub mod claude_code;
pub mod codex_app_server;
pub mod dispatch;
pub mod ollama;
pub mod shell;

pub type AgentEventSender = tokio::sync::mpsc::UnboundedSender<AgentEvent>;

#[async_trait::async_trait]
pub trait AgentRunner: Send + Sync {
    async fn run(
        &self,
        request: AgentRunRequest,
        events: AgentEventSender,
        cancellation: CancellationToken,
    ) -> Result<AgentRunOutcome, AgentRunError>;
}

#[derive(Debug, Clone)]
pub struct AgentRunRequest {
    pub runtime_name: String,
    pub definition: AgentDefinition,
    pub issue: Issue,
    pub attempt: u64,
    pub workspace_path: PathBuf,
    pub prompt: String,
    pub timeout: Option<Duration>,
}

impl AgentRunRequest {
    pub fn for_test(
        runtime_name: impl Into<String>,
        definition: AgentDefinition,
        issue: Issue,
        workspace_path: PathBuf,
        prompt: String,
        timeout: Duration,
    ) -> Self {
        Self {
            runtime_name: runtime_name.into(),
            definition,
            issue,
            attempt: 1,
            workspace_path,
            prompt,
            timeout: Some(timeout),
        }
    }

    /// Build a request for production use, deriving timeout from the agent definition
    /// with a fallback default of 10 minutes.
    pub fn new(
        runtime_name: impl Into<String>,
        definition: AgentDefinition,
        issue: Issue,
        attempt: u64,
        workspace_path: PathBuf,
        prompt: String,
    ) -> Self {
        let timeout = definition
            .turn_timeout_ms
            .map(Duration::from_millis)
            .unwrap_or_else(|| Duration::from_secs(600));
        Self {
            runtime_name: runtime_name.into(),
            definition,
            issue,
            attempt,
            workspace_path,
            prompt,
            timeout: Some(timeout),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentRunOutcome {
    pub succeeded: bool,
}

#[derive(Debug, Error)]
pub enum AgentRunError {
    #[error("agent_cancelled")]
    Cancelled,
    #[error("agent_timeout")]
    Timeout,
    #[error("agent_failed {0}")]
    Failed(String),
    #[error("agent_io {0}")]
    Io(#[from] std::io::Error),
    #[error("agent_protocol {0}")]
    Protocol(String),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum AgentEvent {
    SessionStarted { session_id: Option<String> },
    TurnStarted { turn: u64 },
    TurnCompleted { turn: u64 },
    TurnFailed { turn: u64, message: String },
    TurnCancelled { turn: u64 },
    TurnInputRequired { message: Option<String> },
    TokensUpdated { totals: TokenTotals },
    RateLimitsUpdated { limits: HashMap<String, String> },
    Notification { message: String },
    Malformed { message: String },
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AgentSelectionError {
    #[error("agent_runtime_not_found {runtime_name}")]
    RuntimeNotFound { runtime_name: String },
}

pub fn select_runtime_for_issue(
    issue: &Issue,
    dispatch: &DispatchConfig,
    registry: &AgentRegistryConfig,
) -> Result<String, AgentSelectionError> {
    let assigned = issue
        .assigned_agent
        .as_deref()
        .filter(|name| registry.definitions.contains_key(*name));
    let by_label = issue.labels.iter().find_map(|label| {
        dispatch
            .agent_by_label
            .get(&label.to_lowercase())
            .map(String::as_str)
    });
    let by_state = dispatch
        .agent_by_state
        .get(issue.normalized_state().as_str())
        .map(String::as_str);
    let default = dispatch.default_agent.as_deref();

    let selected = assigned
        .or(by_label)
        .or(by_state)
        .or(default)
        .unwrap_or(&registry.default);

    ensure_runtime_exists(selected, registry)
}

#[derive(Debug, Clone)]
pub struct FakeRunner {
    dispatched: Arc<Mutex<Vec<String>>>,
    outcome: AgentRunOutcome,
}

impl FakeRunner {
    pub fn new(dispatched: Arc<Mutex<Vec<String>>>, outcome: AgentRunOutcome) -> Self {
        Self {
            dispatched,
            outcome,
        }
    }
}

#[async_trait::async_trait]
impl AgentRunner for FakeRunner {
    async fn run(
        &self,
        request: AgentRunRequest,
        _events: AgentEventSender,
        _cancellation: CancellationToken,
    ) -> Result<AgentRunOutcome, AgentRunError> {
        let mut dispatched = self
            .dispatched
            .lock()
            .map_err(|_| AgentRunError::Protocol("fake runner dispatch mutex poisoned".into()))?;
        dispatched.push(request.issue.identifier);
        Ok(self.outcome.clone())
    }
}

fn ensure_runtime_exists(
    runtime_name: &str,
    registry: &AgentRegistryConfig,
) -> Result<String, AgentSelectionError> {
    registry
        .definitions
        .contains_key(runtime_name)
        .then(|| runtime_name.to_string())
        .ok_or_else(|| AgentSelectionError::RuntimeNotFound {
            runtime_name: runtime_name.to_string(),
        })
}
