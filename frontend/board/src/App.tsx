import { useEffect, useState } from "react";
import { Activity, Zap, Server, Circle, Play, Settings } from "lucide-react";
import symposiumIcon from "./symposium-icon.png";
import { AgentsView } from "./AgentsView";
import { ProjectSetupPanel } from "./ProjectSetupPanel";
import { BoardView } from "./BoardView";
import { RunsView } from "./RunsView";
import { TemplatesView } from "./TemplatesView";
import {
  createAgent,
  createProjectSetup,
  createTicket,
  fetchAvailableModels,
  fetchBoard,
  fetchAgents,
  fetchProjectSetupStatus,
  skipProjectSetup,
  fetchRuns,
  fetchSystemStatus,
  moveTicket,
  updateAgent,
  deleteAgent,
  cancelRun,
  deleteTicket,
  triggerRun,
  approveRun,
  dispatchNow,
} from "./api";
import type { BoardPayload, AgentConfigRecord, ProjectSetupInput, ProjectSetupStatus, RunRecord, SystemStatus } from "./api";
import "./styles.css";

const emptyBoard: BoardPayload = {
  states: [],
  tickets: []
};

export function App() {
  const [board, setBoard] = useState<BoardPayload>(emptyBoard);
  const [agents, setAgents] = useState<AgentConfigRecord[]>([]);
  const [runs, setRuns] = useState<RunRecord[]>([]);
  const [systemStatus, setSystemStatus] = useState<SystemStatus | null>(null);
  const [view, setView] = useState<"board" | "templates" | "agents" | "runs" | "setup">("board");
  const [theme, setTheme] = useState<"light" | "dark">(() => readStoredTheme());
  const [setupStatus, setSetupStatus] = useState<ProjectSetupStatus | null>(null);
  const [sseOnline, setSseOnline] = useState(false);
  const [dispatching, setDispatching] = useState(false);

  async function loadData() {
    try {
      const [boardData, agentsData, runsData, statusData] = await Promise.all([
        fetchBoard(),
        fetchAgents(),
        fetchRuns(),
        fetchSystemStatus().catch(() => null),
      ]);
      setBoard(boardData);
      setAgents(agentsData);
      setRuns(runsData);
      setSystemStatus(statusData);
      const setupData = await fetchProjectSetupStatus().catch(() => null);
      setSetupStatus(setupData);
    } catch {
      setBoard(emptyBoard);
      setAgents([]);
      setRuns([]);
    }
  }

  useEffect(() => {
    loadData();

    const source = new EventSource("/api/events");
    source.onopen = () => setSseOnline(true);
    source.onerror = () => setSseOnline(false);
    source.onmessage = (event) => {
      try {
        const data = JSON.parse(event.data);
        switch (data.type) {
          case "ticket_moved":
            setBoard((current) => ({
              ...current,
              tickets: current.tickets.map((ticket) =>
                ticket.id === data.ticket_id ? { ...ticket, state: data.state } : ticket
              )
            }));
            break;

          case "ticket_created":
            // Only add if not already present (avoid duplicates from optimistic create)
            setBoard((current) => {
              if (current.tickets.some((t) => t.id === data.ticket_id)) return current;
              return {
                ...current,
                tickets: [...current.tickets, {
                  id: data.ticket_id,
                  identifier: data.ticket_id,
                  title: data.title ?? "",
                  state: data.state ?? "Todo",
                  labels: data.labels ?? [],
                  priority: data.priority ?? null,
                  assigned_agent: data.assigned_agent ?? null,
                  description: data.description ?? null,
                }],
              };
            });
            break;

          case "ticket_updated":
            setBoard((current) => ({
              ...current,
              tickets: current.tickets.map((ticket) => {
                if (ticket.id !== data.ticket_id) return ticket;
                return {
                  ...ticket,
                  ...(data.title != null ? { title: data.title } : {}),
                  ...(data.state != null ? { state: data.state } : {}),
                  ...(data.labels != null ? { labels: data.labels } : {}),
                  ...(data.priority != null ? { priority: data.priority } : {}),
                  ...(data.assigned_agent != null ? { assigned_agent: data.assigned_agent } : {}),
                  ...(data.description != null ? { description: data.description } : {}),
                };
              })
            }));
            break;

          case "run_created":
            setRuns((current) => {
              if (current.some((r) => r.id === data.run_id)) return current;
              return [...current, {
                id: data.run_id,
                ticket_id: data.ticket_id,
                agent_id: data.agent_id ?? undefined,
                status: data.status ?? "running",
                attempt: data.attempt ?? 1,
                needs_approval: data.needs_approval ?? false,
                created_at: new Date().toISOString(),
                updated_at: new Date().toISOString(),
              }];
            });
            break;

          case "run_updated":
            setRuns((current) => {
              const existing = current.findIndex((r) => r.id === data.run_id);
              if (existing >= 0) {
                const updated = [...current];
                updated[existing] = {
                  ...updated[existing],
                  status: data.status,
                  ...(data.agent_id != null ? { agent_id: data.agent_id } : {}),
                  ...(data.attempt != null ? { attempt: data.attempt } : {}),
                };
                // Mark needs_approval false when run reaches terminal state
                if (["completed", "failed", "cancelled", "approved"].includes(data.status)) {
                  updated[existing] = { ...updated[existing], needs_approval: false };
                }
                return updated;
              }
              // New run not yet in list — add a minimal record so badges update immediately
              if (data.ticket_id) {
                return [...current, {
                  id: data.run_id,
                  ticket_id: data.ticket_id,
                  agent_id: data.agent_id ?? undefined,
                  status: data.status,
                  attempt: data.attempt ?? 0,
                  needs_approval: false,
                  created_at: new Date().toISOString(),
                  updated_at: new Date().toISOString(),
                }];
              }
              return current;
            });
            break;

          case "log_updated":
            setRuns((current) => {
              const existing = current.findIndex((r) => r.id === data.run_id);
              if (existing >= 0) {
                const updated = [...current];
                const prevLogs = updated[existing].logs ?? "";
                updated[existing] = {
                  ...updated[existing],
                  logs: prevLogs + data.log + "\n"
                };
                return updated;
              }
              return current;
            });
            break;

          case "agent_created":
            setAgents((current) => {
              if (current.some((a) => a.id === data.agent_id)) return current;
              return [...current, {
                id: data.agent_id,
                name: data.name ?? data.agent_id,
                enabled: data.enabled ?? true,
                runner: data.runner ?? "shell",
                provider: data.provider ?? "custom",
                model: data.model ?? null,
                command: null,
                endpoint: null,
                env: [],
                config: {},
                created_at: new Date().toISOString(),
                updated_at: new Date().toISOString(),
                health_status: "unknown",
                last_health_check: null,
                last_health_error: null,
              }];
            });
            break;

          case "agent_updated":
            setAgents((current) =>
              current.map((a) =>
                a.id === data.agent_id ? { ...a, enabled: data.enabled } : a
              )
            );
            break;

          case "ticket_deleted":
            setBoard((current) => ({
              ...current,
              tickets: current.tickets.filter((ticket) => ticket.id !== data.ticket_id),
            }));
            setRuns((current) => current.filter((run) => run.ticket_id !== data.ticket_id));
            break;

          case "agent_deleted":
            setAgents((current) => current.filter((a) => a.id !== data.agent_id));
            setRuns((current) => current.filter((run) => run.agent_id !== data.agent_id));
            break;
        }
      } catch {
        // ignore malformed events
      }
    };

    const interval = setInterval(() => {
      // Full data reload as fallback for any missed SSE events
      loadData();
    }, 5000);

    return () => {
      source.close();
      clearInterval(interval);
    };
  }, []);

  async function handleSkipSetup() {
    await skipProjectSetup();
    setSetupStatus((current) => current ? { ...current, skipped: true } : current);
  }

  async function handleCreateSetup(input: ProjectSetupInput) {
    await createProjectSetup(input);
    await loadData();
  }

  async function handleCreateTicket(input: Parameters<typeof createTicket>[0]) {
    const ticket = await createTicket(input);
    setBoard((current) => ({
      ...current,
      tickets: [...current.tickets, ticket]
    }));
  }

  async function handleMoveTicket(ticketId: string, state: string) {
    await moveTicket(ticketId, state);
    setBoard((current) => ({
      ...current,
      tickets: current.tickets.map((ticket) =>
        ticket.id === ticketId ? { ...ticket, state } : ticket
      )
    }));
  }

  async function handleDeleteTicket(ticketId: string) {
    await deleteTicket(ticketId);
    setBoard((current) => ({
      ...current,
      tickets: current.tickets.filter((ticket) => ticket.id !== ticketId),
    }));
    setRuns((current) => current.filter((run) => run.ticket_id !== ticketId));
  }

  async function handleTriggerRun(ticketId: string) {
    await triggerRun(ticketId);
    await loadData();
  }

  async function handleApproveRun(runId: string) {
    await approveRun(runId);
    setRuns((current) =>
      current.map((run) => (run.id === runId ? { ...run, needs_approval: false } : run))
    );
  }

  async function handleCancelRun(runId: string) {
    await cancelRun(runId);
    setRuns((current) =>
      current.map((run) => (run.id === runId ? { ...run, status: "cancelled" } : run))
    );
  }

  async function handleDispatch() {
    setDispatching(true);
    try {
      await dispatchNow();
      await loadData();
    } catch {
      // ignore dispatch errors
    } finally {
      setTimeout(() => setDispatching(false), 1000);
    }
  }

  function handleTicketUpdated(updated: LocalTicket) {
    setBoard((current) => ({
      ...current,
      tickets: current.tickets.map((t) => (t.id === updated.id ? updated : t)),
    }));
  }

  function handleToggleTheme() {
    setTheme((current) => {
      const next = current === "dark" ? "light" : "dark";
      writeStoredTheme(next);
      return next;
    });
  }

  const activeRunsCount = systemStatus?.active_runs.length ?? 0;
  const enabledAgentsCount = systemStatus?.enabled_agents ?? 0;

  return (
    <main className={theme === "dark" ? "app-shell theme-dark" : "app-shell"}>
      <header className="app-header">
        <div>
          <h1><img src={symposiumIcon} alt="" className="app-header-icon" />Symposium Board</h1>
          <span>Local issue tracker</span>
        </div>

        <div className="system-status-bar">
          <span className={`system-status-dot ${sseOnline ? "online" : "offline"}`} title={sseOnline ? "Live updates connected" : "Live updates disconnected"}>
            <Circle size={8} fill="currentColor" />
          </span>
          <span className="system-status-item" title={`${enabledAgentsCount} enabled agent${enabledAgentsCount !== 1 ? "s" : ""}`}>
            <Zap size={13} /> {enabledAgentsCount} agent{enabledAgentsCount !== 1 ? "s" : ""}
          </span>
          <span className="system-status-item" title={`${activeRunsCount} active run${activeRunsCount !== 1 ? "s" : ""}`}>
            <Activity size={13} /> {activeRunsCount} active
          </span>
          <span className="system-status-item" title={`${systemStatus?.total_tickets ?? 0} total tickets`}>
            <Server size={13} /> {systemStatus?.total_tickets ?? 0} tickets
          </span>
          <button
            className="system-status-item dispatch-button"
            title="Force agents to pick up open tickets now"
            type="button"
            disabled={dispatching}
            onClick={handleDispatch}
          >
            <Play size={13} /> {dispatching ? "Dispatching..." : "Dispatch now"}
          </button>
        </div>

        <nav className="app-nav" aria-label="Board sections">
          {(["board", "templates", "agents", "runs", "setup"] as const).map((item) => (
            <button
              className={view === item ? "app-nav__item app-nav__item--active" : "app-nav__item"}
              key={item}
              onClick={() => setView(item)}
              type="button"
            >
              {item === "setup" ? <><Settings size={13} /> Setup</> : item[0].toUpperCase() + item.slice(1)}
            </button>
          ))}
        </nav>
        <button className="text-command" type="button" onClick={handleToggleTheme}>
          Dark mode
        </button>
      </header>
      {view === "board" && (
        <BoardView
          board={board}
          agents={agents}
          runs={runs}
          onCreateTicket={handleCreateTicket}
          onMoveTicket={handleMoveTicket}
          onDeleteTicket={handleDeleteTicket}
          onTriggerRun={handleTriggerRun}
          onApproveRun={handleApproveRun}
          onTicketUpdated={handleTicketUpdated}
        />
      )}
      {view === "templates" && <TemplatesView />}
      {view === "agents" && (
        <AgentsView
          onCreateAgent={createAgent}
          onLoadModels={fetchAvailableModels}
          onUpdateAgent={updateAgent}
          onDeleteAgent={deleteAgent}
          runs={runs}
        />
      )}
      {view === "runs" && <RunsView runs={runs} onTriggerRun={handleTriggerRun} onCancelRun={handleCancelRun} />}
      {view === "setup" && (
        <ProjectSetupPanel setupStatus={setupStatus} onSkip={handleSkipSetup} onSubmit={handleCreateSetup} />
      )}
    </main>
  );
}

function readStoredTheme(): "light" | "dark" {
  try {
    return window.localStorage?.getItem?.("symposium-board-theme") === "dark" ? "dark" : "light";
  } catch {
    return "light";
  }
}

function writeStoredTheme(theme: "light" | "dark") {
  try {
    window.localStorage?.setItem?.("symposium-board-theme", theme);
  } catch {
    return;
  }
}
