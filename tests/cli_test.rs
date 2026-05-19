use std::path::PathBuf;

use clap::Parser;
use symposium::cli::Cli;

#[test]
fn cli_uses_default_workflow_when_no_path_is_provided() {
    let cli = Cli::parse_from(["symposium"]);

    assert_eq!(cli.workflow_path(), PathBuf::from("WORKFLOW.md"));
}

#[test]
fn cli_accepts_explicit_workflow_path() {
    let cli = Cli::parse_from(["symposium", "/tmp/project/WORKFLOW.md"]);

    assert_eq!(
        cli.workflow_path(),
        PathBuf::from("/tmp/project/WORKFLOW.md")
    );
}
