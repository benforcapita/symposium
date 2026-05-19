use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_yaml::Value;
use thiserror::Error;

#[derive(Debug, Clone)]
pub struct WorkflowDefinition {
    pub path: PathBuf,
    pub config: Value,
    pub prompt_template: String,
}

#[derive(Debug, Error)]
pub enum WorkflowError {
    #[error("missing_workflow_file path={path}")]
    MissingWorkflowFile { path: PathBuf },
    #[error("workflow_parse_error {0}")]
    Parse(String),
    #[error("workflow_front_matter_not_a_map")]
    FrontMatterNotAMap,
}

pub fn default_workflow_path(cwd: &Path) -> PathBuf {
    cwd.join("WORKFLOW.md")
}

pub fn load_workflow(path: &Path) -> Result<WorkflowDefinition, WorkflowError> {
    let contents = fs::read_to_string(path).map_err(|_| WorkflowError::MissingWorkflowFile {
        path: path.to_path_buf(),
    })?;

    let (config, prompt_template) = if contents.starts_with("---") {
        let mut lines = contents.lines();
        lines.next();

        let mut yaml = String::new();
        let mut found_end = false;
        for line in &mut lines {
            if line.trim() == "---" {
                found_end = true;
                break;
            }
            yaml.push_str(line);
            yaml.push('\n');
        }

        if !found_end {
            return Err(WorkflowError::Parse(
                "missing closing front matter delimiter".into(),
            ));
        }

        let config: Value =
            serde_yaml::from_str(&yaml).map_err(|err| WorkflowError::Parse(err.to_string()))?;
        if !matches!(config, Value::Mapping(_)) {
            return Err(WorkflowError::FrontMatterNotAMap);
        }

        let body = lines.collect::<Vec<_>>().join("\n");
        (config, body.trim().to_string())
    } else {
        (
            Value::Mapping(Default::default()),
            contents.trim().to_string(),
        )
    };

    Ok(WorkflowDefinition {
        path: path.to_path_buf(),
        config,
        prompt_template,
    })
}
