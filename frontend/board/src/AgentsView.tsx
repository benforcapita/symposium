import {
  Copy, Power, Save, RefreshCw, ShieldCheck, Activity, Terminal, ChevronDown, ChevronUp, Heart,
  Bot, Cpu, Clock, CheckCircle, XCircle, AlertCircle, Zap, PlayCircle, PauseCircle, Settings
} from "lucide-react";
import { useEffect, useRef, useState, useMemo } from "react";
import type { CreateAgentInput, LoadModelsInput, AgentConfigRecord, AgentHealthResult, RunRecord, AgentType } from "./api";
import {
  fetchAgents as fetchAgentsAPI, updateAgentHealth as updateAgentHealthAPI, validateAgent,
  fetchAgentRuns, updateAgent, cancelRun, fetchAgentTypes,
  isApiErrorStatus
} from "./api";
import { Trash2, Square } from "lucide-react";

const runners = ["shell", "claude_code", "codex_app_server", "ollama"];
const defaultCommands: Record<string, string> = {
  shell: "cat",
  claude_code: "claude --dangerously-skip-permissions",
  codex_app_server: "codex app-server --full-auto",
  ollama: ""
};
const defaultEndpoints: Record<string, string> = {
  ollama: "http://localhost:11434"
};

type AgentsViewProps = {
  onCreateAgent: (agent: CreateAgentInput) => Promise<void>;
  onLoadModels?: (input: LoadModelsInput) => Promise<string[]>;
  onUpdateAgent?: (id: string, updates: { enabled?: boolean }) => Promise<void>;
  onDeleteAgent?: (id: string) => Promise<void>;
  runs?: RunRecord[];
};

function providerForRunner(runner: string): string {
  if (runner === "claude_code" || runner === "codex_app_server" || runner === "ollama") {
    return runner;
  }
  return "none";
}

function getHealthStatusColor(status: string): string {
  switch (status) {
    case "healthy": return "#10b981";
    case "unhealthy": return "#ef4444";
    case "unknown": return "#6b7280";
    default: return "#6b7280";
  }
}

function getRunStatusColor(status: string): string {
  switch (status.toLowerCase()) {
    case "running": return "#3b82f6";
    case "completed": return "#10b981";
    case "failed": return "#ef4444";
    case "cancelled": return "#f59e0b";
    default: return "#6b7280";
  }
}

function RunnerIcon({ runner }: { runner: string }) {
  switch (runner) {
    case "shell": return <Terminal size={16} />;
    case "claude_code": return <Bot size={16} />;
    case "codex_app_server": return <Bot size={16} />;
    case "ollama": return <Cpu size={16} />;
    default: return <Zap size={16} />;
  }
}

function StatusIcon({ status }: { status: string }) {
  switch (status.toLowerCase()) {
    case "running": return <Activity size={12} />;
    case "completed": return <CheckCircle size={12} />;
    case "failed": return <XCircle size={12} />;
    case "cancelled": return <AlertCircle size={12} />;
    default: return <Clock size={12} />;
  }
}

function HealthOverview({ agents }: { agents: AgentConfigRecord[] }) {
  const healthy = agents.filter((a) => a.health_status === "healthy").length;
  const unhealthy = agents.filter((a) => a.health_status === "unhealthy").length;
  const unknown = agents.filter((a) => a.health_status === "unknown").length;

  return (
    <div className="health-overview">
      <div className="health-overview__item">
        <Heart size={14} color="#10b981" fill="#10b981" />
        <span className="health-overview__label">Healthy</span>
        <span className="health-overview__count">{healthy}</span>
      </div>
      <div className="health-overview__item">
        <Heart size={14} color="#ef4444" fill="#ef4444" />
        <span className="health-overview__label">Unhealthy</span>
        <span className="health-overview__count">{unhealthy}</span>
      </div>
      <div className="health-overview__item">
        <Heart size={14} color="#6b7280" fill="#6b7280" />
        <span className="health-overview__label">Unknown</span>
        <span className="health-overview__count">{unknown}</span>
      </div>
    </div>
  );
}

export function AgentsView({ onCreateAgent, onLoadModels, onUpdateAgent, onDeleteAgent, runs = [] }: AgentsViewProps) {
  const [name, setName] = useState("local-shell");
  const [runner, setRunner] = useState("shell");
  const [model, setModel] = useState("");
  const [models, setModels] = useState<string[]>([]);
  const [isLoadingModels, setIsLoadingModels] = useState(false);
  const [command, setCommand] = useState("cat");
  const [endpoint, setEndpoint] = useState("");
  const [env, setEnv] = useState("");
  const [agentType, setAgentType] = useState("");
  const [agentTypeFilter, setAgentTypeFilter] = useState("");
  const [agentTypes, setAgentTypes] = useState<AgentType[]>([]);
  const [isLoadingAgentTypes, setIsLoadingAgentTypes] = useState(false);
  const provider = providerForRunner(runner);

  const [agents, setAgents] = useState<AgentConfigRecord[]>([]);
  const [isLoadingAgents, setIsLoadingAgents] = useState(true);
  const [isCheckingHealth, setIsCheckingHealth] = useState<Set<string>>(new Set());

  const [validationResult, setValidationResult] = useState<AgentHealthResult | null>(null);
  const [isValidating, setIsValidating] = useState(false);

  const [expandedAgents, setExpandedAgents] = useState<Set<string>>(new Set());
  const [deletingAgents, setDeletingAgents] = useState<Set<string>>(new Set());
  const [agentRuns, setAgentRuns] = useState<Record<string, RunRecord[]>>({});

  useEffect(() => {
    setModels([]);
    setModel("");
    setCommand(defaultCommands[runner] ?? "");
    setEndpoint(defaultEndpoints[runner] ?? "");
  }, [runner]);

  useEffect(() => {
    loadAgents();
    loadAgentTypes();
    const interval = setInterval(() => loadAgents(), 5000);
    return () => clearInterval(interval);
  }, []);

  async function loadAgentTypes() {
    try {
      setIsLoadingAgentTypes(true);
      const types = await fetchAgentTypes();
      setAgentTypes(types);
    } catch (error) {
      console.error("Failed to fetch agent types:", error);
      setAgentTypes([]);
    } finally {
      setIsLoadingAgentTypes(false);
    }
  }

  async function loadAgents() {
    try {
      setIsLoadingAgents(true);
      const agentList = await fetchAgentsAPI();
      setAgents(agentList);

      const runsMap: Record<string, RunRecord[]> = {};
      for (const agent of agentList) {
        if (expandedAgents.has(agent.id)) {
          try {
            runsMap[agent.id] = await fetchAgentRuns(agent.id);
          } catch {
            runsMap[agent.id] = [];
          }
        }
      }
      setAgentRuns((prev) => ({ ...prev, ...runsMap }));
    } catch (error) {
      console.error("Failed to fetch agents:", error);
      setAgents([]);
    } finally {
      setIsLoadingAgents(false);
    }
  }

  async function handleCheckHealth(agentId: string) {
    try {
      setIsCheckingHealth((prev) => new Set(prev).add(agentId));
      const result = await updateAgentHealthAPI(agentId);
      setAgents((current) =>
        current.map((a) =>
          a.id === agentId
            ? { ...a, health_status: result.status, last_health_check: result.checked_at, last_health_error: result.error }
            : a
        )
      );
    } catch (error) {
      if (isApiErrorStatus(error, 404)) {
        setAgents((current) => current.filter((a) => a.id !== agentId));
      }
      console.error("Health check failed:", error);
    } finally {
      setIsCheckingHealth((prev) => {
        const next = new Set(prev);
        next.delete(agentId);
        return next;
      });
    }
  }

  async function handleToggleEnabled(agentId: string, currentEnabled: boolean) {
    const nextEnabled = !currentEnabled;
    setAgents((current) =>
      current.map((a) => (a.id === agentId ? { ...a, enabled: nextEnabled } : a))
    );
    try {
      if (onUpdateAgent) {
        await onUpdateAgent(agentId, { enabled: nextEnabled });
      } else {
        await updateAgent(agentId, { enabled: nextEnabled });
      }
    } catch (error) {
      if (isApiErrorStatus(error, 404)) {
        setAgents((current) => current.filter((a) => a.id !== agentId));
      } else {
        console.error("Failed to toggle agent:", error);
        setAgents((current) =>
          current.map((a) => (a.id === agentId ? { ...a, enabled: currentEnabled } : a))
        );
      }
    }
  }

  async function handleDeleteAgent(agentId: string) {
    if (deletingAgents.has(agentId)) return;
    setDeletingAgents((prev) => new Set(prev).add(agentId));
    try {
      if (onDeleteAgent) {
        await onDeleteAgent(agentId);
      }
      setAgents((current) => current.filter((a) => a.id !== agentId));
    } catch {
      // Remove from local state regardless — backend treats DELETE as idempotent
      setAgents((current) => current.filter((a) => a.id !== agentId));
    } finally {
      setDeletingAgents((prev) => {
        const next = new Set(prev);
        next.delete(agentId);
        return next;
      });
    }
  }

  async function handleCancelRun(runId: string) {
    try {
      await cancelRun(runId);
    } catch (error) {
      console.error("Failed to cancel run:", error);
    }
  }

  function toggleExpand(agentId: string) {
    setExpandedAgents((prev) => {
      const next = new Set(prev);
      if (next.has(agentId)) {
        next.delete(agentId);
      } else {
        next.add(agentId);
        loadAgents();
      }
      return next;
    });
  }

  async function handleLoadModels() {
    if (!onLoadModels) return;
    setIsLoadingModels(true);
    try {
      const loaded = await onLoadModels({ runner, provider, endpoint: endpoint || undefined });
      setModels(loaded);
      if (!model && loaded.length > 0) {
        setModel(loaded[0]);
      }
    } catch (error) {
      console.error("Failed to load models:", error);
      setModels([]);
    } finally {
      setIsLoadingModels(false);
    }
  }

  async function handleTestConfig() {
    setIsValidating(true);
    try {
      const result = await validateAgent({
        name,
        runner,
        provider,
        command,
        model: model || undefined,
        endpoint: endpoint || undefined,
        env: env ? env.split(",").map((s) => s.trim()) : undefined,
        agent_type: agentType || undefined,
      });
      setValidationResult(result);
    } catch (error) {
      console.error("Validation failed:", error);
      setValidationResult({ status: "unhealthy", checked_at: new Date().toISOString(), error: String(error) });
    } finally {
      setIsValidating(false);
    }
  }

  async function handleSaveAgent() {
    try {
      await onCreateAgent({
        name,
        runner,
        provider,
        command,
        model: model || undefined,
        endpoint: endpoint || undefined,
        env: env ? env.split(",").map((s) => s.trim()) : undefined,
        agent_type: agentType || undefined,
      });
      setName("local-shell");
      setRunner("shell");
      setModel("");
      setCommand("cat");
      setEndpoint("");
      setEnv("");
      setAgentType("");
      setValidationResult(null);
      await loadAgents();
    } catch (error) {
      console.error("Failed to save agent:", error);
    }
  }

  const globalRunsByAgent = useMemo(() => {
    const map: Record<string, RunRecord[]> = {};
    for (const run of runs) {
      if (run.agent_id) {
        if (!map[run.agent_id]) map[run.agent_id] = [];
        map[run.agent_id].push(run);
      }
    }
    for (const agentId of Object.keys(map)) {
      map[agentId].sort((a, b) => +new Date(b.created_at) - +new Date(a.created_at));
    }
    return map;
  }, [runs]);

  const usableAgentTypes = useMemo(
    () => agentTypes.filter((t) => t.name && t.name.trim()),
    [agentTypes]
  );

  const filteredAgentTypes = useMemo(() => {
    if (!agentTypeFilter.trim()) return usableAgentTypes;
    const q = agentTypeFilter.toLowerCase();
    return usableAgentTypes.filter(
      (t) =>
        t.name.toLowerCase().includes(q) ||
        t.category.toLowerCase().includes(q) ||
        t.id.toLowerCase().includes(q)
    );
  }, [usableAgentTypes, agentTypeFilter]);

  const groupedAgentTypes = useMemo(() => {
    const groups: Record<string, AgentType[]> = {};
    for (const t of filteredAgentTypes) {
      if (!groups[t.category]) groups[t.category] = [];
      groups[t.category].push(t);
    }
    const sorted: Record<string, AgentType[]> = {};
    for (const cat of Object.keys(groups).sort()) {
      sorted[cat] = groups[cat].sort((a, b) => a.name.localeCompare(b.name));
    }
    return sorted;
  }, [filteredAgentTypes]);

  return (
    <section className="agent-editor">
      <div className="agent-form">
        <h3>New agent</h3>
        <div className="agent-form__grid">

        <label>
          Agent name
          <input
            type="text"
            value={name}
            onChange={(e) => setName(e.target.value)}
            aria-label="Agent name"
          />
        </label>

        <label>
          Agent type
          <input
            type="text"
            placeholder="Filter types..."
            value={agentTypeFilter}
            onChange={(e) => setAgentTypeFilter(e.target.value)}
            className="agent-type-filter"
            aria-label="Filter agent types"
          />
          <select
            value={agentType}
            onChange={(e) => setAgentType(e.target.value)}
            aria-label="Agent type"
            disabled={isLoadingAgentTypes || usableAgentTypes.length === 0}
          >
            <option value="">{isLoadingAgentTypes ? "Loading..." : usableAgentTypes.length === 0 ? "No agent types" : "Select agent type"}</option>
            {Object.entries(groupedAgentTypes).map(([category, types]) => (
              <optgroup key={category} label={category}>
                {types.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.emoji ? t.emoji + " " : ""}{t.name}
                  </option>
                ))}
              </optgroup>
            ))}
          </select>
        </label>

        <label>
          Runner
          <select value={runner} onChange={(e) => setRunner(e.target.value)} aria-label="Runner">
            {runners.map((r) => (
              <option key={r} value={r}>
                {r}
              </option>
            ))}
          </select>
        </label>

        <label>
          Provider
          <input type="text" value={provider} readOnly aria-label="Provider" />
        </label>

        {runner === "ollama" && (
          <label>
            Endpoint
            <input
              type="text"
              value={endpoint}
              onChange={(e) => setEndpoint(e.target.value)}
              placeholder="http://localhost:11434"
            />
          </label>
        )}

        {(runner === "ollama" || runner === "claude_code" || runner === "codex_app_server") && (
          <label>
            Model
            <div style={{ display: "flex", gap: "8px" }}>
              <select
                value={model}
                onChange={(e) => setModel(e.target.value)}
                aria-label="Model"
                disabled={isLoadingModels || models.length === 0}
                style={{ flex: 1 }}
              >
                <option value="">{isLoadingModels ? "Loading..." : models.length === 0 ? "No models loaded" : "Select model"}</option>
                {models.map((m) => (
                  <option key={m} value={m}>
                    {m}
                  </option>
                ))}
              </select>
              <button className="text-command" type="button" onClick={handleLoadModels} disabled={isLoadingModels}>
                <RefreshCw size={13} />
                Load models
              </button>
            </div>
          </label>
        )}

        <label>
          Command
          <input
            type="text"
            value={command}
            onChange={(e) => setCommand(e.target.value)}
            aria-label="Command"
          />
        </label>

        <label>
          Environment references
          <input
            type="text"
            value={env}
            onChange={(e) => setEnv(e.target.value)}
            placeholder="KEY1=val1, KEY2=val2"
          />
        </label>

        </div>
        <div className="agent-form__actions">
          <button className="text-command" type="button" onClick={handleTestConfig} disabled={isValidating}>
            <ShieldCheck size={13} />
            Test Configuration
          </button>
          <button className="text-command text-command--dark" type="button" onClick={handleSaveAgent}>
            <Save size={13} />
            Save agent
          </button>
        </div>

        {validationResult && (
          <span className="validation-badge" style={{ marginTop: "8px" }}>
            <span
              className="validation-dot"
              style={{ backgroundColor: getHealthStatusColor(validationResult.status) }}
            />
            {validationResult.status.charAt(0).toUpperCase() + validationResult.status.slice(1)}
            {validationResult.error && `: ${validationResult.error}`}
          </span>
        )}
      </div>
      <div className="agent-list">
        <h2>Agents</h2>
        {isLoadingAgents && agents.length === 0 ? (
          <p className="agent-list-placeholder">Loading agents...</p>
        ) : agents.length === 0 ? (
          <p className="agent-list-placeholder">No agents configured</p>
        ) : (
          <div className="agent-list-section">
            <HealthOverview agents={agents} />
            <div className="agent-list-grid">
              {agents.map((agent) => (
                <AgentCard
                  key={agent.id}
                  agent={agent}
                  runs={agentRuns[agent.id] ?? globalRunsByAgent[agent.id] ?? []}
                  isExpanded={expandedAgents.has(agent.id)}
                  isCheckingHealth={isCheckingHealth.has(agent.id)}
                  onToggleExpand={() => toggleExpand(agent.id)}
                  onCheckHealth={() => handleCheckHealth(agent.id)}
                  onToggleEnabled={() => handleToggleEnabled(agent.id, agent.enabled)}
                  onDelete={() => handleDeleteAgent(agent.id)}
                  isDeleting={deletingAgents.has(agent.id)}
                  onCancelRun={handleCancelRun}
                />
              ))}
            </div>
          </div>
        )}
      </div>

    </section>
  );
}

function AgentCard({
  agent,
  runs,
  isExpanded,
  isCheckingHealth,
  onToggleExpand,
  onCheckHealth,
  onToggleEnabled,
  onDelete,
  isDeleting,
  onCancelRun,
}: {
  agent: AgentConfigRecord;
  runs: RunRecord[];
  isExpanded: boolean;
  isCheckingHealth: boolean;
  isDeleting: boolean;
  onToggleExpand: () => void;
  onCheckHealth: () => void;
  onToggleEnabled: () => void;
  onDelete: () => void;
  onCancelRun: (runId: string) => void;
}) {
  const latestRun = runs[0];
  const activeRuns = runs.filter((r) => r.status === "running");
  const isRunning = activeRuns.length > 0;
  const logsEndRef = useRef<HTMLPreElement>(null);

  useEffect(() => {
    if (isExpanded && logsEndRef.current) {
      logsEndRef.current.scrollTop = logsEndRef.current.scrollHeight;
    }
  }, [isExpanded, runs]);

  const recentRuns = runs.slice(0, 10);
  const completedCount = runs.filter((r) => r.status === "completed").length;
  const failedCount = runs.filter((r) => r.status === "failed" || r.status === "cancelled").length;

  return (
    <div className={`agent-card${isCheckingHealth ? " agent-card--checking" : ""}${isRunning ? " agent-card--live" : ""}`}>
      <div className="agent-card__header">
        <div className="agent-card__identity">
          <span className="agent-card__runner-icon"><RunnerIcon runner={agent.runner} /></span>
          <div className="agent-card__title-block">
            <div className="agent-card__name">
              {agent.name}
              {isRunning && (
                <span className="agent-card__live-badge">
                  <Activity size={11} /> Live
                </span>
              )}
              {!agent.enabled && <span className="agent-card__disabled">Disabled</span>}
            </div>
            <div className="agent-card__meta">
              <span>{agent.runner}</span>
              {agent.model && <span>· {agent.model}</span>}
              {agent.agent_type && <span>· {agent.agent_type.split('::').pop()}</span>}
            </div>
          </div>
        </div>
        <label className="agent-toggle" title={agent.enabled ? "Disable agent" : "Enable agent"}>
          <input
            type="checkbox"
            checked={agent.enabled}
            onChange={onToggleEnabled}
            aria-label={`Toggle ${agent.name}`}
          />
        </label>
      </div>

      <div className="agent-card__activity">
        {recentRuns.length > 0 ? (
          <div className="agent-card__activity-strip" title="Recent runs (latest right)">
            {recentRuns.map((run, idx) => (
              <span
                key={run.id + idx}
                className="agent-card__activity-dot"
                style={{ backgroundColor: getRunStatusColor(run.status) }}
                title={`${run.status} — ${run.ticket_id}`}
              />
            ))}
          </div>
        ) : (
          <span className="agent-card__activity-idle">No runs yet</span>
        )}
        <div className="agent-card__activity-stats">
          {activeRuns.length > 0 && (
            <span className="agent-card__stat agent-card__stat--active">
              <Activity size={11} /> {activeRuns.length} active
            </span>
          )}
          {completedCount > 0 && (
            <span className="agent-card__stat agent-card__stat--completed">
              <CheckCircle size={11} /> {completedCount} done
            </span>
          )}
          {failedCount > 0 && (
            <span className="agent-card__stat agent-card__stat--failed">
              <XCircle size={11} /> {failedCount} failed
            </span>
          )}
          {latestRun && !isRunning && (
            <span className="agent-card__stat">
              <Clock size={11} /> Last: {latestRun.status}
            </span>
          )}
        </div>
      </div>

      {isRunning && activeRuns[0] && (
        <div className="agent-card__working-on">
          <PlayCircle size={12} />
          <span>Working on <strong>{activeRuns[0].ticket_id}</strong></span>
          <span className="agent-card__attempt">attempt #{activeRuns[0].attempt}</span>
        </div>
      )}

      <div className="agent-card__footer">
        <div className="agent-card__health-pill" title="Health status">
          <span
            className="agent-card__health-indicator"
            style={{ backgroundColor: getHealthStatusColor(agent.health_status) }}
          />
          <span className="agent-card__health-text">
            {agent.health_status.charAt(0).toUpperCase() + agent.health_status.slice(1)}
          </span>
          <button
            className="agent-card__health-button"
            onClick={onCheckHealth}
            disabled={isCheckingHealth}
          >
            {isCheckingHealth ? "Checking..." : "Check"}
          </button>
        </div>
        <div className="agent-card__actions">
          <button
            className="agent-card__expand-button"
            onClick={onToggleExpand}
            type="button"
          >
            {isExpanded ? <ChevronUp size={14} /> : <ChevronDown size={14} />}
            {isExpanded ? "Hide logs" : "Live logs"}
          </button>
          <button
            className="agent-card__delete-button"
            onClick={onDelete}
            type="button"
            title="Delete agent"
            disabled={isDeleting}
          >
            <Trash2 size={14} />
          </button>
        </div>
      </div>

      {isExpanded && (
        <div className="agent-card__logs-panel">
          {runs.length === 0 ? (
            <p className="agent-card__logs-placeholder">
              No activity yet. The orchestrator will dispatch tickets to this agent on the next poll cycle.
            </p>
          ) : (
            <>
              <div className="agent-card__runs-header">
                <span>Recent runs</span>
                <span className="agent-card__runs-count">{runs.length} total</span>
              </div>
              {runs.map((run) => (
                <div key={run.id} className="agent-card__run-item">
                  <div className="agent-card__run-header">
                    <span style={{ color: getRunStatusColor(run.status), fontWeight: 600, display: "inline-flex", alignItems: "center", gap: "4px" }}>
                      <StatusIcon status={run.status} />
                      {run.status}
                    </span>
                    <span className="agent-card__run-meta">
                      {run.ticket_id} · Attempt #{run.attempt}
                    </span>
                    {run.status === "running" && (
                      <button
                        className="agent-card__stop-run-button"
                        type="button"
                        onClick={() => onCancelRun(run.id)}
                        title="Stop run"
                      >
                        <Square size={12} fill="currentColor" /> Stop
                      </button>
                    )}
                  </div>
                  {run.logs && run.logs.trim().length > 0 && (
                    <pre className="agent-card__run-logs" ref={run === latestRun ? logsEndRef : undefined}>
                      {run.logs.trim()}
                    </pre>
                  )}
                </div>
              ))}
            </>
          )}
        </div>
      )}
    </div>
  );
}
