import { useState, useEffect, useRef, useCallback } from "react";
import { Plus, X, MessageSquare, User, ArrowRight, CheckCircle2 } from "lucide-react";
import type { CreateTicketInput, AgentConfigRecord } from "./api";

type ChatMessage = {
  id: string;
  role: "system" | "user" | "assistant";
  content: string;
};

/** Guided chat steps for creating a ticket. */
const CHAT_STEPS = [
  {
    key: "title",
    question: "What should this issue be called? Give it a clear, concise title.",
    placeholder: "e.g. Add user authentication flow",
  },
  {
    key: "description",
    question: "Describe what this issue should accomplish. What is the expected outcome?",
    placeholder: "e.g. Users should be able to sign in with email and password...",
  },
  {
    key: "labels",
    question: "Any labels to categorize this issue? (comma-separated, or skip to leave blank)",
    placeholder: "e.g. feature, frontend",
  },
  {
    key: "priority",
    question: "What priority level? Enter a number (0 = lowest), or skip to keep default.",
    placeholder: "e.g. 1",
  },
] as const;

type ChatStepKey = (typeof CHAT_STEPS)[number]["key"];
type ChatAnswers = Partial<Record<ChatStepKey, string>>;

function buildCreateInput(answers: ChatAnswers, state: string, assignedAgent: string): CreateTicketInput {
  const parsedPriority = answers.priority?.trim()
    ? parseInt(answers.priority.trim(), 10)
    : undefined;
  const parsedLabels = answers.labels
    ? answers.labels
        .split(",")
        .map((l) => l.trim())
        .filter(Boolean)
    : undefined;

  return {
    title: answers.title?.trim() ?? "",
    state,
    description: answers.description?.trim() || undefined,
    labels: parsedLabels,
    priority: Number.isFinite(parsedPriority) ? parsedPriority : undefined,
    assigned_agent: assignedAgent || undefined,
  };
}

export type CreateTicketModalProps = {
  states: string[];
  defaultState: string;
  agents: AgentConfigRecord[];
  onCreate: (ticket: CreateTicketInput) => Promise<void>;
};

export function CreateTicketModal({ states, defaultState, agents, onCreate }: CreateTicketModalProps) {
  const [open, setOpen] = useState(false);
  const [chatState, setChatState] = useState<"chatting" | "summary" | "submitting" | "error">("chatting");
  const [chatMessages, setChatMessages] = useState<ChatMessage[]>([]);
  const [chatInput, setChatInput] = useState("");
  const [chatStepIndex, setChatStepIndex] = useState(0);
  const [chatAnswers, setChatAnswers] = useState<ChatAnswers>({});
  const [selectedState, setSelectedState] = useState(defaultState);
  const [selectedAgent, setSelectedAgent] = useState("");
  const [error, setError] = useState<string | null>(null);
  const chatEndRef = useRef<HTMLDivElement>(null);
  const chatInputRef = useRef<HTMLTextAreaElement>(null);
  const chatInitedRef = useRef(false);

  const allStepsDone = chatStepIndex >= CHAT_STEPS.length;
  const currentPlaceholder = allStepsDone
    ? "Press Enter or click the check to create this issue"
    : CHAT_STEPS[chatStepIndex]?.placeholder ?? "Press Enter to skip";

  function resetChat() {
    setChatMessages([]);
    setChatInput("");
    setChatStepIndex(0);
    setChatAnswers({});
    setSelectedState(defaultState);
    setSelectedAgent("");
    setChatState("chatting");
    setError(null);
    chatInitedRef.current = false;
  }

  function handleOpen() {
    resetChat();
    setOpen(true);
  }

  function handleClose() {
    setOpen(false);
  }

  const scrollToBottom = useCallback(() => {
    if (chatEndRef.current) {
      chatEndRef.current.scrollIntoView({ behavior: "smooth" });
    }
  }, []);

  useEffect(() => {
    scrollToBottom();
  }, [chatMessages, chatState, scrollToBottom]);

  useEffect(() => {
    if (open && !chatInitedRef.current) {
      chatInitedRef.current = true;
      setChatMessages([
        { id: "welcome", role: "system", content: "Let\u2019s create a new issue. I\u2019ll walk you through each field \u2014 press Enter or the arrow to advance, or skip any step." },
        { id: `q-${CHAT_STEPS[0].key}`, role: "assistant", content: CHAT_STEPS[0].question },
      ]);
      setChatStepIndex(0);
    }
  }, [open]);

  useEffect(() => {
    if (open && chatState === "chatting" && !allStepsDone && chatInputRef.current) {
      chatInputRef.current.focus();
    }
  }, [open, chatState, chatStepIndex, allStepsDone]);

  function handleChatSubmit() {
    if (chatState === "summary" || chatState === "submitting") return;

    if (chatState === "error") {
      setChatState("chatting");
      setError(null);
      return;
    }

    if (allStepsDone) {
      const summaryLines: string[] = [];
      if (chatAnswers.title?.trim()) summaryLines.push(`Title: ${chatAnswers.title.trim()}`);
      if (chatAnswers.description?.trim()) summaryLines.push(`Description: ${chatAnswers.description.trim()}`);
      if (chatAnswers.labels?.trim()) summaryLines.push(`Labels: ${chatAnswers.labels.trim()}`);
      if (chatAnswers.priority?.trim()) {
        const p = parseInt(chatAnswers.priority.trim(), 10);
        if (Number.isFinite(p)) summaryLines.push(`Priority: ${p}`);
      }
      summaryLines.push(`State: ${selectedState}`);
      if (selectedAgent) {
        const agent = agents.find((a) => a.id === selectedAgent);
        summaryLines.push(`Agent: ${agent ? agent.name : selectedAgent}`);
      }

      setChatMessages((prev) => [
        ...prev,
        { id: "user-final", role: "user", content: "Looks good \u2014 create it" },
        { id: "summary", role: "assistant", content: `Here\u2019s what I\u2019ll create:\n\n${summaryLines.join("\n")}` },
      ]);
      setChatState("summary");
      return;
    }

    const value = chatInput.trim();
    const step = CHAT_STEPS[chatStepIndex];

    const newMessages: ChatMessage[] = [];
    if (value) {
      newMessages.push({ id: `user-${step.key}-${Date.now()}`, role: "user", content: value });
    } else {
      newMessages.push({ id: `user-${step.key}-skip-${Date.now()}`, role: "user", content: "(skipped)" });
    }

    setChatAnswers((prev) => ({ ...prev, [step.key]: value }));

    const nextIndex = chatStepIndex + 1;
    if (nextIndex < CHAT_STEPS.length) {
      newMessages.push({
        id: `q-${CHAT_STEPS[nextIndex].key}`,
        role: "assistant",
        content: CHAT_STEPS[nextIndex].question,
      });
      setChatStepIndex(nextIndex);
    } else {
      newMessages.push({
        id: "all-done",
        role: "assistant",
        content: "All fields collected! Press Enter or click the checkmark to create this issue.",
      });
      setChatStepIndex(nextIndex);
    }

    setChatMessages((prev) => [...prev, ...newMessages]);
    setChatInput("");
  }

  function handleChatKeyDown(e: React.KeyboardEvent) {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      if (chatState === "summary") {
        handleConfirmCreate();
      } else {
        handleChatSubmit();
      }
    }
  }

  async function handleConfirmCreate() {
    if (chatState !== "summary") return;
    setChatState("submitting");
    try {
      const input = buildCreateInput(chatAnswers, selectedState, selectedAgent);
      await onCreate(input);
      setOpen(false);
    } catch (err) {
      setChatState("error");
      setError(err instanceof Error ? err.message : "Failed to create issue");
      setChatMessages((prev) => [
        ...prev,
        { id: `error-${Date.now()}`, role: "assistant", content: `Something went wrong: ${err instanceof Error ? err.message : "Failed to create issue"}. Press Enter to try again.` },
      ]);
    }
  }

  if (!open) {
    return (
      <button className="text-command text-command--dark" type="button" onClick={handleOpen}>
        <Plus size={15} />
        Create issue
      </button>
    );
  }

  const showSidebar = chatState === "chatting" && !allStepsDone;
  const stepKeys = CHAT_STEPS.map((s) => s.key as ChatStepKey);

  return (
    <div className="modal-overlay" onClick={handleClose} role="dialog" aria-modal="true">
      <div className="modal-dialog create-ticket-modal" onClick={(e) => e.stopPropagation()}>
        <header className="modal-header">
          <h2><MessageSquare size={16} /> Create issue</h2>
          <button className="modal-close" type="button" onClick={handleClose} aria-label="Close">
            <X size={16} />
          </button>
        </header>
        <div className="create-ticket-modal__body">
          <div className="create-ticket-modal__chat">
            <div className="create-ticket-modal__messages">
              {chatMessages.map((msg) => (
                <div key={msg.id} className={`create-ticket-modal__msg create-ticket-modal__msg--${msg.role}`}>
                  <span className="create-ticket-modal__msg-icon">
                    {msg.role === "user" ? <User size={14} /> : <MessageSquare size={14} />}
                  </span>
                  <div className="create-ticket-modal__msg-bubble">
                    {msg.content}
                  </div>
                </div>
              ))}
              {chatState === "submitting" && (
                <div className="create-ticket-modal__msg create-ticket-modal__msg--assistant">
                  <span className="create-ticket-modal__msg-icon"><MessageSquare size={14} /></span>
                  <div className="create-ticket-modal__msg-bubble create-ticket-modal__typing">
                    Creating issue...
                  </div>
                </div>
              )}
              <div ref={chatEndRef} />
            </div>
            <div className="create-ticket-modal__input-bar">
              <textarea
                ref={chatInputRef}
                className="create-ticket-modal__chat-input"
                value={chatInput}
                onChange={(e) => setChatInput(e.target.value)}
                onKeyDown={handleChatKeyDown}
                placeholder={currentPlaceholder}
                disabled={chatState === "submitting"}
                rows={1}
              />
              <button
                className="create-ticket-modal__send"
                type="button"
                onClick={chatState === "summary" ? handleConfirmCreate : handleChatSubmit}
                disabled={chatState === "submitting"}
                title={chatState === "summary" ? "Create issue" : allStepsDone ? "Create issue" : "Next"}
              >
                {chatState === "summary" || allStepsDone ? <CheckCircle2 size={16} /> : <ArrowRight size={16} />}
              </button>
            </div>
          </div>
          {showSidebar && (
            <aside className="create-ticket-modal__sidebar">
              <label className="create-ticket-modal__field-label">
                State
              </label>
              <select
                className="create-ticket-modal__select"
                value={selectedState}
                onChange={(e) => setSelectedState(e.target.value)}
              >
                {states.map((s) => (
                  <option key={s}>{s}</option>
                ))}
              </select>
              {agents.length > 0 && (
                <>
                  <label className="create-ticket-modal__field-label">
                    Assigned agent
                  </label>
                  <select
                    className="create-ticket-modal__select"
                    value={selectedAgent}
                    onChange={(e) => setSelectedAgent(e.target.value)}
                  >
                    <option value="">Auto-assign</option>
                    {agents.map((agent) => (
                      <option key={agent.id} value={agent.id}>
                        {agent.name}
                      </option>
                    ))}
                  </select>
                </>
              )}
              <div className="create-ticket-modal__progress">
                <span className="create-ticket-modal__step-label">
                  Step {chatStepIndex + 1} of {CHAT_STEPS.length}
                </span>
                <div className="create-ticket-modal__step-dots">
                  {stepKeys.map((key, i) => (
                    <span
                      key={key}
                      className={`create-ticket-modal__step-dot ${
                        chatAnswers[key]?.trim()
                          ? "create-ticket-modal__step-dot--done"
                          : i === chatStepIndex
                            ? "create-ticket-modal__step-dot--current"
                            : ""
                      }`}
                    />
                  ))}
                </div>
              </div>
            </aside>
          )}
        </div>
        {error && chatState !== "error" && (
          <p className="modal-error">{error}</p>
        )}
      </div>
    </div>
  );
}

export { CHAT_STEPS };
