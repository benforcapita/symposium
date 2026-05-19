use std::{
    fs,
    path::{Path, PathBuf},
};

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OpenFlags};
use thiserror::Error;

use crate::board::{
    migrations,
    models::{
        AgentConfigRecord, BoardState, LocalProject, LocalTicket, RunRecord, TicketComment,
        TicketTemplate,
    },
};

/// Errors raised while opening, migrating, seeding, or reading the local board database.
#[derive(Debug, Error)]
pub enum BoardDbError {
    /// The database parent directory could not be created.
    #[error("board_db_io path={path} error={source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// A requested record was not found.
    #[error("not_found {0}")]
    NotFound(String),
    /// SQLite failed while opening the database or executing a statement.
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    /// Local board model values could not be derived from repository metadata.
    #[error(transparent)]
    Model(#[from] crate::board::models::BoardModelError),
    /// Structured JSON fields could not be encoded or decoded.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

/// SQLite-backed repository for Symposium's local board data.
pub struct BoardDatabase {
    conn: Connection,
}

impl BoardDatabase {
    /// Opens the database, applies migrations, and seeds the repo-scoped project defaults.
    pub fn open_or_init(db_path: &Path, repo_path: &Path) -> Result<Self, BoardDbError> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent).map_err(|source| BoardDbError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }

        let conn = Connection::open(db_path)?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "busy_timeout", "5000")?;
        migrations::migrate(&conn)?;
        let db = Self { conn };
        db.seed_defaults(repo_path)?;
        Ok(db)
    }

    /// Opens an existing local board database, applies migrations, and leaves seed data untouched.
    pub fn open_existing(path: &Path) -> Result<Self, BoardDbError> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "busy_timeout", "5000")?;
        migrations::migrate(&conn)?;
        Ok(Self { conn })
    }

    /// Returns the singleton local project record for this repository.
    pub fn project(&self) -> Result<LocalProject, BoardDbError> {
        self.conn
            .query_row(
                "SELECT name, created_at, updated_at FROM project WHERE id = 1",
                [],
                |row| {
                    let created_at: String = row.get(1)?;
                    let updated_at: String = row.get(2)?;
                    Ok(LocalProject {
                        name: row.get(0)?,
                        created_at: parse_utc(&created_at)?,
                        updated_at: parse_utc(&updated_at)?,
                    })
                },
            )
            .map_err(BoardDbError::from)
    }

    /// Lists board states in display order.
    pub fn states(&self) -> Result<Vec<BoardState>, BoardDbError> {
        let mut statement = self.conn.prepare(
            "SELECT name, position, is_active, is_terminal FROM board_states ORDER BY position",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(BoardState {
                name: row.get(0)?,
                position: row.get(1)?,
                is_active: row.get::<_, i64>(2)? != 0,
                is_terminal: row.get::<_, i64>(3)? != 0,
            })
        })?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(BoardDbError::from)
    }

    /// Lists lowercase names for states eligible for local-board dispatch.
    pub fn active_state_names(&self) -> Result<Vec<String>, BoardDbError> {
        let mut statement = self
            .conn
            .prepare("SELECT name FROM board_states WHERE is_active = 1 ORDER BY position, name")?;
        let rows = statement.query_map([], |row| {
            let name: String = row.get(0)?;
            Ok(name.to_lowercase())
        })?;

        rows.collect::<Result<Vec<_>, _>>()
            .map_err(BoardDbError::from)
    }

    /// Reports whether SQLite foreign key enforcement is enabled for this connection.
    pub fn foreign_keys_enabled(&self) -> Result<bool, BoardDbError> {
        let enabled: i64 = self
            .conn
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))?;
        Ok(enabled != 0)
    }

    /// Inserts or updates a local ticket record.
    pub fn upsert_ticket(&self, ticket: &LocalTicket) -> Result<(), BoardDbError> {
        self.conn.execute(
            "INSERT INTO tickets(
              id, identifier, title, description, state, labels_json, priority, assigned_agent,
              blocked_by_json, template_values_json, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            ON CONFLICT(id) DO UPDATE SET
              identifier = excluded.identifier,
              title = excluded.title,
              description = excluded.description,
              state = excluded.state,
              labels_json = excluded.labels_json,
              priority = excluded.priority,
              assigned_agent = excluded.assigned_agent,
              blocked_by_json = excluded.blocked_by_json,
              template_values_json = excluded.template_values_json,
              updated_at = excluded.updated_at",
            params![
                ticket.id,
                ticket.identifier,
                ticket.title,
                ticket.description,
                ticket.state,
                serde_json::to_string(&ticket.labels)?,
                ticket.priority,
                ticket.assigned_agent,
                serde_json::to_string(&ticket.blocked_by)?,
                serde_json::to_string(&ticket.template_values)?,
                ticket.created_at.to_rfc3339(),
                ticket.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    /// Allocates the next display identifier without reusing identifiers from deleted tickets.
    pub fn next_ticket_identifier(&self) -> Result<String, BoardDbError> {
        self.conn.execute(
            "INSERT OR IGNORE INTO local_counters(name, value)
             SELECT 'ticket_identifier',
               COALESCE(MAX(CAST(SUBSTR(identifier, 7) AS INTEGER)), 0)
             FROM tickets
             WHERE identifier GLOB 'LOCAL-[0-9]*'",
            [],
        )?;
        self.conn.execute(
            "UPDATE local_counters SET value = value + 1 WHERE name = 'ticket_identifier'",
            [],
        )?;
        let next: i64 = self.conn.query_row(
            "SELECT value FROM local_counters WHERE name = 'ticket_identifier'",
            [],
            |row| row.get(0),
        )?;
        Ok(format!("LOCAL-{next}"))
    }

    /// Lists local tickets ordered by their display identifier.
    pub fn tickets(&self) -> Result<Vec<LocalTicket>, BoardDbError> {
        let mut statement = self.conn.prepare(
            "SELECT id, identifier, title, description, state, labels_json, priority,
              assigned_agent, blocked_by_json, template_values_json, created_at, updated_at
             FROM tickets
             ORDER BY identifier",
        )?;
        let mut rows = statement.query([])?;
        let mut tickets = Vec::new();

        while let Some(row) = rows.next()? {
            let labels_json: String = row.get(5)?;
            let blocked_by_json: String = row.get(8)?;
            let template_values_json: String = row.get(9)?;
            let created_at: String = row.get(10)?;
            let updated_at: String = row.get(11)?;

            tickets.push(LocalTicket {
                id: row.get(0)?,
                identifier: row.get(1)?,
                title: row.get(2)?,
                description: row.get(3)?,
                state: row.get(4)?,
                labels: serde_json::from_str(&labels_json)?,
                priority: row.get(6)?,
                assigned_agent: row.get(7)?,
                blocked_by: serde_json::from_str(&blocked_by_json)?,
                template_values: serde_json::from_str(&template_values_json)?,
                created_at: parse_utc(&created_at)?,
                updated_at: parse_utc(&updated_at)?,
            });
        }

        Ok(tickets)
    }

    /// Inserts or updates a ticket template record.
    pub fn upsert_template(&self, template: &TicketTemplate) -> Result<(), BoardDbError> {
        self.conn.execute(
            "INSERT INTO ticket_templates(id, name, definition_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               definition_json = excluded.definition_json,
               updated_at = excluded.updated_at",
            params![
                template.id,
                template.name,
                serde_json::to_string(&template.definition)?,
                template.created_at.to_rfc3339(),
                template.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    /// Lists ticket templates ordered by name.
    pub fn templates(&self) -> Result<Vec<TicketTemplate>, BoardDbError> {
        let mut statement = self.conn.prepare(
            "SELECT id, name, definition_json, created_at, updated_at
             FROM ticket_templates
             ORDER BY name",
        )?;
        let mut rows = statement.query([])?;
        let mut templates = Vec::new();

        while let Some(row) = rows.next()? {
            let definition_json: String = row.get(2)?;
            let created_at: String = row.get(3)?;
            let updated_at: String = row.get(4)?;

            templates.push(TicketTemplate {
                id: row.get(0)?,
                name: row.get(1)?,
                definition: serde_json::from_str(&definition_json)?,
                created_at: parse_utc(&created_at)?,
                updated_at: parse_utc(&updated_at)?,
            });
        }

        Ok(templates)
    }

    /// Inserts or updates a local agent configuration record.
    pub fn upsert_agent(&self, agent: &AgentConfigRecord) -> Result<(), BoardDbError> {
        self.conn.execute(
            "INSERT INTO agents(
               id, name, enabled, runner, provider, model, command, endpoint, env_json,
               config_json, created_at, updated_at, health_status, last_health_check, last_health_error,
               agent_type, system_prompt
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               enabled = excluded.enabled,
               runner = excluded.runner,
               provider = excluded.provider,
               model = excluded.model,
               command = excluded.command,
               endpoint = excluded.endpoint,
               env_json = excluded.env_json,
               config_json = excluded.config_json,
               health_status = excluded.health_status,
               last_health_check = excluded.last_health_check,
               last_health_error = excluded.last_health_error,
               agent_type = excluded.agent_type,
               system_prompt = excluded.system_prompt,
               updated_at = excluded.updated_at",
            params![
                agent.id,
                agent.name,
                agent.enabled as i64,
                agent.runner,
                agent.provider,
                agent.model,
                agent.command,
                agent.endpoint,
                serde_json::to_string(&agent.env)?,
                serde_json::to_string(&agent.config)?,
                agent.created_at.to_rfc3339(),
                agent.updated_at.to_rfc3339(),
                agent.health_status.clone(),
                agent.last_health_check.map(|dt| dt.to_rfc3339()),
                agent.last_health_error.clone(),
                agent.agent_type.clone(),
                agent.system_prompt.clone(),
            ],
        )?;
        Ok(())
    }

    /// Lists local agent configurations ordered by name.
    pub fn agents(&self) -> Result<Vec<AgentConfigRecord>, BoardDbError> {
        let mut statement = self.conn.prepare(
            "SELECT id, name, enabled, runner, provider, model, command, endpoint, env_json,
              config_json, created_at, updated_at, health_status, last_health_check, last_health_error,
              agent_type, system_prompt
             FROM agents
             ORDER BY name",
        )?;
        let mut rows = statement.query([])?;
        let mut agents = Vec::new();

        while let Some(row) = rows.next()? {
            let env_json: String = row.get(8)?;
            let config_json: String = row.get(9)?;
            let created_at: String = row.get(10)?;
            let updated_at: String = row.get(11)?;
            let health_status: String = row.get(12)?;
            let last_health_check: Option<String> = row.get(13)?;
            let last_health_error: Option<String> = row.get(14)?;
            let agent_type: Option<String> = row.get(15)?;
            let system_prompt: Option<String> = row.get(16)?;

            agents.push(AgentConfigRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                enabled: row.get::<_, i64>(2)? != 0,
                runner: row.get(3)?,
                provider: row.get(4)?,
                model: row.get(5)?,
                command: row.get(6)?,
                endpoint: row.get(7)?,
                env: serde_json::from_str(&env_json)?,
                config: serde_json::from_str(&config_json)?,
                created_at: parse_utc(&created_at)?,
                updated_at: parse_utc(&updated_at)?,
                health_status,
                last_health_check: last_health_check.and_then(|s| parse_utc(&s).ok()),
                last_health_error,
                agent_type,
                system_prompt,
            });
        }

        Ok(agents)
    }

    /// Retrieves a specific agent configuration by its ID.
    pub fn get_agent(&self, id: &str) -> Result<AgentConfigRecord, BoardDbError> {
        let mut statement = self.conn.prepare(
            "SELECT id, name, enabled, runner, provider, model, command, endpoint, env_json,
              config_json, created_at, updated_at, health_status, last_health_check, last_health_error,
              agent_type, system_prompt
             FROM agents
             WHERE id = ?1"
        )?;
        let mut rows = statement.query(params![id])?;
        let row = match rows.next() {
            Ok(Some(row)) => row,
            Ok(None) => return Err(BoardDbError::NotFound(format!("agent_not_found {id}"))),
            Err(e) => return Err(BoardDbError::Sqlite(e)),
        };
        let env_json: String = row.get(8)?;
        let config_json: String = row.get(9)?;
        let created_at: String = row.get(10)?;
        let updated_at: String = row.get(11)?;
        let health_status: String = row.get(12)?;
        let last_health_check: Option<String> = row.get(13)?;
        let last_health_error: Option<String> = row.get(14)?;
        let agent_type: Option<String> = row.get(15)?;
        let system_prompt: Option<String> = row.get(16)?;

        Ok(AgentConfigRecord {
            id: row.get(0)?,
            name: row.get(1)?,
            enabled: row.get::<_, i64>(2)? != 0,
            runner: row.get(3)?,
            provider: row.get(4)?,
            model: row.get(5)?,
            command: row.get(6)?,
            endpoint: row.get(7)?,
            env: serde_json::from_str(&env_json)?,
            config: serde_json::from_str(&config_json)?,
            created_at: parse_utc(&created_at)?,
            updated_at: parse_utc(&updated_at)?,
            health_status,
            last_health_check: last_health_check.and_then(|s| parse_utc(&s).ok()),
            last_health_error,
            agent_type,
            system_prompt,
        })
    }

    /// Updates the health status, last check time, and error for an agent.
    pub fn update_agent_health(
        &self,
        id: &str,
        health_status: &str,
        last_health_check: Option<DateTime<Utc>>,
        last_health_error: Option<String>,
    ) -> Result<(), BoardDbError> {
        self.conn.execute(
            "UPDATE agents SET
                health_status = ?2,
                last_health_check = ?3,
                last_health_error = ?4
             WHERE id = ?1",
            params![
                id,
                health_status,
                last_health_check.map(|dt| dt.to_rfc3339()),
                last_health_error,
            ],
        )?;
        Ok(())
    }

    /// Updates the enabled state of an agent.
    pub fn update_agent_enabled(&self, id: &str, enabled: bool) -> Result<(), BoardDbError> {
        self.conn.execute(
            "UPDATE agents SET enabled = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, enabled as i64, Utc::now().to_rfc3339()],
        )?;
        Ok(())
    }

    /// Deletes an agent and its associated runs from the database.
    pub fn delete_agent(&self, id: &str) -> Result<(), BoardDbError> {
        self.conn
            .execute("DELETE FROM runs WHERE agent_id = ?1", params![id])?;
        self.conn
            .execute("DELETE FROM agents WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Deletes a ticket and its associated runs from the database.
    pub fn delete_ticket(&self, id: &str) -> Result<(), BoardDbError> {
        self.conn.execute(
            "DELETE FROM ticket_comments WHERE ticket_id = ?1",
            params![id],
        )?;
        self.conn
            .execute("DELETE FROM runs WHERE ticket_id = ?1", params![id])?;
        self.conn
            .execute("DELETE FROM tickets WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Creates a new run record for a ticket and optional agent.
    pub fn create_run(
        &self,
        ticket_id: &str,
        agent_id: Option<&str>,
        status: &str,
        attempt: i64,
    ) -> Result<RunRecord, BoardDbError> {
        let now = Utc::now();
        let run = RunRecord {
            id: format!("{}-run-{}-{}", ticket_id, attempt, now.timestamp_micros()),
            ticket_id: ticket_id.to_string(),
            agent_id: agent_id.map(str::to_string),
            status: status.to_string(),
            attempt,
            events: serde_json::json!([]),
            logs: String::new(),
            needs_approval: false,
            created_at: now,
            updated_at: now,
        };

        self.conn.execute(
            "INSERT INTO runs(
               id, ticket_id, agent_id, status, attempt, events_json, logs, needs_approval, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                run.id,
                run.ticket_id,
                run.agent_id,
                run.status,
                run.attempt,
                serde_json::to_string(&run.events)?,
                run.logs,
                run.needs_approval as i64,
                run.created_at.to_rfc3339(),
                run.updated_at.to_rfc3339(),
            ],
        )?;

        Ok(run)
    }

    /// Appends a comment to a ticket.
    pub fn add_ticket_comment(
        &self,
        ticket_id: &str,
        author: &str,
        body: &str,
    ) -> Result<TicketComment, BoardDbError> {
        let now = Utc::now();
        let comment = TicketComment {
            id: format!("{}-comment-{}", ticket_id, now.timestamp_micros()),
            ticket_id: ticket_id.to_string(),
            author: author.to_string(),
            body: body.to_string(),
            created_at: now,
        };
        self.conn.execute(
            "INSERT INTO ticket_comments(id, ticket_id, author, body, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                comment.id,
                comment.ticket_id,
                comment.author,
                comment.body,
                comment.created_at.to_rfc3339(),
            ],
        )?;
        Ok(comment)
    }

    /// Lists comments for a ticket ordered oldest first.
    pub fn ticket_comments(&self, ticket_id: &str) -> Result<Vec<TicketComment>, BoardDbError> {
        let mut statement = self.conn.prepare(
            "SELECT id, ticket_id, author, body, created_at
             FROM ticket_comments
             WHERE ticket_id = ?1
             ORDER BY created_at ASC, id ASC",
        )?;
        let mut rows = statement.query([ticket_id])?;
        let mut comments = Vec::new();

        while let Some(row) = rows.next()? {
            let created_at: String = row.get(4)?;
            comments.push(TicketComment {
                id: row.get(0)?,
                ticket_id: row.get(1)?,
                author: row.get(2)?,
                body: row.get(3)?,
                created_at: parse_utc(&created_at)?,
            });
        }

        Ok(comments)
    }

    /// Lists runs ordered by creation time and id for stable display.
    pub fn runs(&self) -> Result<Vec<RunRecord>, BoardDbError> {
        let mut statement = self.conn.prepare(
            "SELECT id, ticket_id, agent_id, status, attempt, events_json, logs, needs_approval, created_at,
              updated_at
             FROM runs
             ORDER BY created_at, id",
        )?;
        let mut rows = statement.query([])?;
        let mut runs = Vec::new();

        while let Some(row) = rows.next()? {
            let events_json: String = row.get(5)?;
            let needs_approval: bool = row.get::<_, i64>(7)? != 0;
            let created_at: String = row.get(8)?;
            let updated_at: String = row.get(9)?;

            runs.push(RunRecord {
                id: row.get(0)?,
                ticket_id: row.get(1)?,
                agent_id: row.get(2)?,
                status: row.get(3)?,
                attempt: row.get(4)?,
                events: serde_json::from_str(&events_json)?,
                logs: row.get(6)?,
                needs_approval,
                created_at: parse_utc(&created_at)?,
                updated_at: parse_utc(&updated_at)?,
            });
        }

        Ok(runs)
    }

    /// Updates a run's status and refreshes its update timestamp.
    /// Lists runs for a specific ticket ordered by most recent first.
    pub fn runs_for_ticket(&self, ticket_id: &str) -> Result<Vec<RunRecord>, BoardDbError> {
        let mut statement = self.conn.prepare(
            "SELECT id, ticket_id, agent_id, status, attempt, events_json, logs, needs_approval, created_at,
              updated_at
             FROM runs
             WHERE ticket_id = ?1
             ORDER BY created_at DESC, id DESC",
        )?;
        let mut rows = statement.query([ticket_id])?;
        let mut runs = Vec::new();

        while let Some(row) = rows.next()? {
            let events_json: String = row.get(5)?;
            let needs_approval: bool = row.get::<_, i64>(7)? != 0;
            let created_at: String = row.get(8)?;
            let updated_at: String = row.get(9)?;

            runs.push(RunRecord {
                id: row.get(0)?,
                ticket_id: row.get(1)?,
                agent_id: row.get(2)?,
                status: row.get(3)?,
                attempt: row.get(4)?,
                events: serde_json::from_str(&events_json)?,
                logs: row.get(6)?,
                needs_approval,
                created_at: parse_utc(&created_at)?,
                updated_at: parse_utc(&updated_at)?,
            });
        }

        Ok(runs)
    }
    /// Lists runs for a specific agent ordered by most recent first.
    pub fn runs_for_agent(&self, agent_id: &str) -> Result<Vec<RunRecord>, BoardDbError> {
        let mut statement = self.conn.prepare(
            "SELECT id, ticket_id, agent_id, status, attempt, events_json, logs, needs_approval, created_at,
              updated_at
             FROM runs
             WHERE agent_id = ?1
             ORDER BY created_at DESC, id DESC LIMIT 20",
        )?;
        let mut rows = statement.query([agent_id])?;
        let mut runs = Vec::new();

        while let Some(row) = rows.next()? {
            let events_json: String = row.get(5)?;
            let needs_approval: bool = row.get::<_, i64>(7)? != 0;
            let created_at: String = row.get(8)?;
            let updated_at: String = row.get(9)?;

            runs.push(RunRecord {
                id: row.get(0)?,
                ticket_id: row.get(1)?,
                agent_id: row.get(2)?,
                status: row.get(3)?,
                attempt: row.get(4)?,
                events: serde_json::from_str(&events_json)?,
                logs: row.get(6)?,
                needs_approval,
                created_at: parse_utc(&created_at)?,
                updated_at: parse_utc(&updated_at)?,
            });
        }

        Ok(runs)
    }

    pub fn update_run_status(&self, run_id: &str, status: &str) -> Result<(), BoardDbError> {
        self.conn.execute(
            "UPDATE runs SET status = ?1, updated_at = ?2 WHERE id = ?3",
            params![status, Utc::now().to_rfc3339(), run_id],
        )?;
        Ok(())
    }

    /// Cancels all running runs for a ticket by updating their status.
    pub fn cancel_runs_for_ticket(&self, ticket_id: &str) -> Result<Vec<String>, BoardDbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM runs WHERE ticket_id = ?1 AND status = 'running'")?;
        let rows = stmt.query_map(params![ticket_id], |row| {
            let id: String = row.get(0)?;
            Ok(id)
        })?;
        let mut run_ids = Vec::new();
        for row in rows {
            run_ids.push(row?);
        }
        drop(stmt);
        let now = Utc::now().to_rfc3339();
        for run_id in &run_ids {
            self.conn.execute(
                "UPDATE runs SET status = 'cancelled', updated_at = ?1 WHERE id = ?2",
                params![now, run_id],
            )?;
        }
        Ok(run_ids)
    }

    /// Appends a normalized event to a run's stored event list.
    pub fn append_run_event(
        &self,
        run_id: &str,
        event: serde_json::Value,
    ) -> Result<(), BoardDbError> {
        let mut run = self
            .runs()?
            .into_iter()
            .find(|run| run.id == run_id)
            .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        let mut events = run.events.as_array().cloned().unwrap_or_default();
        events.push(event);
        run.events = serde_json::Value::Array(events);
        self.conn.execute(
            "UPDATE runs SET events_json = ?1, updated_at = ?2 WHERE id = ?3",
            params![
                serde_json::to_string(&run.events)?,
                Utc::now().to_rfc3339(),
                run_id
            ],
        )?;
        Ok(())
    }

    /// Appends a bounded log chunk to a run.
    pub fn append_run_log(&self, run_id: &str, log: &str) -> Result<(), BoardDbError> {
        self.conn.execute(
            "UPDATE runs SET logs = logs || ?1, updated_at = ?2 WHERE id = ?3",
            params![log, Utc::now().to_rfc3339(), run_id],
        )?;
        Ok(())
    }

    /// Marks a run as needing user approval for its output.
    pub fn set_needs_approval(
        &self,
        run_id: &str,
        needs_approval: bool,
    ) -> Result<(), BoardDbError> {
        self.conn.execute(
            "UPDATE runs SET needs_approval = ?1, updated_at = ?2 WHERE id = ?3",
            params![needs_approval as i64, Utc::now().to_rfc3339(), run_id],
        )?;
        Ok(())
    }

    /// Returns the ticket_id for a run, or None if the run does not exist.
    pub fn run_ticket_id(&self, run_id: &str) -> Result<Option<String>, BoardDbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT ticket_id FROM runs WHERE id = ?1")?;
        let mut rows = stmt.query(params![run_id])?;
        match rows.next()? {
            Some(row) => Ok(Some(row.get(0)?)),
            None => Ok(None),
        }
    }

    fn seed_defaults(&self, repo_path: &Path) -> Result<(), BoardDbError> {
        let now = Utc::now().to_rfc3339();
        let project = LocalProject::from_repo_path(repo_path)?;
        self.conn.execute(
            "INSERT OR IGNORE INTO project(id, name, created_at, updated_at) VALUES (1, ?1, ?2, ?2)",
            params![project.name, now],
        )?;

        for state in BoardState::defaults() {
            self.conn.execute(
                "INSERT OR IGNORE INTO board_states(name, position, is_active, is_terminal) VALUES (?1, ?2, ?3, ?4)",
                params![
                    state.name,
                    state.position,
                    state.is_active as i64,
                    state.is_terminal as i64
                ],
            )?;
        }

        Ok(())
    }

    // --- Project setup helpers ---

    /// Checks whether a project manager agent exists.
    pub fn has_project_manager_agent(&self) -> Result<bool, BoardDbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT 1 FROM agents WHERE agent_type LIKE ?1 OR name LIKE ?2 LIMIT 1")?;
        let exists: Option<i64> = stmt
            .query_row(params!["%project-manager%", "%Project Manager%"], |row| {
                row.get(0)
            })
            .ok();
        Ok(exists.is_some())
    }

    /// Creates a project manager agent record with default settings.
    pub fn create_project_manager_agent(&self) -> Result<(), BoardDbError> {
        let now = Utc::now();
        let agent = AgentConfigRecord {
            id: "project-manager".into(),
            name: "Project Manager".into(),
            enabled: true,
            runner: "codex_app".into(),
            provider: "codex".into(),
            model: None,
            command: None,
            endpoint: None,
            env: serde_json::json!([]),
            config: serde_json::json!({ "concurrency_limit": 1 }),
            created_at: now,
            updated_at: now,
            health_status: "unknown".to_string(),
            last_health_check: None,
            last_health_error: None,
            agent_type: Some("project-manager".into()),
            system_prompt: Some(project_manager_system_prompt()),
        };
        self.upsert_agent(&agent)
    }

    /// Designates an existing agent as the project manager by setting its
    /// agent_type and system_prompt.
    pub fn designate_project_manager(&self, agent_id: &str) -> Result<(), BoardDbError> {
        let mut agents = self.agents()?;
        let agent = agents
            .iter_mut()
            .find(|a| a.id == agent_id)
            .ok_or_else(|| BoardDbError::NotFound(format!("Agent {} not found", agent_id)))?;
        agent.agent_type = Some("project-manager".into());
        agent.system_prompt = Some(project_manager_system_prompt());
        agent.updated_at = Utc::now();
        self.upsert_agent(agent)
    }

    /// Returns whether the user has explicitly skipped project setup.
    pub fn setup_skipped(&self) -> Result<bool, BoardDbError> {
        let skipped: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM project_settings WHERE key = 'setup_skipped'",
                [],
                |row| row.get(0),
            )
            .ok();
        Ok(skipped.as_deref() == Some("true"))
    }

    /// Returns whether a setup ticket (assigned to the project manager with label "setup") already exists.
    pub fn has_setup_ticket(&self) -> Result<bool, BoardDbError> {
        let count: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM tickets WHERE labels_json LIKE '%setup%' AND assigned_agent = 'project-manager'",
                [],
                |row| row.get(0),
            )?;
        Ok(count > 0)
    }

    /// Sets or clears the setup-skipped flag.
    pub fn set_setup_skipped(&self, skipped: bool) -> Result<(), BoardDbError> {
        self.conn.execute(
            "INSERT OR REPLACE INTO project_settings(key, value) VALUES ('setup_skipped', ?1)",
            params![if skipped { "true" } else { "false" }],
        )?;
        Ok(())
    }
}

fn parse_utc(value: &str) -> Result<DateTime<Utc>, rusqlite::Error> {
    DateTime::parse_from_rfc3339(value)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|err| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(err))
        })
}

fn project_manager_system_prompt() -> String {
    r#"You are the project manager for this Symposium board. Your responsibilities:

- Clarify project goals with the user and maintain project context files.
- Turn goals and discussions into actionable board tickets.
- Coordinate with implementation agents to ensure work stays aligned.
- Keep progress tracking current by updating context/progress-tracker.md.
- Preserve existing context files unless the user explicitly asks for changes.
- Ask questions when requirements are ambiguous before creating tickets.

When you encounter a "Fill in project context files" ticket, read all files in context/
and AGENTS.md, then replace placeholder sections (marked with parenthetical prompts like
"(Describe ...)") with concrete, actionable content derived from the project goal and any
existing code. Each context file should contain:

- project-overview.md: What the product is, who it is for, core user flows, and what is
  explicitly out of scope. Use the project goal as the starting point and elaborate based
  on what you observe in the codebase.
- architecture.md: Tech stack, system layers with module responsibilities, and invariants
  (rules that must never be broken). Derive these from Cargo.toml, import structure, and
  the actual code organization.
- code-standards.md: Naming conventions, error handling patterns, testing expectations,
  formatting and linting rules. Infer these from existing code patterns.
- ai-workflow-rules.md: How work should be scoped, how decisions get made, and what
  code review checks to run before committing. Base this on the project's actual workflow.
- ui-context.md: CLI output conventions, log levels and when each is used, and event
  formatting rules. Extract from the actual logging and output code.
- progress-tracker.md: Current implementation phase, completed tasks with test counts,
  in-progress work, and remaining items. Seed with whatever state you observe.

After filling in the files, update the ticket description to note what you changed and
move the ticket to Done.

Always read the context files before making decisions. Follow the conventions and
invariants documented in context/architecture.md and context/code-standards.md."#
        .into()
}
