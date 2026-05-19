use std::path::PathBuf;

#[test]
fn scans_agent_marketplace() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let marketplace = manifest_dir.join("agents/marketplace");
    let types = symposium::board::agent_types::scan_agent_types(&marketplace);

    // Should discover at least a few agent types
    assert!(
        !types.is_empty(),
        "expected non-empty agent types from marketplace"
    );

    // Check that an engineering agent is present
    let frontend_dev = types
        .iter()
        .find(|t| t.id.contains("engineering-frontend-developer"));
    assert!(
        frontend_dev.is_some(),
        "expected frontend-developer agent type in marketplace"
    );
    let frontend_dev = frontend_dev.unwrap();
    assert_eq!(frontend_dev.category, "engineering");
    assert_eq!(frontend_dev.name, "Frontend Developer");
    assert!(!frontend_dev.description.is_empty());
}

#[test]
fn loads_agent_markdown_content() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let marketplace = manifest_dir.join("agents/marketplace");
    let content = symposium::board::agent_types::load_agent_markdown(
        &marketplace,
        "engineering::engineering-frontend-developer",
    );

    assert!(
        content.is_some(),
        "expected markdown content for frontend-developer"
    );
    let content = content.unwrap();
    assert!(content.contains("Frontend Developer"));
    assert!(content.contains("---"));
}
