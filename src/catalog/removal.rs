// Made by Nordan
use super::{Item, Manager, Mode, Page, Step, apps};
use std::process::Command;

// Only these catalog IDs can be removed. New catalog entries stay protected until listed here.
// Desktop parts, services, drivers, shells, terminals, toolchains, fonts, filesystem and
// backup tools are left out on purpose.
#[rustfmt::skip]
const REMOVABLE: &[&str] = &[
    // Web
    "aria2", "chromium", "falkon", "filezilla", "firefox", "nextcloud-client", "qbittorrent",
    "qutebrowser", "syncthing", "thunderbird", "torbrowser-launcher", "transmission-gtk", "yt-dlp",
    // Media
    "ardour", "audacious", "audacity", "blender", "darktable", "digikam", "easyeffects", "elisa",
    "gimp", "gwenview", "handbrake", "inkscape", "kdenlive", "kodi", "krita", "mpv", "obs-studio",
    "pavucontrol", "qpwgraph", "rawtherapee", "shotcut", "strawberry", "vlc",
    // Work
    "calibre", "simple-scan", "evince", "flameshot", "geany", "ghostwriter", "gnucash", "kate",
    "kcalc", "keepassxc", "libreoffice-fresh", "mousepad", "obsidian", "okular", "scribus",
    "spectacle", "xournalpp", "zathura", "zathura-pdf-poppler",
    // Development
    "code", "git-delta", "deno", "gitg", "github-cli", "gitui", "hyperfine", "lazygit", "neovim",
    "ripgrep", "shellcheck", "zed",
    // Utilities
    "btop", "fastfetch", "flatseal", "htop", "inxi", "ncdu",
    // Chat
    "discord", "element-desktop", "fractal", "konversation", "mumble", "signal-desktop",
    "telegram-desktop", "weechat",
    // Gaming
    "0ad", "dolphin-emu", "dosbox", "luanti", "lutris", "mangohud", "ppsspp", "prismlauncher",
    "retroarch", "scummvm", "steam", "supertuxkart", "winetricks",
    // Containers
    "gnome-boxes", "virt-manager", "virt-viewer",
    // Shell
    "bat", "eza", "helix", "mc", "ranger", "tree", "yazi",
    // Desktop and appearance
    "ark", "gnome-disk-utility", "gnome-system-monitor", "gnome-tweaks", "kdeconnect",
    "font-manager", "lxappearance", "nwg-look",
    // Storage
    "bleachbit", "baobab", "duf", "dust", "filelight", "gparted", "partitionmanager",
    // Network
    "remmina",
];

// Alternative package names that the catalog resolves for removable IDs.
const ALIASES: &[(Manager, &str)] = &[
    (Manager::Apt, "firefox-esr"),
    (Manager::Dnf, "ardour9"),
    (Manager::Dnf, "ardour8"),
    (Manager::Dnf, "elisa-player"),
    (Manager::Dnf, "kde-partitionmanager"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Native(Manager),
    Flatpak,
}

impl Source {
    fn allows(self, package: &str) -> bool {
        match self {
            Self::Flatpak => {
                package.split('.').count() > 2
                    && package.split('.').all(|part| {
                        part.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                            && part
                                .chars()
                                .all(|c| c.is_ascii_alphanumeric() || "-_".contains(c))
                    })
            }
            // APT and DNF use a metapackage here. Removing it would leave LibreOffice in place.
            Self::Native(_) if matches!(package, "" | "libreoffice") => false,
            Self::Native(manager) => {
                ALIASES.contains(&(manager, package))
                    || apps::PACKAGES.iter().any(|&(_, id, _, deb, rpm)| {
                        let name = match manager {
                            Manager::Pacman => id,
                            Manager::Apt => deb,
                            Manager::Dnf => rpm,
                        };
                        name == package && REMOVABLE.contains(&id)
                    })
            }
        }
    }

    // Override user settings that skip the prompt, purge configuration or remove dependencies.
    fn removal(self, package: &'static str) -> Step {
        let (program, mut args) = match self {
            Self::Native(Manager::Pacman) => ("sudo", vec!["pacman", "-R"]),
            Self::Native(Manager::Apt) => (
                "sudo",
                vec![
                    "apt-get",
                    "remove",
                    "--no-assume-yes",
                    "--no-auto-remove",
                    "--no-purge",
                ],
            ),
            Self::Native(Manager::Dnf) => (
                "sudo",
                vec![
                    "dnf",
                    "--setopt=assumeyes=0",
                    "--setopt=clean_requirements_on_remove=0",
                    "remove",
                ],
            ),
            Self::Flatpak => ("flatpak", vec!["uninstall", "--user", "--app"]),
        };
        args.push(package);
        Step {
            mode: Mode::Interactive,
            program,
            args,
        }
    }
}

/// Builds the removal step without running anything. Call `preflight` before executing it.
pub(crate) fn plan(item: &Item) -> Result<Step, String> {
    if item.page != Page::Apps || item.step.mode != Mode::Interactive {
        return Err(format!("{} is not an application.", item.title));
    }
    if !item.installed {
        return Err(format!("{} is not installed.", item.title));
    }
    let (source, package) = match (item.step.program, item.step.args.as_slice()) {
        ("sudo", ["pacman", "-S", "--needed", package]) => {
            (Source::Native(Manager::Pacman), *package)
        }
        ("sudo", ["apt-get", "install", package]) => (Source::Native(Manager::Apt), *package),
        ("sudo", ["dnf", "install", package]) => (Source::Native(Manager::Dnf), *package),
        ("flatpak", ["install", "--user", "flathub", package]) if *package == item.id => {
            (Source::Flatpak, *package)
        }
        _ => {
            return Err(format!(
                "Could not identify the package for {}.",
                item.title
            ));
        }
    };
    if !source.allows(package) {
        return Err(format!(
            "LinuxCraft does not remove {}. The system or other software may rely on it.",
            item.title
        ));
    }
    Ok(source.removal(package))
}

/// Checks the live package database. Any failed or unclear check blocks the removal.
pub(crate) fn preflight(step: &Step) -> Result<(), String> {
    check(step, &query)
}

fn query(program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|error| format!("Could not run {program}. {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "The removal check failed in {program}.\n{}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    String::from_utf8(output.stdout).map_err(|_| format!("Could not read the {program} output."))
}

fn check(
    step: &Step,
    run: &impl Fn(&str, &[&str]) -> Result<String, String>,
) -> Result<(), String> {
    let source = match (step.program, step.args.first().copied()) {
        ("sudo", Some("pacman")) => Some(Source::Native(Manager::Pacman)),
        ("sudo", Some("apt-get")) => Some(Source::Native(Manager::Apt)),
        ("sudo", Some("dnf")) => Some(Source::Native(Manager::Dnf)),
        ("flatpak", _) => Some(Source::Flatpak),
        _ => None,
    };
    let (Some(source), Some(&package)) = (source, step.args.last()) else {
        return Err("This is not a removal task.".into());
    };
    if !source.allows(package)
        || step.mode != Mode::Interactive
        || step.args != source.removal(package).args
    {
        return Err("This is not a supported removal task.".into());
    }

    let missing = || format!("Could not confirm one installed copy of {package}.");
    let cascade = || format!("Removing {package} would change other packages.");
    match source {
        Source::Native(Manager::Pacman) => {
            let info = run("pacman", &["-Qi", package])?;
            // A query can also match a package that only provides this name.
            if field(&info, "Name") != Some(package) {
                return Err(missing());
            }
            if field(&info, "Required By") != Some("None") {
                return Err(cascade());
            }
        }
        Source::Native(Manager::Apt) => {
            let format = "-f=${Package}\\t${db:Status-Status}\\t${Essential}\\t${Protected}\\t${Priority}\\n";
            let info = run("dpkg-query", &["-W", format, package])?;
            let installed: Vec<Vec<&str>> = info
                .lines()
                .map(|line| line.split('\t').collect::<Vec<_>>())
                .filter(|fields| fields.get(1) == Some(&"installed"))
                .collect();
            let [fields] = installed.as_slice() else {
                return Err(missing());
            };
            let [name, _, essential, protected, priority] = fields.as_slice() else {
                return Err(missing());
            };
            if *name != package {
                return Err(missing());
            }
            if *essential == "yes"
                || *protected == "yes"
                || matches!(*priority, "required" | "important")
            {
                return Err(format!("The distribution marks {package} as important."));
            }
            let mut args = vec!["-s"];
            args.extend(&step.args[1..]);
            if !removes_only(&run("apt-get", &args)?, package) {
                return Err(cascade());
            }
        }
        Source::Native(Manager::Dnf) => {
            let names = run("rpm", &["-q", "--qf", "%{NAME}\\n", package])?;
            if !names.lines().eq([package]) {
                return Err(missing());
            }
            // Test mode checks dependencies without changing the RPM database.
            run("rpm", &["-e", "--test", package])?;
        }
        Source::Flatpak => {
            let list = run(
                "flatpak",
                &["list", "--user", "--app", "--columns=application"],
            )?;
            if list.lines().filter(|line| line.trim() == package).count() != 1 {
                return Err(missing());
            }
        }
    }
    Ok(())
}

fn field<'a>(info: &'a str, key: &str) -> Option<&'a str> {
    info.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.trim() == key)
        .map(|(_, value)| value.trim())
}

fn removes_only(simulation: &str, package: &str) -> bool {
    simulation
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let action = words.next()?;
            matches!(action, "Inst" | "Conf" | "Remv" | "Purg").then(|| (action, words.next()))
        })
        .eq([("Remv", Some(package))])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::applications;
    use crate::system::System;

    const MANAGERS: [Manager; 3] = [Manager::Pacman, Manager::Apt, Manager::Dnf];

    fn native(manager: Manager, packages: &[&str]) -> Vec<Item> {
        let system = System {
            packages: Some(packages.iter().map(|name| name.to_string()).collect()),
            ..System::default()
        };
        let mut items = Vec::new();
        applications(&system, &mut items, manager);
        items
    }

    fn remove(manager: Manager, id: &str, package: &str) -> Result<Step, String> {
        let items = native(manager, &[package]);
        plan(items.iter().find(|item| item.id == id).unwrap())
    }

    fn flatpak(id: &'static str) -> Item {
        Item {
            id,
            title: "App",
            page: Page::Apps,
            group: "Flathub",
            detail: String::new(),
            installed: true,
            step: Step {
                mode: Mode::Interactive,
                program: "flatpak",
                args: vec!["install", "--user", "flathub", id],
            },
        }
    }

    // Each reply is matched by program and first argument. Other calls fail.
    fn checked(step: &Step, replies: &[(&str, &str, &str)]) -> Result<(), String> {
        check(step, &|program, args| {
            replies
                .iter()
                .find(|reply| reply.0 == program && reply.1 == args[0])
                .map(|reply| reply.2.to_owned())
                .ok_or_else(|| format!("{program} failed"))
        })
    }

    #[test]
    fn builds_fixed_interactive_commands() {
        for (manager, package, line) in [
            (Manager::Pacman, "firefox", "sudo pacman -R firefox"),
            (
                Manager::Apt,
                "firefox-esr",
                "sudo apt-get remove --no-assume-yes --no-auto-remove --no-purge firefox-esr",
            ),
            (
                Manager::Dnf,
                "firefox",
                "sudo dnf --setopt=assumeyes=0 --setopt=clean_requirements_on_remove=0 remove firefox",
            ),
        ] {
            let step = remove(manager, "firefox", package).unwrap();
            assert_eq!(step.line(), line);
            assert_eq!(step.mode, Mode::Interactive);
        }
        assert_eq!(
            plan(&flatpak("org.gimp.GIMP")).unwrap().line(),
            "flatpak uninstall --user --app org.gimp.GIMP"
        );
    }

    #[test]
    fn resolves_installed_aliases() {
        for (id, package) in [
            ("ardour", "ardour9"),
            ("ardour", "ardour8"),
            ("elisa", "elisa-player"),
            ("partitionmanager", "kde-partitionmanager"),
        ] {
            let step = remove(Manager::Dnf, id, package).unwrap();
            assert_eq!(step.args.last(), Some(&package));
        }
    }

    #[test]
    fn allowlist_matches_the_catalog() {
        for (index, id) in REMOVABLE.iter().enumerate() {
            assert!(!REMOVABLE[..index].contains(id), "{id} is listed twice");
            assert!(apps::PACKAGES.iter().any(|row| row.1 == *id), "{id}");
        }
    }

    #[test]
    fn protects_system_packages() {
        for manager in MANAGERS {
            for mut item in native(manager, &[]) {
                item.installed = true;
                let protected = item.group == "Hardware"
                    || item.group == "Backups"
                    || [
                        "plasma-desktop",
                        "plasma-workspace",
                        "gnome-shell",
                        "hyprland",
                        "sddm",
                        "networkmanager",
                        "openssh",
                        "btrfs-progs",
                        "python",
                        "curl",
                        "flatpak",
                        "bluez",
                        "zsh",
                        "konsole",
                    ]
                    .contains(&item.id);
                if protected {
                    assert!(plan(&item).is_err(), "{manager:?} {}", item.id);
                }
            }
        }
        assert!(remove(Manager::Apt, "libreoffice-fresh", "libreoffice").is_err());
    }

    #[test]
    fn rejects_missing_apps_and_unexpected_steps() {
        assert!(remove(Manager::Pacman, "firefox", "git").is_err());

        let mut item = flatpak("org.gimp.GIMP");
        item.page = Page::Updates;
        assert!(plan(&item).is_err());

        let mut item = flatpak("org.gimp.GIMP");
        item.step.args[1] = "--system";
        assert!(plan(&item).is_err());

        for id in ["--all", "org.gimp", "org.gimp.GIMP;id", "org..GIMP"] {
            assert!(plan(&flatpak(id)).is_err(), "{id}");
        }
    }

    #[test]
    fn preflight_rejects_altered_steps() {
        let step = remove(Manager::Pacman, "firefox", "firefox").unwrap();
        for args in [
            vec![],
            vec!["pacman", "-Rc", "firefox"],
            vec!["pacman", "-R", "--noconfirm", "firefox"],
            vec!["pacman", "-R", "gimp", "firefox"],
            vec!["pacman", "-R", "systemd"],
        ] {
            let altered = Step {
                args,
                ..step.clone()
            };
            let error = check(&altered, &|_, _| panic!("Queried an unsupported step")).unwrap_err();
            assert!(error.contains("removal task"), "{error}");
        }
    }

    #[test]
    fn preflight_checks_pacman_dependents() {
        let step = remove(Manager::Pacman, "firefox", "firefox").unwrap();
        for (info, allowed) in [
            ("Name            : firefox\nRequired By     : None", true),
            ("Name            : firefox\nRequired By     : addon", false),
            ("Name            : other\nRequired By     : None", false),
            ("Name            : firefox", false),
            ("", false),
        ] {
            let result = checked(&step, &[("pacman", "-Qi", info)]);
            assert_eq!(result.is_ok(), allowed, "{info}");
        }
        assert!(checked(&step, &[]).is_err());
    }

    #[test]
    fn preflight_checks_apt_state_and_simulation() {
        let step = remove(Manager::Apt, "firefox", "firefox").unwrap();
        let state = "firefox\tinstalled\t\t\toptional\n";
        let simulation = "Reading package lists...\nRemv firefox [1.0]\n";
        for (info, output, allowed) in [
            (state, simulation, true),
            ("firefox\tconfig-files\t\t\toptional", simulation, false),
            ("firefox\tinstalled\tyes\t\toptional", simulation, false),
            ("firefox\tinstalled\t\tyes\toptional", simulation, false),
            ("firefox\tinstalled\t\t\timportant", simulation, false),
            (state.repeat(2).as_str(), simulation, false),
            (state, "Remv desktop [1]\nRemv firefox [1]", false),
            (state, "Remv firefox [1]\nInst other (1)", false),
            (state, "Purg firefox [1]", false),
            (state, "Remv firefox:i386 [1]", false),
            (state, "", false),
        ] {
            let result = checked(
                &step,
                &[("dpkg-query", "-W", info), ("apt-get", "-s", output)],
            );
            assert_eq!(result.is_ok(), allowed, "{info} {output}");
        }
        assert!(checked(&step, &[("dpkg-query", "-W", state)]).is_err());
    }

    #[test]
    fn preflight_checks_rpm_and_flatpak() {
        let step = remove(Manager::Dnf, "firefox", "firefox").unwrap();
        let test = ("rpm", "-e", "");
        assert!(checked(&step, &[("rpm", "-q", "firefox\n"), test]).is_ok());
        assert!(checked(&step, &[("rpm", "-q", "firefox\nfirefox\n"), test]).is_err());
        assert!(checked(&step, &[("rpm", "-q", "firefox\n")]).is_err());

        let step = plan(&flatpak("org.gimp.GIMP")).unwrap();
        for (list, allowed) in [
            ("org.gimp.GIMP\norg.kde.krita\n", true),
            ("org.gimp.GIMP\norg.gimp.GIMP\n", false),
            ("org.gimp.GIMP.Plugin\n", false),
            ("", false),
        ] {
            let result = checked(&step, &[("flatpak", "list", list)]);
            assert_eq!(result.is_ok(), allowed, "{list}");
        }
    }
}
