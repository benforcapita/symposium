use tokio_util::sync::CancellationToken;

use crate::agent::{
    claude_code::ClaudeCodeRunner, codex_app_server::CodexAppServerRunner, ollama::OllamaRunner,
    shell::ShellRunner, AgentEventSender, AgentRunError, AgentRunOutcome, AgentRunRequest,
    AgentRunner,
};

/// Routes agent run requests to the appropriate runner based on `definition.kind`.
#[derive(Default)]
pub struct DispatchingRunner {
    shell: ShellRunner,
    claude: ClaudeCodeRunner,
    codex: CodexAppServerRunner,
    ollama: OllamaRunner,
}

#[async_trait::async_trait]
impl AgentRunner for DispatchingRunner {
    async fn run(
        &self,
        request: AgentRunRequest,
        events: AgentEventSender,
        cancellation: CancellationToken,
    ) -> Result<AgentRunOutcome, AgentRunError> {
        let kind = request.definition.kind.to_lowercase();
        match kind.as_str() {
            "claude_code" => self.claude.run(request, events, cancellation).await,
            "codex_app_server" => self.codex.run(request, events, cancellation).await,
            "ollama" => self.ollama.run(request, events, cancellation).await,
            "shell" => self.shell.run(request, events, cancellation).await,
            _ => {
                // Fallback to shell for unknown kinds to remain extensible
                self.shell.run(request, events, cancellation).await
            }
        }
    }
}
