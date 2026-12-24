<!-- Made by Nordan -->
# Contributing to LinuxCraft

The public repository currently contains documentation and community files. We welcome corrections, feature proposals and reports from people testing a development build. You can contribute to the documentation without installing LinuxCraft.

Please follow the [code of conduct](CODE_OF_CONDUCT.md). Report vulnerabilities privately through the [security policy](SECURITY.md).

## Report a problem

Use the [bug report form](https://github.com/nordandev/LinuxCraft/issues/new?template=bug_report.yml). Include the Linux distribution, desktop, session type and build you tested. If you cannot find the build number, say when you received the build.

For a package problem, name the package manager and the package or Flatpak ID. For a setting, give the page, the control label and the value before and after the change. Say whether reopening the app or starting a new session made a difference.

You can report an [accessibility barrier](ACCESSIBILITY.md) in plain text. Remove usernames, hostnames, addresses, tokens and personal paths from any examples.

## Suggest a feature

Use the [feature request form](https://github.com/nordandev/LinuxCraft/issues/new?template=feature_request.yml). Describe a task you want to complete and how you do it today. For a desktop preference, tell us where to find it in the desktop's own settings. For a package, include the distribution and a link to the project's package page if available.

## Submit a documentation change

1. Fork the repository and edit the relevant file. Use the labels shown in the app.
2. Preview the Markdown on GitHub. Check links, headings and any commands you changed.
3. Open a pull request against `main`. Explain what was unclear and how you checked the new text. Mention anything you could not verify.

If a command can change packages or delete files, describe its effect. Use sample values and a disposable test system for any checks that change the machine.
