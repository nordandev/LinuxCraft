// Made by Nordan
use super::{
    App, Detail, Id, Message, Step, background, history, hyprsave, network, profiles, thumbnails,
    top, trash,
};
use crate::catalog::Page;
use iced::{Task, widget::operation};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Entry {
    pub page: Page,
    pub group: Id,
    pub id: Id,
    pub title: Id,
    pub detail: Id,
    pub input: Option<Id>,
}

#[rustfmt::skip]
const fn entry(page:Page, group:Id, id:Id, title:Id, detail:Id, input:Option<Id>) -> Entry {
    Entry { page, group, id, title, detail, input }
}

use Page::{Diagnostics, Storage, Tweaks, Updates};
const HOST: Option<Id> = Some("Hostname or IP address");
const NAME: Option<Id> = Some("Profile name");

#[rustfmt::skip]
const ENTRIES: &[Entry] = &[
    entry(Updates, "Software sources", "aur-build", "Build an AUR helper", "High risk. Build a community package as your user. Inspect every build file before continuing.", Some("yay or paru")),
    entry(Updates, "Software sources", "source-setup", "Set up a third-party source", "High risk. External repositories can replace system packages. Check the provider first.", Some("chaotic-aur, cachyos, terra-add, terra or ppa:owner/name")),
    entry(Updates, "Package repair", "reinstall-native", "Reinstall distribution packages", "High risk. Check installed versions and repository availability before reinstalling.", Some("pacman or apt")),
    entry(Storage, "Files", "broken-shortcut", "Remove a broken shortcut", "High risk. Move a broken application link out of the menu. Check removable drives first.", Some("list or a file name ending in .desktop")),
    entry(Storage, "Backups", "snapshot-boot", "Boot a snapshot once", "High risk. Use an existing snapshot entry at the next boot. Keep a working fallback.", Some("list or snapshot entry")),
    entry(Tweaks, "Hyprland configuration", "hypr-rule", "Create a Hyprland rule", "High risk. Configure a window, layer or workspace rule.", Some("window match.class=kitty float=true")),
    entry(Tweaks, "Hyprland configuration", "hypr-preset", "Choose a Hyprland preset", "High risk. Apply a bundled desktop configuration. Review the saved file first.", Some("balanced, glass, focus, light, contrast or undo")),
    entry(Diagnostics, "Processes", "wine-session", "Stop a Wine or Proton session", "High risk. Unsaved work in the selected session may be lost. Try stop before force.", Some("list, stop PID:START or force PID:START")),
    entry(Diagnostics, "Security", "ssh-setup", "Set up OpenSSH", "High risk. Manage the server or send your public key to a host you control.", Some("install, check, start or copy user@host")),
    entry(Diagnostics, "Security", "mok-import", "Enroll a signing certificate", "High risk. Verify the public certificate fingerprint. Finish enrollment at restart.", Some("/absolute/path/to/certificate.der")),
    entry(Storage, "Security", "tpm-boot", "Use TPM2 for a data volume at boot", "High risk. Keep a tested recovery passphrase. Use an already enrolled data disk.", Some("NAME LUKS2-UUID")),
    entry(Diagnostics, "Security", "firefox-hardening", "Apply a Firefox privacy profile", "High risk. Close Firefox before changing profile settings. Some sites may break.", Some("list, preset home/PROFILE or undo home/PROFILE")),
    entry(Diagnostics, "Security", "app-sandbox", "Configure a Flatpak sandbox", "High risk. Limit permissions for an individual application.", Some("org.example.App no-network or undo org.example.App")),
    entry(Diagnostics, "Security", "firejail-profile", "Create a Firejail profile", "High risk. Add restrictions to an installed profile for a native application. Launch it explicitly through Firejail.", Some("firefox no-video no-audio or undo firefox")),
    entry(Tweaks, "Session", "service-create", "Create a systemd service", "High risk. Review the executable and service account. The unit stays inactive.", Some("user sync memory=256 /usr/bin/syncthing serve")),
    entry(Storage, "Backups", "bootloader-repair", "Reinstall the UEFI boot loader", "High risk. Back up the EFI partition. A failed install may prevent startup.", Some("systemd-boot ESP PARTUUID or grub ESP PARTUUID FOLDER")),
    entry(Tweaks, "Kernel", "input-policy", "Configure SysRq or sudo feedback", "High risk. SysRq controls emergency shortcuts. Password feedback can disclose password length.", Some("sysrq off/sync/disk/restart/undo or sudo-feedback on/off/undo")),
    entry(Storage, "Disks", "io-change", "Change a disk I/O scheduler", "High risk. Check disk names and types under Disk I/O schedulers. Enter one disk and a scheduler.", Some("sda mq-deadline")),
    entry(Storage, "Cleanup", "trash", "Empty home trash", "High risk. Review the size and files before permanent deletion.", None),
    entry(Storage, "Memory", "swap-create", "Create a 1 GiB swap file", "High risk. Creates and activates swap on the root filesystem. Memory contents may be written to disk.", None),
    entry(Storage, "Security", "tpm-enroll", "Unlock a LUKS2 disk with TPM2 and PIN", "High risk. Adds a way to unlock an encrypted volume. Verify your recovery passphrase first.", Some("LUKS2 UUID")),
    entry(Storage, "Cleanup", "thumbnails", "Clear thumbnail cache", "Review cached previews for this account.", None),
    entry(Tweaks, "Hyprland configuration", "save-hyprland", "Save Hyprland changes", "High risk. Back up the configuration and save changes from this window.", None),
    entry(Tweaks, "Hyprland configuration", "undo-hyprland", "Remove saved Hyprland changes", "High risk. Review the block LinuxCraft will remove from your configuration.", None),
    entry(Tweaks, "Profiles", "list-profiles", "List setup profiles", "Show saved profile names.", None),
    entry(Tweaks, "Profiles", "save-profile", "Save setup profile", "Save the current desktop switches and selected applications to a new file.", NAME),
    entry(Tweaks, "Profiles", "load-profile", "Apply setup profile", "Review differences and missing applications before applying a saved profile.", NAME),
    entry(Diagnostics, "Network checks", "ping", "Ping a host", "Send four requests to one host.", HOST),
    entry(Diagnostics, "Network checks", "traceroute", "Trace a route", "Send network probes to trace a single destination.", HOST),
    entry(Diagnostics, "Network checks", "lookup", "Look up a hostname or address", "Use the system resolver. This may contact a DNS server.", HOST),
    entry(Diagnostics, "Local activity", "history", "Local action history", "Show recent desktop tasks. Enable recording in Settings.", None),
    entry(Diagnostics, "Local activity", "clear-history", "Clear action history", "High risk. Permanently remove the LinuxCraft action log.", None),
    entry(Diagnostics, "Advanced", "custom-command", "Run a custom command", "High risk. Run a trusted local executable with space-separated arguments. No shell expansion.", Some("/absolute/path argument")),
];

#[derive(Debug, Clone)]
pub(super) enum Job {
    #[cfg(windows)]
    Preview,
    Advanced(crate::advanced::Review),
    Launch(super::tools::Tool),
    Trash(trash::Review),
    Thumbnails(thumbnails::Review),
    Hyprland(hyprsave::Review),
    Network(Id, String),
    Clear,
    Custom(String),
    Enroll(String),
    Swap,
    Scheduler(String, crate::admin::Scheduler),
}

impl Job {
    pub fn describe(&self) -> String {
        match self {
            #[cfg(windows)]
            Self::Preview => "This preview will not change your computer.".into(),
            Self::Advanced(review) => review.description.clone(),
            Self::Launch(tool) => format!("Open {}?\n\n{}", tool.title, tool.detail),
            Self::Trash(r) => r.describe(),
            Self::Thumbnails(r) => r.describe(),
            Self::Hyprland(r) => r.describe(),
            Self::Network(kind, host) => network::preview(kind, host).unwrap_or_else(|e| e),
            Self::Clear => {
                "Permanently delete the local LinuxCraft action history for this account?".into()
            }
            Self::Enroll(uuid) => crate::admin::enroll_plan(uuid),
            Self::Swap => crate::admin::SWAP_PLAN.into(),
            Self::Scheduler(_, plan) => plan.describe(),
            Self::Custom(line) => format!(
                "High risk. This program runs with your permissions and can change or delete files. Check each argument. Never enter secrets.\n\n{line}"
            ),
        }
    }

    pub fn button(&self) -> Id {
        match self {
            #[cfg(windows)]
            Self::Preview => "Continue",
            Self::Launch(_) => "Open tool",
            Self::Trash(_) => "Empty trash",
            Self::Thumbnails(_) => "Delete thumbnails",
            Self::Hyprland(_) => "Update configuration",
            Self::Network(..) => "Run check",
            Self::Clear => "Delete history",
            Self::Advanced(_)
            | Self::Custom(_)
            | Self::Enroll(_)
            | Self::Swap
            | Self::Scheduler(..) => "Review in terminal",
        }
    }

    pub fn apply(&self) -> Result<String, String> {
        match self {
            #[cfg(windows)]
            Self::Preview => Err("This task requires Linux.".into()),
            Self::Advanced(review) => super::terminal(
                "--review-advanced",
                &[review.id, &review.input, &review.digest()],
            ),
            Self::Launch(tool) => tool.open().map(|()| {
                format!(
                    "Started {}. Check the result in that application.",
                    tool.title
                )
            }),
            Self::Trash(r) => r.apply(),
            Self::Thumbnails(r) => r.apply(),
            Self::Hyprland(r) => r.apply(),
            Self::Network(kind, host) => network::run(kind, host),
            Self::Clear => history::clear(),
            Self::Custom(line) => super::terminal("--review-command", &[line]),
            Self::Enroll(uuid) => super::terminal("--review-enroll", &[uuid]),
            Self::Swap => super::terminal("--review-swap", &[]),
            Self::Scheduler(input, plan) => {
                super::terminal("--review-scheduler", &[input, &plan.disk, &plan.current])
            }
        }
    }
}

impl App {
    pub(super) fn review_tool(&mut self, tool: super::tools::Tool) {
        self.focus = None;
        let task = entry(
            tool.page,
            tool.group,
            "external-tool",
            "Open external tool",
            "High risk. Check the target and permissions before continuing.",
            None,
        );
        self.detail = Some(Detail::Confirm(task, Box::new(Job::Launch(tool))));
    }
}

// Probe tools once per catalog refresh, outside the UI frame loop.
pub(super) fn discover(system: &crate::system::System) -> Vec<Entry> {
    let hyprland = system.desktop.to_ascii_lowercase().contains("hyprland");
    ENTRIES
        .iter()
        .copied()
        .filter(|e| {
            use crate::system::Manager;
            match e.id {
                "aur-build" => return system.manager == Some(Manager::Pacman),
                "reinstall-native" => {
                    return matches!(system.manager, Some(Manager::Pacman | Manager::Apt));
                }
                "app-sandbox" => return !cfg!(windows) && crate::system::available("flatpak"),
                "tpm-boot" | "tpm-enroll" => return !cfg!(windows) && crate::admin::has_tpm(),
                "swap-create" => return !cfg!(windows) && crate::admin::has_swap_tools(),
                "mok-import" => return !cfg!(windows) && crate::system::available("mokutil"),
                "snapshot-boot" | "bootloader-repair" => {
                    return !cfg!(windows) && std::path::Path::new("/sys/firmware/efi").is_dir();
                }
                _ => (),
            }
            e.group != "Hyprland configuration" || hyprland
        })
        .collect()
}

impl App {
    pub(super) fn visible_local(&self) -> impl Iterator<Item = Entry> + '_ {
        self.local.iter().copied().filter(|e| {
            if self.query.is_empty() {
                e.page == self.page && (self.filter == "All" || self.filter == e.group)
            } else {
                let text = format!(
                    "{} {} {} {} {}",
                    e.id,
                    e.group,
                    e.title,
                    e.detail,
                    e.page.title()
                )
                .to_lowercase();
                self.query
                    .to_lowercase()
                    .split_whitespace()
                    .all(|word| text.contains(word))
            }
        })
    }

    pub(super) fn start_local(&mut self, entry: Entry) -> Task<Message> {
        self.focus = None;
        if matches!(entry.id, "history" | "list-profiles") {
            self.report(
                entry.title,
                if entry.id == "history" {
                    history::read()
                } else {
                    profiles::list()
                },
            );
            return top();
        }
        if entry.input.is_some() {
            let initial = match (entry.id, self.system.manager) {
                ("reinstall-native", Some(crate::system::Manager::Pacman)) => "pacman",
                ("reinstall-native", Some(crate::system::Manager::Apt)) => "apt",
                _ => "",
            };
            self.detail = Some(Detail::Input(entry, initial.into()));
            return Task::batch([top(), operation::focus("local-input")]);
        }
        let applied = self.hyprland.clone();
        self.busy = Some("Preparing review...");
        background(
            move || prepare(entry.id, &applied),
            move |result| Message::Prepared(entry, result.map(Box::new)),
        )
    }

    pub(super) fn submit_input(&mut self, entry: Entry, value: String) -> Task<Message> {
        let value = value.trim();
        if let Some(task) = crate::advanced::find(entry.id) {
            self.focus = None;
            self.busy = Some("Preparing review...");
            if let Some(list) = crate::advanced::listing(entry.id, value) {
                return background(list, move |result| Message::Listed(entry.title, result));
            }
            let input = value.to_owned();
            return background(
                move || task.review(&input).map(Job::Advanced),
                move |result| Message::Prepared(entry, result.map(Box::new)),
            );
        }
        let result = match entry.id {
            "io-change" => {
                crate::admin::Scheduler::read(value).map(|p| Job::Scheduler(value.to_owned(), p))
            }
            "tpm-enroll" => crate::admin::check_uuid(value).map(|_| Job::Enroll(value.to_owned())),
            "save-profile" => {
                let selected = self.selected_apps().collect::<Vec<_>>();
                let result = profiles::save(value, &self.items, &selected);
                self.report(entry.title, result);
                return top();
            }
            "load-profile" => {
                match profiles::load(value, &self.items) {
                    Ok(ids) if ids.is_empty() => self.report(
                        entry.title,
                        Ok("This profile already matches your system.".into()),
                    ),
                    Ok(ids) => self.review(ids, true),
                    Err(e) => self.report(entry.title, Err(e)),
                }
                return top();
            }
            "custom-command" => {
                crate::cli::custom_args(value).map(|_| Job::Custom(value.to_owned()))
            }
            kind => network::preview(kind, value).map(|_| Job::Network(kind, value.to_owned())),
        };
        match result {
            Ok(job) => self.detail = Some(Detail::Confirm(entry, Box::new(job))),
            Err(error) => self.report(entry.title, Err(error)),
        }
        top()
    }
}

fn prepare(id: Id, applied: &[Step]) -> Result<Job, String> {
    match id {
        "swap-create" => crate::admin::check_swap().map(|_| Job::Swap),
        "trash" => trash::review().map(Job::Trash),
        "thumbnails" => thumbnails::review().map(Job::Thumbnails),
        "save-hyprland" | "undo-hyprland" => {
            hyprsave::review(applied, id == "undo-hyprland").map(Job::Hyprland)
        }
        "clear-history" => Ok(Job::Clear),
        _ => Err("Unknown task.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn advanced_entries_are_unique_and_require_input_and_review() {
        for action in crate::advanced::ACTIONS {
            let mut matching = ENTRIES.iter().filter(|e| e.id == action.id);
            let entry = matching.next().unwrap();
            assert!(entry.input.is_some() && entry.detail.starts_with("High risk."));
            assert!(matching.next().is_none());
            assert_eq!(
                crate::advanced::ACTIONS
                    .iter()
                    .filter(|op| op.id == entry.id)
                    .count(),
                1
            );
        }
    }
}
