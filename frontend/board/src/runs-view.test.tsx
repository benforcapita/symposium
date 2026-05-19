import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { RunsView } from "./RunsView";

test("renders active and completed runs", async () => {
  render(
<RunsView runs={[
    { id: "r1", ticket_id: "LOCAL-1", status: "running", attempt: 1, needs_approval: false, created_at: "2024-01-01", updated_at: "2024-01-01" },
    { id: "r2", ticket_id: "LOCAL-2", status: "completed", attempt: 1, needs_approval: false, created_at: "2024-01-01", updated_at: "2024-01-01" },
  ]} />);

  expect(screen.getByText("Runs")).toBeTruthy();
  expect(screen.getByText("Active")).toBeTruthy();
  expect(screen.getByText("Completed")).toBeTruthy();
  expect(screen.getByText("LOCAL-1")).toBeTruthy();
  expect(screen.getByText("LOCAL-2")).toBeTruthy();
});

test("centers run count badge content", () => {
  const styles = readFileSync(join(__dirname, "styles.css"), "utf8");
  const countRule = styles.match(/\.run-column__count\s*\{[^}]+\}/)?.[0] ?? "";

  expect(countRule).toContain("align-items: center");
  expect(countRule).toContain("justify-content: center");
});

test("stops active runs with the run id", async () => {
  const cancelled: string[] = [];
  render(
    <RunsView
      runs={[
        { id: "run-1", ticket_id: "LOCAL-1", status: "running", attempt: 1, needs_approval: false, created_at: "2024-01-01", updated_at: "2024-01-01" },
      ]}
      onCancelRun={async (runId) => {
        cancelled.push(runId);
      }}
    />
  );

  fireEvent.click(screen.getByRole("button", { name: /stop/i }));

  await waitFor(() => {
    expect(cancelled).toEqual(["run-1"]);
  });
});

test("retries completed runs with the ticket id", async () => {
  const retried: string[] = [];
  render(
    <RunsView
      runs={[
        { id: "run-2", ticket_id: "LOCAL-2", status: "completed", attempt: 1, needs_approval: false, created_at: "2024-01-01", updated_at: "2024-01-01" },
      ]}
      onTriggerRun={async (ticketId) => {
        retried.push(ticketId);
      }}
    />
  );

  fireEvent.click(screen.getByRole("button", { name: /retry/i }));

  await waitFor(() => {
    expect(retried).toEqual(["LOCAL-2"]);
  });
});
