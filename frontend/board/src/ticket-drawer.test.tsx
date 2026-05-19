import { render, screen, waitFor, fireEvent } from "@testing-library/react";
import { afterEach, beforeEach, vi } from "vitest";
import { TicketDrawer } from "./TicketDrawer";

beforeEach(() => {
  vi.stubGlobal(
    "fetch",
    vi.fn((url: string) => {
      if (url.endsWith("/comments")) {
        return Promise.resolve(new Response(JSON.stringify([
          {
            id: "comment-1",
            ticket_id: "local-1",
            author: "shell",
            body: "completed attempt #1\n\ncreated src/main.rs",
            created_at: "2024-01-01T00:01:00Z"
          }
        ]), { status: 200 }));
      }
      if (url.endsWith("/ask")) {
        return Promise.resolve(new Response(JSON.stringify({
          answer: "This ticket is about adding user authentication.",
          agent_id: "ollama",
          model: "llama3"
        }), { status: 200 }));
      }
      return Promise.resolve(new Response(JSON.stringify([]), { status: 200 }));
    })
  );
});

afterEach(() => {
  vi.unstubAllGlobals();
});

test("renders the full run log for a ticket", async () => {
  const longLog = `start-${"x".repeat(900)}-finish`;

  render(
    <TicketDrawer
      ticket={{
        id: "local-1",
        identifier: "LOCAL-1",
        title: "Investigate logs",
        state: "Todo",
        labels: []
      }}
      agents={[]}
      runs={[
        {
          id: "run-1",
          ticket_id: "local-1",
          status: "completed",
          attempt: 1,
          needs_approval: false,
          logs: longLog,
          created_at: "2024-01-01T00:00:00Z",
          updated_at: "2024-01-01T00:00:00Z"
        }
      ]}
      onClose={() => {}}
    />
  );

  expect(screen.getByText(longLog)).toBeTruthy();
  await waitFor(() => {
    expect(screen.queryByText("Loading...")).toBeNull();
  });
});

test("renders ticket comments written by agents", async () => {
  render(
    <TicketDrawer
      ticket={{
        id: "local-1",
        identifier: "LOCAL-1",
        title: "Investigate logs",
        state: "Todo",
        labels: []
      }}
      agents={[]}
      runs={[]}
      onClose={() => {}}
    />
  );

  await screen.findByText("Comments");
  expect(await screen.findByText("shell")).toBeTruthy();
  expect(await screen.findByText(/created src\/main\.rs/)).toBeTruthy();
});


test("shows Details, Ask, and Log tabs in the ticket drawer", () => {
  render(
    <TicketDrawer
      ticket={{
        id: "local-1",
        identifier: "LOCAL-1",
        title: "Test ticket",
        state: "Todo",
        labels: []
      }}
      agents={[]}
      runs={[]}
      onClose={() => {}}
    />
  );

  expect(screen.getByText("Details")).toBeTruthy();
  expect(screen.getByText("Ask")).toBeTruthy();
  expect(screen.getByText("Log")).toBeTruthy();
});

test("Log tab shows structured events for a run", async () => {
  render(
    <TicketDrawer
      ticket={{
        id: "local-1",
        identifier: "LOCAL-1",
        title: "Test ticket",
        state: "Todo",
        labels: []
      }}
      agents={[]}
      runs={[
        {
          id: "run-1",
          ticket_id: "local-1",
          status: "failed",
          attempt: 1,
          needs_approval: false,
          events: [
            { type: "session_started", session_id: "abc" },
            { type: "turn_started", turn: 1 },
            { type: "turn_failed", turn: 1, message: "timeout exceeded" },
          ],
          created_at: "2024-01-01T00:00:00Z",
          updated_at: "2024-01-01T00:00:00Z"
        }
      ]}
      onClose={() => {}}
    />
  );

  // Switch to Log tab
  fireEvent.click(screen.getByText("Log"));

  // Should see the run with its status in the log tab
  const failedElements = screen.getAllByText("failed");
  expect(failedElements.length).toBeGreaterThanOrEqual(1);

  // Expand the run to see events
  const runHeader = screen.getAllByRole("button").find(btn =>
    btn.textContent?.includes("failed") && btn.classList.contains("ticket-drawer__log-run-header")
  );
  expect(runHeader).toBeTruthy();
  fireEvent.click(runHeader!);

  expect(screen.getByText("Session started")).toBeTruthy();
  expect(screen.getByText("Turn 1 started")).toBeTruthy();
  expect(screen.getByText("Turn 1 failed")).toBeTruthy();
  expect(screen.getByText("timeout exceeded")).toBeTruthy();
});

test("Log tab shows empty state when no runs exist", async () => {
  render(
    <TicketDrawer
      ticket={{
        id: "local-1",
        identifier: "LOCAL-1",
        title: "Test ticket",
        state: "Todo",
        labels: []
      }}
      agents={[]}
      runs={[]}
      onClose={() => {}}
    />
  );

  fireEvent.click(screen.getByText("Log"));
  await waitFor(() => {
    expect(screen.queryByText("Loading...")).toBeNull();
  });
  expect(screen.getByText("No run logs yet")).toBeTruthy();
});


test("switching to Ask tab shows the Q&A chat interface", async () => {
  render(
    <TicketDrawer
      ticket={{
        id: "local-1",
        identifier: "LOCAL-1",
        title: "Test ticket",
        state: "Todo",
        labels: []
      }}
      agents={[]}
      runs={[]}
      onClose={() => {}}
    />
  );

  // Click the Ask tab
  fireEvent.click(screen.getByText("Ask"));

  // Should show the welcome message and input placeholder
  await screen.findByText(/Ask anything about this ticket/);
  expect(screen.getByPlaceholderText("Ask about this ticket...")).toBeTruthy();
});

test("Ask tab sends question and displays answer", async () => {
  render(
    <TicketDrawer
      ticket={{
        id: "local-1",
        identifier: "LOCAL-1",
        title: "Test ticket",
        state: "Todo",
        labels: []
      }}
      agents={[]}
      runs={[]}
      onClose={() => {}}
    />
  );

  fireEvent.click(screen.getByText("Ask"));
  await screen.findByText(/Ask anything about this ticket/);

  // Type a question and press Enter
  const input = screen.getByPlaceholderText("Ask about this ticket...");
  fireEvent.change(input, { target: { value: "What is this ticket about?" } });
  fireEvent.keyDown(input, { key: "Enter" });

  // Should show the user's question
  await screen.findByText("What is this ticket about?");

  // Should show the assistant's answer
  await screen.findByText("This ticket is about adding user authentication.");
});
