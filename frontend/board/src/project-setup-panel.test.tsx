import { describe, it, expect, vi } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { ProjectSetupPanel } from "./ProjectSetupPanel";
import type { ProjectSetupStatus } from "./api";

vi.mock("./api", () => ({
  fetchAgents: vi.fn().mockResolvedValue([]),
}));

const defaultSetupStatus: ProjectSetupStatus = {
  has_context: false,
  has_agents_md: false,
  has_project_manager: false,
  skipped: false,
  complete: false,
};

const completeSetupStatus: ProjectSetupStatus = {
  has_context: true,
  has_agents_md: true,
  has_project_manager: true,
  skipped: false,
  complete: true,
};

const skippedSetupStatus: ProjectSetupStatus = {
  has_context: false,
  has_agents_md: false,
  has_project_manager: false,
  skipped: true,
  complete: false,
};

describe("ProjectSetupPanel", () => {
  it("renders guided conversation welcome message when not complete", async () => {
    render(<ProjectSetupPanel setupStatus={defaultSetupStatus} onSkip={vi.fn()} onSubmit={vi.fn()} />);
    await waitFor(() => {
      expect(screen.getByText(/Let's set up your project/)).toBeTruthy();
    });
  });

  it("shows the first question about the project goal", async () => {
    render(<ProjectSetupPanel setupStatus={defaultSetupStatus} onSkip={vi.fn()} onSubmit={vi.fn()} />);
    await waitFor(() => {
      expect(screen.getByText(/What are you building/)).toBeTruthy();
    });
  });

  it("shows project manager agent selector", async () => {
    render(<ProjectSetupPanel setupStatus={defaultSetupStatus} onSkip={vi.fn()} onSubmit={vi.fn()} />);
    await waitFor(() => {
      expect(screen.getByText(/Project manager agent/)).toBeTruthy();
    });
  });

  it("shows step indicator", async () => {
    render(<ProjectSetupPanel setupStatus={defaultSetupStatus} onSkip={vi.fn()} onSubmit={vi.fn()} />);
    await waitFor(() => {
      expect(screen.getByText("Step 1 of 4")).toBeTruthy();
    });
  });

  it("calls onSkip when skip button is clicked", async () => {
    const onSkip = vi.fn();
    render(<ProjectSetupPanel setupStatus={defaultSetupStatus} onSkip={onSkip} onSubmit={vi.fn()} />);
    await waitFor(() => {
      expect(screen.getByText("Skip")).toBeTruthy();
    });
    fireEvent.click(screen.getByText("Skip"));
    expect(onSkip).toHaveBeenCalled();
  });

  it("advances to next question when answer is submitted", async () => {
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<ProjectSetupPanel setupStatus={defaultSetupStatus} onSkip={vi.fn()} onSubmit={onSubmit} />);
    await waitFor(() => {
      expect(screen.getByText(/What are you building/)).toBeTruthy();
    });
    const goalInput = screen.getByPlaceholderText(/CLI tool that syncs/);
    fireEvent.change(goalInput, { target: { value: "Build a task app" } });
    const nextButton = screen.getByTitle("Next");
    fireEvent.click(nextButton);
    await waitFor(() => {
      expect(screen.getByText(/Who is this for/)).toBeTruthy();
    });
  });

  it("disables next button when input is empty", async () => {
    render(<ProjectSetupPanel setupStatus={defaultSetupStatus} onSkip={vi.fn()} onSubmit={vi.fn()} />);
    await waitFor(() => {
      expect(screen.getByTitle("Next")).toBeTruthy();
    });
    const nextButton = screen.getByTitle("Next");
    expect(nextButton.hasAttribute("disabled")).toBe(true);
  });

  it("calls onSubmit with all answers after completing all steps", async () => {
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<ProjectSetupPanel setupStatus={defaultSetupStatus} onSkip={vi.fn()} onSubmit={onSubmit} />);

    // Step 1: goal
    await waitFor(() => expect(screen.getByText(/What are you building/)).toBeTruthy());
    let input = screen.getByPlaceholderText(/CLI tool that syncs/);
    fireEvent.change(input, { target: { value: "Build a task app" } });
    fireEvent.click(screen.getByTitle("Next"));

    // Step 2: target audience
    await waitFor(() => expect(screen.getByText(/Who is this for/)).toBeTruthy());
    input = screen.getByPlaceholderText(/Solo developers/);
    fireEvent.change(input, { target: { value: "Solo devs" } });
    fireEvent.click(screen.getByTitle("Next"));

    // Step 3: tech stack
    await waitFor(() => expect(screen.getByText(/tech stack/)).toBeTruthy());
    input = screen.getByPlaceholderText(/Rust with Tokio/);
    fireEvent.change(input, { target: { value: "Rust + React" } });
    fireEvent.click(screen.getByTitle("Next"));

    // Step 4: constraints
    await waitFor(() => expect(screen.getByText(/constraints/)).toBeTruthy());
    input = screen.getByPlaceholderText(/No external API/);
    fireEvent.change(input, { target: { value: "Must be offline" } });
    fireEvent.click(screen.getByTitle("Next"));

    // Now at summary — final submit
    await waitFor(() => expect(screen.getByTitle("Set up project")).toBeTruthy());
    fireEvent.click(screen.getByTitle("Set up project"));

    expect(onSubmit).toHaveBeenCalledWith(
      expect.objectContaining({
        goal: "Build a task app",
        target_audience: "Solo devs",
        tech_stack: "Rust + React",
        constraints: "Must be offline",
      })
    );
  });

  it("shows completion state when setup is complete", () => {
    render(<ProjectSetupPanel setupStatus={completeSetupStatus} onSkip={vi.fn()} onSubmit={vi.fn()} />);
    expect(screen.getByText("Project setup complete")).toBeTruthy();
    expect(screen.getByText("Context files")).toBeTruthy();
    expect(screen.getByText("AGENTS.md")).toBeTruthy();
    expect(screen.getByText("Project manager agent")).toBeTruthy();
  });

  it("hides skip button when setup was already skipped", async () => {
    render(<ProjectSetupPanel setupStatus={skippedSetupStatus} onSkip={vi.fn()} onSubmit={vi.fn()} />);
    await waitFor(() => {
      expect(screen.getByText(/previously skipped/)).toBeTruthy();
    });
    expect(screen.queryByText("Skip")).toBeNull();
  });

  it("renders chat interface with null setup status", async () => {
    render(<ProjectSetupPanel setupStatus={null} onSkip={vi.fn()} onSubmit={vi.fn()} />);
    await waitFor(() => {
      expect(screen.getByText(/Let's set up your project/)).toBeTruthy();
    });
  });
});
