<!-- Made by Nordan -->
# Changelog

## 0.2.0 - 25 December 2026

Change a switch in Desktop tweaks and LinuxCraft reads the value back. Time Machine saves the previous value. Open a session to undo one change or roll back the session. If a setting changes outside LinuxCraft, refresh the timeline to compare the values and re-apply the saved one.

Select Run check in Storage or Diagnostics to see the result without leaving the list. You can expand a long result or copy the full output. A red dot marks actions that need extra care. Review the warning before you continue.

- Download the signed AppImage for x86_64 Linux. The standalone executable remains available for existing installations.
- System overview shows the distribution logo, system details and resource use together. You can stop the rotation and choose an accent color in Settings.
- Applications marks installed packages and groups adjacent selections. You can remove supported apps or save a setup profile with your app list and desktop switches.
- Review home trash and thumbnails, find large or duplicate files and run network checks for one host. Save Hyprland changes with a backup.
- Review AUR builds, third-party sources and package reinstalls. LinuxCraft checks the plan again in the terminal. Plans with several sudo steps ask for authorization once and stop if it expires.
- Configure SSH and systemd services, restrict Flatpak apps and review changes to supported UEFI systems and encrypted data volumes. The [task guide](docs/tasks.md) covers requirements and recovery options.
- Choose whether to keep an action log, show an update icon or check for updates after sign-in. New installations default to Install for verified app updates. Existing choices stay in place.
- Local MCP clients can list tasks and prepare plans. Additional flags enable selected checks or request a review in a local terminal.

## 0.1.0

First public release for Linux x86_64, 24 December 2026.

- Browse 296 native package entries and 45 Flathub entries. Copy a selection to another machine and review the commands before installation.
- Adjust eight KWin and twelve Dolphin preferences on Plasma 6. Open installed settings panels from the same search results.
- Review updates for packages, Flatpaks and Rust toolchains. Check memory, storage, failed services and recent boot errors.
- Use the System, Dark and Light themes, keyboard search and JetBrainsMono Nerd Font. The sidebar, app launcher and window use the penguin icon.
- Check for settings that reverted and choose how LinuxCraft handles signed updates.

The desktop interface was tested on Arch Linux with KDE Plasma on Wayland. X11, GNOME, Xfce, APT and DNF still need live testing. The initial release has no earlier public version from which to test an upgrade.
