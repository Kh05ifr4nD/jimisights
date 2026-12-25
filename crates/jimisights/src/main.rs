//! Headless `macOS` touch driver for `WingCool` displays.

mod cli;
#[cfg(target_os = "macos")]
mod macos;

use std::env;
use std::io::{self, Write as _};
use std::process::ExitCode;

use crate::cli::{CliAction, DriverConfig, help_text, parse_args};

fn main() -> ExitCode {
	match parse_args(env::args_os().skip(1_usize)) {
		Ok(CliAction::ShowHelp) => {
			let mut stdout = io::stdout().lock();
			if write!(stdout, "{}", help_text()).is_ok() {
				ExitCode::SUCCESS
			} else {
				ExitCode::FAILURE
			}
		}
		Ok(CliAction::ShowVersion) => {
			let mut stdout = io::stdout().lock();
			if writeln!(stdout, "jimisights {}", env!("CARGO_PKG_VERSION")).is_ok() {
				ExitCode::SUCCESS
			} else {
				ExitCode::FAILURE
			}
		}
		Ok(CliAction::Run(config)) => run_platform(config),
		Err(err) => {
			let mut stderr = io::stderr().lock();
			if writeln!(stderr, "jimisights: {err}").is_err() {
				return ExitCode::FAILURE;
			}
			ExitCode::FAILURE
		}
	}
}

#[cfg(target_os = "macos")]
fn run_platform(config: DriverConfig) -> ExitCode {
	match macos::run(config) {
		Ok(()) => ExitCode::SUCCESS,
		Err(err) => {
			let mut stderr = io::stderr().lock();
			if writeln!(stderr, "jimisights: {err}").is_err() {
				return ExitCode::FAILURE;
			}
			ExitCode::FAILURE
		}
	}
}

#[cfg(not(target_os = "macos"))]
fn run_platform(_config: DriverConfig) -> ExitCode {
	let mut stderr = io::stderr().lock();
	if writeln!(
		stderr,
		"jimisights: macOS IOKit runtime is only available on Darwin"
	)
	.is_err()
	{
		return ExitCode::FAILURE;
	}
	ExitCode::FAILURE
}
