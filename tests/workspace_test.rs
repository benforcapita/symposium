use std::{
    fs,
    time::{Duration, Instant},
};
use symposium::workspace::{
    sanitize_workspace_key, Workspace, WorkspaceError, WorkspaceHooks, WorkspaceManager,
};
use tempfile::tempdir;

#[test]
fn sanitizes_identifier_for_workspace_key() {
    assert_eq!(sanitize_workspace_key("MT 649/evil.."), "MT_649_evil..");
}

#[tokio::test]
async fn creates_and_reuses_workspace() {
    let root = tempdir().unwrap();
    let manager = WorkspaceManager::new(
        root.path().to_path_buf(),
        WorkspaceHooks::default(),
        Duration::from_secs(1),
    )
    .unwrap();

    let first = manager.create_for_issue("MT-649").await.unwrap();
    let second = manager.create_for_issue("MT-649").await.unwrap();

    assert!(first.created_now);
    assert!(!second.created_now);
    assert_eq!(first.path, second.path);
}

#[tokio::test]
async fn after_create_runs_only_for_new_workspace() {
    let root = tempdir().unwrap();
    let marker = root.path().join("marker");
    let hooks = WorkspaceHooks {
        after_create: Some(format!("printf created >> {}", marker.display())),
        ..WorkspaceHooks::default()
    };
    let manager =
        WorkspaceManager::new(root.path().to_path_buf(), hooks, Duration::from_secs(1)).unwrap();

    manager.create_for_issue("MT-649").await.unwrap();
    manager.create_for_issue("MT-649").await.unwrap();

    assert_eq!(fs::read_to_string(marker).unwrap(), "created");
}

#[tokio::test]
async fn before_run_rejects_traversal_workspace_path_that_resolves_outside_root() {
    let parent = tempdir().unwrap();
    let root = parent.path().join("root");
    let outside = parent.path().join("outside");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&outside).unwrap();
    let marker = outside.join("marker");
    let hooks = WorkspaceHooks {
        before_run: Some(format!("printf ran > {}", marker.display())),
        ..WorkspaceHooks::default()
    };
    let manager = WorkspaceManager::new(root.clone(), hooks, Duration::from_secs(1)).unwrap();
    let workspace = Workspace {
        path: root.canonicalize().unwrap().join("..").join("outside"),
        workspace_key: "outside".to_string(),
        created_now: false,
    };

    let error = manager.run_before_run(&workspace).await.unwrap_err();

    assert!(matches!(error, WorkspaceError::PathEscape { .. }));
    assert!(!marker.exists());
}

#[tokio::test]
async fn rejects_dot_workspace_key_without_using_root_as_workspace() {
    let root = tempdir().unwrap();
    let manager = WorkspaceManager::new(
        root.path().to_path_buf(),
        WorkspaceHooks::default(),
        Duration::from_secs(1),
    )
    .unwrap();

    let error = manager.create_for_issue(".").await.unwrap_err();

    assert!(matches!(error, WorkspaceError::InvalidIdentifier));
    assert!(root.path().exists());
}

#[tokio::test]
async fn cleanup_rejects_dot_workspace_key_without_removing_root() {
    let root = tempdir().unwrap();
    let marker = root.path().join("marker");
    fs::write(&marker, "keep").unwrap();
    let manager = WorkspaceManager::new(
        root.path().to_path_buf(),
        WorkspaceHooks::default(),
        Duration::from_secs(1),
    )
    .unwrap();

    let error = manager.cleanup_for_issue(".").await.unwrap_err();

    assert!(matches!(error, WorkspaceError::InvalidIdentifier));
    assert!(root.path().exists());
    assert_eq!(fs::read_to_string(marker).unwrap(), "keep");
}

#[tokio::test]
async fn rejects_dot_dot_workspace_key() {
    let root = tempdir().unwrap();
    let manager = WorkspaceManager::new(
        root.path().to_path_buf(),
        WorkspaceHooks::default(),
        Duration::from_secs(1),
    )
    .unwrap();

    let error = manager.create_for_issue("..").await.unwrap_err();

    assert!(matches!(error, WorkspaceError::InvalidIdentifier));
}

#[tokio::test]
async fn existing_non_directory_target_fails_safely() {
    let root = tempdir().unwrap();
    let target = root.path().canonicalize().unwrap().join("MT-649");
    fs::write(&target, "not a directory").unwrap();
    let manager = WorkspaceManager::new(
        root.path().to_path_buf(),
        WorkspaceHooks::default(),
        Duration::from_secs(1),
    )
    .unwrap();

    let error = manager.create_for_issue("MT-649").await.unwrap_err();

    assert!(matches!(error, WorkspaceError::TargetNotDirectory { path } if path == target));
    assert_eq!(fs::read_to_string(target).unwrap(), "not a directory");
}

#[cfg(unix)]
#[tokio::test]
async fn preexisting_symlink_workspace_target_is_rejected() {
    use std::os::unix::fs::symlink;

    let root = tempdir().unwrap();
    let target = root.path().canonicalize().unwrap().join("MT-649");
    symlink(root.path(), &target).unwrap();
    let manager = WorkspaceManager::new(
        root.path().to_path_buf(),
        WorkspaceHooks::default(),
        Duration::from_secs(1),
    )
    .unwrap();

    let error = manager.create_for_issue("MT-649").await.unwrap_err();

    assert!(matches!(error, WorkspaceError::TargetNotDirectory { path } if path == target));
    assert!(target.exists());
}

#[cfg(unix)]
#[tokio::test]
async fn cleanup_rejects_symlink_workspace_target() {
    use std::os::unix::fs::symlink;

    let root = tempdir().unwrap();
    let target = root.path().canonicalize().unwrap().join("MT-649");
    symlink(root.path(), &target).unwrap();
    let manager = WorkspaceManager::new(
        root.path().to_path_buf(),
        WorkspaceHooks::default(),
        Duration::from_secs(1),
    )
    .unwrap();

    let error = manager.cleanup_for_issue("MT-649").await.unwrap_err();

    assert!(matches!(error, WorkspaceError::TargetNotDirectory { path } if path == target));
    assert!(fs::symlink_metadata(target)
        .unwrap()
        .file_type()
        .is_symlink());
    assert!(root.path().exists());
}

#[tokio::test]
async fn after_create_hook_timeout_returns_error_without_hanging() {
    let root = tempdir().unwrap();
    let hooks = WorkspaceHooks {
        after_create: Some("sleep 2".to_string()),
        ..WorkspaceHooks::default()
    };
    let manager =
        WorkspaceManager::new(root.path().to_path_buf(), hooks, Duration::from_millis(50)).unwrap();

    let started = Instant::now();
    let error = manager.create_for_issue("MT-649").await.unwrap_err();

    assert!(matches!(
        error,
        WorkspaceError::HookTimeout {
            hook: "after_create"
        }
    ));
    assert!(started.elapsed() < Duration::from_secs(1));
}
