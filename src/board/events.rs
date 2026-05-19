use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

/// Live local-board event sent to browser subscribers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum BoardEvent {
    TicketMoved {
        ticket_id: String,
        state: String,
    },
    TicketCreated {
        ticket_id: String,
        title: String,
        state: String,
        labels: Vec<String>,
        priority: Option<i64>,
        assigned_agent: Option<String>,
        description: Option<String>,
    },
    TicketUpdated {
        ticket_id: String,
        title: String,
        state: String,
        labels: Vec<String>,
        priority: Option<i64>,
        assigned_agent: Option<String>,
        description: Option<String>,
    },
    RunUpdated {
        run_id: String,
        ticket_id: String,
        status: String,
        agent_id: Option<String>,
        attempt: Option<i64>,
    },
    RunCreated {
        run_id: String,
        ticket_id: String,
        agent_id: Option<String>,
        status: String,
        attempt: i64,
        needs_approval: bool,
    },
    TicketCommentCreated {
        comment_id: String,
        ticket_id: String,
        author: String,
        body: String,
        created_at: String,
    },
    LogUpdated {
        run_id: String,
        ticket_id: String,
        agent_id: String,
        log: String,
    },
    AgentUpdated {
        agent_id: String,
        enabled: bool,
    },
    AgentCreated {
        agent_id: String,
        name: String,
        runner: String,
        provider: String,
        model: Option<String>,
        enabled: bool,
    },
    TicketDeleted {
        ticket_id: String,
    },
    AgentDeleted {
        agent_id: String,
    },
}

impl BoardEvent {
    /// Stable event kind used by tests and SSE consumers.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::TicketMoved { .. } => "ticket_moved",
            Self::TicketCreated { .. } => "ticket_created",
            Self::TicketUpdated { .. } => "ticket_updated",
            Self::RunUpdated { .. } => "run_updated",
            Self::RunCreated { .. } => "run_created",
            Self::TicketCommentCreated { .. } => "ticket_comment_created",
            Self::LogUpdated { .. } => "log_updated",
            Self::AgentUpdated { .. } => "agent_updated",
            Self::AgentCreated { .. } => "agent_created",
            Self::TicketDeleted { .. } => "ticket_deleted",
            Self::AgentDeleted { .. } => "agent_deleted",
        }
    }
}

/// Broadcast hub for local board and run updates.
#[derive(Debug, Clone)]
pub struct BoardEventHub {
    sender: broadcast::Sender<BoardEvent>,
}

impl Default for BoardEventHub {
    fn default() -> Self {
        let (sender, _) = broadcast::channel(256);
        Self { sender }
    }
}

impl BoardEventHub {
    /// Publishes an event to all current subscribers.
    pub fn publish(&self, event: BoardEvent) {
        let _ = self.sender.send(event);
    }

    /// Subscribes to future board events.
    pub fn subscribe(&self) -> broadcast::Receiver<BoardEvent> {
        self.sender.subscribe()
    }
}
