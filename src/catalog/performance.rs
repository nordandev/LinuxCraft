// Made by Nordan
use super::{Item, Mode, Page, Step, available};
use crate::system::{Manager, System};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

type Name = &'static str;

const OOMD: Name = "systemd-oomd.service";
const OOMD_SOCKET: Name = "systemd-oomd.socket";
const EARLYOOM: Name = "earlyoom.service";
const ZRAMSWAP: Name = "zramswap.service";
const ANANICY: Name = "ananicy-cpp.service";
const PRELOAD: Name = "preload.service";
const LACTD: Name = "lactd.service";
const SCX_LOADER: Name = "scx_loader.service";

#[rustfmt::skip]
const KERNELS: &[(Name, Name, Name, Name, Name)] = &[
    ("kernel-lts", "Install the LTS kernel", "linux-lts", "linux-lts-headers", "Follows a long-term support release."),
    ("kernel-zen", "Install the Zen kernel", "linux-zen", "linux-zen-headers", "Contains desktop tuning patches."),
    ("kernel-hardened", "Install the hardened kernel", "linux-hardened", "linux-hardened-headers", "Contains security patches. Some apps and drivers may not work."),
];

#[derive(Default)]
struct Host {
    units: String,
    swaps: String,
    fstab: String,
    sched_ext: String,
    zswap: bool,
    pressure: bool,
    zram_generator: bool,
    wine_prefix: bool,
}

impl Host {
    fn read() -> Self {
        let text = |path: &str| fs::read_to_string(path).unwrap_or_default();
        let units = Command::new("systemctl")
            .args(["show", "-p", "Id,LoadState,ActiveState,UnitFileState"])
            .args(["--no-pager", OOMD, OOMD_SOCKET, EARLYOOM, ZRAMSWAP])
            .args([ANANICY, PRELOAD, LACTD, SCX_LOADER])
            .env("LC_ALL", "C")
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
            .unwrap_or_default();
        Self {
            units,
            swaps: text("/proc/swaps"),
            fstab: text("/etc/fstab"),
            sched_ext: text("/sys/kernel/sched_ext/state").trim().to_owned(),
            zswap: text("/sys/module/zswap/parameters/enabled").trim() == "Y",
            pressure: Path::new("/proc/pressure/memory").exists()
                && text("/sys/fs/cgroup/cgroup.controllers")
                    .split_whitespace()
                    .any(|name| name == "memory"),
            zram_generator: Path::new("/usr/lib/systemd/system-generators/zram-generator")
                .is_file(),
            wine_prefix: env::var_os("WINEPREFIX")
                .filter(|path| !path.is_empty())
                .map(PathBuf::from)
                .or_else(|| env::var_os("HOME").map(|home| Path::new(&home).join(".wine")))
                .is_some_and(|path| path.is_dir()),
        }
    }

    fn unit(&self, unit: &str, key: &str) -> &str {
        self.units
            .split("\n\n")
            .find(|block| block.lines().any(|l| l.strip_prefix("Id=") == Some(unit)))
            .and_then(|block| {
                block
                    .lines()
                    .filter_map(|line| line.split_once('='))
                    .find(|(name, _)| *name == key)
            })
            .map_or("", |(_, value)| value.trim())
    }

    // Skip masked and static units. SysV scripts report "generated" in both states.
    fn service(&self, unit: &str) -> Option<bool> {
        if self.unit(unit, "LoadState") != "loaded" {
            return None;
        }
        let active = !matches!(self.unit(unit, "ActiveState"), "inactive" | "failed" | "");
        match self.unit(unit, "UnitFileState") {
            "enabled" => Some(true),
            "disabled" | "generated" => Some(active),
            _ => None,
        }
    }

    fn zram_active(&self) -> bool {
        self.swaps.lines().any(|line| line.starts_with("/dev/zram"))
    }

    fn inactive_swap(&self) -> bool {
        let configured = self.fstab.lines().any(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            !line.trim_start().starts_with('#')
                && fields.get(2) == Some(&"swap")
                && !fields
                    .get(3)
                    .is_some_and(|options| options.split(',').any(|option| option == "noauto"))
        });
        // The first line contains column names.
        let active = self
            .swaps
            .lines()
            .skip(1)
            .any(|line| line.starts_with('/') && !line.starts_with("/dev/zram"));
        configured && !active
    }
}

pub(super) fn add(items: &mut Vec<Item>, system: &System) {
    tasks(items, system, &Host::read(), &available);
}

fn tasks(items: &mut Vec<Item>, system: &System, host: &Host, has: &dyn Fn(&str) -> bool) {
    use Mode::{Inspect, Interactive};
    use Page::{Diagnostics, Storage, Tweaks};
    let mut add = |page, group, id, title, detail: String, mode, program: Name, args: &[Name]| {
        let sudo = matches!(program, "sudo" | "sudoedit");
        if !has(program) || (sudo && !has("sudo")) {
            return;
        }
        items.push(Item {
            page,
            group,
            id,
            title,
            detail,
            installed: false,
            step: Step {
                mode,
                program,
                args: args.to_vec(),
            },
        });
    };

    // Sudo can find these tools when the user's PATH omits /usr/sbin.
    if has("sysctl") || has("/usr/sbin/sysctl") {
        add(
            Tweaks,
            "Memory",
            "drop-caches",
            "Clear file caches in RAM",
            "Can slow down apps while files load again. Linux frees this memory when needed."
                .into(),
            Interactive,
            "sudo",
            &["sysctl", "vm.drop_caches=3"],
        );
        add(
            Tweaks,
            "Kernel",
            "sysctl-edit",
            "Edit saved kernel settings",
            "High risk. Wrong values can break networking or startup. Opens 99-local.conf in your editor.".into(),
            Interactive,
            "sudoedit",
            &["/etc/sysctl.d/99-local.conf"],
        );
        add(
            Tweaks,
            "Kernel",
            "sysctl-apply",
            "Apply saved kernel settings",
            "Medium risk. Loads all sysctl files now and replaces temporary values.".into(),
            Interactive,
            "sudo",
            &["sysctl", "--system"],
        );
    }
    add(
        Diagnostics,
        "System",
        "sysctl-values",
        "Memory and network kernel settings",
        "Read swap, disk write and TCP settings.".into(),
        Inspect,
        "sysctl",
        &[
            "--ignore",
            "vm.swappiness",
            "vm.page-cluster",
            "vm.vfs_cache_pressure",
            "vm.dirty_ratio",
            "vm.dirty_background_ratio",
            "vm.max_map_count",
            "net.core.default_qdisc",
            "net.ipv4.tcp_congestion_control",
        ],
    );

    let zswap = if host.zswap {
        " Zswap is on and will intercept most pages before they reach zram."
    } else {
        ""
    };
    if host.zram_generator {
        add(
            Tweaks,
            "Memory",
            "zram-config",
            "Configure compressed swap",
            format!(
                "Medium risk. Add a [zram0] line to turn on zram. This file replaces the packaged settings after a restart.{zswap}"
            ),
            Interactive,
            "sudoedit",
            &["/etc/systemd/zram-generator.conf"],
        );
    } else if !host.zram_active() && host.service(ZRAMSWAP).is_none() {
        let package = system.manager.map(|manager| match manager {
            Manager::Pacman => (
                "zram-generator",
                "Select Refresh after installation, then configure compressed swap.",
                &["pacman", "-S", "--needed", "zram-generator"][..],
            ),
            Manager::Apt => (
                "systemd-zram-generator",
                "The package creates zram swap at startup.",
                &["apt-get", "install", "systemd-zram-generator"][..],
            ),
            Manager::Dnf => (
                "zram-generator-defaults",
                "The package creates zram swap at startup.",
                &["dnf", "install", "zram-generator-defaults"][..],
            ),
        });
        if let Some((package, note, args)) = package
            && contains(&system.repository, package)
        {
            add(
                Tweaks,
                "Memory",
                "zram-install",
                "Install compressed swap",
                format!("Medium risk. Uses CPU time to compress memory. {note}{zswap}"),
                Interactive,
                "sudo",
                args,
            );
        }
    }
    if host.inactive_swap() && (has("swapon") || has("/usr/sbin/swapon")) {
        add(
            Tweaks,
            "Memory",
            "swap-on",
            "Turn on configured swap",
            "Low risk. Uses the swap files and partitions already listed in /etc/fstab.".into(),
            Interactive,
            "sudo",
            &["swapon", "--all"],
        );
    }

    let mut service = |group, id, title, on: bool, note: &str, args: &[Name]| {
        let action = if on {
            "On  /  Turn off"
        } else {
            "Off  /  Turn on"
        };
        let mut command = vec!["systemctl", if on { "disable" } else { "enable" }, "--now"];
        command.extend(args);
        add(
            Tweaks,
            group,
            id,
            title,
            format!("{action}. {note}"),
            Interactive,
            "sudo",
            &command,
        );
    };
    if let Some(on) = host.service(ZRAMSWAP)
        && (on || !host.zram_active())
    {
        let note = if on {
            "High risk. Apps can close if swapped data does not fit in RAM.".to_owned()
        } else {
            format!("Medium risk. Uses CPU time to compress memory.{zswap}")
        };
        service(
            "Memory",
            "zram-service",
            "Compressed swap service",
            on,
            &note,
            &[ZRAMSWAP],
        );
    }
    // Two out-of-memory services can react to the same shortage. Offer one at a time.
    let earlyoom = host.service(EARLYOOM);
    let oomd = host.service(OOMD);
    if let Some(on) = earlyoom
        && (on || oomd != Some(true))
    {
        let note = if on {
            "The kernel may respond later when memory runs out."
        } else {
            "High risk. Ends the largest process when memory runs low. Unsaved work can be lost."
        };
        service(
            "Memory",
            "earlyoom-service",
            "Early out-of-memory protection",
            on,
            note,
            &[EARLYOOM],
        );
    }
    if let Some(on) = oomd
        && (on || (earlyoom.is_none() && host.pressure))
    {
        let note = if on {
            "The kernel may respond later when memory runs out."
        } else {
            "High risk. Ends groups of processes in units configured for it. Unsaved work can be lost."
        };
        let units: &[Name] = if host.unit(OOMD_SOCKET, "LoadState") == "loaded" {
            &[OOMD, OOMD_SOCKET]
        } else {
            &[OOMD]
        };
        service(
            "Memory",
            "oomd-service",
            "systemd out-of-memory protection",
            on,
            note,
            units,
        );
    }
    #[rustfmt::skip]
    let services = [
        ("Memory", "preload-service", "Preload frequently used programs", PRELOAD, "Low risk. Uses RAM and background disk reads. The benefit is small on SSDs."),
        ("Processor", "ananicy-service", "Automatic process priorities", ANANICY, "Medium risk. Changes priorities by app name. Turn it off if apps stall."),
        ("Graphics", "lact-service", "LACT graphics service", LACTD, "High risk. Applies saved clock, voltage and fan settings at startup."),
    ];
    for (group, id, title, unit, note) in services {
        if let Some(on) = host.service(unit) {
            service(group, id, title, on, note, &[unit]);
        }
    }
    if oomd == Some(true) {
        add(
            Diagnostics,
            "System",
            "oomd-state",
            "Out-of-memory monitoring",
            "Check memory pressure and monitored process groups.".into(),
            Inspect,
            "oomctl",
            &["dump", "--no-pager"],
        );
    }

    let scheduler: Option<(Name, &[Name])> = match host.sched_ext.as_str() {
        "disabled" if has("scx_bpfland") => Some((
            "Off  /  Turn on. Medium risk. Uses scx_bpfland until restart. Performance may drop.",
            &["scxctl", "start", "--sched", "bpfland"],
        )),
        "enabled" if host.unit(SCX_LOADER, "ActiveState") == "active" => Some((
            "On  /  Turn off. Low risk. Returns to the kernel's default scheduler.",
            &["scxctl", "stop"],
        )),
        _ => None,
    };
    if let Some((detail, args)) = scheduler
        && has("scxctl")
    {
        add(
            Tweaks,
            "Processor",
            "scx-scheduler",
            "Alternative CPU scheduler",
            detail.into(),
            Interactive,
            "sudo",
            args,
        );
    }

    let (monitor, args, priority, wine): (Name, &[Name], Name, Name) = if has("htop") {
        (
            "htop",
            &[],
            "Select a process and press F8 to lower its priority. F9 can end it and lose unsaved work.",
            "High risk. Press F4 and type .exe, then F9 to end a selected process. Unsaved progress is lost.",
        )
    } else {
        (
            "top",
            &["-c"],
            "Press r, then enter a process ID and a higher nice value. The k key can end a process and lose unsaved work.",
            "High risk. Press o and type COMMAND=.exe, then k to end a process. Unsaved progress is lost.",
        )
    };
    add(
        Diagnostics,
        "Processes",
        "process-priority",
        "Change process priority",
        priority.into(),
        Interactive,
        monitor,
        args,
    );
    if ["wine", "steam", "lutris", "flatpak"]
        .iter()
        .any(|name| has(name))
    {
        add(
            Diagnostics,
            "Processes",
            "wine-processes",
            "Find stuck Wine and Proton processes",
            wine.into(),
            Interactive,
            monitor,
            args,
        );
    }
    // Wine would create a missing prefix instead of closing an existing session.
    if host.wine_prefix {
        add(
            Diagnostics,
            "Processes",
            "wine-close",
            "Close apps in the default Wine prefix",
            "Medium risk. Asks apps to close. Save your work first. Proton games in other prefixes stay open.".into(),
            Interactive,
            "wineboot",
            &["--end-session"],
        );
    }

    add(
        Storage,
        "Disks",
        "io-schedulers",
        "Disk I/O schedulers",
        "Compare the scheduler used by each drive. ROTA is 1 for hard drives.".into(),
        Inspect,
        "lsblk",
        &["--nodeps", "-o", "NAME,ROTA,SCHED,MODEL"],
    );

    if matches!(system.session.as_str(), "wayland" | "x11") {
        add(
            Tweaks,
            "Graphics",
            "lact",
            "GPU clocks and fans in LACT",
            "High risk. Wrong clock, voltage or fan settings can crash or damage hardware.".into(),
            Interactive,
            "lact",
            &["gui"],
        );
        add(
            Tweaks,
            "Graphics",
            "corectrl",
            "GPU profiles in CoreCtrl",
            "High risk. Wrong clock, voltage or fan settings can crash or damage hardware.".into(),
            Interactive,
            "corectrl",
            &[],
        );
        add(
            Tweaks,
            "Kernel",
            "mainline-kernels",
            "Ubuntu mainline kernels",
            "High risk. Unsigned builds do not start with Secure Boot. Drivers can fail. Keep the current kernel.".into(),
            Interactive,
            "mainline-gtk",
            &[],
        );
    }
    if system.manager == Some(Manager::Pacman) {
        for &(id, title, package, headers, note) in KERNELS {
            // Without a package list, an installed kernel could appear as missing.
            if system.packages.is_none()
                || contains(&system.packages, package)
                || !contains(&system.repository, package)
                || !contains(&system.repository, headers)
            {
                continue;
            }
            add(
                Tweaks,
                "Kernel",
                id,
                title,
                format!(
                    "High risk. {note} Keeps the current kernel. Check your boot loader entries before restarting."
                ),
                Interactive,
                "sudo",
                &["pacman", "-S", "--needed", package, headers],
            );
        }
    }
}

fn contains(list: &Option<std::collections::HashSet<String>>, package: &str) -> bool {
    list.as_ref().is_some_and(|names| names.contains(package))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SWAPS: &str = "Filename Type Size Used Priority\n";

    fn unit(name: &str, active: &str, file: &str) -> String {
        format!("Id={name}\nLoadState=loaded\nActiveState={active}\nUnitFileState={file}\n\n")
    }

    fn build(system: &System, host: &Host, has: &dyn Fn(&str) -> bool) -> Vec<Item> {
        let mut items = Vec::new();
        tasks(&mut items, system, host, has);
        items
    }

    fn line(items: &[Item], id: &str) -> Option<String> {
        items
            .iter()
            .find(|item| item.id == id)
            .map(|item| item.step.line())
    }

    fn arch() -> System {
        let names = KERNELS
            .iter()
            .flat_map(|kernel| [kernel.2, kernel.3])
            .chain(["zram-generator"]);
        System {
            manager: Some(Manager::Pacman),
            session: "wayland".into(),
            packages: Some(["linux".to_owned()].into()),
            repository: Some(names.map(str::to_owned).collect()),
            ..System::default()
        }
    }

    #[test]
    fn missing_tools_and_services_add_nothing() {
        assert!(build(&arch(), &Host::default(), &|_| false).is_empty());
        let items = build(&System::default(), &Host::default(), &|_| true);
        for id in [
            "zram-install",
            "earlyoom-service",
            "oomd-service",
            "scx-scheduler",
            "swap-on",
            "wine-close",
            "lact",
            "kernel-lts",
        ] {
            assert!(line(&items, id).is_none(), "{id}");
        }
    }

    #[test]
    fn administrator_tools_outside_path_only_run_through_sudo() {
        let items = build(&System::default(), &Host::default(), &|name| {
            matches!(name, "sudo" | "/usr/sbin/sysctl")
        });
        assert_eq!(
            line(&items, "drop-caches").unwrap(),
            "sudo sysctl vm.drop_caches=3"
        );
        assert!(line(&items, "sysctl-values").is_none());
    }

    #[test]
    fn changes_need_a_terminal_and_stay_out_of_apps() {
        let mut units = String::new();
        for name in [OOMD, OOMD_SOCKET, ZRAMSWAP, ANANICY, PRELOAD, LACTD] {
            units.push_str(&unit(name, "inactive", "disabled"));
        }
        units.push_str(&unit(SCX_LOADER, "active", "disabled"));
        for (state, zram_generator) in [("disabled", false), ("enabled", true)] {
            let host = Host {
                units: units.clone(),
                swaps: SWAPS.into(),
                fstab: "UUID=1 none swap defaults 0 0".into(),
                sched_ext: state.into(),
                pressure: true,
                wine_prefix: true,
                zram_generator,
                ..Host::default()
            };
            let items = build(&arch(), &host, &|_| true);
            let expected = if state == "enabled" {
                "sudo scxctl stop"
            } else {
                "sudo scxctl start --sched bpfland"
            };
            assert_eq!(line(&items, "scx-scheduler").unwrap(), expected);
            let mut ids = std::collections::HashSet::new();
            for item in items {
                assert!(ids.insert(item.id), "{}", item.id);
                assert_ne!(item.page, Page::Apps, "{}", item.id);
                assert!(!item.detail.is_empty(), "{}", item.id);
                assert!(!matches!(item.step.program, "sh" | "bash"), "{}", item.id);
                match item.step.mode {
                    Mode::Inspect => assert!(
                        matches!(item.step.program, "sysctl" | "lsblk" | "oomctl")
                            && item.step.args.iter().all(|arg| !arg.contains('=')),
                        "{}",
                        item.id
                    ),
                    mode => assert_eq!(mode, Mode::Interactive, "{}", item.id),
                }
            }
        }
    }

    #[test]
    fn service_actions_follow_the_current_state() {
        for (active, file, expected) in [
            ("inactive", "disabled", Some(false)),
            ("active", "disabled", Some(true)),
            ("failed", "enabled", Some(true)),
            ("inactive", "generated", Some(false)),
            ("active", "generated", Some(true)),
            ("active", "static", None),
            ("inactive", "", None),
        ] {
            let host = Host {
                units: unit(PRELOAD, active, file),
                ..Host::default()
            };
            assert_eq!(host.service(PRELOAD), expected, "{active} {file}");
            assert_eq!(host.service(LACTD), None);
        }
        let host = Host {
            units: unit(PRELOAD, "inactive", "masked").replace("loaded", "masked"),
            ..Host::default()
        };
        assert_eq!(host.service(PRELOAD), None);
    }

    #[test]
    fn offers_one_out_of_memory_service_at_a_time() {
        let host = |early: &str, oomd: &str| Host {
            units: unit(EARLYOOM, early, "disabled")
                + &unit(OOMD, oomd, "disabled")
                + &unit(OOMD_SOCKET, oomd, "disabled"),
            pressure: true,
            ..Host::default()
        };
        let ids = |early, oomd| {
            let items = build(&System::default(), &host(early, oomd), &|_| true);
            (
                line(&items, "earlyoom-service"),
                line(&items, "oomd-service"),
            )
        };
        let enable = "sudo systemctl enable --now earlyoom.service".to_owned();
        let disable = "sudo systemctl disable --now earlyoom.service".to_owned();
        let stop =
            "sudo systemctl disable --now systemd-oomd.service systemd-oomd.socket".to_owned();
        assert_eq!(ids("inactive", "inactive"), (Some(enable), None));
        assert_eq!(ids("inactive", "active"), (None, Some(stop.clone())));
        assert_eq!(ids("active", "inactive"), (Some(disable.clone()), None));
        assert_eq!(ids("active", "active"), (Some(disable), Some(stop)));

        let mut host = Host {
            units: unit(OOMD, "inactive", "disabled"),
            ..Host::default()
        };
        let offered =
            |host: &Host| line(&build(&System::default(), host, &|_| true), "oomd-service");
        assert_eq!(offered(&host), None);
        host.pressure = true;
        assert_eq!(
            offered(&host).unwrap(),
            "sudo systemctl enable --now systemd-oomd.service"
        );
    }

    #[test]
    fn swap_activation_needs_an_inactive_fstab_entry() {
        for (fstab, active, expected) in [
            ("UUID=1 none swap sw 0 0", "", true),
            (
                "UUID=1 none swap sw 0 0",
                "/dev/zram0 partition 1 0 100",
                true,
            ),
            ("UUID=1 none swap sw 0 0", "/swapfile file 1 0 -2", false),
            ("UUID=1 none swap sw,noauto 0 0", "", false),
            ("# UUID=1 none swap sw 0 0", "", false),
            ("UUID=1 / ext4 defaults 0 1", "", false),
        ] {
            let host = Host {
                fstab: fstab.into(),
                swaps: format!("{SWAPS}{active}"),
                ..Host::default()
            };
            assert_eq!(host.inactive_swap(), expected, "{fstab} {active}");
        }
    }

    #[test]
    fn zram_setup_respects_existing_devices_and_repositories() {
        let mut system = arch();
        let mut host = Host {
            zswap: true,
            ..Host::default()
        };
        let items = build(&system, &host, &|_| true);
        assert_eq!(
            line(&items, "zram-install").unwrap(),
            "sudo pacman -S --needed zram-generator"
        );
        assert!(items.iter().any(|i| i.detail.contains("Zswap is on")));

        host.swaps = format!("{SWAPS}/dev/zram0 partition 1 0 100");
        host.units = unit(ZRAMSWAP, "inactive", "disabled");
        let items = build(&system, &host, &|_| true);
        assert!(line(&items, "zram-install").is_none());
        assert!(line(&items, "zram-service").is_none());

        system.repository = None;
        assert!(line(&build(&system, &Host::default(), &|_| true), "zram-install").is_none());
    }

    #[test]
    fn kernels_come_from_the_repository_and_skip_installed_ones() {
        let mut system = arch();
        system.packages = Some(["linux-lts".to_owned()].into());
        let items = build(&system, &Host::default(), &|_| true);
        assert!(line(&items, "kernel-lts").is_none());
        assert_eq!(
            line(&items, "kernel-zen").unwrap(),
            "sudo pacman -S --needed linux-zen linux-zen-headers"
        );
        for unknown in [
            System {
                packages: None,
                ..arch()
            },
            System {
                repository: None,
                ..arch()
            },
            System {
                manager: Some(Manager::Apt),
                ..arch()
            },
        ] {
            let items = build(&unknown, &Host::default(), &|_| true);
            assert!(items.iter().all(|item| !item.id.starts_with("kernel-")));
        }
    }

    #[test]
    fn process_monitor_falls_back_to_top() {
        for (tool, expected) in [("htop", "htop"), ("top", "top -c")] {
            let items = build(&System::default(), &Host::default(), &|name| {
                name == tool || name == "wine"
            });
            assert_eq!(line(&items, "process-priority").unwrap(), expected);
            assert_eq!(line(&items, "wine-processes").unwrap(), expected);
        }
    }
}
