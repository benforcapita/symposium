use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;

use crate::domain::{BlockerRef, Issue};
use crate::http::{HttpFetch, HttpFetchError, ReqwestClient};
use crate::tracker::{IssueTracker, TrackerError};

pub struct LinearTrackerClient {
    endpoint: String,
    api_key: String,
    project_slug: String,
    active_states: Vec<String>,
    http: Arc<dyn HttpFetch>,
}

impl LinearTrackerClient {
    pub fn new(
        endpoint: impl Into<String>,
        api_key: impl Into<String>,
        project_slug: impl Into<String>,
        active_states: Vec<String>,
    ) -> Self {
        Self {
            endpoint: endpoint.into(),
            api_key: api_key.into(),
            project_slug: project_slug.into(),
            active_states,
            http: Arc::new(ReqwestClient::new()),
        }
    }

    pub fn with_http(
        endpoint: impl Into<String>,
        api_key: impl Into<String>,
        project_slug: impl Into<String>,
        active_states: Vec<String>,
        http: Arc<dyn HttpFetch>,
    ) -> Self {
        Self {
            endpoint: endpoint.into(),
            api_key: api_key.into(),
            project_slug: project_slug.into(),
            active_states,
            http,
        }
    }
}

#[derive(Debug, Deserialize)]
struct LinearResponse {
    data: Option<LinearData>,
    errors: Option<Vec<serde_json::Value>>,
}

#[derive(Debug, Deserialize)]
struct LinearData {
    issues: LinearIssueConnection,
}

#[derive(Debug, Deserialize)]
struct LinearIssueConnection {
    nodes: Vec<LinearIssue>,
    #[serde(rename = "pageInfo")]
    page_info: LinearPageInfo,
}

#[derive(Debug, Deserialize)]
struct LinearPageInfo {
    #[serde(rename = "hasNextPage")]
    has_next_page: bool,
    #[serde(rename = "endCursor")]
    end_cursor: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LinearIssue {
    id: String,
    identifier: String,
    title: String,
    description: Option<String>,
    priority: Option<i64>,
    state: LinearState,
    #[serde(rename = "branchName")]
    branch_name: Option<String>,
    url: Option<String>,
    labels: LinearLabelConnection,
    #[serde(rename = "inverseRelations")]
    inverse_relations: LinearRelationConnection,
    #[serde(rename = "createdAt")]
    created_at: Option<String>,
    #[serde(rename = "updatedAt")]
    updated_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LinearState {
    name: String,
}

#[derive(Debug, Deserialize)]
struct LinearLabelConnection {
    nodes: Vec<LinearLabel>,
}

#[derive(Debug, Deserialize)]
struct LinearLabel {
    name: String,
}

#[derive(Debug, Deserialize)]
struct LinearRelationConnection {
    nodes: Vec<LinearRelation>,
}

#[derive(Debug, Deserialize)]
struct LinearRelation {
    #[serde(rename = "type")]
    relation_type: String,
    #[serde(rename = "relatedIssue")]
    related_issue: LinearRelatedIssue,
}

#[derive(Debug, Deserialize)]
struct LinearRelatedIssue {
    id: String,
    identifier: String,
    state: LinearState,
}

impl From<HttpFetchError> for TrackerError {
    fn from(err: HttpFetchError) -> Self {
        match err {
            HttpFetchError::Request(msg) => TrackerError::HttpMsg(msg),
            HttpFetchError::Status { status, body } => {
                TrackerError::GraphQL(format!("HTTP {}: {}", status, body))
            }
            HttpFetchError::Parse(msg) => TrackerError::GraphQL(format!("JSON parse error: {msg}")),
        }
    }
}

#[async_trait]
impl IssueTracker for LinearTrackerClient {
    async fn fetch_candidate_issues(&self) -> Result<Vec<Issue>, TrackerError> {
        self.fetch_issues_by_project_and_states(&self.active_states)
            .await
    }

    async fn fetch_issues_by_states(&self, states: &[&str]) -> Result<Vec<Issue>, TrackerError> {
        if states.is_empty() {
            return Ok(Vec::new());
        }
        let states: Vec<String> = states.iter().map(|s| s.to_string()).collect();
        self.fetch_issues_by_project_and_states(&states).await
    }

    async fn update_issue_state(&self, _id: &str, _state: &str) -> Result<(), TrackerError> {
        // Linear state transitions are not yet implemented
        Ok(())
    }

    async fn fetch_issue_states_by_ids(
        &self,
        ids: &[&str],
    ) -> Result<HashMap<String, String>, TrackerError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }

        let query = r#"
            query IssueStates($ids: [String!]!) {
                issues(filter: { id: { in: $ids } }) {
                    nodes {
                        id
                        state {
                            name
                        }
                    }
                }
            }
        "#;

        let variables = json!({ "ids": ids });
        let body = json!({ "query": query, "variables": variables });

        let resp = self
            .http
            .post(
                &self.endpoint,
                vec![("Authorization".to_string(), self.api_key.clone())],
                &body,
            )
            .await?;

        if resp.status != 200 {
            return Err(TrackerError::GraphQL(format!(
                "HTTP {}: {}",
                resp.status, resp.body
            )));
        }

        let resp_data: serde_json::Value = serde_json::from_str(&resp.body)?;

        if let Some(errors) = resp_data.get("errors") {
            return Err(TrackerError::GraphQL(errors.to_string()));
        }

        let nodes = resp_data
            .get("data")
            .and_then(|d| d.get("issues"))
            .and_then(|i| i.get("nodes"))
            .and_then(|n| n.as_array())
            .ok_or_else(|| TrackerError::GraphQL("Invalid response structure".into()))?;

        let mut map = HashMap::new();
        for node in nodes {
            let id = node
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let state = node
                .get("state")
                .and_then(|s| s.get("name"))
                .and_then(|n| n.as_str())
                .unwrap_or_default()
                .to_string();
            map.insert(id, state);
        }

        Ok(map)
    }
}

impl LinearTrackerClient {
    async fn fetch_issues_by_project_and_states(
        &self,
        states: &[String],
    ) -> Result<Vec<Issue>, TrackerError> {
        let mut all_issues = Vec::new();
        let mut cursor: Option<String> = None;

        loop {
            let query = r#"
                query ActiveIssues($projectSlug: String!, $activeStates: [String!]!, $after: String) {
                    issues(
                        filter: {
                            project: { slug: { eq: $projectSlug } }
                            state: { name: { in: $activeStates } }
                        }
                        after: $after
                    ) {
                        nodes {
                            id
                            identifier
                            title
                            description
                            priority
                            state {
                                name
                            }
                            branchName
                            url
                            labels {
                                nodes {
                                    name
                                }
                            }
                            relations {
                                nodes {
                                    type
                                    relatedIssue {
                                        id
                                        identifier
                                        state {
                                            name
                                        }
                                    }
                                }
                            }
                            inverseRelations {
                                nodes {
                                    type
                                    relatedIssue {
                                        id
                                        identifier
                                        state {
                                            name
                                        }
                                    }
                                }
                            }
                            createdAt
                            updatedAt
                        }
                        pageInfo {
                            hasNextPage
                            endCursor
                        }
                    }
                }
            "#;

            let variables = json!({
                "projectSlug": self.project_slug,
                "activeStates": states,
                "after": cursor,
            });

            let body = json!({ "query": query, "variables": variables });

            let resp = self
                .http
                .post(
                    &self.endpoint,
                    vec![("Authorization".to_string(), self.api_key.clone())],
                    &body,
                )
                .await?;

            if resp.status != 200 {
                return Err(TrackerError::GraphQL(format!(
                    "HTTP {}: {}",
                    resp.status, resp.body
                )));
            }

            let resp_data: LinearResponse = serde_json::from_str(&resp.body)?;

            if let Some(errors) = resp_data.errors {
                if !errors.is_empty() {
                    return Err(TrackerError::GraphQL(errors[0].to_string()));
                }
            }

            let data = resp_data
                .data
                .ok_or_else(|| TrackerError::GraphQL("Missing data in response".into()))?;
            let issues_conn = data.issues;

            for node in issues_conn.nodes {
                let labels: Vec<String> = node
                    .labels
                    .nodes
                    .into_iter()
                    .map(|l| l.name.to_lowercase())
                    .collect();

                let blocked_by: Vec<BlockerRef> = node
                    .inverse_relations
                    .nodes
                    .into_iter()
                    .filter(|r| r.relation_type == "blocks")
                    .map(|r| BlockerRef {
                        id: Some(r.related_issue.id),
                        identifier: Some(r.related_issue.identifier),
                        state: Some(r.related_issue.state.name),
                    })
                    .collect();

                let created_at = node
                    .created_at
                    .and_then(|s| s.parse::<chrono::DateTime<Utc>>().ok());
                let updated_at = node
                    .updated_at
                    .and_then(|s| s.parse::<chrono::DateTime<Utc>>().ok());

                let mut issue =
                    Issue::builder(node.id, node.identifier, node.title, node.state.name)
                        .labels(labels)
                        .blocked_by(blocked_by)
                        .created_at(created_at.unwrap_or_else(Utc::now))
                        .build();

                issue.description = node.description;
                issue.priority = node.priority;
                issue.branch_name = node.branch_name;
                issue.url = node.url;
                issue.updated_at = updated_at;

                all_issues.push(issue);
            }

            if !issues_conn.page_info.has_next_page {
                break;
            }

            if issues_conn.page_info.end_cursor.is_none() {
                return Err(TrackerError::MissingEndCursor);
            }

            cursor = issues_conn.page_info.end_cursor;
        }

        Ok(all_issues)
    }
}
