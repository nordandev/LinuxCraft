<!-- Made by Nordan -->
# Contributing to LinuxCraft

We welcome code changes, corrections, feature proposals and reports from people using LinuxCraft. You can contribute to the documentation without installing the app.

Please follow the [code of conduct](CODE_OF_CONDUCT.md). Report vulnerabilities privately through the [security policy](SECURITY.md).

## Report a problem

Use the [bug report form](https://github.com/nordandev/LinuxCraft/issues/new?template=bug_report.yml). Include your distribution, desktop, session type and version from Settings under About. For a build from source, include the commit ID.

For a package problem, name the package manager and the package or Flatpak ID. For a setting, give the page, the control label and the value before and after the change. Say whether reopening the app or starting a new session made a difference.

You can report an [accessibility barrier](ACCESSIBILITY.md) in plain text. Remove usernames, hostnames, addresses, tokens and personal paths from any examples.

## Suggest a feature

Use the [feature request form](https://github.com/nordandev/LinuxCraft/issues/new?template=feature_request.yml). Describe a task you want to complete and how you do it today. For a desktop preference, tell us where to find it in the desktop's own settings. For a package, include the distribution and a link to the project's package page if available.

## Build and test a change

Use stable Rust with Cargo, a C linker and Linux display libraries for X11 or Wayland. Run the following in the repository root.

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --release --locked
./target/release/linuxcraft --gui
```

GitHub Actions runs release tests for the terminal and desktop builds, Clippy, an X11 startup check, Plasma tests in an Arch Linux container and Windows preview tests. The Linux job uploads an unsigned AppImage for review.

The Plasma integration tests are opt-in outside CI. They write preferences and require an isolated home directory and session bus. See the [release checklist](docs/RELEASE-CHECKLIST.md) for the test command.

Keep package IDs stable across distributions. For new desktop settings, check that the tool exists, show the current value and verify the saved value after a change. Include tests for missing tools or unavailable packages. Test package changes in a disposable system.

## Submit a change

1. Fork the repository and edit the relevant file. Use the labels shown in the app.
2. Test the affected controls in light and dark themes. For documentation, preview the Markdown on GitHub and check links, headings and commands.
3. Open a pull request against `main`. Explain what was unclear and how you checked the new text. Mention anything you could not verify.

If a command can change packages or delete files, describe its effect. Use sample values and a disposable test system for any checks that change the machine.
