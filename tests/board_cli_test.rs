use clap::Parser;
use symposium::cli::{BoardCommand, Cli, Command};

#[test]
fn cli_parses_board_init_command() {
    let cli = Cli::parse_from(["symposium", "board", "--init"]);

    match cli.command {
        Some(Command::Board(BoardCommand {
            init,
            port,
            no_open,
            ..
        })) => {
            assert!(init);
            assert_eq!(port, 7349);
            assert!(!no_open);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}

#[test]
fn cli_parses_board_repo_path() {
    let cli = Cli::parse_from(["symposium", "board", "--repo", "/tmp/work", "--no-open"]);

    match cli.command {
        Some(Command::Board(BoardCommand { repo, no_open, .. })) => {
            assert_eq!(repo.unwrap(), std::path::PathBuf::from("/tmp/work"));
            assert!(no_open);
        }
        other => panic!("unexpected command: {other:?}"),
    }
}
