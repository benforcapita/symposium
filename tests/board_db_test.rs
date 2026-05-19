use symposium::board::db::BoardDatabase;
use tempfile::tempdir;

#[test]
fn initializes_database_with_default_project_and_states() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join(".symposium").join("symposium.db");

    let db = BoardDatabase::open_or_init(&db_path, dir.path()).unwrap();
    let project = db.project().unwrap();
    let states = db.states().unwrap();

    assert_eq!(
        project.name,
        dir.path().file_name().unwrap().to_str().unwrap()
    );
    assert_eq!(states.len(), 5);
    assert!(states
        .iter()
        .any(|state| state.name == "Todo" && state.is_active));
    assert!(db_path.exists());
}

#[test]
fn enables_sqlite_foreign_key_enforcement() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join(".symposium").join("symposium.db");

    let db = BoardDatabase::open_or_init(&db_path, dir.path()).unwrap();

    assert!(db.foreign_keys_enabled().unwrap());
}
