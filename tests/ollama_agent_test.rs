use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use symposium::{
    agent::{ollama::OllamaRunner, AgentRunRequest, AgentRunner},
    config::AgentDefinition,
    domain::Issue,
    http::{HttpResponse, MockFetch},
};
use tempfile::tempdir;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn ollama_runner_posts_prompt_to_chat_endpoint() {
    let mock = MockFetch::new();
    mock.push(
        "/api/chat",
        HttpResponse {
            status: 200,
            body: json!({
                "message": {
                    "role": "assistant",
                    "content": "Done.",
                },
                "done": true,
            })
            .to_string(),
        },
    );

    let workspace = tempdir().unwrap();
    let definition =
        AgentDefinition::minimal_ollama("http://ollama.test:11434", "qwen2.5-coder:32b");
    let request = AgentRunRequest::for_test(
        "local_ollama",
        definition,
        Issue::builder("issue-1", "MT-649", "Build it", "Todo").build(),
        workspace.path().to_path_buf(),
        "hello local model".into(),
        Duration::from_secs(10),
    );

    let runner = OllamaRunner::with_http(Arc::new(mock));
    let outcome = runner
        .run(
            request,
            tokio::sync::mpsc::unbounded_channel().0,
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert!(outcome.succeeded);
}

#[tokio::test]
async fn ollama_tool_loop_writes_files() {
    let mock = MockFetch::new();
    let workspace = tempdir().unwrap();

    // First response: model calls write_file tool.
    mock.push(
        "/api/chat",
        HttpResponse {
            status: 200,
            body: json!({
                "message": {
                    "role": "assistant",
                    "content": "",
                    "tool_calls": [{
                        "function": {
                            "name": "write_file",
                            "arguments": {
                                "path": "index.html",
                                "content": "<html><body>Hello</body></html>"
                            }
                        }
                    }]
                },
                "done": true,
            })
            .to_string(),
        },
    );

    // Second response: model is done.
    mock.push(
        "/api/chat",
        HttpResponse {
            status: 200,
            body: json!({
                "message": {
                    "role": "assistant",
                    "content": "File created successfully.",
                },
                "done": true,
            })
            .to_string(),
        },
    );

    let definition =
        AgentDefinition::minimal_ollama("http://ollama.test:11434", "qwen2.5-coder:32b");
    let request = AgentRunRequest::for_test(
        "local_ollama",
        definition,
        Issue::builder("issue-1", "MT-649", "Create index.html", "Todo").build(),
        workspace.path().to_path_buf(),
        "Create an index.html file".into(),
        Duration::from_secs(10),
    );

    let runner = OllamaRunner::with_http(Arc::new(mock));
    let outcome = runner
        .run(
            request,
            tokio::sync::mpsc::unbounded_channel().0,
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert!(outcome.succeeded);

    // Verify the file was actually written to disk.
    let content = std::fs::read_to_string(workspace.path().join("index.html")).unwrap();
    assert_eq!(content, "<html><body>Hello</body></html>");
}

#[tokio::test]
async fn ollama_tool_loop_reads_files() {
    let mock = MockFetch::new();
    let workspace = tempdir().unwrap();

    // Pre-create a file in the workspace.
    std::fs::write(workspace.path().join("existing.txt"), "hello from file").unwrap();

    // First response: model reads the file.
    mock.push(
        "/api/chat",
        HttpResponse {
            status: 200,
            body: json!({
                "message": {
                    "role": "assistant",
                    "content": "",
                    "tool_calls": [{
                        "function": {
                            "name": "read_file",
                            "arguments": { "path": "existing.txt" }
                        }
                    }]
                },
                "done": true,
            })
            .to_string(),
        },
    );

    // Second response: model uses the file content and finishes.
    mock.push(
        "/api/chat",
        HttpResponse {
            status: 200,
            body: json!({
                "message": {
                    "role": "assistant",
                    "content": "I read the file.",
                },
                "done": true,
            })
            .to_string(),
        },
    );

    let definition =
        AgentDefinition::minimal_ollama("http://ollama.test:11434", "qwen2.5-coder:32b");
    let request = AgentRunRequest::for_test(
        "local_ollama",
        definition,
        Issue::builder("issue-1", "MT-649", "Read it", "Todo").build(),
        workspace.path().to_path_buf(),
        "Read existing.txt".into(),
        Duration::from_secs(10),
    );

    let runner = OllamaRunner::with_http(Arc::new(mock));
    let outcome = runner
        .run(
            request,
            tokio::sync::mpsc::unbounded_channel().0,
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert!(outcome.succeeded);
}
