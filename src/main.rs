#![forbid(unsafe_code)]

//! `winpulse` binary entry point.

use std::process::ExitCode;

use clap::Parser;

use winpulse::cli::Cli;
use winpulse::commands;
use winpulse::store::resolve_state_dir;

fn main() -> ExitCode {
    let cli = Cli::parse();
    let state_dir = resolve_state_dir(cli.state_dir.as_deref());
    match commands::dispatch(cli.command, &state_dir) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("winpulse: {err}");
            ExitCode::from(1)
        }
    }
}
