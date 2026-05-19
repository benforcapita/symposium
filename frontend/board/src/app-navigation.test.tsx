import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { App } from "./App";

class MockEventSource {
  onopen: (() => void) | null = null;
  onerror: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  close() {}
}

beforeAll(() => {
  (globalThis as any).EventSource = MockEventSource;
});

test("navigates from board to agents", async () => {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url) => {
      const path = String(url);
      if (path.includes("/api/board")) {
        return new Response(JSON.stringify({ states: [], tickets: [] }), { status: 200 });
      }
      if (path.includes("/api/agents")) {
        return new Response(JSON.stringify([]), { status: 200 });
      }
      if (path.includes("/api/runs")) {
        return new Response(JSON.stringify([]), { status: 200 });
      }
      if (path.includes("/api/status")) {
        return new Response(JSON.stringify({ online: true, enabled_agents: 0, total_tickets: 0, active_runs: [] }), { status: 200 });
      }
      return new Response(JSON.stringify({}), { status: 200 });
    })
  );

  render(<App />);
  fireEvent.click(screen.getByRole("button", { name: "Agents" }));

  expect(await screen.findByText("New agent")).toBeTruthy();
});

test("toggles dark mode", async () => {
  vi.stubGlobal(
    "fetch",
    vi.fn(async (url) => {
      const path = String(url);
      if (path.includes("/api/board")) {
        return new Response(JSON.stringify({ states: [], tickets: [] }), { status: 200 });
      }
      if (path.includes("/api/agents")) {
        return new Response(JSON.stringify([]), { status: 200 });
      }
      if (path.includes("/api/runs")) {
        return new Response(JSON.stringify([]), { status: 200 });
      }
      if (path.includes("/api/status")) {
        return new Response(JSON.stringify({ online: true, enabled_agents: 0, total_tickets: 0, active_runs: [] }), { status: 200 });
      }
      return new Response(JSON.stringify({}), { status: 200 });
    })
  );

  render(<App />);
  fireEvent.click(screen.getByRole("button", { name: "Dark mode" }));

  await waitFor(() => {
    expect(document.querySelector(".app-shell")?.className).toContain("theme-dark");
  });
});
