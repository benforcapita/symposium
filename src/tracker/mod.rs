use std::collections::HashMap;

use async_trait::async_trait;
use thiserror::Error;

use crate::domain::Issue;

#[derive(Debug, Error)]
pub enum TrackerError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("HTTP request failed: {0}")]
    HttpMsg(String),
    #[error("JSON deserialization failed: {0}")]
    Json(#[from] serde_json::Error),
    #[error("GraphQL error: {0}")]
    GraphQL(String),
    #[error("Pagination missing end cursor when hasNextPage is true")]
    MissingEndCursor,
}

#[async_trait]
pub trait IssueTracker {
    async fn fetch_candidate_issues(&self) -> Result<Vec<Issue>, TrackerError>;
    async fn fetch_issues_by_states(&self, states: &[&str]) -> Result<Vec<Issue>, TrackerError>;
    async fn fetch_issue_states_by_ids(
        &self,
        ids: &[&str],
    ) -> Result<HashMap<String, String>, TrackerError>;
    async fn update_issue_state(&self, id: &str, state: &str) -> Result<(), TrackerError>;
}

#[derive(Debug, Clone)]
pub struct FakeTracker {
    issues: std::sync::Arc<std::sync::Mutex<Vec<Issue>>>,
}

impl FakeTracker {
    pub fn new(issues: Vec<Issue>) -> Self {
        Self {
            issues: std::sync::Arc::new(std::sync::Mutex::new(issues)),
        }
    }
}

#[async_trait]
impl IssueTracker for FakeTracker {
    async fn fetch_candidate_issues(&self) -> Result<Vec<Issue>, TrackerError> {
        Ok(self
            .issues
            .lock()
            .map_err(|_| TrackerError::GraphQL("fake_tracker_mutex_poisoned".into()))?
            .clone())
    }

    async fn fetch_issues_by_states(&self, states: &[&str]) -> Result<Vec<Issue>, TrackerError> {
        let states: Vec<String> = states.iter().map(|state| state.to_lowercase()).collect();
        Ok(self
            .issues
            .lock()
            .map_err(|_| TrackerError::GraphQL("fake_tracker_mutex_poisoned".into()))?
            .iter()
            .filter(|issue| states.contains(&issue.normalized_state().as_str().to_string()))
            .cloned()
            .collect())
    }

    async fn fetch_issue_states_by_ids(
        &self,
        ids: &[&str],
    ) -> Result<HashMap<String, String>, TrackerError> {
        Ok(self
            .issues
            .lock()
            .map_err(|_| TrackerError::GraphQL("fake_tracker_mutex_poisoned".into()))?
            .iter()
            .filter(|issue| ids.contains(&issue.id.as_str()))
            .map(|issue| (issue.id.clone(), issue.state.clone()))
            .collect())
    }

    async fn update_issue_state(&self, id: &str, state: &str) -> Result<(), TrackerError> {
        let mut issues = self
            .issues
            .lock()
            .map_err(|_| TrackerError::GraphQL("fake_tracker_mutex_poisoned".into()))?;
        if let Some(issue) = issues.iter_mut().find(|i| i.id == id) {
            issue.state = state.to_string();
        }
        Ok(())
    }
}

pub mod linear;
