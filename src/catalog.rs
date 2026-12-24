// Made by Nordan
use crate::system::{Manager, System, available};
use std::process::Command;

mod apps;
mod desktop;
mod extras;
mod hyprvalues;
mod maintenance;
mod operations;
mod performance;
mod protection;
mod recovery;
pub(crate) mod removal;
mod repositories;
mod storage;
mod telemetry;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Overview,
    Apps,
    Tweaks,
    Updates,
    Storage,
    Diagnostics,
    #[cfg(feature = "gui")]
    TimeMachine,
    #[cfg(feature = "gui")]
    Settings,
}

impl Page {
    pub const ALL: [Self; 6] = [
        Self::Overview,
        Self::Apps,
        Self::Tweaks,
        Self::Updates,
        Self::Storage,
        Self::Diagnostics,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Overview => "System overview",
            Self::Apps => "Applications",
            Self::Tweaks => "Desktop tweaks",
            Self::Updates => "Updates",
            Self::Storage => "Storage",
            Self::Diagnostics => "Diagnostics",
            #[cfg(feature = "gui")]
            Self::TimeMachine => "Time Machine",
            #[cfg(feature = "gui")]
            Self::Settings => "Settings",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Inspect,
    Tweak,
    Interactive,
}

#[derive(Clone, Debug)]
pub struct Step {
    pub mode: Mode,
    pub program: &'static str,
    pub args: Vec<&'static str>,
}

impl Step {
    pub fn empty_result(&self, code: Option<i32>, output: &str) -> Option<&'static str> {
        let value = output.trim();
        if code != Some(1) {
            return None;
        }
        match (self.program, self.args.as_slice(), value) {
            ("pacman", ["-Qdt"], "") => Some("No orphaned dependencies."),
            ("pacman", ["-Qu"], "") => Some("No upgrades in the local package index."),
            ("pacman", ["-Qqm"], "") => Some("No foreign packages."),
            ("pacman", ["-Qqen"], "") => Some("No explicitly installed native packages."),
            ("systemd-detect-virt", [], "none") => Some("No virtualization detected."),
            ("coredumpctl", ["list", ..], "No coredumps found." | "No coredumps found") => {
                Some("No crash reports for this boot.")
            }
            ("systemctl", ["is-enabled", _], "disabled") => Some("Disabled."),
            ("mokutil", ["--sb-state"], "EFI variables are not supported on this system") => {
                Some("EFI variables are unavailable.")
            }
            _ => None,
        }
    }

    // Keep the option and target value separate for readback. Only catalog keys reach Lua.
    fn lua(&self) -> Option<String> {
        if self.program != "hyprctl" {
            return None;
        }
        let ["eval", key, value] = self.args.as_slice() else {
            return None;
        };
        let path = key.replace(':', ".").replace('-', "_");
        Some(format!(r#"hl.config({{["{path}"]={value}}})"#))
    }

    pub fn line(&self) -> String {
        if let Some(lua) = self.lua() {
            return format!("hyprctl eval '{lua}'");
        }
        std::iter::once(self.program)
            .chain(self.args.iter().copied())
            .map(|arg| {
                if !arg.is_empty()
                    && arg
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"@%_+=:,./-".contains(&c))
                {
                    arg.to_owned()
                } else {
                    format!("'{}'", arg.replace('\'', "'\\''"))
                }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn command(&self) -> Command {
        let mut cmd = Command::new(self.program);
        if let Some(lua) = self.lua() {
            cmd.arg("eval").arg(lua);
        } else {
            cmd.args(&self.args);
        }
        cmd
    }

    pub fn verify_tweak(&self) -> Result<String, String> {
        let (actual, expected) = match self.args.as_slice() {
            [
                "--file",
                file,
                "--group",
                group,
                "--key",
                key,
                "--type",
                "bool",
                "--notify",
                value,
            ] if self.program == "kwriteconfig6" => (
                read_bool(
                    "kreadconfig6",
                    &["--file", file, "--group", group, "--key", key],
                ),
                *value,
            ),
            ["-c", channel, "-p", key, "-s", value] if self.program == "xfconf-query" => (
                read_bool("xfconf-query", &["-c", channel, "-p", key]),
                *value,
            ),
            ["eval" | "keyword", key, value] if !matches!(*value, "true" | "false") => {
                return hyprvalues::verify(key, value);
            }
            ["eval" | "keyword", key, value] => (read_bool("hyprctl", &["getoption", key]), *value),
            ["set", schema, key, value] => (read_bool("gsettings", &["get", schema, key]), *value),
            _ => return Err("Unknown desktop setting.".into()),
        };
        if actual != Some(expected == "true") {
            return Err(format!(
                "Could not verify the new value after running {}",
                self.line()
            ));
        }
        Ok(format!("Setting verified. The saved value is {expected}."))
    }
}

#[derive(Clone, Debug)]
pub struct Item {
    pub id: &'static str,
    pub page: Page,
    pub group: &'static str,
    pub title: &'static str,
    pub detail: String,
    pub installed: bool,
    pub step: Step,
}

impl Item {
    #[cfg(feature = "gui")]
    pub fn live_switch(&self) -> Option<bool> {
        let current = self.switch_state()?;
        if cfg!(windows) {
            return Some(current);
        }
        match (self.step.program, self.step.args.as_slice()) {
            ("kwriteconfig6", ["--file", file, "--group", group, "--key", key, ..]) => {
                let fallback = extras::PLASMA
                    .iter()
                    .find(|setting| {
                        setting.0 == self.id
                            && setting.3 == *file
                            && setting.4 == *group
                            && setting.5 == *key
                    })?
                    .6;
                read_bool(
                    "kreadconfig6",
                    &[
                        "--file",
                        file,
                        "--group",
                        group,
                        "--key",
                        key,
                        "--default",
                        fallback,
                    ],
                )
            }
            ("xfconf-query", ["-c", channel, "-p", key, "-s", _]) => {
                read_bool("xfconf-query", &["-c", channel, "-p", key])
            }
            ("hyprctl", ["eval" | "keyword", key, _]) => read_bool("hyprctl", &["getoption", key]),
            ("gsettings", ["set", schema, key, _]) => read_bool("gsettings", &["get", schema, key]),
            _ => None,
        }
    }

    #[cfg(feature = "gui")]
    pub fn switch_state(&self) -> Option<bool> {
        if self.page != Page::Tweaks || self.step.mode != Mode::Tweak {
            return None;
        }
        // A boolean tweak writes the inverse of the value read from the desktop.
        self.step
            .args
            .last()?
            .parse::<bool>()
            .ok()
            .map(|next| !next)
    }

    #[cfg(feature = "gui")]
    pub fn set_switch_state(&mut self, on: bool) {
        if self.switch_state().is_some()
            && let Some(next) = self.step.args.last_mut()
        {
            *next = if on { "false" } else { "true" };
            self.detail = if on {
                "On  /  Turn off"
            } else {
                "Off  /  Turn on"
            }
            .into();
        }
    }

    pub fn high_risk(&self) -> bool {
        self.step.mode == Mode::Interactive
            && self.page != Page::Apps
            && ((matches!(
                self.step.program,
                "sudo" | "sudoedit" | "pkexec" | "boot-repair-pkexec"
            ) && !self.detail.contains("Low risk.")
                && !self.detail.contains("Medium risk."))
                || self.id.starts_with("reset-")
                || self.id.starts_with("erase-")
                || self.id.starts_with("clear-")
                || matches!(
                    self.id,
                    "reboot-firmware"
                        | "opensnitch-rules"
                        | "duplicate-cleaner"
                        | "ssh-key"
                        | "user-unit"
                        | "restart-pipewire"
                        | "mutter-scaling"
                        | "mutter-vrr"
                        | "auto-cleanup-gnome"
                        | "auto-trash-kde"
                        | "hypr-nwg-shell"
                        | "hypr-edit"
                        | "hyprmod"
                        | "clamav-home"
                        | "mint-sources"
                        | "recent-files-kde"
                        | "dconf-editor"
                        | "release-upgrade"
                        | "ostree-upgrade"
                        | "flatpak-unused"
                        | "reload-hyprland"
                )
                || self.detail.contains("High risk"))
    }

    pub fn risk_detail(&self) -> String {
        if self.high_risk() && !self.detail.starts_with("High risk") {
            format!(
                "High risk. {}",
                self.detail.trim_start_matches("Medium risk. ")
            )
        } else {
            self.detail.clone()
        }
    }

    pub fn matches(&self, query: &str) -> bool {
        let search = format!(
            "{} {} {} {} {} {}",
            self.id,
            self.title,
            self.detail,
            self.group,
            self.page.title(),
            if self.step.program == "kwriteconfig6" {
                "KDE Plasma"
            } else {
                ""
            }
        )
        .to_lowercase();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|word| search.contains(word))
    }
}

fn applications(system: &System, items: &mut Vec<Item>, manager: Manager) {
    // Keep the public IDs independent of distro-specific package names.
    for &(group, id, title, deb, rpm) in apps::PACKAGES {
        let package = match manager {
            Manager::Pacman => id,
            Manager::Apt => deb,
            Manager::Dnf => rpm,
        };
        if package.is_empty() {
            continue;
        }
        let alternatives: &[&str] = match (manager, id) {
            (Manager::Apt, "firefox") => &["firefox-esr"],
            (Manager::Apt, "toolbox") => &["podman-toolbox"],
            (Manager::Apt, "kde-gtk-config") => &["kde-config-gtk-style"],
            (Manager::Dnf, "ardour") => &["ardour9", "ardour8"],
            (Manager::Dnf, "elisa") => &["elisa-player"],
            (Manager::Dnf, "breeze") => &["plasma-breeze"],
            (Manager::Dnf, "partitionmanager") => &["kde-partitionmanager"],
            _ => &[],
        };
        let mut candidates = std::iter::once(package).chain(alternatives.iter().copied());
        let installed = candidates.clone().find(|p| {
            system
                .packages
                .as_ref()
                .is_some_and(|pkgs| pkgs.contains(*p))
        });
        let Some(package) = installed.or_else(|| {
            candidates.find(|p| {
                system
                    .repository
                    .as_ref()
                    .is_none_or(|pkgs| pkgs.contains(*p))
            })
        }) else {
            continue;
        };
        let mut args = match manager {
            Manager::Pacman => vec!["pacman", "-S", "--needed"],
            Manager::Apt => vec!["apt-get", "install"],
            Manager::Dnf => vec!["dnf", "install"],
        };
        args.push(package);
        items.push(Item {
            id,
            title,
            group,
            page: Page::Apps,
            installed: installed.is_some(),
            detail: package.to_owned(),
            step: Step {
                mode: Mode::Interactive,
                program: "sudo",
                args,
            },
        });
    }
}

fn read_bool(program: &str, args: &[&str]) -> Option<bool> {
    let output = Command::new(program).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    match String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()?
        .trim()
    {
        "bool: true" | "int: 1" | "true" => Some(true),
        "bool: false" | "int: 0" | "false" => Some(false),
        _ => None,
    }
}

fn tweaks(system: &System, items: &mut Vec<Item>) {
    let desktop = system.desktop.to_lowercase();
    let mut add = |id, title, group, program, mut args: Vec<&'static str>, on| {
        let (current, next) = if on { ("On", "false") } else { ("Off", "true") };
        args.push(next);
        items.push(Item {
            id,
            title,
            page: Page::Tweaks,
            group,
            installed: false,
            detail: format!("{current}  /  {}", if on { "Turn off" } else { "Turn on" }),
            step: Step {
                mode: Mode::Tweak,
                program,
                args,
            },
        });
    };
    if desktop.contains("kde") || desktop.contains("plasma") {
        if cfg!(windows) || (available("kwriteconfig6") && available("kreadconfig6")) {
            for &(id, title, group, file, section, key, fallback) in extras::PLASMA {
                if file == "dolphinrc" && !cfg!(windows) && !available("dolphin") {
                    continue;
                }
                let mut args = vec!["--file", file, "--group", section, "--key", key];
                let mut read = args.clone();
                read.extend(["--default", fallback]);
                let current = if cfg!(windows) {
                    fallback.parse().ok()
                } else {
                    read_bool("kreadconfig6", &read)
                };
                if let Some(on) = current {
                    args.extend(["--type", "bool", "--notify"]);
                    add(id, title, group, "kwriteconfig6", args, on);
                }
            }
        }
    } else if desktop.contains("xfce") {
        for &(id, title, channel, key) in extras::XFCE {
            if let Some(on) = read_bool("xfconf-query", &["-c", channel, "-p", key]) {
                add(
                    id,
                    title,
                    "Xfce",
                    "xfconf-query",
                    vec!["-c", channel, "-p", key, "-s"],
                    on,
                );
            }
        }
    } else if desktop.contains("hyprland") {
        let lua = Command::new("hyprctl")
            .args(["eval", "return type(hl.config)"])
            .output()
            .is_ok_and(|result| result.status.success() && result.stdout.trim_ascii() == b"ok");
        let method = if lua { "eval" } else { "keyword" };
        for (id, title, key) in [
            ("animations", "Window animations", "animations:enabled"),
            ("blur", "Background blur", "decoration:blur:enabled"),
            ("shadows", "Window shadows", "decoration:shadow:enabled"),
            ("tearing", "Allow screen tearing", "general:allow_tearing"),
            (
                "resize-borders",
                "Resize windows from their edges",
                "general:resize_on_border",
            ),
            (
                "smart-split",
                "Split windows toward the pointer",
                "dwindle:smart_split",
            ),
            (
                "preserve-split",
                "Keep split direction",
                "dwindle:preserve_split",
            ),
            (
                "dim-inactive",
                "Dim inactive windows",
                "decoration:dim_inactive",
            ),
            (
                "blur-popups",
                "Blur pop-up backgrounds",
                "decoration:blur:popups",
            ),
            (
                "touchpad-natural",
                "Natural touchpad scrolling",
                "input:touchpad:natural_scroll",
            ),
            (
                "disable-typing",
                "Pause the touchpad while typing",
                "input:touchpad:disable_while_typing",
            ),
            (
                "hypr-logo",
                "Hide the Hyprland logo",
                "misc:disable_hyprland_logo",
            ),
            (
                "hypr-splash",
                "Hide splash text",
                "misc:disable_splash_rendering",
            ),
            (
                "natural-scroll",
                "Natural scrolling",
                "input:natural_scroll",
            ),
            (
                "touchpad-tap",
                "Tap to click",
                "input:touchpad:tap-to-click",
            ),
        ] {
            if let Some(on) = read_bool("hyprctl", &["getoption", key]) {
                add(
                    id,
                    title,
                    "Hyprland session",
                    "hyprctl",
                    vec![method, key],
                    on,
                );
            }
        }
        hyprvalues::add(items, method);
    } else if desktop.contains("gnome") {
        for (id, title, schema, key) in [
            (
                "animations",
                "Window animations",
                "org.gnome.desktop.interface",
                "enable-animations",
            ),
            (
                "battery",
                "Show battery percentage",
                "org.gnome.desktop.interface",
                "show-battery-percentage",
            ),
            (
                "seconds",
                "Show seconds in the clock",
                "org.gnome.desktop.interface",
                "clock-show-seconds",
            ),
            (
                "recent-files",
                "Remember recent files",
                "org.gnome.desktop.privacy",
                "remember-recent-files",
            ),
            (
                "natural-scroll",
                "Natural scrolling",
                "org.gnome.desktop.peripherals.touchpad",
                "natural-scroll",
            ),
            (
                "touchpad-tap",
                "Tap to click",
                "org.gnome.desktop.peripherals.touchpad",
                "tap-to-click",
            ),
        ]
        .into_iter()
        .chain(extras::GNOME.iter().copied())
        {
            if let Some(on) = read_bool("gsettings", &["get", schema, key]) {
                add(
                    id,
                    title,
                    "GNOME preferences",
                    "gsettings",
                    vec!["set", schema, key],
                    on,
                );
            }
        }
    }
}

fn base_catalog(system: &System, available: impl Fn(&str) -> bool) -> Vec<Item> {
    let mut items = Vec::new();
    if let Some(manager) = system.manager {
        applications(system, &mut items, manager);
    }
    tweaks(system, &mut items);

    let mut add = |page, group, id, title, detail: &str, mode, program, args: &[&'static str]| {
        items.push(Item {
            page,
            group,
            id,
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
    use Mode::{Inspect, Interactive};
    use Page::{Diagnostics, Storage, Updates};
    if let Some(manager) = system.manager {
        let args: &[&str] = match manager {
            Manager::Pacman => &["pacman", "-Syu"],
            Manager::Apt => &["apt-get", "upgrade"],
            Manager::Dnf => &["dnf", "upgrade", "--refresh"],
        };
        if manager == Manager::Apt {
            add(
                Updates,
                "System",
                "refresh-apt",
                "Refresh package lists",
                "Download repository metadata before upgrading.",
                Interactive,
                "sudo",
                &["apt-get", "update"],
            );
        }
        add(
            Updates,
            "System",
            "upgrade",
            "System packages",
            "Review the package manager's upgrade proposal in a terminal.",
            Interactive,
            "sudo",
            args,
        );
        if manager == Manager::Pacman {
            add(
                Storage,
                "Packages",
                "orphans",
                "Orphaned dependencies",
                "List dependencies no installed package needs.",
                Inspect,
                "pacman",
                &["-Qdt"],
            );
            add(
                Storage,
                "Packages",
                "cache",
                "Package cache",
                "Measure the local pacman cache.",
                Inspect,
                "du",
                &["-sh", "/var/cache/pacman/pkg"],
            );
            if available("paccache") {
                add(
                    Storage,
                    "Packages",
                    "preview-cache",
                    "Old package archives",
                    "See what keeping the last three versions would free.",
                    Inspect,
                    "paccache",
                    &["-d"],
                );
                add(
                    Storage,
                    "Packages",
                    "trim-cache",
                    "Trim package cache",
                    "Permanently remove old archives. Keep the last three versions per package.",
                    Interactive,
                    "sudo",
                    &["paccache", "-r"],
                );
            }
        }
    }
    if available("flatpak") {
        add(
            Updates,
            "Applications",
            "flatpak-update",
            "Flatpak apps",
            "Update apps and runtimes for this user.",
            Interactive,
            "flatpak",
            &["update", "--user"],
        );
        add(
            Updates,
            "Applications",
            "flatpak-system",
            "System Flatpaks",
            "Update apps and runtimes shared by all users.",
            Interactive,
            "flatpak",
            &["update", "--system"],
        );
        add(
            Storage,
            "Packages",
            "flatpak-unused",
            "Remove unused Flatpak runtimes",
            "Review unused components for your account before removing them.",
            Interactive,
            "flatpak",
            &["uninstall", "--user", "--unused"],
        );
    }
    if available("rustup") {
        add(
            Updates,
            "Development",
            "rust-update",
            "Rust toolchains",
            "Update toolchains managed by rustup.",
            Interactive,
            "rustup",
            &["update"],
        );
    }
    for (page, group, id, title, detail, program, args) in [
        (
            Storage,
            "Disks",
            "space",
            "Disk usage",
            "Check free space and filesystem types.",
            "df",
            &["-hT", "-x", "tmpfs", "-x", "devtmpfs"][..],
        ),
        (
            Storage,
            "Disks",
            "devices",
            "Drives and partitions",
            "Show disks, filesystems and mount points.",
            "lsblk",
            &["-o", "NAME,SIZE,TYPE,FSTYPE,MOUNTPOINTS"],
        ),
        (
            Storage,
            "Logs",
            "logs",
            "Journal size",
            "Measure the system logs you can read.",
            "journalctl",
            &["--disk-usage"],
        ),
        (
            Diagnostics,
            "System",
            "services",
            "Failed services",
            "Find systemd units that need attention.",
            "systemctl",
            &["--failed", "--no-pager", "--no-legend"],
        ),
        (
            Diagnostics,
            "System",
            "boot",
            "Startup time",
            "See how long the kernel and userspace took to start.",
            "systemd-analyze",
            &["time"],
        ),
        (
            Diagnostics,
            "System",
            "errors",
            "Recent errors",
            "Read up to 30 errors from this boot.",
            "journalctl",
            &["-b", "-p", "err", "-n", "30", "--no-pager"],
        ),
        (
            Diagnostics,
            "Hardware",
            "memory",
            "Memory and swap",
            "Inspect used and available memory.",
            "free",
            &["-h"],
        ),
        (
            Diagnostics,
            "Hardware",
            "cpu",
            "Processor details",
            "Check CPU architecture, cores and caches.",
            "lscpu",
            &[],
        ),
        (
            Diagnostics,
            "Network",
            "addresses",
            "Network interfaces",
            "Show local addresses and link states.",
            "ip",
            &["-brief", "address"],
        ),
        (
            Diagnostics,
            "Network",
            "routes",
            "Routing table",
            "Check routes and the default gateway.",
            "ip",
            &["route"],
        ),
    ] {
        if available(program) {
            add(page, group, id, title, detail, Inspect, program, args);
        }
    }
    items
}

#[cfg(all(windows, feature = "gui"))]
pub(crate) fn preview_catalog(system: &System) -> Vec<Item> {
    let mut items = base_catalog(system, |_| true);
    items.sort_by_key(|item| item.group);
    items
}

pub fn catalog(system: &System) -> Vec<Item> {
    let mut items = base_catalog(system, available);
    if available("flatpak") {
        apps::flatpaks(&mut items);
    }
    extras::checks(&mut items, system);
    desktop::add(&mut items, system);
    maintenance::add(&mut items, system);
    operations::add(&mut items);
    performance::add(&mut items, system);
    protection::add(&mut items, system);
    recovery::add(&mut items, system);
    repositories::add(&mut items, system);
    storage::add(&mut items, system);
    telemetry::add(&mut items, system);
    items.sort_by_key(|item| item.group);
    items
}

// Only catalog IDs can become arguments. Each package source gets its own transaction.
pub fn plan(items: &[Item], ids: &[&str]) -> Result<Vec<Step>, String> {
    if ids.contains(&"mutter-vrr") && ids.contains(&"mutter-scaling") {
        return Err("Change one experimental display setting at a time.".into());
    }
    if ids.len() > 1 && ids.contains(&"reboot-firmware") {
        return Err("Review the firmware restart separately.".into());
    }
    if ids.len() > 1 && ids.contains(&"split-lock") {
        return Err("Review the split-lock change separately.".into());
    }
    for (a, b) in [
        ("tlp", "power-profiles-daemon"),
        ("ufw", "firewalld"),
        ("gufw", "firewalld"),
        ("ufw", "firewall-config"),
        ("gufw", "firewall-config"),
    ] {
        let selected =
            |id: &str| ids.contains(&id) || items.iter().any(|i| i.id == id && i.installed);
        if (ids.contains(&a) || ids.contains(&b)) && selected(a) && selected(b) {
            return Err(format!(
                "Choose only one of {a} and {b}. Both manage the same system settings."
            ));
        }
    }
    let mut steps = Vec::new();
    let mut install: Option<Step> = None;
    let mut flatpaks: Option<Step> = None;
    for (index, id) in ids.iter().enumerate() {
        if ids[..index].contains(id) {
            continue;
        }
        let mut candidates = items.iter().filter(|i| i.id == *id);
        let item = candidates
            .next()
            .ok_or_else(|| format!("Unknown or unavailable task \"{id}\". Run linuxcraft list."))?;
        if candidates.next().is_some() {
            return Err(format!("Ambiguous task ID {id}. Refresh the catalog."));
        }
        if item.page != Page::Apps {
            if matches!(
                item.id,
                "refresh-apt" | "snapper-snapshot" | "timeshift-snapshot"
            ) {
                steps.insert(0, item.step.clone());
            } else {
                steps.push(item.step.clone());
            }
        } else if !item.installed {
            let batch = if item.step.program == "flatpak" {
                &mut flatpaks
            } else {
                &mut install
            };
            if let Some(step) = batch {
                step.args.push(item.step.args.last().unwrap());
            } else {
                *batch = Some(item.step.clone());
            }
        }
    }
    steps.extend(install);
    steps.extend(flatpaks);
    if steps.is_empty() {
        return Err("Select at least one task or an app that is not installed.".into());
    }
    // Put authentication in the reviewed plan so the preview matches execution.
    if steps
        .iter()
        .filter(|s| matches!(s.program, "sudo" | "sudoedit"))
        .count()
        > 1
    {
        for step in steps
            .iter_mut()
            .filter(|s| matches!(s.program, "sudo" | "sudoedit"))
        {
            step.args.insert(0, "-n");
        }
        steps.insert(
            0,
            Step {
                mode: Mode::Interactive,
                program: "sudo",
                args: vec!["-v"],
            },
        );
    }
    Ok(steps)
}

pub fn preview(steps: &[Step]) -> String {
    steps.iter().map(Step::line).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_preview_quotes_arguments_individually() {
        let step = Step {
            mode: Mode::Inspect,
            program: "example",
            args: vec!["", "two words", "a'b", "*"],
        };
        assert_eq!(step.line(), r"example '' 'two words' 'a'\''b' '*'");
    }

    #[test]
    fn multi_step_admin_plan_authenticates_once_and_includes_editors() {
        let mut items = apps(Manager::Pacman);
        items.push(Item {
            id: "edit",
            title: "Edit",
            group: "Tests",
            detail: String::new(),
            page: Page::Updates,
            installed: false,
            step: Step {
                mode: Mode::Interactive,
                program: "sudoedit",
                args: vec!["/etc/example"],
            },
        });
        let steps = plan(&items, &["edit", "firefox"]).unwrap();
        assert_eq!(
            preview(&steps),
            "sudo -v\nsudoedit -n /etc/example\nsudo -n pacman -S --needed firefox"
        );
        assert_eq!(
            preview(&plan(&items, &["edit"]).unwrap()),
            "sudoedit /etc/example"
        );
    }

    #[test]
    fn firmware_restart_must_be_reviewed_alone() {
        assert!(
            plan(&[], &["reboot-firmware", "upgrade"])
                .unwrap_err()
                .contains("separately")
        );
    }

    #[test]
    fn every_available_task_has_one_id() {
        for manager in [Manager::Pacman, Manager::Apt, Manager::Dnf] {
            let items = catalog(&System {
                manager: Some(manager),
                ..System::default()
            });
            let mut ids = std::collections::HashSet::new();
            for item in &items {
                assert!(ids.insert(item.id), "duplicate ID {}", item.id);
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "Requires Plasma 6, Dolphin and a disposable home on a private session bus"]
    fn plasma_round_trip() {
        let home = std::env::var("HOME").unwrap();
        assert!(home.starts_with("/tmp/linuxcraft-test-"));
        assert_eq!(
            std::env::var("XDG_CONFIG_HOME").unwrap(),
            format!("{home}/.config")
        );
        assert_eq!(std::env::var("LINUXCRAFT_TEST_HOME").unwrap(), home);
        let system = System {
            desktop: "KDE".into(),
            ..System::default()
        };
        let mut original = Vec::new();
        tweaks(&system, &mut original);
        assert_eq!(original.len(), extras::PLASMA.len());
        for item in &original {
            assert_eq!(item.step.program, "kwriteconfig6");
            crate::cli::inspect(&item.step).unwrap();
        }
        let mut changed = Vec::new();
        tweaks(&system, &mut changed);
        assert_eq!(original.len(), changed.len());
        for (old, new) in original.iter().zip(&changed) {
            assert_eq!(old.id, new.id);
            assert_ne!(old.detail, new.detail);
            crate::cli::inspect(&new.step).unwrap();
        }
    }

    fn apps(manager: Manager) -> Vec<Item> {
        let mut items = vec![];
        let system = System {
            packages: Some(["git".into()].into()),
            ..System::default()
        };
        applications(&system, &mut items, manager);
        items
    }
    #[test]
    fn batches_deduplicates_and_skips_installed_packages() {
        for (manager, line) in [
            (
                Manager::Pacman,
                "sudo pacman -S --needed github-cli libreoffice-fresh",
            ),
            (Manager::Apt, "sudo apt-get install gh libreoffice"),
            (Manager::Dnf, "sudo dnf install gh libreoffice"),
        ] {
            assert_eq!(
                preview(
                    &plan(
                        &apps(manager),
                        &["github-cli", "git", "libreoffice-fresh", "github-cli"]
                    )
                    .unwrap()
                ),
                line
            );
        }
    }
    #[test]
    fn resolves_packages_against_local_indexes_and_installed_names() {
        let mut items = Vec::new();
        let system = System {
            packages: Some(["toolbox".to_string()].into()),
            repository: Some(["firefox-esr".to_string(), "podman-toolbox".to_string()].into()),
            ..System::default()
        };
        applications(&system, &mut items, Manager::Apt);
        assert_eq!(items.len(), 2);
        assert_eq!(
            preview(&plan(&items, &["firefox"]).unwrap()),
            "sudo apt-get install firefox-esr"
        );
        assert!(items.iter().any(|i| i.id == "toolbox" && i.installed));
        assert!(plan(&items, &["virtualbox"]).is_err());
    }

    #[test]
    fn avoids_conflicting_services_and_duplicate_ids() {
        for manager in [Manager::Pacman, Manager::Dnf, Manager::Apt] {
            let items = apps(manager);
            assert!(plan(&items, &["ufw", "firewalld"]).is_err());
            assert!(plan(&items, &["tlp", "power-profiles-daemon"]).is_err());
            let mut ids = std::collections::HashSet::new();
            for entry in items {
                assert!(ids.insert(entry.id), "{}", entry.id);
                assert!(!entry.detail.starts_with('-') && !entry.detail.contains(' '));
            }
        }
    }

    #[test]
    fn dnf_uses_available_aliases_and_rejects_missing_packages() {
        let system = System {
            repository: Some(["ardour9".into(), "elisa-player".into()].into()),
            ..System::default()
        };
        let mut items = Vec::new();
        applications(&system, &mut items, Manager::Dnf);
        assert_eq!(
            preview(&plan(&items, &["ardour", "elisa"]).unwrap()),
            "sudo dnf install ardour9 elisa-player"
        );
        assert!(plan(&items, &["ardour", "firefox"]).is_err());
    }

    #[test]
    fn empty_checks_preserve_unexpected_failures() {
        for (program, args, output) in [
            ("pacman", vec!["-Qdt"], ""),
            ("pacman", vec!["-Qu"], ""),
            ("pacman", vec!["-Qqm"], ""),
            ("pacman", vec!["-Qqen"], ""),
            ("systemd-detect-virt", vec![], "none"),
            ("coredumpctl", vec!["list", "-b"], "No coredumps found."),
        ] {
            let step = Step {
                mode: Mode::Inspect,
                program,
                args,
            };
            assert!(step.empty_result(Some(1), output).is_some(), "{step:?}");
            assert_eq!(step.empty_result(Some(1), "Permission denied"), None);
            assert_eq!(step.empty_result(Some(2), output), None);
            assert_eq!(step.empty_result(None, output), None);
        }
    }

    #[test]
    fn checks_installed_services_without_blocking_unrelated_apps() {
        for manager in [Manager::Pacman, Manager::Apt, Manager::Dnf] {
            let system = System {
                packages: Some(["tlp".into(), "firewalld".into()].into()),
                ..System::default()
            };
            let mut items = Vec::new();
            applications(&system, &mut items, manager);
            for id in ["power-profiles-daemon", "ufw"] {
                let error = plan(&items, &[id]).unwrap_err();
                assert!(error.contains("Choose only one"), "{manager:?} {error}");
            }
            assert!(plan(&items, &["git"]).is_ok());
        }
    }

    #[test]
    fn lua_preview_matches_single_argument() {
        let step = Step {
            mode: Mode::Tweak,
            program: "hyprctl",
            args: vec!["eval", "input:touchpad:tap-to-click", "false"],
        };
        let expr = r#"hl.config({["input.touchpad.tap_to_click"]=false})"#;
        assert_eq!(step.line(), format!("hyprctl eval '{expr}'"));
        assert_eq!(
            step.command().get_args().collect::<Vec<_>>(),
            ["eval", expr]
        );
    }
    #[test]
    fn rejects_unknown_tasks_and_empty_plans() {
        let items = apps(Manager::Pacman);
        for ids in [&["git"][..], &[], &["firefox", "--help"], &["git; id"]] {
            assert!(plan(&items, ids).is_err());
        }
    }
    #[test]
    fn unique_ids_and_search() {
        let items = apps(Manager::Apt);
        for (i, item) in items.iter().enumerate() {
            assert!(items[..i].iter().all(|prev| prev.id != item.id))
        }
        assert!(items.iter().any(|i| i.matches("development GH")));
    }
}
