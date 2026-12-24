// Made by Nordan
use crate::catalog::{Item, Mode, Page, Step, catalog, plan, preview};
use crate::system::System;
use std::io::{self, IsTerminal, Write};

pub fn help() -> Result<(), String> {
    println!("LinuxCraft\n");
    #[cfg(feature = "gui")]
    println!("  linuxcraft --gui                 Open the desktop app");
    println!(
        "  linuxcraft --terminal            Open the interactive menu
  linuxcraft info                  Print a system report
  linuxcraft list [search terms]   Find available tasks
  linuxcraft plan ID ...           Preview commands
  linuxcraft run ID ...            Run tasks after review

Example: linuxcraft plan firefox ripgrep"
    );
    Ok(())
}

fn prompt(label: &str) -> Result<Option<String>, String> {
    print!("{label}");
    io::stdout().flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    let count = io::stdin()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    Ok((count > 0).then(|| line.trim().to_owned()))
}

pub fn inspect(step: &Step) -> Result<String, String> {
    if step.mode == Mode::Interactive {
        return Err("Open a terminal to run this command.".into());
    }
    let result = step
        .command()
        .output()
        .map_err(|e| format!("{}: {e}", step.program))?;
    let mut output = String::from_utf8_lossy(&result.stdout).trim().to_owned();
    let error = String::from_utf8_lossy(&result.stderr);
    if !error.is_empty() {
        output.push('\n');
        output.push_str(error.trim());
    }
    if let Some(message) = step.empty_result(result.status.code(), &output) {
        return Ok(message.into());
    }
    if !result.status.success() || (step.program == "hyprctl" && output.trim() != "ok") {
        return Err(format!("{} ({})\n{}", step.line(), result.status, output));
    }
    if step.mode == Mode::Tweak {
        return step.verify_tweak();
    }
    if output.is_empty() {
        output = if step.program == "systemctl" {
            "No failed units."
        } else {
            "Done."
        }
        .into();
    }
    Ok(output)
}

pub const CANCELLED: &str = "Cancelled. No commands ran.";
pub const CANCEL_CODE: u8 = 125;

fn execute(steps: &[Step]) -> Result<(), String> {
    println!("\n{}\n", preview(steps));
    if steps.iter().any(|s| s.args == ["paccache", "-r"]) {
        println!(
            "This permanently deletes old package archives. Only the last three versions per package will remain."
        );
    }
    if steps.iter().any(|s| s.mode != Mode::Inspect) {
        if !io::stdin().is_terminal() {
            return Err("Changes require an interactive terminal.".into());
        }
        if !prompt("Apply these changes? [y/N] ")?
            .is_some_and(|s| matches!(s.to_ascii_lowercase().as_str(), "y" | "yes"))
        {
            return Err(CANCELLED.into());
        }
    }
    for step in steps {
        if step.mode == Mode::Interactive {
            println!("$ {}", step.line());
            let status = step
                .command()
                .status()
                .map_err(|e| format!("{}: {e}", step.program))?;
            if !status.success() {
                return Err(format!("{} failed ({status}).", step.line()));
            }
        } else {
            println!("{}\n", inspect(step)?);
        }
    }
    Ok(())
}

fn list(items: &[Item], query: &str) {
    let mut found = false;
    for page in Page::ALL {
        let mut group = items
            .iter()
            .filter(|i| i.page == page && i.matches(query))
            .peekable();
        if group.peek().is_none() {
            continue;
        }
        found = true;
        println!("\n{}", page.title());
        for item in group {
            println!(
                "  {:<20} {}  {}{}",
                item.id,
                item.title,
                item.detail,
                if item.installed { "  [installed]" } else { "" }
            );
        }
    }
    if !found {
        println!("No matching tasks.")
    }
}

fn selection<'a>(rows: &[&'a Item], line: &str) -> Result<Vec<&'a str>, String> {
    line.split_whitespace()
        .map(|word| {
            word.parse::<usize>()
                .ok()
                .and_then(|n| n.checked_sub(1))
                .and_then(|n| rows.get(n))
                .map(|item| item.id)
                .ok_or_else(|| format!("Invalid selection: {word}"))
        })
        .collect()
}

fn menu() -> Result<(), String> {
    if !io::stdin().is_terminal() {
        return help();
    }
    let color = io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    let (accent, reset) = if color {
        ("\x1b[1;38;5;215m", "\x1b[0m")
    } else {
        ("", "")
    };
    let mut system = System::detect();
    let mut items = catalog(&system);
    loop {
        println!(
            "\n{accent}LinuxCraft{reset}    {}  /  {}\n",
            system.distro, system.desktop
        );
        for (i, page) in Page::ALL.iter().enumerate() {
            println!("  {accent}{}{reset}   {}", i + 1, page.title())
        }
        let Some(key) = prompt("\nSection, /search, r to refresh or q to quit > ")? else {
            return Ok(());
        };
        let visible: Vec<_> = match key.as_str() {
            "q" => return Ok(()),
            "r" => {
                system = System::detect();
                items = catalog(&system);
                continue;
            }
            "1" => {
                println!("\n{}", system.report());
                continue;
            }
            s if s.starts_with('/') => items.iter().filter(|i| i.matches(&s[1..])).collect(),
            s => {
                let Some(page) = s
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1))
                    .and_then(|n| Page::ALL.get(n))
                else {
                    continue;
                };
                items.iter().filter(|i| i.page == *page).collect()
            }
        };
        if visible.is_empty() {
            println!("No matching tasks for this system.");
            continue;
        }
        for (n, item) in visible.iter().enumerate() {
            println!(
                "  {accent}{:>2}{reset}  {:<24} {}{}",
                n + 1,
                item.title,
                item.detail,
                if item.installed { "  [installed]" } else { "" }
            );
        }
        let Some(line) = prompt("\nTask numbers separated by spaces, or Enter to go back > ")?
        else {
            return Ok(());
        };
        if line.is_empty() {
            continue;
        }
        match selection(&visible, &line)
            .and_then(|ids| plan(&items, &ids))
            .and_then(|steps| execute(&steps))
        {
            Ok(()) => (),
            Err(e) => eprintln!("{e}"),
        }
        system = System::detect();
        items = catalog(&system);
    }
}

pub fn run(args: &[String]) -> Result<(), String> {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] | ["--terminal" | "--terminal-only" | "--tui" | "-t"] => menu(),
        ["info"] => {
            println!("{}", System::detect().report());
            Ok(())
        }
        ["list", words @ ..] => {
            list(&catalog(&System::detect()), &words.join(" "));
            Ok(())
        }
        ["plan", ids @ ..] => {
            println!("{}", preview(&plan(&catalog(&System::detect()), ids)?));
            Ok(())
        }
        ["run", ids @ ..] => execute(&plan(&catalog(&System::detect()), ids)?),
        ["--review", ids @ ..] => {
            let result = plan(&catalog(&System::detect()), ids).and_then(|steps| execute(&steps));
            if let Err(message) = &result {
                eprintln!("{message}")
            }
            prompt("\nPress Enter to return to LinuxCraft. ")?;
            result
        }
        _ => Err("Unknown arguments. Run linuxcraft --help.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_menu_selection() {
        for input in ["0", "-1", "bad", "1 0", "1"] {
            assert!(selection(&[], input).is_err())
        }
    }
    #[test]
    fn never_runs_interactive_commands_in_the_viewer() {
        let step = Step {
            program: "false",
            args: vec![],
            mode: Mode::Interactive,
        };
        assert_eq!(
            inspect(&step).unwrap_err(),
            "Open a terminal to run this command."
        );
    }
}
