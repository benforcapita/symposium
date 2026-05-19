use std::path::PathBuf;

use clap::Parser;

#[derive(Debug, Parser)]
#[command(name = "symposium")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
    #[arg(default_value = "WORKFLOW.md")]
    workflow: PathBuf,
    #[arg(long)]
    once: bool,
}

#[derive(Debug, clap::Subcommand)]
pub enum Command {
    Board(BoardCommand),
}

#[derive(Debug, clap::Args)]
pub struct BoardCommand {
    #[arg(long, default_value_t = 7349)]
    pub port: u16,
    #[arg(long, value_name = "PATH")]
    pub repo: Option<PathBuf>,
    #[arg(long)]
    pub no_open: bool,
    #[arg(long)]
    pub init: bool,
}

impl Cli {
    pub fn workflow_path(&self) -> PathBuf {
        self.workflow.clone()
    }

    pub fn once(&self) -> bool {
        self.once
    }
}
