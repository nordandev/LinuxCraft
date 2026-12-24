// Made by Nordan
use crate::catalog::{Item, Mode, Page, Step, catalog, plan, preview};
use crate::system::System;
use std::io::{self, IsTerminal, Write};

pub fn help() -> Result<(), String> {
    println!("LinuxCraft\n");
    #[cfg(feature = "gui")]
    println!(
        "  linuxcraft --gui                 Open the desktop app\n  linuxcraft advanced [ID INPUT]   List tasks or review one. Add --apply to confirm in a terminal.\n  linuxcraft --mcp --allow-review  Let a client request local confirmation of apps and desktop switches\n  linuxcraft --mcp                 Serve catalog and plan tools over stdio\n  linuxcraft --mcp --allow-checks  Also share memory, CPU and boot checks"
    );
    println!(
        "  linuxcraft --terminal            Open the interactive menu
  linuxcraft info                  Print a system report
  linuxcraft list [search terms]   Find available tasks
  linuxcraft plan ID ...           Preview commands
  linuxcraft remove ID             Review removal of one installed app
  linuxcraft run ID ...            Run tasks after review

Example: linuxcraft plan firefox ripgrep"
    );
    Ok(())
}

pub(crate) fn prompt(label: &str) -> Result<Option<String>, String> {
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
    if step.program == "dnf"
        && step.args == ["needs-restarting", "--services"]
        && result.status.code() == Some(1)
        && error.trim().is_empty()
        && !output.is_empty()
        && output.lines().all(|l| l.trim().ends_with(".service"))
    {
        return Ok(output);
    }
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

fn execute_ids(items: &[Item], ids: &[&str], expected: Option<&str>) -> Result<(), String> {
    let steps = plan(items, ids)?;
    if expected.is_some_and(|text| preview(&steps) != text) {
        return Err("The commands changed after review. Refresh and review again.".into());
    }
    for item in items.iter().filter(|item| {
        ids.contains(&item.id) && item.page != Page::Apps && item.step.mode == Mode::Interactive
    }) {
        let label = if item.high_risk() { "HIGH RISK - " } else { "" };
        println!("{label}{}\n{}\n", item.title, item.detail);
    }
    execute(&steps)
}

fn execute(steps: &[Step]) -> Result<(), String> {
    if steps
        .first()
        .is_some_and(|step| step.program == "sudo" && step.args == ["-v"])
    {
        println!(
            "This plan validates sudo once. If access expires, the plan stops without prompting again."
        );
    }
    println!("\n{}\n", preview(steps));
    if steps.iter().any(|s| s.mode == Mode::Interactive) {
        println!(
            "Check the commands carefully. System changes may interrupt services or permanently remove data."
        );
    }
    if steps.iter().any(|s| s.args == ["paccache", "-r"]) {
        println!(
            "This permanently deletes old package archives. Only the last three versions per package will remain."
        );
    }
    if steps.iter().any(|s| s.mode != Mode::Inspect) {
        if !io::stdin().is_terminal() {
            return Err("Changes require an interactive terminal.".into());
        }
        if steps
            .iter()
            .any(|step| step.args.contains(&"kernel.split_lock_mitigate=0"))
        {
            if prompt("This changes scheduling for the whole machine. Type PAUSE to confirm > ")?
                .as_deref()
                != Some("PAUSE")
            {
                return Err(CANCELLED.into());
            }
        } else if steps
            .iter()
            .any(|step| step.args == ["reboot", "--firmware-setup"])
        {
            if prompt("This restarts immediately. Save your work and type RESTART to continue > ")?
                .as_deref()
                != Some("RESTART")
            {
                return Err(CANCELLED.into());
            }
        } else if !prompt("Apply these changes? [y/N] ")?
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
                item.risk_detail(),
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
                item.risk_detail(),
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
        match selection(&visible, &line).and_then(|ids| execute_ids(&items, &ids, None)) {
            Ok(()) => (),
            Err(e) => eprintln!("{e}"),
        }
        system = System::detect();
        items = catalog(&system);
    }
}

fn remove(id: &str, expected: Option<&str>) -> Result<(), String> {
    let items = catalog(&System::detect());
    let item = items
        .iter()
        .find(|i| i.id == id)
        .ok_or("This app is unavailable.")?;
    let step = crate::catalog::removal::plan(item)?;
    if expected.is_some_and(|line| step.line() != line) {
        return Err("The removal target changed. Review it again.".into());
    }
    crate::catalog::removal::preflight(&step)?;
    println!(
        "High risk. Remove {}? Review the package manager's removal list before confirming.",
        item.title
    );
    execute(&[step])
}

#[cfg(feature = "gui")]
pub fn custom_args(line: &str) -> Result<Vec<&str>, String> {
    let args: Vec<_> = line.split(' ').filter(|s| !s.is_empty()).collect();
    if line.len() > 2048
        || line
            .chars()
            .any(|c| c.is_control() || (!c.is_ascii() && c.is_whitespace()))
        || !args.first().is_some_and(|s| s.starts_with('/'))
    {
        return Err(
            "Enter an absolute program path and optional space-separated arguments.".into(),
        );
    }
    Ok(args)
}

#[cfg(feature = "gui")]
fn custom(line: &str) -> Result<(), String> {
    let args = custom_args(line)?;
    if !io::stdin().is_terminal() {
        return Err("Custom commands require a terminal.".into());
    }
    println!(
        "High risk. This runs a program with your permissions. Check all arguments.\n{args:?}"
    );
    if prompt("Type RUN to proceed > ")?.as_deref() != Some("RUN") {
        return Err(CANCELLED.into());
    }
    let result = std::process::Command::new(args[0])
        .args(&args[1..])
        .status()
        .map_err(|e| e.to_string())?;
    if !result.success() {
        return Err(format!("Program ended with {result}."));
    }
    Ok(())
}

fn reviewed(result: Result<(), String>) -> Result<(), String> {
    if let Err(message) = &result {
        eprintln!("{message}")
    }
    prompt("\nPress Enter to return to LinuxCraft. ")?;
    result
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
            let items = catalog(&System::detect());
            let steps = plan(&items, ids)?;
            for item in items
                .iter()
                .filter(|item| ids.contains(&item.id) && item.high_risk())
            {
                eprintln!("{} - {}", item.title, item.risk_detail());
            }
            println!("{}", preview(&steps));
            Ok(())
        }
        ["run", ids @ ..] => execute_ids(&catalog(&System::detect()), ids, None),
        ["remove", id] => remove(id, None),
        ["--review-remove", id, expected] => reviewed(remove(id, Some(expected))),
        #[cfg(feature = "gui")]
        ["--review-command", line] => reviewed(custom(line)),
        #[cfg(feature = "gui")]
        ["--review-advanced", id, input, digest] => {
            reviewed(crate::advanced::run(id, input, digest))
        }
        #[cfg(feature = "gui")]
        ["advanced"] => {
            for action in crate::advanced::ACTIONS {
                println!("{}", action.id);
            }
            Ok(())
        }
        #[cfg(feature = "gui")]
        ["advanced", id, input] => {
            if let Some(list) = crate::advanced::listing(id, input) {
                println!("{}", list()?);
                return Ok(());
            }
            let review = crate::advanced::find(id)
                .ok_or("Unknown advanced task.")?
                .review(input)?;
            println!("High risk. {}", review.description);
            Ok(())
        }
        #[cfg(feature = "gui")]
        ["advanced", id, input, "--apply"] => {
            let review = crate::advanced::find(id)
                .ok_or("Unknown advanced task.")?
                .review(input)?;
            crate::advanced::run(id, input, &review.digest())
        }
        #[cfg(feature = "gui")]
        ["--review-enroll", uuid] => reviewed(crate::admin::enroll(uuid)),
        #[cfg(feature = "gui")]
        ["--review-swap"] => reviewed(crate::admin::create_swap()),
        #[cfg(feature = "gui")]
        ["--review-scheduler", input, disk, current] => {
            reviewed(crate::admin::change_scheduler(input, disk, current))
        }
        #[cfg(feature = "gui")]
        ["--review-request", expected, ids @ ..] => reviewed((|| {
            if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
                return Err("MCP requests require a local terminal.".into());
            }
            let items = catalog(&System::detect());
            crate::mcp::reviewable(&items, ids)?;
            println!(
                "A local MCP client requested these changes. Cancel if you did not ask for them."
            );
            execute_ids(&items, ids, Some(expected))
        })()),
        ["--review-plan", expected, ids @ ..] => reviewed(execute_ids(
            &catalog(&System::detect()),
            ids,
            Some(expected),
        )),
        ["--review", ids @ ..] => reviewed(execute_ids(&catalog(&System::detect()), ids, None)),
        _ => Err("Unknown arguments. Run linuxcraft --help.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_changed_commands_before_execution() {
        let task = Item {
            id: "test",
            title: "Test",
            group: "Tests",
            detail: String::new(),
            installed: false,
            page: Page::Tweaks,
            step: Step {
                mode: Mode::Tweak,
                program: "missing-test-program",
                args: vec!["new"],
            },
        };
        let error = execute_ids(&[task], &["test"], Some("missing-test-program old")).unwrap_err();
        assert!(error.contains("changed after review"));
    }

    #[cfg(feature = "gui")]
    #[test]
    fn custom_commands_require_a_path_and_preserve_literal_arguments() {
        for line in [
            "",
            "echo hi",
            "./local",
            "/bin/test\n/bin/other",
            "/bin/test\0",
        ] {
            assert!(custom_args(line).is_err());
        }
        assert_eq!(
            custom_args("/bin/echo  * $HOME").unwrap(),
            ["/bin/echo", "*", "$HOME"]
        );
    }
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
