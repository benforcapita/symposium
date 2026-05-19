import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { BoardView } from "./BoardView";

test("renders kanban columns and ticket cards", () => {
  render(
    <BoardView
      board={{
        states: [
          { name: "Todo", position: 0, is_active: true, is_terminal: false },
          { name: "Done", position: 1, is_active: false, is_terminal: true }
        ],
        tickets: [
          {
            id: "local-1",
            identifier: "LOCAL-1",
            title: "Build board",
            state: "Todo",
            labels: []
          }
        ]
      }}
      agents={[]}
      runs={[]}
      onCreateTicket={async () => {}}
      onMoveTicket={async () => {}}
    />
  );

  expect(screen.getByRole("heading", { name: "Todo" })).toBeTruthy();
  expect(screen.getByText("LOCAL-1")).toBeTruthy();
  expect(screen.getByText("Build board")).toBeTruthy();
});

test("opens the create issue chat modal", async () => {
  render(
    <BoardView
      board={{
        states: [{ name: "Todo", position: 0, is_active: true, is_terminal: false }],
        tickets: []
      }}
      agents={[]}
      runs={[]}
      onCreateTicket={async () => {}}
      onMoveTicket={async () => {}}
    />
  );

  // Click the create issue button
  fireEvent.click(screen.getByRole("button", { name: /Create issue/ }));

  // The modal should open with a chat-style interface
  await screen.findByText(/What should this issue be called/);
  expect(screen.getByPlaceholderText("e.g. Add user authentication flow")).toBeTruthy();
});

test("chat modal advances through steps", async () => {
  render(
    <BoardView
      board={{
        states: [{ name: "Todo", position: 0, is_active: true, is_terminal: false }],
        tickets: []
      }}
      agents={[]}
      runs={[]}
      onCreateTicket={async () => {}}
      onMoveTicket={async () => {}}
    />
  );

  // Open modal
  fireEvent.click(screen.getByRole("button", { name: /Create issue/ }));
  await screen.findByText(/What should this issue be called/);

  // Type a title and press Enter
  const titleInput = screen.getByPlaceholderText("e.g. Add user authentication flow");
  fireEvent.change(titleInput, { target: { value: "My new ticket" } });
  fireEvent.keyDown(titleInput, { key: "Enter" });

  // Should advance to the description step
  await screen.findByText(/Describe what this issue should accomplish/);
});

test("shows running status badge on ticket card", () => {
  render(
    <BoardView
      board={{
        states: [{ name: "Todo", position: 0, is_active: true, is_terminal: false }],
        tickets: [{ id: "t1", identifier: "LOCAL-1", title: "Work", state: "Todo", labels: [] }]
      }}
      agents={[]}
      runs={[{ id: "r1", ticket_id: "t1", status: "running", attempt: 1, needs_approval: false, created_at: "", updated_at: "" }]}
      onCreateTicket={async () => {}}
      onMoveTicket={async () => {}}
    />
  );

  expect(screen.getByText("Running")).toBeTruthy();
});
