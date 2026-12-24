<!-- Made by Nordan -->
# LinuxCraft release signatures

The [public release key](../packaging/linuxcraft-release-key.asc) belongs to `Nordan Dev (LinuxCraft releases)`. Its Ed25519 fingerprint is `E66D66D47E57158A1ADD9420C8F2C488E71750DE`. The key expires on 23 December 2028.

## Sign a build

Use Node.js and GnuPG with `--assert-signer` support. On Windows the script uses GnuPG from Git for Windows when available. Run it from the LinuxCraft directory on the computer that holds the private key.

After testing the executable and AppImage, follow the [release checklist](RELEASE-CHECKLIST.md). Run `node packaging/package.mjs target/release/linuxcraft target/LinuxCraft.AppImage` to sign both files, the manifest and the checksum list. GnuPG prompts for the passphrase when needed. The script verifies each signature against the fingerprint in `packaging/linuxcraft-release-key.asc`. It requires an empty release directory.

## Verify a download on Linux

Download the AppImage, its detached signature and the public key from the [0.2.0 release](https://github.com/nordandev/LinuxCraft/releases/tag/0.2.0). Use a version of GnuPG that supports `--assert-signer`.

Compare the full fingerprint with the one you obtained independently from Nordan before importing the key. Stop if they differ.

```sh
gpg --show-keys --with-fingerprint linuxcraft-release-key.asc
```

Run the application only if verification succeeds. The [GnuPG verification command](https://www.gnupg.org/documentation/manuals/gnupg/Operational-GPG-Commands.html) below checks both the file and the signer.

```sh
gpg --import linuxcraft-release-key.asc &&
  gpg --assert-signer E66D66D47E57158A1ADD9420C8F2C488E71750DE --verify LinuxCraft-0.2.0-linux-x86_64.AppImage.asc LinuxCraft-0.2.0-linux-x86_64.AppImage
```

To verify just the executable, run this command in the download folder after importing the trusted key.

```sh
gpg --assert-signer E66D66D47E57158A1ADD9420C8F2C488E71750DE --verify linuxcraft.asc linuxcraft
```

The app's updater verifies `manifest.json.asc` with the embedded release key before trusting the version, architecture or digest. It verifies the matching AppImage or executable signature and compares the SHA-256 digest to the signed manifest before installing a newer stable version.

## Keep the key safe

Keep the private key and the revocation certificate in an encrypted offline backup. Store the passphrase separately. Keep all three out of the repository, build artifacts and release uploads.
