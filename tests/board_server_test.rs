use std::path::Path;

use symposium::board::server;

#[test]
fn board_init_rejects_placeholder_repo_path() {
    let error = server::init_board(Path::new("/path/to/project")).unwrap_err();

    assert!(
        error
            .to_string()
            .contains("replace /path/to/project with a real project folder"),
        "{error:#}"
    );
}
