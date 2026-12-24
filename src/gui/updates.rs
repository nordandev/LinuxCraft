// Made by Nordan
use super::settings::data_dir;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    path::Path,
    process::Command,
};

const KEY: &[u8] = include_bytes!("../../packaging/linuxcraft-release-key.asc");
const SIGNER: &str = "E66D66D47E57158A1ADD9420C8F2C488E71750DE";
const FEED: Option<&str> = match option_env!("LINUXCRAFT_UPDATE_URL") {
    Some(url) => {
        if url.is_empty() {
            None
        } else {
            Some(url)
        }
    }
    None => Some("https://github.com/nordandev/LinuxCraft/releases/latest/download"),
};

#[derive(Debug, Clone)]
pub(super) enum Status {
    Idle,
    Checking,
    Empty,
    Current,
    Available(String),
    Installed(String),
    Failed(String),
}
impl Status {
    pub fn note(&self) -> String {
        match self {
            Self::Idle if FEED.is_none() => {
                "Local updates only. No online channel configured.".into()
            }
            Self::Idle => "Check for signed releases at startup.".into(),
            Self::Checking => "Checking the update source…".into(),
            Self::Empty => "No local update found. No online channel configured.".into(),
            Self::Current => "You have the latest available version.".into(),
            Self::Available(v) => format!("LinuxCraft {v} is available."),
            Self::Installed(v) => format!("Version {v} installed. Reopen LinuxCraft to use it."),
            Self::Failed(e) => format!("Update failed. {e}"),
        }
    }
}

#[derive(Deserialize)]
struct Release {
    version: String,
    arch: String,
    sha256: String,
}
impl Release {
    fn newer(&self, current: &str) -> io::Result<bool> {
        if self.arch != std::env::consts::ARCH
            || self.sha256.len() != 64
            || !self.sha256.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err(io::Error::other(
                "Invalid release metadata or architecture.",
            ));
        }
        let v = Version::parse(&self.version).map_err(io::Error::other)?;
        Ok(v.pre.is_empty()
            && v.build.is_empty()
            && v > Version::parse(current).map_err(io::Error::other)?)
    }
}

fn fetch(out: &Path, name: &str, limit: u64) -> io::Result<()> {
    let path = out.join(name);
    if let Some(base) = FEED {
        if !base.starts_with("https://") {
            return Err(io::Error::other("Updates require HTTPS."));
        }
        let result = Command::new("curl")
            .args([
                "--disable",
                "--fail",
                "--silent",
                "--show-error",
                "--proto",
                "=https",
                "--location",
                "--proto-redir",
                "=https",
                "--max-redirs",
                "5",
                "--connect-timeout",
                "8",
                "--max-time",
                "45",
                "--max-filesize",
            ])
            .arg(limit.to_string())
            .arg("--output")
            .arg(&path)
            .arg(format!("{}/{name}", base.trim_end_matches('/')))
            .output()?;
        if !result.status.success() {
            return Err(io::Error::other(
                "Could not download the release. Check your connection.",
            ));
        }
    } else {
        let local = data_dir()?.join("updates").join(name);
        if !fs::symlink_metadata(&local)?.is_file() {
            return Err(io::Error::other("Expected a regular update file."));
        }
        io::copy(
            &mut fs::File::open(local)?.take(limit + 1),
            &mut fs::File::create(&path)?,
        )?;
    }
    if fs::metadata(path)?.len() > limit {
        return Err(io::Error::other("Update file exceeds the size limit."));
    }
    Ok(())
}

fn signed(dir: &Path, name: &str, limit: u64) -> io::Result<()> {
    fetch(dir, name, limit)?;
    fetch(dir, &format!("{name}.asc"), 65536)?;
    let result = Command::new("gpg")
        .current_dir(dir)
        .args([
            "--no-options",
            "--homedir",
            ".",
            "--batch",
            "--no-autostart",
            "--no-auto-key-retrieve",
            "--status-fd",
            "1",
            "--verify",
        ])
        .arg(format!("{name}.asc"))
        .arg(name)
        .output()?;
    if !result.status.success()
        || !String::from_utf8_lossy(&result.stdout).lines().any(|line| {
            let Some(info) = line.strip_prefix("[GNUPG:] VALIDSIG ") else {
                return false;
            };
            info.split_whitespace().next() == Some(SIGNER)
                || info.split_whitespace().last() == Some(SIGNER)
        })
    {
        return Err(io::Error::other(
            "The LinuxCraft release signature did not verify.",
        ));
    }
    Ok(())
}

pub(super) fn check(install: bool) -> Status {
    check_release(install).unwrap_or_else(|e| Status::Failed(e.to_string()))
}

fn check_release(install: bool) -> io::Result<Status> {
    if FEED.is_none() && !data_dir()?.join("updates/manifest.json").try_exists()? {
        return Ok(Status::Empty);
    }
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    fs::write(dir.join("key.asc"), KEY)?;
    let key = Command::new("gpg")
        .current_dir(dir)
        .args([
            "--no-options",
            "--homedir",
            ".",
            "--batch",
            "--no-autostart",
            "--import",
            "key.asc",
        ])
        .output()
        .map_err(|_| io::Error::other("GnuPG is required to verify LinuxCraft updates."))?;
    if !key.status.success() {
        return Err(io::Error::other("Cannot load the release key."));
    }
    signed(dir, "manifest.json", 16384)?;
    let release: Release = serde_json::from_slice(&fs::read(dir.join("manifest.json"))?)?;
    if !release.newer(env!("CARGO_PKG_VERSION"))? {
        return Ok(Status::Current);
    }
    if !install {
        return Ok(Status::Available(release.version));
    }
    signed(dir, "linuxcraft", 128 << 20)?;
    let bytes = fs::read(dir.join("linuxcraft"))?;
    if !bytes.starts_with(b"\x7fELF")
        || !format!("{:x}", Sha256::digest(&bytes)).eq_ignore_ascii_case(&release.sha256)
    {
        return Err(io::Error::other(
            "The download does not match the signed release.",
        ));
    }
    replace(&bytes, &fs::read(dir.join("linuxcraft.asc"))?)?;
    Ok(Status::Installed(release.version))
}

#[cfg(target_os = "linux")]
fn replace(bytes: &[u8], signature: &[u8]) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let exe = std::env::current_exe()?;
    let parent = exe
        .parent()
        .ok_or_else(|| io::Error::other("Cannot locate the installation folder."))?;
    let home = std::env::var_os("HOME")
        .ok_or_else(|| io::Error::other("Cannot locate your home folder."))?;
    let file = fs::symlink_metadata(&exe)?;
    let running = fs::metadata("/proc/self/exe")?;
    if !exe.starts_with(fs::canonicalize(home)?)
        || !file.is_file()
        || file.uid() == 0
        || file.ino() != running.ino()
        || file.dev() != running.dev()
    {
        return Err(io::Error::other(
            "Use your package manager to update this installation.",
        ));
    }
    let mut next = tempfile::NamedTempFile::new_in(parent)?;
    let mut asc = tempfile::NamedTempFile::new_in(parent)?;
    next.write_all(bytes)?;
    next.as_file()
        .set_permissions(fs::Permissions::from_mode(file.mode() & 0o777))?;
    next.as_file().sync_all()?;
    asc.write_all(signature)?;
    asc.as_file().sync_all()?;
    let mut dest = exe.as_os_str().to_os_string();
    dest.push(".asc");
    next.persist(&exe)?;
    asc.persist(dest).map_err(|_| {
        io::Error::other("The update was installed but its signature could not be saved.")
    })?;
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn replace(_: &[u8], _: &[u8]) -> io::Result<()> {
    Err(io::Error::other("Requires Linux."))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_new_stable_releases_for_the_current_architecture() {
        let mut r = Release {
            version: "1.3.0".into(),
            arch: std::env::consts::ARCH.into(),
            sha256: "af".repeat(32),
        };
        assert!(r.newer("1.2.9").unwrap());
        for v in ["1.0.0", "1.2.9", "2.0.0-beta.3", "1.2.9+build"] {
            r.version = v.into();
            assert!(!r.newer("1.2.9").unwrap());
        }
        r.arch = "other".into();
        assert!(r.newer("1.2.9").is_err());
    }
}
