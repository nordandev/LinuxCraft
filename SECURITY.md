<!-- Made by Nordan -->
# LinuxCraft security policy

## Report a vulnerability

Email [support@windowcraft.dev](mailto:support@windowcraft.dev) with the subject "LinuxCraft security report". Keep the details out of public issues and pull requests.

Include the affected build, Linux distribution and desktop environment. Describe what you expected, what happened and how to reproduce it with test data. If a command ran, explain which action you selected and what the review screen showed.

Remove credentials, personal paths and unrelated logs. Never send private keys or passphrases.

## What to report

- An app list that runs a command when pasted or selects a different package from the one shown for review.
- A command that requests privileges or changes files outside the action you approved.
- Private information in a shared report that LinuxCraft says it hides.
- A download whose signature fails verification. Include the download address and the verification message. Do not run the file.

## Local data

Time Machine stores switch identifiers, desktop targets, timestamps and previous values in a local JSON file. Restore operations use the current catalog and check the live switch before writing. Report any case where a changed target is applied, a confirmation can be skipped or a report exposes credentials. Remove personal data before attaching logs.

## Affected builds

Include the version shown in Settings under About, the package name and where you obtained it. For a build from source, include the commit ID. For a problem with this repository, link to the affected file and revision.

## Verify a release

Follow the [signature guide](docs/signing.md#verify-a-download-on-linux). Compare the full fingerprint with a copy you trust. Report an unexpected signer, changed checksum or missing signature before running the file.
