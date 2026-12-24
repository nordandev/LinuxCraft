// Made by Nordan
#[cfg(feature = "gui")]
mod admin;
#[cfg(feature = "gui")]
mod advanced;
mod catalog;
mod cli;
#[cfg(feature = "gui")]
mod gui;
#[cfg(feature = "gui")]
mod icons;
#[cfg(feature = "gui")]
mod mcp;
mod system;

use std::{env, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("--help" | "-h") => cli::help(),
        #[cfg(all(windows, feature = "gui"))]
        Some("--preview") if args.len() == 1 => gui::run(),
        _ if !cfg!(target_os = "linux") => Err("LinuxCraft requires Linux.".into()),
        #[cfg(feature = "gui")]
        Some("--watch-updates") if args.len() == 1 => gui::watch(),
        #[cfg(feature = "gui")]
        Some("--mcp")
            if args[1..]
                .iter()
                .all(|arg| matches!(arg.as_str(), "--allow-checks" | "--allow-review")) =>
        {
            mcp::run(
                args.iter().any(|a| a == "--allow-checks"),
                args.iter().any(|a| a == "--allow-review"),
            )
        }
        #[cfg(feature = "gui")]
        None if env::var_os("WAYLAND_DISPLAY").is_some() || env::var_os("DISPLAY").is_some() => {
            gui::run()
        }
        #[cfg(feature = "gui")]
        Some("--gui") if args.len() == 1 => gui::run(),
        _ => cli::run(&args),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) if message == cli::CANCELLED => {
            if !args.first().is_some_and(|s| s.starts_with("--review")) {
                eprintln!("{message}")
            }
            ExitCode::from(cli::CANCEL_CODE)
        }
        Err(message) => {
            eprintln!("LinuxCraft: {message}");
            ExitCode::FAILURE
        }
    }
}
