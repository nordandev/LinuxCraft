// Made by Nordan
use super::Id;
use crate::catalog::Page;
use crate::system::available;
use std::process::{Command, Stdio};

#[derive(Debug, Clone)]
pub(super) struct Tool {
    pub page: Page,
    pub group: Id,
    pub title: String,
    pub detail: String,
    program: Id,
    panel: Option<String>,
}

impl Tool {
    pub fn matches(&self, query: &str) -> bool {
        let terms = format!(
            "{} {} {} {} {} {}",
            self.title,
            self.detail,
            self.group,
            self.page.title(),
            self.program,
            self.panel.as_deref().unwrap_or_default()
        )
        .to_lowercase();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|word| terms.contains(word))
    }

    pub fn open(&self) -> Result<(), String> {
        let mut child = Command::new(self.program)
            .args(self.panel.as_deref())
            .stdin(Stdio::null())
            .spawn()
            .map_err(|e| format!("Could not open {}. {e}", self.title))?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
}

#[rustfmt::skip]
fn category(name: &str) -> Id {
    let name = name.trim_start_matches("kcm_");
    for (group, words) in [
        ("Appearance", &["theme", "color", "colour", "style", "lookandfeel", "font", "wallpaper", "appearance", "icon", "cursor", "decoration", "splash", "nightlight"][..]),
        ("Input", &["mouse", "keyboard", "touch", "tablet", "gestur", "shortcut", "input", "joystick", "gamepad", "keys", "wacom", "access", "a11y"]),
        ("Window management", &["kwin", "effect", "window", "desktop", "workspace", "edge", "task", "screenlocker", "animation", "virtual", "tiling"]),
        ("Connections", &["network", "wifi", "bluetooth", "blue", "connection", "proxy", "sharing", "smb", "kdeconnect", "remote", "firewall"]),
        ("Devices", &["display", "screen", "output", "sound", "audio", "printer", "power", "battery", "energy", "device", "camera", "removable", "thunderbolt"]),
        ("Session", &["login", "user", "account", "session", "startup", "autostart", "sddm", "lock", "privacy", "history", "password", "wallet"]),
    ] {
        if words.iter().any(|word| name.contains(word)) {
            return group;
        }
    }
    "Preferences"
}

fn parse_panels(program: Id, desktop: Id, output: &str) -> Vec<Tool> {
    let mut panels = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        let (id, desc) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        if !id.starts_with(|c: char| c.is_ascii_alphabetic())
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            || (program.starts_with("kcmshell") && !desc.trim_start().starts_with('-'))
            || (program == "gnome-control-center" && !desc.is_empty())
        {
            continue;
        }
        let desc = desc.trim_start_matches([' ', '\t', '-']).trim();
        let short = id.trim_start_matches("kcm_");
        let mut title = match short {
            "kscreen" => "Displays",
            "nightlight" => "Night Light",
            "fontinst" => "Font management",
            "gamecontroller" => "Game controllers",
            "kded" => "Background services",
            "keys" => "Keyboard shortcuts",
            "kwin_effects" => "Desktop effects",
            "kwin_scripts" => "Window scripts",
            "kwin_virtualdesktops" => "Virtual desktops",
            "kwindecoration" => "Title bars and borders",
            "kwinoptions" => "Window behavior",
            "kwinrules" => "Window rules",
            "kwinscreenedges" => "Screen edges",
            "kwintabbox" => "Task switcher",
            "kwintouchscreen" => "Touchscreen gestures",
            "kwinxwayland" => "XWayland shortcuts",
            "landingpage" => "Quick settings",
            "lookandfeel" => "Global theme",
            "mobile_power" | "powerdevilprofilesconfig" => "Power management",
            "plasmasearch" => "Desktop search",
            "qtquicksettings" => "Qt Quick settings",
            "recentFiles" => "Recent files",
            "regionandlang" => "Region and language",
            "screenlocker" => "Screen locking",
            "smserver" => "Desktop session",
            "solid_actions" => "Device actions",
            "soundtheme" => "Notification sounds",
            "spellchecking" => "Spell checking",
            "splashscreen" => "Splash screen",
            "virtualkeyboard" => "On-screen keyboard",
            "webshortcuts" => "Web shortcuts",
            "wifi" => "Wi-Fi",
            "a11y" => "Accessibility",
            _ => short,
        }
        .replace(['-', '_'], " ");
        if let Some(first) = title.get_mut(0..1) {
            first.make_ascii_uppercase();
        }
        let detail = if !desc.is_empty() && desc != title && desc != "No description available" {
            format!("{desktop} / {desc}")
        } else {
            format!("Open this panel in {desktop} settings.")
        };
        panels.push(Tool {
            page: Page::Tweaks,
            group: category(&id.to_ascii_lowercase()),
            program,
            title,
            detail,
            panel: Some(id.to_owned()),
        });
    }
    panels
}

pub(super) fn discover(desktop: &str) -> Vec<Tool> {
    let de = desktop.to_ascii_lowercase();
    let mut tools = Vec::new();
    let wrapper = if de.contains("kde") || de.contains("plasma") {
        ["kcmshell6", "kcmshell5"]
            .into_iter()
            .find(|p| available(p))
            .map(|p| (p, "--list", "KDE Plasma"))
    } else if de.contains("gnome") && available("gnome-control-center") {
        Some(("gnome-control-center", "-l", "GNOME"))
    } else {
        None
    };
    if let Some((program, flag, desktop)) = wrapper
        && let Ok(result) = Command::new(program)
            .arg(flag)
            .env("LANGUAGE", "en")
            .env("LC_ALL", "C")
            .output()
        && result.status.success()
    {
        tools = parse_panels(program, desktop, &String::from_utf8_lossy(&result.stdout));
    }

    for &(page, group, id, title, detail) in TOOLS {
        if (id == "arandr" && std::env::var_os("WAYLAND_DISPLAY").is_some())
            || (id == "wdisplays"
                && !["hyprland", "sway", "wayfire"]
                    .iter()
                    .any(|wm| de.contains(wm)))
            || ([
                "gnome-control-center",
                "gnome-tweaks",
                "gnome-extensions-app",
            ]
            .contains(&id)
                && !de.contains("gnome"))
            || !available(id)
        {
            continue;
        }
        tools.push(Tool {
            page,
            group,
            title: title.into(),
            detail: detail.into(),
            program: id,
            panel: None,
        });
    }
    tools.sort_by(|a, b| (a.group, &a.title).cmp(&(b.group, &b.title)));
    tools
}

use Page::{Diagnostics, Storage, Tweaks, Updates};
#[rustfmt::skip]
const TOOLS: &[(Page, Id, Id, Id, Id)] = &[
        (Tweaks, "Preferences", "systemsettings", "KDE System Settings", "Configure the Plasma desktop and connected devices."),
        (Tweaks, "Preferences", "gnome-control-center", "GNOME Settings", "Open the full control center."),
        (Tweaks, "Preferences", "gnome-tweaks", "GNOME Tweaks", "Adjust fonts, window controls and startup apps."),
        (Tweaks, "Preferences", "gnome-extensions-app", "GNOME Extensions", "Manage installed shell extensions."),
        (Tweaks, "Preferences", "extension-manager", "Extension Manager", "Browse and configure GNOME Shell extensions."),
        (Tweaks, "Preferences", "xfce4-settings-manager", "Xfce Settings", "Manage desktop preferences and hardware."),
        (Tweaks, "Preferences", "cinnamon-settings", "Cinnamon Settings", "Change desktop, panel and window settings."),
        (Tweaks, "Preferences", "mate-control-center", "MATE Control Center", "Manage MATE preferences."),
        (Tweaks, "Preferences", "lxqt-config", "LXQt Configuration Center", "Manage LXQt preferences."),
        (Tweaks, "Preferences", "cosmic-settings", "COSMIC Settings", "Manage the COSMIC desktop."),
        (Tweaks, "Appearance", "qt6ct", "Qt 6 appearance", "Configure Qt themes, fonts and palettes."),
        (Tweaks, "Appearance", "qt5ct", "Qt 5 appearance", "Configure Qt themes, fonts and palettes."),
        (Tweaks, "Appearance", "kvantummanager", "Kvantum Manager", "Choose a Qt widget theme."),
        (Tweaks, "Appearance", "nwg-look", "GTK appearance", "Choose GTK fonts, icons and cursor themes."),
        (Tweaks, "Appearance", "lxappearance", "LXAppearance", "Choose a GTK theme, fonts and icons."),
        (Tweaks, "Appearance", "font-manager", "Font Manager", "Preview and manage installed fonts."),
        (Tweaks, "Connections", "nm-connection-editor", "Network connections", "Manage wired, Wi-Fi and VPN profiles."),
        (Tweaks, "Connections", "blueman-manager", "Bluetooth devices", "Discover and pair devices with Blueman."),
        (Tweaks, "Connections", "gufw", "Firewall settings", "View and manage UFW rules in Gufw."),
        (Tweaks, "Connections", "firewall-config", "Firewall zones", "Manage firewalld zones and services."),
        (Tweaks, "Devices", "pavucontrol", "Audio routing", "Choose input, output and per-app volume."),
        (Tweaks, "Devices", "easyeffects", "Audio effects", "Configure microphones and output effects."),
        (Tweaks, "Devices", "qpwgraph", "PipeWire graph", "Route audio and video between devices and apps."),
        (Tweaks, "Devices", "system-config-printer", "Printers", "Manage printer queues and default printers."),
        (Tweaks, "Devices", "nvidia-settings", "NVIDIA settings", "Open the graphics driver's control panel."),
        (Tweaks, "Devices", "arandr", "Monitor layout", "Position and rotate monitors on X11."),
        (Tweaks, "Devices", "wdisplays", "Wayland displays", "Configure outputs on wlroots desktops."),
        (Tweaks, "Session", "flatseal", "Flatpak permissions", "Review sandbox permissions per app."),
        (Tweaks, "Session", "ksystemlog", "System logs", "Browse log files in KSystemLog."),
        (Tweaks, "Session", "menulibre", "Application menu", "Edit launchers and menu entries."),
        (Tweaks, "Session", "kmenuedit", "KDE menu editor", "Edit application launchers and categories."),
        (Tweaks, "Session", "grub-customizer", "Boot menu", "Review boot order and GRUB appearance."),
        (Updates, "Software", "plasma-discover", "Discover", "Manage updates, software sources and add-ons."),
        (Updates, "Software", "gnome-software", "GNOME Software", "Install apps and review updates."),
        (Updates, "Software", "pamac-manager", "Pamac", "Browse package sources, installs and updates."),
        (Updates, "Software", "synaptic", "Synaptic", "Manage Debian packages and repositories."),
        (Updates, "Software", "software-properties-gtk", "Software sources", "Configure Ubuntu software sources and drivers."),
        (Updates, "Software", "mintupdate", "Mint Update Manager", "Review updates and kernel versions."),
        (Updates, "Software", "gnome-firmware", "Firmware updates", "Review device firmware with GNOME Firmware."),
        (Storage, "Backups", "timeshift-gtk", "Timeshift", "Create and restore system snapshots."),
        (Storage, "Backups", "deja-dup", "Déjà Dup", "Schedule and restore personal file backups."),
        (Storage, "Backups", "pika-backup", "Pika Backup", "Manage Borg backup archives."),
        (Storage, "Backups", "vorta", "Vorta", "Manage encrypted Borg backups and schedules."),
        (Storage, "Backups", "backintime-qt", "Back In Time", "Manage incremental snapshots of personal files."),
        (Storage, "Backups", "btrfs-assistant", "Btrfs Assistant", "Manage Btrfs subvolumes and Snapper snapshots."),
        (Storage, "Disk tools", "filelight", "Filelight", "Explore a map of disk usage."),
        (Storage, "Disk tools", "baobab", "Disk Usage Analyzer", "Find large folders and compare sizes."),
        (Storage, "Disk tools", "gnome-disks", "GNOME Disks", "Inspect storage devices, partitions and SMART data."),
        (Storage, "Disk tools", "partitionmanager", "KDE Partition Manager", "Inspect disks and plan partition changes."),
        (Storage, "Disk tools", "gparted", "GParted", "Inspect devices and plan partition changes."),
        (Storage, "Disk tools", "bleachbit", "BleachBit", "Preview cache and temporary file cleanup."),
        (Diagnostics, "Monitors", "plasma-systemmonitor", "Plasma System Monitor", "View running processes, sensors and system load."),
        (Diagnostics, "Monitors", "gnome-system-monitor", "GNOME System Monitor", "View CPU, memory, processes and file systems."),
        (Diagnostics, "Monitors", "kinfocenter", "KDE Info Center", "Inspect hardware, graphics and system information."),
        (Diagnostics, "Monitors", "hardinfo2", "HardInfo", "View hardware details and benchmarks."),
        (Diagnostics, "Monitors", "missioncenter", "Mission Center", "Monitor hardware utilization and apps."),
        (Diagnostics, "Monitors", "virt-manager", "Virtual machines", "Manage virtual machines in Virtual Machine Manager."),
        (Diagnostics, "Monitors", "systemd-manager", "Systemd Manager", "Inspect system services."),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_real_panel_ids_become_single_arguments() {
        let list = parse_panels(
            "kcmshell6",
            "KDE Plasma",
            "Available modules:\n kcm_keyboard  - Keyboard\n --help - bad\n foo;bar - bad\n kcm_kwin_effects - Desktop Effects\n",
        );
        assert_eq!(list.len(), 2);
        assert!(list[0].matches("kde input keyboard"));
        assert_eq!(list[1].panel.as_deref(), Some("kcm_kwin_effects"));
        assert_eq!(list[1].group, "Window management");
        let gnome = parse_panels(
            "gnome-control-center",
            "GNOME",
            "Available panels:\n  wifi\n  display\n  --bad\n",
        );
        assert_eq!(gnome.len(), 2);
        assert!(gnome[0].matches("connections wifi"));
    }
}
