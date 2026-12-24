<!-- Made by Nordan -->
# LinuxCraft release checklist

## Prepare the release

1. Confirm the numeric tag is unused. Match the package version in Cargo.toml and Cargo.lock. Update the changelog, download links, installation and signature examples. Check the README, screenshots, accessibility notes, security policy, contribution guide and issue forms.
2. Run `cargo test --release --locked` and `cargo clippy --locked --all-targets -- -D warnings`. Check the Linux target separately when cross-compiling. Run `cargo build --release --locked` after the tests.
3. Run the tests on Arch Linux. The Plasma test requires Dolphin and the Plasma 6 configuration tools. Run it in a temporary profile with a separate D-Bus session. On a Linux build machine with these tools, build the test executable first and use its absolute path for `suite`.

```sh
cargo test --release --locked --no-run
suite=/absolute/path/to/the/test/executable
profile=$(mktemp -d /tmp/linuxcraft-test-XXXXXXXXX) &&
mkdir "$profile/.config" &&
HOME="$profile" XDG_CONFIG_HOME="$profile/.config" LINUXCRAFT_TEST_HOME="$profile" \
XDG_CACHE_HOME="$profile/.cache" XDG_DATA_HOME="$profile/.local/share" \
dbus-run-session -- "$suite" --include-ignored --test-threads=1
```

4. Open the release executable on KDE Plasma. Check both themes, the icon, Ctrl+K, Esc, Page Down, the application list, desktop controls and the version in Settings. Check that the signed update channel handles a missing network connection. Record platform and hardware gaps in the release notes.

## Package and publish

1. [Sign the executable](signing.md) and verify that it matches the tested file. From the repository root, run `node packaging/package.mjs target/release/linuxcraft` using the signed file path for your target. Use an empty output directory for each new version.
2. Inspect the archive under `dist/<version>`. Extract it in a fresh directory, check the executable permission, compare the executable digest to the tested build and verify the detached signatures. Test the extracted app on Linux.
3. Review the exact files in Git. Exclude local rules, credentials, signing secrets, test logs and build outputs. Push the tested commit and its numeric tag. Check any configured CI jobs for that revision.
4. Upload the archive, executable, public key, manifest, checksum list and four detached signatures. Verify the draft before publishing. Download each asset from the public release, compare its bytes to the local file and verify the checksums and signatures. Check the latest-release URL used by the app.
