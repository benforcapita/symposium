use std::{collections::HashMap, path::Path, sync::Mutex};

use async_trait::async_trait;

use crate::{
    board::{
        db::{BoardDatabase, BoardDbError},
        events::{BoardEvent, BoardEventHub},
        models::LocalTicket,
    },
    domain::{BlockerRef, Issue},
    tracker::{IssueTracker, TrackerError},
};

/// Issue tracker adapter that reads dispatch candidates from the local board database.
pub struct LocalBoardTracker {
    db: Mutex<BoardDatabase>,
    events: Option<BoardEventHub>,
}

impl LocalBoardTracker {
    /// Opens a local board tracker over an existing SQLite database.
    pub fn open(path: &Path) -> Result<Self, BoardDbError> {
        Self::open_with_events(path, None)
    }

    /// Opens a local board tracker with an optional event hub for broadcasting state changes.
    pub fn open_with_events(
        path: &Path,
        events: Option<BoardEventHub>,
    ) -> Result<Self, BoardDbError> {
        Ok(Self {
            db: Mutex::new(BoardDatabase::open_existing(path)?),
            events,
        })
    }
}

#[async_trait]
impl IssueTracker for LocalBoardTracker {
    async fn fetch_candidate_issues(&self) -> Result<Vec<Issue>, TrackerError> {
        let (active_states, tickets) =
            self.with_db(|db| Ok::<_, BoardDbError>((db.active_state_names()?, db.tickets()?)))?;
        let ticket_lookup = ticket_lookup(&tickets);

        Ok(tickets
            .into_iter()
            .filter(|ticket| active_states.contains(&ticket.state.to_lowercase()))
            .map(|ticket| ticket_to_issue(ticket, &ticket_lookup))
            .collect())
    }

    async fn fetch_issues_by_states(&self, states: &[&str]) -> Result<Vec<Issue>, TrackerError> {
        if states.is_empty() {
            return Ok(Vec::new());
        }

        let wanted: Vec<String> = states.iter().map(|state| state.to_lowercase()).collect();
        let tickets = self.with_db(BoardDatabase::tickets)?;
        let ticket_lookup = ticket_lookup(&tickets);

        Ok(tickets
            .into_iter()
            .filter(|ticket| wanted.contains(&ticket.state.to_lowercase()))
            .map(|ticket| ticket_to_issue(ticket, &ticket_lookup))
            .collect())
    }

    async fn fetch_issue_states_by_ids(
        &self,
        ids: &[&str],
    ) -> Result<HashMap<String, String>, TrackerError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }

        let tickets = self.with_db(BoardDatabase::tickets)?;

        Ok(tickets
            .into_iter()
            .filter(|ticket| ids.contains(&ticket.id.as_str()))
            .map(|ticket| (ticket.id, ticket.state))
            .collect())
    }

    async fn update_issue_state(&self, id: &str, state: &str) -> Result<(), TrackerError> {
        let ticket = self.with_db(|db| {
            let mut ticket = db
                .tickets()?
                .into_iter()
                .find(|t| t.id == id)
                .ok_or_else(|| BoardDbError::from(rusqlite::Error::QueryReturnedNoRows))?;
            ticket.state = state.to_string();
            ticket.updated_at = chrono::Utc::now();
            db.upsert_ticket(&ticket)?;
            Ok(ticket)
        })?;
        if let Some(ref events) = self.events {
            events.publish(BoardEvent::TicketMoved {
                ticket_id: ticket.id,
                state: ticket.state,
            });
        }
        Ok(())
    }
}

impl LocalBoardTracker {
    fn with_db<T>(
        &self,
        read: impl FnOnce(&BoardDatabase) -> Result<T, BoardDbError>,
    ) -> Result<T, TrackerError> {
        let db = self.db.lock().map_err(|_| {
            TrackerError::GraphQL("local_board_error database_lock_poisoned".to_string())
        })?;

        read(&db).map_err(to_tracker_error)
    }
}

fn ticket_to_issue(ticket: LocalTicket, ticket_lookup: &HashMap<String, LocalTicket>) -> Issue {
    let blocked_by = ticket
        .blocked_by
        .iter()
        .map(|blocker_id| {
            ticket_lookup
                .get(blocker_id)
                .map(|blocker| BlockerRef {
                    id: Some(blocker.id.clone()),
                    identifier: Some(blocker.identifier.clone()),
                    state: Some(blocker.state.clone()),
                })
                .unwrap_or_else(|| BlockerRef {
                    id: Some(blocker_id.clone()),
                    identifier: None,
                    state: None,
                })
        })
        .collect();

    let mut issue = Issue::builder(ticket.id, ticket.identifier, ticket.title, ticket.state)
        .labels(ticket.labels)
        .blocked_by(blocked_by)
        .created_at(ticket.created_at)
        .build();

    issue.description = ticket.description;
    issue.priority = ticket.priority;
    issue.updated_at = Some(ticket.updated_at);
    issue.assigned_agent = ticket.assigned_agent;
    issue
}

fn ticket_lookup(tickets: &[LocalTicket]) -> HashMap<String, LocalTicket> {
    tickets
        .iter()
        .map(|ticket| (ticket.id.clone(), ticket.clone()))
        .collect()
}

fn to_tracker_error(error: BoardDbError) -> TrackerError {
    TrackerError::GraphQL(format!("local_board_error {error}"))
}
