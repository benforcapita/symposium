use symposium::{
    domain::Issue,
    prompt::{render_prompt, PromptError},
};

#[test]
fn renders_issue_and_attempt() {
    let issue = Issue::builder("issue-1", "MT-649", "Build it", "Todo")
        .labels(vec!["codex"])
        .build();

    let rendered = render_prompt(
        "Work on {{ issue.identifier }} attempt={{ attempt }} label={{ issue.labels[0] }}",
        &issue,
        Some(2),
    )
    .unwrap();

    assert_eq!(rendered, "Work on MT-649 attempt=2 label=codex");
}

#[test]
fn unknown_variable_fails() {
    let issue = Issue::builder("issue-1", "MT-649", "Build it", "Todo").build();

    let err = render_prompt("{{ missing.value }}", &issue, None).unwrap_err();

    assert!(matches!(err, PromptError::Render(_)));
}

#[test]
fn empty_template_uses_default_prompt() {
    let issue = Issue::builder("issue-1", "MT-649", "Build it", "Todo").build();

    let rendered = render_prompt("", &issue, None).unwrap();

    assert_eq!(rendered, "You are working on an issue from Linear.");
}
