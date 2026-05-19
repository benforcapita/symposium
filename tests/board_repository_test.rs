use symposium::board::{
    db::BoardDatabase,
    models::{AgentConfigRecord, LocalTicket, TicketTemplate},
};
use tempfile::tempdir;

#[test]
fn creates_and_lists_tickets_templates_agents_and_runs() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();

    let ticket = LocalTicket::new("LOCAL-1", "Build local board", "Todo");
    db.upsert_ticket(&ticket).unwrap();

    let template = TicketTemplate::minimal("Feature");
    db.upsert_template(&template).unwrap();

    let agent = AgentConfigRecord::shell("local-shell", "cat");
    db.upsert_agent(&agent).unwrap();

    let run = db
        .create_run(&ticket.id, Some(&agent.id), "running", 1)
        .unwrap();

    assert_eq!(db.tickets().unwrap()[0].identifier, "LOCAL-1");
    assert_eq!(db.templates().unwrap()[0].name, "Feature");
    assert_eq!(db.agents().unwrap()[0].name, "local-shell");
    assert_eq!(db.runs().unwrap()[0].id, run.id);
}

#[test]
fn upserts_preserve_created_at_for_existing_records() {
    let dir = tempdir().unwrap();
    let db = BoardDatabase::open_or_init(&dir.path().join(".symposium/symposium.db"), dir.path())
        .unwrap();

    let ticket = LocalTicket::new("LOCAL-1", "Build local board", "Todo");
    let mut updated_ticket = ticket.clone();
    updated_ticket.title = "Build local board UI".into();
    updated_ticket.created_at = ticket.created_at + chrono::Duration::seconds(60);
    updated_ticket.updated_at = ticket.updated_at + chrono::Duration::seconds(120);
    db.upsert_ticket(&ticket).unwrap();
    db.upsert_ticket(&updated_ticket).unwrap();

    let template = TicketTemplate::minimal("Feature");
    let mut updated_template = template.clone();
    updated_template.created_at = template.created_at + chrono::Duration::seconds(60);
    updated_template.updated_at = template.updated_at + chrono::Duration::seconds(120);
    db.upsert_template(&template).unwrap();
    db.upsert_template(&updated_template).unwrap();

    let agent = AgentConfigRecord::shell("local-shell", "cat");
    let mut updated_agent = agent.clone();
    updated_agent.command = Some("printf ok".into());
    updated_agent.created_at = agent.created_at + chrono::Duration::seconds(60);
    updated_agent.updated_at = agent.updated_at + chrono::Duration::seconds(120);
    db.upsert_agent(&agent).unwrap();
    db.upsert_agent(&updated_agent).unwrap();

    assert_eq!(db.tickets().unwrap()[0].created_at, ticket.created_at);
    assert_eq!(db.templates().unwrap()[0].created_at, template.created_at);
    assert_eq!(db.agents().unwrap()[0].created_at, agent.created_at);
}
