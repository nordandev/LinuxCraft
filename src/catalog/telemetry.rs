// Made by Nordan
use super::{Item, Mode, Page, Step, available};
use crate::system::{Manager, System};
use std::{fs, path::Path, process::Command};

type Name = &'static str;

const POPCON: Name = "/etc/popularity-contest.conf";
const DNF_OVERRIDES: Name = "/etc/dnf/repos.override.d/99-config_manager.repo";

struct Unit {
    id: Name,
    title: Name,
    note: Name,
    name: Name,
    user: bool,
    // These timers start from a vendor or global link that "disable" does not remove.
    mask: bool,
}

#[rustfmt::skip]
const UNITS: &[Unit] = &[
    Unit { id: "reporting-pkgstats", title: "Arch package statistics", note: "Sends the installed package list every week.", name: "pkgstats.timer", user: false, mask: true },
    Unit { id: "reporting-ostree", title: "Fedora Atomic system count", note: "Reports the age range of this installation.", name: "rpm-ostree-countme.timer", user: false, mask: true },
    Unit { id: "reporting-whoopsie", title: "Ubuntu crash uploads", note: "Sends approved crash reports to the Ubuntu Error Tracker.", name: "whoopsie.path", user: false, mask: false },
    Unit { id: "reporting-insights-upload", title: "Ubuntu Insights uploads", note: "Sends saved reports or opt-out notices for this account.", name: "ubuntu-insights-upload.timer", user: true, mask: true },
];

fn read(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn item(id: Name, title: Name, detail: String, mode: Mode, program: Name, args: Vec<Name>) -> Item {
    Item {
        id,
        page: Page::Diagnostics,
        group: "Reporting",
        title,
        detail,
        installed: false,
        step: Step {
            mode,
            program,
            args,
        },
    }
}

fn toggle(on: bool, note: &str) -> String {
    let (state, action) = if on {
        ("On", "Turn off")
    } else {
        ("Off", "Turn on")
    };
    format!("{state}  /  {action}. {note}")
}

// A masked unit keeps its LoadState after removal, so look for the packaged file.
fn has_unit(unit: &Unit) -> bool {
    let scope = if unit.user { "user" } else { "system" };
    ["/usr/lib/systemd", "/lib/systemd"]
        .iter()
        .any(|root| Path::new(root).join(scope).join(unit.name).is_file())
}

fn unit_status(unit: &Unit) -> Vec<Name> {
    let mut args = if unit.user { vec!["--user"] } else { vec![] };
    args.extend([
        "show",
        unit.name,
        "-p",
        "ActiveState,UnitFileState",
        "--no-pager",
    ]);
    args
}

fn unit_action(report: &str, mask: bool) -> Option<(bool, &'static [Name])> {
    let field = |key: &str| {
        report
            .lines()
            .filter_map(|line| line.split_once('='))
            .find(|(name, _)| *name == key)
            .map(|(_, value)| value.trim())
    };
    let active = field("ActiveState")? == "active";
    match field("UnitFileState")? {
        "masked" if !active => Some((false, &["unmask"])),
        "disabled" if !active => Some((false, &["enable", "--now"])),
        "static" | "masked" => Some((true, &["mask", "--now"])),
        "enabled" | "disabled" if mask => Some((true, &["mask", "--now"])),
        "enabled" | "disabled" => Some((true, &["disable", "--now"])),
        _ => None,
    }
}

fn unit_item(unit: &Unit, report: &str) -> Item {
    let Some((on, action)) = unit_action(report, unit.mask) else {
        return item(
            unit.id,
            unit.title,
            format!("Status not recognized. {}", unit.note),
            Mode::Inspect,
            "systemctl",
            unit_status(unit),
        );
    };
    let detail = if action == ["unmask"] {
        format!("Off  /  Allow again after a restart. {}", unit.note)
    } else {
        toggle(on, unit.note)
    };
    let (program, first) = if unit.user {
        ("systemctl", "--user")
    } else {
        ("sudo", "systemctl")
    };
    let mut args = vec![first];
    args.extend(action);
    args.push(unit.name);
    item(
        unit.id,
        unit.title,
        detail,
        Mode::Interactive,
        program,
        args,
    )
}

// The configuration is a shell file. The last assignment wins.
fn popcon(config: &str) -> Item {
    let state = config
        .lines()
        .filter_map(|line| line.trim().strip_prefix("PARTICIPATE="))
        .next_back()
        .map(|value| value.trim().trim_matches(['"', '\'']));
    let state = match state {
        Some("yes") => "On",
        Some("no") => "Off",
        _ => "Status not recognized",
    };
    item(
        "reporting-popcon",
        "Package popularity survey",
        format!("{state}  /  Reconfigure. Sends package usage every week."),
        Mode::Interactive,
        "sudo",
        vec!["dpkg-reconfigure", "popularity-contest"],
    )
}

fn abrt(output: Option<&str>) -> Item {
    let (id, title) = ("reporting-abrt", "Automatic ABRT reports");
    let note = "Sends crash traces without asking each time.";
    let on = match output.map(str::trim) {
        Some("enabled") => true,
        Some("disabled") => false,
        _ => {
            return item(
                id,
                title,
                format!("Status not recognized. {note}"),
                Mode::Inspect,
                "abrt-auto-reporting",
                vec![],
            );
        }
    };
    let next = if on { "disabled" } else { "enabled" };
    item(
        id,
        title,
        toggle(on, note),
        Mode::Interactive,
        "sudo",
        vec!["abrt-auto-reporting", next],
    )
}

// Without a saved choice Ubuntu skips the upload. Saving "false" would permit an opt-out notice.
fn insights(output: &str) -> Option<Item> {
    let on = match output.trim() {
        "linux: true" => true,
        "linux: false" => false,
        _ => return None,
    };
    let note = if on {
        "Ubuntu may still send an opt-out notice while uploads are on."
    } else {
        "Allows hardware and system reports for this account."
    };
    Some(item(
        "reporting-insights-consent",
        "Ubuntu Insights consent",
        toggle(on, note),
        Mode::Interactive,
        "ubuntu-insights",
        vec!["consent", "-s", if on { "false" } else { "true" }],
    ))
}

fn countme(dump: &str, overrides: &str) -> Option<Item> {
    let mut repos = dump.split("======== \"").skip(1).peekable();
    repos.peek()?;
    let on = repos.any(|repo| {
        let has = |option: &str| repo.lines().any(|line| line.trim() == option);
        has("enabled = 1") && has("countme = 1")
    });
    let (detail, mode, program, args) = if on {
        (
            "On  /  Turn off for current repositories. Adds an age range to one weekly request.",
            Mode::Interactive,
            "sudo",
            vec!["dnf5", "config-manager", "setopt", "*.countme=0"],
        )
    } else if overrides
        .lines()
        .any(|line| line.trim_start().starts_with("countme"))
    {
        (
            "Off  /  Restore repository defaults. Removes saved countme overrides.",
            Mode::Interactive,
            "sudo",
            vec!["dnf5", "config-manager", "unsetopt", "*.countme"],
        )
    } else {
        (
            "Off. No enabled repository uses countme.",
            Mode::Inspect,
            "dnf5",
            vec!["--dump-repo-config=*"],
        )
    };
    Some(item(
        "reporting-countme",
        "DNF system count",
        detail.into(),
        mode,
        program,
        args,
    ))
}

pub(super) fn add(items: &mut Vec<Item>, system: &System) {
    if available("systemctl") {
        for unit in UNITS.iter().filter(|unit| has_unit(unit)) {
            if unit.id == "reporting-ostree" && !Path::new("/run/ostree-booted").exists() {
                continue;
            }
            let report = read("systemctl", &unit_status(unit)).unwrap_or_default();
            items.push(unit_item(unit, &report));
        }
    }
    let has_popcon = system
        .packages
        .as_ref()
        .is_some_and(|packages| packages.contains("popularity-contest"));
    if system.manager == Some(Manager::Apt) && has_popcon {
        items.push(popcon(&fs::read_to_string(POPCON).unwrap_or_default()));
    }
    if available("abrt-auto-reporting") {
        items.push(abrt(read("abrt-auto-reporting", &[]).as_deref()));
    }
    if available("ubuntu-insights") {
        items.extend(read("ubuntu-insights", &["consent"]).and_then(|s| insights(&s)));
    }
    // Opting out with ubuntu-report sends a notice, so only its local preview is available here.
    if available("ubuntu-report") {
        items.push(item(
            "reporting-ubuntu-report",
            "Ubuntu system report",
            "Show the report locally without sending it.".into(),
            Mode::Inspect,
            "ubuntu-report",
            vec!["show"],
        ));
    }
    if system.manager == Some(Manager::Dnf) && available("dnf5") {
        let overrides = fs::read_to_string(DNF_OVERRIDES).unwrap_or_default();
        items.extend(
            read("dnf5", &["--dump-repo-config=*"]).and_then(|dump| countme(&dump, &overrides)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(id: &str) -> &'static Unit {
        UNITS.iter().find(|unit| unit.id == id).unwrap()
    }

    fn check(item: &Item, state: &str, mode: Mode, line: &str) {
        assert!(item.detail.starts_with(state), "{}", item.detail);
        assert_eq!(item.step.mode, mode);
        assert_eq!(item.step.line(), line);
    }

    #[test]
    fn units_use_reversible_commands_for_their_state() {
        for (id, active, file, state, line) in [
            (
                "reporting-pkgstats",
                "active",
                "static",
                "On",
                "sudo systemctl mask --now pkgstats.timer",
            ),
            (
                "reporting-pkgstats",
                "inactive",
                "masked",
                "Off  /  Allow again after a restart",
                "sudo systemctl unmask pkgstats.timer",
            ),
            (
                "reporting-ostree",
                "active",
                "enabled",
                "On",
                "sudo systemctl mask --now rpm-ostree-countme.timer",
            ),
            (
                "reporting-whoopsie",
                "active",
                "enabled",
                "On",
                "sudo systemctl disable --now whoopsie.path",
            ),
            (
                "reporting-whoopsie",
                "active",
                "disabled",
                "On",
                "sudo systemctl disable --now whoopsie.path",
            ),
            (
                "reporting-whoopsie",
                "inactive",
                "disabled",
                "Off",
                "sudo systemctl enable --now whoopsie.path",
            ),
            (
                "reporting-insights-upload",
                "active",
                "enabled",
                "On",
                "systemctl --user mask --now ubuntu-insights-upload.timer",
            ),
        ] {
            let report = format!("ActiveState={active}\nUnitFileState={file}\n");
            check(
                &unit_item(unit(id), &report),
                state,
                Mode::Interactive,
                line,
            );
        }
    }

    #[test]
    fn unknown_states_never_offer_changes() {
        for report in [
            "",
            "ActiveState=active",
            "ActiveState=inactive\nUnitFileState=",
            "ActiveState=inactive\nUnitFileState=masked-runtime",
        ] {
            check(
                &unit_item(unit("reporting-pkgstats"), report),
                "Status not recognized",
                Mode::Inspect,
                "systemctl show pkgstats.timer -p ActiveState,UnitFileState --no-pager",
            );
        }
        for output in [None, Some(""), Some("yes")] {
            check(
                &abrt(output),
                "Status not recognized",
                Mode::Inspect,
                "abrt-auto-reporting",
            );
        }
        for output in ["", "linux: maybe", "wsl_setup: true"] {
            assert!(insights(output).is_none());
        }
        assert!(countme("", "countme=0").is_none());
    }

    #[test]
    fn popcon_reads_the_last_choice_and_uses_debconf() {
        for (config, state) in [
            ("PARTICIPATE=\"yes\"", "On"),
            ("PARTICIPATE=yes\nPARTICIPATE='no'\n", "Off"),
            ("#PARTICIPATE=\"yes\"", "Status not recognized"),
            ("", "Status not recognized"),
        ] {
            check(
                &popcon(config),
                state,
                Mode::Interactive,
                "sudo dpkg-reconfigure popularity-contest",
            );
        }
    }

    #[test]
    fn abrt_and_insights_offer_the_opposite_state() {
        for (output, state, line) in [
            ("enabled\n", "On", "sudo abrt-auto-reporting disabled"),
            ("disabled\n", "Off", "sudo abrt-auto-reporting enabled"),
        ] {
            check(&abrt(Some(output)), state, Mode::Interactive, line);
        }
        for (output, state, line) in [
            ("linux: true\n", "On", "ubuntu-insights consent -s false"),
            ("linux: false\n", "Off", "ubuntu-insights consent -s true"),
        ] {
            check(&insights(output).unwrap(), state, Mode::Interactive, line);
        }
    }

    #[test]
    fn countme_ignores_disabled_repositories_and_restores_only_overrides() {
        let repo = |id: &str, enabled: u8, count: u8| {
            format!(
                "======== \"{id}\" repository configuration: ========\ncountme = {count}\nenabled = {enabled}\n"
            )
        };
        let on = repo("fedora", 1, 1) + &repo("updates-testing", 0, 1);
        check(
            &countme(&on, "").unwrap(),
            "On",
            Mode::Interactive,
            "sudo dnf5 config-manager setopt '*.countme=0'",
        );
        let off = repo("fedora", 1, 0) + &repo("updates-testing", 0, 1);
        check(
            &countme(&off, "[fedora]\ncountme=0\n").unwrap(),
            "Off",
            Mode::Interactive,
            "sudo dnf5 config-manager unsetopt '*.countme'",
        );
        check(
            &countme(&off, "[fedora]\nenabled=1\n").unwrap(),
            "Off",
            Mode::Inspect,
            "dnf5 '--dump-repo-config=*'",
        );
    }
}
