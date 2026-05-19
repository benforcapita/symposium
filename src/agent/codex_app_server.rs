use tokio_util::sync::CancellationToken;

use crate::agent::{
    shell::run_shell_process, AgentEventSender, AgentRunError, AgentRunOutcome, AgentRunRequest,
    AgentRunner,
};

#[derive(Default)]
pub struct CodexAppServerRunner {
    _private: (),
}

#[async_trait::async_trait]
impl AgentRunner for CodexAppServerRunner {
    async fn run(
        &self,
        mut request: AgentRunRequest,
        events: AgentEventSender,
        cancellation: CancellationToken,
    ) -> Result<AgentRunOutcome, AgentRunError> {
        validate_command(&request)?;
        rewrite_command(&mut request);
        run_shell_process(request, events, cancellation).await
    }
}

fn validate_command(request: &AgentRunRequest) -> Result<(), AgentRunError> {
    let command = request
        .definition
        .command
        .as_deref()
        .map(str::trim)
        .filter(|command| !command.is_empty())
        .ok_or_else(|| AgentRunError::Protocol("missing codex command".into()))?;

    if command.contains("app-server") {
        tracing::warn!(
            "codex app-server mode does not create files; use `codex exec` for file-editing agents"
        );
    }

    Ok(())
}

/// Rewrites the codex command so it actually creates files.
///
/// The old default `codex app-server --full-auto` starts an HTTP server
/// that never processes a prompt or writes files.  The correct non-interactive
/// invocation is `codex exec` with `--dangerously-bypass-approvals-and-sandbox`
/// so Codex can write to disk without interactive approval.
fn rewrite_command(request: &mut AgentRunRequest) {
    let Some(command) = request.definition.command.as_mut() else {
        return;
    };

    // Replace `app-server` subcommand with `exec`.
    if command.contains("app-server") {
        *command = command.replace("app-server", "exec");
    }

    // Remove stale --full-auto flag (not valid for `codex exec`).
    *command = command.replace(" --full-auto", "");

    // Ensure the exec command can write files without interactive approval.
    if !command.contains("--dangerously-bypass-approvals-and-sandbox") {
        command.push_str(" --dangerously-bypass-approvals-and-sandbox");
    }

    // Ensure sandbox allows workspace writes.
    if !command.contains("--sandbox")
        && !command.contains("--dangerously-bypass-approvals-and-sandbox")
    {
        command.push_str(" -s workspace-write");
    }

    append_model_arg(request);
}

fn append_model_arg(request: &mut AgentRunRequest) {
    let Some(model) = request
        .definition
        .model
        .as_deref()
        .map(str::trim)
        .filter(|model| !model.is_empty())
    else {
        return;
    };
    let Some(command) = request.definition.command.as_mut() else {
        return;
    };

    command.push_str(" --model ");
    command.push_str(&shell_words::quote(model));
}
