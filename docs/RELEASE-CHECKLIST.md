<!-- Made by Nordan -->
# LinuxCraft release checklist

## Prepare the release

1. Confirm the numeric tag is unused. Match the package version in Cargo.toml and Cargo.lock. Update the changelog, download links, installation and signature examples. Check the README, screenshots, accessibility notes, security policy, contribution guide and issue forms.
2. Run `cargo test --release --locked` and `cargo clippy --locked --all-targets -- -D warnings`. Check the Linux target separately when cross-compiling. Run `cargo build --release --locked` after the tests.
3. Check CI for the exact revision. The Linux job runs the Plasma and Time Machine integration tests in a disposable Arch Linux container. To repeat them on a machine with Dolphin and Plasma 6 configuration tools, build the test executable first and use its absolute path for `suite`.

```sh
cargo test --release --locked --no-run
suite=/absolute/path/to/the/test/executable
profile=$(mktemp -d /tmp/linuxcraft-test-XXXXXXXXX) &&
mkdir "$profile/.config" &&
HOME="$profile" XDG_CONFIG_HOME="$profile/.config" LINUXCRAFT_TEST_HOME="$profile" \
XDG_CACHE_HOME="$profile/.cache" XDG_DATA_HOME="$profile/.local/share" XDG_STATE_HOME="$profile/.local/state" \
dbus-run-session -- "$suite" --include-ignored --test-threads=1
```

4. Open the release executable on KDE Plasma. Check both themes, the icon, Ctrl+K, Esc, Page Down, the application list, desktop controls and the version in Settings. Check that the signed update channel handles a missing network connection. Record platform and hardware gaps in the release notes.
5. In a disposable session, change two switches, restart the app and undo one. Check that the other keeps its value. Change a setting outside LinuxCraft, refresh Time Machine and review Re-apply. Roll back the repair. Confirm that cancelling a warning leaves the target unchanged.

## Package and publish

1. Download the [x86_64 runtime](https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64) to `target/runtime-x86_64`. Run `cargo run --release --locked --manifest-path packaging/Cargo.toml -- target/release/linuxcraft target/runtime-x86_64 target/LinuxCraft.AppImage`. The packager checks the pinned runtime digest.
2. Run the AppImage on Linux and test the fallback with `--appimage-extract-and-run --help`. Extract it with `--appimage-extract` in a fresh directory. Compare `squashfs-root/AppRun` with the tested executable. [Sign the release](signing.md) and verify the checksums in `dist/<version>`.
3. Review the exact files in Git. Exclude local rules, credentials, signing secrets, test logs and build outputs. Push the tested commit and its numeric tag. Check any configured CI jobs for that revision.
4. Upload the AppImage, executable, public key, manifest, checksum list and four detached signatures. Verify the draft before publishing. Download each asset from the public release, compare its bytes to the local file and verify the checksums and signatures. Check the latest-release URL used by the app.
5. Check the Website rebuild workflow after publishing a stable release. It sends a request to the Cloudflare Pages deploy hook stored in `CLOUDFLARE_PAGES_DEPLOY_HOOK`. Verify the deployed version, download target, signatures and checksum links. If a release was created with the workflow token, run Website rebuild manually. A successful request alone does not confirm deployment.
