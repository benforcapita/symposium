use serde::Serialize;
use thiserror::Error;

use crate::domain::Issue;

const DEFAULT_PROMPT: &str = "You are working on an issue from Linear.";

#[derive(Debug, Error)]
pub enum PromptError {
    #[error("failed to parse prompt template: {0}")]
    Parse(String),
    #[error("failed to render prompt template: {0}")]
    Render(String),
}

#[derive(Serialize)]
struct PromptGlobals<'a> {
    issue: &'a Issue,
    attempt: Option<i64>,
}

pub fn render_prompt(
    template: &str,
    issue: &Issue,
    attempt: Option<i64>,
) -> Result<String, PromptError> {
    if template.trim().is_empty() {
        return Ok(DEFAULT_PROMPT.to_string());
    }

    let parser = liquid::ParserBuilder::with_stdlib()
        .build()
        .map_err(|err| PromptError::Parse(err.to_string()))?;
    let template = parser
        .parse(template)
        .map_err(|err| PromptError::Parse(err.to_string()))?;
    let globals = liquid::to_object(&PromptGlobals { issue, attempt })
        .map_err(|err| PromptError::Render(err.to_string()))?;

    template
        .render(&globals)
        .map_err(|err| PromptError::Render(err.to_string()))
}
