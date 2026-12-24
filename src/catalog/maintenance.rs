// Made by Nordan
use super::{Item, Mode, Page, Step, available};
use crate::system::{Manager, System};
use Mode::{Inspect, Interactive};
use Page::{Diagnostics, Storage, Updates};
use std::{fs, path::Path};

type Name = &'static str;

// Distribution names match the start of PRETTY_NAME.
const NEWS: &[(&str, Name)] = &[
    ("Arch Linux", "https://archlinux.org/news/"),
    ("EndeavourOS", "https://endeavouros.com/news/"),
    ("Manjaro", "https://forum.manjaro.org/c/announcements/11"),
    ("Debian", "https://www.debian.org/News/"),
    ("Ubuntu", "https://discourse.ubuntu.com/c/announcements"),
    ("Linux Mint", "https://blog.linuxmint.com/"),
    ("LMDE", "https://blog.linuxmint.com/"),
    ("Fedora", "https://fedoramagazine.org/"),
];

const APT_KEYRINGS: &[Name] = &[
    "debian-archive-keyring",
    "ubuntu-keyring",
    "linuxmint-keyring",
];
const RPM_KEYS: &[Name] = &[
    "fedora-gpg-keys",
    "centos-gpg-keys",
    "rocky-gpg-keys",
    "almalinux-gpg-keys",
];

// DNF 5 packages ship a dnf-automatic alias, so its own unit comes first.
const DNF_TIMERS: &[Name] = &[
    "dnf5-automatic.timer",
    "dnf-automatic-install.timer",
    "dnf-automatic.timer",
];

struct Host<'a> {
    tool: &'a dyn Fn(&str) -> bool,
    exists: &'a dyn Fn(&str) -> bool,
    dnf5: bool,
    residual: usize,
}

// Counts packages in the dpkg "rc" state.
fn residual(status: &str) -> usize {
    status
        .lines()
        .filter(|line| line.starts_with("Status: ") && line.ends_with(" config-files"))
        .count()
}

pub(super) fn add(items: &mut Vec<Item>, system: &System) {
    let apt = system.manager == Some(Manager::Apt);
    let host = Host {
        // Debian leaves sbin out of a regular user's PATH. sudo can still find these tools.
        tool: &|name| available(name) || Path::new("/usr/sbin").join(name).is_file(),
        exists: &|path| Path::new(path).exists(),
        dnf5: fs::canonicalize("/usr/bin/dnf").is_ok_and(|path| path.ends_with("dnf5")),
        residual: if apt {
            fs::read("/var/lib/dpkg/status")
                .map_or(0, |data| residual(&String::from_utf8_lossy(&data)))
        } else {
            0
        },
    };
    collect(items, system, &host);
}

fn collect(items: &mut Vec<Item>, system: &System, host: &Host) {
    let mut add = |page, group, id, title, detail: &str, mode, program, args: &[Name]| {
        items.push(Item {
            id,
            page,
            group,
            title,
            detail: detail.into(),
            installed: false,
            step: Step {
                mode,
                program,
                args: args.to_vec(),
            },
        });
    };
    let tool = host.tool;
    let exists = host.exists;
    let distro = |name: &str| system.distro.starts_with(name);
    let installed = |name: &str| {
        system
            .packages
            .as_ref()
            .is_some_and(|names| names.contains(name))
    };
    let fedora = distro("Fedora");
    let mint = distro("Linux Mint") || distro("LMDE");
    let ostree = exists("/run/ostree-booted") && tool("rpm-ostree");

    // A new session keeps graphical apps open after the review terminal closes.
    let detach = tool("setsid");

    let news = NEWS
        .iter()
        .find(|(name, _)| distro(name))
        .map(|(_, url)| *url)
        .or_else(|| (system.manager == Some(Manager::Pacman)).then_some(NEWS[0].1));
    if let Some(url) = news
        && detach
        && tool("xdg-open")
    {
        add(
            Updates,
            "System",
            "distro-news",
            "Distribution news",
            "Open the news page in your browser. Read it before confirming an upgrade.",
            Interactive,
            "setsid",
            &["--fork", "xdg-open", url],
        );
    }

    if system.manager.is_some() || ostree {
        if tool("snapper") && exists("/etc/snapper/configs/root") {
            add(
                Updates,
                "Snapshots",
                "snapper-snapshot",
                "Create a Snapper snapshot",
                "Save the root configuration's subvolume. Select this before system packages. Snapper's number cleanup can remove it later.",
                Interactive,
                "sudo",
                &[
                    "snapper",
                    "--config",
                    "root",
                    "create",
                    "--cleanup-algorithm",
                    "number",
                    "--description",
                    "LinuxCraft-before-update",
                ],
            );
        }
        if tool("timeshift")
            && (exists("/etc/timeshift/timeshift.json") || exists("/etc/timeshift.json"))
        {
            add(
                Updates,
                "Snapshots",
                "timeshift-snapshot",
                "Create a Timeshift snapshot",
                "Use your Timeshift settings. Select this before system packages. The first rsync snapshot can take a long time.",
                Interactive,
                "sudo",
                &[
                    "timeshift",
                    "--create",
                    "--comments",
                    "LinuxCraft-before-update",
                ],
            );
        }
    }

    if fedora && detach && (ostree || system.manager == Some(Manager::Dnf)) {
        let kde = system.desktop.to_ascii_lowercase().contains("kde");
        let discover = (
            "plasma-discover",
            "update",
            "Open Discover. If a new Fedora release is ready, it shows an upgrade notice.",
        );
        let software = (
            "gnome-software",
            "updates",
            "Open GNOME Software. If a new Fedora release is ready, the Updates page offers it.",
        );
        let order = if kde {
            [discover, software]
        } else {
            [software, discover]
        };
        if let Some((program, mode, detail)) = order.into_iter().find(|(name, ..)| tool(name)) {
            add(
                Updates,
                "Release",
                "release-upgrade",
                "Upgrade to a new Fedora release",
                detail,
                Interactive,
                "setsid",
                &["--fork", program, "--mode", mode],
            );
        }
    }

    if ostree {
        add(
            Updates,
            "System",
            "ostree-upgrade",
            "System image",
            "Download the latest image with rpm-ostree and use it from the next restart. rpm-ostree does not ask again.",
            Interactive,
            "sudo",
            &["rpm-ostree", "upgrade"],
        );
        add(
            Diagnostics,
            "Software",
            "ostree-status",
            "System image versions",
            "List the running, pending and previous rpm-ostree deployments.",
            Inspect,
            "rpm-ostree",
            &["status"],
        );
    }

    let Some(manager) = system.manager else {
        return;
    };

    if tool("needrestart") {
        add(
            Diagnostics,
            "Software",
            "restart-services",
            "Services using old libraries",
            "Choose which services needrestart should restart. Some restarts can end your session.",
            Interactive,
            "sudo",
            &["needrestart", "-r", "i"],
        );
    } else if manager == Manager::Dnf && host.dnf5 && installed("dnf5-plugins") {
        add(
            Diagnostics,
            "Software",
            "restart-services",
            "Services that need a restart",
            "List services older than their updated packages. DNF exits with status 1 if it finds any.",
            Inspect,
            "dnf",
            &["needs-restarting", "--services"],
        );
    } else if manager == Manager::Dnf && !host.dnf5 && installed("python3-dnf-plugins-core") {
        add(
            Diagnostics,
            "Software",
            "restart-services",
            "Services that need a restart",
            "List services that still use files from before an update. Needs administrator access to read all processes.",
            Interactive,
            "sudo",
            &["dnf", "needs-restarting", "--services"],
        );
    }

    match manager {
        Manager::Pacman => {
            if tool("pacman-key") {
                add(
                    Diagnostics,
                    "Package repair",
                    "reload-keys",
                    "Reload packaged signing keys",
                    "Import the keys from installed keyring packages. Works offline and keeps existing keys.",
                    Interactive,
                    "sudo",
                    &["pacman-key", "--populate"],
                );
                add(
                    Diagnostics,
                    "Package repair",
                    "refresh-keys",
                    "Refresh pacman signing keys",
                    "Download current keys from their owners' domains or a keyserver. This can take several minutes and some keys can fail.",
                    Interactive,
                    "sudo",
                    &["pacman-key", "--refresh-keys"],
                );
            }
        }
        Manager::Apt => {
            if installed("localepurge") && tool("dpkg-reconfigure") {
                add(
                    Storage,
                    "Languages",
                    "locale-policy",
                    "Choose translations to keep",
                    "High risk. Configure localepurge. Later package operations can remove translations and manuals for languages you leave unselected.",
                    Interactive,
                    "sudo",
                    &["dpkg-reconfigure", "localepurge"],
                );
            }
            let mut keys = vec!["apt-get", "--no-assume-yes", "reinstall"];
            keys.extend(APT_KEYRINGS.iter().filter(|name| installed(name)));
            if keys.len() > 3 {
                add(
                    Diagnostics,
                    "Package repair",
                    "refresh-keys",
                    "Reinstall archive signing keys",
                    "Restore the distribution's keyring packages. Keys for other repositories stay unchanged. APT may start without asking again.",
                    Interactive,
                    "sudo",
                    &keys,
                );
            }
            if host.residual > 0 {
                let noun = if host.residual == 1 {
                    "package"
                } else {
                    "packages"
                };
                add(
                    Storage,
                    "Packages",
                    "residual-configs",
                    "Leftover package settings",
                    &format!(
                        "{} removed {noun} left system configuration behind. Simulate the cleanup.",
                        host.residual
                    ),
                    Inspect,
                    "apt-get",
                    &["-s", "purge", "?config-files"],
                );
                add(
                    Storage,
                    "Packages",
                    "purge-residual",
                    "Purge leftover package settings",
                    "Permanently delete configuration left by removed packages. Some packages also delete their data. Review APT's list first.",
                    Interactive,
                    "sudo",
                    &["apt-get", "--no-assume-yes", "purge", "?config-files"],
                );
            }
            if mint {
                if detach && tool("mintupdate") {
                    add(
                        Updates,
                        "Automatic updates",
                        "automatic-updates",
                        "Configure automatic updates",
                        "Open Update Manager. Choose Edit, Preferences and Automation.",
                        Interactive,
                        "setsid",
                        &["--fork", "mintupdate"],
                    );
                }
                if tool("mintupgrade") {
                    add(
                        Updates,
                        "Release",
                        "release-upgrade",
                        "Upgrade to a new Mint release",
                        "Start Mint's upgrade tool and follow its checks. Back up your files and create a snapshot first.",
                        Interactive,
                        "sudo",
                        &["mintupgrade"],
                    );
                }
            } else {
                if installed("unattended-upgrades") && tool("dpkg-reconfigure") {
                    add(
                        Updates,
                        "Automatic updates",
                        "automatic-updates",
                        "Configure automatic updates",
                        "Turn unattended-upgrades on or off in its setup dialog. The default sources depend on the distribution.",
                        Interactive,
                        "sudo",
                        &["dpkg-reconfigure", "-plow", "unattended-upgrades"],
                    );
                }
                if distro("Ubuntu") && tool("do-release-upgrade") {
                    add(
                        Updates,
                        "Release",
                        "release-upgrade",
                        "Upgrade to a new Ubuntu release",
                        "Check for a release and review Ubuntu's upgrade prompts. Back up your files first. Exits with status 1 if none is available.",
                        Interactive,
                        "sudo",
                        &["do-release-upgrade"],
                    );
                }
            }
        }
        Manager::Dnf => {
            let mut keys = vec!["dnf", "--setopt=assumeyes=0", "reinstall"];
            keys.extend(RPM_KEYS.iter().filter(|name| installed(name)));
            if keys.len() > 3 {
                add(
                    Diagnostics,
                    "Package repair",
                    "refresh-keys",
                    "Reinstall repository signing keys",
                    "Restore the distribution's key files. The installed version must still be in a repository.",
                    Interactive,
                    "sudo",
                    &keys,
                );
            }
            let mut all = vec!["dnf", "--setopt=assumeyes=0", "reinstall"];
            // DNF 4 skips unavailable packages itself and rejects this option.
            if host.dnf5 {
                all.push("--skip-unavailable");
            }
            all.push("*");
            add(
                Diagnostics,
                "Package repair",
                "reinstall-packages",
                "Reinstall all packages",
                "High risk. Use only after system files are damaged. This is a long download and skips versions no repository has. Quote the asterisk if you copy the command.",
                Interactive,
                "sudo",
                &all,
            );
            dnf_timer(&mut add, host);
        }
    }
}

fn dnf_timer(add: &mut impl FnMut(Page, Name, Name, Name, &str, Mode, Name, &[Name]), host: &Host) {
    let exists = host.exists;
    let enabled = |unit: &Name| exists(&format!("/etc/systemd/system/timers.target.wants/{unit}"));
    if let Some(unit) = DNF_TIMERS.iter().copied().find(enabled) {
        add(
            Updates,
            "Automatic updates",
            "stop-automatic-updates",
            "Turn off automatic updates",
            "Stop the daily DNF timer. Your DNF settings stay in place.",
            Interactive,
            "sudo",
            &["systemctl", "disable", "--now", unit],
        );
    } else if let Some(unit) = DNF_TIMERS
        .iter()
        .copied()
        .find(|unit| exists(&format!("/usr/lib/systemd/system/{unit}")))
    {
        let detail = if unit == "dnf-automatic-install.timer" {
            "Download and install updates daily with DNF."
        } else {
            "Run DNF daily. It only downloads updates unless apply_updates is set in /etc/dnf/automatic.conf."
        };
        add(
            Updates,
            "Automatic updates",
            "automatic-updates",
            "Turn on automatic updates",
            detail,
            Interactive,
            "sudo",
            &["systemctl", "enable", "--now", unit],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn build(
        distro: &str,
        manager: Option<Manager>,
        packages: &[&str],
        tools: &[&str],
        paths: &[&str],
        dnf5: bool,
        residual: usize,
    ) -> Vec<Item> {
        let system = System {
            distro: distro.into(),
            manager,
            packages: Some(packages.iter().map(|name| name.to_string()).collect()),
            ..System::default()
        };
        let mut items = Vec::new();
        collect(
            &mut items,
            &system,
            &Host {
                tool: &|name| tools.contains(&name),
                exists: &|path| paths.contains(&path),
                dnf5,
                residual,
            },
        );
        let mut ids = HashSet::new();
        for item in &items {
            assert!(ids.insert(item.id), "{}", item.id);
            assert!(item.page != Page::Apps);
            assert!(!matches!(item.step.program, "sh" | "bash" | "pkexec"));
            // The review joins arguments with spaces, so none may contain one.
            assert!(item.step.args.iter().all(|arg| !arg.contains(' ')));
            assert!(item.step.args.iter().all(|arg| {
                !matches!(
                    *arg,
                    "-y" | "--assumeyes" | "--assume-yes" | "--noconfirm" | "--scripted"
                )
            }));
            assert_eq!(item.step.program == "sudo", {
                item.step.mode == Interactive && item.step.program != "setsid"
            });
        }
        items
    }

    fn line(items: &[Item], id: &str) -> Option<String> {
        items
            .iter()
            .find(|item| item.id == id)
            .map(|item| item.step.line())
    }

    #[test]
    fn arch_never_refreshes_the_index_alone() {
        let items = build(
            "CachyOS",
            Some(Manager::Pacman),
            &[],
            &["setsid", "xdg-open", "pacman-key", "needrestart"],
            &[],
            false,
            0,
        );
        assert_eq!(
            line(&items, "distro-news").unwrap(),
            "setsid --fork xdg-open https://archlinux.org/news/"
        );
        assert_eq!(
            line(&items, "reload-keys").unwrap(),
            "sudo pacman-key --populate"
        );
        assert_eq!(
            line(&items, "restart-services").unwrap(),
            "sudo needrestart -r i"
        );
        assert!(items.iter().all(|item| !item.step.args.contains(&"pacman")));
        for id in ["automatic-updates", "release-upgrade", "reinstall-packages"] {
            assert_eq!(line(&items, id), None);
        }
    }

    #[test]
    fn translation_policy_requires_an_installed_tool_and_review() {
        let configured = |packages: &[&str]| {
            build(
                "Debian",
                Some(Manager::Apt),
                packages,
                &["dpkg-reconfigure"],
                &[],
                false,
                0,
            )
        };
        assert!(line(&configured(&[]), "locale-policy").is_none());
        let items = configured(&["localepurge"]);
        let item = items.iter().find(|i| i.id == "locale-policy").unwrap();
        assert!(item.high_risk());
        assert_eq!(item.step.line(), "sudo dpkg-reconfigure localepurge");
    }

    #[test]
    fn apt_uses_installed_keyrings_and_offers_cleanup_only_when_needed() {
        let tools = ["dpkg-reconfigure", "do-release-upgrade"];
        let packages = ["ubuntu-keyring", "unattended-upgrades"];
        let build = |residual| {
            build(
                "Ubuntu 26.04 LTS",
                Some(Manager::Apt),
                &packages,
                &tools,
                &[],
                false,
                residual,
            )
        };
        let items = build(2);
        assert_eq!(
            line(&items, "refresh-keys").unwrap(),
            "sudo apt-get --no-assume-yes reinstall ubuntu-keyring"
        );
        assert_eq!(
            line(&items, "residual-configs").unwrap(),
            "apt-get -s purge '?config-files'"
        );
        assert_eq!(
            line(&items, "purge-residual").unwrap(),
            "sudo apt-get --no-assume-yes purge '?config-files'"
        );
        assert_eq!(
            line(&items, "automatic-updates").unwrap(),
            "sudo dpkg-reconfigure -plow unattended-upgrades"
        );
        assert_eq!(
            line(&items, "release-upgrade").unwrap(),
            "sudo do-release-upgrade"
        );
        assert_eq!(line(&items, "reinstall-packages"), None);
        assert_eq!(line(&build(0), "purge-residual"), None);
    }

    #[test]
    fn derivatives_do_not_get_the_ubuntu_release_tool() {
        let tools = [
            "do-release-upgrade",
            "mintupgrade",
            "mintupdate",
            "setsid",
            "dpkg-reconfigure",
        ];
        let packages = ["unattended-upgrades"];
        let build = |distro| build(distro, Some(Manager::Apt), &packages, &tools, &[], false, 0);
        let mint = build("Linux Mint 22.3");
        assert_eq!(line(&mint, "release-upgrade").unwrap(), "sudo mintupgrade");
        assert_eq!(
            line(&mint, "automatic-updates").unwrap(),
            "setsid --fork mintupdate"
        );
        assert_eq!(line(&build("Pop!_OS 24.04 LTS"), "release-upgrade"), None);
    }

    #[test]
    fn dnf_versions_get_their_own_syntax() {
        let build = |dnf5, packages: &[&str], paths: &[&str]| {
            build(
                "Fedora Linux 43 (Workstation Edition)",
                Some(Manager::Dnf),
                packages,
                &["setsid", "gnome-software", "plasma-discover"],
                paths,
                dnf5,
                0,
            )
        };
        let new = "/usr/lib/systemd/system/dnf5-automatic.timer";
        let items = build(true, &["dnf5-plugins", "fedora-gpg-keys"], &[new]);
        assert_eq!(
            line(&items, "restart-services").unwrap(),
            "dnf needs-restarting --services"
        );
        assert_eq!(
            line(&items, "reinstall-packages").unwrap(),
            "sudo dnf --setopt=assumeyes=0 reinstall --skip-unavailable '*'"
        );
        assert_eq!(
            line(&items, "refresh-keys").unwrap(),
            "sudo dnf --setopt=assumeyes=0 reinstall fedora-gpg-keys"
        );
        assert_eq!(
            line(&items, "automatic-updates").unwrap(),
            "sudo systemctl enable --now dnf5-automatic.timer"
        );
        assert_eq!(
            line(&items, "release-upgrade").unwrap(),
            "setsid --fork gnome-software --mode updates"
        );

        let old = "/usr/lib/systemd/system/dnf-automatic-install.timer";
        let wanted = "/etc/systemd/system/timers.target.wants/dnf-automatic-install.timer";
        let items = build(false, &["python3-dnf-plugins-core"], &[old, wanted]);
        assert_eq!(
            line(&items, "restart-services").unwrap(),
            "sudo dnf needs-restarting --services"
        );
        assert_eq!(
            line(&items, "reinstall-packages").unwrap(),
            "sudo dnf --setopt=assumeyes=0 reinstall '*'"
        );
        assert_eq!(line(&items, "refresh-keys"), None);
        assert_eq!(line(&items, "automatic-updates"), None);
        assert_eq!(
            line(&items, "stop-automatic-updates").unwrap(),
            "sudo systemctl disable --now dnf-automatic-install.timer"
        );
    }

    #[test]
    fn image_systems_get_rpm_ostree_without_package_tasks() {
        let items = build(
            "Fedora Linux 43.20261201.0 (Silverblue)",
            None,
            &[],
            &["rpm-ostree", "needrestart"],
            &["/run/ostree-booted"],
            false,
            0,
        );
        let ids: Vec<_> = items.iter().map(|item| item.id).collect();
        assert_eq!(ids, ["ostree-upgrade", "ostree-status"]);
        assert_eq!(
            line(&items, "ostree-upgrade").unwrap(),
            "sudo rpm-ostree upgrade"
        );
        assert!(build("Alpine Linux", None, &[], &["rpm-ostree"], &[], false, 0).is_empty());
    }

    #[test]
    fn snapshots_require_an_existing_configuration() {
        let build = |paths: &[&str]| {
            build(
                "Arch Linux",
                Some(Manager::Pacman),
                &[],
                &["snapper", "timeshift"],
                paths,
                false,
                0,
            )
        };
        assert!(build(&[]).is_empty());
        let items = build(&["/etc/snapper/configs/root", "/etc/timeshift/timeshift.json"]);
        assert_eq!(
            line(&items, "snapper-snapshot").unwrap(),
            "sudo snapper --config root create --cleanup-algorithm number --description LinuxCraft-before-update"
        );
        assert_eq!(
            line(&items, "timeshift-snapshot").unwrap(),
            "sudo timeshift --create --comments LinuxCraft-before-update"
        );
    }

    #[test]
    fn counts_only_residual_dpkg_states() {
        let status = "Package: a\nStatus: deinstall ok config-files\n\nPackage: b\nStatus: install ok installed\nDescription: config-files\n\nPackage: c\nStatus: purge ok config-files\n";
        assert_eq!(residual(status), 2);
        assert_eq!(residual(""), 0);
    }
}
