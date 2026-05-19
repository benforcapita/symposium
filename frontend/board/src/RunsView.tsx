import { RotateCcw, Square } from "lucide-react";
import type { RunRecord } from "./api";

type RunsViewProps = {
  runs?: RunRecord[];
  onTriggerRun?: (ticketId: string) => Promise<void>;
  onCancelRun?: (runId: string) => Promise<void>;
};

export function RunsView({ runs = [], onTriggerRun, onCancelRun }: RunsViewProps) {
  const active = runs.filter((run) => run.status === "running");
  const completed = runs.filter((run) => run.status === "completed");
  const failed = runs.filter((run) => run.status === "failed" || run.status === "cancelled");

  return (
    <section className="workspace-panel">
      <header className="workspace-panel__header">
        <div>
          <p>Execution history</p>
          <h2>Runs</h2>
        </div>
      </header>

      <div className="runs-grid">
        <RunColumn title="Active" runs={active} action="Stop" icon={<Square size={14} />} color="blue" onAction={onCancelRun} actionTarget="run" />
        <RunColumn title="Completed" runs={completed} action="Retry" icon={<RotateCcw size={14} />} color="green" onAction={onTriggerRun} />
        <RunColumn title="Failed" runs={failed} action="Retry" icon={<RotateCcw size={14} />} color="red" onAction={onTriggerRun} />
      </div>
    </section>
  );
}

function RunColumn({
  title,
  runs,
  action,
  icon,
  color,
  onAction,
  actionTarget = "ticket",
}: {
  title: string;
  runs: RunRecord[];
  action: string;
  icon: React.ReactNode;
  color: string;
  onAction?: (id: string) => Promise<void>;
  actionTarget?: "ticket" | "run";
}) {
  return (
    <article className="run-column">
      <h3>{title} <span className="run-column__count">{runs.length}</span></h3>
      {runs.length === 0 && <p className="agent-list-placeholder">No {title.toLowerCase()} runs</p>}
      {runs.map((run) => (
        <div className="run-row" key={run.id}>
          <div>
            <strong>{run.ticket_id}</strong>
            <span>{run.agent_id ?? "auto"}</span>
            <code style={{ color: color === "blue" ? "#3b82f6" : color === "green" ? "#10b981" : "#ef4444" }}>{run.status}</code>
            <span className="run-row__attempt">Attempt #{run.attempt}</span>
          </div>
          {onAction && (
            <button
              className="text-command"
              type="button"
              onClick={() => onAction(actionTarget === "run" ? run.id : run.ticket_id)}
            >
              {icon}
              {action}
            </button>
          )}
          {!onAction && (
            <button className="text-command" type="button">
              {icon}
              {action}
            </button>
          )}
        </div>
      ))}
    </article>
  );
}
