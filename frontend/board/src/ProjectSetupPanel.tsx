import { useState, useEffect, useRef, useCallback } from "react";
import { CheckCircle, FolderCheck, SkipForward, Settings, User, ArrowRight } from "lucide-react";
import type { AgentConfigRecord, ProjectSetupInput, ProjectSetupStatus } from "./api";
import { fetchAgents } from "./api";

type ChatMessage = {
  id: string;
  role: "system" | "user" | "assistant";
  content: string;
};

type ProjectSetupPanelProps = {
  setupStatus: ProjectSetupStatus | null;
  onSkip: () => void;
  onSubmit: (input: ProjectSetupInput) => Promise<void>;
};

/** Guided question steps for the setup conversation. */
const SETUP_STEPS = [
  {
    key: "goal",
    question: "What are you building? Describe the project in a sentence or two.",
    placeholder: "e.g. A CLI tool that syncs Linear issues to local git branches",
  },
  {
    key: "target_audience",
    question: "Who is this for? Describe the target audience or primary users.",
    placeholder: "e.g. Solo developers and small teams using Linear for issue tracking",
  },
  {
    key: "tech_stack",
    question: "What tech stack or frameworks do you plan to use?",
    placeholder: "e.g. Rust with Tokio, SQLite, React for the dashboard",
  },
  {
    key: "constraints",
    question: "Any constraints or preferences to keep in mind?",
    placeholder: "e.g. No external API calls, must run offline, TypeScript only",
  },
] as const;

type StepKey = (typeof SETUP_STEPS)[number]["key"];
type StepAnswers = Record<StepKey, string>;

const STEP_INDEX: Record<StepKey, number> = Object.fromEntries(
  SETUP_STEPS.map((s, i) => [s.key, i])
) as Record<StepKey, number>;

export function ProjectSetupPanel({ setupStatus, onSkip, onSubmit }: ProjectSetupPanelProps) {
  const [agents, setAgents] = useState<AgentConfigRecord[]>([]);
  const [selectedAgent, setSelectedAgent] = useState<string>("");
  const [projectName, setProjectName] = useState("");
  const [currentInput, setCurrentInput] = useState("");
  const [answers, setAnswers] = useState<StepAnswers>({
    goal: "",
    target_audience: "",
    tech_stack: "",
    constraints: "",
  });
  const [stepIndex, setStepIndex] = useState(0);
  const [submitting, setSubmitting] = useState(false);
  const [submitted, setSubmitted] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const chatEndRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const welcomeAdded = useRef(false);

  const isComplete = setupStatus?.complete === true;
  const isSkipped = setupStatus?.skipped === true;
  const allStepsDone = stepIndex >= SETUP_STEPS.length;

  useEffect(() => {
    fetchAgents()
      .then(setAgents)
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (!isComplete && !welcomeAdded.current) {
      welcomeAdded.current = true;
      const welcomeText = isSkipped
        ? "Setup was previously skipped. Let's set up your project context. I'll ask a few questions to make sure the context files are tailored to your project."
        : "Let's set up your project. I'll ask a few questions so the context files match what you're building. Hit Enter or the arrow to send each answer.";
      setMessages([
        { id: "welcome", role: "system", content: welcomeText },
        { id: "q-goal", role: "assistant", content: SETUP_STEPS[0].question },
      ]);
      setStepIndex(0);
    }
  }, [isComplete, isSkipped]);

  const scrollToBottom = useCallback(() => {
    if (chatEndRef.current && chatEndRef.current.scrollIntoView) {
      chatEndRef.current.scrollIntoView({ behavior: "smooth" });
    }
  }, []);

  useEffect(() => {
    scrollToBottom();
  }, [messages, scrollToBottom]);

  useEffect(() => {
    if (!submitting && !allStepsDone && !submitted) {
      if (inputRef.current) {
        inputRef.current.focus();
      }
    }
  }, [submitting, stepIndex, allStepsDone, submitted]);

  function handleStepSubmit(e?: React.FormEvent) {
    e?.preventDefault();
    const value = currentInput.trim();
    if (!value && !allStepsDone) return;

    const newMessages: ChatMessage[] = [];

    if (!allStepsDone) {
      const step = SETUP_STEPS[stepIndex];
      // Record user answer
      newMessages.push({
        id: `user-${step.key}-${Date.now()}`,
        role: "user",
        content: value,
      });

      const nextIndex = stepIndex + 1;
      setAnswers((prev) => ({ ...prev, [step.key]: value }));

      if (nextIndex < SETUP_STEPS.length) {
        // Ask next question
        newMessages.push({
          id: `q-${SETUP_STEPS[nextIndex].key}`,
          role: "assistant",
          content: SETUP_STEPS[nextIndex].question,
        });
        setStepIndex(nextIndex);
      } else {
        // All questions answered — show summary
        const updatedAnswers = { ...answers, [step.key]: value };
        const summary = buildSummary(updatedAnswers, projectName);
        newMessages.push({
          id: "summary",
          role: "assistant",
          content: summary + "\n\nLooks good? Hit the send button to set up the project.",
        });
        setStepIndex(nextIndex);
      }

      setCurrentInput("");
    } else {
      // Final submit after summary
      doSubmit();
    }

    setMessages((prev) => [...prev, ...newMessages]);
  }

  function buildSummary(ans: StepAnswers, name: string): string {
    const lines = ["Here's what I've got:"];
    lines.push(`- **Goal:** ${ans.goal}`);
    if (ans.target_audience) lines.push(`- **Target audience:** ${ans.target_audience}`);
    if (ans.tech_stack) lines.push(`- **Tech stack:** ${ans.tech_stack}`);
    if (ans.constraints) lines.push(`- **Constraints:** ${ans.constraints}`);
    if (name) lines.push(`- **Project name:** ${name}`);
    return lines.join("\n");
  }

  async function doSubmit() {
    setSubmitting(true);
    setError(null);

    try {
      await onSubmit({
        goal: answers.goal,
        project_name: projectName.trim() || undefined,
        target_audience: answers.target_audience.trim() || undefined,
        tech_stack: answers.tech_stack.trim() || undefined,
        constraints: answers.constraints.trim() || undefined,
        project_manager_id: selectedAgent || undefined,
      });

      setSubmitted(true);
      const agentLabel = selectedAgent
        ? agents.find((a) => a.id === selectedAgent)?.name ?? selectedAgent
        : "Project Manager";

      setMessages((prev) => [
        ...prev,
        {
          id: `done-${Date.now()}`,
          role: "assistant",
          content: [
            "Done! Created:",
            "- context/ directory with project-overview, architecture, code-standards, ai-workflow-rules, ui-context, and progress-tracker (starter templates)",
            "- AGENTS.md with instructions for AI agents",
            `- ${agentLabel} configured as your project manager`,
            '- A "Fill in project context files" ticket assigned to your project manager',
            "",
            "The context files start as templates. When you run the project manager on that ticket, it will read the codebase and fill in each file with meaningful content based on your answers.",
          ].join("\n"),
        },
      ]);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Setup failed");
      setMessages((prev) => [
        ...prev,
        {
          id: `error-${Date.now()}`,
          role: "assistant",
          content: "Something went wrong during setup. You can try again.",
        },
      ]);
    } finally {
      setSubmitting(false);
    }
  }

  function handleKeyDown(e: React.KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      handleStepSubmit();
    }
  }

  const currentPlaceholder = allStepsDone
    ? "Press send to set up the project..."
    : SETUP_STEPS[stepIndex]?.placeholder ?? "";

  const canSend = allStepsDone || currentInput.trim().length > 0;

  if (isComplete) {
    return (
      <div className="project-setup-panel">
        <div className="project-setup-panel__complete">
          <CheckCircle size={32} />
          <h2>Project setup complete</h2>
          <p>
            Your project is ready. Head to the Board tab to create tickets and start working.
          </p>
          <div className="project-setup-panel__checklist">
            <span className={setupStatus.has_context ? "checklist-item checklist-item--done" : "checklist-item"}>
              {setupStatus.has_context ? <CheckCircle size={14} /> : <span className="checklist-dot" />}
              Context files
            </span>
            <span className={setupStatus.has_agents_md ? "checklist-item checklist-item--done" : "checklist-item"}>
              {setupStatus.has_agents_md ? <CheckCircle size={14} /> : <span className="checklist-dot" />}
              AGENTS.md
            </span>
            <span className={setupStatus.has_project_manager ? "checklist-item checklist-item--done" : "checklist-item"}>
              {setupStatus.has_project_manager ? <CheckCircle size={14} /> : <span className="checklist-dot" />}
              Project manager agent
            </span>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="project-setup-panel">
      <div className="project-setup-panel__chat">
        <div className="project-setup-panel__messages">
          {messages.map((msg) => (
            <div key={msg.id} className={`project-setup-panel__message project-setup-panel__message--${msg.role}`}>
              <span className="project-setup-panel__message-icon">
                {msg.role === "user" ? <User size={16} /> : <Settings size={16} />}
              </span>
              <div className="project-setup-panel__message-body">
                {msg.content}
              </div>
            </div>
          ))}
          {submitting && (
            <div className="project-setup-panel__message project-setup-panel__message--assistant">
              <span className="project-setup-panel__message-icon"><Settings size={16} /></span>
              <div className="project-setup-panel__message-body project-setup-panel__typing">
                Setting up project...
              </div>
            </div>
          )}
          <div ref={chatEndRef} />
        </div>

        <div className="project-setup-panel__sidebar">
          <label className="project-setup-panel__field-label">
            Project manager agent
          </label>
          <select
            className="project-setup-panel__select"
            value={selectedAgent}
            onChange={(e) => setSelectedAgent(e.target.value)}
            disabled={submitting || submitted}
          >
            <option value="">Create new (codex_app)</option>
            {agents.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name} ({a.runner})
              </option>
            ))}
          </select>
          <p className="project-setup-panel__hint">
            Choose an existing agent from the Agents tab to coordinate your project, or create a
            new default one. The project manager reads your context files, creates tickets from
            goals, and keeps progress tracking up to date.
          </p>

          <label className="project-setup-panel__field-label">
            Project name <span className="project-setup-panel__optional">(optional)</span>
          </label>
          <input
            className="project-setup-panel__input"
            type="text"
            value={projectName}
            onChange={(e) => setProjectName(e.target.value)}
            placeholder="Defaults to the folder name"
            disabled={submitting || submitted}
          />

          {!allStepsDone && (
            <div className="project-setup-panel__step-indicator">
              <span className="project-setup-panel__step-label">
                Step {stepIndex + 1} of {SETUP_STEPS.length}
              </span>
              <div className="project-setup-panel__step-dots">
                {SETUP_STEPS.map((_, i) => (
                  <span
                    key={i}
                    className={`project-setup-panel__step-dot ${
                      i < stepIndex
                        ? "project-setup-panel__step-dot--done"
                        : i === stepIndex
                          ? "project-setup-panel__step-dot--current"
                          : ""
                    }`}
                  />
                ))}
              </div>
            </div>
          )}
        </div>

        <div className="project-setup-panel__input-bar">
          <textarea
            ref={inputRef}
            className="project-setup-panel__chat-input"
            value={currentInput}
            onChange={(e) => setCurrentInput(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder={currentPlaceholder}
            disabled={submitting || submitted}
            rows={1}
          />
          <button
            className="project-setup-panel__send-button"
            type="button"
            onClick={() => handleStepSubmit()}
            disabled={submitting || submitted || !canSend}
            title={allStepsDone ? "Set up project" : "Next"}
          >
            {allStepsDone ? <FolderCheck size={16} /> : <ArrowRight size={16} />}
          </button>
          {!isSkipped && !submitted && (
            <button type="button" className="text-command" onClick={onSkip} disabled={submitting}>
              <SkipForward size={14} /> Skip
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
