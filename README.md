<p align="center">
  <img src="assets/linuxcraft.png" alt="LinuxCraft logo" width="128">
</p>

<h1 align="center">LinuxCraft</h1>

<p align="center">
  Install apps, adjust desktop settings and check system health on Linux. Review package commands before you run them.
</p>

<p align="center">
  <a href="https://rust-lang.org/"><img alt="Rust" src="https://img.shields.io/badge/Rust-b7410e?style=flat-square&logo=rust&logoColor=white"></a>
  <a href="https://iced.rs/"><img alt="Iced" src="https://img.shields.io/badge/GUI-Iced-525965?style=flat-square"></a>
  <a href="#platforms"><img alt="Linux on Wayland and X11" src="https://img.shields.io/badge/Linux-Wayland%20%7C%20X11-ffb452?style=flat-square"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-3a3a3a?style=flat-square"></a>
  <a href="#project-status"><img alt="In development" src="https://img.shields.io/badge/status-in%20development-ffb452?style=flat-square"></a>
</p>

<p align="center">
  <a href="https://windowcraft.dev/">windowcraft.dev</a> &middot;
  <a href="#what-it-does">What it does</a> &middot;
  <a href="#review-a-change">Review a change</a> &middot;
  <a href="#platforms">Platforms</a> &middot;
  <a href="#release-signatures">Release signatures</a> &middot;
  <a href="#privacy">Privacy</a> &middot;
  <a href="#support">Support</a> &middot;
  <a href="#license">License</a>
</p>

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

## Project status

We are working on LinuxCraft 0.1.0, the first public release. You can [suggest a feature](https://github.com/nordandev/LinuxCraft/issues/new?template=feature_request.yml) or [help with the documentation](CONTRIBUTING.md) while development is underway. No public build is available yet.

## What it does

Press <kbd>Ctrl</kbd>+<kbd>K</kbd> to search across all six pages. For example, search for `Dolphin` to find file manager preferences on KDE Plasma.

| Page | What you can do |
| :--- | :--- |
| System overview | See your distribution and kernel version. Check how much memory and disk space you use. Copy a system report with the hostname hidden. |
| Applications | Browse 296 native package entries and 45 Flatpaks. Filter by category or installation status. Availability depends on your repositories. |
| Desktop tweaks | Review a setting, change its value or open an installed settings panel. The "Changed" filter shows settings you changed in this window. |
| Updates | Review updates for the system, Flatpak apps and Rust toolchains. On APT systems you can refresh package lists first. |
| Storage | Inspect partitions, journal size and package caches. On Arch Linux, list orphaned packages and preview which cached packages you can remove. |
| Diagnostics | Check failed services and boot logs, inspect hardware and network connections, or look for conflicting power and firewall tools. |

## Review a change

1. In Applications, select the apps you need. Choose "Review selection" or press <kbd>Ctrl</kbd>+<kbd>Enter</kbd>.
2. Check the package names and commands. LinuxCraft groups native packages and Flatpaks separately.
3. Choose "Open terminal". At the LinuxCraft prompt, type `y` to proceed or press <kbd>Enter</kbd> to cancel. Your package manager may ask for confirmation again.

Run LinuxCraft as your regular user. Commands that need administrator access use `sudo`. If a command fails, LinuxCraft stops the plan. Earlier changes stay in effect.

On Plasma 6 with Dolphin installed, open Desktop tweaks and select "Restore open tabs on startup". Review the command and choose "Apply change". LinuxCraft reads the saved value again. Reopen Dolphin if the change is not visible yet.

Items marked "Open" launch a separate settings panel or utility. Changes there follow that tool's confirmation rules.

## Platforms

LinuxCraft is a Rust application built with Iced for Wayland and X11. We have tested the interface on Arch Linux with KDE Plasma and Hyprland on Wayland. X11, GNOME, Xfce, APT and DNF still need live testing.

LinuxCraft detects pacman, APT or DNF. The Flatpak catalog requires the official Flathub remote for your account. If Flatpak is installed and the remote is missing, look for "Add Flathub for this account" under Updates.

## Release signatures

We will sign LinuxCraft releases with the following OpenPGP key. [Download the public key](https://raw.githubusercontent.com/nordandev/LinuxCraft/main/packaging/linuxcraft-release-key.asc) to check its fingerprint.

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

LinuxCraft reads system information locally. It collects no telemetry and installs no background service. Package managers and update tools may contact their configured servers. Review copied reports and logs before sharing them, especially file paths and network addresses.

## Support

[Report a bug](https://github.com/nordandev/LinuxCraft/issues/new?template=bug_report.yml) or [suggest a feature](https://github.com/nordandev/LinuxCraft/issues/new?template=feature_request.yml). For vulnerabilities, follow the [security policy](SECURITY.md).

See the [keyboard shortcuts and accessibility notes](ACCESSIBILITY.md), [contributing guide](CONTRIBUTING.md) and [code of conduct](CODE_OF_CONDUCT.md).

## License

[MIT License](LICENSE) © 2026 Nordan.
