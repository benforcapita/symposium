import { useEffect, useState, useRef, useCallback } from "react";
import { X, Activity, Clock, CheckCircle2, XCircle, AlertCircle, AlertTriangle, User, Tag, Hash, Trash2, Play, Save, MessageSquare, FileText, ChevronDown, ChevronRight, Bot, Send } from "lucide-react";
import type { LocalTicket, RunRecord, AgentConfigRecord, TicketComment } from "./api";
import { fetchTicketRuns, fetchTicketComments, askTicketQuestion } from "./api";

type TicketTab = "details" | "chat" | "log";

type TicketDrawerProps = {
  ticket: LocalTicket | null;
  agents: AgentConfigRecord[];
  runs: RunRecord[];
  onClose: () => void;
  onDelete?: (ticketId: string) => void;
  onTriggerRun?: (ticketId: string) => Promise<void>;
  onApproveRun?: (runId: string) => Promise<void>;
  onTicketUpdated?: (ticket: LocalTicket) => void;
};

type ChatMessage = {
  id: string;
  role: "user" | "assistant" | "system";
  content: string;
};

/** Parsed log entry from a run's structured events. */
type LogEntry = {
  idx: number;
  icon: "start" | "turn" | "complete" | "fail" | "cancel" | "input" | "tokens" | "rate" | "notify" | "malformed";
  label: string;
  detail?: string;
};

function parseRunEvents(events: unknown[]): LogEntry[] {
  return events.map((ev, i) => {
    const e = ev as Record<string, unknown>;
    const type = String(e.type ?? "");
    switch (type) {
      case "session_started":
        return { idx: i, icon: "start" as const, label: "Session started", detail: e.session_id ? String(e.session_id) : undefined };
      case "turn_started":
        return { idx: i, icon: "turn" as const, label: `Turn ${e.turn ?? "?"} started` };
      case "turn_completed":
        return { idx: i, icon: "complete" as const, label: `Turn ${e.turn ?? "?"} completed` };
      case "turn_failed":
        return { idx: i, icon: "fail" as const, label: `Turn ${e.turn ?? "?"} failed`, detail: String(e.message ?? "Unknown error") };
      case "turn_cancelled":
        return { idx: i, icon: "cancel" as const, label: `Turn ${e.turn ?? "?"} cancelled` };
      case "turn_input_required":
        return { idx: i, icon: "input" as const, label: "Input required", detail: e.message ? String(e.message) : undefined };
      case "tokens_updated": {
        const totals = e.totals as Record<string, unknown> | undefined;
        const parts: string[] = [];
        if (totals) {
          if (totals.prompt_tokens != null) parts.push(`prompt: ${totals.prompt_tokens}`);
          if (totals.completion_tokens != null) parts.push(`completion: ${totals.completion_tokens}`);
          if (totals.total_tokens != null) parts.push(`total: ${totals.total_tokens}`);
        }
        return { idx: i, icon: "tokens" as const, label: "Tokens updated", detail: parts.length ? parts.join(", ") : undefined };
      }
      case "rate_limits_updated": {
        const limits = e.limits as Record<string, unknown> | undefined;
        const detail = limits ? Object.entries(limits).map(([k, v]) => `${k}: ${v}`).join(", ") : undefined;
        return { idx: i, icon: "rate" as const, label: "Rate limits", detail };
      }
      case "notification":
        return { idx: i, icon: "notify" as const, label: "Notification", detail: String(e.message ?? "") };
      case "malformed":
        return { idx: i, icon: "malformed" as const, label: "Malformed event", detail: String(e.message ?? "") };
      default:
        return { idx: i, icon: "notify" as const, label: type || "Unknown event", detail: JSON.stringify(ev) };
    }
  });
}

function getLogEntryIcon(icon: LogEntry["icon"]) {
  switch (icon) {
    case "start": return <Play size={12} />;
    case "turn": return <Activity size={12} />;
    case "complete": return <CheckCircle2 size={12} />;
    case "fail": return <XCircle size={12} />;
    case "cancel": return <AlertCircle size={12} />;
    case "input": return <AlertTriangle size={12} />;
    case "tokens": return <Hash size={12} />;
    case "rate": return <Clock size={12} />;
    case "notify": return <MessageSquare size={12} />;
    case "malformed": return <AlertCircle size={12} />;
  }
}

function getLogEntryColor(icon: LogEntry["icon"]): string {
  switch (icon) {
    case "start": return "#3b82f6";
    case "turn": return "#6b7280";
    case "complete": return "#10b981";
    case "fail": return "#ef4444";
    case "cancel": return "#f59e0b";
    case "input": return "#f59e0b";
    case "tokens": return "#8b5cf6";
    case "rate": return "#6b7280";
    case "notify": return "#3b82f6";
    case "malformed": return "#ef4444";
  }
}

function getStatusColor(status: string): string {
  switch (status.toLowerCase()) {
    case "running": return "#3b82f6";
    case "completed": return "#10b981";
    case "failed": return "#ef4444";
    case "cancelled": return "#f59e0b";
    default: return "#6b7280";
  }
}

function getStatusIcon(status: string) {
  switch (status.toLowerCase()) {
    case "running": return <Activity size={14} style={{ animation: "spin 2s linear infinite" }} />;
    case "completed": return <CheckCircle2 size={14} />;
    case "failed": return <XCircle size={14} />;
    case "cancelled": return <AlertCircle size={14} />;
    default: return <Clock size={14} />;
  }
}

function formatDate(iso: string): string {
  try {
    return new Date(iso).toLocaleString();
  } catch {
    return iso;
  }
}

export function TicketDrawer({ ticket, agents, runs, onClose, onDelete, onTriggerRun, onApproveRun, onTicketUpdated }: TicketDrawerProps) {
  const [activeTab, setActiveTab] = useState<TicketTab>("details");
  const [ticketRuns, setTicketRuns] = useState<RunRecord[]>([]);
  const [ticketComments, setTicketComments] = useState<TicketComment[]>([]);
  const [loading, setLoading] = useState(false);
  const [expandedRuns, setExpandedRuns] = useState<Set<string>>(new Set());

  // Q&A chat state
  const [chatMessages, setChatMessages] = useState<ChatMessage[]>([]);
  const [chatInput, setChatInput] = useState("");
  const [chatSubmitting, setChatSubmitting] = useState(false);
  const chatEndRef = useRef<HTMLDivElement>(null);
  const chatInputRef = useRef<HTMLTextAreaElement>(null);
  const chatInitedRef = useRef(false);
  const [selectedAgentId, setSelectedAgentId] = useState<string>("");
  const [agentMenuOpen, setAgentMenuOpen] = useState(false);
  const agentMenuRef = useRef<HTMLDivElement>(null);

  const runVersion = ticket
    ? runs
        .filter((run) => run.ticket_id === ticket.id)
        .map((run) => `${run.id}:${run.status}:${run.updated_at}`)
        .join("|")
    : "";

  useEffect(() => {
    if (ticket) {
      setLoading(true);
      Promise.all([fetchTicketRuns(ticket.id), fetchTicketComments(ticket.id)])
        .then(([runs, comments]) => {
          setTicketRuns(runs);
          setTicketComments(comments);
        })
        .catch(() => {
          setTicketRuns([]);
          setTicketComments([]);
        })
        .finally(() => setLoading(false));
    } else {
      setTicketRuns([]);
      setTicketComments([]);
    }
  }, [ticket?.id, runVersion]);

  // Initialize chat when switching to the chat tab
  useEffect(() => {
    if (activeTab === "chat" && ticket && !chatInitedRef.current) {
      chatInitedRef.current = true;
      setChatMessages([
        { id: "chat-welcome", role: "system", content: "Ask anything about this ticket \u2014 its purpose, status, runs, or context. I\u2019ll use the ticket\u2019s assigned agent to answer." },
      ]);
    }
  }, [activeTab, ticket]);

  // Reset chat when ticket changes
  useEffect(() => {
    chatInitedRef.current = false;
    setChatMessages([]);
    setChatInput("");
  }, [ticket?.id]);

  const scrollToBottom = useCallback(() => {
    if (chatEndRef.current) {
      chatEndRef.current.scrollIntoView({ behavior: "smooth" });
    }
  }, []);

  // Close agent dropdown when clicking outside
  useEffect(() => {
    if (!agentMenuOpen) return;
    function handleClickOutside(e: MouseEvent) {
      if (agentMenuRef.current && !agentMenuRef.current.contains(e.target as Node)) {
        setAgentMenuOpen(false);
      }
    }
    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, [agentMenuOpen]);

  useEffect(() => {
    scrollToBottom();
  }, [chatMessages, scrollToBottom]);

  useEffect(() => {
    if (activeTab === "chat" && !chatSubmitting && chatInputRef.current) {
      chatInputRef.current.focus();
    }
  }, [activeTab, chatSubmitting]);

  function toggleRunExpanded(runId: string) {
    setExpandedRuns((prev) => {
      const next = new Set(prev);
      if (next.has(runId)) next.delete(runId);
      else next.add(runId);
      return next;
    });
  }

  function handleChatKeyDown(e: React.KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      handleAskQuestion();
    }
  }

  async function handleAskQuestion() {
    const question = chatInput.trim();
    if (!question || !ticket || chatSubmitting) return;

    const userMsg: ChatMessage = {
      id: `user-${Date.now()}`,
      role: "user",
      content: question,
    };
    setChatMessages((prev) => [...prev, userMsg]);
    setChatInput("");
    setChatSubmitting(true);

    try {
      const response = await askTicketQuestion(ticket.id, question);
      const assistantMsg: ChatMessage = {
        id: `assistant-${Date.now()}`,
        role: "assistant",
        content: response.answer,
      };
      setChatMessages((prev) => [...prev, assistantMsg]);
    } catch (err) {
      const errorMsg: ChatMessage = {
        id: `error-${Date.now()}`,
        role: "assistant",
        content: `Sorry, I couldn\u2019t get an answer: ${err instanceof Error ? err.message : "Unknown error"}. Make sure an Ollama agent is configured and healthy.`,
      };
      setChatMessages((prev) => [...prev, errorMsg]);
    } finally {
      setChatSubmitting(false);
      if (chatInputRef.current) {
        chatInputRef.current.focus();
      }
    }
  }

  // Merge SSE runs with fetched runs, keeping latest by id
  const mergedRuns = [...ticketRuns];
  for (const run of runs.filter((r) => r.ticket_id === ticket?.id)) {
    const idx = mergedRuns.findIndex((r) => r.id === run.id);
    if (idx >= 0) {
      mergedRuns[idx] = run;
    } else {
      mergedRuns.push(run);
    }
  }
  mergedRuns.sort((a, b) => new Date(b.created_at).getTime() - new Date(a.created_at).getTime());

  const latestRun = mergedRuns[0];
  const assignedAgent = agents.find((a) => a.id === ticket?.assigned_agent);

  if (!ticket) return null;

  return (
    <>
      <div className="drawer-overlay" onClick={onClose} />
      <aside className="ticket-drawer">
        <header className="ticket-drawer__header">
          <div>
            <span className="ticket-drawer__id">{ticket.identifier}</span>
            <h2 className="ticket-drawer__title">{ticket.title}</h2>
          </div>
          <div className="ticket-drawer__actions">
            {onTriggerRun && latestRun?.status !== "running" && (
              <button
                className="ticket-drawer__run-button"
                onClick={() => {
                  if (ticket) onTriggerRun(ticket.id);
                }}
                aria-label="Run now"
                title="Run now"
              >
                <Play size={16} />
              </button>
            )}
            {onDelete && (
              <button
                className="ticket-drawer__delete"
                onClick={() => {
                  if (ticket && confirm(`Delete ticket ${ticket.identifier}?`)) {
                    onDelete(ticket.id);
                    onClose();
                  }
                }}
                aria-label="Delete ticket"
                title="Delete ticket"
              >
                <Trash2 size={16} />
              </button>
            )}
            <button className="ticket-drawer__close" onClick={onClose} aria-label="Close">
              <X size={18} />
            </button>
          </div>
        </header>

        <nav className="ticket-drawer__tabs">
          <button
            className={activeTab === "details" ? "ticket-drawer__tab ticket-drawer__tab--active" : "ticket-drawer__tab"}
            onClick={() => setActiveTab("details")}
            type="button"
          >
            Details
          </button>
          <button
            className={activeTab === "chat" ? "ticket-drawer__tab ticket-drawer__tab--active" : "ticket-drawer__tab"}
            onClick={() => setActiveTab("chat")}
            type="button"
          >
            <MessageSquare size={14} /> Ask
          </button>
          <button
            className={activeTab === "log" ? "ticket-drawer__tab ticket-drawer__tab--active" : "ticket-drawer__tab"}
            onClick={() => setActiveTab("log")}
            type="button"
          >
            <FileText size={14} /> Log
          </button>
        </nav>

        <div className="ticket-drawer__body" style={activeTab !== "details" ? { display: "none" } : undefined}>
          {latestRun && (
            <div className="ticket-drawer__status-bar" style={{ borderLeftColor: getStatusColor(latestRun.status) }}>
              <div className="ticket-drawer__status-row">
                {getStatusIcon(latestRun.status)}
                <span style={{ color: getStatusColor(latestRun.status), fontWeight: 600, textTransform: "capitalize" }}>
                  {latestRun.status}
                </span>
                <span className="ticket-drawer__attempt">Attempt #{latestRun.attempt}</span>
              </div>
              {latestRun.agent_id && (
                <div className="ticket-drawer__agent-row">
                  <User size={13} />
                  Agent: {latestRun.agent_id}
                </div>
              )}
            </div>
          )}

          {ticket.description && (
            <div className="ticket-drawer__section">
              <h3>Description</h3>
              <div className="ticket-drawer__description">{ticket.description}</div>
            </div>
          )}

          <div className="ticket-drawer__meta">
            {ticket.priority !== null && ticket.priority !== undefined && (
              <span className="ticket-drawer__meta-item">
                <Hash size={13} /> Priority {ticket.priority}
              </span>
            )}
            {assignedAgent && (
              <span className="ticket-drawer__meta-item">
                <User size={13} /> {assignedAgent.name}
              </span>
            )}
            {ticket.labels.map((label) => (
              <span className="ticket-drawer__meta-item" key={label}>
                <Tag size={13} /> {label}
              </span>
            ))}
          </div>

          <div className="ticket-drawer__section">
            <h3>Comments</h3>
            {ticketComments.length === 0 && (
              <p className="ticket-drawer__placeholder">No comments yet.</p>
            )}
            <div className="ticket-drawer__comments">
              {ticketComments.map((comment) => (
                <article key={comment.id} className="ticket-drawer__comment">
                  <div className="ticket-drawer__comment-header">
                    <span>{comment.author}</span>
                    <time>{formatDate(comment.created_at)}</time>
                  </div>
                  <pre className="ticket-drawer__comment-body">{comment.body}</pre>
                </article>
              ))}
            </div>
          </div>

          <div className="ticket-drawer__section">
            <h3>Run History</h3>
            {loading && <p className="ticket-drawer__placeholder">Loading...</p>}
            {!loading && mergedRuns.length === 0 && (
              <p className="ticket-drawer__placeholder">No runs yet. The orchestrator will pick up this ticket on the next poll cycle.</p>
            )}
            <div className="ticket-drawer__runs">
              {mergedRuns.map((run) => (
                <div key={run.id} className="ticket-drawer__run-card" style={{ borderLeftColor: run.needs_approval ? '#f59e0b' : getStatusColor(run.status) }}>
                  <div className="ticket-drawer__run-header">
                    <span className="ticket-drawer__run-status" style={{ color: run.needs_approval ? '#f59e0b' : getStatusColor(run.status) }}>
                      {run.needs_approval ? <AlertTriangle size={14} /> : getStatusIcon(run.status)} {run.needs_approval ? 'Needs approval' : run.status}
                    </span>
                    <span className="ticket-drawer__run-time">{formatDate(run.created_at)}</span>
                  </div>
                  <div className="ticket-drawer__run-meta">
                    Attempt #{run.attempt} {run.agent_id && `\u00b7 ${run.agent_id}`}
                  </div>
                  {run.logs && (
                    <pre className="ticket-drawer__run-logs">{run.logs}</pre>
                  )}
                  {run.needs_approval && onApproveRun && (
                    <button
                      className="ticket-drawer__approve-button"
                      onClick={() => onApproveRun(run.id)}
                      aria-label="Approve and save output"
                      title="Approve and save output"
                    >
                      <Save size={14} /> Approve
                    </button>
                  )}
                </div>
              ))}
            </div>
          </div>
        </div>


        <div className="ticket-drawer__log" style={activeTab === "log" ? undefined : { display: "none" }}>
          {loading && <p className="ticket-drawer__placeholder">Loading...</p>}
          {!loading && mergedRuns.length === 0 && (
            <div className="ticket-drawer__log-empty">
              <FileText size={32} strokeWidth={1.2} />
              <p>No run logs yet</p>
              <p className="ticket-drawer__placeholder">Logs will appear here when this ticket is picked up by an agent.</p>
            </div>
          )}
          {mergedRuns.map((run) => {
            const events = parseRunEvents(Array.isArray(run.events) ? run.events : []);
            const isExpanded = expandedRuns.has(run.id);
            return (
              <div key={run.id} className="ticket-drawer__log-run" style={{ borderLeftColor: run.needs_approval ? '#f59e0b' : getStatusColor(run.status) }}>
                <button
                  className="ticket-drawer__log-run-header"
                  onClick={() => toggleRunExpanded(run.id)}
                  type="button"
                >
                  <span className="ticket-drawer__log-run-expand">
                    {isExpanded ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
                  </span>
                  <span className="ticket-drawer__log-run-status" style={{ color: run.needs_approval ? '#f59e0b' : getStatusColor(run.status) }}>
                    {run.needs_approval ? <AlertTriangle size={14} /> : getStatusIcon(run.status)} {run.needs_approval ? "Needs approval" : run.status}
                  </span>
                  <span className="ticket-drawer__log-run-attempt">Attempt #{run.attempt}</span>
                  {run.agent_id && (
                    <span className="ticket-drawer__log-run-agent"><User size={12} /> {run.agent_id}</span>
                  )}
                  <span className="ticket-drawer__log-run-time">{formatDate(run.created_at)}</span>
                </button>
                {isExpanded && (
                  <div className="ticket-drawer__log-run-body">
                    {events.length > 0 && (
                      <div className="ticket-drawer__log-timeline">
                        {events.map((entry) => (
                          <div key={entry.idx} className="ticket-drawer__log-entry">
                            <span className="ticket-drawer__log-entry-icon" style={{ color: getLogEntryColor(entry.icon) }}>
                              {getLogEntryIcon(entry.icon)}
                            </span>
                            <span className="ticket-drawer__log-entry-label">{entry.label}</span>
                            {entry.detail && (
                              <span className="ticket-drawer__log-entry-detail">{entry.detail}</span>
                            )}
                          </div>
                        ))}
                      </div>
                    )}
                    {run.logs && (
                      <div className="ticket-drawer__log-raw">
                        <div className="ticket-drawer__log-raw-header">Raw output</div>
                        <pre className="ticket-drawer__log-raw-content">{run.logs}</pre>
                      </div>
                    )}
                    {run.needs_approval && onApproveRun && (
                      <button
                        className="ticket-drawer__approve-button"
                        onClick={() => onApproveRun(run.id)}
                        aria-label="Approve and save output"
                        title="Approve and save output"
                      >
                        <Save size={14} /> Approve
                      </button>
                    )}
                  </div>
                )}
              </div>
            );
          })}
        </div>

        <div className="ticket-drawer__chat" style={activeTab === "chat" ? undefined : { display: "none" }}>
          <div className="ticket-drawer__chat-messages">
            {chatMessages.map((msg) => (
              <div key={msg.id} className={`ticket-drawer__chat-msg ticket-drawer__chat-msg--${msg.role}`}>
                <span className="ticket-drawer__chat-icon">
                  {msg.role === "user" ? <User size={14} /> : <Bot size={14} />}
                </span>
                <div className="ticket-drawer__chat-bubble">
                  {msg.content}
                </div>
              </div>
            ))}
            {chatSubmitting && (
              <div className="ticket-drawer__chat-msg ticket-drawer__chat-msg--assistant">
                <span className="ticket-drawer__chat-icon"><Bot size={14} /></span>
                <div className="ticket-drawer__chat-bubble ticket-drawer__chat-typing">
                  Thinking...
                </div>
              </div>
            )}
            <div ref={chatEndRef} />
          </div>
          <div className="ticket-drawer__chat-input-bar">
            <textarea
              ref={chatInputRef}
              className="ticket-drawer__chat-input"
              value={chatInput}
              onChange={(e) => setChatInput(e.target.value)}
              onKeyDown={handleChatKeyDown}
              placeholder="Ask about this ticket..."
              disabled={chatSubmitting}
              rows={1}
            />
            <button
              className="ticket-drawer__chat-send"
              type="button"
              onClick={handleAskQuestion}
              disabled={chatSubmitting || !chatInput.trim()}
              title="Send question"
            >
              <Send size={16} />
            </button>
          </div>
        </div>
      </aside>
    </>
  );
}
