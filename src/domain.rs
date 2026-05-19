use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NormalizedState(String);

impl NormalizedState {
    pub fn new(value: impl AsRef<str>) -> Self {
        Self(value.as_ref().to_lowercase())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockerRef {
    pub id: Option<String>,
    pub identifier: Option<String>,
    pub state: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Issue {
    pub id: String,
    pub identifier: String,
    pub title: String,
    pub description: Option<String>,
    pub priority: Option<i64>,
    pub state: String,
    pub branch_name: Option<String>,
    pub url: Option<String>,
    pub labels: Vec<String>,
    pub blocked_by: Vec<BlockerRef>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub assigned_agent: Option<String>,
}

impl Issue {
    pub fn builder(
        id: impl Into<String>,
        identifier: impl Into<String>,
        title: impl Into<String>,
        state: impl Into<String>,
    ) -> IssueBuilder {
        IssueBuilder {
            issue: Issue {
                id: id.into(),
                identifier: identifier.into(),
                title: title.into(),
                description: None,
                priority: None,
                state: state.into(),
                branch_name: None,
                url: None,
                labels: Vec::new(),
                blocked_by: Vec::new(),
                created_at: None,
                updated_at: None,
                assigned_agent: None,
            },
        }
    }

    pub fn normalized_state(&self) -> NormalizedState {
        NormalizedState::new(&self.state)
    }

    pub fn has_non_terminal_blocker(&self, terminal_states: &[impl AsRef<str>]) -> bool {
        let terminal: Vec<NormalizedState> =
            terminal_states.iter().map(NormalizedState::new).collect();
        self.blocked_by.iter().any(|blocker| {
            blocker
                .state
                .as_ref()
                .map(|state| !terminal.contains(&NormalizedState::new(state)))
                .unwrap_or(true)
        })
    }
}

pub struct IssueBuilder {
    issue: Issue,
}

impl IssueBuilder {
    pub fn labels(mut self, labels: Vec<impl Into<String>>) -> Self {
        self.issue.labels = labels
            .into_iter()
            .map(|label| label.into().to_lowercase())
            .collect();
        self
    }

    pub fn blocked_by(mut self, blocked_by: Vec<BlockerRef>) -> Self {
        self.issue.blocked_by = blocked_by;
        self
    }

    pub fn created_at(mut self, created_at: DateTime<Utc>) -> Self {
        self.issue.created_at = Some(created_at);
        self
    }

    pub fn build(self) -> Issue {
        self.issue
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenTotals {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
}
