use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use tokio_util::sync::CancellationToken;

use crate::{
    agent::{
        dispatch::DispatchingRunner, AgentEvent, AgentEventSender, AgentRunError, AgentRunOutcome,
        AgentRunRequest, AgentRunner,
    },
    board::{
        db::BoardDatabase,
        events::{BoardEvent, BoardEventHub},
        models::AgentConfigRecord,
        run_control::RunCancellationRegistry,
        tracker::LocalBoardTracker,
    },
    config::{AgentDefinition, AgentRegistryConfig, DispatchConfig, EffectiveConfig},
    orchestrator::{Orchestrator, OrchestratorConfig},
};

/// Runs the local board orchestrator poll loop as a background task.
pub async fn run_poll_loop(
    db: Arc<Mutex<BoardDatabase>>,
    events: BoardEventHub,
    repo_path: &Path,
    workflow_path: Option<PathBuf>,
    rerun_queue: Arc<Mutex<Vec<String>>>,
    run_cancellations: RunCancellationRegistry,
    tick_now: Arc<AtomicBool>,
) {
    let config = match build_orchestrator_config(&db, repo_path, workflow_path.as_deref()).await {
        Some(config) => config,
        None => {
            tracing::warn!("no enabled agents found; poll loop will not dispatch");
            return;
        }
    };

    let db_path = repo_path.join(".symposium").join("symposium.db");
    let tracker = match LocalBoardTracker::open_with_events(&db_path, Some(events.clone())) {
        Ok(tracker) => tracker,
        Err(error) => {
            tracing::error!("failed to open local board tracker: {error}");
            return;
        }
    };

    let runner = PersistingRunner {
        inner: DispatchingRunner::default(),
        db: db.clone(),
        events: events.clone(),
        run_cancellations,
    };

    let mut orchestrator = Orchestrator::new(tracker, runner, config);

    let interval = Duration::from_secs(10);
    loop {
        // Sleep between ticks, but wake immediately when dispatch is requested
        if !tick_now.load(Ordering::Relaxed) {
            tokio::time::sleep(interval).await;
        }
        tick_now.store(false, Ordering::Relaxed);

        let rerun_ids: Vec<String> = {
            if let Ok(mut queue) = rerun_queue.lock() {
                std::mem::take(&mut *queue)
            } else {
                vec![]
            }
        };
        for id in rerun_ids {
            orchestrator.clear_retry(&id);
        }

        if let Err(error) = orchestrator.tick_once().await {
            tracing::error!("orchestrator tick failed: {error}");
        }
    }
}

async fn build_orchestrator_config(
    db: &Arc<Mutex<BoardDatabase>>,
    repo_path: &Path,
    workflow_path: Option<&Path>,
) -> Option<OrchestratorConfig> {
    let board_agents = {
        let db = db.lock().ok()?;
        db.agents().ok().unwrap_or_default()
    };

    let (workflow_config, prompt_template) = if let Some(path) = workflow_path {
        load_workflow_config(path).await
    } else {
        let default_path = repo_path.join("WORKFLOW.md");
        if default_path.exists() {
            load_workflow_config(&default_path).await
        } else {
            (None, default_prompt())
        }
    };

    let active_states = board_active_states(db).await.unwrap_or_default();
    let terminal_states = board_terminal_states(db).await.unwrap_or_default();

    let registry = build_registry(&board_agents, workflow_config.as_ref().map(|c| &c.agents));

    if registry.definitions.is_empty() {
        return None;
    }

    let dispatch = workflow_config
        .as_ref()
        .map(|c| c.dispatch.clone())
        .unwrap_or_else(|| DispatchConfig {
            default_agent: Some(registry.default.clone()),
            agent_by_label: HashMap::new(),
            agent_by_state: HashMap::new(),
        });

    Some(OrchestratorConfig {
        active_states,
        terminal_states,
        global_slots: workflow_config
            .as_ref()
            .map(|c| c.agent.max_concurrent_agents as usize)
            .unwrap_or(1)
            .max(1),
        max_by_state: workflow_config
            .as_ref()
            .map(|c| c.agent.max_concurrent_agents_by_state.clone())
            .unwrap_or_default(),
        max_by_runtime: workflow_config
            .as_ref()
            .map(|c| c.agent.max_concurrent_agents_by_runtime.clone())
            .unwrap_or_default(),
        registry,
        dispatch,
        prompt_template,
        workspace_root: Some(repo_path.to_path_buf()),
        flat_workspace: true,
        before_run: workflow_config
            .as_ref()
            .and_then(|c| c.hooks.before_run.first().cloned()),
        after_run: workflow_config
            .as_ref()
            .and_then(|c| c.hooks.after_run.first().cloned()),
        auto_progress: Some(crate::orchestrator::AutoProgressConfig {
            from: "Todo".into(),
            to: "In Progress".into(),
            done: "Done".into(),
        }),
    })
}

async fn load_workflow_config(path: &Path) -> (Option<EffectiveConfig>, String) {
    match crate::workflow::load_workflow(path) {
        Ok(workflow) => {
            let prompt = workflow.prompt_template.clone();
            match EffectiveConfig::from_workflow(&workflow) {
                Ok(config) => (Some(config), prompt),
                Err(error) => {
                    tracing::warn!("failed to parse workflow config: {error}");
                    (None, prompt)
                }
            }
        }
        Err(error) => {
            tracing::warn!("failed to load workflow: {error}");
            (None, default_prompt())
        }
    }
}

fn default_prompt() -> String {
    "You are a coding agent working on issue {{ issue.identifier }}: {{ issue.title }}.

Description: {{ issue.description }}

IMPORTANT: You must create or edit actual files in the current working directory. Do not just describe what you would do or output code snippets. Use your file-editing tools to write changes directly to disk. If asked to create a file, create it. If asked to modify a file, modify it. Every file change must be persisted to the filesystem.".into()
}

async fn board_active_states(db: &Arc<Mutex<BoardDatabase>>) -> Result<Vec<String>, ()> {
    let db = db.lock().map_err(|_| ())?;
    Ok(db
        .states()
        .map_err(|_| ())?
        .into_iter()
        .filter(|s| s.is_active)
        .map(|s| s.name)
        .collect())
}

async fn board_terminal_states(db: &Arc<Mutex<BoardDatabase>>) -> Result<Vec<String>, ()> {
    let db = db.lock().map_err(|_| ())?;
    Ok(db
        .states()
        .map_err(|_| ())?
        .into_iter()
        .filter(|s| s.is_terminal)
        .map(|s| s.name)
        .collect())
}

fn build_registry(
    board_agents: &[AgentConfigRecord],
    workflow_registry: Option<&AgentRegistryConfig>,
) -> AgentRegistryConfig {
    let mut definitions = HashMap::new();

    if let Some(wr) = workflow_registry {
        definitions.extend(wr.definitions.clone());
    }

    for agent in board_agents.iter().filter(|a| a.enabled) {
        let turn_timeout_ms = agent
            .config
            .get("turn_timeout_ms")
            .and_then(|v| v.as_u64())
            .or_else(|| agent.config.get("turn_timeout").and_then(|v| v.as_u64()));

        let def = AgentDefinition {
            kind: agent.runner.clone(),
            command: agent.command.clone(),
            endpoint: agent.endpoint.clone(),
            model: agent.model.clone(),
            max_turns: None,
            system_prompt: agent.system_prompt.clone(),
            turn_timeout_ms,
            read_timeout_ms: None,
            stall_timeout_ms: None,
            extra: HashMap::new(),
        };
        definitions.insert(agent.name.clone(), def);
    }

    let default = definitions
        .keys()
        .next()
        .cloned()
        .unwrap_or_else(|| "shell".into());

    AgentRegistryConfig {
        default,
        definitions,
    }
}

/// Wrapper runner that persists run records to the board database and emits SSE events.
pub struct PersistingRunner {
    inner: DispatchingRunner,
    db: Arc<Mutex<BoardDatabase>>,
    events: BoardEventHub,
    run_cancellations: RunCancellationRegistry,
}

impl PersistingRunner {
    /// Creates a runner that records local-board run state and ticket comments.
    pub fn new(
        db: Arc<Mutex<BoardDatabase>>,
        events: BoardEventHub,
        run_cancellations: RunCancellationRegistry,
    ) -> Self {
        Self {
            inner: DispatchingRunner::default(),
            db,
            events,
            run_cancellations,
        }
    }
}

#[async_trait::async_trait]
impl AgentRunner for PersistingRunner {
    async fn run(
        &self,
        request: AgentRunRequest,
        events: AgentEventSender,
        cancellation: CancellationToken,
    ) -> Result<AgentRunOutcome, AgentRunError> {
        let run = {
            let db = self
                .db
                .lock()
                .map_err(|_| AgentRunError::Protocol("db lock poisoned".into()))?;
            db.create_run(
                &request.issue.id,
                Some(&request.runtime_name),
                "running",
                request.attempt as i64,
            )
            .map_err(|e| AgentRunError::Protocol(format!("db error: {e}")))?
        };

        let run_token = cancellation.child_token();
        self.run_cancellations
            .register(run.id.clone(), run_token.clone());

        self.events.publish(BoardEvent::RunCreated {
            run_id: run.id.clone(),
            ticket_id: run.ticket_id.clone(),
            agent_id: run.agent_id.clone(),
            status: "running".into(),
            attempt: run.attempt,
            needs_approval: false,
        });

        let (inner_tx, mut inner_rx) = tokio::sync::mpsc::unbounded_channel::<AgentEvent>();
        let db_clone = self.db.clone();
        let events_clone = self.events.clone();
        let run_id = run.id.clone();
        let request_clone = request.clone();
        let runtime_name = request.runtime_name.clone();

        let forward_task = tokio::spawn(async move {
            while let Some(event) = inner_rx.recv().await {
                let _ = events.send(event.clone());

                let event_json = match serde_json::to_value(&event) {
                    Ok(json) => json,
                    Err(_) => continue,
                };

                if let Ok(db) = db_clone.lock() {
                    let _ = db.append_run_event(&run_id, event_json);

                    if let AgentEvent::Notification { message } = &event {
                        let _ = db.append_run_log(&run_id, &format!("{}\n", message));
                    }

                    if matches!(&event, AgentEvent::TurnInputRequired { .. }) {
                        let _ = db.set_needs_approval(&run_id, true);
                    }
                }

                let status = match &event {
                    AgentEvent::TurnCompleted { .. } => Some("completed"),
                    AgentEvent::TurnFailed { .. } => Some("failed"),
                    AgentEvent::TurnCancelled { .. } => Some("cancelled"),
                    _ => None,
                };

                if let Some(status) = status {
                    events_clone.publish(BoardEvent::RunUpdated {
                        run_id: run_id.clone(),
                        ticket_id: request_clone.issue.id.clone(),
                        status: status.into(),
                        agent_id: Some(request_clone.runtime_name.clone()),
                        attempt: Some(run.attempt),
                    });
                }

                if let AgentEvent::Notification { message } = &event {
                    events_clone.publish(BoardEvent::LogUpdated {
                        run_id: run_id.clone(),
                        ticket_id: request_clone.issue.id.clone(),
                        agent_id: request_clone.runtime_name.clone(),
                        log: message.clone(),
                    });
                }
            }
        });

        let outcome = self.inner.run(request, inner_tx, run_token).await;

        let _ = forward_task.await;
        self.run_cancellations.unregister(&run.id);

        let status = match &outcome {
            Ok(outcome) if outcome.succeeded => "completed",
            Err(AgentRunError::Cancelled) => "cancelled",
            _ => "failed",
        };

        {
            let db = self
                .db
                .lock()
                .map_err(|_| AgentRunError::Protocol("db lock poisoned".into()))?;
            let _ = db.update_run_status(&run.id, status);
            if let Ok(Some(comment)) = append_completion_comment(
                &db,
                &run.ticket_id,
                &run.id,
                &runtime_name,
                run.attempt,
                status,
            ) {
                self.events.publish(BoardEvent::TicketCommentCreated {
                    comment_id: comment.id,
                    ticket_id: comment.ticket_id,
                    author: comment.author,
                    body: comment.body,
                    created_at: comment.created_at.to_rfc3339(),
                });
            }
        }

        self.events.publish(BoardEvent::RunUpdated {
            run_id: run.id.clone(),
            ticket_id: run.ticket_id.clone(),
            status: status.into(),
            agent_id: Some(runtime_name),
            attempt: Some(run.attempt),
        });

        outcome
    }
}

fn append_completion_comment(
    db: &BoardDatabase,
    ticket_id: &str,
    run_id: &str,
    agent_id: &str,
    attempt: i64,
    status: &str,
) -> Result<Option<crate::board::models::TicketComment>, crate::board::db::BoardDbError> {
    let Some(run) = db
        .runs_for_ticket(ticket_id)?
        .into_iter()
        .find(|run| run.id == run_id)
    else {
        return Ok(None);
    };
    let log_summary = summarize_work_log(&run.logs);
    let body = if log_summary.is_empty() {
        format!("{agent_id} {status} attempt #{attempt}.\n\nNo detailed work log was captured.")
    } else {
        format!("{agent_id} {status} attempt #{attempt}.\n\n{log_summary}")
    };
    Ok(Some(db.add_ticket_comment(ticket_id, agent_id, &body)?))
}

fn summarize_work_log(logs: &str) -> String {
    const COMMENT_LOG_LIMIT: usize = 4_000;
    let trimmed = logs.trim();
    if trimmed.len() <= COMMENT_LOG_LIMIT {
        return trimmed.to_string();
    }
    let start = trimmed.len().saturating_sub(COMMENT_LOG_LIMIT);
    format!("...{}", &trimmed[start..])
}
