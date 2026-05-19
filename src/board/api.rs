use std::{
    convert::Infallible,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, patch, post},
    Json, Router,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use tokio_stream::{wrappers::BroadcastStream, StreamExt};

use crate::board::{
    agent_types::{default_marketplace_path, scan_agent_types},
    db::{BoardDatabase, BoardDbError},
    events::{BoardEvent, BoardEventHub},
    health_check::check_agent_health,
    models::{AgentConfigRecord, LocalTicket, TicketTemplate},
    run_control::RunCancellationRegistry,
    setup::{self, ProjectSetupInput, SetupError},
};
use crate::http::{HttpFetch, ReqwestClient};

#[derive(Clone)]
struct ApiState {
    db: Arc<Mutex<BoardDatabase>>,
    events: BoardEventHub,
    rerun_queue: Arc<Mutex<Vec<String>>>,
    run_cancellations: RunCancellationRegistry,
    marketplace_path: std::path::PathBuf,
    repo_path: std::path::PathBuf,
    tick_now: Arc<AtomicBool>,
    http: Arc<dyn HttpFetch>,
}

/// Builds the local board HTTP API router.
pub fn router(db: Arc<Mutex<BoardDatabase>>) -> Router {
    router_with_events(
        db,
        BoardEventHub::default(),
        Arc::new(Mutex::new(Vec::new())),
        RunCancellationRegistry::default(),
        default_marketplace_path(),
        std::path::PathBuf::new(),
        Arc::new(AtomicBool::new(false)),
        Arc::new(ReqwestClient::new()),
    )
}

/// Builds the local board HTTP API router using an existing event hub.
#[allow(clippy::too_many_arguments)]
pub fn router_with_events(
    db: Arc<Mutex<BoardDatabase>>,
    events: BoardEventHub,
    rerun_queue: Arc<Mutex<Vec<String>>>,
    run_cancellations: RunCancellationRegistry,
    marketplace_path: std::path::PathBuf,
    repo_path: std::path::PathBuf,
    tick_now: Arc<AtomicBool>,
    http: Arc<dyn HttpFetch>,
) -> Router {
    Router::new()
        .route("/api/dispatch", post(dispatch_now))
        .route("/api/project", get(project))
        .route("/api/board", get(board))
        .route("/api/tickets", get(tickets).post(create_ticket))
        .route(
            "/api/tickets/:id",
            patch(update_ticket).delete(delete_ticket),
        )
        .route("/api/tickets/:id/move", post(move_ticket))
        .route("/api/tickets/:id/run", post(trigger_run))
        .route("/api/tickets/:id/comments", get(ticket_comments))
        .route("/api/tickets/:id/ask", post(ask_ticket_question))
        .route("/api/templates", get(templates).post(create_template))
        .route("/api/agents", get(agents).post(create_agent))
        .route("/api/agents/:id/runs", get(agent_runs))
        .route(
            "/api/agents/:id/health",
            get(check_agent_health_endpoint).put(update_agent_health_endpoint),
        )
        .route("/api/agents/:id", patch(update_agent).delete(delete_agent))
        .route("/api/agents/validate", post(validate_agent_config))
        .route("/api/agent-types", get(agent_types))
        .route("/api/models", get(models))
        .route("/api/tickets/:id/runs", get(ticket_runs))
        .route("/api/status", get(system_status))
        .route("/api/runs", get(runs))
        .route("/api/runs/:id/status", patch(update_run_status))
        .route("/api/runs/:id/cancel", post(cancel_run))
        .route("/api/runs/:id/approve", post(approve_run))
        .route("/api/project/setup", get(get_project_setup))
        .route("/api/project/setup/skip", post(skip_project_setup))
        .route(
            "/api/project/setup/context",
            post(create_project_setup_context),
        )
        .route("/api/events", get(events_stream))
        .with_state(ApiState {
            db,
            events,
            rerun_queue,
            run_cancellations,
            marketplace_path,
            repo_path,
            tick_now,
            http,
        })
}

async fn project(State(state): State<ApiState>) -> Result<Response, ApiError> {
    let project = with_db(&state.db, |db| Ok(db.project()?))?;
    Ok(Json(project).into_response())
}

async fn board(State(state): State<ApiState>) -> Result<Response, ApiError> {
    let (project, states, tickets) = with_db(&state.db, |db| {
        Ok((db.project()?, db.states()?, db.tickets()?))
    })?;
    Ok(Json(json!({
        "project": project,
        "states": states,
        "tickets": tickets
    }))
    .into_response())
}

async fn tickets(State(state): State<ApiState>) -> Result<Response, ApiError> {
    let tickets = with_db(&state.db, |db| Ok(db.tickets()?))?;
    Ok(Json(tickets).into_response())
}

async fn create_ticket(
    State(state): State<ApiState>,
    Json(payload): Json<CreateTicketRequest>,
) -> Result<Response, ApiError> {
    let ticket = with_db(&state.db, |db| {
        ensure_state_exists(db, &payload.state)?;
        let identifier = db.next_ticket_identifier()?;
        let mut ticket = LocalTicket::new(&identifier, &payload.title, &payload.state);
        ticket.description = payload.description.clone();
        ticket.labels = payload.labels.clone();
        ticket.priority = payload.priority;
        ticket.assigned_agent = payload.assigned_agent.clone();
        db.upsert_ticket(&ticket)?;
        Ok(ticket)
    })?;

    state.events.publish(BoardEvent::TicketCreated {
        ticket_id: ticket.id.clone(),
        title: ticket.title.clone(),
        state: ticket.state.clone(),
        labels: ticket.labels.clone(),
        priority: ticket.priority,
        assigned_agent: ticket.assigned_agent.clone(),
        description: ticket.description.clone(),
    });

    Ok((StatusCode::CREATED, Json(ticket)).into_response())
}

async fn update_ticket(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateTicketRequest>,
) -> Result<Response, ApiError> {
    let ticket = with_db(&state.db, |db| {
        let mut ticket = find_ticket(db, &id)?;
        if let Some(title) = &payload.title {
            ticket.title = title.clone();
        }
        if let Some(description) = &payload.description {
            ticket.description = Some(description.clone());
        }
        if let Some(state) = &payload.state {
            ensure_state_exists(db, state)?;
            ticket.state = state.clone();
        }
        if let Some(labels) = &payload.labels {
            ticket.labels = labels.clone();
        }
        if let Some(priority) = payload.priority {
            ticket.priority = Some(priority);
        }
        if let Some(assigned_agent) = &payload.assigned_agent {
            ticket.assigned_agent = Some(assigned_agent.clone());
        }
        ticket.updated_at = Utc::now();
        db.upsert_ticket(&ticket)?;
        Ok(ticket)
    })?;

    state.events.publish(BoardEvent::TicketUpdated {
        ticket_id: ticket.id.clone(),
        title: ticket.title.clone(),
        state: ticket.state.clone(),
        labels: ticket.labels.clone(),
        priority: ticket.priority,
        assigned_agent: ticket.assigned_agent.clone(),
        description: ticket.description.clone(),
    });

    Ok(Json(ticket).into_response())
}

async fn delete_ticket(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    with_db(&state.db, |db| {
        find_ticket(db, &id)?;
        db.delete_ticket(&id)?;
        Ok(())
    })?;
    state.events.publish(BoardEvent::TicketDeleted {
        ticket_id: id.clone(),
    });
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn move_ticket(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(payload): Json<MoveTicketRequest>,
) -> Result<Response, ApiError> {
    let (ticket, is_active, cancelled_run_ids) = with_db(&state.db, |db| {
        ensure_state_exists(db, &payload.state)?;
        let states = db.states()?;
        let is_active = states
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(&payload.state) && s.is_active);
        let mut ticket = find_ticket(db, &id)?;
        ticket.state = payload.state.clone();
        ticket.updated_at = Utc::now();
        db.upsert_ticket(&ticket)?;
        let cancelled_run_ids = if payload.state.eq_ignore_ascii_case("backlog") {
            db.cancel_runs_for_ticket(&ticket.id)?
        } else {
            vec![]
        };
        Ok((ticket, is_active, cancelled_run_ids))
    })?;

    if is_active {
        if let Ok(mut queue) = state.rerun_queue.lock() {
            queue.push(id.clone());
        }
    }

    if !cancelled_run_ids.is_empty() {
        state.run_cancellations.cancel_runs(&cancelled_run_ids);
    }

    for run_id in &cancelled_run_ids {
        state.events.publish(BoardEvent::RunUpdated {
            run_id: run_id.clone(),
            ticket_id: ticket.id.clone(),
            status: "cancelled".into(),
            agent_id: None,
            attempt: None,
        });
    }

    state.events.publish(BoardEvent::TicketMoved {
        ticket_id: ticket.id.clone(),
        state: ticket.state.clone(),
    });

    Ok(Json(ticket).into_response())
}

async fn trigger_run(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let ticket = with_db(&state.db, |db| {
        let mut ticket = find_ticket(db, &id)?;
        let states = db.states()?;
        let is_active = states
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(&ticket.state) && s.is_active);
        let is_terminal = states
            .iter()
            .any(|s| s.name.eq_ignore_ascii_case(&ticket.state) && s.is_terminal);

        if is_active {
            return Ok(ticket);
        }

        if !is_terminal {
            return Err(ApiError::BadRequest("ticket_not_in_active_state".into()));
        }

        // Re-running a completed ticket moves it to "In Progress" directly
        let target_state = states
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case("in progress") && s.is_active)
            .map(|s| s.name.clone())
            .or_else(|| states.iter().find(|s| s.is_active).map(|s| s.name.clone()))
            .unwrap_or_else(default_template_state);
        ticket.state = target_state;
        ticket.updated_at = Utc::now();
        db.upsert_ticket(&ticket)?;
        Ok(ticket)
    })?;

    if let Ok(mut queue) = state.rerun_queue.lock() {
        queue.push(id.clone());
    }

    state.events.publish(BoardEvent::TicketMoved {
        ticket_id: ticket.id.clone(),
        state: ticket.state.clone(),
    });

    Ok(Json(ticket).into_response())
}

async fn templates(State(state): State<ApiState>) -> Result<Response, ApiError> {
    let templates = with_db(&state.db, |db| Ok(db.templates()?))?;
    Ok(Json(templates).into_response())
}

async fn create_template(
    State(state): State<ApiState>,
    Json(payload): Json<TemplateRequest>,
) -> Result<Response, ApiError> {
    validate_template_fields(&payload.fields)?;
    let template = with_db(&state.db, |db| {
        let mut template = TicketTemplate::minimal(&payload.name);
        template.definition = json!({
            "description": payload.description,
            "default_state": payload.default_state,
            "fields": payload.fields,
            "prompt_sections": ["description", "acceptance_criteria"]
        });
        db.upsert_template(&template)?;
        Ok(template)
    })?;

    Ok((StatusCode::CREATED, Json(template)).into_response())
}

async fn agents(State(state): State<ApiState>) -> Result<Response, ApiError> {
    let agents = with_db(&state.db, |db| Ok(db.agents()?))?;
    Ok(Json(agents).into_response())
}

async fn agent_types(State(state): State<ApiState>) -> Result<Response, ApiError> {
    let types = scan_agent_types(&state.marketplace_path);
    Ok(Json(json!({ "types": types })).into_response())
}

async fn agent_runs(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let runs = with_db(&state.db, |db| Ok(db.runs_for_agent(&id)?))?;
    Ok(Json(runs).into_response())
}

async fn create_agent(
    State(state): State<ApiState>,
    Json(payload): Json<AgentRequest>,
) -> Result<Response, ApiError> {
    validate_agent(&payload)?;
    let system_prompt = payload
        .agent_type
        .as_ref()
        .and_then(|id| crate::board::agent_types::load_agent_markdown(&state.marketplace_path, id));
    let agent = with_db(&state.db, |db| {
        let now = Utc::now();
        let agent = AgentConfigRecord {
            id: slugify_agent_id(&payload.name),
            name: payload.name.clone(),
            enabled: payload.enabled.unwrap_or(true),
            runner: payload.runner.clone(),
            provider: payload.provider.clone(),
            model: payload.model.clone(),
            command: payload.command.clone(),
            endpoint: payload.endpoint.clone(),
            env: payload.env.clone().unwrap_or_else(|| json!([])),
            config: payload.config.clone().unwrap_or_else(|| json!({})),
            created_at: now,
            updated_at: now,
            health_status: "unknown".to_string(),
            last_health_check: None,
            last_health_error: None,
            agent_type: payload.agent_type.clone(),
            system_prompt,
        };
        db.upsert_agent(&agent)?;
        Ok(agent)
    })?;

    state.events.publish(BoardEvent::AgentCreated {
        agent_id: agent.id.clone(),
        name: agent.name.clone(),
        runner: agent.runner.clone(),
        provider: agent.provider.clone(),
        model: agent.model.clone(),
        enabled: agent.enabled,
    });

    Ok((StatusCode::CREATED, Json(agent)).into_response())
}

async fn check_agent_health_endpoint(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let agent = with_db(&state.db, |db| db.get_agent(&id).map_err(ApiError::from))?;
    let health_result = check_agent_health(&agent).await;
    Ok(Json(health_result).into_response())
}

async fn update_agent_health_endpoint(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let mut agent = with_db(&state.db, |db| db.get_agent(&id).map_err(ApiError::from))?;
    let health_result = check_agent_health(&agent).await;
    agent.health_status = health_result.status.clone();
    agent.last_health_check = Some(health_result.checked_at);
    agent.last_health_error = health_result.error.clone();
    with_db(&state.db, |db| {
        db.update_agent_health(
            &id,
            &health_result.status,
            Some(health_result.checked_at),
            health_result.error.clone(),
        )?;
        Ok(())
    })?;
    Ok(Json(health_result).into_response())
}
async fn update_agent(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(payload): Json<UpdateAgentRequest>,
) -> Result<Response, ApiError> {
    with_db(&state.db, |db| {
        db.get_agent(&id).map_err(ApiError::from)?;
        if let Some(enabled) = payload.enabled {
            db.update_agent_enabled(&id, enabled)?;
        }
        Ok(())
    })?;

    state.events.publish(BoardEvent::AgentUpdated {
        agent_id: id.clone(),
        enabled: payload.enabled.unwrap_or(true),
    });

    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn delete_agent(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    with_db(&state.db, |db| {
        db.delete_agent(&id)?; // idempotent: succeeds even if already deleted
        Ok(())
    })?;

    state.events.publish(BoardEvent::AgentDeleted {
        agent_id: id.clone(),
    });

    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn cancel_run(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    with_db(&state.db, |db| {
        db.update_run_status(&id, "cancelled")?;
        Ok(())
    })?;
    state.run_cancellations.cancel(&id);
    let ticket_id = with_db(&state.db, |db| {
        db.run_ticket_id(&id).map_err(ApiError::from)
    })?
    .unwrap_or_default();
    state.events.publish(BoardEvent::RunUpdated {
        run_id: id.clone(),
        ticket_id,
        status: "cancelled".into(),
        agent_id: None,
        attempt: None,
    });
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn approve_run(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    with_db(&state.db, |db| {
        db.set_needs_approval(&id, false)?;
        Ok(())
    })?;
    let ticket_id = with_db(&state.db, |db| {
        db.run_ticket_id(&id).map_err(ApiError::from)
    })?
    .unwrap_or_default();
    state.events.publish(BoardEvent::RunUpdated {
        run_id: id.clone(),
        ticket_id,
        status: "approved".into(),
        agent_id: None,
        attempt: None,
    });
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn validate_agent_config(Json(payload): Json<AgentRequest>) -> Result<Response, ApiError> {
    validate_agent(&payload)?;

    let temp_agent = AgentConfigRecord {
        id: slugify_agent_id(&payload.name),
        name: payload.name.clone(),
        enabled: payload.enabled.unwrap_or(true),
        runner: payload.runner.clone(),
        provider: payload.provider.clone(),
        model: payload.model.clone(),
        command: payload.command.clone(),
        endpoint: payload.endpoint.clone(),
        env: payload.env.clone().unwrap_or_else(|| json!([])),
        config: payload.config.clone().unwrap_or_else(|| json!({})),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        health_status: "unknown".to_string(),
        last_health_check: None,
        last_health_error: None,
        agent_type: None,
        system_prompt: None,
    };

    let health_result = check_agent_health(&temp_agent).await;
    Ok(Json(health_result).into_response())
}

async fn models(
    State(state): State<ApiState>,
    Query(query): Query<ModelQuery>,
) -> Result<Response, ApiError> {
    let runner = query.runner.as_deref().unwrap_or_default();
    let provider = query.provider.as_deref().unwrap_or_default();

    if runner == "claude_code" || provider == "claude_code" {
        return Ok(Json(json!({ "models": claude_models() })).into_response());
    }

    if runner == "codex_app_server" || provider == "codex_app_server" {
        return Ok(Json(json!({ "models": codex_models() })).into_response());
    }

    if runner == "ollama" || provider == "ollama" {
        let endpoint = query
            .endpoint
            .as_deref()
            .and_then(non_empty)
            .unwrap_or("http://localhost:11434");
        let url = format!("{}/api/tags", endpoint.trim_end_matches('/'));
        let response = state
            .http
            .get(&url)
            .await
            .map_err(|error| ApiError::Internal(error.to_string()))?;
        if response.status != 200 {
            return Err(ApiError::Internal(format!(
                "ollama returned {}: {}",
                response.status, response.body
            )));
        }
        let payload: OllamaTagsResponse = serde_json::from_str(&response.body)
            .map_err(|error| ApiError::Internal(error.to_string()))?;
        let models: Vec<String> = payload.models.into_iter().map(|model| model.name).collect();
        return Ok(Json(json!({ "models": models })).into_response());
    }

    Ok(Json(json!({ "models": Vec::<String>::new() })).into_response())
}

async fn runs(State(state): State<ApiState>) -> Result<Response, ApiError> {
    let runs = with_db(&state.db, |db| Ok(db.runs()?))?;
    Ok(Json(runs).into_response())
}

async fn update_run_status(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(payload): Json<RunStatusRequest>,
) -> Result<Response, ApiError> {
    with_db(&state.db, |db| {
        db.update_run_status(&id, &payload.status)?;
        Ok(())
    })?;
    let ticket_id = with_db(&state.db, |db| {
        db.run_ticket_id(&id).map_err(ApiError::from)
    })?
    .unwrap_or_default();
    state.events.publish(BoardEvent::RunUpdated {
        run_id: id,
        ticket_id,
        status: payload.status,
        agent_id: None,
        attempt: None,
    });
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn ticket_runs(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let runs = with_db(&state.db, |db| Ok(db.runs_for_ticket(&id)?))?;
    Ok(Json(runs).into_response())
}

async fn ticket_comments(
    State(state): State<ApiState>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let comments = with_db(&state.db, |db| {
        find_ticket(db, &id)?;
        Ok(db.ticket_comments(&id)?)
    })?;
    Ok(Json(comments).into_response())
}

async fn system_status(State(state): State<ApiState>) -> Result<Response, ApiError> {
    let (tickets, agents, runs) = with_db(&state.db, |db| {
        Ok((db.tickets()?, db.agents()?, db.runs()?))
    })?;

    let active_runs: Vec<_> = runs
        .into_iter()
        .filter(|r| r.status == "running")
        .map(|r| {
            json!({
                "run_id": r.id,
                "ticket_id": r.ticket_id,
                "agent_id": r.agent_id,
                "attempt": r.attempt,
            })
        })
        .collect();

    let enabled_agents = agents.iter().filter(|a| a.enabled).count();
    let total_tickets = tickets.len();

    Ok(Json(json!({
        "online": true,
        "enabled_agents": enabled_agents,
        "total_tickets": total_tickets,
        "active_runs": active_runs,
    }))
    .into_response())
}

async fn events_stream(
    State(state): State<ApiState>,
) -> Sse<impl futures_core::Stream<Item = Result<Event, Infallible>>> {
    let stream = BroadcastStream::new(state.events.subscribe()).filter_map(|event| match event {
        Ok(event) => serde_json::to_string(&event)
            .ok()
            .map(|data| Ok(Event::default().data(data))),
        Err(_) => None,
    });

    Sse::new(stream).keep_alive(KeepAlive::default())
}

fn validate_template_fields(fields: &[TemplateFieldRequest]) -> Result<(), ApiError> {
    const ALLOWED: &[&str] = &[
        "text",
        "markdown",
        "select",
        "multi-select",
        "checkbox",
        "number",
        "date",
    ];

    for field in fields {
        if !ALLOWED.contains(&field.field_type.as_str()) {
            return Err(ApiError::BadRequestJson(json!({
                "error": "unknown_template_field_type",
                "field": field.name,
            })));
        }
    }

    Ok(())
}

fn validate_agent(agent: &AgentRequest) -> Result<(), ApiError> {
    const PROVIDERS: &[&str] = &[
        "anthropic",
        "openai",
        "claude_code",
        "codex_app_server",
        "ollama",
        "custom",
        "none",
    ];
    if !PROVIDERS.contains(&agent.provider.as_str()) {
        return Err(ApiError::BadRequest("unknown_agent_provider".into()));
    }

    match agent.runner.as_str() {
        "shell" | "claude_code" | "codex_app_server" => {
            if agent.command.as_deref().and_then(non_empty).is_none() {
                return Err(ApiError::BadRequest("missing_agent_command".into()));
            }
        }
        "ollama" => {
            if agent.endpoint.as_deref().and_then(non_empty).is_none() {
                return Err(ApiError::BadRequest("missing_agent_endpoint".into()));
            }
            if agent.model.as_deref().and_then(non_empty).is_none() {
                return Err(ApiError::BadRequest("missing_agent_model".into()));
            }
        }
        _ => return Err(ApiError::BadRequest("unknown_agent_runner".into())),
    }

    reject_raw_env_secrets(agent.env.as_ref())?;
    Ok(())
}

fn claude_models() -> Vec<&'static str> {
    vec!["claude-opus-4-5", "claude-sonnet-4-5", "claude-haiku-4-5"]
}

fn codex_models() -> Vec<&'static str> {
    vec!["gpt-5.5", "gpt-5.4", "gpt-5.4-mini", "gpt-5.3-codex"]
}

fn reject_raw_env_secrets(env: Option<&serde_json::Value>) -> Result<(), ApiError> {
    let Some(env) = env else {
        return Ok(());
    };
    let Some(values) = env.as_array() else {
        return Ok(());
    };

    for value in values {
        let Some(value) = value.as_str() else {
            continue;
        };
        if !value.starts_with('$') && value.len() > 20 {
            return Err(ApiError::BadRequest("raw_secret_env_value".into()));
        }
    }
    Ok(())
}

fn with_db<T>(
    db: &Arc<Mutex<BoardDatabase>>,
    read: impl FnOnce(&BoardDatabase) -> Result<T, ApiError>,
) -> Result<T, ApiError> {
    let db = db
        .lock()
        .map_err(|_| ApiError::Internal("database_lock_poisoned".into()))?;
    read(&db)
}

fn ensure_state_exists(db: &BoardDatabase, state: &str) -> Result<(), ApiError> {
    let states = db.states()?;
    states
        .iter()
        .any(|candidate| candidate.name.eq_ignore_ascii_case(state))
        .then_some(())
        .ok_or_else(|| ApiError::BadRequest(format!("unknown_state {state}")))
}

fn find_ticket(db: &BoardDatabase, id: &str) -> Result<LocalTicket, ApiError> {
    db.tickets()?
        .into_iter()
        .find(|ticket| ticket.id == id)
        .ok_or_else(|| ApiError::NotFound(format!("ticket_not_found {id}")))
}

#[derive(Debug, Deserialize)]
struct CreateTicketRequest {
    title: String,
    state: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    labels: Vec<String>,
    #[serde(default)]
    priority: Option<i64>,
    #[serde(default)]
    assigned_agent: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UpdateTicketRequest {
    title: Option<String>,
    description: Option<String>,
    state: Option<String>,
    labels: Option<Vec<String>>,
    priority: Option<i64>,
    assigned_agent: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MoveTicketRequest {
    state: String,
}

#[derive(Debug, Deserialize, serde::Serialize)]
struct TemplateRequest {
    name: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default = "default_template_state")]
    default_state: String,
    #[serde(default)]
    fields: Vec<TemplateFieldRequest>,
}

#[derive(Debug, Deserialize, serde::Serialize)]
struct TemplateFieldRequest {
    name: String,
    #[serde(rename = "type")]
    field_type: String,
}

#[derive(Debug, Deserialize)]
struct AgentRequest {
    name: String,
    runner: String,
    provider: String,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    command: Option<String>,
    #[serde(default)]
    endpoint: Option<String>,
    #[serde(default)]
    env: Option<serde_json::Value>,
    #[serde(default)]
    config: Option<serde_json::Value>,
    #[serde(default)]
    agent_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ModelQuery {
    #[serde(default)]
    runner: Option<String>,
    #[serde(default)]
    provider: Option<String>,
    #[serde(default)]
    endpoint: Option<String>,
}

#[derive(Debug, Deserialize)]
struct OllamaTagsResponse {
    #[serde(default)]
    models: Vec<OllamaModel>,
}

#[derive(Debug, Deserialize)]
struct OllamaModel {
    name: String,
}

#[derive(Debug, Deserialize)]
struct UpdateAgentRequest {
    #[serde(default)]
    enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct RunStatusRequest {
    status: String,
}

async fn get_project_setup(State(state): State<ApiState>) -> Result<Response, ApiError> {
    let status = with_db(&state.db, |db| {
        Ok(setup::setup_status(&state.repo_path, db)?)
    })?;
    Ok(Json(status).into_response())
}

async fn skip_project_setup(State(state): State<ApiState>) -> Result<Response, ApiError> {
    with_db(&state.db, |db| Ok(setup::skip_setup(db)?))?;
    Ok(Json(json!({ "skipped": true })).into_response())
}

async fn create_project_setup_context(
    State(state): State<ApiState>,
    Json(payload): Json<ProjectSetupInput>,
) -> Result<Response, ApiError> {
    let status = with_db(&state.db, |db| {
        Ok(setup::generate_setup(&state.repo_path, db, &payload)?)
    })?;
    Ok(Json(status).into_response())
}

async fn dispatch_now(State(state): State<ApiState>) -> Result<Response, ApiError> {
    state.tick_now.store(true, Ordering::SeqCst);
    tracing::info!("dispatch cycle triggered manually");
    Ok(Json(json!({ "triggered": true })).into_response())
}

fn default_template_state() -> String {
    "Todo".into()
}

fn non_empty(value: &str) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty()).then_some(value)
}

#[derive(Debug)]
enum ApiError {
    BadRequest(String),
    BadRequestJson(serde_json::Value),
    NotFound(String),
    Internal(String),
}

impl From<BoardDbError> for ApiError {
    fn from(error: BoardDbError) -> Self {
        match error {
            BoardDbError::NotFound(msg) => Self::NotFound(msg),
            _ => Self::Internal(error.to_string()),
        }
    }
}

impl From<SetupError> for ApiError {
    fn from(error: SetupError) -> Self {
        Self::Internal(error.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::BadRequest(message) => (StatusCode::BAD_REQUEST, message),
            Self::NotFound(message) => (StatusCode::NOT_FOUND, message),
            Self::Internal(message) => (StatusCode::INTERNAL_SERVER_ERROR, message),
            Self::BadRequestJson(value) => {
                return (StatusCode::BAD_REQUEST, Json(value)).into_response();
            }
        };

        (status, Json(json!({ "error": message }))).into_response()
    }
}

/// Convert an agent name into a URL-safe slug for use as the agent ID.
///
/// Lowercases the name, replaces spaces and non-alphanumeric characters
/// (except hyphens and underscores) with hyphens, collapses consecutive
/// hyphens, and strips leading/trailing hyphens.
fn slugify_agent_id(name: &str) -> String {
    let mut result = String::with_capacity(name.len());
    let mut prev_hyphen = false;
    for ch in name.to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            result.push(ch);
            prev_hyphen = false;
        } else if (ch == '-' || ch == ' ') && !prev_hyphen && !result.is_empty() {
            result.push('-');
            prev_hyphen = true;
        }
        // all other chars are dropped
    }
    if result.ends_with('-') {
        result.pop();
    }
    if result.is_empty() {
        "agent".to_string()
    } else {
        result
    }
}

#[cfg(test)]
mod slugify_tests {
    use super::slugify_agent_id;

    #[test]
    fn slugify_converts_spaces_to_hyphens() {
        assert_eq!(slugify_agent_id("Project Manager"), "project-manager");
    }

    #[test]
    fn slugify_lowercases() {
        assert_eq!(slugify_agent_id("My Agent"), "my-agent");
    }

    #[test]
    fn slugify_collapses_consecutive_hyphens() {
        assert_eq!(slugify_agent_id("My  Agent"), "my-agent");
    }

    #[test]
    fn slugify_strips_trailing_hyphen() {
        assert_eq!(slugify_agent_id("My Agent!"), "my-agent");
    }

    #[test]
    fn slugify_returns_agent_for_empty() {
        assert_eq!(slugify_agent_id(""), "agent");
        assert_eq!(slugify_agent_id("!!!"), "agent");
    }

    #[test]
    fn slugify_preserves_hyphens_and_underscores() {
        assert_eq!(slugify_agent_id("my-agent_v2"), "my-agent_v2");
    }
}

// --- Ticket Q&A endpoint ---

#[derive(Debug, Deserialize)]
struct AskTicketQuestionRequest {
    question: String,
}

/// Asks a question about a ticket using the ticket's assigned agent (or an
/// available Ollama agent as fallback). Returns the agent's answer as JSON.
async fn ask_ticket_question(
    State(state): State<ApiState>,
    Path(id): Path<String>,
    Json(payload): Json<AskTicketQuestionRequest>,
) -> Result<Response, ApiError> {
    use crate::board::health_check::check_agent_health;

    let question = payload.question.trim().to_string();
    if question.is_empty() {
        return Err(ApiError::BadRequest("question must not be empty".into()));
    }

    // Gather ticket context
    let (ticket, agents, runs, comments) = with_db(&state.db, |db| {
        let ticket = find_ticket(db, &id)?;
        let agents = db.agents()?;
        let runs = db.runs_for_ticket(&id)?;
        let comments = db.ticket_comments(&id)?;
        Ok((ticket, agents, runs, comments))
    })?;

    // Build context block for the prompt
    let mut context_parts = vec![
        format!("Title: {}", ticket.title),
        format!("State: {}", ticket.state),
    ];
    if let Some(ref desc) = ticket.description {
        if !desc.trim().is_empty() {
            context_parts.push(format!("Description: {}", desc));
        }
    }
    if !ticket.labels.is_empty() {
        context_parts.push(format!("Labels: {}", ticket.labels.join(", ")));
    }
    if let Some(ref agent) = ticket.assigned_agent {
        context_parts.push(format!("Assigned agent: {}", agent));
    }
    if !runs.is_empty() {
        let mut run_summary = Vec::new();
        for run in &runs {
            run_summary.push(format!(
                "- Run {} (attempt {}): status={}, agent={}",
                run.id,
                run.attempt,
                run.status,
                run.agent_id.as_deref().unwrap_or("none")
            ));
        }
        context_parts.push(format!("Run history:\n{}", run_summary.join("\n")));
    }
    if !comments.is_empty() {
        let mut comment_summary = Vec::new();
        for c in &comments {
            comment_summary.push(format!("- {}: {}", c.author, c.body));
        }
        context_parts.push(format!("Comments:\n{}", comment_summary.join("\n")));
    }
    let context_block = context_parts.join("\n");

    // Find a suitable agent to answer the question.
    // Prefer the ticket's assigned agent if it's an Ollama agent, then fall back
    // to any enabled Ollama agent.
    let agent = agents
        .iter()
        .filter(|a| a.enabled && a.runner == "ollama")
        .find(|a| {
            ticket
                .assigned_agent
                .as_deref()
                .is_some_and(|id| a.id == id)
        })
        .or_else(|| agents.iter().find(|a| a.enabled && a.runner == "ollama"));

    let Some(agent) = agent else {
        // No Ollama agent available — return a helpful placeholder answer
        return Ok(Json(json!({
            "answer": format!(
                "No Ollama agent is configured to answer questions. \
                 Assign an Ollama agent to this ticket or enable an Ollama agent in the Agents tab.\n\n\
                 Ticket context:\n{}",
                context_block
            ),
            "agent_id": null,
            "model": null,
        }))
        .into_response());
    };

    // Check agent health before calling
    let health = check_agent_health(agent).await;
    if health.status != "healthy" {
        return Ok(Json(json!({
            "answer": format!(
                "The agent \"{}\" is not currently healthy (status: {}). \
                 Make sure Ollama is running and the model is available.\n\n\
                 Ticket context:\n{}",
                agent.name,
                health.status,
                context_block
            ),
            "agent_id": agent.id,
            "model": agent.model,
        }))
        .into_response());
    }

    let endpoint = agent
        .endpoint
        .as_deref()
        .unwrap_or("http://localhost:11434");
    let model = agent.model.as_deref().unwrap_or("llama3");

    let system_prompt = format!(
        "You are a helpful assistant answering questions about a project ticket. \
         Use the ticket context below to provide accurate, concise answers. \
         If the question is not related to the ticket, briefly redirect.\n\n\
         Ticket context:\n{}",
        context_block
    );

    let url = format!("{}/api/chat", endpoint.trim_end_matches('/'));

    let body = json!({
        "model": model,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": question }
        ],
        "stream": false,
    });

    let response = state
        .http
        .post(&url, vec![], &body)
        .await
        .map_err(|e| ApiError::Internal(format!("agent_request_failed: {e}")))?;

    if response.status != 200 {
        return Err(ApiError::Internal(format!(
            "agent returned status {}",
            response.status
        )));
    }

    let parsed: serde_json::Value = serde_json::from_str(&response.body)
        .map_err(|e| ApiError::Internal(format!("agent_response_parse_error: {e}")))?;

    let answer = parsed
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(|c| c.as_str())
        .unwrap_or("No response from agent.")
        .to_string();

    Ok(Json(json!({
        "answer": answer,
        "agent_id": agent.id,
        "model": model,
    }))
    .into_response())
}
