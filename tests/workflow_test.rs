use std::fs;

use symposium::workflow::{load_workflow, WorkflowError};
use tempfile::tempdir;

#[test]
fn parses_yaml_front_matter_and_trimmed_prompt() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("WORKFLOW.md");
    fs::write(
        &path,
        "---\ntracker:\n  kind: linear\n---\n\nHello {{ issue.identifier }}\n",
    )
    .unwrap();

    let workflow = load_workflow(&path).unwrap();

    assert_eq!(
        workflow.config["tracker"]["kind"].as_str().unwrap(),
        "linear"
    );
    assert_eq!(workflow.prompt_template, "Hello {{ issue.identifier }}");
}

#[test]
fn entire_file_is_prompt_when_front_matter_is_absent() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("WORKFLOW.md");
    fs::write(&path, "\nRun this issue.\n").unwrap();

    let workflow = load_workflow(&path).unwrap();

    assert!(workflow.config.as_mapping().unwrap().is_empty());
    assert_eq!(workflow.prompt_template, "Run this issue.");
}

#[test]
fn non_map_front_matter_is_typed_error() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("WORKFLOW.md");
    fs::write(&path, "---\n- nope\n---\nPrompt\n").unwrap();

    let err = load_workflow(&path).unwrap_err();

    assert!(matches!(err, WorkflowError::FrontMatterNotAMap));
}

#[test]
fn missing_file_is_typed_error() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("WORKFLOW.md");

    let err = load_workflow(&path).unwrap_err();

    assert!(matches!(err, WorkflowError::MissingWorkflowFile { .. }));
}
