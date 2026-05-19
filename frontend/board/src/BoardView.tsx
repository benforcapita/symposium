import { useState } from "react";
import {
  DndContext,
  type DragEndEvent,
  type DragStartEvent,
  useDraggable,
  useDroppable,
} from "@dnd-kit/core";
import { CSS } from "@dnd-kit/utilities";
import {
  Activity,
  CheckCircle2,
  XCircle,
  AlertCircle,
  AlertTriangle,
  Clock,
  User,
  GripVertical,
} from "lucide-react";
import { CreateTicketModal } from "./CreateTicketModal";
import { TicketDrawer } from "./TicketDrawer";
import type {
  BoardPayload,
  CreateTicketInput,
  LocalTicket,
  AgentConfigRecord,
  RunRecord,
} from "./api";
import { approveRun } from "./api";

type BoardViewProps = {
  board: BoardPayload;
  agents: AgentConfigRecord[];
  runs: RunRecord[];
  onCreateTicket: (ticket: CreateTicketInput) => Promise<void>;
  onMoveTicket: (ticketId: string, state: string) => Promise<void>;
  onDeleteTicket?: (ticketId: string) => void;
  onTriggerRun?: (ticketId: string) => Promise<void>;
  onApproveRun?: (runId: string) => Promise<void>;
  onTicketUpdated?: (ticket: LocalTicket) => void;
};

function ticketNeedsApproval(ticket: LocalTicket, runs: RunRecord[]): boolean {
  return runs.some((r) => r.ticket_id === ticket.id && r.needs_approval);
}

function getTicketStatus(ticket: LocalTicket, runs: RunRecord[]): string {
  const ticketRuns = runs.filter((r) => r.ticket_id === ticket.id);
  if (ticketRuns.length === 0) return ticket.assigned_agent ? "assigned" : "idle";
  const latest = ticketRuns.reduce((a, b) =>
    new Date(a.created_at) > new Date(b.created_at) ? a : b
  );
  return latest.status;
}

function StatusBadge({ status }: { status: string }) {
  switch (status.toLowerCase()) {
    case "running":
      return (
        <span className="ticket-status-badge ticket-status-badge--running">
          <Activity size={11} style={{ animation: "spin 2s linear infinite" }} />
          Running
        </span>
      );
    case "completed":
      return (
        <span className="ticket-status-badge ticket-status-badge--completed">
          <CheckCircle2 size={11} /> Done
        </span>
      );
    case "failed":
      return (
        <span className="ticket-status-badge ticket-status-badge--failed">
          <XCircle size={11} /> Failed
        </span>
      );
    case "cancelled":
      return (
        <span className="ticket-status-badge ticket-status-badge--cancelled">
          <AlertCircle size={11} /> Stopped
        </span>
      );
    case "assigned":
      return (
        <span className="ticket-status-badge ticket-status-badge--assigned">
          <User size={11} /> Assigned
        </span>
      );
    default:
      return null;
  }
}

export function BoardView({
  board,
  agents,
  runs,
  onCreateTicket,
  onMoveTicket,
  onDeleteTicket,
  onTriggerRun,
  onApproveRun,
  onTicketUpdated,
}: BoardViewProps) {
  const [selectedTicket, setSelectedTicket] = useState<LocalTicket | null>(null);
  const [activeId, setActiveId] = useState<string | null>(null);

  const states = [...board.states].sort((left, right) => left.position - right.position);
  const defaultState =
    states.find((state) => state.is_active)?.name ?? states[0]?.name ?? "Todo";
  const stateNames = states.map((s) => s.name);

  async function handleDragEnd(event: DragEndEvent) {
    const ticketId = String(event.active.id);
    const nextState = event.over?.id ? String(event.over.id) : undefined;
    if (nextState) {
      try {
        await onMoveTicket(ticketId, nextState);
      } catch (err) {
        console.error("Failed to move ticket:", err);
      }
    }
    setActiveId(null);
  }

  function handleDragStart(event: DragStartEvent) {
    setActiveId(String(event.active.id));
  }

  const activeTicket = activeId
    ? board.tickets.find((t) => t.id === activeId)
    : undefined;

  return (
    <>
      <DndContext onDragStart={handleDragStart} onDragEnd={handleDragEnd}>
        <div className="board-view">
          <header className="board-toolbar">
            <CreateTicketModal
              states={stateNames}
              defaultState={defaultState}
              agents={agents}
              onCreate={onCreateTicket}
            />
          </header>
          <section className="board-surface" aria-label="Local board">
            {states.map((state) => {
              const tickets = board.tickets.filter(
                (ticket) => ticket.state === state.name
              );
              return (
                <BoardColumn
                  key={state.name}
                  state={state.name}
                  count={tickets.length}
                >
                  {tickets.map((ticket) => (
                    <TicketCard
                      ticket={ticket}
                      status={getTicketStatus(ticket, runs)}
                      needsApproval={ticketNeedsApproval(ticket, runs)}
                      onClick={() => setSelectedTicket(ticket)}
                      key={ticket.id}
                      isDragging={activeId === ticket.id}
                    />
                  ))}
                </BoardColumn>
              );
            })}
          </section>
        </div>
        {activeTicket && (
          <DragOverlayCard
            ticket={activeTicket}
            status={getTicketStatus(activeTicket, runs)}
            needsApproval={ticketNeedsApproval(activeTicket, runs)}
          />
        )}
      </DndContext>
      <TicketDrawer
        ticket={selectedTicket}
        agents={agents}
        runs={runs}
        onClose={() => setSelectedTicket(null)}
        onDelete={onDeleteTicket}
        onTriggerRun={onTriggerRun}
        onApproveRun={onApproveRun}
        onTicketUpdated={onTicketUpdated}
      />
    </>
  );
}

function BoardColumn({
  state,
  count,
  children,
}: {
  state: string;
  count: number;
  children: React.ReactNode;
}) {
  const { setNodeRef, isOver } = useDroppable({ id: state });

  return (
    <article className={`board-column${isOver ? " board-column--over" : ""}`}>
      <header className="board-column__header">
        <h2>{state}</h2>
        <span>{count}</span>
      </header>
      <div
        ref={setNodeRef}
        className={`board-column__lane${isOver ? " board-column__lane--over" : ""}`}
        id={state}
      >
        {children}
      </div>
    </article>
  );
}

function TicketCard({
  ticket,
  status,
  needsApproval,
  onClick,
  isDragging,
}: {
  ticket: LocalTicket;
  status: string;
  needsApproval?: boolean;
  onClick: () => void;
  isDragging?: boolean;
}) {
  const { attributes, listeners, setNodeRef, transform } = useDraggable({
    id: ticket.id,
  });

  const style = transform
    ? {
        transform: CSS.Translate.toString(transform),
      }
    : undefined;

  return (
    <div
      ref={setNodeRef}
      className={`ticket-card${isDragging ? " ticket-card--dragging" : ""}`}
      style={style}
      {...listeners}
      {...attributes}
    >
      <div className="ticket-card__top">
        <span className="ticket-card__drag-handle" aria-label="Drag">
          <GripVertical size={12} />
        </span>
        <span className="ticket-card__identifier">{ticket.identifier}</span>
        <StatusBadge status={status} />
        {needsApproval && (
          <span className="ticket-card__approval-badge" title="Output needs approval">
            <AlertTriangle size={13} />
          </span>
        )}
      </div>
      <span
        className="ticket-card__title"
        onPointerDown={(event) => event.stopPropagation()}
        onClick={onClick}
      >
        {ticket.title}
      </span>
      {ticket.labels.length > 0 && (
        <span className="ticket-card__labels">
          {ticket.labels.map((label) => (
            <span className="ticket-card__label" key={label}>
              {label}
            </span>
          ))}
        </span>
      )}
    </div>
  );
}

function DragOverlayCard({
  ticket,
  status,
  needsApproval,
}: {
  ticket: LocalTicket;
  status: string;
  needsApproval?: boolean;
}) {
  return (
    <div className="ticket-card ticket-card--overlay">
      <div className="ticket-card__top">
        <span className="ticket-card__identifier">{ticket.identifier}</span>
        <StatusBadge status={status} />
        {needsApproval && (
          <span className="ticket-card__approval-badge" title="Output needs approval">
            <AlertTriangle size={13} />
          </span>
        )}
      </div>
      <span className="ticket-card__title">{ticket.title}</span>
      {ticket.labels.length > 0 && (
        <span className="ticket-card__labels">
          {ticket.labels.map((label) => (
            <span className="ticket-card__label" key={label}>
              {label}
            </span>
          ))}
        </span>
      )}
    </div>
  );
}
