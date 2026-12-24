<!-- Made by Nordan -->
# Install LinuxCraft on Linux

The 0.1.0 archive contains a Linux x86_64 executable for glibc systems. Use an ordinary user account in a Wayland or X11 desktop session. You need tar and gzip to unpack it. LinuxCraft uses the tools available on your system and hides settings it cannot read.

## Run the portable app

Download `LinuxCraft-0.1.0-linux-x86_64.tar.gz` and its matching `.asc` file from the [release page](https://github.com/nordandev/LinuxCraft/releases/tag/0.1.0). Follow the [signature guide](https://github.com/nordandev/LinuxCraft/blob/0.1.0/docs/signing.md#verify-a-download-on-linux) before extracting it. Open the extracted folder and run `./linuxcraft --gui`.

## Add a desktop launcher

Run these commands from the extracted folder to install the app for your account. They replace an existing LinuxCraft installation at the same paths. Use this method when `~/.local/bin` is on your desktop session's PATH.

```sh
data="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 linuxcraft "$HOME/.local/bin/linuxcraft"
install -Dm644 linuxcraft.asc "$HOME/.local/bin/linuxcraft.asc"
install -Dm644 linuxcraft.png "$data/icons/hicolor/256x256/apps/dev.nordan.LinuxCraft.png"
install -Dm644 dev.nordan.LinuxCraft.desktop "$data/applications/dev.nordan.LinuxCraft.desktop"
```

Open LinuxCraft from the application menu. On KDE Wayland, the desktop entry and icon let the shell show the penguin in the title bar and task manager.

## Updates

The default Notify mode checks GitHub Releases when the window opens. LinuxCraft uses curl and GnuPG to download and verify release metadata. Install mode also downloads a newer stable executable, checks its signature and SHA-256 digest and replaces your copy in your home directory. Reopen LinuxCraft to start the new version. System-wide installations should use their package manager. Off disables automatic checks.

To install apps or update packages, LinuxCraft opens a supported terminal for the final review. KDE users can use Konsole. Desktop preferences and read-only checks run in the window.

## Remove a user installation

Close LinuxCraft. Remove the four files you installed above. The portable copy stays in the folder you extracted. To reset LinuxCraft preferences, remove only the app's `settings.json` in `$XDG_CONFIG_HOME/linuxcraft` or `~/.config/linuxcraft`. Removing the app leaves packages and desktop preferences you chose in place.
