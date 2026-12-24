// Made by Nordan
use crate::system::{Manager, System};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    io::{self, IsTerminal},
    process::{Command, Stdio},
};

// Linux guarantees 128 KiB for arguments and the environment together.
const BATCH: usize = 96 * 1024;
const PACMAN: &[&str] = &["pacman", "-S"];
const APT: &[&str] = &[
    "apt-get",
    "install",
    "--reinstall",
    "--no-assume-yes",
    "--no-remove",
    "--no-auto-remove",
    "--no-install-recommends",
];

type Query<'a> = &'a dyn Fn(&str, &[&str]) -> Result<String, String>;
type Sudo<'a> = &'a dyn Fn(&[&str]) -> Result<(), String>;

// Every target is name=version, so neither manager can pick a newer version.
#[derive(Debug, PartialEq)]
struct Plan {
    targets: Vec<String>,
    installed: usize,
}

/// Lists what would be reinstalled. Changes nothing.
pub fn preview(input: &str) -> Result<String, String> {
    let manager = supported(input)?;
    Ok(describe(manager, &read(manager, &query)?))
}

/// Call only in a terminal, after rechecking the preview and a typed confirmation.
pub fn apply(input: &str) -> Result<(), String> {
    let manager = supported(input)?;
    if !io::stdin().is_terminal() {
        return Err("Changes require an interactive terminal.".into());
    }
    reinstall(manager, &query, &sudo)
}

fn parse(input: &str) -> Result<Manager, String> {
    match input {
        "pacman" => Ok(Manager::Pacman),
        "apt" => Ok(Manager::Apt),
        _ => Err("Enter pacman or apt.".into()),
    }
}

// Debian also ships a game called pacman, so finding the program is not enough.
fn supported(input: &str) -> Result<Manager, String> {
    let manager = parse(input)?;
    if System::detect().manager != Some(manager) {
        return Err(format!("This system does not use {input}."));
    }
    Ok(manager)
}

fn query(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("Could not run {program}. {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "The package check failed in {program}.\n{}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    String::from_utf8(output.stdout).map_err(|_| format!("Could not read the {program} output."))
}

fn sudo(args: &[&str]) -> Result<(), String> {
    let mut cmd = Command::new("sudo");
    if args != ["-v"] {
        cmd.arg("-n");
    }
    let status = cmd
        .args(args)
        .status()
        .map_err(|e| format!("Could not run sudo. {e}"))?;
    if !status.success() {
        return Err(format!("{} stopped ({status}).", args[0]));
    }
    Ok(())
}

fn check(target: &str) -> Result<(), String> {
    if target.len() > 1024
        || !target.starts_with(|c: char| c.is_ascii_alphanumeric() || "@_".contains(c))
        || !target.bytes().all(|c| c.is_ascii_graphic())
    {
        return Err("The package list contains an unexpected entry.".into());
    }
    Ok(())
}

fn batches(targets: &[String]) -> Vec<&[String]> {
    let (mut groups, mut start, mut size) = (Vec::new(), 0, 0);
    for (i, target) in targets.iter().enumerate() {
        // Each argument also needs a terminator and a pointer.
        let cost = target.len() + 1 + size_of::<usize>();
        if size + cost > BATCH && i > start {
            groups.push(&targets[start..i]);
            (start, size) = (i, 0);
        }
        size += cost;
    }
    if start < targets.len() {
        groups.push(&targets[start..]);
    }
    groups
}

fn read(manager: Manager, query: Query) -> Result<Plan, String> {
    let mut targets = Vec::new();
    let installed = if manager == Manager::Apt {
        let format = "-f=${db:Status-Status}\\t${binary:Package}=${Version}\\n";
        let mut list = Vec::new();
        for line in query("dpkg-query", &["-W", format])?.lines() {
            match line.split_once('\t') {
                Some(("installed", target)) => {
                    check(target)?;
                    list.push(target.to_owned());
                }
                Some(("config-files" | "not-installed", _)) => (),
                _ => return Err("Finish interrupted package changes before reinstalling.".into()),
            }
        }
        let installed = list.len();
        // APT reads a trailing plus or minus as an action.
        list.retain(|target| !target.ends_with(['+', '-']));
        for group in batches(&list) {
            let mut args = vec!["-s"];
            args.extend(&APT[1..]);
            args.extend(group.iter().map(String::as_str));
            for line in query("apt-get", &args)?.lines() {
                targets.extend(simulated(line)?);
            }
        }
        installed
    } else {
        let repository = query("pacman", &["-Sl"])?;
        let offered: HashSet<_> = repository
            .lines()
            .filter_map(|line| {
                let mut words = line.split_whitespace().skip(1);
                Some((words.next()?, words.next()?))
            })
            .collect();
        let list = query("pacman", &["-Q"])?;
        for line in list.lines() {
            let (name, version) = line
                .split_once(' ')
                .ok_or("Could not read the pacman package list.")?;
            if offered.contains(&(name, version)) {
                targets.push(format!("{name}={version}"));
            }
        }
        list.lines().count()
    };
    for target in &targets {
        check(target)?;
    }
    targets.sort_unstable();
    targets.dedup();
    if targets.is_empty() {
        return Err("No repository has the installed package versions.".into());
    }
    Ok(Plan { targets, installed })
}

// APT omits packages it cannot download. Anything except the same version is an error.
fn simulated(line: &str) -> Result<Option<String>, String> {
    let mut words = line.split_whitespace();
    let same = match words.next() {
        Some("Inst") => (|| {
            let name = words.next()?;
            let old = words.next()?.strip_prefix('[')?.strip_suffix(']')?;
            (words.next()?.strip_prefix('(')? == old).then(|| format!("{name}={old}"))
        })(),
        Some("Remv" | "Purg") => None,
        _ => return Ok(None),
    };
    same.map(Some)
        .ok_or_else(|| format!("APT would change other packages.\n{line}"))
}

fn describe(manager: Manager, plan: &Plan) -> String {
    let (name, prompts) = if manager == Manager::Apt {
        (
            "APT",
            "APT may start without asking again. Automatically installed packages stay marked as automatic.",
        )
    } else {
        ("pacman", "pacman asks before each command.")
    };
    let list = plan.targets.join("\n") + "\n";
    format!(
        "High risk. Downloads and reinstalls the packages below with {name}. Versions stay the same and repository data is not refreshed. Packages are skipped if no repository has the installed version. Changed configuration files stay, but other edits to packaged files are lost. {prompts}\n\nPackages    {} of {}\nSkipped     {}\nCommands    {}\nSHA-256     {:x}\n\n{list}",
        plan.targets.len(),
        plan.installed,
        plan.installed.saturating_sub(plan.targets.len()),
        batches(&plan.targets).len(),
        Sha256::digest(&list),
    )
}

fn reinstall(manager: Manager, query: Query, sudo: Sudo) -> Result<(), String> {
    let approved = read(manager, query)?;
    sudo(&["-v"]).map_err(|_| "Could not get administrator access.")?;
    let plan = read(manager, query)?;
    if plan != approved {
        return Err("The package list changed during authorization. Review it again.".into());
    }
    let groups = batches(&plan.targets);
    for (done, group) in groups.iter().enumerate() {
        let progress = |e| format!("{e}\nFinished {done} of {} commands.", groups.len());
        if done > 0 && read(manager, query).map_err(progress)? != plan {
            return Err(progress(
                "The package list changed. Review it again.".into(),
            ));
        }
        println!(
            "Command {} of {}. Reinstalling {} packages.",
            done + 1,
            groups.len(),
            group.len()
        );
        let apt = manager == Manager::Apt;
        let mut args = if apt { APT } else { PACMAN }.to_vec();
        args.extend(group.iter().map(String::as_str));
        let result = if apt {
            let before = automatic(query).map_err(progress)?;
            let result = sudo(&args);
            // Restore marks even after a partial failure.
            match (result, restore(&before, group, query, sudo)) {
                (Err(first), Err(second)) => Err(format!("{first}\n{second}")),
                (first, second) => first.and(second),
            }
        } else {
            sudo(&args)
        };
        result.map_err(progress)?;
    }
    Ok(())
}

fn automatic(query: Query) -> Result<HashSet<String>, String> {
    let list = query("apt-mark", &["showauto"])?;
    Ok(list.lines().map(str::to_owned).collect())
}

fn restore(
    before: &HashSet<String>,
    group: &[String],
    query: Query,
    sudo: Sudo,
) -> Result<(), String> {
    let after =
        automatic(query).map_err(|e| format!("Could not check automatic package marks. {e}"))?;
    let mut args = vec!["apt-mark", "auto"];
    args.extend(
        group
            .iter()
            .filter_map(|target| target.split_once('='))
            .map(|(name, _)| name)
            .filter(|name| before.contains(*name) && !after.contains(*name)),
    );
    if args.len() == 2 {
        return Ok(());
    }
    sudo(&args).map_err(|e| {
        format!(
            "{e}\nRestore the automatic marks with this command.\nsudo {}",
            args.join(" ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    const DPKG: &str = "installed\tbash=5.2-1\ninstalled\tlibc6:amd64=2.36-9\ninstalled\tlocal=1\nconfig-files\told=1\n";
    const SIMULATION: &str = "Reinstallation of local is not possible, it cannot be downloaded.\nInst libc6 [2.36-9] (2.36-9 Debian:12/stable [amd64])\nInst bash [5.2-1] (5.2-1 Debian:12/stable [amd64])\nConf bash (5.2-1 Debian:12/stable [amd64])\n";

    fn apt(program: &str, args: &[&str]) -> Result<String, String> {
        match program {
            "dpkg-query" => Ok(DPKG.into()),
            "apt-get" => {
                assert_eq!(args[0], "-s");
                assert_eq!(args[1..APT.len()], APT[1..]);
                assert!(args.ends_with(&["bash=5.2-1", "libc6:amd64=2.36-9", "local=1"]));
                Ok(SIMULATION.into())
            }
            _ => panic!("Unexpected query: {program}"),
        }
    }

    #[test]
    fn accepts_only_known_managers_and_safe_entries() {
        assert_eq!(parse("pacman"), Ok(Manager::Pacman));
        assert_eq!(parse("apt"), Ok(Manager::Apt));
        for input in ["", "dnf", "APT", "apt bash", "--help"] {
            assert!(parse(input).is_err());
        }
        assert!(check("g++:i386=4:12.2~rc1+b1").is_ok());
        for target in ["", "-y", "a b=1", "a=1\n", "~i", "?all", "a\u{a0}=1"] {
            assert!(check(target).is_err());
        }
    }

    #[test]
    fn pacman_keeps_only_versions_the_repositories_offer() {
        let run = |_: &str, args: &[&str]| -> Result<String, String> {
            Ok(match args {
                ["-Sl"] => "core bash 5.2-1 [installed]\ncore linux 7-1 [installed: 6-1]\ntesting zlib 2-1\nextra zlib 1:1-1 [installed]\nextra vim 9-1\n",
                ["-Q"] => "bash 5.2-1\nlinux 6-1\nyay 12-1\nzlib 1:1-1\n",
                _ => panic!("Unexpected query: {args:?}"),
            }
            .into())
        };
        let plan = read(Manager::Pacman, &run).unwrap();
        assert_eq!(plan.targets, ["bash=5.2-1", "zlib=1:1-1"]);
        assert_eq!(plan.installed, 4);
        assert!(read(Manager::Pacman, &|_, _| Ok(String::new())).is_err());
    }

    #[test]
    fn apt_uses_the_simulated_reinstall_list() {
        let plan = read(Manager::Apt, &apt).unwrap();
        assert_eq!(plan.targets, ["bash=5.2-1", "libc6=2.36-9"]);
        assert_eq!(plan.installed, 3);
        let broken = |_: &str, _: &[&str]| Ok("half-configured\tbash=1\n".into());
        assert!(read(Manager::Apt, &broken).is_err());
    }

    #[test]
    fn apt_rejects_upgrades_new_packages_and_removals() {
        for line in [
            "Inst bash [1] (2 Debian:12 [amd64])",
            "Inst new (1 Debian:12 [amd64])",
            "Inst bash",
            "Remv bash [1]",
            "Purg bash [1]",
        ] {
            assert!(simulated(line).is_err(), "{line}");
        }
        assert_eq!(simulated("Conf bash (1 Debian:12 [amd64])"), Ok(None));
    }

    #[test]
    fn batches_keep_order_and_stay_below_the_limit() {
        let targets: Vec<_> = (0..9000).map(|n| format!("package-{n:05}=1.0-1")).collect();
        let groups = batches(&targets);
        assert!(groups.len() > 1);
        assert_eq!(groups.concat(), targets);
        for group in groups {
            assert!(group.iter().map(|t| t.len() + 9).sum::<usize>() <= BATCH);
        }
        assert!(batches(&[]).is_empty());
    }

    #[test]
    fn preview_shows_the_count_and_a_stable_hash() {
        let plan = |targets: &[&str]| Plan {
            targets: targets.iter().map(|t| t.to_string()).collect(),
            installed: 3,
        };
        let text = describe(Manager::Pacman, &plan(&["a=1", "b=1"]));
        assert!(text.contains("Packages    2 of 3\nSkipped     1\nCommands    1\n"));
        assert!(text.contains(&format!("{:x}", Sha256::digest("a=1\nb=1\n"))));
        assert!(text.ends_with("\n\na=1\nb=1\n"));
        assert_eq!(text, describe(Manager::Pacman, &plan(&["a=1", "b=1"])));
        assert_ne!(text, describe(Manager::Pacman, &plan(&["a=1", "b=2"])));
    }

    #[test]
    fn apt_restores_lost_marks_after_success_and_failure() {
        for fails in [false, true] {
            let (installed, calls) = (Cell::new(false), RefCell::new(Vec::new()));
            let run = |program: &str, args: &[&str]| {
                if program != "apt-mark" {
                    return apt(program, args);
                }
                Ok(if installed.get() {
                    "other\n"
                } else {
                    "libc6\nother\n"
                }
                .into())
            };
            let root = |args: &[&str]| {
                calls.borrow_mut().push(args.join(" "));
                if args[0] == "apt-get" {
                    installed.set(true);
                    if fails {
                        return Err("apt-get stopped.".into());
                    }
                }
                Ok(())
            };
            assert_eq!(reinstall(Manager::Apt, &run, &root).is_err(), fails);
            assert_eq!(
                *calls.borrow(),
                [
                    "-v".to_owned(),
                    format!("{} bash=5.2-1 libc6=2.36-9", APT.join(" ")),
                    "apt-mark auto libc6".into(),
                ]
            );
        }
    }

    #[test]
    fn a_changed_list_stops_later_commands() {
        let list = |version: &str, prefix: &str| -> String {
            (0..9000)
                .map(|n| format!("{prefix}package-{n:05} {version}\n"))
                .collect()
        };
        let (version, calls) = (Cell::new("1-1"), Cell::new(0));
        let run = |_: &str, args: &[&str]| {
            Ok(list(
                version.get(),
                if args == ["-Sl"] { "core " } else { "" },
            ))
        };
        let root = |args: &[&str]| {
            if args[0] == "pacman" {
                assert_eq!(args[..3], ["pacman", "-S", "package-00000=1-1"]);
                calls.set(calls.get() + 1);
                version.set("2-1");
            }
            Ok(())
        };
        let error = reinstall(Manager::Pacman, &run, &root).unwrap_err();
        assert!(error.contains("Finished 1 of"));
        assert_eq!(calls.get(), 1);
    }
}
