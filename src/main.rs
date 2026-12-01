use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::error::ErrorKind;
use clap::{Args, Parser, Subcommand};
use nmem_lint::{CheckRequest, DEFAULT_MAX_PROSE_CHARS, Profile, UnitType, check_memory};

#[derive(Debug, Parser)]
#[command(
    name = "nmem-lint",
    about = "Validate structured nmem Markdown before memory_add."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Check one Markdown draft and emit a versioned JSON receipt.
    Check(CheckArgs),
}

#[derive(Debug, Args)]
struct CheckArgs {
    /// Markdown draft to validate.
    #[arg(long)]
    input: PathBuf,
    /// nmem unit_type metadata value.
    #[arg(long, value_enum)]
    unit_type: UnitType,
    /// Semantic structures that must be represented as ASCII diagrams.
    #[arg(long, value_enum, required = true)]
    profile: Vec<Profile>,
    /// Maximum Unicode characters allowed in one prose paragraph.
    #[arg(long, default_value_t = DEFAULT_MAX_PROSE_CHARS)]
    max_prose_chars: usize,
}

#[derive(Debug, thiserror::Error)]
enum CliError {
    #[error("failed to read {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to serialize lint report: {0}")]
    Serialize(#[from] serde_json::Error),
    #[error("failed to write lint report: {0}")]
    Write(#[from] std::io::Error),
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            let display_only = matches!(
                error.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            );
            let _ = error.print();
            return if display_only {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
    };
    match run(cli) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode, CliError> {
    match cli.command {
        Command::Check(args) => check(args),
    }
}

fn check(args: CheckArgs) -> Result<ExitCode, CliError> {
    let content = std::fs::read_to_string(&args.input).map_err(|source| CliError::Read {
        path: args.input.clone(),
        source,
    })?;
    let report = check_memory(&CheckRequest {
        content: &content,
        unit_type: args.unit_type,
        profiles: &args.profile,
        max_prose_chars: args.max_prose_chars,
    });

    let stdout = std::io::stdout();
    let mut output = stdout.lock();
    serde_json::to_writer_pretty(&mut output, &report)?;
    writeln!(output)?;
    Ok(ExitCode::from(if report.valid { 0 } else { 2 }))
}
