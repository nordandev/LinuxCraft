<!-- Made by Nordan -->
# Time Machine

Open Tools, then Time Machine. Select Show next to a session to see each desktop switch, its previous value and the value LinuxCraft applied. Select Refresh to read the current desktop settings again.

LinuxCraft starts a session when you change the first switch in Desktop tweaks. Later switches in the same window join that session until you undo a change, roll back a session or re-apply settings. Session times use UTC.

![Time Machine showing two Dolphin switches after a change outside LinuxCraft](screenshots/time-machine.png)

## Undo one change

1. Select Show and find the switch.
2. Select Undo. Check the current value and the proposed value.
3. Select Undo again to confirm, or press Esc to cancel.

Undoing an older change also undoes later changes to the same switch. For example, if you changed Dolphin's location bar twice, undo the latest change to keep the first one. Undo the first change to restore the value from before both changes. Other switches stay as they are.

## Roll back a session

Select Roll back and review the list. LinuxCraft restores each switch to its value before the first active change in that session. If a switch also changed in a later session, the rollback covers those later changes to the same switch.

LinuxCraft checks each value again before writing. A missing setting or a value that changed since the review needs attention. Other settings can still be restored. After a partial rollback, refresh the list and review the remaining changes.

If a write was interrupted or could not be verified, the session shows Needs review. Requested shows the intended value. Compare it with Current before deciding whether to undo it.

## Configuration drift

Refresh after changing a desktop preference outside LinuxCraft. Configuration drift lists switches that differ from their latest verified value. Select Re-apply to review and restore those values. This creates a separate session so you can undo the repair.

Hyprland switches change the running session. Reloading the configuration can change them again. Use the separate Save Hyprland changes task if you want to update the configuration file.

## Scope and local data

Time Machine covers on and off switches changed from Desktop tweaks in the LinuxCraft window. It restores effective values. It cannot recover deleted files, packages, changes made in other applications or commands run from the terminal. Keep separate backups for those changes.

Snapshots are stored in `$XDG_STATE_HOME/linuxcraft/time-machine.json` or `~/.local/state/linuxcraft/time-machine.json`. Clearing the optional action log in Diagnostics leaves snapshots intact. Keep this file when moving your settings. Close LinuxCraft before replacing the file.

Export environment report writes `linuxcraft/environment-report.json` under `$XDG_DATA_HOME` or `~/.local/share`. The report contains the app version, distribution, kernel, desktop, architecture and current switch values. It omits the account name and hostname. Review the report before sharing it.
