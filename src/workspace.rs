use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use thiserror::Error;
use tokio::{process::Command, time};

#[derive(Debug, Error)]
pub enum WorkspaceError {
    #[error("workspace_io path={path} error={source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid_workspace_identifier")]
    InvalidIdentifier,
    #[error("workspace_path_escape path={path} root={root}")]
    PathEscape { path: PathBuf, root: PathBuf },
    #[error("workspace_target_not_directory path={path}")]
    TargetNotDirectory { path: PathBuf },
    #[error("workspace_hook_failed hook={hook} status={status}")]
    HookFailed { hook: &'static str, status: String },
    #[error("workspace_hook_timeout hook={hook}")]
    HookTimeout { hook: &'static str },
}

#[derive(Debug, Clone, Default)]
pub struct WorkspaceHooks {
    pub after_create: Option<String>,
    pub before_run: Option<String>,
    pub after_run: Option<String>,
    pub before_remove: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    pub path: PathBuf,
    pub workspace_key: String,
    pub created_now: bool,
}

#[derive(Debug, Clone)]
pub struct WorkspaceManager {
    root: PathBuf,
    hooks: WorkspaceHooks,
    timeout: Duration,
}

pub fn sanitize_workspace_key(identifier: &str) -> String {
    identifier
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

impl WorkspaceManager {
    pub fn new(
        root: PathBuf,
        hooks: WorkspaceHooks,
        timeout: Duration,
    ) -> Result<Self, WorkspaceError> {
        fs::create_dir_all(&root).map_err(|source| WorkspaceError::Io {
            path: root.clone(),
            source,
        })?;
        let root = canonicalize(&root)?;

        Ok(Self {
            root,
            hooks,
            timeout,
        })
    }

    pub async fn create_for_issue(&self, identifier: &str) -> Result<Workspace, WorkspaceError> {
        let workspace_key = workspace_key(identifier)?;
        let path = self.root.join(&workspace_key);
        self.ensure_issue_workspace_path(&path)?;

        let created_now = match tokio::fs::create_dir(&path).await {
            Ok(()) => true,
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                self.ensure_directory_not_symlink(&path).await?;
                false
            }
            Err(source) => {
                return Err(WorkspaceError::Io {
                    path: path.clone(),
                    source,
                });
            }
        };
        self.ensure_directory_not_symlink(&path).await?;
        self.ensure_issue_workspace_path(&path)?;

        if created_now {
            let cwd = self.ensure_hook_workspace_cwd(&path)?;
            self.run_hook("after_create", self.hooks.after_create.as_deref(), &cwd)
                .await?;
        }

        Ok(Workspace {
            path,
            workspace_key,
            created_now,
        })
    }

    pub async fn run_before_run(&self, workspace: &Workspace) -> Result<(), WorkspaceError> {
        let cwd = self.ensure_hook_workspace_cwd(&workspace.path)?;
        self.run_hook("before_run", self.hooks.before_run.as_deref(), &cwd)
            .await
    }

    pub async fn run_after_run_best_effort(&self, workspace: &Workspace) {
        let Ok(cwd) = self.ensure_hook_workspace_cwd(&workspace.path) else {
            return;
        };

        let _ = self
            .run_hook("after_run", self.hooks.after_run.as_deref(), &cwd)
            .await;
    }

    pub async fn cleanup_for_issue(&self, identifier: &str) -> Result<(), WorkspaceError> {
        let workspace_key = workspace_key(identifier)?;
        let path = self.root.join(workspace_key);
        self.ensure_issue_workspace_path(&path)?;

        match tokio::fs::symlink_metadata(&path).await {
            Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                return Err(WorkspaceError::TargetNotDirectory { path });
            }
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(source) => {
                return Err(WorkspaceError::Io {
                    path: path.clone(),
                    source,
                });
            }
        }

        let cwd = self.ensure_hook_workspace_cwd(&path)?;
        let _ = self
            .run_hook("before_remove", self.hooks.before_remove.as_deref(), &cwd)
            .await;

        tokio::fs::remove_dir_all(&path)
            .await
            .map_err(|source| WorkspaceError::Io { path, source })
    }

    fn ensure_under_root(&self, path: &Path) -> Result<(), WorkspaceError> {
        if path.starts_with(&self.root) && path != self.root {
            Ok(())
        } else {
            Err(WorkspaceError::PathEscape {
                path: path.to_path_buf(),
                root: self.root.clone(),
            })
        }
    }

    fn ensure_issue_workspace_path(&self, path: &Path) -> Result<(), WorkspaceError> {
        self.ensure_under_root(path)
    }

    fn ensure_hook_workspace_cwd(&self, path: &Path) -> Result<PathBuf, WorkspaceError> {
        let metadata = fs::symlink_metadata(path).map_err(|source| WorkspaceError::Io {
            path: path.to_path_buf(),
            source,
        })?;

        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err(WorkspaceError::TargetNotDirectory {
                path: path.to_path_buf(),
            });
        }

        let canonical_path = canonicalize(path)?;
        if canonical_path.starts_with(&self.root) && canonical_path != self.root {
            Ok(canonical_path)
        } else {
            Err(WorkspaceError::PathEscape {
                path: path.to_path_buf(),
                root: self.root.clone(),
            })
        }
    }

    async fn ensure_directory_not_symlink(&self, path: &Path) -> Result<(), WorkspaceError> {
        let metadata =
            tokio::fs::symlink_metadata(path)
                .await
                .map_err(|source| WorkspaceError::Io {
                    path: path.to_path_buf(),
                    source,
                })?;

        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            Err(WorkspaceError::TargetNotDirectory {
                path: path.to_path_buf(),
            })
        } else {
            Ok(())
        }
    }

    async fn run_hook(
        &self,
        hook: &'static str,
        script: Option<&str>,
        cwd: &Path,
    ) -> Result<(), WorkspaceError> {
        let Some(script) = script else {
            return Ok(());
        };

        let mut child = Command::new("sh")
            .arg("-lc")
            .arg(script)
            .current_dir(cwd)
            .spawn()
            .map_err(|source| WorkspaceError::Io {
                path: cwd.to_path_buf(),
                source,
            })?;

        let status = match time::timeout(self.timeout, child.wait()).await {
            Ok(result) => result.map_err(|source| WorkspaceError::Io {
                path: cwd.to_path_buf(),
                source,
            })?,
            Err(_) => {
                let _ = child.start_kill();
                let _ = child.wait().await;
                return Err(WorkspaceError::HookTimeout { hook });
            }
        };

        if status.success() {
            Ok(())
        } else {
            Err(WorkspaceError::HookFailed {
                hook,
                status: status.to_string(),
            })
        }
    }
}

fn workspace_key(identifier: &str) -> Result<String, WorkspaceError> {
    let key = sanitize_workspace_key(identifier);
    if key.is_empty() || key == "." || key == ".." {
        Err(WorkspaceError::InvalidIdentifier)
    } else {
        Ok(key)
    }
}

fn canonicalize(path: &Path) -> Result<PathBuf, WorkspaceError> {
    path.canonicalize().map_err(|source| WorkspaceError::Io {
        path: path.to_path_buf(),
        source,
    })
}
