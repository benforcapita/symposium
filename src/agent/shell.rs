use std::{collections::VecDeque, io::ErrorKind, path::PathBuf};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
};
use tokio_util::sync::CancellationToken;

use crate::agent::{
    AgentEvent, AgentEventSender, AgentRunError, AgentRunOutcome, AgentRunRequest, AgentRunner,
};

const SUMMARY_LIMIT: usize = 16 * 1024;

#[derive(Default)]
pub struct ShellRunner {
    _private: (),
}

#[async_trait::async_trait]
impl AgentRunner for ShellRunner {
    async fn run(
        &self,
        request: AgentRunRequest,
        events: AgentEventSender,
        cancellation: CancellationToken,
    ) -> Result<AgentRunOutcome, AgentRunError> {
        run_shell_process(request, events, cancellation).await
    }
}

pub(crate) async fn run_shell_process(
    request: AgentRunRequest,
    events: AgentEventSender,
    cancellation: CancellationToken,
) -> Result<AgentRunOutcome, AgentRunError> {
    let command = request
        .definition
        .command
        .as_deref()
        .map(str::trim)
        .filter(|command| !command.is_empty())
        .ok_or_else(|| AgentRunError::Protocol("missing agent command".into()))?
        .to_string();
    let workspace_path = canonical_workspace_path(request.workspace_path)?;

    let _ = events.send(AgentEvent::SessionStarted { session_id: None });
    let _ = events.send(AgentEvent::TurnStarted {
        turn: request.attempt,
    });

    let mut child = Command::new("bash")
        .arg("-lc")
        .arg(command)
        .current_dir(workspace_path)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;

    if let Some(mut stdin) = child.stdin.take() {
        let prompt = request.prompt.clone();
        tokio::spawn(async move {
            match stdin.write_all(prompt.as_bytes()).await {
                Ok(()) => stdin.shutdown().await,
                Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(()),
                Err(error) => Err(error),
            }
        });
    }

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AgentRunError::Protocol("failed to capture stdout".into()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| AgentRunError::Protocol("failed to capture stderr".into()))?;
    let stdout_task = tokio::spawn(read_stream(stdout));
    let stderr_task = tokio::spawn(read_stream(stderr));

    let status = wait_for_child(&mut child, request.timeout, cancellation.clone()).await;

    if matches!(
        status,
        Err(AgentRunError::Timeout | AgentRunError::Cancelled)
    ) {
        let _ = child.kill().await;
        let _ = child.wait().await;
    }

    let stdout = join_stream(stdout_task).await?;
    let stderr = join_stream(stderr_task).await?;
    emit_output_summaries(&events, &stdout, &stderr);

    match status {
        Ok(status) if status.success() => {
            let _ = events.send(AgentEvent::TurnCompleted {
                turn: request.attempt,
            });
            Ok(AgentRunOutcome { succeeded: true })
        }
        Ok(status) => {
            let message = format!("process exited with {status}");
            let _ = events.send(AgentEvent::TurnFailed {
                turn: request.attempt,
                message: message.clone(),
            });
            Err(AgentRunError::Failed(message))
        }
        Err(AgentRunError::Cancelled) => {
            let _ = events.send(AgentEvent::TurnCancelled {
                turn: request.attempt,
            });
            Err(AgentRunError::Cancelled)
        }
        Err(error) => {
            let message = error.to_string();
            let _ = events.send(AgentEvent::TurnFailed {
                turn: request.attempt,
                message,
            });
            Err(error)
        }
    }
}

fn canonical_workspace_path(workspace_path: PathBuf) -> Result<PathBuf, AgentRunError> {
    let workspace_path = workspace_path.canonicalize()?;
    if !workspace_path.is_dir() {
        return Err(AgentRunError::Protocol(format!(
            "workspace_path is not a directory: {}",
            workspace_path.display()
        )));
    }
    Ok(workspace_path)
}

async fn wait_for_child(
    child: &mut tokio::process::Child,
    timeout: Option<std::time::Duration>,
    cancellation: CancellationToken,
) -> Result<std::process::ExitStatus, AgentRunError> {
    let timeout_future = async {
        if let Some(timeout) = timeout {
            tokio::time::sleep(timeout).await;
        } else {
            std::future::pending::<()>().await;
        }
    };

    tokio::select! {
        status = child.wait() => Ok(status?),
        _ = timeout_future => Err(AgentRunError::Timeout),
        _ = cancellation.cancelled() => Err(AgentRunError::Cancelled),
    }
}

async fn read_stream(mut stream: impl tokio::io::AsyncRead + Unpin) -> std::io::Result<Vec<u8>> {
    let mut tail = VecDeque::with_capacity(SUMMARY_LIMIT);
    let mut buffer = [0_u8; 8192];

    loop {
        let read = stream.read(&mut buffer).await?;
        if read == 0 {
            break;
        }

        for byte in &buffer[..read] {
            if tail.len() == SUMMARY_LIMIT {
                tail.pop_front();
            }
            tail.push_back(*byte);
        }
    }

    Ok(tail.into_iter().collect())
}

async fn join_stream(
    task: tokio::task::JoinHandle<std::io::Result<Vec<u8>>>,
) -> Result<Vec<u8>, AgentRunError> {
    task.await
        .map_err(|error| AgentRunError::Failed(format!("stream task failed: {error}")))?
        .map_err(AgentRunError::Io)
}

fn emit_output_summaries(events: &AgentEventSender, stdout: &[u8], stderr: &[u8]) {
    let stdout = summarize(stdout);
    if !stdout.is_empty() {
        let _ = events.send(AgentEvent::Notification {
            message: format!("stdout:\n{stdout}"),
        });
    }

    let stderr = summarize(stderr);
    if !stderr.is_empty() {
        let _ = events.send(AgentEvent::Notification {
            message: format!("stderr:\n{stderr}"),
        });
    }
}

fn summarize(bytes: &[u8]) -> String {
    let start = bytes.len().saturating_sub(SUMMARY_LIMIT);
    String::from_utf8_lossy(&bytes[start..]).to_string()
}
