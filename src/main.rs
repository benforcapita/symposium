use std::process::ExitCode;

use anyhow::Result;
use clap::Parser;
use symposium::{
    board::server,
    cli::{Cli, Command},
    config::EffectiveConfig,
    logging,
    workflow::load_workflow,
};

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<()> {
    let cli = Cli::parse();
    logging::init();

    if let Some(Command::Board(command)) = &cli.command {
        let repo_path = match command.repo {
            Some(ref path) => path.clone(),
            None => std::env::current_dir()?,
        };
        if command.init {
            server::init_board(&repo_path)?;
            return Ok(());
        }
        let workflow_path = if cli.workflow_path().exists() {
            Some(cli.workflow_path())
        } else {
            None
        };
        let _addr = server::serve(&repo_path, command.port, workflow_path).await?;
        return Ok(());
    }

    let workflow = load_workflow(&cli.workflow_path())?;
    let _config = EffectiveConfig::from_workflow(&workflow)?;

    if !cli.once() {
        tokio::signal::ctrl_c().await?;
    }

    Ok(())
}
