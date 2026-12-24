// Made by Nordan
use super::{Item, Mode, Page, Step};
use crate::system::{Manager, System, available};
use std::{fs, process::Command, time::Duration};

type Name = &'static str;
// Condition, page, task ID, title, detail, mode, program and arguments.
type Task = (bool, Page, Name, Name, String, Mode, Name, &'static [Name]);

const LOCK: Name = "/var/lib/pacman/db.lck";
const FUSER: Name = "/usr/bin/fuser";
const PACMAN_CONF: Name = "/etc/pacman.conf";
const DNF_CONF: Name = "/etc/dnf/dnf.conf";
const APT_LIST: Name = "/etc/apt/sources.list";
const DEBIAN_SOURCES: Name = "/etc/apt/sources.list.d/debian.sources";
const UBUNTU_SOURCES: Name = "/etc/apt/sources.list.d/ubuntu.sources";

// The kernel cuts process names to 15 bytes, including pacman-db-upgrade.
// That script creates the lock without keeping it open, so fuser alone cannot see it.
const LOCK_USERS: &[Name] = &[
    "pacman",
    "pacman-db-upgra",
    "packagekitd",
    "pkcon",
    "octopi",
    "octphelper",
    "yay",
    "paru",
    "pikaur",
    "makepkg",
];

// Every test runs as root just before the prompt. Checking / first proves that fuser works,
// so a missing or failing fuser never leads to a removal.
const REMOVE_LOCK: &[Name] = &[
    "find",
    LOCK,
    "-maxdepth",
    "0",
    "-type",
    "f",
    "-mmin",
    "+30",
    "-exec",
    FUSER,
    "-s",
    "/",
    ";",
    "!",
    "-exec",
    FUSER,
    "-s",
    "{}",
    ";",
    "-ok",
    "rm",
    "--",
    "{}",
    ";",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lock {
    Active,
    Recent,
    Unknown,
    Idle,
}

fn lock_state(age: Option<Duration>, processes: Option<&[String]>) -> Lock {
    let Some(processes) = processes else {
        return Lock::Unknown;
    };
    if processes
        .iter()
        .any(|name| LOCK_USERS.contains(&name.as_str()) || name.starts_with("pamac"))
    {
        return Lock::Active;
    }
    // A clock change can put the lock in the future. Treat an unknown age as recent.
    if age.is_some_and(|age| age > Duration::from_secs(31 * 60)) {
        Lock::Idle
    } else {
        Lock::Recent
    }
}

// Process 1 is hidden when /proc shows only the user's own processes.
fn processes() -> Option<Vec<String>> {
    fs::read_to_string("/proc/1/comm").ok()?;
    let names = fs::read_dir("/proc")
        .ok()?
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .bytes()
                .all(|byte| byte.is_ascii_digit())
        })
        .filter_map(|entry| fs::read_to_string(entry.path().join("comm")).ok())
        .map(|name| name.trim().to_owned())
        .collect();
    Some(names)
}

fn read_lock() -> Option<Lock> {
    let metadata = fs::symlink_metadata(LOCK).ok()?;
    if !metadata.is_file() {
        return Some(Lock::Unknown);
    }
    let age = metadata
        .modified()
        .ok()
        .and_then(|time| time.elapsed().ok());
    Some(lock_state(age, processes().as_deref()))
}

fn pacman_config() -> Option<String> {
    let output = Command::new("pacman-conf")
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn value<'a>(config: &'a str, key: &str) -> Option<&'a str> {
    config
        .lines()
        .filter_map(|line| line.split_once(" = "))
        .find(|(name, _)| *name == key)
        .map(|(_, value)| value)
}

fn has_line(config: &str, expected: &str) -> bool {
    config.lines().any(|line| line == expected)
}

fn pacman_summary(config: &str) -> String {
    let state = |on| if on { "on" } else { "off" };
    format!(
        "Color {}, parallel downloads {}, multilib {}. ",
        state(has_line(config, "Color")),
        value(config, "ParallelDownloads").unwrap_or("not reported"),
        state(has_line(config, "[multilib]")),
    )
}

struct Host<'a> {
    on_path: &'a dyn Fn(&str) -> bool,
    // Only regular files. sudoedit refuses symbolic links.
    file: &'a dyn Fn(&str) -> bool,
    apt_list: String,
    dnf_repos: Vec<String>,
    pacman: Option<String>,
    lock: Option<Lock>,
}

pub(super) fn add(items: &mut Vec<Item>, system: &System) {
    let pacman = system.manager == Some(Manager::Pacman);
    let dnf_repos = fs::read_dir("/etc/yum.repos.d")
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    let host = Host {
        on_path: &available,
        file: &|path| fs::symlink_metadata(path).is_ok_and(|data| data.is_file()),
        apt_list: fs::read_to_string(APT_LIST).unwrap_or_default(),
        dnf_repos,
        pacman: pacman.then(pacman_config).flatten(),
        lock: pacman.then(read_lock).flatten(),
    };
    items.extend(tasks(system, &host));
}

fn tasks(system: &System, host: &Host) -> Vec<Item> {
    let rows = match system.manager {
        Some(Manager::Pacman) => arch(system, host),
        Some(Manager::Apt) => debian(host),
        Some(Manager::Dnf) => fedora(host),
        None => Vec::new(),
    };
    rows.into_iter()
        .filter(|row| row.0 && (host.on_path)(row.6))
        .map(|(_, page, id, title, detail, mode, program, args)| Item {
            id,
            page,
            group: if page == Page::Updates {
                "Software sources"
            } else {
                "Software"
            },
            title,
            detail,
            installed: false,
            step: Step {
                mode,
                program,
                args: args.to_vec(),
            },
        })
        .collect()
}

use Mode::{Inspect, Interactive};
use Page::{Diagnostics, Updates};

#[rustfmt::skip]
fn arch(system: &System, host: &Host) -> Vec<Task> {
    let config = host.pacman.as_deref().unwrap_or_default();
    let helper = (host.on_path)("yay") || (host.on_path)("paru");
    // Helpers come only from repositories the user already enabled.
    let offered = |name: &str| !helper && system.repository.as_ref().is_some_and(|names| names.contains(name));
    let default_path = value(config, "DBPath").is_some_and(|path| path.trim_end_matches('/') == "/var/lib/pacman");
    let removable = host.lock == Some(Lock::Idle) && default_path && (host.file)(FUSER) && (host.on_path)("find");
    let install = "Install a prebuilt helper from a repository you already enabled. AUR packages are written by users and their build scripts run on your computer. Read each PKGBUILD before you build.";
    let status = "Read-only. Send the names of foreign packages to the AUR and report missing, orphaned or outdated ones.";
    let lock = match host.lock {
        Some(Lock::Active) => "A package tool is running and may own the lock. Wait for it to finish.",
        Some(Lock::Recent) => "The lock is less than about 30 minutes old or has an uncertain date. Close package tools and check again later.",
        Some(Lock::Idle) => "No known package tool is running. Check when the lock was created.",
        _ => "LinuxCraft could not check the lock owner. Look for running package tools before you do anything with it.",
    };
    vec![
        // F015: AUR helpers
        (offered("yay"), Updates, "aur-yay", "Install the yay AUR helper", install.into(), Interactive, "sudo", &["pacman", "-S", "--needed", "yay"]),
        (offered("paru"), Updates, "aur-paru", "Install the paru AUR helper", install.into(), Interactive, "sudo", &["pacman", "-S", "--needed", "paru"]),
        (true, Diagnostics, "aur-status-yay", "AUR package status (yay)", status.into(), Interactive, "yay", &["-Ps"]),
        (true, Diagnostics, "aur-status-paru", "AUR package status (paru)", status.into(), Interactive, "paru", &["-Ps"]),

        // F017: third-party repositories
        (has_line(config, "[chaotic-aur]"), Diagnostics, "chaotic-aur", "Chaotic-AUR repository", "Check the signature policy and servers of this third-party repository. Its maintainers can replace system packages.".into(), Inspect, "pacman-conf", &["-r", "chaotic-aur"]),
        (has_line(config, "[cachyos]"), Diagnostics, "cachyos-repo", "CachyOS repository", "Check the signature policy and servers of the main CachyOS repository. It can replace Arch packages.".into(), Inspect, "pacman-conf", &["-r", "cachyos"]),

        // F041: leftover database lock
        (host.lock.is_some(), Diagnostics, "pacman-lock", "Pacman database lock", lock.into(), Inspect, "stat", &[LOCK]),
        (removable, Updates, "pacman-unlock", "Remove a stale pacman lock", "Check again that the lock is over 30 minutes old and that no process has it open, then ask before deleting it. If a check fails, the command ends without a message and keeps the file. Close all package tools first. An interrupted upgrade can leave packages incomplete, so check the package database afterward.".into(), Interactive, "sudo", REMOVE_LOCK),

        // F047: pacman options
        (true, Diagnostics, "pacman-options", "Pacman options", "Read the options and repositories pacman uses, including included files.".into(), Inspect, "pacman-conf", &[]),
        ((host.file)(PACMAN_CONF), Updates, "pacman-edit", "Edit pacman options", format!("{}Open pacman.conf in your terminal editor to change color, parallel downloads or multilib. A mistake can block all package operations. Keep signature checks on. Run a full system upgrade after changing repositories.", if config.is_empty() { String::new() } else { pacman_summary(config) }), Interactive, "sudoedit", &[PACMAN_CONF]),
    ]
}

#[rustfmt::skip]
fn debian(host: &Host) -> Vec<Task> {
    let active_list = host.apt_list.lines().any(|line| line.split_whitespace().next().is_some_and(|word| matches!(word, "deb" | "deb-src")));
    let mint = (host.on_path)("mintsources");
    // Before APT 3.0, edit-sources adds .list to every file name. Use sudoedit for .sources files.
    let sources = "Open the distribution's source file in your terminal editor. sudoedit does not check APT syntax. Keep Signed-By unchanged and avoid mixing releases. Refresh package lists afterward.";
    vec![
        // F017: PPAs. Linux Mint replaces add-apt-repository with a tool that has no list option.
        (!mint, Diagnostics, "apt-ppas", "APT sources and PPAs", "List enabled package sources. PPAs are run by individual users or teams and can replace system packages.".into(), Inspect, "add-apt-repository", &["--list"]),
        (mint, Updates, "mint-sources", "Linux Mint software sources", "Open Mint's tool for repositories, PPAs and signing keys. It needs a graphical session. Add only sources you trust because they can replace system packages.".into(), Interactive, "mintsources", &[]),

        // F047: APT options
        (true, Diagnostics, "apt-options", "APT options", "Read the options APT uses from all configuration files. Check for proxy passwords before sharing the output.".into(), Inspect, "apt-config", &["dump"]),
        (active_list && (host.file)(APT_LIST), Updates, "apt-edit", "Edit APT sources", "Open sources.list in your terminal editor. APT checks the syntax after you save. A wrong release name can break the next upgrade. Refresh package lists afterward.".into(), Interactive, "sudo", &["apt", "edit-sources"]),
        ((host.file)(DEBIAN_SOURCES), Updates, "debian-sources", "Edit Debian sources", sources.into(), Interactive, "sudoedit", &[DEBIAN_SOURCES]),
        (!mint && (host.file)(UBUNTU_SOURCES), Updates, "ubuntu-sources", "Edit Ubuntu sources", sources.into(), Interactive, "sudoedit", &[UBUNTU_SOURCES]),
    ]
}

#[rustfmt::skip]
fn fedora(host: &Host) -> Vec<Task> {
    let has_repo = |test: &dyn Fn(&str) -> bool| host.dnf_repos.iter().any(|name| test(name));
    vec![
        // F017: Fedora's opt-in list, COPR and Terra
        (true, Diagnostics, "fedora-third-party", "Fedora third-party sources", "Check whether you opted in to the third-party repositories selected by Fedora.".into(), Inspect, "fedora-third-party", &["query"]),
        (true, Updates, "third-party-on", "Turn on Fedora third-party sources", "Enable the DNF repositories and Flatpak remotes selected by Fedora. Some of their software is proprietary. This applies to all users. The tool does not ask again.".into(), Interactive, "sudo", &["fedora-third-party", "enable"]),
        (true, Updates, "third-party-off", "Turn off Fedora third-party sources", "Disable the repositories managed by this tool. Installed software stays and may stop getting updates. The tool does not ask again.".into(), Interactive, "sudo", &["fedora-third-party", "disable"]),
        (has_repo(&|name| name.starts_with("_copr")), Diagnostics, "copr-repos", "COPR repositories", "List configured COPR projects. Fedora does not review their packages.".into(), Inspect, "dnf", &["copr", "list"]),
        (has_repo(&|name| name == "terra.repo"), Diagnostics, "terra-repo", "Terra repository", "Check the status and address of this third-party repository from cached metadata.".into(), Inspect, "dnf", &["--cacheonly", "repoinfo", "terra"]),

        // F047: DNF options
        ((host.file)(DNF_CONF), Diagnostics, "dnf-options", "DNF options", "Read dnf.conf. Options left at their defaults are not listed. Check for proxy passwords before sharing the output.".into(), Inspect, "cat", &[DNF_CONF]),
        ((host.file)(DNF_CONF), Updates, "dnf-edit", "Edit DNF options", "Open dnf.conf in your terminal editor to change options such as max_parallel_downloads. A mistake can block package operations. Keep signature checks on.".into(), Interactive, "sudoedit", &[DNF_CONF]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = "[options]\nRootDir = /\nDBPath = /var/lib/pacman/\nColor\nParallelDownloads = 5\n[core]\nServer = https://example.org/core\n";

    fn build(manager: Option<Manager>, host: Host, repository: &[&str]) -> Vec<Item> {
        let system = System {
            manager,
            repository: Some(repository.iter().map(|name| name.to_string()).collect()),
            ..System::default()
        };
        tasks(&system, &host)
    }

    fn host<'a>(on_path: &'a dyn Fn(&str) -> bool, file: &'a dyn Fn(&str) -> bool) -> Host<'a> {
        Host {
            on_path,
            file,
            apt_list: "# old\ndeb https://deb.example.org stable main\n".into(),
            dnf_repos: vec![
                "_copr:copr.example.org:a:b.repo".into(),
                "terra.repo".into(),
            ],
            pacman: Some(format!("{CONFIG}[chaotic-aur]\n[cachyos]\n")),
            lock: Some(Lock::Idle),
        }
    }

    fn has(items: &[Item], id: &str) -> bool {
        items.iter().any(|item| item.id == id)
    }

    #[test]
    fn tasks_are_unique_and_never_use_a_shell_or_skip_prompts() {
        for manager in [Manager::Pacman, Manager::Apt, Manager::Dnf] {
            let items = build(Some(manager), host(&|_| true, &|_| true), &["yay", "paru"]);
            let mut ids = std::collections::HashSet::new();
            assert!(items.len() >= 4);
            for item in items {
                let step = &item.step;
                assert!(ids.insert(item.id), "{}", item.id);
                assert_ne!(item.page, Page::Apps);
                assert!(!item.detail.is_empty());
                assert_ne!(step.mode, Mode::Tweak);
                if step.program.starts_with("sudo") {
                    assert_eq!(step.mode, Mode::Interactive, "{}", item.id);
                }
                for word in std::iter::once(&step.program).chain(&step.args) {
                    assert!(
                        ![
                            "sh",
                            "bash",
                            "curl",
                            "wget",
                            "-y",
                            "--noconfirm",
                            "-f",
                            "-rf",
                            "-delete",
                            "--nogpgcheck",
                        ]
                        .contains(word),
                        "{}",
                        item.id
                    );
                }
            }
        }
        assert!(build(None, host(&|_| true, &|_| true), &[]).is_empty());
        for manager in [Manager::Pacman, Manager::Apt, Manager::Dnf] {
            assert!(build(Some(manager), host(&|_| false, &|_| true), &["yay"]).is_empty());
        }
    }

    #[test]
    fn classifies_locks_conservatively() {
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        let day = Some(Duration::from_secs(86_400));
        let idle = names(&["systemd", "linuxcraft", "bash"]);
        assert_eq!(lock_state(day, Some(&idle)), Lock::Idle);
        assert_eq!(
            lock_state(Some(Duration::from_secs(1_800)), Some(&idle)),
            Lock::Recent
        );
        assert_eq!(lock_state(None, Some(&idle)), Lock::Recent);
        assert_eq!(lock_state(day, None), Lock::Unknown);
        for name in ["pacman", "pacman-db-upgra", "packagekitd", "pamac-daemon"] {
            assert_eq!(
                lock_state(day, Some(&names(&["systemd", name]))),
                Lock::Active,
                "{name}"
            );
        }
        for name in LOCK_USERS {
            assert!(name.len() <= 15, "{name}");
        }
    }

    #[test]
    fn offers_lock_removal_only_after_every_check() {
        let every = |_: &str| true;
        let unlock = |lock: Option<Lock>, config: Option<&str>, fuser: bool| {
            let file = |path: &str| path != FUSER || fuser;
            let mut host = host(&every, &file);
            host.lock = lock;
            host.pacman = config.map(str::to_owned);
            let items = build(Some(Manager::Pacman), host, &[]);
            assert_eq!(has(&items, "pacman-lock"), lock.is_some());
            has(&items, "pacman-unlock")
        };
        assert!(unlock(Some(Lock::Idle), Some(CONFIG), true));
        for lock in [
            None,
            Some(Lock::Active),
            Some(Lock::Recent),
            Some(Lock::Unknown),
        ] {
            assert!(!unlock(lock, Some(CONFIG), true), "{lock:?}");
        }
        assert!(!unlock(Some(Lock::Idle), Some(CONFIG), false));
        assert!(!unlock(Some(Lock::Idle), None, true));
        assert!(!unlock(
            Some(Lock::Idle),
            Some("DBPath = /srv/pacman/"),
            true
        ));
    }

    #[test]
    fn lock_removal_checks_owners_before_the_prompt() {
        let line = REMOVE_LOCK.join(" ");
        assert_eq!(
            line,
            "find /var/lib/pacman/db.lck -maxdepth 0 -type f -mmin +30 -exec /usr/bin/fuser -s / ; ! -exec /usr/bin/fuser -s {} ; -ok rm -- {} ;"
        );
    }

    #[test]
    fn offers_aur_helpers_only_from_enabled_repositories() {
        let bare = |name: &str| !matches!(name, "yay" | "paru");
        let items = build(Some(Manager::Pacman), host(&bare, &|_| true), &["yay"]);
        assert!(has(&items, "aur-yay") && !has(&items, "aur-paru"));
        assert!(!has(&items, "aur-status-yay"));

        let items = build(Some(Manager::Pacman), host(&bare, &|_| true), &["git"]);
        assert!(!has(&items, "aur-yay") && !has(&items, "aur-paru"));

        let paru = |name: &str| name != "yay";
        let items = build(Some(Manager::Pacman), host(&paru, &|_| true), &["yay"]);
        assert!(!has(&items, "aur-yay") && has(&items, "aur-status-paru"));
    }

    #[test]
    fn reads_effective_pacman_options() {
        assert_eq!(
            pacman_summary(CONFIG),
            "Color on, parallel downloads 5, multilib off. "
        );
        assert_eq!(
            pacman_summary("[options]\nNoColor\n[multilib]"),
            "Color off, parallel downloads not reported, multilib on. "
        );
        let every = |_: &str| true;
        let mut plain = host(&every, &every);
        plain.pacman = Some(CONFIG.into());
        let items = build(Some(Manager::Pacman), plain, &[]);
        assert!(!has(&items, "chaotic-aur") && !has(&items, "cachyos-repo"));
        let mut broken = host(&every, &every);
        broken.pacman = None;
        assert!(has(
            &build(Some(Manager::Pacman), broken, &[]),
            "pacman-edit"
        ));
    }

    #[test]
    fn edits_only_existing_source_files() {
        let ubuntu = |path: &str| path == UBUNTU_SOURCES || path == APT_LIST;
        let no_mint = |name: &str| name != "mintsources";
        let mut stub = host(&no_mint, &ubuntu);
        stub.apt_list = "# See ubuntu.sources\n# deb https://example.org old main\n".into();
        let items = build(Some(Manager::Apt), stub, &[]);
        assert!(has(&items, "ubuntu-sources") && has(&items, "apt-ppas"));
        assert!(!has(&items, "apt-edit") && !has(&items, "debian-sources"));

        let items = build(Some(Manager::Apt), host(&|_| true, &|_| false), &[]);
        assert!(has(&items, "mint-sources") && !has(&items, "apt-ppas"));
        assert!(!has(&items, "apt-edit"));

        let every = |_: &str| true;
        let none = |_: &str| false;
        let mut plain = host(&every, &none);
        plain.dnf_repos = vec!["fedora.repo".into()];
        let items = build(Some(Manager::Dnf), plain, &[]);
        for id in ["copr-repos", "terra-repo", "dnf-options", "dnf-edit"] {
            assert!(!has(&items, id), "{id}");
        }
    }
}
