// Made by Nordan
mod catalog;
mod cli;
#[cfg(feature = "gui")]
mod gui;
#[cfg(feature = "gui")]
mod icons;
mod system;

use std::{env, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("--help" | "-h") => cli::help(),
        _ if !cfg!(target_os = "linux") => Err("LinuxCraft requires Linux.".into()),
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
            if !args.first().is_some_and(|s| s == "--review") {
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
