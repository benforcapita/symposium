use std::process::Command;

use tempfile::tempdir;

#[test]
fn binary_reports_config_error_for_missing_default_workflow() {
    let dir = tempdir().unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_symposium"))
        .current_dir(dir.path())
        .arg("--once")
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("missing_workflow_file"));
}
