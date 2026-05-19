use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// Parsed metadata from an agent markdown file's YAML front matter.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AgentTypeMetadata {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub emoji: String,
    #[serde(default)]
    pub vibe: String,
}

/// A catalog entry for an agent type available in the marketplace.
#[derive(Debug, Clone, Serialize)]
pub struct AgentType {
    pub id: String,
    pub category: String,
    pub name: String,
    pub description: String,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub color: String,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub emoji: String,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    pub vibe: String,
}

/// Scans the agent marketplace directory and returns all discoverable agent types.
pub fn scan_agent_types(marketplace_dir: impl AsRef<Path>) -> Vec<AgentType> {
    let mut types = Vec::new();
    let marketplace_dir = marketplace_dir.as_ref();
    if !marketplace_dir.is_dir() {
        return types;
    }

    let mut dirs = vec![marketplace_dir.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().map(|ext| ext == "md").unwrap_or(false) {
                let rel = path.strip_prefix(marketplace_dir).unwrap_or(&path);
                let category = rel
                    .parent()
                    .and_then(|p| p.components().next())
                    .map(|c| c.as_os_str().to_string_lossy().to_string())
                    .unwrap_or_else(|| "uncategorized".to_string());

                let id = rel
                    .to_string_lossy()
                    .trim_end_matches(".md")
                    .replace('/', "::");

                let (meta, _body) = parse_frontmatter(&path);
                let meta = meta.unwrap_or_default();

                types.push(AgentType {
                    id,
                    category,
                    name: meta.name,
                    description: meta.description,
                    color: meta.color,
                    emoji: meta.emoji,
                    vibe: meta.vibe,
                });
            }
        }
    }

    types.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    types
}

/// Loads the raw markdown content (frontmatter + body) for a specific agent type id.
pub fn load_agent_markdown(marketplace_dir: impl AsRef<Path>, id: &str) -> Option<String> {
    let rel_path = id.replace("::", "/") + ".md";
    let path = marketplace_dir.as_ref().join(&rel_path);
    if path.is_file() {
        fs::read_to_string(&path).ok()
    } else {
        None
    }
}

fn parse_frontmatter(path: &Path) -> (Option<AgentTypeMetadata>, String) {
    let contents = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return (None, String::new()),
    };

    if !contents.starts_with("---") {
        return (None, contents);
    }

    let mut lines = contents.lines();
    lines.next(); // skip first ---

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
        return (None, contents);
    }

    let meta: Option<AgentTypeMetadata> = serde_yaml::from_str(&yaml).ok();
    let body = lines.collect::<Vec<_>>().join("\n");
    (meta, body)
}

/// Returns the default marketplace path relative to the workspace root.
pub fn default_marketplace_path() -> PathBuf {
    PathBuf::from("agents/marketplace")
}
