<!-- Made by Nordan -->
# LinuxCraft 0.2.0 task guide

Use Ctrl+K to search for a task. Available tasks depend on the desktop, package manager, installed programs and hardware. A program listed under Applications may need installation before its tool appears. Refresh after installing it.

System overview shows the local account and host next to an ASCII logo. Choose "Stop rotation" for a still logo or "Rotate logo" to resume. LinuxCraft remembers your choice. "Copy report" omits the account and computer model and hides the host name.

## Desktop switches and checks

Use a switch in Desktop tweaks to change a setting. LinuxCraft reads it back and saves the previous value in [Time Machine](time-machine.md). If a change fails, read the notification and refresh the list. External tools manage their own preferences.

Select "Run check" in Storage or Diagnostics. The result appears over the list. Select "Show full result" to expand it or "Copy" to copy all the output. Check for local paths and network addresses before sharing it.

## Review a change

Run LinuxCraft as your regular user. Check the target, command and warning before you proceed. A red dot before a button marks a high-risk action. Read the warning and check the target. An action can erase data, interrupt access or affect startup. Back up the affected files and keep a way to recover the system. External tools have their own prompts.

For a task that needs administrator rights, enter your password in the terminal only if sudo prompts you. LinuxCraft opens the terminal and passes the commands for you. The terminal checks the commands against the plan you reviewed. If a target or command changed, refresh and review again. A catalog plan with multiple sudo commands requests authorization once with `sudo -v`. Later sudo steps use `-n` and stop if authorization expires. Advanced tasks and external tools can ask for separate credentials. A failed step stops the plan. Earlier steps stay in effect.

Use `linuxcraft list` and `linuxcraft plan ID` to inspect catalog commands. Use `linuxcraft remove ID` to review removal of one supported app. Check the final package manager transaction. LinuxCraft excludes core system components from its removal list. It keeps application data.

## Advanced tasks

Search for an ID in the desktop app or run `linuxcraft advanced` in a desktop build. To preview a task, pass the input as one argument, for example `linuxcraft advanced service-create 'user demo /usr/bin/true'`. Add `--apply` to review it in an interactive terminal. Check the target and type `APPLY` to proceed. Press Enter to cancel. A changed preview requires a new review. Keep passwords and private keys out of the input. Arguments can appear in process listings.

These tasks carry a high risk when applied. Use `list` where available to find a target first. Replace example names and paths with your own.

| ID | Input | What to check |
| --- | --- | --- |
| `aur-build` | `yay` or `paru` | Review the community build files before typing `BUILD`. Build as a regular user. |
| `source-setup` | `chaotic-aur`, `cachyos`, `terra-add`, `terra` or `ppa:owner/name` | Arch requires trusted keys and installed mirror lists. On Fedora, add Terra disabled first and review it before enabling it. Verify the publisher of any PPA. |
| `reinstall-native` | `pacman` or `apt` | Review skipped packages and exact versions. Reinstallation may overwrite local edits. |
| `broken-shortcut` | `list` or `old.desktop` | Check disconnected drives. The menu link moves to a file ending in `.linuxcraft-backup`. |
| `snapshot-boot` | `list` or an exact boot entry ID | Select an existing Btrfs snapshot for one boot on supported UEFI systems. Keep a working fallback. |
| `hypr-rule` | `window match.class=kitty float=true` | Check the match and effect. Layer and workspace rules have their own fields. |
| `hypr-preset` | `balanced`, `glass`, `focus`, `light`, `contrast` or `undo` | Check the saved Hyprland configuration before reloading. |
| `wine-session` | `list`, `stop PID:START` or `force PID:START` | Try `stop` first. The separate `force` action requires typing `FORCE` after `APPLY`. Every app in the selected Wine or Proton prefix can lose data. |
| `ssh-setup` | `install`, `check`, `start` or `copy user@host` | Verify the server settings and the destination host key before copying your public key. |
| `mok-import` | `/path/to/certificate.der` | Verify the public certificate fingerprint. Finish enrollment at restart. |
| `tpm-boot` | `NAME LUKS2-UUID` | Use a separate data volume with an enrolled TPM2 token and PIN. Keep the recovery passphrase. |
| `firefox-hardening` | `list`, `preset home/PROFILE` or `undo home/PROFILE` | Close Firefox. Check the profile path and backups. Sites may behave differently. |
| `app-sandbox` | `org.example.App no-network no-files` or `undo org.example.App` | Review Flatpak permissions. File dialogs can still grant access to selected files. |
| `firejail-profile` | `firefox no-video no-audio` or `undo firefox` | Choose one or more of `no-network`, `no-audio` and `no-video`. Review the installed base profile. Start the app explicitly with the generated profile and verify the restrictions. |
| `service-create` | `user demo /usr/bin/true` | Choose `user` or `system`. Review the executable and account. The new systemd service stays inactive. |
| `bootloader-repair` | `systemd-boot ESP PARTUUID` or `grub ESP PARTUUID FOLDER` | Back up the EFI partition. Check its mount point, partition ID and existing loader. A failed repair can prevent startup. |
| `input-policy` | `sysrq sync` or `sudo-feedback on` | Emergency keys can work on a locked screen. Feedback can reveal password length. Use `undo` in place of the setting to restore it. |

Firejail profiles are stored in the LinuxCraft configuration directory. For example, after creating the Firefox profile, close Firefox and use `firejail --profile="${XDG_CONFIG_HOME:-$HOME/.config}/linuxcraft/firejail/firefox.profile" firefox`. Normal desktop launches stay unchanged. See the [Firejail profile manual](https://man.archlinux.org/man/firejail-profile.5.en) for inherited settings and the [Wine server manual](https://man.archlinux.org/man/wineserver.1.en) for the scope of forced shutdown.

On Fedora, `terra-add` uses [DNF 5 config-manager](https://dnf5.readthedocs.io/en/latest/dnf5_plugins/config-manager.8.html) to create a disabled entry with the [Terra source and key addresses](https://raw.githubusercontent.com/terrapkg/subatomic-repos/main/terra.repo). Review `linuxcraft-terra.repo` before using `terra` to enable it. Check the signing key fingerprint with the publisher before accepting an import in DNF. LinuxCraft does not approve keys for you.

## Save a setup

Select applications, then search for "Save setup profile". Enter a new name. LinuxCraft saves the selected catalog IDs and current desktop switches under `$XDG_CONFIG_HOME/linuxcraft/profiles` or `~/.config/linuxcraft/profiles`. Copy the JSON file to the same directory on another machine to reuse it. Choose "Apply setup profile" and review missing apps and changed settings. Profiles exclude custom commands and numeric presets.

Hyprland presets initially affect the running session. "Save Hyprland changes" backs up the supported default configuration and writes a marked block. "Remove saved Hyprland changes" removes that block. Check the backup before restoring other changes.

## Storage and recovery

Review the contents of the home trash before emptying it. Other drives have separate trash folders. Thumbnail cleanup affects cached previews for this account.

`journal-rotate` closes the active journals and starts new ones. `journal-retention` removes archived journals older than 30 days. Review `logrotate-preview` before using `logrotate-now`. Forced rotation can run configured scripts and delete old archives under the system retention policy.

On supported kernels, `split-lock` can temporarily pause split-lock penalties. This affects the whole system and can stall other applications. Use it only on a private PC. Refresh and choose "Restore split-lock protection" when finished. The task leaves boot parameters unchanged.

The swap task creates a 1 GiB file in a new private directory on ext4 or XFS. The file remains after shutdown. The task leaves the startup configuration unchanged. A disk scheduler change lasts until restart. Check the device name first.

TPM enrollment requires a LUKS2 UUID, a working TPM2 and a recovery passphrase you have tested. It adds a TPM2 token with a PIN and keeps existing slots. The separate `tpm-boot` task configures a data volume in `/etc/crypttab`. Root volumes and early boot configuration require distribution-specific steps. Check your distribution's recovery instructions before changing keys, snapshots or the boot loader.

## Optional features

Local action history is off by default. It records desktop task IDs, time and outcome, up to 16 KiB. A terminal entry means LinuxCraft handed off the task. Check the result in that terminal. History omits entered hosts, custom arguments and command output. Clear it in Diagnostics. The optional update icon uses YAD on X11 or XWayland while LinuxCraft is open.

"Run a custom command" takes an absolute program path and arguments separated by spaces. It passes arguments directly to the program. Quotes and shell syntax are literal. Use only commands you understand. Never put credentials in the input. The command can be visible in process listings.

Turn on "Background update checks" in Settings to get daily notifications starting at your next sign-in. The watcher needs YAD or notify-send. It runs separately from the window and never installs updates. Turn it off before moving or removing the executable.

Start `linuxcraft --mcp` from a trusted local client to use `list_catalog` and `plan` over standard input and output. Catalog results can reveal installed software and local paths. Add `--allow-checks` to allow `run_check` for `memory`, `cpu` and `boot`. The client can read those results.

With `--allow-review`, a client can use `request_review` for catalog apps and desktop switches. Check the request in the local terminal. Cancel unexpected requests. Closing a terminal does not prove that the change succeeded. The server has no network listener and accepts no custom commands. MCP requires desktop support.
