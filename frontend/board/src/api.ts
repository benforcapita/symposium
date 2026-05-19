export type BoardState = {
  name: string;
  position: number;
  is_active: boolean;
  is_terminal: boolean;
};

export type LocalTicket = {
  id: string;
  identifier: string;
  title: string;
  state: string;
  labels: string[];
  description?: string | null;
  priority?: number | null;
  assigned_agent?: string | null;
};

export type BoardPayload = {
  states: BoardState[];
  tickets: LocalTicket[];
};

export type AgentHealthResult = {
  status: string;
  checked_at: string;
  error?: string;
};

export type AgentConfigRecord = {
  id: string;
  name: string;
  enabled: boolean;
  runner: string;
  provider: string;
  model?: string;
  command?: string;
  endpoint?: string;
  env: string[];
  config: Record<string, unknown>;
  created_at: string;
  updated_at: string;
  health_status: string;
  last_health_check?: string;
  last_health_error?: string;
  agent_type?: string;
  system_prompt?: string;
};

export type AgentType = {
  id: string;
  category: string;
  name: string;
  description: string;
  color?: string;
  emoji?: string;
  vibe?: string;
};

export type CreateTicketInput = {
  title: string;
  state: string;
  description?: string;
  labels?: string[];
  priority?: number;
  assigned_agent?: string;
};

export type CreateAgentInput = {
  name: string;
  runner: string;
  provider: string;
  command: string;
  model?: string;
  endpoint?: string;
  env?: string[];
  agent_type?: string;
};

export type LoadModelsInput = {
  runner: string;
  provider: string;
  endpoint?: string;
};

export type RunRecord = {
  id: string;
  ticket_id: string;
  agent_id?: string;
  status: string;
  attempt: number;
  needs_approval: boolean;
  events?: unknown[];
  logs?: string;
  created_at: string;
  updated_at: string;
};

export type TicketComment = {
  id: string;
  ticket_id: string;
  author: string;
  body: string;
  created_at: string;
};

export type SystemStatus = {
  online: boolean;
  enabled_agents: number;
  total_tickets: number;
  active_runs: Array<{
    run_id: string;
    ticket_id: string;
    agent_id?: string;
    attempt: number;
  needs_approval: boolean;
  }>;
};

/** API error that preserves the HTTP status code for downstream handling. */
export class ApiError extends Error {
  readonly status: number;
  constructor(message: string, status: number) {
    super(message);
    this.name = "ApiError";
    this.status = status;
  }
}


/** Returns true if the error is an API response error with the given HTTP status. */
export function isApiErrorStatus(error: unknown, status: number): boolean {
  return error instanceof ApiError && error.status === status;
}


export async function fetchBoard(): Promise<BoardPayload> {
  const response = await fetch("/api/board");
  if (!response.ok) {
    throw new ApiError(`board_request_failed status=${response.status}`, response.status);
  }
  return response.json();
}


export async function createTicket(input: CreateTicketInput): Promise<LocalTicket> {
  const response = await fetch("/api/tickets", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(input)
  });
  if (!response.ok) {
    throw new ApiError(`create_ticket_failed status=${response.status}`, response.status);
  }
  return response.json();
}


export async function moveTicket(ticketId: string, state: string): Promise<void> {
  const response = await fetch(`/api/tickets/${ticketId}/move`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ state })
  });
  if (!response.ok) {
    throw new ApiError(`move_ticket_failed status=${response.status}`, response.status);
  }
}


export async function fetchTicketRuns(ticketId: string): Promise<RunRecord[]> {
  const response = await fetch(`/api/tickets/${ticketId}/runs`);
  if (!response.ok) {
    throw new ApiError(`ticket_runs_request_failed status=${response.status}`, response.status);
  }
  return response.json();
}


export async function fetchTicketComments(ticketId: string): Promise<TicketComment[]> {
  const response = await fetch(`/api/tickets/${ticketId}/comments`);
  if (!response.ok) {
    throw new ApiError(`ticket_comments_request_failed status=${response.status}`, response.status);
  }
  return response.json();
}


export async function fetchAgentRuns(agentId: string): Promise<RunRecord[]> {
  const response = await fetch(`/api/agents/${agentId}/runs`);
  if (!response.ok) {
    throw new ApiError(`agent_runs_request_failed status=${response.status}`, response.status);
  }
  return response.json();
}


export async function fetchSystemStatus(): Promise<SystemStatus> {
  const response = await fetch("/api/status");
  if (!response.ok) {
    throw new ApiError(`status_request_failed status=${response.status}`, response.status);
  }
  return response.json();
}


export async function createAgent(input: CreateAgentInput): Promise<void> {
  const response = await fetch("/api/agents", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      ...input,
      env: input.env ?? []
    })
  });
  if (!response.ok) {
    throw new ApiError(`create_agent_failed status=${response.status}`, response.status);
  }
}


export async function validateAgent(input: CreateAgentInput): Promise<AgentHealthResult> {
  const response = await fetch("/api/agents/validate", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      ...input,
      env: input.env ?? []
    })
  });
  if (!response.ok) {
    throw new ApiError(`validate_agent_failed status=${response.status}`, response.status);
  }
  return response.json();
}


export async function fetchAgents(): Promise<AgentConfigRecord[]> {
  const response = await fetch("/api/agents");
  if (!response.ok) {
    throw new ApiError(`agents_request_failed status=${response.status}`, response.status);
  }
  return response.json();
}


export async function fetchAgentTypes(): Promise<AgentType[]> {
  const response = await fetch("/api/agent-types");
  if (!response.ok) {
    throw new ApiError(`agent_types_request_failed status=${response.status}`, response.status);
  }
  const payload = (await response.json()) as { types?: AgentType[] };
  return payload.types ?? [];
}


export async function checkAgentHealth(agentId: string): Promise<AgentHealthResult> {
  const response = await fetch(`/api/agents/${agentId}/health`, {
    method: "GET"
  });
  if (!response.ok) {
    throw new ApiError(`agent_health_check_failed status=${response.status}`, response.status);
  }
  return response.json();
}


export async function updateAgentHealth(agentId: string): Promise<AgentHealthResult> {
  const response = await fetch(`/api/agents/${agentId}/health`, {
    method: "PUT"
  });
  if (!response.ok) {
    throw new ApiError(`agent_health_update_failed status=${response.status}`, response.status);
  }
  return response.json();
}


export async function fetchAvailableModels(input: LoadModelsInput): Promise<string[]> {
  const params = new URLSearchParams();
  params.set("runner", input.runner);
  params.set("provider", input.provider);
  if (input.endpoint) {
    params.set("endpoint", input.endpoint);
  }

  const response = await fetch(`/api/models?${params.toString()}`);
  if (!response.ok) {
    throw new ApiError(`models_request_failed status=${response.status}`, response.status);
  }

  const payload = (await response.json()) as { models?: string[] };
  return payload.models ?? [];
}


export async function updateAgent(
  id: string,
  updates: { enabled?: boolean }
): Promise<void> {
  const response = await fetch(`/api/agents/${id}`, {
    method: "PATCH",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(updates)
  });
  if (!response.ok) {
    throw new ApiError(`update_agent_failed status=${response.status}`, response.status);
  }
}


export async function deleteAgent(id: string): Promise<void> {
  const response = await fetch(`/api/agents/${id}`, {
    method: "DELETE"
  });
  if (!response.ok) {
    throw new ApiError(`delete_agent_failed status=${response.status}`, response.status);
  }
}


export async function cancelRun(id: string): Promise<void> {
  const response = await fetch(`/api/runs/${id}/cancel`, {
    method: "POST"
  });
  if (!response.ok) {
    throw new ApiError(`cancel_run_failed status=${response.status}`, response.status);
  }
}


export async function approveRun(id: string): Promise<void> {
  const response = await fetch(`/api/runs/${id}/approve`, {
    method: "POST"
  });
  if (!response.ok) {
    throw new ApiError(`approve_run_failed status=${response.status}`, response.status);
  }
}



export type UpdateTicketInput = {
  title?: string;
  description?: string;
  labels?: string[];
  priority?: number;
  assigned_agent?: string;
};

export async function updateTicket(id: string, updates: UpdateTicketInput): Promise<LocalTicket> {
  const response = await fetch(`/api/tickets/${id}`, {
    method: "PATCH",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(updates)
  });
  if (!response.ok) {
    throw new ApiError(`update_ticket_failed status=${response.status}`, response.status);
  }
  return response.json();
}

export async function deleteTicket(id: string): Promise<void> {
  const response = await fetch(`/api/tickets/${id}`, {
    method: "DELETE"
  });
  if (!response.ok) {
    throw new ApiError(`delete_ticket_failed status=${response.status}`, response.status);
  }
}


export async function fetchRuns(): Promise<RunRecord[]> {
  const response = await fetch("/api/runs");
  if (!response.ok) {
    throw new ApiError(`runs_request_failed status=${response.status}`, response.status);
  }
  return response.json();
}


export async function triggerRun(ticketId: string): Promise<void> {
  const response = await fetch(`/api/tickets/${ticketId}/run`, {
    method: "POST"
  });
  if (!response.ok) {
    throw new ApiError(`trigger_run_failed status=${response.status}`, response.status);
  }
}


export async function dispatchNow(): Promise<{ triggered: boolean }> {
  const response = await fetch("/api/dispatch", {
    method: "POST"
  });
  if (!response.ok) {
    throw new ApiError(`dispatch_failed status=${response.status}`, response.status);
  }
  return response.json();
}


// --- Project setup types and API functions ---

export type ProjectSetupStatus = {
  has_context: boolean;
  has_agents_md: boolean;
  has_project_manager: boolean;
  skipped: boolean;
  complete: boolean;
};

export type ProjectSetupInput = {
  goal: string;
  project_name?: string;
  target_audience?: string;
  tech_stack?: string;
  constraints?: string;
  project_manager_id?: string;
};

export async function fetchProjectSetupStatus(): Promise<ProjectSetupStatus> {
  const response = await fetch("/api/project/setup");
  if (!response.ok) {
    throw new ApiError(`setup_status_failed status=${response.status}`, response.status);
  }
  return response.json();
}


export async function skipProjectSetup(): Promise<{ skipped: boolean }> {
  const response = await fetch("/api/project/setup/skip", {
    method: "POST"
  });
  if (!response.ok) {
    throw new ApiError(`setup_skip_failed status=${response.status}`, response.status);
  }
  return response.json();
}


export async function createProjectSetup(input: ProjectSetupInput): Promise<ProjectSetupStatus> {
  const response = await fetch("/api/project/setup/context", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(input)
  });
  if (!response.ok) {
    throw new ApiError(`setup_context_failed status=${response.status}`, response.status);
  }
  return response.json();
}


// --- Ticket Q&A ---

export type AskTicketResponse = {
  answer: string;
  agent_id: string | null;
  model: string | null;
};

export async function askTicketQuestion(ticketId: string, question: string): Promise<AskTicketResponse> {
  const response = await fetch(`/api/tickets/${ticketId}/ask`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ question }),
  });
  if (!response.ok) {
    throw new ApiError(`ask_ticket_question_failed status=${response.status}`, response.status);
  }
  return response.json();
}
