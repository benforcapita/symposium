use std::path::Path;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors raised while deriving local board model values.
#[derive(Debug, Error)]
pub enum BoardModelError {
    /// The repository path did not contain a usable folder name for the local project.
    #[error("repo_path_has_no_folder_name path={0}")]
    MissingRepoName(String),
}

/// Repo-scoped project metadata for the local Symposium board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalProject {
    pub name: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl LocalProject {
    /// Creates project metadata using the repository folder name as the display name.
    pub fn from_repo_path(path: impl AsRef<Path>) -> Result<Self, BoardModelError> {
        let name = path
            .as_ref()
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| BoardModelError::MissingRepoName(path.as_ref().display().to_string()))?
            .to_string();
        let now = Utc::now();

        Ok(Self {
            name,
            created_at: now,
            updated_at: now,
        })
    }
}

/// A configurable Kanban column/state in the local board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardState {
    pub name: String,
    pub position: i64,
    pub is_active: bool,
    pub is_terminal: bool,
}

impl BoardState {
    /// Returns the default local board states used when initializing a repo board.
    pub fn defaults() -> Vec<Self> {
        vec![
            Self::new("Backlog", 0, false, false),
            Self::new("Todo", 1, true, false),
            Self::new("In Progress", 2, true, false),
            Self::new("Review", 3, true, false),
            Self::new("Done", 4, false, true),
        ]
    }

    fn new(name: &str, position: i64, is_active: bool, is_terminal: bool) -> Self {
        Self {
            name: name.to_string(),
            position,
            is_active,
            is_terminal,
        }
    }
}

/// A repository-local ticket that can be shown on the board and dispatched as work.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LocalTicket {
    /// Stable local database identifier.
    pub id: String,
    /// Human-readable ticket key displayed in the UI.
    pub identifier: String,
    /// Short ticket title.
    pub title: String,
    /// Optional markdown body for the ticket.
    pub description: Option<String>,
    /// Current board state name.
    pub state: String,
    /// Labels used for filtering and dispatch routing.
    pub labels: Vec<String>,
    /// Optional priority value used by tracker ordering.
    pub priority: Option<i64>,
    /// Optional preferred local agent identifier.
    pub assigned_agent: Option<String>,
    /// Ticket ids that must be terminal before this ticket can run.
    pub blocked_by: Vec<String>,
    /// Template-specific custom field values.
    pub template_values: serde_json::Value,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl LocalTicket {
    /// Creates a minimal local ticket with an id derived from its identifier.
    pub fn new(identifier: &str, title: &str, state: &str) -> Self {
        let now = Utc::now();
        Self {
            id: identifier.to_lowercase(),
            identifier: identifier.to_string(),
            title: title.to_string(),
            description: None,
            state: state.to_string(),
            labels: Vec::new(),
            priority: None,
            assigned_agent: None,
            blocked_by: Vec::new(),
            template_values: serde_json::json!({}),
            created_at: now,
            updated_at: now,
        }
    }
}

/// A saved ticket template definition for structured local ticket creation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TicketTemplate {
    /// Stable local database identifier.
    pub id: String,
    /// Human-readable template name.
    pub name: String,
    /// Structured template schema and prompt metadata.
    pub definition: serde_json::Value,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

impl TicketTemplate {
    /// Creates a minimal feature template using the default active board state.
    pub fn minimal(name: &str) -> Self {
        let now = Utc::now();
        Self {
            id: name.to_lowercase(),
            name: name.to_string(),
            definition: serde_json::json!({
                "default_state": "Todo",
                "fields": [],
                "prompt_sections": ["description", "acceptance_criteria"]
            }),
            created_at: now,
            updated_at: now,
        }
    }
}

/// Local agent configuration stored for board dispatch and editing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentConfigRecord {
    /// Stable local database identifier.
    pub id: String,
    /// Human-readable agent name.
    pub name: String,
    /// Whether the agent can currently be selected for dispatch.
    pub enabled: bool,
    /// Runner implementation key, such as `shell` or `ollama`.
    pub runner: String,
    /// Provider key used by provider-backed runners.
    pub provider: String,
    /// Optional model name for model-backed runners.
    pub model: Option<String>,
    /// Optional command for shell-like runners.
    pub command: Option<String>,
    /// Optional endpoint for HTTP-backed runners.
    pub endpoint: Option<String>,
    /// Environment variable references and related configuration.
    pub env: serde_json::Value,
    /// Runner-specific structured configuration.
    pub config: serde_json::Value,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
    /// Current health status of the agent.
    pub health_status: String,
    /// Timestamp of last health check.
    pub last_health_check: Option<DateTime<Utc>>,
    /// Error message from last failed health check.
    pub last_health_error: Option<String>,
    /// Optional agent type identifier selected from the marketplace.
    pub agent_type: Option<String>,
    /// Optional system prompt loaded from the agent type markdown.
    pub system_prompt: Option<String>,
}

impl AgentConfigRecord {
    /// Creates a minimal enabled shell agent record.
    pub fn shell(name: &str, command: &str) -> Self {
        let now = Utc::now();
        Self {
            id: name.to_lowercase(),
            name: name.to_string(),
            enabled: true,
            runner: "shell".into(),
            provider: "none".into(),
            model: None,
            command: Some(command.to_string()),
            endpoint: None,
            env: serde_json::json!([]),
            config: serde_json::json!({ "concurrency_limit": 1 }),
            created_at: now,
            updated_at: now,
            health_status: "unknown".to_string(),
            last_health_check: None,
            last_health_error: None,
            agent_type: None,
            system_prompt: None,
        }
    }
}

/// A persisted local-board agent run record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
    /// Stable local database identifier.
    pub id: String,
    /// Ticket id this run belongs to.
    pub ticket_id: String,
    /// Optional agent id used for the run.
    pub agent_id: Option<String>,
    /// Current run status.
    pub status: String,
    /// Attempt number for retry tracking.
    pub attempt: i64,
    /// Normalized agent events captured for the run.
    pub events: serde_json::Value,
    /// Bounded textual run logs.
    pub logs: String,
    /// Whether this run produced output that requires user approval to save.
    pub needs_approval: bool,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
}

/// A timestamped note attached to a local ticket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TicketComment {
    /// Stable local database identifier.
    pub id: String,
    /// Ticket id this comment belongs to.
    pub ticket_id: String,
    /// Human-readable author, usually the agent id.
    pub author: String,
    /// Markdown-capable comment body.
    pub body: String,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
}
