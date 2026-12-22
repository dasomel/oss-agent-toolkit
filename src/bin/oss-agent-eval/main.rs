//! Local harness that runs evaluation cases through an installed agent client.
//! It makes no provider API call and holds no key; it only spawns the client.

mod cases;
mod config;
mod credentials;
mod interrupt;
mod parse;
mod proc;
mod report;
mod run;
mod sandbox;
mod sanitize;
#[cfg(test)]
mod sanitize_tests;
mod score;
mod transcript;

use clap::{Parser, Subcommand, ValueEnum};
use std::{path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(name = "oss-agent-eval", version)]
struct Cli {
    /// Toolkit repository root holding evaluations/, integrations/, skills/ and prompts/.
    #[arg(long, global = true, default_value = ".")]
    root: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Client {
    Claude,
    Codex,
    Agy,
}

impl Client {
    pub fn name(self) -> &'static str {
        match self {
            Client::Claude => "claude",
            Client::Codex => "codex",
            Client::Agy => "agy",
        }
    }
}

#[derive(Subcommand)]
enum Command {
    /// Run cases through a real client attached to the toolkit MCP server.
    Run(run::RunArgs),
    /// Rescore the transcripts saved in DIR without spawning anything.
    Score { dir: PathBuf },
    /// Check cases, client templates and the synthetic fixture.
    Validate,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let outcome = match cli.command {
        Command::Run(args) => run::run(&cli.root, &args),
        Command::Score { dir } => report::rescore(&cli.root, &dir),
        Command::Validate => report::validate(&cli.root).map(|()| true),
    };
    match outcome {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("oss-agent-eval: {error}");
            ExitCode::from(2)
        }
    }
}
