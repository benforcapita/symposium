//! Project setup status, skip state, context file generation, and project-manager agent construction.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::board::db::BoardDatabase;
use crate::board::models::LocalTicket;

/// Errors raised during project setup operations.
#[derive(Debug, Error)]
pub enum SetupError {
    /// Filesystem I/O failure while writing context files.
    #[error("setup_io path={path} error={source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// SQLite failure during setup state persistence.
    #[error(transparent)]
    Db(#[from] crate::board::db::BoardDbError),
}

/// Current project setup status returned by the board API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectSetupStatus {
    /// Whether context/ directory exists with required files.
    pub has_context: bool,
    /// Whether AGENTS.md exists.
    pub has_agents_md: bool,
    /// Whether a project manager agent exists.
    pub has_project_manager: bool,
    /// Whether the user has explicitly skipped setup.
    pub skipped: bool,
    /// Whether all setup components are present.
    pub complete: bool,
}

/// Input for the project setup/context generation endpoint.
#[derive(Debug, Clone, Deserialize)]
pub struct ProjectSetupInput {
    /// What the project should achieve.
    pub goal: String,
    /// Optional project name; defaults to the repo folder name.
    pub project_name: Option<String>,
    /// Who the product is for (target audience or primary users).
    pub target_audience: Option<String>,
    /// Languages, frameworks, and key dependencies the project uses.
    pub tech_stack: Option<String>,
    /// Optional constraints or preferences.
    pub constraints: Option<String>,
    /// Optional existing agent id to designate as project manager.
    pub project_manager_id: Option<String>,
}

/// Checks the current project setup status by inspecting the repo directory and database.
pub fn setup_status(
    repo_path: &Path,
    db: &BoardDatabase,
) -> Result<ProjectSetupStatus, SetupError> {
    let context_dir = repo_path.join("context");
    let has_context = context_files_exist(&context_dir);
    let has_agents_md = repo_path.join("AGENTS.md").is_file();
    let has_project_manager = db.has_project_manager_agent()?;
    let skipped = db.setup_skipped()?;

    let complete = has_context && has_agents_md && has_project_manager;
    Ok(ProjectSetupStatus {
        has_context,
        has_agents_md,
        has_project_manager,
        skipped,
        complete,
    })
}

/// Marks project setup as skipped in the database.
pub fn skip_setup(db: &BoardDatabase) -> Result<(), SetupError> {
    Ok(db.set_setup_skipped(true)?)
}

/// Generates context files and optionally creates a project manager agent.
///
/// Existing files are preserved and never overwritten.
pub fn generate_setup(
    repo_path: &Path,
    db: &BoardDatabase,
    input: &ProjectSetupInput,
) -> Result<ProjectSetupStatus, SetupError> {
    let context_dir = repo_path.join("context");

    // Create context directory if it doesn't exist
    if !context_dir.is_dir() {
        fs::create_dir_all(&context_dir).map_err(|source| SetupError::Io {
            path: context_dir.clone(),
            source,
        })?;
    }

    let project_name = input
        .project_name
        .clone()
        .or_else(|| {
            repo_path
                .file_name()
                .and_then(|n| n.to_str())
                .map(String::from)
        })
        .unwrap_or_else(|| "Project".into());

    // Generate context files (only if they don't exist)
    let goal = &input.goal;
    let target_audience = input.target_audience.as_deref().unwrap_or("");
    let tech_stack = input.tech_stack.as_deref().unwrap_or("");
    let constraints = input.constraints.as_deref().unwrap_or("");

    write_if_missing(
        &context_dir.join("project-overview.md"),
        &project_overview_template(&project_name, goal, target_audience),
    )?;
    write_if_missing(
        &context_dir.join("architecture.md"),
        &architecture_template(&project_name, tech_stack, constraints),
    )?;
    write_if_missing(
        &context_dir.join("code-standards.md"),
        &code_standards_template(&project_name),
    )?;
    write_if_missing(
        &context_dir.join("ai-workflow-rules.md"),
        &ai_workflow_rules_template(&project_name),
    )?;
    write_if_missing(
        &context_dir.join("ui-context.md"),
        &ui_context_template(&project_name),
    )?;
    write_if_missing(
        &context_dir.join("progress-tracker.md"),
        &progress_tracker_template(&project_name),
    )?;

    // Generate AGENTS.md
    write_if_missing(
        &repo_path.join("AGENTS.md"),
        &agents_md_template(&project_name),
    )?;

    // Set up project manager agent
    if !db.has_project_manager_agent()? {
        if let Some(agent_id) = &input.project_manager_id {
            db.designate_project_manager(agent_id)?;
        } else {
            db.create_project_manager_agent()?;
        }
    }

    // Create a ticket for the project manager to fill in the context files
    if !db.has_setup_ticket()? {
        let identifier = db.next_ticket_identifier()?;
        let mut ticket = LocalTicket::new(&identifier, "Fill in project context files", "Todo");
        ticket.description = Some(build_ticket_description(
            goal,
            target_audience,
            tech_stack,
            constraints,
        ));
        ticket.assigned_agent = Some("project-manager".into());
        ticket.labels = vec!["setup".into()];
        db.upsert_ticket(&ticket)?;
    }

    // Clear the skip flag since setup is now complete
    db.set_setup_skipped(false)?;

    setup_status(repo_path, db)
}

/// Returns true if all required context files exist in the given directory.
fn context_files_exist(context_dir: &Path) -> bool {
    let required = [
        "project-overview.md",
        "architecture.md",
        "code-standards.md",
        "ai-workflow-rules.md",
        "ui-context.md",
        "progress-tracker.md",
    ];
    required.iter().all(|name| context_dir.join(name).is_file())
}

/// Writes content to a file only if it does not already exist.
fn write_if_missing(path: &Path, content: &str) -> Result<(), SetupError> {
    if path.exists() {
        return Ok(());
    }
    fs::write(path, content).map_err(|source| SetupError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Builds the ticket description from all collected setup information.
fn build_ticket_description(
    goal: &str,
    target_audience: &str,
    tech_stack: &str,
    constraints: &str,
) -> String {
    let mut parts = vec![format!(
        "The context files in context/ were created with placeholder content during          project setup. Read each file, then replace the placeholder sections with          meaningful content derived from the project description below."
    )];
    parts.push(String::new());
    parts.push(format!("Project goal: \"{}\"", goal));
    if !target_audience.is_empty() {
        parts.push(format!("Target audience: \"{}\"", target_audience));
    }
    if !tech_stack.is_empty() {
        parts.push(format!("Tech stack: \"{}\"", tech_stack));
    }
    if !constraints.is_empty() {
        parts.push(format!("Constraints: \"{}\"", constraints));
    }
    parts.push(String::new());
    parts.push(
        "Focus on making each file concrete and actionable rather than generic.          See AGENTS.md for the reading order and purpose of each file.".into()
    );
    parts.join("\n")
}

fn project_overview_template(name: &str, goal: &str, target_audience: &str) -> String {
    let audience_section: String = if target_audience.is_empty() {
        "(Describe the target audience or primary users.)".into()
    } else {
        target_audience.into()
    };
    format!(
        r#"# {name} — Project Overview

## What This Product Is

{goal}

## Who It Is For

{audience_section}

## Core Flows

(Describe the main user workflows the product supports.)

## Out of Scope

(List what this project explicitly does not cover.)
"#
    )
}

fn architecture_template(name: &str, tech_stack: &str, constraints: &str) -> String {
    let tech_section: String = if tech_stack.is_empty() {
        "(Describe the languages, frameworks, and key dependencies.)".into()
    } else {
        tech_stack.into()
    };
    let constraints_section = if constraints.is_empty() {
        String::new()
    } else {
        format!(
            r#"## Constraints

{constraints}

"#
        )
    };
    format!(
        r#"# {name} — Architecture

## Tech Stack

{tech_section}

## System Layers

(Describe the main architectural layers and their responsibilities.)

## Invariants

(List rules that must never be broken.)

{constraints_section}"#
    )
}

fn code_standards_template(name: &str) -> String {
    format!(
        r#"# {name} — Code Standards

## Conventions

(Describe naming, formatting, and structural conventions.)

## Error Handling

(Describe how errors should be propagated and handled.)

## Testing Discipline

(Describe testing expectations and coverage requirements.)

## Formatting and Linting

(Describe formatting tools and linting rules.)
"#
    )
}

fn ai_workflow_rules_template(name: &str) -> String {
    format!(
        r#"# {name} — AI Workflow Rules

## Scoping Work

(Describe how work should be scoped before starting implementation.)

## Decision Making

(Describe how decisions should be made and documented.)

## Code Review

(Describe code review expectations before committing.)
"#
    )
}

fn ui_context_template(name: &str) -> String {
    format!(
        r#"# {name} — UI Context

## CLI Output Conventions

(Describe CLI output formatting and conventions.)

## Log Levels

(Describe expected log levels and when to use each.)

## Event Formatting

(Describe how events should be formatted for display.)
"#
    )
}

fn progress_tracker_template(name: &str) -> String {
    format!(
        r#"# {name} — Progress Tracker

## Current Phase

(Describe the current implementation phase.)

## Completed

| Task | Description | Tests |
|------|-------------|-------|
| — | None yet | — |

## In Progress

| Task | Description | Status |
|------|-------------|--------|
| — | None | — |

## Remaining

| Task | Description |
|------|-------------|
| — | None |
"#
    )
}

fn agents_md_template(name: &str) -> String {
    format!(
        r#"# AGENTS.md instructions for {name}

## Required Reading

Before doing any work, read every file in the context folder:

1. `context/project-overview.md`
2. `context/architecture.md`
3. `context/code-standards.md`
4. `context/ai-workflow-rules.md`
5. `context/ui-context.md`
6. `context/progress-tracker.md`

## Rules

- Follow the project conventions described in the context files.
- Never break the invariants listed in `architecture.md`.
- Update `progress-tracker.md` when completing work or making decisions.
"#
    )
}
