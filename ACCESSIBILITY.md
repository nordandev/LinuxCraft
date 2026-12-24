<!-- Made by Nordan -->
# LinuxCraft accessibility

Our goal is for people to find an app, inspect a setting and review a command using only the keyboard. The current interface is in English.

## Keyboard navigation

| Action | Keys |
| :--- | :--- |
| Focus task search | Ctrl+K or Ctrl+F |
| Move to the next or previous control | Tab or Shift+Tab |
| Activate a focused button | Enter or Space |
| Scroll a list | Page Up or Page Down |
| Review pending selections | Ctrl+Enter |
| Leave a review or clear a search | Esc |
| Close LinuxCraft | Ctrl+Q |

Tab and Shift+Tab move between Cancel and the confirmation button in a Time Machine dialog. Cancel receives focus first. Esc closes the dialog. High-risk actions have a red dot and a written warning.

The focused control has an outline. Search highlights the whole field. Opening the review screen leaves the commands pending. Package changes open in a separate terminal, where pressing Enter at the initial LinuxCraft confirmation prompt cancels the plan.

Under Settings, choose System, Dark or Light. The sun or moon at the bottom of the sidebar switches between the two fixed themes. The app remembers your choice. Desktop switches and sidebar selection follow the desktop animation preference. The accent picker requires a pointer. Turn on Page tips for hints or open Getting started to review keyboard shortcuts.

## Environments and limitations

The desktop build supports Wayland and X11. We have tested the interface on Arch Linux with KDE Plasma and Hyprland on Wayland. We have not verified screen reader compatibility or keyboard navigation on X11, GNOME or Xfce.

Long lists have no visible scrollbar. Use Page Up and Page Down, a mouse wheel or a touchpad. External terminals and settings panels use their own keyboard shortcuts and accessibility settings.

## Report a barrier

[Open a bug report](https://github.com/nordandev/LinuxCraft/issues/new?template=bug_report.yml) or email [support@windowcraft.dev](mailto:support@windowcraft.dev). Tell us which control you tried to reach, the keys or input device you used and where you got stuck. If you use assistive software, include its name and version if known.

A text description is enough. You do not need to share a recording or personal information.
