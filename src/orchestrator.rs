use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use crate::{
    agent::{
        select_runtime_for_issue, AgentEvent, AgentRunError, AgentRunRequest, AgentRunner,
        AgentSelectionError,
    },
    config::{AgentDefinition, AgentRegistryConfig, DispatchConfig},
    domain::{Issue, NormalizedState, TokenTotals},
    prompt::{render_prompt, PromptError},
    tracker::{IssueTracker, TrackerError},
    workspace::sanitize_workspace_key,
};
use thiserror::Error;
use tokio_util::sync::CancellationToken;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningEntry {
    pub issue_id: String,
    pub runtime_name: String,
    pub state: String,
    pub attempt: u64,
}

#[derive(Debug, Clone)]
pub struct DispatchContext {
    pub active_states: HashSet<String>,
    pub terminal_states: Vec<String>,
    pub claimed: HashSet<String>,
    pub global_slots: usize,
    pub running: Vec<RunningEntry>,
    pub max_by_state: HashMap<String, u64>,
    pub max_by_runtime: HashMap<String, u64>,
}

impl DispatchContext {
    pub fn for_test(
        active_states: Vec<impl Into<String>>,
        terminal_states: Vec<impl Into<String>>,
        global_slots: usize,
    ) -> Self {
        Self {
            active_states: active_states
                .into_iter()
                .map(|s| s.into().to_lowercase())
                .collect(),
            terminal_states: terminal_states.into_iter().map(|s| s.into()).collect(),
            claimed: HashSet::new(),
            global_slots,
            running: Vec::new(),
            max_by_state: HashMap::new(),
            max_by_runtime: HashMap::new(),
        }
    }
}

pub fn sort_for_dispatch(mut issues: Vec<Issue>) -> Vec<Issue> {
    issues.sort_by(|a, b| {
        let priority_cmp = match (a.priority, b.priority) {
            (Some(ap), Some(bp)) => bp.cmp(&ap),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        };
        priority_cmp
            .then_with(|| a.created_at.cmp(&b.created_at))
            .then_with(|| a.identifier.cmp(&b.identifier))
    });
    issues
}

pub fn should_dispatch(issue: &Issue, context: &DispatchContext) -> bool {
    if !context
        .active_states
        .contains(issue.normalized_state().as_str())
    {
        return false;
    }

    if issue.has_non_terminal_blocker(&context.terminal_states) {
        return false;
    }

    if context.claimed.contains(&issue.id) {
        return false;
    }

    if context.running.len() >= context.global_slots {
        return false;
    }

    if let Some(&max) = context.max_by_state.get(issue.normalized_state().as_str()) {
        let current = context
            .running
            .iter()
            .filter(|e| NormalizedState::new(&e.state) == issue.normalized_state())
            .count() as u64;
        if current >= max {
            return false;
        }
    }

    // Per-runtime limit cannot be checked without knowing the issue's runtime.
    // Returning true to allow dispatch.
    true
}

pub struct Orchestrator<T, R: AgentRunner> {
    tracker: T,
    runner: Arc<R>,
    pub state: OrchestratorState,
    active_states: HashSet<String>,
    terminal_states: Vec<String>,
    global_slots: usize,
    max_by_state: HashMap<String, u64>,
    max_by_runtime: HashMap<String, u64>,
    registry: AgentRegistryConfig,
    dispatch: DispatchConfig,
    prompt_template: String,
    workspace_root: Option<PathBuf>,
    before_run: Option<String>,
    after_run: Option<String>,
    auto_progress: Option<AutoProgressConfig>,
    flat_workspace: bool,
    completion_tx: tokio::sync::mpsc::UnboundedSender<WorkerCompletion>,
    completion_rx: tokio::sync::mpsc::UnboundedReceiver<WorkerCompletion>,
}

/// Result sent from a spawned agent task back to the orchestrator.
#[derive(Debug)]
pub struct WorkerCompletion {
    pub issue_id: String,
    pub succeeded: bool,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AutoProgressConfig {
    pub from: String,
    pub to: String,
    pub done: String,
}

#[derive(Debug, Clone)]
pub struct OrchestratorConfig {
    pub active_states: Vec<String>,
    pub terminal_states: Vec<String>,
    pub global_slots: usize,
    pub max_by_state: HashMap<String, u64>,
    pub max_by_runtime: HashMap<String, u64>,
    pub registry: AgentRegistryConfig,
    pub dispatch: DispatchConfig,
    pub prompt_template: String,
    pub workspace_root: Option<PathBuf>,
    pub before_run: Option<String>,
    pub after_run: Option<String>,
    pub flat_workspace: bool,
    pub auto_progress: Option<AutoProgressConfig>,
}

impl Default for OrchestratorConfig {
    fn default() -> Self {
        Self {
            active_states: Vec::new(),
            terminal_states: Vec::new(),
            global_slots: 1,
            max_by_state: HashMap::new(),
            max_by_runtime: HashMap::new(),
            registry: AgentRegistryConfig {
                default: "shell".into(),
                definitions: HashMap::new(),
            },
            dispatch: DispatchConfig {
                default_agent: None,
                agent_by_label: HashMap::new(),
                agent_by_state: HashMap::new(),
            },
            prompt_template: "{{ issue.identifier }}: {{ issue.title }}".into(),
            workspace_root: None,
            before_run: None,
            after_run: None,
            flat_workspace: false,
            auto_progress: None,
        }
    }
}

#[derive(Debug, Error)]
pub enum OrchestratorError {
    #[error(transparent)]
    Tracker(#[from] TrackerError),
    #[error(transparent)]
    AgentSelection(#[from] AgentSelectionError),
    #[error(transparent)]
    Prompt(#[from] PromptError),
    #[error(transparent)]
    AgentRun(#[from] AgentRunError),
}

impl<T, R> Orchestrator<T, R>
where
    T: IssueTracker,
    R: AgentRunner + 'static,
{
    pub fn new(tracker: T, runner: R, config: OrchestratorConfig) -> Self {
        let (completion_tx, completion_rx) = tokio::sync::mpsc::unbounded_channel();
        Self {
            tracker,
            runner: Arc::new(runner),
            state: OrchestratorState::for_test(),
            active_states: config
                .active_states
                .into_iter()
                .map(|state| state.to_lowercase())
                .collect(),
            terminal_states: config.terminal_states,
            global_slots: config.global_slots,
            max_by_state: config.max_by_state,
            max_by_runtime: config.max_by_runtime,
            registry: config.registry,
            dispatch: config.dispatch,
            prompt_template: config.prompt_template,
            workspace_root: config.workspace_root,
            before_run: config.before_run,
            after_run: config.after_run,
            flat_workspace: config.flat_workspace,
            auto_progress: config.auto_progress,
            completion_tx,
            completion_rx,
        }
    }

    pub fn for_test(tracker: T, runner: R) -> Self {
        let (completion_tx, completion_rx) = tokio::sync::mpsc::unbounded_channel();
        Self {
            tracker,
            runner: Arc::new(runner),
            state: OrchestratorState::for_test(),
            active_states: HashSet::from(["todo".into(), "in progress".into()]),
            terminal_states: vec!["Done".into(), "Closed".into()],
            global_slots: 1,
            max_by_state: HashMap::new(),
            max_by_runtime: HashMap::new(),
            registry: AgentRegistryConfig {
                default: "fake".into(),
                definitions: HashMap::from([(
                    "fake".into(),
                    AgentDefinition::minimal("shell", "true"),
                )]),
            },
            dispatch: DispatchConfig {
                default_agent: Some("fake".into()),
                agent_by_label: HashMap::new(),
                agent_by_state: HashMap::new(),
            },
            prompt_template: "{{ issue.title }}".into(),
            workspace_root: None,
            before_run: None,
            after_run: None,
            flat_workspace: false,
            auto_progress: None,
            completion_tx,
            completion_rx,
        }
    }

    pub fn clear_retry(&mut self, issue_id: &str) {
        self.state.retry_attempts.remove(issue_id);
        self.state.release_claim(issue_id);
    }

    pub async fn tick_once(&mut self) -> Result<(), OrchestratorError> {
        // Drain completions from previously spawned runs.
        while let Ok(completion) = self.completion_rx.try_recv() {
            if completion.succeeded {
                if let Some(ref auto) = self.auto_progress {
                    if let Err(error) = self
                        .tracker
                        .update_issue_state(&completion.issue_id, &auto.done)
                        .await
                    {
                        tracing::warn!(
                            "auto-progress done-state update failed for {}: {error}",
                            completion.issue_id
                        );
                    }
                }
            }

            let exit = if completion.succeeded {
                WorkerExitReason::Normal
            } else {
                WorkerExitReason::Failed(
                    completion
                        .error_message
                        .unwrap_or_else(|| "agent run failed".into()),
                )
            };
            self.state
                .on_worker_exit(&completion.issue_id, exit, Instant::now());
        }

        self.reconcile_running().await?;

        let issues = sort_for_dispatch(self.tracker.fetch_candidate_issues().await?);
        for issue in issues {
            let mut context = self.dispatch_context();
            if !should_dispatch(&issue, &context) {
                continue;
            }

            let runtime_name =
                match select_runtime_for_issue(&issue, &self.dispatch, &self.registry) {
                    Ok(name) => name,
                    Err(error) => {
                        tracing::warn!("skipping dispatch for {}: {error}", issue.id);
                        continue;
                    }
                };
            if !runtime_has_slot(&runtime_name, &context) {
                continue;
            }

            // Skip issues whose retry delay has not yet elapsed.
            if !self.state.retry_ready(&issue.id, Instant::now()) {
                continue;
            }

            let attempt = self
                .state
                .retry_attempts
                .get(&issue.id)
                .map(|retry| retry.attempt)
                .unwrap_or(0);
            self.state.clear_retry(&issue.id);
            self.state
                .mark_running_with_retry_attempt(issue.clone(), &runtime_name, attempt);
            context.running.push(RunningEntry {
                issue_id: issue.id.clone(),
                runtime_name: runtime_name.clone(),
                state: issue.state.clone(),
                attempt,
            });

            if let Some(ref auto) = self.auto_progress {
                if issue.normalized_state().as_str() == auto.from.to_lowercase() {
                    if let Err(error) = self.tracker.update_issue_state(&issue.id, &auto.to).await {
                        tracing::warn!(
                            "auto-progress from-state update failed for {}: {error}",
                            issue.id
                        );
                    }
                }
            }

            let definition = match self.registry.definitions.get(&runtime_name) {
                Some(def) => def.clone(),
                None => {
                    tracing::warn!("runtime definition not found: {runtime_name}");
                    self.state.on_worker_exit(
                        &issue.id,
                        WorkerExitReason::Failed(format!("runtime not found: {runtime_name}")),
                        Instant::now(),
                    );
                    continue;
                }
            };

            let rendered =
                match render_prompt(&self.prompt_template, &issue, Some((attempt + 1) as i64)) {
                    Ok(r) => r,
                    Err(error) => {
                        tracing::warn!("prompt render failed for {}: {error}", issue.id);
                        self.state.on_worker_exit(
                            &issue.id,
                            WorkerExitReason::Failed(error.to_string()),
                            Instant::now(),
                        );
                        continue;
                    }
                };
            let prompt = match &definition.system_prompt {
                Some(system_prompt) if !system_prompt.trim().is_empty() => {
                    format!(
                        "{}

{}",
                        system_prompt.trim(),
                        rendered
                    )
                }
                _ => rendered,
            };

            let workspace_path = self.workspace_path(&issue.identifier);
            if let Some(ref _root) = self.workspace_root {
                let _ = tokio::fs::create_dir_all(&workspace_path).await;
            }

            // Build the request and spawn the run as a background task.
            let request = AgentRunRequest::new(
                runtime_name,
                definition,
                issue.clone(),
                attempt + 1,
                workspace_path.clone(),
                prompt,
            );

            let runner = self.runner.clone();
            let before_run = self.before_run.clone();
            let after_run = self.after_run.clone();
            let completion_tx = self.completion_tx.clone();

            let completion_issue_id = issue.id.clone();

            tokio::spawn(async move {
                if let Some(ref script) = before_run {
                    let _ = run_hook(script, &workspace_path).await;
                }

                let (events, _) = tokio::sync::mpsc::unbounded_channel();
                let outcome_result = runner.run(request, events, CancellationToken::new()).await;

                if let Some(ref script) = after_run {
                    let _ = run_hook(script, &workspace_path).await;
                }

                let succeeded = outcome_result
                    .as_ref()
                    .map(|o| o.succeeded)
                    .unwrap_or(false);
                let error_message = outcome_result.err().map(|e| e.to_string());

                let _ = completion_tx.send(WorkerCompletion {
                    issue_id: completion_issue_id,
                    succeeded,
                    error_message,
                });
            });
        }

        Ok(())
    }

    async fn reconcile_running(&mut self) -> Result<(), OrchestratorError> {
        let running_ids: Vec<String> = self.state.running.keys().cloned().collect();
        if running_ids.is_empty() {
            return Ok(());
        }

        let id_refs: Vec<&str> = running_ids.iter().map(String::as_str).collect();
        let states = self.tracker.fetch_issue_states_by_ids(&id_refs).await?;
        for issue_id in running_ids {
            let Some(state) = states.get(&issue_id) else {
                continue;
            };
            let normalized = NormalizedState::new(state);
            if !self.active_states.contains(normalized.as_str()) {
                self.state.running.remove(&issue_id);
                self.state.release_claim(&issue_id);
            }
        }

        Ok(())
    }

    fn dispatch_context(&self) -> DispatchContext {
        DispatchContext {
            active_states: self.active_states.clone(),
            terminal_states: self.terminal_states.clone(),
            claimed: self.state.claimed.clone(),
            global_slots: self.global_slots,
            running: self.state.running.values().cloned().collect(),
            max_by_state: self.max_by_state.clone(),
            max_by_runtime: self.max_by_runtime.clone(),
        }
    }

    fn workspace_path(&self, identifier: &str) -> PathBuf {
        match &self.workspace_root {
            Some(root) if self.flat_workspace => root.clone(),
            Some(root) => root.join(sanitize_workspace_key(identifier)),
            None => std::env::temp_dir(),
        }
    }
}

fn runtime_has_slot(runtime_name: &str, context: &DispatchContext) -> bool {
    if let Some(&max) = context.max_by_runtime.get(runtime_name) {
        let current = context
            .running
            .iter()
            .filter(|entry| entry.runtime_name == runtime_name)
            .count() as u64;
        current < max
    } else {
        true
    }
}

async fn run_hook(script: &str, cwd: &std::path::Path) -> Result<(), std::io::Error> {
    let status = tokio::process::Command::new("sh")
        .arg("-lc")
        .arg(script)
        .current_dir(cwd)
        .status()
        .await?;
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other(format!("hook exited with {status}")))
    }
}

#[derive(Debug, Clone)]
pub struct RetryEntry {
    pub attempt: u64,
    pub delay: Duration,
    pub retry_at: Instant,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerExitReason {
    Normal,
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct OrchestratorState {
    pub claimed: HashSet<String>,
    pub running: HashMap<String, RunningEntry>,
    pub retry_attempts: HashMap<String, RetryEntry>,
    pub max_retry_backoff: Duration,
    pub token_totals: HashMap<String, TokenTotals>,
    pub rate_limits: HashMap<String, String>,
}

impl OrchestratorState {
    pub fn for_test() -> Self {
        Self {
            claimed: HashSet::new(),
            running: HashMap::new(),
            retry_attempts: HashMap::new(),
            max_retry_backoff: Duration::from_millis(25_000),
            token_totals: HashMap::new(),
            rate_limits: HashMap::new(),
        }
    }

    pub fn mark_running(&mut self, issue: Issue, runtime_name: &str) {
        self.mark_running_with_retry_attempt(issue, runtime_name, 0);
    }

    pub fn mark_running_with_retry_attempt(
        &mut self,
        issue: Issue,
        runtime_name: &str,
        attempt: u64,
    ) {
        let id = issue.id.clone();
        self.claimed.insert(id.clone());
        self.running.insert(
            id.clone(),
            RunningEntry {
                issue_id: id.clone(),
                runtime_name: runtime_name.to_string(),
                state: issue.state.clone(),
                attempt,
            },
        );
    }

    pub fn release_claim(&mut self, issue_id: &str) {
        self.claimed.remove(issue_id);
    }

    pub fn is_claimed(&self, issue_id: &str) -> bool {
        self.claimed.contains(issue_id)
    }

    pub fn on_worker_exit(&mut self, issue_id: &str, exit: WorkerExitReason, timestamp: Instant) {
        let cur_attempt = self
            .running
            .get(issue_id)
            .map(|entry| entry.attempt)
            .unwrap_or(0);
        let new_attempt = cur_attempt + 1;
        let delay = match exit {
            WorkerExitReason::Normal => Duration::from_millis(1_000),
            WorkerExitReason::Failed(_) => self.failed_retry_delay(new_attempt),
        };
        self.retry_attempts.insert(
            issue_id.to_string(),
            RetryEntry {
                attempt: new_attempt,
                delay,
                retry_at: timestamp + delay,
            },
        );
        self.running.remove(issue_id);
        self.release_claim(issue_id);
    }

    pub fn retry_ready(&self, issue_id: &str, timestamp: Instant) -> bool {
        self.retry_attempts
            .get(issue_id)
            .map(|retry| retry.retry_at <= timestamp)
            .unwrap_or(true)
    }

    pub fn clear_retry(&mut self, issue_id: &str) {
        self.retry_attempts.remove(issue_id);
    }

    pub fn apply_agent_event(&mut self, issue_id: &str, event: &AgentEvent) {
        match event {
            AgentEvent::TokensUpdated { totals } => {
                self.token_totals
                    .insert(issue_id.to_string(), totals.clone());
            }
            AgentEvent::RateLimitsUpdated { limits } => {
                self.rate_limits = limits.clone();
            }
            _ => {}
        }
    }

    fn failed_retry_delay(&self, attempt: u64) -> Duration {
        let exponent = attempt.saturating_sub(1).min(20) as u32;
        let delay = Duration::from_millis(10_000).saturating_mul(2_u32.saturating_pow(exponent));
        delay.min(self.max_retry_backoff)
    }
}
