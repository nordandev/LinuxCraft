<p align="center">
  <img src="assets/linuxcraft.png" alt="LinuxCraft logo" width="128">
</p>

<h1 align="center">LinuxCraft</h1>

<p align="center">
  Install apps, change desktop settings and check system health on Linux. Time Machine lets you undo desktop switches.
</p>

<p align="center">
  <a href="https://rust-lang.org/"><img alt="Rust" src="https://img.shields.io/badge/Rust-b7410e?style=flat-square&logo=rust&logoColor=white"></a>
  <a href="https://iced.rs/"><img alt="Iced" src="https://img.shields.io/badge/GUI-Iced-525965?style=flat-square"></a>
  <a href="#platforms"><img alt="Linux on Wayland and X11" src="https://img.shields.io/badge/Linux-Wayland%20%7C%20X11-ffb452?style=flat-square"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-3a3a3a?style=flat-square"></a>
  <a href="https://github.com/nordandev/LinuxCraft/releases/tag/0.2.0"><img alt="Release 0.2.0" src="https://img.shields.io/badge/release-0.2.0-ffb452?style=flat-square"></a>
</p>

<p align="center">
  <a href="https://windowcraft.dev/">windowcraft.dev</a> &middot;
  <a href="#download">Download</a> &middot;
  <a href="#what-it-does">What it does</a> &middot;
  <a href="#review-a-change">Review a change</a> &middot;
  <a href="#platforms">Platforms</a> &middot;
  <a href="#release-signatures">Release signatures</a> &middot;
  <a href="#privacy">Privacy</a> &middot;
  <a href="#support">Support</a> &middot;
  <a href="#license">License</a>
</p>

<p align="center">
  <img src="docs/screenshots/overview.png" alt="LinuxCraft system overview on Arch Linux with KDE Plasma" width="100%">
</p>

## Download

[Download LinuxCraft 0.2.0 for Linux x86_64](https://github.com/nordandev/LinuxCraft/releases/download/0.2.0/LinuxCraft-0.2.0-linux-x86_64.AppImage) or browse [all release files](https://github.com/nordandev/LinuxCraft/releases/tag/0.2.0). The AppImage includes the desktop app, its icon, a desktop entry and license notices.

[Verify the signature](docs/signing.md#verify-a-download-on-linux) before running the AppImage. From the download folder, run

```sh
chmod +x LinuxCraft-0.2.0-linux-x86_64.AppImage
./LinuxCraft-0.2.0-linux-x86_64.AppImage --gui
```

See [desktop installation](docs/install.md) for a launcher and [the changelog](CHANGELOG.md) for release notes.

<table>
  <tr>
    <td width="25%" valign="top">
      <h3>Reuse an app list</h3>
      Select apps and choose "Copy list". On another computer, use "Paste list" to review the apps you still need.
    </td>
    <td width="25%" valign="top">
      <h3>Adjust your desktop</h3>
      Change how windows snap to screen edges in KDE Plasma or have Dolphin reopen your tabs at startup.
    </td>
    <td width="25%" valign="top">
      <h3>Plan updates</h3>
      Choose system packages, Flatpaks or Rust toolchains. See which commands will run before you confirm.
    </td>
    <td width="25%" valign="top">
      <h3>Find a problem</h3>
      Run a health check, then inspect failed services, memory use or disk space. Read logs from the current or previous boot.
    </td>
  </tr>
</table>

## What it does

Press <kbd>Ctrl</kbd>+<kbd>K</kbd> to search the task catalog. For example, search for `Dolphin` to find file manager preferences on KDE Plasma or [search for KWin](docs/screenshots/kwin.png) to adjust window behavior.

| Page | What you can do |
| :--- | :--- |
| System overview | See your distribution and kernel version. Check how much memory and disk space you use. Copy a system report with the hostname hidden. |
| Applications | Browse 305 native package entries and 52 Flatpaks. Availability depends on your repositories. Review removal of supported installed apps. |
| Desktop tweaks | Apply a switch immediately or open an installed settings panel. The "Changed" filter shows settings you changed in this window. |
| Updates | Review updates for the system, Flatpak apps and Rust toolchains. On APT systems you can refresh package lists first. |
| Storage | Inspect partitions, journal size and package caches. On Arch Linux, list orphaned packages and preview which cached packages you can remove. |
| Diagnostics | Check failed services and boot logs, inspect hardware and network connections, or look for conflicting power and firewall tools. |
| Time Machine | Compare saved and current switch values. Undo a change, roll back a session or re-apply settings that changed. |
| Settings | Choose a theme and accent color, check for reverted preferences, show tips and manage LinuxCraft updates. |

Settings are stored in `$XDG_CONFIG_HOME/linuxcraft/settings.json` or `~/.config/linuxcraft/settings.json`. Desktop checks run when the app opens or when you choose "Check now". They compare saved preferences with their current values and leave changes for you to review.

"Install" is the default for new 0.2.0 installations. Existing update choices stay in place. "Notify" checks GitHub Releases at startup and displays new versions in the app. "Install" applies a verified release to a user-owned copy in your home directory. Reopen LinuxCraft to use the new version. "Off" stops automatic checks. These settings are separate from system package updates.

<p align="center">
  <img src="docs/screenshots/settings.png" alt="LinuxCraft appearance, reverted settings checks, tips and update preferences" width="100%">
</p>

## Review a change

<p align="center">
  <img src="docs/screenshots/applications.png" alt="LinuxCraft application catalog with category filters and installed packages" width="100%">
</p>

1. In Applications, select the apps you need. Choose "Review selection" or press <kbd>Ctrl</kbd>+<kbd>Enter</kbd>.
2. Check the package names and commands. LinuxCraft groups native packages and Flatpaks separately.
3. Choose "Open terminal". At the LinuxCraft prompt, type `y` to proceed or press <kbd>Enter</kbd> to cancel. Your package manager may ask for confirmation again.

Run LinuxCraft as your regular user. Commands that need administrator access use `sudo`. If a command fails, LinuxCraft stops the plan. Earlier changes stay in effect.

On Plasma 6 with Dolphin installed, open [Desktop tweaks](docs/screenshots/desktop-tweaks.png) and toggle "Restore open tabs on startup". LinuxCraft applies the change immediately and reads the saved value again. Use [Time Machine](docs/time-machine.md) to restore its previous value, even after you close LinuxCraft. Reopen Dolphin if the change is not visible yet.

Select "Run check" for a read-only check. Its result appears in a notification without moving you away from the list. You can expand long results or copy the full output.

A red dot marks high-risk actions. Read the warning before continuing. For example, trimming the package cache permanently deletes older archives. You can cancel before LinuxCraft opens a terminal.

Items marked "Open" launch a separate settings panel or utility. Changes there follow that tool's confirmation rules.

The [0.2.0 task guide](docs/tasks.md) covers setup profiles, cleanup, terminal confirmation, optional history and local MCP integration.

## Platforms

LinuxCraft is a Rust application built with Iced for Wayland and X11. We tested the 0.2.0 AppImage on Arch Linux with KDE Plasma using Wayland and XWayland. Native X11 sessions, Hyprland, GNOME, Xfce, APT and DNF still need live testing for this release.

LinuxCraft detects pacman, APT or DNF. The Flatpak catalog requires the official Flathub remote for your account. If Flatpak is installed and the remote is missing, look for "Add Flathub for this account" under Updates.

## Release signatures

The executable, AppImage, release manifest and checksum list have detached OpenPGP signatures. [Download the public key](https://raw.githubusercontent.com/nordandev/LinuxCraft/main/packaging/linuxcraft-release-key.asc) and compare its full fingerprint before following the [verification instructions](docs/signing.md#verify-a-download-on-linux).

| Property | Value |
| :--- | :--- |
| Owner | Nordan Dev (LinuxCraft releases) |
| Algorithm | Ed25519 |
| Fingerprint | `E66D 66D4 7E57 158A 1ADD 9420 C8F2 C488 E717 50DE` |
| Expires | December 23, 2028 |

To display the fingerprint without importing the key, run this command in the download folder.

```sh
gpg --show-keys --with-fingerprint linuxcraft-release-key.asc
```

## Privacy

LinuxCraft reads system information locally. It collects no telemetry. Time Machine saves switch snapshots locally. Optional action history stores task IDs, times and outcomes separately. You can enable daily notifications at sign-in in Settings. By default, the app requests release metadata from GitHub at startup. Choose Settings, New versions, Off to disable that request. Package managers contact their configured servers. Review reports and logs before sharing them, especially file paths and network addresses.

## Support

[Report a bug](https://github.com/nordandev/LinuxCraft/issues/new?template=bug_report.yml) or [suggest a feature](https://github.com/nordandev/LinuxCraft/issues/new?template=feature_request.yml). For vulnerabilities, follow the [security policy](SECURITY.md).

See the [keyboard shortcuts and accessibility notes](ACCESSIBILITY.md), [contributing guide](CONTRIBUTING.md) and [code of conduct](CODE_OF_CONDUCT.md).

## License

[MIT License](LICENSE) © 2026 Nordan.

See the [Lucide and Feather notices](assets/LUCIDE-LICENSE.txt), [JetBrains Mono license](assets/fonts/JetBrainsMono-OFL.txt) and [Nerd Fonts license](assets/fonts/NerdFonts-LICENSE.txt).
