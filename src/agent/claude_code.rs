use tokio_util::sync::CancellationToken;

use crate::agent::{
    shell::run_shell_process, AgentEventSender, AgentRunError, AgentRunOutcome, AgentRunRequest,
    AgentRunner,
};

#[derive(Default)]
pub struct ClaudeCodeRunner {
    _private: (),
}

#[async_trait::async_trait]
impl AgentRunner for ClaudeCodeRunner {
    async fn run(
        &self,
        mut request: AgentRunRequest,
        events: AgentEventSender,
        cancellation: CancellationToken,
    ) -> Result<AgentRunOutcome, AgentRunError> {
        append_flags(&mut request);
        run_shell_process(request, events, cancellation).await
    }
}

/// Appends the flags Claude Code needs to run non-interactively and
/// actually create files:
///
/// - `--print` (or `-p`) so Claude processes the prompt and exits
///   instead of starting an interactive session.
/// - `--dangerously-skip-permissions` so file writes bypass the
///   interactive approval dialog.
fn append_flags(request: &mut AgentRunRequest) {
    let Some(command) = request.definition.command.as_mut() else {
        return;
    };

    // Ensure --print is present so Claude runs non-interactively.
    if !command.contains("--print") && !command.contains(" -p") && !command.contains("-p ") {
        command.push_str(" --print");
    }

    // Ensure auto-approve is present so Claude writes files without asking.
    if !command.contains("--dangerously-skip-permissions") {
        command.push_str(" --dangerously-skip-permissions");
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
