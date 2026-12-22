//! Local single-maintainer Workbench: evidence review and ontology proposal approval.
//! It never writes into the OpenForge checkout; `export` only prints a patch.

mod patch;
mod proposal;
mod request;
mod review;
mod state;

use clap::{ArgGroup, Parser, Subcommand};
use oss_agent_toolkit::Ontology;
use serde_json::Value;
use std::{io::Write, path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(
    name = "oss-workbench",
    version,
    about = "Review evidence and approve ontology proposals locally"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Triage recorded evidence per project (read-only, never a single score).
    Review {
        #[arg(long)]
        project: Option<String>,
    },
    /// Validate a relationship change and store it as `proposed`.
    Propose {
        #[arg(long)]
        file: PathBuf,
    },
    /// List stored proposals.
    List,
    /// Show one proposal as a diff with its evidence and decision.
    Show { id: String },
    /// Record a final decision on a `proposed` proposal.
    #[command(group(ArgGroup::new("verdict").required(true).args(["approve", "reject"])))]
    Decide {
        id: String,
        #[arg(long)]
        approve: bool,
        #[arg(long)]
        reject: bool,
        /// Self-asserted name; it is not authenticated.
        #[arg(long)]
        reviewer: String,
        #[arg(long)]
        reason: String,
    },
    /// Print a patch for an approved proposal; apply it yourself in OpenForge.
    Export { id: String },
}

/// The configured OpenForge checkout and its reader.
pub struct Source {
    pub root: PathBuf,
    pub ontology: Ontology,
}

impl Source {
    fn from_env() -> Result<Self, String> {
        let ontology = Ontology::from_env().map_err(|e| e.to_string())?;
        let root = ontology.root().to_path_buf();
        Ok(Self { root, ontology })
    }
}

fn run(command: Command) -> Result<String, String> {
    let source = Source::from_env()?;
    let pretty = |value: Value| format!("{value:#}\n");
    let open = || state::Store::open(&source.root);
    match command {
        Command::Review { project } => review::review(&source, project.as_deref()).map(pretty),
        Command::Propose { file } => {
            let request = proposal::read_request(&file)?;
            proposal::propose(&source, &mut open()?, request).map(pretty)
        }
        Command::List => Ok(pretty(proposal::list(&open()?))),
        Command::Show { id } => proposal::show(&open()?, &id).map(pretty),
        Command::Decide {
            id,
            approve,
            reviewer,
            reason,
            ..
        } => proposal::decide(&source, &mut open()?, &id, approve, &reviewer, &reason).map(pretty),
        Command::Export { id } => proposal::export(&source, &mut open()?, &id),
    }
}

fn main() -> ExitCode {
    let result = run(Cli::parse().command).and_then(|output| {
        std::io::stdout()
            .write_all(output.as_bytes())
            .map_err(|e| format!("Unable to write output: {e}"))
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
