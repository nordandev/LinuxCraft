// Made by Nordan
use super::{Item, Manager, Mode, Page, Step, System, available};
use Mode::{Inspect, Interactive};
use Page::{Diagnostics, Storage};
use std::path::Path;

type Name = &'static str;
type Task = (Page, Name, Name, Name, Name, Mode, Name, &'static [Name]);

// A sudo step hides the real tool, so each row also names the program to detect.
// No row passes a disk, key or snapshot. The tool asks for them.
#[rustfmt::skip]
const TASKS: &[(Name, Task)] = &[
    ("grub-btrfsd", (Storage, "Backups", "grub-enable-snapshots", "Enable the GRUB snapshot menu service", "High risk. Starts grub-btrfsd now and at boot. Check the snapshot folder and GRUB configuration first. Keep a working boot entry.", Interactive, "sudo", &["systemctl", "enable", "--now", "grub-btrfsd.service"])),
    ("grub-btrfsd", (Diagnostics, "Startup", "grub-snapshots", "GRUB snapshot menu", "Check whether grub-btrfs updates the boot menu and which folder it watches.", Inspect, "systemctl", &["show", "grub-btrfsd.service", "-p", "ActiveState,LoadState,UnitFileState,ExecStart", "--no-pager"])),
    ("limine-snapper-sync", (Diagnostics, "Startup", "limine-snapshots", "Limine snapshot menu", "Check whether Snapper snapshots are synced to the Limine boot menu.", Inspect, "systemctl", &["show", "limine-snapper-sync.service", "-p", "ActiveState,LoadState,UnitFileState", "--no-pager"])),
    ("limine-snapper-restore", (Storage, "Backups", "limine-restore", "Restore a Limine snapshot", "Replaces the root filesystem and kernels with a snapshot you choose. Newer system changes are lost. Back up first.", Interactive, "sudo", &["limine-snapper-restore"])),
    ("timeshift", (Storage, "Backups", "timeshift-restore", "Restore a Timeshift snapshot", "Overwrites system files and can reinstall GRUB. Also works from live media. Check the snapshot and target disk before you confirm.", Interactive, "sudo", &["timeshift", "--restore"])),
    ("systemd-cryptenroll", (Diagnostics, "Security", "tpm-devices", "TPM2 devices", "List TPM2 chips systemd can use for disk unlocking. Nothing is enrolled.", Inspect, "systemd-cryptenroll", &["--tpm2-device=list"])),
];

// These read or change UEFI variables, so they are useless after a BIOS boot.
#[rustfmt::skip]
const UEFI: &[(Name, Task)] = &[
    ("efibootmgr", (Diagnostics, "Startup", "uefi-entries", "UEFI boot entries", "Review firmware boot entries and their order.", Inspect, "efibootmgr", &[])),
    ("mokutil", (Diagnostics, "Security", "mok-enrolled", "Enrolled machine owner keys", "List the extra signing keys that shim trusts.", Inspect, "mokutil", &["--list-enrolled"])),
    ("mokutil", (Diagnostics, "Security", "mok-pending", "Pending machine owner keys", "List keys waiting for confirmation at the next restart.", Inspect, "mokutil", &["--list-new"])),
    ("sbctl", (Diagnostics, "Security", "sbctl-status", "Secure Boot key status", "Check setup mode and vendor keys with sbctl.", Inspect, "sbctl", &["status"])),
    ("update-secureboot-policy", (Diagnostics, "Security", "mok-enroll", "Enroll the driver signing key", "Trusts modules signed with this computer's existing DKMS key. Set a one-time password, restart and confirm it in MokManager.", Interactive, "sudo", &["update-secureboot-policy", "--enroll-key"])),
];

const BOOT_REPAIR: Task = (
    Diagnostics,
    "Startup",
    "boot-repair",
    "Boot-Repair",
    "Can reinstall GRUB and change disks. Back up first and use live media if the system does not start. Decline the report upload to keep disk details private.",
    Interactive,
    "boot-repair-pkexec",
    &[],
);

#[rustfmt::skip]
const GRUB: &[(Name, Task)] = &[
    ("grub-pc", (Diagnostics, "Startup", "grub-reinstall", "Reinstall GRUB", "Rewrites the boot loader on disks you select. A wrong disk can stop another system from starting. Do not run this in a live session.", Interactive, "sudo", &["dpkg-reconfigure", "grub-pc"])),
    ("grub-efi-amd64", (Diagnostics, "Startup", "grub-reinstall", "Reinstall GRUB", "Rewrites GRUB on the EFI partition after the setup questions, with no final confirmation. Do not run this in a live session.", Interactive, "sudo", &["dpkg-reconfigure", "grub-efi-amd64"])),
    ("grub-efi-arm64", (Diagnostics, "Startup", "grub-reinstall", "Reinstall GRUB", "Rewrites GRUB on the EFI partition after the setup questions, with no final confirmation. Do not run this in a live session.", Interactive, "sudo", &["dpkg-reconfigure", "grub-efi-arm64"])),
];

// Some distributions leave the sbin folders out of a user's PATH. sudo still finds these tools.
fn detected(name: &str) -> bool {
    available(name)
        || ["/usr/sbin", "/sbin"]
            .iter()
            .any(|dir| Path::new(dir).join(name).is_file())
}

fn tasks(system: &System, uefi: bool, has: impl Fn(&str) -> bool) -> Vec<Task> {
    let mut found: Vec<Task> = TASKS
        .iter()
        .chain(if uefi { UEFI } else { &[] })
        .filter(|(tool, _)| has(tool))
        .map(|&(_, task)| task)
        .collect();
    if matches!(system.session.as_str(), "x11" | "wayland") && has(BOOT_REPAIR.6) {
        found.push(BOOT_REPAIR);
    }
    // Only Debian's maintainer scripts ask before reinstalling GRUB.
    if system.manager == Some(Manager::Apt)
        && let Some(packages) = &system.packages
        && let Some(&(_, task)) = GRUB.iter().find(|(name, _)| packages.contains(*name))
    {
        found.push(task);
    }
    found
}

pub(super) fn add(items: &mut Vec<Item>, system: &System) {
    let uefi = Path::new("/sys/firmware/efi").is_dir();
    items.extend(tasks(system, uefi, detected).into_iter().map(
        |(page, group, id, title, detail, mode, program, args)| Item {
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
        },
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn system(manager: Manager, packages: &[&str]) -> System {
        System {
            manager: Some(manager),
            session: "wayland".into(),
            packages: Some(packages.iter().map(|p| p.to_string()).collect()),
            ..System::default()
        }
    }

    fn find(tasks: &[Task], id: &str) -> Option<Task> {
        tasks.iter().copied().find(|task| task.2 == id)
    }

    #[test]
    fn hides_everything_without_tools() {
        let arch = system(Manager::Pacman, &["grub"]);
        assert!(tasks(&arch, true, |_| false).is_empty());
    }

    #[test]
    fn only_known_commands_can_change_the_system() {
        let debian = system(Manager::Apt, &["grub-pc"]);
        let all = tasks(&debian, true, |_| true);
        let ids: HashSet<_> = all.iter().map(|task| task.2).collect();
        assert_eq!(ids.len(), all.len());
        let mut changes = Vec::new();
        for (page, .., mode, program, args) in all {
            assert_ne!(page, Page::Apps);
            // Disks, keys and confirmations must come from the user.
            assert!(args.iter().all(|arg| {
                !arg.contains("/dev/")
                    && !matches!(*arg, "-y" | "--yes" | "--force" | "--snapshot" | "--import")
            }));
            match mode {
                Inspect => assert_ne!(program, "sudo"),
                Interactive => changes.push(format!("{program} {}", args.join(" "))),
                Mode::Tweak => panic!("Recovery tasks cannot be desktop tweaks"),
            }
        }
        changes.sort();
        assert_eq!(
            changes,
            [
                "boot-repair-pkexec ",
                "sudo dpkg-reconfigure grub-pc",
                "sudo limine-snapper-restore",
                "sudo systemctl enable --now grub-btrfsd.service",
                "sudo timeshift --restore",
                "sudo update-secureboot-policy --enroll-key",
            ]
        );
    }

    #[test]
    fn grub_reinstall_follows_the_installed_debian_package() {
        for (package, manager, expected) in [
            ("grub-pc", Manager::Apt, Some("grub-pc")),
            ("grub-efi-amd64", Manager::Apt, Some("grub-efi-amd64")),
            ("grub-efi-arm64", Manager::Apt, Some("grub-efi-arm64")),
            ("grub-efi-amd64-bin", Manager::Apt, None),
            ("grub-pc", Manager::Dnf, None),
            ("grub", Manager::Pacman, None),
        ] {
            let list = tasks(&system(manager, &[package]), true, |_| false);
            let target = find(&list, "grub-reinstall").and_then(|task| task.7.last().copied());
            assert_eq!(target, expected, "{package}");
        }
    }

    #[test]
    fn respects_firmware_and_session() {
        let mut console = system(Manager::Apt, &[]);
        console.session = "tty".into();
        let bios = tasks(&console, false, |_| true);
        for id in ["uefi-entries", "mok-enroll", "sbctl-status", "boot-repair"] {
            assert!(find(&bios, id).is_none(), "{id}");
        }
        assert!(find(&bios, "timeshift-restore").is_some());
        assert!(find(&bios, "tpm-devices").is_some());
    }
}
