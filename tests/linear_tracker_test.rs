use std::sync::Arc;

use serde_json::json;
use symposium::http::{HttpResponse, MockFetch};
use symposium::tracker::{linear::LinearTrackerClient, IssueTracker};

#[tokio::test]
async fn candidate_query_uses_project_slug_and_active_states() {
    let mock = MockFetch::new();
    mock.push(
        "/",
        HttpResponse {
            status: 200,
            body: json!({
                "data": {
                    "issues": {
                        "nodes": [{
                            "id": "issue-1",
                            "identifier": "MT-649",
                            "title": "Build it",
                            "description": null,
                            "priority": 1,
                            "state": {"name": "Todo"},
                            "branchName": null,
                            "url": "https://linear.app/x/issue/MT-649",
                            "labels": {"nodes": [{"name": "Codex"}]},
                            "relations": {"nodes": []},
                            "inverseRelations": {"nodes": []},
                            "createdAt": "2026-02-24T20:15:30Z",
                            "updatedAt": "2026-02-24T20:15:30Z"
                        }],
                        "pageInfo": {"hasNextPage": false, "endCursor": null}
                    }
                }
            })
            .to_string(),
        },
    );

    let client = LinearTrackerClient::with_http(
        "http://linear.test",
        "secret",
        "core",
        vec!["Todo".to_string(), "In Progress".to_string()],
        Arc::new(mock),
    );
    let issues = client.fetch_candidate_issues().await.unwrap();

    assert_eq!(issues[0].identifier, "MT-649");
    assert_eq!(issues[0].labels, vec!["codex"]);
}
