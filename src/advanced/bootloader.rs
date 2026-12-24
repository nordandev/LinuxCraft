// Made by Nordan
//! Reinstalls a UEFI boot loader that is already on a mounted EFI partition.
//!
//! systemd-boot ESP PARTUUID
//! grub ESP PARTUUID FOLDER
//!
//! ESP is /boot, /boot/efi or /efi. FOLDER is the existing folder in EFI, for example arch.
use crate::{admin::check_uuid, system::available};
use std::{
    env, fs,
    io::{self, ErrorKind, IsTerminal},
    path::Path,
    process::Command,
};

const USAGE: &str = "Enter systemd-boot ESP PARTUUID or grub ESP PARTUUID FOLDER. Use /boot, /boot/efi or /efi as ESP. FOLDER is the GRUB folder in EFI, for example arch. Run lsblk -o NAME,PARTUUID,MOUNTPOINTS to find the PARTUUID.";
const LIMITS: &str = "Firmware boot entries and their order stay unchanged. Kernels, menu entries and other disks are not repaired. Keep live media ready in case the system does not start.";
const EFIVARS: &str = "/sys/firmware/efi/efivars";
const EFI_GLOBAL: &str = "8be4df61-93ca-11d2-aa0d-00e098032b8c";
const ESP_TYPE: &str = "c12a7328-f81f-11d2-ba4b-00a0c93ec93b";
const SYSTEMD_MARK: &str = "#### LoaderInfo: systemd-boot ";

#[derive(Debug, PartialEq)]
struct Target<'a> {
    esp: &'a str,
    uuid: &'a str,
    /// The GRUB folder. `None` selects systemd-boot.
    folder: Option<&'a str>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Systemd,
    /// Arch-based systems. The packaged grub-install writes the EFI file.
    GrubInstall,
    /// Fedora and RHEL family. The signed EFI file comes from the package.
    GrubPackage,
}

struct Plan<'a> {
    kind: Kind,
    esp: &'a str,
    folder: &'a str,
    /// EFI and GRUB names of the architecture.
    arch: (&'static str, &'static str),
    device: String,
    /// The packaged copy, when the package keeps one outside the EFI partition.
    source: Option<String>,
}

fn parse(input: &str) -> Result<Target<'_>, String> {
    let parts: Vec<&str> = input.trim().split(' ').collect();
    let (esp, uuid, folder) = match parts.as_slice() {
        ["systemd-boot", esp, uuid] => (*esp, *uuid, None),
        ["grub", esp, uuid, folder] => (*esp, *uuid, Some(*folder)),
        _ => return Err(USAGE.into()),
    };
    if !matches!(esp, "/boot" | "/boot/efi" | "/efi") {
        return Err(USAGE.into());
    }
    check_uuid(uuid)
        .map_err(|_| "Enter the lower-case GPT PARTUUID of the EFI partition.".to_string())?;
    if let Some(folder) = folder {
        let reserved = ["boot", "systemd", "linux", "microsoft", "apple"];
        if !(1..=32).contains(&folder.len())
            || folder.starts_with('-')
            || !folder
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            || reserved.iter().any(|r| folder.eq_ignore_ascii_case(r))
        {
            return Err("Enter the existing GRUB folder in EFI. Use up to 32 letters, digits, hyphens or underscores. The fallback folder and other systems' folders are not allowed.".into());
        }
    }
    Ok(Target { esp, uuid, folder })
}

struct Mount<'a> {
    device: &'a str,
    root: &'a str,
    kind: &'a str,
    writable: bool,
}

fn mounts<'a>(info: &'a str, point: &str) -> Vec<Mount<'a>> {
    let read_only = |options: &str| options.split(',').any(|option| option == "ro");
    info.lines()
        .filter_map(|line| {
            let (left, right) = line.split_once(" - ")?;
            let left: Vec<&str> = left.split(' ').collect();
            let right: Vec<&str> = right.split(' ').collect();
            if left.len() < 6 || right.len() < 3 || left[4] != point || right[0] == "autofs" {
                return None;
            }
            Some(Mount {
                device: left[2],
                root: left[3],
                kind: right[0],
                writable: !read_only(left[5]) && !read_only(right[2]),
            })
        })
        .collect()
}

/// Returns the major and minor number of the mounted EFI partition.
fn esp_device<'a>(info: &'a str, esp: &str) -> Result<&'a str, String> {
    if mounts(info, "/")
        .iter()
        .any(|m| matches!(m.kind, "overlay" | "squashfs" | "tmpfs" | "erofs"))
    {
        return Err("Live, container and image-based systems are not supported.".into());
    }
    match mounts(info, esp).as_slice() {
        [mount] if mount.kind == "vfat" && mount.root == "/" && mount.writable => Ok(mount.device),
        [] => Err(format!("No filesystem is mounted at {esp}.")),
        _ => Err(format!("{esp} must be a single, writable FAT mount.")),
    }
}

/// Reads one `NAME MAJ:MIN PARTTYPE PARTUUID` row and returns the device path.
fn partition(row: &str, uuid: &str, device: &str) -> Result<String, String> {
    let fields: Vec<&str> = row.split_whitespace().collect();
    match fields.as_slice() {
        [name, number, kind, found]
            if *number == device && kind.eq_ignore_ascii_case(ESP_TYPE) && *found == uuid =>
        {
            Ok(format!("/dev/{name}"))
        }
        _ => Err(
            "The PARTUUID must belong to a GPT EFI system partition mounted at the given path."
                .into(),
        ),
    }
}

/// An unreadable state counts as enabled. Old firmware has no SecureBoot variable.
fn secure_boot_off(value: io::Result<Vec<u8>>, has_variables: bool) -> bool {
    match value {
        Ok(bytes) => bytes.len() == 5 && bytes[4] == 0,
        Err(error) => error.kind() == ErrorKind::NotFound && has_variables,
    }
}

/// Checks that the package owns this GRUB file and leaves the fallback folder alone.
fn package_source(files: &str, esp: &str, loader: &str) -> Result<Option<String>, String> {
    let target = format!("{esp}/EFI/{loader}");
    let fallback = files
        .lines()
        .any(|file| file.to_ascii_lowercase().contains("/efi/boot/"));
    if fallback || !files.lines().any(|file| file == target) {
        return Err(
            "The GRUB package does not own this EFI file or also writes the fallback loader."
                .into(),
        );
    }
    let suffix = format!("/EFI/{loader}");
    Ok(files
        .lines()
        .find(|file| *file != target && file.ends_with(&suffix))
        .map(str::to_owned))
}

impl Plan<'_> {
    /// The path inside the EFI folder.
    fn loader(&self) -> String {
        let name = if self.kind == Kind::Systemd {
            "systemd-boot"
        } else {
            "grub"
        };
        format!("{}/{name}{}.efi", self.folder, self.arch.0)
    }

    fn config(&self) -> Option<&'static str> {
        match self.kind {
            Kind::Systemd => None,
            Kind::GrubInstall => Some("/boot/grub/grub.cfg"),
            Kind::GrubPackage => Some("/boot/grub2/grub.cfg"),
        }
    }

    fn command(&self) -> Vec<String> {
        let esp = self.esp;
        match self.kind {
            Kind::Systemd => vec![
                "bootctl".into(),
                format!("--esp-path={esp}"),
                "--no-variables".into(),
                "install".into(),
            ],
            Kind::GrubInstall => vec![
                "grub-install".into(),
                format!("--target={}", self.arch.1),
                format!("--efi-directory={esp}"),
                format!("--bootloader-id={}", self.folder),
                "--no-nvram".into(),
            ],
            Kind::GrubPackage => vec![
                "dnf".into(),
                "reinstall".into(),
                format!("grub2-efi-{}", self.arch.0),
            ],
        }
    }

    /// Checks the EFI files. `run` returns the output of a successful read-only command.
    fn inspect(&self, run: impl Fn(&[&str]) -> Option<String>) -> Result<(), String> {
        let efi = format!("{}/EFI", self.esp);
        let list = run(&[
            "find",
            &efi,
            "-mindepth",
            "1",
            "-maxdepth",
            "2",
            "-printf",
            "%y %P\\n",
        ])
        .ok_or_else(|| format!("Could not list {efi}."))?;
        let loader = self.loader();
        let exists = |path: &str| {
            list.lines()
                .filter_map(|line| line.split_once(' '))
                .any(|(kind, name)| kind == "f" && name.eq_ignore_ascii_case(path))
        };
        if !exists(&loader) {
            return Err(format!(
                "{efi}/{loader} does not exist. Only an installed boot loader can be reinstalled."
            ));
        }
        let contains = |text: &str, path: &str| run(&["grep", "-aqF", "-e", text, path]).is_some();
        let Some(config) = self.config() else {
            // bootctl install always replaces the fallback loader.
            let others: Vec<&str> = list
                .lines()
                .filter_map(|line| line.split_once(' '))
                .map(|(_, name)| name)
                .filter(|name| {
                    !name.contains('/')
                        && !["systemd", "boot", "linux"]
                            .iter()
                            .any(|own| name.eq_ignore_ascii_case(own))
                })
                .collect();
            if !others.is_empty() {
                return Err(format!(
                    "Other folders were found in {efi}: {}. bootctl would replace the shared fallback loader.",
                    others.join(", ")
                ));
            }
            if !contains(SYSTEMD_MARK, &format!("{efi}/{loader}")) {
                return Err(format!("{efi}/{loader} is not systemd-boot."));
            }
            let fallback = format!("BOOT/BOOT{}.EFI", self.arch.0.to_ascii_uppercase());
            let taken = list
                .lines()
                .filter_map(|line| line.split_once(' '))
                .any(|(_, name)| name.eq_ignore_ascii_case(&fallback));
            if taken && !contains(SYSTEMD_MARK, &format!("{efi}/{fallback}")) {
                return Err(format!("{efi}/{fallback} belongs to another boot loader."));
            }
            return Ok(());
        };
        if run(&["test", "-s", config]).is_none() {
            return Err(format!("{config} is missing or empty."));
        }
        let folder = config.trim_end_matches("/grub.cfg");
        let uuid = run(&["findmnt", "-nro", "UUID", "--target", folder]).unwrap_or_default();
        let uuid = uuid.trim();
        if uuid.len() < 8 || !uuid.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-') {
            return Err(format!("Could not identify the filesystem of {folder}."));
        }
        // GRUB must already point here, or the folder may belong to another system.
        let linked = if self.kind == Kind::GrubInstall {
            contains(
                &format!("search.fs_uuid {uuid} "),
                &format!("{efi}/{loader}"),
            )
        } else {
            contains(uuid, &format!("{efi}/{}/grub.cfg", self.folder))
        };
        if !linked {
            return Err(format!(
                "GRUB in {efi}/{} does not point to {folder} on this system. GRUB on LVM, RAID or an encrypted boot filesystem is not supported.",
                self.folder
            ));
        }
        Ok(())
    }
}

fn read(args: &[&str]) -> Option<String> {
    let output = Command::new(args[0])
        .args(&args[1..])
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

fn read_as_root(args: &[&str]) -> Option<String> {
    read(&[&["sudo"][..], args].concat())
}

fn sudo(args: &[String]) -> Result<(), String> {
    let status = Command::new("sudo")
        .args(args)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("sudo {} failed ({status}).", args.join(" ")));
    }
    Ok(())
}

fn prepare(input: &str) -> Result<Plan<'_>, String> {
    let target = parse(input)?;
    let arch = match env::consts::ARCH {
        "x86_64" => ("x64", "x86_64-efi"),
        "aarch64" => ("aa64", "arm64-efi"),
        _ => return Err("Only x86_64 and ARM64 are supported.".into()),
    };
    if !fs::read_to_string("/sys/firmware/efi/fw_platform_size").is_ok_and(|s| s.trim() == "64") {
        return Err("Start the installed system in 64-bit UEFI mode first.".into());
    }
    if Path::new("/run/ostree-booted").exists() {
        return Err("Image-based systems manage their own boot loader.".into());
    }
    if let Some(tool) = ["sudo", "find", "findmnt", "grep", "lsblk", "cmp"]
        .into_iter()
        .find(|tool| !available(tool))
    {
        return Err(format!("Could not find {tool} in PATH."));
    }

    // Opening the folder mounts an automounted EFI partition.
    let _ = fs::read_dir(target.esp);
    let info = fs::read_to_string("/proc/self/mountinfo").map_err(|e| e.to_string())?;
    let device = esp_device(&info, target.esp)?;
    let link = format!("/dev/disk/by-partuuid/{}", target.uuid);
    let columns = "NAME,MAJ:MIN,PARTTYPE,PARTUUID";
    let row = read(&["lsblk", "-dnro", columns, &link]).unwrap_or_default();
    let device = partition(&row, target.uuid, device)?;

    let mut plan = Plan {
        kind: Kind::Systemd,
        esp: target.esp,
        folder: target.folder.unwrap_or("systemd"),
        arch,
        device,
        source: None,
    };
    if target.folder.is_none() {
        let source = format!("/usr/lib/systemd/boot/efi/systemd-boot{}.efi", arch.0);
        if !available("bootctl") || !Path::new(&source).is_file() {
            return Err("bootctl or its packaged systemd-boot file is missing.".into());
        }
    } else if read(&["pacman", "-Qqo", "/usr/bin/grub-install"])
        .is_some_and(|owner| owner.trim() == "grub")
    {
        plan.kind = Kind::GrubInstall;
        if !Path::new(&format!("/usr/lib/grub/{}/moddep.lst", arch.1)).is_file() {
            return Err("The GRUB package has no files for this UEFI platform.".into());
        }
    } else if available("dnf")
        && let Some(files) = read(&["rpm", "-ql", &format!("grub2-efi-{}", arch.0)])
    {
        plan.kind = Kind::GrubPackage;
        plan.source = package_source(&files, plan.esp, &plan.loader())?;
    } else {
        return Err("GRUB reinstallation needs the grub package from an Arch-based system or grub2-efi from a Fedora-based system. On Debian, use Reinstall GRUB in Diagnostics.".into());
    }

    let variable = |name: &str| format!("{EFIVARS}/{name}-{EFI_GLOBAL}");
    if plan.kind != Kind::GrubPackage
        && !secure_boot_off(
            fs::read(variable("SecureBoot")),
            Path::new(&variable("BootCurrent")).exists(),
        )
    {
        return Err("Secure Boot is on or its state could not be read. This tool could install an unsigned boot loader. Use your distribution's signed packages.".into());
    }
    Ok(plan)
}

/// Checks the system and describes the change. Writes nothing and never asks for a password.
pub fn preview(input: &str) -> Result<String, String> {
    let plan = prepare(input)?;
    let loader = format!("{}/EFI/{}", plan.esp, plan.loader());
    let denied = |e: io::Error| e.kind() == ErrorKind::PermissionDenied;
    let hidden = fs::File::open(&loader).is_err_and(denied)
        || plan
            .config()
            .is_some_and(|config| fs::metadata(config).is_err_and(denied));
    let checks = if hidden {
        "The boot files have not been checked because your account cannot read them. The check runs with sudo after you confirm and stops before any change if something does not match."
    } else {
        plan.inspect(read)?;
        "The installed boot loader matches this system."
    };
    let effect = match plan.kind {
        Kind::Systemd => {
            "Replaces systemd-boot and its fallback copy with the packaged version. If you use your own Secure Boot keys, sign both files again before you turn Secure Boot on."
        }
        Kind::GrubInstall => {
            "Replaces the GRUB EFI file and the modules in /boot/grub. Custom grub-install options are not kept. The fallback loader stays unchanged. If you use your own Secure Boot keys, sign the file again before you turn Secure Boot on."
        }
        Kind::GrubPackage => {
            "Reinstalls the signed GRUB package. DNF asks before it continues and may need a network connection. It can rewrite the short grub.cfg in the EFI folder. Shim and the fallback loader stay unchanged."
        }
    };
    let id = parse(input)?.uuid;
    Ok(format!(
        "Boot loader: {loader}\nPartition: {} mounted at {}\nPARTUUID: {id}\n\n{effect}\n{LIMITS}\n\n{checks}\n\nsudo {}",
        plan.device,
        plan.esp,
        plan.command().join(" ")
    ))
}

/// Call from a terminal after the preview is rechecked and the user has typed the confirmation.
pub fn apply(input: &str) -> Result<(), String> {
    if !io::stdin().is_terminal() {
        return Err("Changes require an interactive terminal.".into());
    }
    prepare(input)?;
    sudo(&["-v".to_string()])?;
    // The password prompt can stay open for a long time, so check again.
    let plan = prepare(input)?;
    plan.inspect(read_as_root)?;
    sudo(&plan.command()).map_err(|e| format!("{e} Check the boot loader before you restart."))?;
    let target = format!("{}/EFI/{}", plan.esp, plan.loader());
    plan.inspect(read_as_root)
        .and_then(|()| match &plan.source {
            // Newer Fedora packages ignore a failed copy to the EFI partition.
            Some(source) if read_as_root(&["cmp", "-s", source, &target]).is_none() => {
                Err(format!("{target} differs from the packaged file."))
            }
            _ => Ok(()),
        })
        .map_err(|e| {
            format!(
                "The command finished, but the final check failed. {e} Fix this before you restart."
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "0a1b2c3d-1111-2222-3333-444455556666";
    const FS: &str = "9f8e7d6c-1111-2222-3333-444455556666";

    fn plan(kind: Kind) -> Plan<'static> {
        Plan {
            kind,
            esp: "/efi",
            folder: match kind {
                Kind::Systemd => "systemd",
                Kind::GrubInstall => "arch",
                Kind::GrubPackage => "fedora",
            },
            arch: ("x64", "x86_64-efi"),
            device: "/dev/sda1".into(),
            source: None,
        }
    }

    /// Fakes the read-only tools. `texts` lists which file contains which text.
    fn check(kind: Kind, list: &str, texts: &[(&str, &str)]) -> Result<(), String> {
        plan(kind).inspect(|args| match args {
            ["find", "/efi/EFI", ..] => Some(list.into()),
            ["test", "-s", _] => Some(String::new()),
            ["findmnt", ..] => Some(format!("{FS}\n")),
            ["grep", "-aqF", "-e", text, path] => texts
                .iter()
                .any(|(file, content)| file == path && content.contains(text))
                .then(String::new),
            _ => panic!("Unexpected command {args:?}"),
        })
    }

    #[test]
    fn input_names_every_part_of_the_target() {
        assert_eq!(
            parse(&format!("grub /boot/efi {UUID} fedora")),
            Ok(Target {
                esp: "/boot/efi",
                uuid: UUID,
                folder: Some("fedora")
            })
        );
        assert!(parse(&format!("systemd-boot /boot {UUID}")).is_ok());
        for bad in [
            String::new(),
            "grub".into(),
            format!("grub /efi {UUID}"),
            format!("systemd-boot /efi {UUID} systemd"),
            format!("systemd-boot /mnt/efi {UUID}"),
            format!("systemd-boot /efi/../boot {UUID}"),
            format!("systemd-boot /efi {}", UUID.to_uppercase()),
            format!("systemd-boot  /efi {UUID}"),
            format!("refind /efi {UUID}"),
            format!("grub /efi {UUID} BOOT"),
            format!("grub /efi {UUID} Microsoft"),
            format!("grub /efi {UUID} --removable"),
            format!("grub /efi {UUID} ../arch"),
            format!("grub /efi {UUID} arch\nx"),
            format!("grub /efi {UUID} {}", "a".repeat(33)),
        ] {
            assert!(parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn requires_one_writable_fat_mount() {
        let root = "20 1 8:2 / / rw,relatime shared:1 - ext4 /dev/sda2 rw\n";
        let auto = "30 20 0:40 / /efi rw shared:2 - autofs systemd-1 rw,fd=1\n";
        let esp = "31 30 8:1 / /efi rw,nosuid - vfat /dev/sda1 rw,errors=remount-ro\n";
        assert_eq!(esp_device(&format!("{root}{auto}{esp}"), "/efi"), Ok("8:1"));
        for bad in [
            root.to_string(),
            format!("{root}{auto}"),
            format!("{root}{esp}{esp}"),
            format!("{root}{}", esp.replace("rw,nosuid", "ro,nosuid")),
            format!("{root}{}", esp.replace("rw,errors", "ro,errors")),
            format!("{root}{}", esp.replace("vfat", "ext4")),
            format!("{root}{}", esp.replace("8:1 / ", "8:1 /sub ")),
            format!("{}{esp}", root.replace("ext4", "overlay")),
        ] {
            assert!(esp_device(&bad, "/efi").is_err(), "{bad}");
        }
    }

    #[test]
    fn partition_must_match_mount_type_and_uuid() {
        let row = format!("nvme0n1p1 259:1 {ESP_TYPE} {UUID}\n");
        assert_eq!(partition(&row, UUID, "259:1"), Ok("/dev/nvme0n1p1".into()));
        assert!(partition(&row, UUID, "8:1").is_err());
        assert!(partition(&row, FS, "259:1").is_err());
        assert!(partition(&row.replace(ESP_TYPE, "0xef"), UUID, "259:1").is_err());
        assert!(partition("", UUID, "259:1").is_err());
    }

    #[test]
    fn unknown_secure_boot_state_counts_as_enabled() {
        let error = |kind: ErrorKind| Err(io::Error::from(kind));
        assert!(secure_boot_off(Ok(vec![6, 0, 0, 0, 0]), true));
        assert!(secure_boot_off(error(ErrorKind::NotFound), true));
        assert!(!secure_boot_off(Ok(vec![6, 0, 0, 0, 1]), true));
        assert!(!secure_boot_off(Ok(vec![]), true));
        assert!(!secure_boot_off(error(ErrorKind::NotFound), false));
        assert!(!secure_boot_off(error(ErrorKind::PermissionDenied), true));
    }

    #[test]
    fn systemd_boot_never_replaces_a_foreign_fallback() {
        let own = "d systemd\nf systemd/systemd-bootx64.efi\nd Linux\nd BOOT\n";
        let both = format!("{own}f BOOT/BOOTX64.EFI\n");
        let mark = "#### LoaderInfo: systemd-boot 258 ####";
        let loader = ("/efi/EFI/systemd/systemd-bootx64.efi", mark);
        let fallback = ("/efi/EFI/BOOT/BOOTX64.EFI", mark);
        let check = |list: &str, texts: &[_]| check(Kind::Systemd, list, texts);
        assert_eq!(check(own, &[loader]), Ok(()));
        assert_eq!(check(&both, &[loader, fallback]), Ok(()));
        assert!(check(&both, &[loader]).is_err());
        assert!(check(own, &[]).is_err());
        assert!(check("d BOOT\n", &[loader]).is_err());
        assert!(
            check(&format!("{both}d Microsoft\n"), &[loader, fallback])
                .is_err_and(|e| e.contains("Microsoft"))
        );
    }

    #[test]
    fn grub_must_already_point_to_this_system() {
        let core = format!("search.fs_uuid {FS} root ");
        let list = "d Microsoft\nd arch\nf arch/grubx64.efi\n";
        let file = "/efi/EFI/arch/grubx64.efi";
        assert_eq!(
            check(Kind::GrubInstall, list, &[(file, core.as_str())]),
            Ok(())
        );
        assert!(check(Kind::GrubInstall, list, &[(file, "search.fs_uuid other ")]).is_err());
        assert!(check(Kind::GrubInstall, "d arch\n", &[(file, core.as_str())]).is_err());

        let list = "d fedora\nf fedora/grubx64.efi\n";
        let stub = "/efi/EFI/fedora/grub.cfg";
        assert_eq!(check(Kind::GrubPackage, list, &[(stub, FS)]), Ok(()));
        assert!(check(Kind::GrubPackage, list, &[(stub, UUID)]).is_err());
    }

    #[test]
    fn package_must_own_the_target_and_skip_the_fallback() {
        let target = "/boot/efi/EFI/fedora/grubx64.efi";
        let source = "/usr/lib/efi/grub2/2.12-1/EFI/fedora/grubx64.efi";
        let find = |files: &str| package_source(files, "/boot/efi", "fedora/grubx64.efi");
        assert_eq!(find(target), Ok(None));
        assert_eq!(
            find(&format!("{source}\n{target}")),
            Ok(Some(source.into()))
        );
        assert!(find(source).is_err());
        assert!(find(&format!("{target}\n/boot/efi/EFI/BOOT/BOOTX64.EFI")).is_err());
    }

    #[test]
    fn commands_keep_firmware_entries_and_checks() {
        for (kind, expected) in [
            (
                Kind::Systemd,
                "bootctl --esp-path=/efi --no-variables install",
            ),
            (
                Kind::GrubInstall,
                "grub-install --target=x86_64-efi --efi-directory=/efi --bootloader-id=arch --no-nvram",
            ),
            (Kind::GrubPackage, "dnf reinstall grub2-efi-x64"),
        ] {
            assert_eq!(plan(kind).command().join(" "), expected);
        }
    }
}
