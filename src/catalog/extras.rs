// Made by Nordan
use super::{Item, Manager, Mode, Page, Step, System, available};
type Name = &'static str;
type Preference = (Name, Name, Name, Name);
type KdePreference = (Name, Name, Name, Name, Name, Name, Name);

// Defaults apply only when the key is absent. Verification reads the stored value.
#[rustfmt::skip]
pub(super) const PLASMA: &[KdePreference] = &[
    ("wrap-desktops", "Wrap around when switching desktops", "KWin", "kwinrc", "Windows", "RollOverDesktops", "false"),
    ("focus-pointer", "Prefer the window under the pointer after closing a window", "KWin", "kwinrc", "Windows", "NextFocusPrefersMouse", "false"),
    ("screen-focus", "Keep focus on the current screen", "KWin", "kwinrc", "Windows", "SeparateScreenFocus", "true"),
    ("click-raise", "Raise windows on click", "KWin", "kwinrc", "Windows", "ClickRaise", "true"),
    ("snap-overlap", "Snap only overlapping windows", "KWin", "kwinrc", "Windows", "SnapOnlyWhenOverlapping", "false"),
    ("maximize-edge", "Maximize at the top edge", "KWin", "kwinrc", "Windows", "ElectricBorderMaximize", "true"),
    ("tile-edges", "Tile windows at screen edges", "KWin", "kwinrc", "Windows", "ElectricBorderTiling", "true"),
    ("maximize-double-click", "Maximize on double-clicking a border", "KWin", "kwinrc", "MouseBindings", "DoubleClickBorderToMaximize", "true"),
    ("edit-path", "Editable location bar", "Dolphin", "dolphinrc", "General", "EditableUrl", "false"),
    ("full-path", "Show the full path in the location bar", "Dolphin", "dolphinrc", "General", "ShowFullPath", "false"),
    ("title-path", "Show the full path in the title bar", "Dolphin", "dolphinrc", "General", "ShowFullPathInTitlebar", "false"),
    ("folder-tabs", "Open external folders in new tabs", "Dolphin", "dolphinrc", "General", "OpenExternallyCalledFolderInNewTab", "false"),
    ("tab-bar", "Always show the tab bar", "Dolphin", "dolphinrc", "General", "AlwaysShowTabBar", "false"),
    ("close-tabs", "Show close buttons on tabs", "Dolphin", "dolphinrc", "General", "ShowCloseButtonOnTabs", "true"),
    ("restore-tabs", "Restore open tabs on startup", "Dolphin", "dolphinrc", "General", "RememberOpenedTabs", "true"),
    ("split-view", "Start in split view", "Dolphin", "dolphinrc", "General", "SplitView", "false"),
    ("filter-bar", "Show the filter bar", "Dolphin", "dolphinrc", "General", "FilterBar", "false"),
    ("browse-archives", "Browse archives as folders", "Dolphin", "dolphinrc", "General", "BrowseThroughArchives", "false"),
    ("inline-rename", "Rename files in place", "Dolphin", "dolphinrc", "General", "RenameInline", "true"),
    ("file-toggle", "Show selection buttons on files", "Dolphin", "dolphinrc", "General", "ShowSelectionToggle", "true"),
];

#[rustfmt::skip]
pub(super) const XFCE: &[Preference] = &[
    ("xfce-composite", "Window compositing", "xfwm4", "/general/use_compositing"),
    ("xfce-focus", "Click to focus", "xfwm4", "/general/click_to_focus"),
    ("xfce-raise", "Raise windows on click", "xfwm4", "/general/raise_on_click"),
    ("xfce-snap", "Snap to screen borders", "xfwm4", "/general/snap_to_border"),
    ("xfce-snap-windows", "Snap to other windows", "xfwm4", "/general/snap_to_windows"),
    ("xfce-wrap", "Wrap workspaces", "xfwm4", "/general/wrap_cycle"),
    ("xfce-tile", "Tile windows at screen edges", "xfwm4", "/general/tile_on_move"),
    ("xfce-shadow", "Window shadows", "xfwm4", "/general/show_frame_shadow"),
    ("xfce-sounds", "Play event sounds", "xsettings", "/Net/EnableEventSounds"),
    ("xfce-buttons", "Show button images", "xsettings", "/Gtk/ButtonImages"),
    ("xfce-menus", "Show menu images", "xsettings", "/Gtk/MenuImages"),
];

#[rustfmt::skip]
pub(super) const GNOME: &[Preference] = &[
    ("clock-date", "Show the date", "org.gnome.desktop.interface", "clock-show-date"),
    ("clock-weekday", "Show the day of the week", "org.gnome.desktop.interface", "clock-show-weekday"),
    ("hot-corners", "Enable hot corners", "org.gnome.desktop.interface", "enable-hot-corners"),
    ("locate-pointer", "Locate the pointer with Ctrl", "org.gnome.desktop.interface", "locate-pointer"),
    ("overlay-scroll", "Use overlay scrollbars", "org.gnome.desktop.interface", "overlay-scrolling"),
    ("week-numbers", "Show week numbers in the calendar", "org.gnome.desktop.calendar", "show-weekdate"),
    ("banners", "Show notification banners", "org.gnome.desktop.notifications", "show-banners"),
    ("event-sounds", "Play event sounds", "org.gnome.desktop.sound", "event-sounds"),
    ("volume-overdrive", "Allow volume above 100%", "org.gnome.desktop.sound", "allow-volume-above-100-percent"),
    ("dynamic-workspaces", "Create workspaces as needed", "org.gnome.mutter", "dynamic-workspaces"),
    ("primary-workspaces", "Keep workspaces on the primary display", "org.gnome.mutter", "workspaces-only-on-primary"),
    ("center-windows", "Center new windows", "org.gnome.mutter", "center-new-windows"),
    ("edge-tiling", "Tile windows at screen edges", "org.gnome.mutter", "edge-tiling"),
    ("attach-dialogs", "Attach dialogs to parent windows", "org.gnome.mutter", "attach-modal-dialogs"),
    ("mouse-left", "Left-handed mouse buttons", "org.gnome.desktop.peripherals.mouse", "left-handed"),
    ("mouse-natural", "Natural mouse scrolling", "org.gnome.desktop.peripherals.mouse", "natural-scroll"),
    ("disable-typing", "Pause the touchpad while typing", "org.gnome.desktop.peripherals.touchpad", "disable-while-typing"),
    ("two-finger", "Scroll with two fingers", "org.gnome.desktop.peripherals.touchpad", "two-finger-scrolling-enabled"),
    ("tap-drag", "Tap and drag", "org.gnome.desktop.peripherals.touchpad", "tap-and-drag"),
    ("repeat", "Repeat held keys", "org.gnome.desktop.peripherals.keyboard", "repeat"),
    ("night-light", "Night Light", "org.gnome.settings-daemon.plugins.color", "night-light-enabled"),
    ("idle-dim", "Dim the display when idle", "org.gnome.settings-daemon.plugins.power", "idle-dim"),
    ("hidden-files", "Show hidden files", "org.gtk.Settings.FileChooser", "show-hidden"),
    ("file-folders", "List folders before files", "org.gtk.Settings.FileChooser", "sort-directories-first"),
    ("folder-expand", "Expand folders in list view", "org.gnome.nautilus.list-view", "use-tree-view"),
    ("privacy-apps", "Remember app usage", "org.gnome.desktop.privacy", "remember-app-usage"),
    ("high-contrast", "High contrast", "org.gnome.desktop.a11y.interface", "high-contrast"),
    ("onscreen-keyboard", "Show the on-screen keyboard", "org.gnome.desktop.a11y.applications", "screen-keyboard-enabled"),
    ("sticky-keys", "Sticky keys", "org.gnome.desktop.a11y.keyboard", "stickykeys-enable"),
    ("visual-bell", "Flash the screen for alerts", "org.gnome.desktop.wm.preferences", "visual-bell"),
];

type Check = (Page, Name, Name, Name, Name, Name, &'static [Name]);
use Page::{Diagnostics, Storage};

#[rustfmt::skip]
const CHECKS: &[Check] = &[
    (Diagnostics, "Startup", "previous-errors", "Errors from the previous boot", "Review the last 50 errors before the most recent restart.", "journalctl", &["-b", "-1", "-p", "err", "-n", "50", "--no-pager"]),
    (Diagnostics, "Startup", "secure-boot", "Secure Boot status", "Check the firmware Secure Boot flag.", "mokutil", &["--sb-state"]),
    (Diagnostics, "System", "release-info", "Release and support information", "Look for a support end date supplied by the distribution.", "cat", &["/etc/os-release"]),
    (Diagnostics, "Network", "local-ports", "Local listening ports", "Check TCP and UDP sockets on this computer.", "ss", &["-lntu"]),
    (Diagnostics, "Network", "bluetooth-service", "Bluetooth service", "Review Bluetooth activation and recent service status.", "systemctl", &["show", "bluetooth.service", "-p", "ActiveState,LoadState,UnitFileState", "--no-pager"]),
    (Diagnostics, "Network", "firewalld-state", "Firewall service", "Check whether firewalld is running.", "firewall-cmd", &["--state"]),
    (Diagnostics, "Network", "firewalld-zones", "Active firewall zones", "Review which interfaces belong to each zone.", "firewall-cmd", &["--get-active-zones"]),
    (Diagnostics, "Network", "ufw-state", "UFW service", "Read the activation state of the UFW unit.", "systemctl", &["show", "ufw.service", "-p", "ActiveState,LoadState,UnitFileState", "--no-pager"]),
    (Diagnostics, "Power", "power-services", "Power management services", "Compare TLP and power-profiles-daemon activation.", "systemctl", &["show", "tlp.service", "power-profiles-daemon.service", "-p", "Id,ActiveState,LoadState", "--no-pager"]),
    (Diagnostics, "Software", "flatpak-upgrades", "Available Flatpak updates", "Check configured user remotes for app and runtime updates.", "flatpak", &["remote-ls", "--user", "--updates"]),
    (Diagnostics, "Hardware", "firmware-upgrades", "Available firmware updates", "Compare device firmware with local update metadata.", "fwupdmgr", &["get-updates", "--no-unreported-check"]),
    (Storage, "Disks", "mounts", "Mounted filesystems", "Show sources, destinations and mount options.", "findmnt", &["--real", "-o", "SOURCE,TARGET,FSTYPE,OPTIONS"]),
    (Storage, "Disks", "inode-use", "Free file entries", "Check inode usage on local filesystems.", "df", &["-ih", "-l"]),
    (Storage, "Disks", "discard", "SSD discard support", "Check which drives report support for TRIM.", "lsblk", &["-D"]),
    (Storage, "Disks", "swap", "Swap devices", "Compare size, usage and priority.", "swapon", &["--show"]),
    (Storage, "Disks", "zram", "Compressed memory", "Review zram devices and compression ratios.", "zramctl", &[]),
    (Storage, "Disks", "trim-timer", "Scheduled SSD maintenance", "Check when fstrim is scheduled to run.", "systemctl", &["list-timers", "fstrim.timer", "--all", "--no-pager"]),
    (Storage, "Logs", "boot-history", "Boot history", "List boots recorded in the system journal.", "journalctl", &["--list-boots", "--no-pager", "-n", "25"]),
    (Storage, "Backups", "mount-config", "Filesystem configuration", "Review the devices mounted at startup.", "findmnt", &["--fstab", "-o", "SOURCE,TARGET,FSTYPE"]),
    (Storage, "Backups", "flatpak-manifest", "Flatpak app list", "Copy application IDs for a future reinstall.", "flatpak", &["list", "--app", "--columns=application"]),
    (Storage, "Backups", "btrfs-summary", "Btrfs root usage", "Review allocated and available space on a Btrfs root.", "btrfs", &["filesystem", "usage", "/"]),
    (Storage, "Backups", "zfs-snapshots", "ZFS snapshots", "List available snapshots, size and creation time.", "zfs", &["list", "-t", "snapshot", "-o", "name,used,creation"]),
    (Storage, "Containers", "podman-storage", "Podman disk usage", "Compare image, container and volume sizes.", "podman", &["system", "df"]),
    (Storage, "Containers", "docker-storage", "Docker disk usage", "Inspect storage in the configured Docker context.", "docker", &["system", "df"]),
    (Diagnostics, "Startup", "slow-start", "Slowest startup units", "Rank systemd units by initialization time.", "systemd-analyze", &["blame", "--no-pager"]),
    (Diagnostics, "Startup", "critical-path", "Boot dependencies", "Trace the chain that determined startup time.", "systemd-analyze", &["critical-chain", "--no-pager"]),
    (Diagnostics, "Startup", "autostart", "Enabled system services", "Check which services start automatically.", "systemctl", &["list-unit-files", "--type=service", "--state=enabled", "--no-pager"]),
    (Diagnostics, "Startup", "user-autostart", "User startup services", "List enabled services for this account.", "systemctl", &["--user", "list-unit-files", "--type=service", "--state=enabled", "--no-pager"]),
    (Diagnostics, "Startup", "timers", "Scheduled tasks", "List system timers and their next run times.", "systemctl", &["list-timers", "--all", "--no-pager"]),
    (Diagnostics, "Startup", "bootloader", "Boot loader details", "Review firmware, boot loader and boot entries.", "bootctl", &["status", "--no-pager"]),
    (Diagnostics, "Startup", "kernel-args", "Kernel parameters", "Review the command line used for this boot.", "cat", &["/proc/cmdline"]),
    (Diagnostics, "System", "hostname", "Operating system", "Read the hostname, hardware and OS version.", "hostnamectl", &["status"]),
    (Diagnostics, "System", "clock", "System clock", "Check time zone and synchronization status.", "timedatectl", &["status"]),
    (Diagnostics, "System", "locale", "Language and keyboard", "Check locale, keymap and keyboard layout.", "localectl", &["status"]),
    (Diagnostics, "System", "sessions", "Login sessions", "Show current desktop and console sessions.", "loginctl", &["list-sessions", "--no-pager"]),
    (Diagnostics, "System", "user-failures", "Failed user services", "Find failed units in your user session.", "systemctl", &["--user", "--failed", "--no-pager"]),
    (Diagnostics, "System", "crashes", "Recent application crashes", "Inspect crash metadata for this boot.", "coredumpctl", &["list", "-b", "--no-pager"]),
    (Diagnostics, "System", "warnings", "Kernel warnings", "Show the last 50 kernel warnings and errors.", "journalctl", &["-b", "-k", "-p", "warning", "-n", "50", "--no-pager"]),
    (Diagnostics, "System", "processes", "Running processes", "Compare process names, memory and CPU usage.", "ps", &["-eo", "pid,comm,%cpu,%mem", "--sort=-%cpu"]),
    (Diagnostics, "Hardware", "pci", "PCI devices and drivers", "Identify graphics, network and storage controllers.", "lspci", &["-nnk"]),
    (Diagnostics, "Hardware", "usb", "USB devices", "View devices connected to USB buses.", "lsusb", &[]),
    (Diagnostics, "Hardware", "modules", "Kernel modules", "List loaded drivers and their dependencies.", "lsmod", &[]),
    (Diagnostics, "Hardware", "dkms", "External kernel modules", "Check DKMS builds for installed kernels.", "dkms", &["status"]),
    (Diagnostics, "Hardware", "temperatures", "Temperatures and fans", "Read available hardware sensors.", "sensors", &[]),
    (Diagnostics, "Hardware", "firmware", "Device firmware", "List firmware versions reported by fwupd.", "fwupdmgr", &["get-devices", "--no-unreported-check"]),
    (Diagnostics, "Hardware", "hardware-report", "Hardware summary", "Generate a brief system profile.", "fastfetch", &["--logo", "none", "--pipe"]),
    (Diagnostics, "Hardware", "vm-guest", "Virtualization platform", "Identify a detected virtual machine or container.", "systemd-detect-virt", &[]),
    (Diagnostics, "Graphics", "opengl", "OpenGL renderer", "Inspect the active renderer and driver version.", "glxinfo", &["-B"]),
    (Diagnostics, "Graphics", "vulkan", "Vulkan support", "List Vulkan drivers and compatible GPUs.", "vulkaninfo", &["--summary"]),
    (Diagnostics, "Graphics", "video-accel", "Video acceleration", "List VA-API decode and encode profiles.", "vainfo", &[]),
    (Diagnostics, "Graphics", "nvidia", "NVIDIA GPU status", "Check driver, memory, temperature and utilization.", "nvidia-smi", &[]),
    (Diagnostics, "Graphics", "monitors", "KDE display outputs", "Read screen modes, scaling and refresh rates.", "kscreen-doctor", &["-o"]),
    (Diagnostics, "Graphics", "wayland-outputs", "Wayland capabilities", "Review advertised interfaces and outputs.", "wayland-info", &[]),
    (Diagnostics, "Graphics", "x11-outputs", "X display modes", "Inspect connected X11 displays and resolutions.", "xrandr", &["--query"]),
    (Diagnostics, "Audio", "audio-graph", "Audio devices and streams", "Review PipeWire nodes, routes and defaults.", "wpctl", &["status"]),
    (Diagnostics, "Audio", "audio-server", "Sound server", "Inspect the default source and sink.", "pactl", &["info"]),
    (Diagnostics, "Audio", "alsa", "ALSA devices", "List audio playback hardware.", "aplay", &["-l"]),
    (Diagnostics, "Power", "battery-health", "Battery health", "Read charge, capacity and estimated runtime.", "upower", &["-d"]),
    (Diagnostics, "Power", "power-profiles", "Power profiles", "Check the active profile and available alternatives.", "powerprofilesctl", &["list"]),
    (Diagnostics, "Power", "sleep-inhibitors", "Sleep inhibitors", "Find apps that delay sleep or shutdown.", "systemd-inhibit", &["--list", "--no-pager"]),
    (Diagnostics, "Power", "freq", "CPU frequency scaling", "Check governors and clock limits.", "cpupower", &["frequency-info"]),
    (Diagnostics, "Network", "dns", "DNS configuration", "Show the resolver configuration for each connection.", "resolvectl", &["status", "--no-pager"]),
    (Diagnostics, "Network", "nm-state", "NetworkManager devices", "Identify active connections and unmanaged adapters.", "nmcli", &["device", "status"]),
    (Diagnostics, "Network", "wireless", "Wireless radios", "Check software and hardware radio blocks.", "rfkill", &["list"]),
    (Diagnostics, "Network", "link-stats", "Interface counters", "Review local traffic, dropped packets and errors.", "ip", &["-s", "link"]),
    (Diagnostics, "Network", "bluetooth-state", "Bluetooth controller", "Inspect the default adapter and its power state.", "bluetoothctl", &["show"]),
    (Diagnostics, "Software", "flatpak-sources", "Flatpak remotes", "Check configured sources and their scope.", "flatpak", &["remotes", "--columns=name,installation"]),
    (Diagnostics, "Software", "flatpak-permissions", "Flatpak overrides", "Review global overrides for your account.", "flatpak", &["override", "--user", "--show"]),
    (Diagnostics, "Software", "snaps", "Snap packages", "List packages and installed revisions.", "snap", &["list", "--all"]),
    (Diagnostics, "Software", "rust-toolchains", "Rust installations", "Check the active toolchain and installed targets.", "rustup", &["show"]),
    (Diagnostics, "Software", "cargo-apps", "Cargo packages", "List binaries installed with Cargo.", "cargo", &["install", "--list"]),
    (Diagnostics, "Software", "pipx-apps", "Python applications", "List tools installed in isolated pipx environments.", "pipx", &["list"]),
    (Diagnostics, "Software", "distroboxes", "Distrobox containers", "Check local development environments.", "distrobox", &["list"]),
];

#[rustfmt::skip]
const ARCH: &[Check] = &[
    (Storage, "Packages", "cache-schedule", "Scheduled package cleanup", "Read the paccache timer schedule.", "systemctl", &["list-timers", "paccache.timer", "--all", "--no-pager"]),
    (Diagnostics, "Software", "pacnew", "Pending configuration files", "Locate pacnew, pacsave and pacorig files without merging them.", "pacdiff", &["--output"]),
    (Storage, "Backups", "manifest", "Explicit package list", "Copy native packages for a future reinstall.", "pacman", &["-Qqen"]),
    (Storage, "Backups", "foreign", "Foreign packages", "Find manually installed packages outside enabled repositories.", "pacman", &["-Qqm"]),
    (Diagnostics, "Software", "upgradable", "Pending system updates", "Compare installed versions with the local repository cache.", "pacman", &["-Qu"]),
    (Diagnostics, "Software", "pacman-db", "Package database consistency", "Check the local package database.", "pacman", &["-Dk"]),
    (Diagnostics, "Software", "repositories", "Pacman repositories", "Review enabled repositories in priority order.", "pacman-conf", &["--repo-list"]),
    (Diagnostics, "Software", "mirrors", "Arch mirrors", "Show the configured servers for the core repository.", "pacman-conf", &["-r", "core", "Server"]),
];
#[rustfmt::skip]
const DEB: &[Check] = &[
    (Storage, "Backups", "manifest", "Manually installed packages", "Copy the package list for a future reinstall.", "apt-mark", &["showmanual"]),
    (Storage, "Packages", "cache", "Package cache", "Check space used by downloaded APT archives.", "du", &["-sh", "/var/cache/apt/archives"]),
    (Storage, "Packages", "orphans", "Unused dependencies", "Simulate automatic dependency removal.", "apt-get", &["-s", "autoremove"]),
    (Diagnostics, "Software", "upgradable", "Pending system updates", "Preview package upgrades without applying changes.", "apt-get", &["-s", "upgrade"]),
    (Diagnostics, "Software", "held", "Held packages", "Find packages excluded from automatic upgrades.", "apt-mark", &["showhold"]),
    (Diagnostics, "Software", "audit", "Incomplete packages", "Check for partially installed packages.", "dpkg", &["--audit"]),
    (Diagnostics, "Software", "repositories", "APT priorities", "See package sources and their priority.", "apt-cache", &["policy"]),
];
#[rustfmt::skip]
const RPM: &[Check] = &[
    (Diagnostics, "Software", "upgradable", "Pending system updates", "List updates from cached DNF metadata.", "dnf", &["--cacheonly", "list", "--upgrades"]),
    (Storage, "Backups", "manifest", "Installed RPM packages", "Copy installed package names for a future reinstall.", "rpm", &["-qa", "--qf", "%{NAME}\\n"]),
    (Storage, "Packages", "cache", "Package cache", "Check disk usage in the DNF cache.", "du", &["-sh", "/var/cache/dnf"]),
    (Diagnostics, "Software", "repositories", "DNF repositories", "List enabled package sources from local metadata.", "dnf", &["--cacheonly", "repolist"]),
    (Diagnostics, "Software", "dnf-history", "Package history", "Inspect recent DNF transactions.", "dnf", &["history", "list"]),
];

pub(super) fn checks(items: &mut Vec<Item>, system: &System) {
    let extra: &[Check] = match system.manager {
        Some(Manager::Pacman) => ARCH,
        Some(Manager::Apt) => DEB,
        Some(Manager::Dnf) => RPM,
        None => &[],
    };
    for &(page, group, id, title, detail, program, args) in CHECKS.iter().chain(extra) {
        if (id == "monitors" && !system.desktop.to_ascii_lowercase().contains("kde"))
            || (id == "ufw-state" && !available("ufw"))
            || (id == "cache-schedule" && !available("paccache"))
            || (id == "wayland-outputs" && system.session != "wayland")
            || (id == "x11-outputs" && system.session != "x11")
            || (id == "btrfs-summary"
                && !std::fs::read_to_string("/proc/mounts")
                    .is_ok_and(|s| s.lines().any(|line| line.contains(" / btrfs "))))
            || !available(program)
        {
            continue;
        }
        items.push(Item {
            page,
            group,
            id,
            title,
            detail: detail.into(),
            installed: false,
            step: Step {
                mode: Mode::Inspect,
                program,
                args: args.to_vec(),
            },
        });
    }
}
