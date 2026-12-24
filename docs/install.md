<!-- Made by Nordan -->
# Install LinuxCraft on Linux

LinuxCraft runs on x86_64 Linux systems with glibc. Use an ordinary user account in a Wayland or X11 desktop session. LinuxCraft uses the tools available on your system and hides settings it cannot read.

## Run the AppImage

Download `LinuxCraft-0.2.0-linux-x86_64.AppImage` and its matching `.asc` file from the [release page](https://github.com/nordandev/LinuxCraft/releases/tag/0.2.0). Follow the [signature guide](https://github.com/nordandev/LinuxCraft/blob/0.2.0/docs/signing.md#verify-a-download-on-linux) before running it.

```sh
chmod +x LinuxCraft-0.2.0-linux-x86_64.AppImage
./LinuxCraft-0.2.0-linux-x86_64.AppImage --gui
```

If FUSE is unavailable, run `./LinuxCraft-0.2.0-linux-x86_64.AppImage --appimage-extract-and-run --gui`. The separate `linuxcraft` executable is also available for installations that use the original updater.

## Add a desktop launcher

Run these commands from the download folder. They replace an existing LinuxCraft installation at the same paths. Use this method when `~/.local/bin` is on your desktop session's PATH.

```sh
app=LinuxCraft-0.2.0-linux-x86_64.AppImage
data="${XDG_DATA_HOME:-$HOME/.local/share}"
install -Dm755 "$app" "$HOME/.local/bin/linuxcraft"
install -Dm644 "$app.asc" "$HOME/.local/bin/linuxcraft.asc"
tmp=$(mktemp -d) || exit 1
(cd "$tmp" && "$HOME/.local/bin/linuxcraft" --appimage-extract 'dev.nordan.LinuxCraft.*') || exit 1
install -Dm644 "$tmp/squashfs-root/dev.nordan.LinuxCraft.png" "$data/icons/hicolor/256x256/apps/dev.nordan.LinuxCraft.png"
install -Dm644 "$tmp/squashfs-root/dev.nordan.LinuxCraft.desktop" "$data/applications/dev.nordan.LinuxCraft.desktop"
```

Open LinuxCraft from the application menu. You can delete the temporary folder after copying both files.

## Updates

New installations of 0.2.0 default to Install. Version 0.1.0 defaults to Notify. LinuxCraft checks GitHub Releases at startup and uses curl and GnuPG to verify release metadata. It checks the signature and SHA-256 digest of a newer stable AppImage or executable before replacing your copy in your home directory. Reopen LinuxCraft to start the new version. Use your package manager for system-wide installations. Choose Notify to check without installing or Off to disable automatic checks. LinuxCraft keeps your existing choice.

To install apps or update packages, LinuxCraft opens a supported terminal for the final review. KDE users can use Konsole. Desktop preferences and read-only checks run in the window.

## Remove a user installation

Use [Time Machine](https://github.com/nordandev/LinuxCraft/blob/main/docs/time-machine.md) to restore any desktop switches you want to undo before removing LinuxCraft. Keep the snapshot file if you plan to reinstall.

If you enabled "Background update checks" in 0.2.0, turn it off in Settings first. This removes the sign-in entry and stops the watcher at its next check. If the executable is already gone, remove only the LinuxCraft entry `autostart/dev.nordan.LinuxCraft.Updates.desktop` under `$XDG_CONFIG_HOME` or `~/.config`.

If you created Firejail profiles, check any launchers that use them. Use `undo APP` in the Firejail task to remove a generated profile. Keep any edited profiles under `linuxcraft/firejail` in your configuration directory.

Close LinuxCraft. Remove the four files you installed above. The portable copy stays in the download folder. To reset LinuxCraft preferences, remove only the app's `settings.json` in `$XDG_CONFIG_HOME/linuxcraft` or `~/.config/linuxcraft`. Removing the app leaves packages and desktop preferences you chose in place.

In 0.2.0, clear the action history in Diagnostics or remove `linuxcraft/history.log` under `$XDG_STATE_HOME` (normally `~/.local/state`). Keep any setup profiles you want from the `profiles` folder next to `settings.json`. Remove that folder only if you intend to delete those profiles. Configuration backups, user services and system changes stay in place. The update icon closes with the app.

Time Machine stores snapshots separately in `linuxcraft/time-machine.json` under `$XDG_STATE_HOME` or `~/.local/state`. Deleting this file removes the undo history. It leaves the desktop settings unchanged. If you exported an environment report, it is in `linuxcraft/environment-report.json` under `$XDG_DATA_HOME` or `~/.local/share`.
