<!-- Made by Nordan -->
# LinuxCraft release signatures

The [public release key](../packaging/linuxcraft-release-key.asc) belongs to `Nordan Dev (LinuxCraft releases)`. Its Ed25519 fingerprint is `E66D66D47E57158A1ADD9420C8F2C488E71750DE`. The key expires on 23 December 2028.

## Sign a build

Use Node.js and GnuPG with `--assert-signer` support. On Windows the script uses GnuPG from Git for Windows when available. Run it from the LinuxCraft directory on the computer that holds the private key.

After testing the final build, sign the exact file people will download. For a native Linux build, run

```sh
node packaging/sign.mjs target/release/linuxcraft
```

For the Linux build in the Windows workspace, run

```powershell
node packaging/sign.mjs target/x86_64-unknown-linux-gnu/release/linuxcraft
```

GnuPG prompts for the passphrase if the agent needs it. The script checks the signature against the fingerprint in `packaging/linuxcraft-release-key.asc` before writing `linuxcraft.asc` next to the file. It refuses to overwrite a signature.

Distribute `linuxcraft`, `linuxcraft.asc` and `linuxcraft-release-key.asc` together. Publish the full fingerprint through an independent trusted channel. If you distribute an archive, sign the finished archive too.

## Verify a download on Linux

Download the archive, its detached signature and the public key from the [0.1.0 release](https://github.com/nordandev/LinuxCraft/releases/tag/0.1.0). Use a version of GnuPG that supports `--assert-signer`.

Compare the full fingerprint with the one you obtained independently from Nordan before importing the key. Stop if they differ.

```sh
gpg --show-keys --with-fingerprint linuxcraft-release-key.asc
```

Run the application only if verification succeeds. The [GnuPG verification command](https://www.gnupg.org/documentation/manuals/gnupg/Operational-GPG-Commands.html) below checks both the file and the signer.

```sh
gpg --import linuxcraft-release-key.asc &&
  gpg --assert-signer E66D66D47E57158A1ADD9420C8F2C488E71750DE --verify LinuxCraft-0.1.0-linux-x86_64.tar.gz.asc LinuxCraft-0.1.0-linux-x86_64.tar.gz
```

To verify just the executable, run this command in the extracted folder after importing the trusted key.

```sh
gpg --assert-signer E66D66D47E57158A1ADD9420C8F2C488E71750DE --verify linuxcraft.asc linuxcraft
```

The app's updater verifies `manifest.json.asc` with the embedded release key before trusting the version, architecture or digest. It verifies `linuxcraft.asc` and compares the SHA-256 digest to the signed manifest before installing a newer stable version.

## Keep the key safe

Keep the private key and the revocation certificate in an encrypted offline backup. Store the passphrase separately. Keep all three out of the repository, build artifacts and release uploads.
