// Made by Nordan
use super::{Item, Mode, Page, Step};
use std::process::Command;

type Name = &'static str;

// Group, pacman package and task ID, display name, APT package, DNF package.
// An empty package name omits the entry on that backend.
#[rustfmt::skip]
pub(super) const PACKAGES: &[(Name, Name, Name, Name, Name)] = &[
    ("Web", "aria2", "aria2", "aria2", "aria2"),
    ("Web", "chromium", "Chromium", "chromium", "chromium"),
    ("Web", "falkon", "Falkon", "falkon", "falkon"),
    ("Web", "filezilla", "FileZilla", "filezilla", "filezilla"),
    ("Web", "firefox", "Firefox", "firefox", "firefox"),
    ("Web", "nextcloud-client", "Nextcloud", "nextcloud-desktop", "nextcloud-client"),
    ("Web", "qbittorrent", "qBittorrent", "qbittorrent", "qbittorrent"),
    ("Web", "qutebrowser", "qutebrowser", "qutebrowser", "qutebrowser"),
    ("Web", "syncthing", "Syncthing", "syncthing", "syncthing"),
    ("Web", "thunderbird", "Thunderbird", "thunderbird", "thunderbird"),
    ("Web", "torbrowser-launcher", "Tor Browser Launcher", "torbrowser-launcher", "torbrowser-launcher"),
    ("Web", "transmission-gtk", "Transmission", "transmission-gtk", "transmission-gtk"),
    ("Web", "webapp-manager", "Web App Manager", "", ""),
    ("Web", "yt-dlp", "yt-dlp", "yt-dlp", "yt-dlp"),
    ("Media", "ardour", "Ardour", "ardour", "ardour"),
    ("Media", "audacious", "Audacious", "audacious", "audacious"),
    ("Media", "audacity", "Audacity", "audacity", "audacity"),
    ("Media", "blender", "Blender", "blender", "blender"),
    ("Media", "darktable", "darktable", "darktable", "darktable"),
    ("Media", "digikam", "digiKam", "digikam", "digikam"),
    ("Media", "easyeffects", "Easy Effects", "easyeffects", "easyeffects"),
    ("Media", "elisa", "Elisa", "elisa", "elisa"),
    ("Media", "ffmpeg", "FFmpeg", "ffmpeg", "ffmpeg-free"),
    ("Media", "gimp", "GIMP", "gimp", "gimp"),
    ("Media", "gwenview", "Gwenview", "gwenview", "gwenview"),
    ("Media", "handbrake", "HandBrake", "handbrake", ""),
    ("Media", "imagemagick", "ImageMagick", "imagemagick", "ImageMagick"),
    ("Media", "inkscape", "Inkscape", "inkscape", "inkscape"),
    ("Media", "kdenlive", "Kdenlive", "kdenlive", "kdenlive"),
    ("Media", "kodi", "Kodi", "kodi", ""),
    ("Media", "krita", "Krita", "krita", "krita"),
    ("Media", "mpv", "mpv", "mpv", "mpv"),
    ("Media", "obs-studio", "OBS Studio", "obs-studio", "obs-studio"),
    ("Media", "pavucontrol", "PulseAudio Volume Control", "pavucontrol", "pavucontrol"),
    ("Media", "qpwgraph", "qpwgraph", "qpwgraph", "qpwgraph"),
    ("Media", "rawtherapee", "RawTherapee", "rawtherapee", "rawtherapee"),
    ("Media", "shotcut", "Shotcut", "shotcut", "shotcut"),
    ("Media", "strawberry", "Strawberry", "strawberry", "strawberry"),
    ("Media", "vlc", "VLC media player", "vlc", "vlc"),
    ("Work", "calibre", "Calibre", "calibre", "calibre"),
    ("Work", "simple-scan", "Document Scanner", "simple-scan", "simple-scan"),
    ("Work", "evince", "Evince", "evince", "evince"),
    ("Work", "flameshot", "Flameshot", "flameshot", "flameshot"),
    ("Work", "geany", "Geany", "geany", "geany"),
    ("Work", "ghostwriter", "Ghostwriter", "ghostwriter", "ghostwriter"),
    ("Work", "gnucash", "GnuCash", "gnucash", "gnucash"),
    ("Work", "hunspell", "Hunspell", "hunspell", "hunspell"),
    ("Work", "kate", "Kate", "kate", "kate"),
    ("Work", "kcalc", "KCalc", "kcalc", "kcalc"),
    ("Work", "keepassxc", "KeePassXC", "keepassxc", "keepassxc"),
    ("Work", "libreoffice-fresh", "LibreOffice", "libreoffice", "libreoffice"),
    ("Work", "mousepad", "Mousepad", "mousepad", "mousepad"),
    ("Work", "obsidian", "Obsidian", "", ""),
    ("Work", "okular", "Okular", "okular", "okular"),
    ("Work", "sane", "SANE", "sane-utils", "sane-backends"),
    ("Work", "scribus", "Scribus", "scribus", "scribus"),
    ("Work", "spectacle", "Spectacle", "kde-spectacle", "spectacle"),
    ("Work", "xournalpp", "Xournal++", "xournalpp", "xournalpp"),
    ("Work", "zathura", "Zathura", "zathura", "zathura"),
    ("Work", "zathura-pdf-poppler", "Zathura PDF support", "zathura-pdf-poppler", "zathura-pdf-poppler"),
    ("Development", "clang", "Clang", "clang", "clang"),
    ("Development", "cmake", "CMake", "cmake", "cmake"),
    ("Development", "code", "Code - OSS", "", ""),
    ("Development", "git-delta", "Delta", "git-delta", "git-delta"),
    ("Development", "deno", "Deno", "", ""),
    ("Development", "gcc", "GCC", "gcc", "gcc"),
    ("Development", "gdb", "GDB", "gdb", "gdb"),
    ("Development", "git", "Git", "git", "git"),
    ("Development", "git-lfs", "Git LFS", "git-lfs", "git-lfs"),
    ("Development", "gitg", "Gitg", "gitg", "gitg"),
    ("Development", "github-cli", "GitHub CLI", "gh", "gh"),
    ("Development", "gitui", "GitUI", "gitui", "gitui"),
    ("Development", "go", "Go", "golang-go", "golang"),
    ("Development", "hyperfine", "Hyperfine", "hyperfine", "hyperfine"),
    ("Development", "lazygit", "Lazygit", "", "lazygit"),
    ("Development", "lldb", "LLDB", "lldb", "lldb"),
    ("Development", "make", "Make", "make", "make"),
    ("Development", "mariadb", "MariaDB", "mariadb-server", "mariadb-server"),
    ("Development", "meson", "Meson", "meson", "meson"),
    ("Development", "neovim", "Neovim", "neovim", "neovim"),
    ("Development", "ninja", "Ninja", "ninja-build", "ninja-build"),
    ("Development", "nodejs", "Node.js", "nodejs", "nodejs"),
    ("Development", "npm", "npm", "npm", "npm"),
    ("Development", "jdk-openjdk", "OpenJDK", "default-jdk", "java-latest-openjdk-devel"),
    ("Development", "python-pip", "pip", "python3-pip", "python3-pip"),
    ("Development", "python-pipx", "pipx", "pipx", "pipx"),
    ("Development", "pkgconf", "pkgconf", "pkg-config", "pkgconf-pkg-config"),
    ("Development", "podman", "Podman", "podman", "podman"),
    ("Development", "postgresql", "PostgreSQL", "postgresql", "postgresql"),
    ("Development", "python", "Python", "python3", "python3"),
    ("Development", "ripgrep", "ripgrep", "ripgrep", "ripgrep"),
    ("Development", "rustup", "Rustup", "", "rustup"),
    ("Development", "shellcheck", "ShellCheck", "shellcheck", "ShellCheck"),
    ("Development", "sqlite", "SQLite", "sqlite3", "sqlite"),
    ("Development", "strace", "strace", "strace", "strace"),
    ("Development", "tmux", "tmux", "tmux", "tmux"),
    ("Development", "uv", "uv", "", "uv"),
    ("Development", "valgrind", "Valgrind", "valgrind", "valgrind"),
    ("Development", "zed", "Zed", "", ""),
    ("Utilities", "7zip", "7-Zip", "7zip", "7zip"),
    ("Utilities", "base-devel", "Arch build tools", "build-essential", ""),
    ("Utilities", "reflector", "Arch mirror ranking", "", ""),
    ("Utilities", "btop", "btop", "btop", "btop"),
    ("Utilities", "curl", "curl", "curl", "curl"),
    ("Utilities", "fastfetch", "Fastfetch", "fastfetch", "fastfetch"),
    ("Utilities", "flatpak", "Flatpak", "flatpak", "flatpak"),
    ("Utilities", "flatseal", "Flatseal", "", "flatseal"),
    ("Utilities", "htop", "htop", "htop", "htop"),
    ("Utilities", "inxi", "inxi", "inxi", "inxi"),
    ("Utilities", "jq", "jq", "jq", "jq"),
    ("Utilities", "kleopatra", "Kleopatra", "kleopatra", "kleopatra"),
    ("Utilities", "lsof", "lsof", "lsof", "lsof"),
    ("Utilities", "ddcutil", "Monitor controls", "ddcutil", "ddcutil"),
    ("Utilities", "ncdu", "ncdu", "ncdu", "ncdu"),
    ("Utilities", "pacman-contrib", "Pacman utilities", "", ""),
    ("Utilities", "pciutils", "PCI tools", "pciutils", "pciutils"),
    ("Utilities", "rsync", "rsync", "rsync", "rsync"),
    ("Utilities", "terminus-font", "Terminus console font", "fonts-terminus", "terminus-fonts"),
    ("Utilities", "unrar", "UnRAR", "unrar", ""),
    ("Utilities", "unzip", "Unzip", "unzip", "unzip"),
    ("Utilities", "usbutils", "USB tools", "usbutils", "usbutils"),
    ("Utilities", "wget", "Wget", "wget", "wget"),
    ("Utilities", "yq", "yq", "yq", "yq"),
    ("Utilities", "zip", "Zip", "zip", "zip"),
    ("Utilities", "zstd", "Zstandard", "zstd", "zstd"),
    ("Chat", "discord", "Discord", "", ""),
    ("Chat", "element-desktop", "Element", "", ""),
    ("Chat", "fractal", "Fractal", "fractal", "fractal"),
    ("Chat", "konversation", "Konversation", "konversation", "konversation"),
    ("Chat", "mumble", "Mumble", "mumble", "mumble"),
    ("Chat", "signal-desktop", "Signal", "", ""),
    ("Chat", "telegram-desktop", "Telegram Desktop", "telegram-desktop", ""),
    ("Chat", "weechat", "WeeChat", "weechat", "weechat"),
    ("Gaming", "0ad", "0 A.D.", "0ad", "0ad"),
    ("Gaming", "dolphin-emu", "Dolphin Emulator", "dolphin-emu", "dolphin-emu"),
    ("Gaming", "dosbox", "DOSBox", "dosbox", "dosbox"),
    ("Gaming", "gamemode", "GameMode", "gamemode", "gamemode"),
    ("Gaming", "gamescope", "Gamescope", "gamescope", "gamescope"),
    ("Gaming", "luanti", "Luanti", "minetest", "minetest"),
    ("Gaming", "lutris", "Lutris", "lutris", "lutris"),
    ("Gaming", "mangohud", "MangoHud", "mangohud", "mangohud"),
    ("Gaming", "ppsspp", "PPSSPP", "ppsspp", "ppsspp"),
    ("Gaming", "prismlauncher", "Prism Launcher", "", ""),
    ("Gaming", "retroarch", "RetroArch", "retroarch", "retroarch"),
    ("Gaming", "scummvm", "ScummVM", "scummvm", "scummvm"),
    ("Gaming", "steam", "Steam", "steam-installer", ""),
    ("Gaming", "supertuxkart", "SuperTuxKart", "supertuxkart", "supertuxkart"),
    ("Gaming", "wine", "Wine", "wine", "wine"),
    ("Gaming", "winetricks", "Winetricks", "winetricks", "winetricks"),
    ("Containers", "buildah", "Buildah", "buildah", "buildah"),
    ("Containers", "distrobox", "Distrobox", "distrobox", "distrobox"),
    ("Containers", "docker-compose", "Docker Compose", "docker-compose", "docker-compose"),
    ("Containers", "docker", "Docker Engine", "docker.io", "moby-engine"),
    ("Containers", "gnome-boxes", "GNOME Boxes", "gnome-boxes", "gnome-boxes"),
    ("Containers", "libvirt", "libvirt", "libvirt-daemon-system", "libvirt"),
    ("Containers", "qemu-desktop", "QEMU", "qemu-system-x86", "qemu-kvm"),
    ("Containers", "skopeo", "Skopeo", "skopeo", "skopeo"),
    ("Containers", "toolbox", "Toolbox", "toolbox", "toolbox"),
    ("Containers", "virt-manager", "Virtual Machine Manager", "virt-manager", "virt-manager"),
    ("Containers", "virt-viewer", "Virtual Machine Viewer", "virt-viewer", "virt-viewer"),
    ("Containers", "virtualbox", "VirtualBox", "virtualbox", ""),
    ("Containers", "waydroid", "Waydroid", "", ""),
    ("Shell", "alacritty", "Alacritty", "alacritty", "alacritty"),
    ("Shell", "bash-completion", "Bash completion", "bash-completion", "bash-completion"),
    ("Shell", "bat", "bat", "bat", "bat"),
    ("Shell", "eza", "eza", "eza", "eza"),
    ("Shell", "fd", "fd", "fd-find", "fd-find"),
    ("Shell", "fish", "Fish", "fish", "fish"),
    ("Shell", "foot", "Foot", "foot", "foot"),
    ("Shell", "fzf", "fzf", "fzf", "fzf"),
    ("Shell", "ghostty", "Ghostty", "", ""),
    ("Shell", "helix", "Helix", "helix", "helix"),
    ("Shell", "kitty", "Kitty", "kitty", "kitty"),
    ("Shell", "konsole", "Konsole", "konsole", "konsole"),
    ("Shell", "mc", "Midnight Commander", "mc", "mc"),
    ("Shell", "nano", "Nano", "nano", "nano"),
    ("Shell", "ranger", "Ranger", "ranger", "ranger"),
    ("Shell", "starship", "Starship", "", "starship"),
    ("Shell", "tree", "tree", "tree", "tree"),
    ("Shell", "vim", "Vim", "vim", "vim-enhanced"),
    ("Shell", "xfce4-terminal", "Xfce Terminal", "xfce4-terminal", "xfce4-terminal"),
    ("Shell", "yazi", "Yazi", "", ""),
    ("Shell", "zoxide", "zoxide", "zoxide", "zoxide"),
    ("Shell", "zsh", "Zsh", "zsh", "zsh"),
    ("Desktop", "ark", "Ark", "ark", "ark"),
    ("Desktop", "cinnamon", "Cinnamon", "cinnamon", "cinnamon"),
    ("Desktop", "dolphin", "Dolphin file manager", "dolphin", "dolphin"),
    ("Desktop", "dunst", "Dunst", "dunst", "dunst"),
    ("Desktop", "nautilus", "Files", "nautilus", "nautilus"),
    ("Desktop", "gnome-disk-utility", "GNOME Disks", "gnome-disk-utility", "gnome-disk-utility"),
    ("Desktop", "gnome-control-center", "GNOME Settings", "gnome-control-center", "gnome-control-center"),
    ("Desktop", "gnome-shell", "GNOME Shell", "gnome-shell", "gnome-shell"),
    ("Desktop", "gnome-software", "GNOME Software", "gnome-software", "gnome-software"),
    ("Desktop", "gnome-system-monitor", "GNOME System Monitor", "gnome-system-monitor", "gnome-system-monitor"),
    ("Desktop", "gnome-tweaks", "GNOME Tweaks", "gnome-tweaks", "gnome-tweaks"),
    ("Desktop", "hyprland", "Hyprland", "", "hyprland"),
    ("Desktop", "i3-wm", "i3", "i3-wm", "i3"),
    ("Desktop", "bluedevil", "KDE Bluetooth", "bluedevil", "bluedevil"),
    ("Desktop", "kdeconnect", "KDE Connect", "kdeconnect", "kde-connect"),
    ("Desktop", "discover", "KDE Discover", "plasma-discover", "plasma-discover"),
    ("Desktop", "kscreen", "KDE display settings", "kscreen", "kscreen"),
    ("Desktop", "kde-gtk-config", "KDE GTK settings", "kde-gtk-config", "kde-gtk-config"),
    ("Desktop", "kinfocenter", "KDE Info Center", "kinfocenter", "kinfocenter"),
    ("Desktop", "kmenuedit", "KDE menu editor", "kmenuedit", "kmenuedit"),
    ("Desktop", "plasma-desktop", "KDE Plasma desktop", "kde-plasma-desktop", "plasma-desktop"),
    ("Desktop", "lxqt-session", "LXQt Session", "lxqt-session", "lxqt-session"),
    ("Desktop", "lightdm-gtk-greeter-settings", "LightDM GTK settings", "lightdm-gtk-greeter-settings", "lightdm-gtk-greeter-settings"),
    ("Desktop", "mako", "Mako", "mako-notifier", "mako"),
    ("Desktop", "mate-control-center", "MATE Control Center", "mate-control-center", "mate-control-center"),
    ("Desktop", "openbox", "Openbox", "openbox", "openbox"),
    ("Desktop", "kdeplasma-addons", "Plasma add-ons", "kdeplasma-addons-data", "kdeplasma-addons"),
    ("Desktop", "plasma-disks", "Plasma disk health", "plasma-disks", "plasma-disks"),
    ("Desktop", "plasma-nm", "Plasma network controls", "plasma-nm", "plasma-nm"),
    ("Desktop", "powerdevil", "Plasma power management", "powerdevil", "powerdevil"),
    ("Desktop", "plasma-systemmonitor", "Plasma System Monitor", "plasma-systemmonitor", "plasma-systemmonitor"),
    ("Desktop", "plasma-pa", "Plasma volume controls", "plasma-pa", "plasma-pa"),
    ("Desktop", "plasma-workspace", "Plasma workspace", "plasma-workspace", "plasma-workspace"),
    ("Desktop", "rofi", "Rofi", "rofi", "rofi"),
    ("Desktop", "sddm", "SDDM login manager", "sddm", "sddm"),
    ("Desktop", "sddm-kcm", "SDDM settings", "kde-config-sddm", "sddm-kcm"),
    ("Desktop", "sway", "Sway", "sway", "sway"),
    ("Desktop", "thunar", "Thunar", "thunar", "Thunar"),
    ("Desktop", "waybar", "Waybar", "waybar", "waybar"),
    ("Desktop", "wl-clipboard", "Wayland clipboard", "wl-clipboard", "wl-clipboard"),
    ("Desktop", "wofi", "Wofi", "wofi", "wofi"),
    ("Desktop", "xclip", "X clipboard", "xclip", "xclip"),
    ("Desktop", "xfce4-panel", "Xfce Panel", "xfce4-panel", "xfce4-panel"),
    ("Desktop", "xfce4-session", "Xfce Session", "xfce4-session", "xfce4-session"),
    ("Desktop", "xfce4-settings", "Xfce Settings", "xfce4-settings", "xfce4-settings"),
    ("Appearance", "breeze", "Breeze", "breeze", "breeze"),
    ("Appearance", "ttf-dejavu", "DejaVu fonts", "fonts-dejavu", "dejavu-sans-fonts"),
    ("Appearance", "font-manager", "Font Manager", "font-manager", "font-manager"),
    ("Appearance", "ttf-jetbrains-mono", "JetBrains Mono", "fonts-jetbrains-mono", "jetbrains-mono-fonts"),
    ("Appearance", "ttf-jetbrains-mono-nerd", "JetBrainsMono Nerd Font", "", ""),
    ("Appearance", "kvantum", "Kvantum", "qt5-style-kvantum", "kvantum"),
    ("Appearance", "ttf-liberation", "Liberation fonts", "fonts-liberation", "liberation-fonts"),
    ("Appearance", "lxappearance", "LXAppearance", "lxappearance", "lxappearance"),
    ("Appearance", "noto-fonts-cjk", "Noto CJK fonts", "fonts-noto-cjk", "google-noto-sans-cjk-fonts"),
    ("Appearance", "noto-fonts-emoji", "Noto Color Emoji", "fonts-noto-color-emoji", "google-noto-color-emoji-fonts"),
    ("Appearance", "noto-fonts", "Noto fonts", "fonts-noto-core", "google-noto-sans-fonts"),
    ("Appearance", "nwg-look", "nwg-look", "", "nwg-look"),
    ("Appearance", "papirus-icon-theme", "Papirus icons", "papirus-icon-theme", "papirus-icon-theme"),
    ("Appearance", "qt5ct", "Qt 5 settings", "qt5ct", "qt5ct"),
    ("Appearance", "qt6ct", "Qt 6 settings", "qt6ct", "qt6ct"),
    ("Backups", "borg", "BorgBackup", "borgbackup", "borgbackup"),
    ("Backups", "btrfs-assistant", "Btrfs Assistant", "", "btrfs-assistant"),
    ("Backups", "deja-dup", "Déjà Dup", "deja-dup", "deja-dup"),
    ("Backups", "grsync", "Grsync", "grsync", "grsync"),
    ("Backups", "pika-backup", "Pika Backup", "", "pika-backup"),
    ("Backups", "rclone", "rclone", "rclone", "rclone"),
    ("Backups", "restic", "restic", "restic", "restic"),
    ("Backups", "snapper", "Snapper", "snapper", "snapper"),
    ("Backups", "timeshift", "Timeshift", "timeshift", "timeshift"),
    ("Backups", "vorta", "Vorta", "vorta", "vorta"),
    ("Storage", "bleachbit", "BleachBit", "bleachbit", "bleachbit"),
    ("Storage", "btrfs-progs", "Btrfs tools", "btrfs-progs", "btrfs-progs"),
    ("Storage", "baobab", "Disk Usage Analyzer", "baobab", "baobab"),
    ("Storage", "duf", "duf", "duf", "duf"),
    ("Storage", "dust", "dust", "du-dust", "du-dust"),
    ("Storage", "exfatprogs", "exFAT tools", "exfatprogs", "exfatprogs"),
    ("Storage", "filelight", "Filelight", "filelight", "filelight"),
    ("Storage", "gparted", "GParted", "gparted", "gparted"),
    ("Storage", "impression", "Impression", "impression", ""),
    ("Storage", "isoimagewriter", "ISO Image Writer", "isoimagewriter", "isoimagewriter"),
    ("Storage", "partitionmanager", "KDE Partition Manager", "partitionmanager", "partitionmanager"),
    ("Storage", "ntfs-3g", "NTFS tools", "ntfs-3g", "ntfs-3g"),
    ("Storage", "nvme-cli", "NVMe tools", "nvme-cli", "nvme-cli"),
    ("Storage", "smartmontools", "SMART tools", "smartmontools", "smartmontools"),
    ("Network", "avahi", "Avahi", "avahi-daemon", "avahi"),
    ("Network", "blueman", "Blueman", "blueman", "blueman"),
    ("Network", "bluez", "BlueZ", "bluez", "bluez"),
    ("Network", "firewall-config", "Firewall configuration", "firewall-config", "firewall-config"),
    ("Network", "firewalld", "firewalld", "firewalld", "firewalld"),
    ("Network", "freerdp", "FreeRDP", "freerdp3-x11", "freerdp"),
    ("Network", "gufw", "Gufw", "gufw", ""),
    ("Network", "nm-connection-editor", "Network connection editor", "network-manager-gnome", "nm-connection-editor"),
    ("Network", "networkmanager", "NetworkManager", "network-manager", "NetworkManager"),
    ("Network", "networkmanager-openvpn", "NetworkManager OpenVPN", "network-manager-openvpn", "NetworkManager-openvpn"),
    ("Network", "openssh", "OpenSSH client", "openssh-client", "openssh-clients"),
    ("Network", "opensnitch", "OpenSnitch", "opensnitch", ""),
    ("Network", "openvpn", "OpenVPN", "openvpn", "openvpn"),
    ("Network", "remmina", "Remmina", "remmina", "remmina"),
    ("Network", "samba", "Samba", "samba", "samba"),
    ("Network", "ufw", "UFW", "ufw", "ufw"),
    ("Network", "wireguard-tools", "WireGuard tools", "wireguard-tools", "wireguard-tools"),
    ("Hardware", "amd-ucode", "AMD microcode", "amd64-microcode", ""),
    ("Hardware", "vulkan-radeon", "AMD Vulkan driver", "mesa-vulkan-drivers", "mesa-vulkan-drivers"),
    ("Hardware", "cpupower", "CPU frequency tools", "linux-cpupower", "kernel-tools"),
    ("Hardware", "cups", "CUPS printing", "cups", "cups"),
    ("Hardware", "fprintd", "Fingerprint authentication", "libpam-fprintd", "fprintd-pam"),
    ("Hardware", "fwupd", "Firmware updater", "fwupd", "fwupd"),
    ("Hardware", "lm_sensors", "Hardware sensors", "lm-sensors", "lm_sensors"),
    ("Hardware", "hplip", "HP printer support", "hplip", "hplip"),
    ("Hardware", "intel-ucode", "Intel microcode", "intel-microcode", ""),
    ("Hardware", "intel-media-driver", "Intel video acceleration", "intel-media-va-driver", ""),
    ("Hardware", "vulkan-intel", "Intel Vulkan driver", "", ""),
    ("Hardware", "mesa-utils", "Mesa tools", "mesa-utils", "glx-utils"),
    ("Hardware", "nvidia-settings", "NVIDIA Settings", "nvidia-settings", ""),
    ("Hardware", "power-profiles-daemon", "Power Profiles Daemon", "power-profiles-daemon", "power-profiles-daemon"),
    ("Hardware", "powertop", "PowerTOP", "powertop", "powertop"),
    ("Hardware", "system-config-printer", "Printer settings", "system-config-printer", "system-config-printer"),
    ("Hardware", "rog-control-center", "ROG Control Center", "", ""),
    ("Hardware", "tlp", "TLP", "tlp", "tlp"),
    ("Hardware", "libva-utils", "VA-API tools", "vainfo", "libva-utils"),
    ("Hardware", "vulkan-tools", "Vulkan tools", "vulkan-tools", "vulkan-tools"),
];

#[rustfmt::skip]
const FLATHUB: &[(Name, Name)] = &[
    ("org.mozilla.firefox", "Firefox"),
    ("com.google.Chrome", "Google Chrome"),
    ("com.brave.Browser", "Brave"),
    ("io.gitlab.librewolf-community", "LibreWolf"),
    ("app.zen_browser.zen", "Zen Browser"),
    ("org.chromium.Chromium", "Chromium"),
    ("org.mozilla.Thunderbird", "Thunderbird"),
    ("com.discordapp.Discord", "Discord"),
    ("com.slack.Slack", "Slack"),
    ("org.signal.Signal", "Signal"),
    ("org.telegram.desktop", "Telegram Desktop"),
    ("us.zoom.Zoom", "Zoom"),
    ("com.spotify.Client", "Spotify"),
    ("org.videolan.VLC", "VLC"),
    ("org.gimp.GIMP", "GIMP"),
    ("org.kde.krita", "Krita"),
    ("org.inkscape.Inkscape", "Inkscape"),
    ("org.blender.Blender", "Blender"),
    ("org.kde.kdenlive", "Kdenlive"),
    ("com.obsproject.Studio", "OBS Studio"),
    ("org.libreoffice.LibreOffice", "LibreOffice"),
    ("org.keepassxc.KeePassXC", "KeePassXC"),
    ("md.obsidian.Obsidian", "Obsidian"),
    ("com.visualstudio.code", "Visual Studio Code"),
    ("com.vscodium.codium", "VSCodium"),
    ("dev.zed.Zed", "Zed"),
    ("io.github.shiftey.Desktop", "GitHub Desktop"),
    ("com.valvesoftware.Steam", "Steam"),
    ("net.lutris.Lutris", "Lutris"),
    ("com.heroicgameslauncher.hgl", "Heroic Games Launcher"),
    ("com.usebottles.bottles", "Bottles"),
    ("net.davidotek.pupgui2", "ProtonUp-Qt"),
    ("com.vysp3r.ProtonPlus", "ProtonPlus"),
    ("org.prismlauncher.PrismLauncher", "Prism Launcher"),
    ("com.github.tchx84.Flatseal", "Flatseal"),
    ("io.github.flattool.Warehouse", "Warehouse"),
    ("com.mattjakeman.ExtensionManager", "Extension Manager"),
    ("org.gnome.DejaDup", "Déjà Dup"),
    ("org.gnome.World.PikaBackup", "Pika Backup"),
    ("org.kde.filelight", "Filelight"),
    ("org.gnome.baobab", "Disk Usage Analyzer"),
    ("io.missioncenter.MissionCenter", "Mission Center"),
    ("org.freedesktop.Piper", "Piper"),
    ("org.gnome.Firmware", "GNOME Firmware"),
    ("com.github.wwmm.easyeffects", "Easy Effects"),
    ("it.mijorus.gearlever", "Gear Lever"),
    ("net.codelogistics.webapps", "Web Apps"),
    ("io.gitlab.adhami3310.Impression", "Impression"),
    ("io.github.realmazharhussain.GdmSettings", "GDM Settings"),
    ("dev.lizardbyte.app.Sunshine", "Sunshine"),
    ("org.cryptomator.Cryptomator", "Cryptomator"),
    ("ai.jan.Jan", "Jan"),
];

fn query(args: &[&str]) -> Option<String> {
    let output = Command::new("flatpak")
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(super) fn flatpaks(items: &mut Vec<Item>) {
    let Some(remotes) = query(&["remotes", "--user", "--columns=name,url"]) else {
        return;
    };
    let remote = remotes
        .lines()
        .find(|line| line.split_whitespace().next() == Some("flathub"));
    if let Some(line) = remote {
        if !line.split_whitespace().any(|url| {
            matches!(
                url.trim_end_matches('/'),
                "https://dl.flathub.org/repo" | "https://flathub.org/repo"
            )
        }) {
            return;
        }
        let Some(installed) = query(&["list", "--app", "--user", "--columns=application"]) else {
            return;
        };
        add_flatpaks(items, &installed);
    } else {
        items.push(Item {
            id: "add-flathub",
            page: Page::Updates,
            group: "Software sources",
            title: "Add Flathub for this account",
            detail: "Add the Flathub repository to browse Flatpak apps in Applications.".into(),
            installed: false,
            step: Step {
                mode: Mode::Interactive,
                program: "flatpak",
                args: vec![
                    "remote-add",
                    "--user",
                    "--if-not-exists",
                    "flathub",
                    "https://dl.flathub.org/repo/flathub.flatpakrepo",
                ],
            },
        });
    }
}

fn add_flatpaks(items: &mut Vec<Item>, installed: &str) {
    for &(id, title) in FLATHUB {
        items.push(Item {
            id,
            title,
            page: Page::Apps,
            group: "Flathub",
            detail: format!("Flatpak / {id}"),
            installed: installed.lines().any(|line| line.trim() == id),
            step: Step {
                mode: Mode::Interactive,
                program: "flatpak",
                args: vec!["install", "--user", "flathub", id],
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{applications, plan, preview};
    use crate::system::{Manager, System};

    #[test]
    fn maps_specialized_apps_to_each_backend() {
        let names = |manager| {
            let mut items = Vec::new();
            applications(&System::default(), &mut items, manager);
            [
                "webapp-manager",
                "impression",
                "isoimagewriter",
                "sddm-kcm",
                "lightdm-gtk-greeter-settings",
                "rog-control-center",
                "fprintd",
                "opensnitch",
                "kleopatra",
            ]
            .map(|id| {
                items
                    .iter()
                    .find(|item| item.id == id)
                    .map_or(String::new(), |item| item.detail.clone())
            })
        };
        assert_eq!(
            names(Manager::Pacman),
            [
                "webapp-manager",
                "impression",
                "isoimagewriter",
                "sddm-kcm",
                "lightdm-gtk-greeter-settings",
                "rog-control-center",
                "fprintd",
                "opensnitch",
                "kleopatra",
            ]
        );
        assert_eq!(
            names(Manager::Apt),
            [
                "",
                "impression",
                "isoimagewriter",
                "kde-config-sddm",
                "lightdm-gtk-greeter-settings",
                "",
                "libpam-fprintd",
                "opensnitch",
                "kleopatra",
            ]
        );
        assert_eq!(
            names(Manager::Dnf),
            [
                "",
                "",
                "isoimagewriter",
                "sddm-kcm",
                "lightdm-gtk-greeter-settings",
                "",
                "fprintd-pam",
                "",
                "kleopatra",
            ]
        );
    }

    #[test]
    fn specialized_flatpaks_install_for_the_current_user() {
        let mut items = Vec::new();
        add_flatpaks(&mut items, "ai.jan.Jan\n");
        for id in [
            "it.mijorus.gearlever",
            "net.codelogistics.webapps",
            "io.gitlab.adhami3310.Impression",
            "io.github.realmazharhussain.GdmSettings",
            "dev.lizardbyte.app.Sunshine",
            "org.cryptomator.Cryptomator",
            "ai.jan.Jan",
        ] {
            let found: Vec<_> = items.iter().filter(|item| item.id == id).collect();
            assert_eq!(found.len(), 1, "{id}");
            assert_eq!(found[0].installed, id == "ai.jan.Jan");
            assert_eq!(
                found[0].step.line(),
                format!("flatpak install --user flathub {id}")
            );
        }
    }

    #[test]
    fn keeps_native_and_flatpak_installs_separate() {
        let mut items = Vec::new();
        applications(&System::default(), &mut items, Manager::Pacman);
        add_flatpaks(&mut items, "org.kde.krita\n");
        let ids = [
            "firefox",
            "org.kde.krita",
            "org.mozilla.firefox",
            "org.gimp.GIMP",
            "git",
        ];
        assert_eq!(
            preview(&plan(&items, &ids).unwrap()),
            "sudo pacman -S --needed firefox git\nflatpak install --user flathub org.mozilla.firefox org.gimp.GIMP"
        );
    }
}
