use symposium::board::models::{BoardState, LocalProject};

#[test]
fn project_defaults_to_repo_folder_name() {
    let project = LocalProject::from_repo_path("/tmp/symposium").unwrap();

    assert_eq!(project.name, "symposium");
}

#[test]
fn default_states_include_active_and_terminal_columns() {
    let states = BoardState::defaults();

    assert_eq!(
        states
            .iter()
            .map(|state| state.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Backlog", "Todo", "In Progress", "Review", "Done"]
    );
    assert!(
        states
            .iter()
            .find(|state| state.name == "Todo")
            .unwrap()
            .is_active
    );
    assert!(
        states
            .iter()
            .find(|state| state.name == "Done")
            .unwrap()
            .is_terminal
    );
}
