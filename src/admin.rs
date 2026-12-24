// Made by Nordan
use crate::{cli, system::available};
use std::{
    fs,
    io::{self, IsTerminal},
    path::Path,
    process::Command,
};

fn confirm(plan: &str, word: &str) -> Result<(), String> {
    if !io::stdin().is_terminal() {
        return Err("Changes require an interactive terminal.".into());
    }
    println!("High risk. {plan}");
    if cli::prompt(&format!("\nType {word} to proceed > "))?.as_deref() != Some(word) {
        return Err(cli::CANCELLED.into());
    }
    Ok(())
}

fn sudo(args: &[&str]) -> Result<(), String> {
    let status = Command::new("sudo")
        .args(args)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!(
            "{} failed ({status}). Check the disk before retrying.",
            args[0]
        ));
    }
    Ok(())
}

pub fn has_tpm() -> bool {
    Path::new("/dev/tpmrm0").exists()
        && ["systemd-cryptenroll", "cryptsetup", "sudo"]
            .into_iter()
            .all(available)
}

pub fn check_uuid(uuid: &str) -> Result<(), String> {
    if uuid.len() == 36
        && uuid.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit() && !b.is_ascii_uppercase(),
        })
    {
        Ok(())
    } else {
        Err("Enter the lower-case UUID of the encrypted volume, including hyphens.".into())
    }
}

const ENROLL: &[&str] = &[
    "systemd-cryptenroll",
    "--tpm2-device=auto",
    "--tpm2-with-pin=yes",
    "--tpm2-pcrs=7",
];

pub fn enroll_plan(uuid: &str) -> String {
    format!(
        "Adds a TPM2 token with a PIN. Changes to Secure Boot can prevent unlocking. Keep a tested recovery passphrase. Configure boot-time unlocking separately.\n\nsudo {} /dev/disk/by-uuid/{uuid}",
        ENROLL.join(" ")
    )
}

pub fn enroll(uuid: &str) -> Result<(), String> {
    check_uuid(uuid)?;
    if !has_tpm() {
        return Err("TPM2 hardware or enrollment tools unavailable.".into());
    }
    let path = format!("/dev/disk/by-uuid/{uuid}");
    let target = fs::canonicalize(&path).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt;
        if !fs::metadata(&target).is_ok_and(|m| m.file_type().is_block_device()) {
            return Err("Expected a block device.".into());
        }
    }
    confirm(
        &format!("{}\nDevice: {}", enroll_plan(uuid), target.display()),
        "ENROLL",
    )?;
    sudo(&["cryptsetup", "isLuks", "--type", "luks2", &path])?;
    let found = Command::new("sudo")
        .args(["cryptsetup", "luksUUID", &path])
        .output()
        .map_err(|e| e.to_string())?;
    if !found.status.success()
        || found.stdout.trim_ascii() != uuid.as_bytes()
        || fs::canonicalize(&path).as_ref().ok() != Some(&target)
    {
        return Err("The disk changed or its UUID could not be verified.".into());
    }
    let mut args = ENROLL.to_vec();
    args.push(&path);
    sudo(&args)
}

const SWAP_DIR: &str = "/linuxcraft-swap";
const SWAP_FILE: &str = "/linuxcraft-swap/swapfile";
pub const SWAP_PLAN: &str = "Uses 1 GiB of disk space. Use an encrypted root filesystem to protect memory contents. The file remains after restart, but swap activation lasts only until shutdown. A failed step may leave the directory or file on disk.\n\nsudo mkdir -m 700 /linuxcraft-swap\nsudo mkswap --size 1G --file /linuxcraft-swap/swapfile\nsudo swapon /linuxcraft-swap/swapfile";

pub fn has_swap_tools() -> bool {
    ["sudo", "mkswap", "swapon", "df", "mkdir"]
        .into_iter()
        .all(available)
        && fs::symlink_metadata(SWAP_DIR).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
}

fn enough_space(df: &[u8]) -> bool {
    let output = String::from_utf8_lossy(df);
    let Some(row) = output.lines().nth(1) else {
        return false;
    };
    let mut fields = row.split_ascii_whitespace();
    matches!(fields.next(), Some("ext4" | "xfs"))
        && fields
            .next()
            .and_then(|n| n.parse::<u64>().ok())
            .is_some_and(|bytes| bytes >= 3 * 1024 * 1024 * 1024)
}

pub fn check_swap() -> Result<(), String> {
    if !has_swap_tools()
        || !Command::new("mkswap")
            .arg("--help")
            .output()
            .is_ok_and(|o| {
                o.status.success() && String::from_utf8_lossy(&o.stdout).contains("--file")
            })
    {
        return Err("Requires mkswap with --file and an unused /linuxcraft-swap path.".into());
    }
    let df = Command::new("df")
        .args(["-B1", "--output=fstype,avail", "/"])
        .output()
        .map_err(|e| e.to_string())?;
    if !df.status.success() || !enough_space(&df.stdout) {
        return Err("Requires at least 3 GiB free on an ext4 or XFS root filesystem.".into());
    }
    Ok(())
}

pub fn create_swap() -> Result<(), String> {
    confirm(SWAP_PLAN, "SWAP")?;
    check_swap()?;
    // mkdir without -p must succeed. Never reformat an existing path.
    sudo(&["mkdir", "-m", "700", SWAP_DIR])?;
    sudo(&["mkswap", "--size", "1G", "--file", SWAP_FILE])?;
    sudo(&["swapon", SWAP_FILE])
}

#[derive(Clone, Debug)]
pub struct Scheduler {
    path: String,
    name: String,
    pub current: String,
    pub disk: String,
}

fn scheduler_args(input: &str) -> Result<(&str, &str), String> {
    let Some((device, name)) = input.split_once(' ') else {
        return Err("Enter a disk name and scheduler, for example sda mq-deadline.".into());
    };
    if device.is_empty()
        || device.len() > 64
        || !device
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        || !matches!(name, "none" | "bfq" | "mq-deadline" | "kyber")
    {
        return Err("Use a disk name and one of none, bfq, mq-deadline or kyber.".into());
    }
    Ok((device, name))
}

impl Scheduler {
    pub fn read(input: &str) -> Result<Self, String> {
        let (device, name) = scheduler_args(input)?;
        let path = format!("/sys/block/{device}/queue/scheduler");
        let choices = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        if !choices.split_whitespace().any(|choice| choice == name) {
            return Err(format!(
                "Choose an available scheduler. The current one is in brackets.\n{choices}"
            ));
        }
        let disk = fs::read_to_string(format!("/sys/block/{device}/diskseq"))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            path,
            name: name.to_owned(),
            current: choices,
            disk,
        })
    }
    pub fn describe(&self) -> String {
        format!(
            "High risk. This may slow down disk access until restart. Current scheduler in brackets.\n{}\nWrite {} to {} with sudo tee.",
            self.current, self.name, self.path
        )
    }
}

pub fn change_scheduler(input: &str, disk: &str, current: &str) -> Result<(), String> {
    use std::{io::Write, process::Stdio};
    let plan = Scheduler::read(input)?;
    confirm(&plan.describe(), "CHANGE")?;
    sudo(&["-v"])?;
    let next = Scheduler::read(input)?;
    if next.disk != disk
        || next.current != current
        || next.disk != plan.disk
        || next.current != plan.current
    {
        return Err("The disk or scheduler changed. Review it again.".into());
    }
    let mut write = Command::new("sudo")
        .args(["-n", "tee", &next.path])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let sent = writeln!(write.stdin.take().unwrap(), "{}", next.name);
    let status = write.wait().map_err(|e| e.to_string())?;
    if sent.is_err()
        || !status.success()
        || !fs::read_to_string(&next.path).is_ok_and(|s| s.contains(&format!("[{}]", next.name)))
    {
        return Err("Could not verify the disk scheduler.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scheduler_paths_and_values_are_constrained() {
        assert_eq!(scheduler_args("nvme0n1 none").unwrap(), ("nvme0n1", "none"));
        for value in [
            "../sda none",
            "sda unknown",
            "sda bfq extra",
            "sda\n bfq",
            " none",
        ] {
            assert!(scheduler_args(value).is_err());
        }
    }
    #[test]
    fn disk_input_is_only_a_canonical_uuid() {
        assert!(check_uuid("00112233-4455-6677-8899-aabbccddeeff").is_ok());
        for v in [
            "/dev/sda",
            "..",
            "--wipe-slot=all",
            "00112233-4455-6677-8899-aabbccddeef/",
            "00112233445566778899aabbccddeeff",
        ] {
            assert!(check_uuid(v).is_err());
        }
    }
    #[test]
    fn swap_requires_a_supported_filesystem_and_spare_space() {
        assert!(enough_space(b"Type Avail\next4 3221225472\n"));
        for df in [
            "",
            "Type Avail\nxfs 3221225471",
            "Type Avail\nbtrfs 4294967296",
            "Type Avail\next4 ?",
        ] {
            assert!(!enough_space(df.as_bytes()));
        }
    }
}
