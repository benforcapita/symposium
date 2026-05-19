use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::agent::{
    AgentEvent, AgentEventSender, AgentRunError, AgentRunOutcome, AgentRunRequest, AgentRunner,
};
use crate::http::{HttpFetch, ReqwestClient};

const DEFAULT_MAX_TOOL_TURNS: u64 = 50;
/// Default total timeout for an entire Ollama run (30 minutes).
const DEFAULT_RUN_TIMEOUT_SECS: u64 = 1800;

pub struct OllamaRunner {
    http: Arc<dyn HttpFetch>,
}

impl Default for OllamaRunner {
    fn default() -> Self {
        Self {
            http: Arc::new(ReqwestClient::new()),
        }
    }
}

impl OllamaRunner {
    pub fn with_http(http: Arc<dyn HttpFetch>) -> Self {
        Self { http }
    }
}

#[async_trait::async_trait]
impl AgentRunner for OllamaRunner {
    async fn run(
        &self,
        request: AgentRunRequest,
        events: AgentEventSender,
        cancellation: CancellationToken,
    ) -> Result<AgentRunOutcome, AgentRunError> {
        run_ollama(request, events, cancellation, &*self.http).await
    }
}

async fn run_ollama(
    request: AgentRunRequest,
    events: AgentEventSender,
    cancellation: CancellationToken,
    http: &dyn HttpFetch,
) -> Result<AgentRunOutcome, AgentRunError> {
    let endpoint = request
        .definition
        .endpoint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AgentRunError::Protocol("missing ollama endpoint".into()))?;

    let model = request
        .definition
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AgentRunError::Protocol("missing ollama model".into()))?;

    let url = format!("{}/api/chat", endpoint.trim_end_matches('/'));
    let workspace = canonicalize_workspace(&request.workspace_path)?;

    let max_tool_turns = request
        .definition
        .max_turns
        .unwrap_or(DEFAULT_MAX_TOOL_TURNS);

    let _ = events.send(AgentEvent::SessionStarted { session_id: None });
    let _ = events.send(AgentEvent::TurnStarted {
        turn: request.attempt,
    });

    // Build initial messages.
    let mut messages: Vec<serde_json::Value> = Vec::new();

    // System message: user-provided system prompt plus workspace context.
    let system_content = build_system_prompt(&request.definition.system_prompt, &workspace);
    messages.push(json!({
        "role": "system",
        "content": system_content,
    }));

    // User message: the rendered prompt.
    messages.push(json!({
        "role": "user",
        "content": request.prompt,
    }));

    let tools = file_tools();

    let run_timeout = request
        .definition
        .extra
        .get("run_timeout_secs")
        .and_then(|v| v.as_u64())
        .filter(|&s| s > 0)
        .unwrap_or(DEFAULT_RUN_TIMEOUT_SECS);

    let tool_loop = async {
        for _turn in 0..max_tool_turns {
            if cancellation.is_cancelled() {
                let _ = events.send(AgentEvent::TurnCancelled {
                    turn: request.attempt,
                });
                return Err(AgentRunError::Cancelled);
            }

            let body = json!({
                "model": model,
                "messages": messages,
                "tools": tools,
                "stream": false,
            });

            let response_payload = send_chat_request(
                http,
                &url,
                &body,
                request.timeout,
                &cancellation,
                &events,
                request.attempt,
            )
            .await?;

            let message = response_payload
                .get("message")
                .ok_or_else(|| AgentRunError::Protocol("missing message in response".into()))?;

            // Extract any text content the model produced alongside tool calls.
            let content = message
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("");

            // Check for tool calls.
            let tool_calls = message
                .get("tool_calls")
                .and_then(|v| v.as_array())
                .filter(|a| !a.is_empty());

            if let Some(tool_calls) = tool_calls {
                // Emit any text content as a notification.
                if !content.is_empty() {
                    let _ = events.send(AgentEvent::Notification {
                        message: content.to_string(),
                    });
                }

                // Push the assistant message into the conversation history.
                messages.push(message.clone());

                // Execute each tool call and collect tool-result messages.
                for tool_call in tool_calls {
                    let function = tool_call.get("function").ok_or_else(|| {
                        AgentRunError::Protocol("tool_call missing function field".into())
                    })?;
                    let name = function
                        .get("name")
                        .and_then(|n| n.as_str())
                        .unwrap_or("unknown");
                    let arguments = function.get("arguments").cloned().unwrap_or(json!({}));

                    let result = match name {
                        "write_file" => execute_write_file(arguments, &workspace)?,
                        "read_file" => execute_read_file(arguments, &workspace)?,
                        "list_directory" => execute_list_directory(arguments, &workspace)?,
                        "run_shell" => execute_run_shell(arguments, &workspace)?,
                        _ => {
                            return Err(AgentRunError::Protocol(format!("unknown tool: {name}")));
                        }
                    };

                    let _ = events.send(AgentEvent::Notification {
                        message: format!("[{name}] {result}"),
                    });

                    messages.push(json!({
                        "role": "tool",
                        "content": result,
                    }));
                }

                continue;
            }

            // No tool calls: the model produced a final text response.
            if !content.is_empty() {
                let _ = events.send(AgentEvent::Notification {
                    message: content.to_string(),
                });
            }
            break;
        }

        let _ = events.send(AgentEvent::TurnCompleted {
            turn: request.attempt,
        });
        Ok(AgentRunOutcome { succeeded: true })
    };

    match tokio::time::timeout(std::time::Duration::from_secs(run_timeout), tool_loop).await {
        Ok(result) => result,
        Err(_) => {
            let _ = events.send(AgentEvent::TurnFailed {
                turn: request.attempt,
                message: format!("ollama run exceeded {run_timeout}s total timeout"),
            });
            Err(AgentRunError::Timeout)
        }
    }
}

async fn send_chat_request(
    http: &dyn HttpFetch,
    url: &str,
    body: &serde_json::Value,
    timeout: Option<std::time::Duration>,
    cancellation: &CancellationToken,
    events: &AgentEventSender,
    attempt: u64,
) -> Result<serde_json::Value, AgentRunError> {
    let work = async {
        let response = http
            .post(url, Vec::new(), body)
            .await
            .map_err(|e| AgentRunError::Failed(format!("ollama request failed: {e}")))?;

        if response.status != 200 {
            return Err(AgentRunError::Failed(format!(
                "ollama returned {}: {}",
                response.status, response.body
            )));
        }

        serde_json::from_str(&response.body)
            .map_err(|e| AgentRunError::Protocol(format!("malformed ollama response: {e}")))
    };

    let timed_work = async {
        match timeout {
            Some(dur) => tokio::time::timeout(dur, work)
                .await
                .map_err(|_| AgentRunError::Timeout)?,
            None => work.await,
        }
    };

    tokio::select! {
        result = timed_work => match result {
            Ok(payload) => Ok(payload),
            Err(AgentRunError::Cancelled) => {
                let _ = events.send(AgentEvent::TurnCancelled { turn: attempt });
                Err(AgentRunError::Cancelled)
            }
            Err(error) => {
                let _ = events.send(AgentEvent::TurnFailed {
                    turn: attempt,
                    message: error.to_string(),
                });
                Err(error)
            }
        },
        _ = cancellation.cancelled() => {
            let _ = events.send(AgentEvent::TurnCancelled { turn: attempt });
            Err(AgentRunError::Cancelled)
        }
    }
}

fn build_system_prompt(user_prompt: &Option<String>, workspace: &Path) -> String {
    let mut parts = Vec::new();
    if let Some(prompt) = user_prompt {
        if !prompt.is_empty() {
            parts.push(prompt.clone());
        }
    }
    parts.push(format!(
        "Your workspace directory is: {}\nUse the write_file, read_file, list_directory, and run_shell tools to work in this directory.",
        workspace.display()
    ));
    parts.join("\n\n")
}

fn file_tools() -> Vec<serde_json::Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": "write_file",
                "description": "Write content to a file in the workspace",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative path within the workspace" },
                        "content": { "type": "string", "description": "File content to write" }
                    },
                    "required": ["path", "content"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "read_file",
                "description": "Read the contents of a file in the workspace",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative path within the workspace" }
                    },
                    "required": ["path"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "list_directory",
                "description": "List files and directories in the workspace",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string", "description": "Relative directory path within the workspace" }
                    },
                    "required": ["path"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "run_shell",
                "description": "Run a shell command in the workspace directory",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "command": { "type": "string", "description": "Shell command to execute" }
                    },
                    "required": ["command"]
                }
            }
        }),
    ]
}

fn safe_path(input: &str, workspace: &Path) -> Result<PathBuf, AgentRunError> {
    if input.starts_with('/') {
        return Err(AgentRunError::Protocol(format!(
            "path must be relative, got absolute: {input}"
        )));
    }
    if input.contains("..") {
        return Err(AgentRunError::Protocol(format!(
            "path must not contain .. traversal: {input}"
        )));
    }
    Ok(workspace.join(input))
}

fn execute_write_file(args: serde_json::Value, workspace: &Path) -> Result<String, AgentRunError> {
    let path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AgentRunError::Protocol("write_file missing path".into()))?;
    let content = args
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AgentRunError::Protocol("write_file missing content".into()))?;

    let full_path = safe_path(path, workspace)?;
    if let Some(parent) = full_path.parent() {
        std::fs::create_dir_all(parent).map_err(AgentRunError::Io)?;
    }
    std::fs::write(&full_path, content).map_err(AgentRunError::Io)?;
    Ok(format!("wrote {} bytes to {}", content.len(), path))
}

fn execute_read_file(args: serde_json::Value, workspace: &Path) -> Result<String, AgentRunError> {
    let path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AgentRunError::Protocol("read_file missing path".into()))?;

    let full_path = safe_path(path, workspace)?;
    let content = std::fs::read_to_string(&full_path).map_err(AgentRunError::Io)?;
    Ok(content)
}

fn execute_list_directory(
    args: serde_json::Value,
    workspace: &Path,
) -> Result<String, AgentRunError> {
    let path = args
        .get("path")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AgentRunError::Protocol("list_directory missing path".into()))?;

    let full_path = safe_path(path, workspace)?;
    let mut entries = Vec::new();
    let read_dir = std::fs::read_dir(&full_path).map_err(AgentRunError::Io)?;
    for entry in read_dir {
        let entry = entry.map_err(AgentRunError::Io)?;
        let name = entry.file_name().to_string_lossy().to_string();
        let is_dir = entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false);
        entries.push(if is_dir { format!("{name}/") } else { name });
    }
    entries.sort();
    Ok(entries.join("\n"))
}

/// Maximum shell output size (16 KB).
const MAX_SHELL_OUTPUT: usize = 16 * 1024;

fn execute_run_shell(args: serde_json::Value, workspace: &Path) -> Result<String, AgentRunError> {
    let command = args
        .get("command")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AgentRunError::Protocol("run_shell missing command".into()))?;

    if command.trim().is_empty() {
        return Err(AgentRunError::Protocol("run_shell: empty command".into()));
    }

    let output = std::process::Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(workspace)
        .output()
        .map_err(|e| AgentRunError::Failed(format!("run_shell exec failed: {e}")))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut result = String::new();

    if !stdout.is_empty() {
        result.push_str(&stdout);
    }
    if !stderr.is_empty() {
        if !result.is_empty() {
            result.push('\n');
        }
        result.push_str(&stderr);
    }

    if !output.status.success() {
        result.push_str(&format!(
            "\nexited with code {}",
            output.status.code().unwrap_or(-1)
        ));
    }

    if result.len() > MAX_SHELL_OUTPUT {
        result.truncate(MAX_SHELL_OUTPUT);
        result.push_str("\n... output truncated");
    }

    Ok(result)
}

fn canonicalize_workspace(path: &Path) -> Result<PathBuf, AgentRunError> {
    let canonical = path.canonicalize().map_err(AgentRunError::Io)?;
    if !canonical.is_dir() {
        return Err(AgentRunError::Protocol(format!(
            "workspace_path is not a directory: {}",
            canonical.display()
        )));
    }
    Ok(canonical)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn safe_path_rejects_absolute_paths() {
        let workspace = std::env::temp_dir();
        let result = safe_path("/etc/passwd", &workspace);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("relative"));
    }

    #[test]
    fn safe_path_rejects_parent_dir_traversal() {
        let workspace = std::env::temp_dir();
        let result = safe_path("../../../etc/passwd", &workspace);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains(".."));
    }

    #[test]
    fn safe_path_accepts_normal_relative_paths() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().to_path_buf();
        let result = safe_path("src/main.rs", &workspace);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), workspace.join("src/main.rs"));
    }

    #[test]
    fn write_file_creates_file_in_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().to_path_buf();
        let canonical = workspace.canonicalize().unwrap();

        let result = execute_write_file(
            json!({"path": "hello.txt", "content": "hello world"}),
            &canonical,
        )
        .unwrap();

        assert!(result.contains("wrote"));
        assert_eq!(
            fs::read_to_string(canonical.join("hello.txt")).unwrap(),
            "hello world"
        );
    }

    #[test]
    fn write_file_creates_parent_directories() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().to_path_buf();
        let canonical = workspace.canonicalize().unwrap();

        execute_write_file(
            json!({"path": "src/lib.rs", "content": "pub mod foo;"}),
            &canonical,
        )
        .unwrap();

        assert!(canonical.join("src/lib.rs").exists());
        assert_eq!(
            fs::read_to_string(canonical.join("src/lib.rs")).unwrap(),
            "pub mod foo;"
        );
    }

    #[test]
    fn read_file_returns_file_contents() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().to_path_buf();
        let canonical = workspace.canonicalize().unwrap();
        fs::write(canonical.join("test.txt"), "test content").unwrap();

        let result = execute_read_file(json!({"path": "test.txt"}), &canonical).unwrap();
        assert_eq!(result, "test content");
    }

    #[test]
    fn list_directory_returns_entries() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().to_path_buf();
        let canonical = workspace.canonicalize().unwrap();
        fs::write(canonical.join("a.txt"), "").unwrap();
        fs::create_dir(canonical.join("subdir")).unwrap();
        fs::write(canonical.join("b.txt"), "").unwrap();

        let result = execute_list_directory(json!({"path": "."}), &canonical).unwrap();
        assert!(result.contains("a.txt"));
        assert!(result.contains("b.txt"));
        assert!(result.contains("subdir/"));
    }

    #[test]
    fn run_shell_echoes_output() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().to_path_buf();
        let canonical = workspace.canonicalize().unwrap();

        let result = execute_run_shell(json!({"command": "echo hello"}), &canonical).unwrap();

        assert!(
            result.contains("hello"),
            "expected 'hello' in output, got: {result}"
        );
    }

    #[test]
    fn run_shell_rejects_empty_command() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().to_path_buf();
        let canonical = workspace.canonicalize().unwrap();

        let result = execute_run_shell(json!({"command": ""}), &canonical);

        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("empty"));
    }

    #[test]
    fn run_shell_reports_nonzero_exit() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().to_path_buf();
        let canonical = workspace.canonicalize().unwrap();

        let result = execute_run_shell(json!({"command": "exit 1"}), &canonical).unwrap();

        assert!(
            result.contains("exited with code 1"),
            "expected exit code in output, got: {result}"
        );
    }

    #[test]
    fn run_shell_runs_in_workspace_directory() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = dir.path().to_path_buf();
        let canonical = workspace.canonicalize().unwrap();

        let result = execute_run_shell(json!({"command": "pwd"}), &canonical).unwrap();

        assert!(
            result.contains(&*canonical.to_string_lossy()),
            "expected workspace path in pwd output, got: {result}"
        );
    }
}
