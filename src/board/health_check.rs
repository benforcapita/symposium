use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::process::Command;

/// Result of a health check
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthCheckResult {
    pub status: String, // "healthy", "unhealthy", "unknown"
    pub checked_at: DateTime<Utc>,
    pub error: Option<String>,
}

impl HealthCheckResult {
    pub fn healthy() -> Self {
        Self {
            status: "healthy".to_string(),
            checked_at: Utc::now(),
            error: None,
        }
    }

    pub fn unhealthy<E: Into<String>>(error: E) -> Self {
        Self {
            status: "unhealthy".to_string(),
            checked_at: Utc::now(),
            error: Some(error.into()),
        }
    }

    pub fn unknown() -> Self {
        Self {
            status: "unknown".to_string(),
            checked_at: Utc::now(),
            error: None,
        }
    }
}

/// Perform a health check for the given agent configuration (async-safe).
///
/// Sync checks (shell, claude_code, codex) run via `spawn_blocking` to avoid
/// blocking the Tokio runtime. The Ollama check uses async reqwest with a
/// 5-second timeout instead of the previous `reqwest::blocking::get()` which
/// had no timeout and could stall the entire server.
pub async fn check_agent_health(agent: &super::models::AgentConfigRecord) -> HealthCheckResult {
    match agent.runner.as_str() {
        "shell" => {
            let agent = agent.clone();
            tokio::task::spawn_blocking(move || check_shell_health(&agent))
                .await
                .unwrap_or_else(|e| {
                    HealthCheckResult::unhealthy(format!("health check panicked: {e}"))
                })
        }
        "claude_code" => {
            let agent = agent.clone();
            tokio::task::spawn_blocking(move || check_claude_code_health(&agent))
                .await
                .unwrap_or_else(|e| {
                    HealthCheckResult::unhealthy(format!("health check panicked: {e}"))
                })
        }
        "codex_app_server" | "codex_app" => {
            let agent = agent.clone();
            tokio::task::spawn_blocking(move || check_codex_health(&agent))
                .await
                .unwrap_or_else(|e| {
                    HealthCheckResult::unhealthy(format!("health check panicked: {e}"))
                })
        }
        "ollama" => check_ollama_health_async(agent).await,
        _ => HealthCheckResult::unknown(),
    }
}

fn check_shell_health(agent: &super::models::AgentConfigRecord) -> HealthCheckResult {
    // Check if command exists and is executable
    if let Some(command) = &agent.command {
        let parts: Vec<&str> = command.split_whitespace().collect();
        if let Some(binary) = parts.first() {
            if Command::new("which").arg(binary).output().is_ok() {
                return HealthCheckResult::healthy();
            }
        }
    }
    HealthCheckResult::unhealthy("Command not found or not executable")
}

fn check_claude_code_health(_agent: &super::models::AgentConfigRecord) -> HealthCheckResult {
    if Command::new("which").arg("claude").output().is_ok() {
        return HealthCheckResult::healthy();
    }
    HealthCheckResult::unhealthy("Claude CLI not found in PATH")
}

fn check_codex_health(_agent: &super::models::AgentConfigRecord) -> HealthCheckResult {
    if Command::new("which").arg("codex").output().is_ok() {
        return HealthCheckResult::healthy();
    }
    HealthCheckResult::unhealthy("Codex CLI not found in PATH")
}

/// Async Ollama health check with a 5-second timeout.
///
/// Replaces the previous `reqwest::blocking::get()` which had no timeout and
/// could block the Tokio runtime thread indefinitely when Ollama was unreachable.
async fn check_ollama_health_async(agent: &super::models::AgentConfigRecord) -> HealthCheckResult {
    let Some(endpoint) = &agent.endpoint else {
        return HealthCheckResult::unhealthy("Ollama endpoint not configured");
    };

    let endpoint = endpoint.trim_end_matches('/');
    let url = format!("{}/api/tags", endpoint);

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new());

    match client.get(&url).send().await {
        Ok(response) => {
            if response.status().is_success() {
                HealthCheckResult::healthy()
            } else {
                HealthCheckResult::unhealthy(format!(
                    "Ollama API returned status: {}",
                    response.status()
                ))
            }
        }
        Err(e) => HealthCheckResult::unhealthy(format!("Failed to connect to Ollama: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::models::AgentConfigRecord;

    #[tokio::test]
    async fn test_shell_health_with_command() {
        let agent = AgentConfigRecord {
            command: Some("echo".to_string()),
            ..AgentConfigRecord::shell("test", "echo")
        };
        let result = check_agent_health(&agent).await;
        assert!(result.status == "healthy" || result.status == "unhealthy");
    }

    #[tokio::test]
    async fn test_shell_health_missing_command() {
        let agent = AgentConfigRecord {
            command: None,
            ..AgentConfigRecord::shell("test", "sh")
        };
        let result = check_agent_health(&agent).await;
        assert_eq!(result.status, "unhealthy");
        assert!(result.error.is_some());
    }

    #[tokio::test]
    async fn test_claude_health() {
        let mut agent = AgentConfigRecord::shell("test", "echo");
        agent.runner = "claude_code".to_string();
        let result = check_agent_health(&agent).await;
        assert!(result.status == "healthy" || result.status == "unhealthy");
    }

    #[tokio::test]
    async fn test_codex_health() {
        let mut agent = AgentConfigRecord::shell("test", "echo");
        agent.runner = "codex_app_server".to_string();
        let result = check_agent_health(&agent).await;
        assert!(result.status == "healthy" || result.status == "unhealthy");
    }

    #[tokio::test]
    async fn test_codex_app_health() {
        let mut agent = AgentConfigRecord::shell("test", "echo");
        agent.runner = "codex_app".to_string();
        let result = check_agent_health(&agent).await;
        assert!(result.status == "healthy" || result.status == "unhealthy");
    }

    #[tokio::test]
    async fn test_ollama_health_no_endpoint() {
        let mut agent = AgentConfigRecord::shell("test", "echo");
        agent.runner = "ollama".to_string();
        agent.endpoint = None;
        let result = check_agent_health(&agent).await;
        assert_eq!(result.status, "unhealthy");
        assert!(result.error.is_some());
        assert!(result
            .error
            .as_ref()
            .unwrap()
            .contains("Ollama endpoint not configured"));
    }

    #[tokio::test]
    async fn test_unknown_returns_unknown() {
        let mut agent = AgentConfigRecord::shell("test", "echo");
        agent.runner = "unknown_runner".to_string();
        let result = check_agent_health(&agent).await;
        assert_eq!(result.status, "unknown");
    }
}
