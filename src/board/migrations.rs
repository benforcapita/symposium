//! SQLite migrations for Symposium's local board database.

/// Current local board schema version.
pub const SCHEMA_VERSION: i64 = 8;

fn current_schema_version(conn: &rusqlite::Connection) -> Result<i64, rusqlite::Error> {
    conn.query_row(
        "SELECT version FROM schema_migrations ORDER BY version DESC LIMIT 1",
        [],
        |row| row.get(0),
    )
    .or(Ok(0))
}

fn column_exists(
    conn: &rusqlite::Connection,
    table: &str,
    column: &str,
) -> Result<bool, rusqlite::Error> {
    let mut stmt = conn.prepare("SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2")?;
    let exists: Option<i64> = stmt.query_row([table, column], |row| row.get(0)).ok();
    Ok(exists.is_some())
}

/// Applies all migrations required by the local board database.
pub fn migrate(conn: &rusqlite::Connection) -> Result<(), rusqlite::Error> {
    // Base schema creation (tables that may not exist yet)
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS schema_migrations(
          version INTEGER PRIMARY KEY
        );

        CREATE TABLE IF NOT EXISTS project(
          id INTEGER PRIMARY KEY CHECK (id = 1),
          name TEXT NOT NULL,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS board_states(
          name TEXT PRIMARY KEY,
          position INTEGER NOT NULL,
          is_active INTEGER NOT NULL,
          is_terminal INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS tickets(
          id TEXT PRIMARY KEY,
          identifier TEXT NOT NULL UNIQUE,
          title TEXT NOT NULL,
          description TEXT,
          state TEXT NOT NULL REFERENCES board_states(name),
          labels_json TEXT NOT NULL,
          priority INTEGER,
          assigned_agent TEXT,
          blocked_by_json TEXT NOT NULL,
          template_values_json TEXT NOT NULL,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS ticket_templates(
          id TEXT PRIMARY KEY,
          name TEXT NOT NULL UNIQUE,
          definition_json TEXT NOT NULL,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS local_counters(
          name TEXT PRIMARY KEY,
          value INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS agents(
          id TEXT PRIMARY KEY,
          name TEXT NOT NULL UNIQUE,
          enabled INTEGER NOT NULL,
          runner TEXT NOT NULL,
          provider TEXT NOT NULL,
          model TEXT,
          command TEXT,
          endpoint TEXT,
          env_json TEXT NOT NULL,
          config_json TEXT NOT NULL,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL,
          health_status TEXT NOT NULL DEFAULT 'unknown',
          last_health_check TEXT,
          last_health_error TEXT,
          agent_type TEXT,
          system_prompt TEXT
        );

        CREATE TABLE IF NOT EXISTS runs(
          id TEXT PRIMARY KEY,
          ticket_id TEXT NOT NULL REFERENCES tickets(id),
          agent_id TEXT,
          status TEXT NOT NULL,
          attempt INTEGER NOT NULL,
          events_json TEXT NOT NULL,
          logs TEXT NOT NULL,
          needs_approval INTEGER NOT NULL DEFAULT 0,
          created_at TEXT NOT NULL,
          updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS ticket_comments(
          id TEXT PRIMARY KEY,
          ticket_id TEXT NOT NULL REFERENCES tickets(id),
          author TEXT NOT NULL,
          body TEXT NOT NULL,
          created_at TEXT NOT NULL
        );
        
        CREATE INDEX IF NOT EXISTS idx_runs_agent_id ON runs(agent_id);
        CREATE INDEX IF NOT EXISTS idx_runs_ticket_id ON runs(ticket_id);
        CREATE INDEX IF NOT EXISTS idx_ticket_comments_ticket_id ON ticket_comments(ticket_id);
        ",
    )?;

    // Run versioned migrations
    let current = current_schema_version(conn)?;

    if current < 3 {
        // Schema version 3: add health columns to agents table
        if !column_exists(conn, "agents", "health_status")? {
            conn.execute(
                "ALTER TABLE agents ADD COLUMN health_status TEXT NOT NULL DEFAULT 'unknown'",
                [],
            )?;
        }
        if !column_exists(conn, "agents", "last_health_check")? {
            conn.execute("ALTER TABLE agents ADD COLUMN last_health_check TEXT", [])?;
        }
        if !column_exists(conn, "agents", "last_health_error")? {
            conn.execute("ALTER TABLE agents ADD COLUMN last_health_error TEXT", [])?;
        }
    }

    if current < 4 {
        // Schema version 4: add agent_type and system_prompt to agents table
        if !column_exists(conn, "agents", "agent_type")? {
            conn.execute("ALTER TABLE agents ADD COLUMN agent_type TEXT", [])?;
        }
        if !column_exists(conn, "agents", "system_prompt")? {
            conn.execute("ALTER TABLE agents ADD COLUMN system_prompt TEXT", [])?;
        }
    }

    if current < 5 {
        // Schema version 5: persist local ticket number allocation so deleted ids are not reused.
        conn.execute(
            "INSERT OR IGNORE INTO local_counters(name, value)
             SELECT 'ticket_identifier',
               COALESCE(MAX(CAST(SUBSTR(identifier, 7) AS INTEGER)), 0)
             FROM tickets
             WHERE identifier GLOB 'LOCAL-[0-9]*'",
            [],
        )?;
    }

    if current < 6 {
        // Schema version 6: add needs_approval flag to runs table.
        if !column_exists(conn, "runs", "needs_approval")? {
            conn.execute(
                "ALTER TABLE runs ADD COLUMN needs_approval INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }
    }

    if current < 7 {
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS ticket_comments(
              id TEXT PRIMARY KEY,
              ticket_id TEXT NOT NULL REFERENCES tickets(id),
              author TEXT NOT NULL,
              body TEXT NOT NULL,
              created_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_ticket_comments_ticket_id ON ticket_comments(ticket_id);
            ",
        )?;
    }

    if current < 8 {
        // Schema version 8: add project_settings table for key/value setup state.
        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS project_settings(
              key TEXT PRIMARY KEY,
              value TEXT NOT NULL
            );
            ",
        )?;
    }

    // Update schema version
    conn.execute(
        "INSERT OR REPLACE INTO schema_migrations(version) VALUES (?1)",
        [SCHEMA_VERSION],
    )?;

    Ok(())
}
