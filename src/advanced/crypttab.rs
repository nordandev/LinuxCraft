// Made by Nordan
//! Boot unlocking of one data disk that already has a TPM2 token with a PIN.
//! Input: a mapping name and a LUKS2 UUID, separated by one space.
use crate::{admin, cli, system::available};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const TABLE: &str = "/etc/crypttab";
const INITRD_TABLE: &str = "/etc/crypttab.initramfs";
const TOOLS: &[&str] = &[
    "lsblk",
    "systemctl",
    "cat",
    "test",
    "mktemp",
    "cp",
    "tee",
    "sync",
    "mv",
    "ln",
    "rm",
];
const MAX_SIZE: u64 = 64 * 1024;
const CHANGED: &str = "The disk or /etc/crypttab changed. Review it again.";

type Resolve<'a> = &'a dyn Fn(&str) -> Option<PathBuf>;

#[derive(Debug, PartialEq)]
struct Volume {
    path: String,
    mapper: String,
    fs: String,
    fs_uuid: String,
}

#[derive(Debug, PartialEq)]
struct Edit {
    before: Option<String>,
    after: String,
    content: String,
}

#[derive(Debug, PartialEq)]
struct Review {
    name: String,
    uuid: String,
    volume: Volume,
    device: PathBuf,
    exists: bool,
    /// None when only root can read the table.
    edit: Option<Edit>,
}

fn parse(input: &str) -> Result<(&str, &str), String> {
    let (name, uuid) = input
        .split_once(' ')
        .ok_or("Enter a mapping name and the LUKS2 UUID, separated by one space.")?;
    admin::check_uuid(uuid)?;
    if name.len() > 64
        || !name.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        || matches!(name, "control" | "root" | "usr" | "boot" | "swap" | "none")
    {
        return Err("Use up to 64 letters, digits, hyphens or underscores for the name. System names are reserved.".into());
    }
    Ok((name, uuid))
}

fn text<'a>(node: &'a Value, key: &str) -> &'a str {
    node[key].as_str().unwrap_or_default()
}

fn walk<'a>(nodes: &'a Value, all: &mut Vec<&'a Value>) {
    for node in nodes.as_array().into_iter().flatten() {
        all.push(node);
        walk(&node["children"], all);
    }
}

fn system_mount(target: &str) -> bool {
    let path = Path::new(target);
    matches!(target, "/" | "[SWAP]")
        || !path.starts_with("/run/media")
            && [
                "/boot", "/efi", "/usr", "/etc", "/var", "/nix", "/gnu", "/sysroot", "/ostree",
                "/root", "/run", "/tmp", "/opt", "/bin", "/sbin", "/lib", "/lib64",
            ]
            .iter()
            .any(|dir| path.starts_with(dir))
}

/// Finds an unlocked volume that directly holds one ordinary filesystem.
fn volume(tree: &Value, uuid: &str) -> Result<Volume, String> {
    let mut all = Vec::new();
    walk(&tree["blockdevices"], &mut all);
    let found: BTreeMap<_, _> = all
        .iter()
        .filter(|n| text(n, "uuid") == uuid)
        .map(|n| (text(n, "path"), *n))
        .collect();
    let (Some((path, luks)), 1) = (found.first_key_value(), found.len()) else {
        return Err("Expected exactly one connected disk with this UUID.".into());
    };
    if text(luks, "fstype") != "crypto_LUKS"
        || text(luks, "fsver") != "2"
        || !matches!(text(luks, "type"), "disk" | "part")
        || !path.starts_with("/dev/")
    {
        return Err("Expected a LUKS2 volume on a disk or partition.".into());
    }
    let children = luks["children"].as_array().map_or(&[][..], Vec::as_slice);
    let [inner] = children else {
        return Err("Unlock the disk first so LinuxCraft can check what it contains.".into());
    };
    let (fs, fs_uuid) = (text(inner, "fstype"), text(inner, "uuid"));
    if text(inner, "type") != "crypt"
        || inner["children"].as_array().is_some_and(|c| !c.is_empty())
        || !matches!(
            fs,
            "ext2" | "ext3" | "ext4" | "xfs" | "btrfs" | "f2fs" | "exfat" | "vfat" | "ntfs"
        )
        || fs_uuid.is_empty()
    {
        return Err("Only a volume with one ordinary filesystem is supported. LVM, RAID, ZFS and swap need manual setup.".into());
    }
    // Every member of a multi-device filesystem has the same UUID.
    for node in all.iter().filter(|n| text(n, "uuid") == fs_uuid) {
        let mounts = node["mountpoints"]
            .as_array()
            .ok_or("Could not read mount points.")?;
        if let Some(target) = mounts
            .iter()
            .filter_map(Value::as_str)
            .find(|m| system_mount(m))
        {
            return Err(format!(
                "This volume is used by the system at {target}. Only data disks are supported."
            ));
        }
    }
    Ok(Volume {
        path: (*path).to_owned(),
        mapper: text(inner, "path").to_owned(),
        fs: fs.to_owned(),
        fs_uuid: fs_uuid.to_owned(),
    })
}

fn spec_path(spec: &str) -> Option<String> {
    for (tag, dir) in [
        ("UUID=", "uuid"),
        ("LABEL=", "label"),
        ("PARTUUID=", "partuuid"),
        ("PARTLABEL=", "partlabel"),
    ] {
        if let Some(value) = spec.strip_prefix(tag) {
            return Some(format!("/dev/disk/by-{dir}/{value}"));
        }
    }
    spec.starts_with('/').then(|| spec.to_owned())
}

fn rows(table: &str) -> impl Iterator<Item = (usize, Vec<&str>)> {
    table
        .lines()
        .enumerate()
        .map(|(i, line)| (i, line.split_ascii_whitespace().collect::<Vec<_>>()))
        .filter(|(_, f)| f.first().is_some_and(|s| !s.starts_with('#')))
}

fn check_fstab(
    table: &str,
    volume: &Volume,
    mapper: &Path,
    resolve: Resolve,
) -> Result<(), String> {
    for (i, fields) in rows(table) {
        let [source, target, rest @ ..] = &fields[..] else {
            return Err(format!("Check line {} of /etc/fstab first.", i + 1));
        };
        if !system_mount(target) && !rest.iter().any(|f| f.contains("x-initrd.")) {
            continue;
        }
        let source = source.replace(['"', '\''], "");
        let Some(path) = spec_path(&source) else {
            continue;
        };
        if source
            .strip_prefix("UUID=")
            .is_some_and(|id| id.eq_ignore_ascii_case(&volume.fs_uuid))
        {
            return Err(format!("/etc/fstab uses this volume for {target}."));
        }
        match resolve(&path) {
            Some(found) if found != mapper => {}
            Some(_) => return Err(format!("/etc/fstab uses this volume for {target}.")),
            None => {
                return Err(format!(
                    "Could not identify the /etc/fstab device for {target}."
                ));
            }
        }
    }
    Ok(())
}

fn check_cmdline(line: &str, uuid: &str) -> Result<(), String> {
    // A luks.uuid= or luks.name= option makes systemd skip unlisted crypttab entries.
    if line.to_ascii_lowercase().contains(uuid)
        || line
            .split_ascii_whitespace()
            .any(|s| s.starts_with("luks=") || s.starts_with("luks."))
    {
        return Err(
            "Kernel options control disk unlocking on this system. Set it up manually.".into(),
        );
    }
    Ok(())
}

fn same_device(
    spec: &str,
    line: usize,
    uuid: &str,
    device: &Path,
    resolve: Resolve,
) -> Result<bool, String> {
    if let Some(id) = spec.strip_prefix("UUID=")
        && !id.contains(['"', '\''])
    {
        return Ok(id.eq_ignore_ascii_case(uuid));
    }
    spec_path(spec)
        .and_then(|path| resolve(&path))
        .map(|path| path == device)
        .ok_or_else(|| {
            format!(
                "Could not identify the device on crypttab line {}. Connect it or check the line first.",
                line + 1
            )
        })
}

fn check_initrd(table: &str, uuid: &str, device: &Path, resolve: Resolve) -> Result<(), String> {
    for (i, fields) in rows(table) {
        let spec = fields.get(1).copied().unwrap_or_default();
        if same_device(spec, i, uuid, device, resolve)? {
            return Err(format!("{INITRD_TABLE} already unlocks this disk."));
        }
    }
    Ok(())
}

fn check_options(options: &str) -> Result<(), String> {
    for option in options.split(',') {
        if option == "tpm2-device=auto" {
            return Err("This disk is already set up for TPM2 unlocking in /etc/crypttab.".into());
        }
        let known = match option.split_once('=') {
            Some((key, value)) => {
                !value.is_empty()
                    && matches!(
                        key,
                        "timeout" | "tries" | "token-timeout" | "x-systemd.device-timeout"
                    )
            }
            None => matches!(
                option,
                "luks"
                    | "nofail"
                    | "discard"
                    | "_netdev"
                    | "readonly"
                    | "read-only"
                    | "no-read-workqueue"
                    | "no-write-workqueue"
                    | "same-cpu-crypt"
                    | "submit-from-crypt-cpus"
            ),
        };
        if !known {
            return Err(format!(
                "The existing crypttab option \"{option}\" needs manual setup."
            ));
        }
    }
    Ok(())
}

fn edit(
    table: &str,
    name: &str,
    uuid: &str,
    device: &Path,
    resolve: Resolve,
) -> Result<Edit, String> {
    if table.len() as u64 > MAX_SIZE
        || table
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
    {
        return Err("/etc/crypttab is too large or contains control characters.".into());
    }
    let mut names = HashSet::new();
    let mut found = None;
    for (i, fields) in rows(table) {
        if !(2..=4).contains(&fields.len()) {
            return Err(format!("Check line {} of /etc/crypttab first.", i + 1));
        }
        if !names.insert(fields[0]) {
            return Err(format!("/etc/crypttab lists {} more than once.", fields[0]));
        }
        let same = same_device(fields[1], i, uuid, device, resolve)?;
        if same && fields[0] != name {
            return Err(format!(
                "/etc/crypttab already names this disk {}. Enter that name.",
                fields[0]
            ));
        }
        if !same && fields[0] == name {
            return Err(format!("/etc/crypttab uses {name} for another disk."));
        }
        if same {
            if !matches!(fields.get(2), None | Some(&("none" | "-"))) {
                return Err("This disk already uses a key file. Set up TPM2 manually.".into());
            }
            if let Some(options) = fields.get(3) {
                check_options(options)?;
            }
            found = Some((i, fields.len()));
        }
    }
    let Some((row, count)) = found else {
        let after = format!("{name} UUID={uuid} none luks,nofail,tpm2-device=auto");
        let gap = if table.is_empty() || table.ends_with('\n') {
            ""
        } else {
            "\n"
        };
        return Ok(Edit {
            before: None,
            content: format!("{table}{gap}{after}\n"),
            after,
        });
    };
    let mut lines: Vec<_> = table.split('\n').map(str::to_owned).collect();
    let before = lines[row].clone();
    let after = before.trim_end().to_owned()
        + match count {
            2 => " none tpm2-device=auto",
            3 => " tpm2-device=auto",
            _ => ",tpm2-device=auto",
        };
    lines[row].clone_from(&after);
    Ok(Edit {
        before: Some(before),
        after,
        content: lines.join("\n"),
    })
}

/// Requires one TPM2 token with a PIN and a separate passphrase or recovery key.
fn token_id(header: &Value) -> Result<String, String> {
    let (Some(tokens), Some(slots)) =
        (header["tokens"].as_object(), header["keyslots"].as_object())
    else {
        return Err("Could not read the LUKS2 header.".into());
    };
    let linked = |token: &Value| -> Vec<String> {
        let list = token["keyslots"].as_array().into_iter().flatten();
        list.filter_map(Value::as_str).map(str::to_owned).collect()
    };
    let mut tpm = tokens
        .iter()
        .filter(|(_, t)| text(t, "type") == "systemd-tpm2");
    let (Some((id, token)), None) = (tpm.next(), tpm.next()) else {
        return Err("Expected exactly one TPM2 enrollment on this disk.".into());
    };
    let used = linked(token);
    if token["tpm2-pin"] != true
        || !token["tpm2-pcrs"]
            .as_array()
            .is_some_and(|pcrs| pcrs.iter().any(|p| p == 7))
        || used.is_empty()
        || !used.iter().all(|slot| slots.contains_key(slot))
    {
        return Err(
            "The TPM2 enrollment must use a PIN and PCR 7. Enroll the disk again with LinuxCraft."
                .into(),
        );
    }
    let bound: HashSet<_> = tokens
        .values()
        .filter(|t| text(t, "type") != "systemd-recovery")
        .flat_map(linked)
        .collect();
    if slots.keys().all(|slot| bound.contains(slot)) {
        return Err("Add a recovery passphrase before setting up boot unlocking.".into());
    }
    Ok(id.clone())
}

fn supported(version: &str) -> bool {
    let words = || version.split_ascii_whitespace();
    words()
        .nth(1)
        .and_then(|v| v.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok())
        .is_some_and(|v: u32| v >= 251)
        && ["+TPM2", "+LIBCRYPTSETUP"]
            .iter()
            .all(|flag| words().any(|w| w == *flag))
}

fn run(program: &str, args: &[&str]) -> Result<String, String> {
    let out = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "{} failed ({}). {}",
            if program == "sudo" { args[0] } else { program },
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    String::from_utf8(out.stdout).map_err(|_| format!("{program} returned invalid text."))
}

/// Checks that a table is an ordinary file that only root can change.
fn exists(path: &str) -> Result<bool, String> {
    let meta = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        other => other.map_err(|e| format!("{path}: {e}"))?,
    };
    #[cfg(unix)]
    let private = {
        use std::os::unix::fs::MetadataExt;
        meta.uid() == 0 && meta.mode() & 0o022 == 0 && meta.nlink() == 1
    };
    #[cfg(not(unix))]
    let private = false;
    if !meta.is_file() || meta.len() > MAX_SIZE || !private {
        return Err(format!(
            "{path} must be a small regular file that only root can change."
        ));
    }
    Ok(true)
}

fn read_user(path: &str) -> Result<Option<String>, String> {
    if !exists(path)? {
        return Ok(Some(String::new()));
    }
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Ok(None),
        other => other.map(Some).map_err(|e| format!("{path}: {e}")),
    }
}

fn read_root(path: &str) -> Result<String, String> {
    if exists(path)? {
        run("sudo", &["cat", "--", path])
    } else {
        Ok(String::new())
    }
}

fn resolve(path: &str) -> Option<PathBuf> {
    fs::canonicalize(path).ok()
}

fn key_files(name: &str) -> [String; 2] {
    ["/etc", "/run"].map(|dir| format!("{dir}/cryptsetup-keys.d/{name}.key"))
}

fn review(input: &str) -> Result<Review, String> {
    let (name, uuid) = parse(input)?;
    if !admin::has_tpm() || !TOOLS.iter().copied().all(available) {
        return Err("TPM2 hardware or required tools unavailable.".into());
    }
    if !Path::new("/run/systemd/system").is_dir()
        || !Path::new("/usr/lib/systemd/system-generators/systemd-cryptsetup-generator").is_file()
        || !supported(&run("systemctl", &["--version"])?)
    {
        return Err("Requires systemd 251 or newer with TPM2 and cryptsetup support.".into());
    }
    let read = |path: &str| fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));
    check_cmdline(&read("/proc/cmdline")?, uuid)?;
    let tree = run(
        "lsblk",
        &["-J", "-o", "PATH,TYPE,UUID,FSTYPE,FSVER,MOUNTPOINTS"],
    )?;
    let tree = serde_json::from_str(&tree).map_err(|e| format!("lsblk: {e}"))?;
    let volume = volume(&tree, uuid)?;
    let device = resolve(&volume.path).ok_or(CHANGED)?;
    let mapper = resolve(&volume.mapper).ok_or(CHANGED)?;
    if resolve(&format!("/dev/disk/by-uuid/{uuid}")).as_ref() != Some(&device) {
        return Err(CHANGED.into());
    }
    if resolve(&format!("/dev/mapper/{name}")).is_some_and(|p| p != mapper) {
        return Err(format!("Another open device uses the name {name}."));
    }
    check_fstab(&read("/etc/fstab")?, &volume, &mapper, &resolve)?;
    for path in key_files(name) {
        if Path::new(&path).exists() {
            return Err(format!("{path} already unlocks this name."));
        }
    }
    if let Some(table) = read_user(INITRD_TABLE)? {
        check_initrd(&table, uuid, &device, &resolve)?;
    }
    let edit = read_user(TABLE)?
        .map(|table| edit(&table, name, uuid, &device, &resolve))
        .transpose()?;
    Ok(Review {
        name: name.to_owned(),
        uuid: uuid.to_owned(),
        volume,
        device,
        exists: exists(TABLE)?,
        edit,
    })
}

fn describe_edit(edit: &Edit) -> String {
    match &edit.before {
        Some(before) => format!("Replace this line:\n{before}\n\nWith:\n{}", edit.after),
        None => format!("Add this line:\n{}", edit.after),
    }
}

impl Review {
    fn describe(&self) -> String {
        let change = self.edit.as_ref().map_or_else(
            || "Only root can read this file. After sudo, LinuxCraft shows the exact change and asks again.".into(),
            describe_edit,
        );
        let backup = if self.exists {
            "LinuxCraft saves a copy next to the file and does not delete it."
        } else {
            "The file does not exist yet and will be created."
        };
        format!(
            "High risk. Asks for the TPM2 PIN at startup to unlock one data disk.\n\nDisk: {} ({})\nUUID: {}\nName: {}\nFile: {TABLE}\n\n{change}\n\n{backup}\n\nBefore writing, LinuxCraft uses sudo to check the enrollment and asks for the PIN. A wrong PIN counts toward the TPM lockout limit. The change takes effect at the next start. Key slots, the root disk, the boot loader and the initramfs stay unchanged.\n\nKeep the recovery passphrase. systemd asks for it if TPM2 unlocking fails. Mounting is separate: a required mount in /etc/fstab can still stop startup if the disk stays locked. With nofail, startup does not wait for the PIN.",
            self.volume.path, self.volume.fs, self.uuid, self.name
        )
    }
}

/// Reviews the change without root access and without changing anything.
pub fn preview(input: &str) -> Result<String, String> {
    review(input).map(|r| r.describe())
}

fn temporary(kind: &str) -> Result<String, String> {
    let prefix = format!("{TABLE}.linuxcraft-{kind}-");
    let made = run("sudo", &["mktemp", &format!("{prefix}XXXXXXXX")])?;
    let path = made.trim_end();
    match path.strip_prefix(&prefix) {
        Some(end) if end.len() == 8 && end.bytes().all(|b| b.is_ascii_alphanumeric()) => {
            Ok(path.to_owned())
        }
        _ => Err("Could not create a file in /etc.".into()),
    }
}

fn write_root(path: &str, content: &str) -> Result<(), String> {
    let mut tee = Command::new("sudo")
        .args(["tee", "--", path])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let sent = tee.stdin.take().unwrap().write_all(content.as_bytes());
    let status = tee.wait().map_err(|e| e.to_string())?;
    if sent.is_err() || !status.success() || run("sudo", &["cat", "--", path])? != content {
        return Err(format!("Could not write {path}."));
    }
    run("sudo", &["sync", "--", path]).map(drop)
}

fn copy_table(to: &str) -> Result<(), String> {
    run("sudo", &["cp", "--preserve=all", "-T", "--", TABLE, to]).map(drop)
}

/// Runs privileged checks, then replaces the table. The caller has shown
/// `preview` and received typed confirmation.
pub fn apply(input: &str) -> Result<(), String> {
    if !io::stdin().is_terminal() {
        return Err("Changes require an interactive terminal.".into());
    }
    let plan = review(input)?;
    let sudo = |args: &[&str]| {
        Command::new("sudo")
            .args(args)
            .status()
            .is_ok_and(|s| s.success())
    };
    if !sudo(&["-v"]) {
        return Err("Could not authorize the change.".into());
    }
    let table = read_root(TABLE)?;
    let edit = edit(&table, &plan.name, &plan.uuid, &plan.device, &resolve)?;
    if plan.edit.as_ref().is_some_and(|shown| *shown != edit) {
        return Err(CHANGED.into());
    }
    check_initrd(
        &read_root(INITRD_TABLE)?,
        &plan.uuid,
        &plan.device,
        &resolve,
    )?;
    for path in key_files(&plan.name) {
        run("sudo", &["test", "!", "-e", &path])
            .map_err(|_| format!("{path} exists or could not be checked."))?;
    }
    let disk = plan.volume.path.as_str();
    if run("sudo", &["cryptsetup", "luksUUID", disk])?.trim() != plan.uuid {
        return Err(CHANGED.into());
    }
    let dump = ["cryptsetup", "luksDump", "--dump-json-metadata", disk];
    let header = run("sudo", &dump)?;
    let parsed = serde_json::from_str(&header).map_err(|e| format!("LUKS2 header: {e}"))?;
    let token = token_id(&parsed)?;

    if plan.edit.is_none() {
        println!("{TABLE}\n\n{}", describe_edit(&edit));
        if cli::prompt("\nType APPLY to proceed > ")?.as_deref() != Some("APPLY") {
            return Err("Cancelled. No files changed.".into());
        }
    }
    println!("\nEnter the TPM2 PIN to test this disk. Nothing is unlocked or changed by the test.");
    if !sudo(&[
        "cryptsetup",
        "open",
        "--type",
        "luks2",
        "--test-passphrase",
        "--token-only",
        "--token-id",
        &token,
        "--tries",
        "1",
        disk,
    ]) {
        return Err("The TPM2 PIN test failed. No files changed. Check the PIN and that cryptsetup has the systemd TPM2 plugin.".into());
    }
    if review(input)? != plan || run("sudo", &dump)? != header {
        return Err(CHANGED.into());
    }

    let mut restore = format!("sudo rm {TABLE}");
    if plan.exists {
        let backup = temporary("backup")?;
        copy_table(&backup)?;
        if run("sudo", &["cat", "--", &backup])? != table {
            return Err(format!(
                "Could not verify the backup {backup}. {TABLE} is unchanged."
            ));
        }
        run("sudo", &["sync", "--", &backup])?;
        println!("Backup: {backup}");
        restore = format!("sudo cp --preserve=all {backup} {TABLE}");
    }
    let staged = temporary("new")?;
    let result = replace(&plan, &table, &edit.content, &staged);
    let cleaned = run("sudo", &["rm", "-f", "--", &staged]);
    result?;
    if read_root(TABLE).ok().as_ref() != Some(&edit.content) {
        return Err(format!(
            "Could not verify {TABLE}. Before restarting, undo the change with:\n{restore}"
        ));
    }
    if cleaned.is_err() || run("sudo", &["sync", "--", "/etc"]).is_err() {
        println!("Could not finish cleanup. Check for {staged} and run sync before restarting.");
    }
    println!("Boot unlocking is set up for the next start. To undo it:\n{restore}");
    Ok(())
}

fn replace(plan: &Review, table: &str, content: &str, staged: &str) -> Result<(), String> {
    if plan.exists {
        copy_table(staged)?;
    }
    write_root(staged, content)?;
    if exists(TABLE)? != plan.exists || read_root(TABLE)? != table {
        return Err(CHANGED.into());
    }
    // Both stay within /etc. A link never replaces a file created meanwhile.
    let step = if plan.exists { "mv" } else { "ln" };
    run("sudo", &[step, "-T", "--", staged, TABLE]).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const UUID: &str = "00112233-4455-6677-8899-aabbccddeeff";
    const OTHER: &str = "ffffffff-4455-6677-8899-aabbccddeeff";

    fn fake(path: &str) -> Option<PathBuf> {
        match path {
            "/dev/sdb1" | "/dev/disk/by-partuuid/data" => Some("/dev/sdb1".into()),
            "/dev/mapper/data" | "/dev/disk/by-label/data" => Some("/dev/dm-1".into()),
            "/dev/sda2" | "/dev/disk/by-uuid/root" => Some("/dev/sda2".into()),
            _ => None,
        }
    }

    fn change(table: &str) -> Result<Edit, String> {
        edit(table, "data", UUID, Path::new("/dev/sdb1"), &fake)
    }

    fn tree(mount: Value, fs: &str) -> Value {
        json!({"blockdevices": [
            {"path": "/dev/sda2", "type": "part", "uuid": "root", "fstype": "ext4", "fsver": "1.0", "mountpoints": ["/"]},
            {"path": "/dev/sdb", "type": "disk", "uuid": null, "fstype": null, "fsver": null, "mountpoints": [null], "children": [
                {"path": "/dev/sdb1", "type": "part", "uuid": UUID, "fstype": "crypto_LUKS", "fsver": "2", "mountpoints": [null], "children": [
                    {"path": "/dev/mapper/data", "type": "crypt", "uuid": "inner", "fstype": fs, "fsver": null, "mountpoints": [mount]}
                ]}
            ]}
        ]})
    }

    #[test]
    fn input_is_a_name_and_canonical_uuid() {
        assert_eq!(parse(&format!("data {UUID}")).unwrap(), ("data", UUID));
        for name in [
            "", "-x", "../x", "a b", "root", "control", "a\n", "a,b", "\u{e9}",
        ] {
            assert!(parse(&format!("{name} {UUID}")).is_err(), "{name:?}");
        }
        for input in ["data", UUID, "data /dev/sdb1", &format!("data  {UUID}")] {
            assert!(parse(input).is_err(), "{input:?}");
        }
    }

    #[test]
    fn new_entries_leave_the_rest_unchanged() {
        let line = format!("data UUID={UUID} none luks,nofail,tpm2-device=auto\n");
        assert_eq!(change("").unwrap().content, line);
        let old = format!("# keep\n\nroot\tUUID={OTHER}  none luks,discard");
        assert_eq!(change(&old).unwrap().content, format!("{old}\n{line}"));
    }

    #[test]
    fn existing_entries_only_gain_the_tpm_option() {
        for (device, tail, added) in [
            (format!("UUID={UUID}"), "", " none tpm2-device=auto"),
            ("/dev/sdb1".into(), "  -", " tpm2-device=auto"),
            (
                "PARTUUID=data".into(),
                " none luks,discard,timeout=30",
                ",tpm2-device=auto",
            ),
        ] {
            let old = format!("data\t{device}{tail}");
            let edit = change(&format!("# a\n{old}  \n# b")).unwrap();
            assert_eq!(edit.content, format!("# a\n{old}{added}\n# b"));
            assert!(edit.before.is_some());
        }
    }

    #[test]
    fn ambiguous_tables_are_rejected() {
        for table in [
            "data".into(),
            "a /dev/sda2 none luks extra".into(),
            "a /dev/sda2\na /dev/sda2".into(),
            "a /dev/missing none luks".into(),
            "a LABEL=missing".into(),
            "a UUID=\"x\"".into(),
            "data /dev/sda2 none luks".into(),
            "other /dev/sdb1 none luks".into(),
            format!("data UUID={UUID} none luks\r\n"),
            format!("data UUID={UUID} /etc/key luks"),
            format!("data UUID={UUID}\ndata /dev/sdb1"),
        ] {
            assert!(change(&table).is_err(), "{table:?}");
        }
        for option in [
            "tpm2-device=auto",
            "tpm2-device=/dev/tpmrm0",
            "noauto",
            "headless=true",
            "initramfs",
            "x-initrd.attach",
            "keyscript=/bin/x",
            "fido2-device=auto",
            "swap",
            "timeout=",
            "",
        ] {
            let table = format!("data UUID={UUID} none luks,{option}");
            assert!(change(&table).is_err(), "{option}");
        }
    }

    #[test]
    fn only_unlocked_data_volumes_are_accepted() {
        for mount in [json!(null), json!("/home"), json!("/run/media/me/data")] {
            assert_eq!(
                volume(&tree(mount, "ext4"), UUID).unwrap().path,
                "/dev/sdb1"
            );
        }
        for mount in ["/", "/boot/efi", "/usr", "/var/log", "[SWAP]"] {
            assert!(volume(&tree(json!(mount), "ext4"), UUID).is_err());
        }
        for fs in ["LVM2_member", "swap", "zfs_member", ""] {
            assert!(volume(&tree(json!(null), fs), UUID).is_err());
        }
        assert!(volume(&tree(json!(null), "ext4"), OTHER).is_err());
        let part = "/blockdevices/1/children/0";
        for (key, value) in [
            ("children", json!([])),
            ("fsver", json!("1")),
            ("type", json!("loop")),
        ] {
            let mut bad = tree(json!(null), "ext4");
            bad.pointer_mut(part).unwrap()[key] = value;
            assert!(volume(&bad, UUID).is_err(), "{key}");
        }
        // A second member of the root filesystem and a cloned disk.
        for (key, value) in [("uuid", "inner"), ("uuid", UUID)] {
            let mut bad = tree(json!(null), "btrfs");
            bad["blockdevices"][0][key] = json!(value);
            assert!(volume(&bad, UUID).is_err(), "{value}");
        }
    }

    #[test]
    fn boot_configuration_blocks_the_change() {
        let volume = volume(&tree(json!(null), "ext4"), UUID).unwrap();
        let check = |table: &str| check_fstab(table, &volume, Path::new("/dev/dm-1"), &fake);
        assert!(
            check(
                "# x\nUUID=root / ext4 defaults 0 1\nLABEL=data /data ext4 nofail\ntmpfs /tmp tmpfs"
            )
            .is_ok()
        );
        for line in [
            "UUID=inner /boot ext4",
            "UUID=\"inner\" /boot ext4",
            "LABEL=data /var ext4",
            "/dev/mapper/data /usr ext4",
            "/dev/mapper/data /data ext4 x-initrd.mount",
            "UUID=missing /boot ext4",
            "broken",
        ] {
            assert!(check(line).is_err(), "{line}");
        }
        assert!(check_cmdline("quiet rd.luks.name=x=cryptroot", UUID).is_ok());
        for line in [
            &format!("rd.luks.uuid=luks-{}", UUID.to_uppercase()),
            "luks.uuid=x",
            "luks=no",
        ] {
            assert!(check_cmdline(line, UUID).is_err(), "{line}");
        }
        let initrd = |table: &str| check_initrd(table, UUID, Path::new("/dev/sdb1"), &fake);
        assert!(initrd("# x\nroot /dev/sda2").is_ok());
        assert!(initrd("x /dev/sdb1").is_err());
        assert!(initrd("x").is_err());
    }

    #[test]
    fn enrollment_needs_a_pin_and_a_recovery_slot() {
        let good = json!({
            "keyslots": {"0": {}, "1": {}},
            "tokens": {"3": {"type": "systemd-tpm2", "keyslots": ["1"], "tpm2-pin": true, "tpm2-pcrs": [7]}}
        });
        assert_eq!(token_id(&good).unwrap(), "3");
        for (path, value) in [
            ("/tokens/3/tpm2-pin", json!(false)),
            ("/tokens/3/tpm2-pcrs", json!([])),
            ("/tokens/3/keyslots", json!([])),
            ("/tokens/3/keyslots", json!(["9"])),
            ("/tokens/3/keyslots", json!(["0", "1"])),
            ("/tokens/3/type", json!("systemd-fido2")),
            ("/keyslots", json!({"1": {}})),
        ] {
            let mut bad = good.clone();
            *bad.pointer_mut(path).unwrap() = value;
            assert!(token_id(&bad).is_err(), "{path}");
        }
        let mut two = good.clone();
        two["tokens"]["4"] = good["tokens"]["3"].clone();
        assert!(token_id(&two).is_err());
        let mut recovery = good;
        recovery["tokens"]["4"] = json!({"type": "systemd-recovery", "keyslots": ["0"]});
        assert!(token_id(&recovery).is_ok());
    }

    #[test]
    fn systemd_must_support_tpm_pins() {
        assert!(supported(
            "systemd 257 (257.1-1)\n+PAM +LIBCRYPTSETUP +TPM2"
        ));
        assert!(supported("systemd 258~rc1 (x)\n+LIBCRYPTSETUP +TPM2"));
        for version in [
            "systemd 249 (249)\n+LIBCRYPTSETUP +TPM2",
            "systemd 257 (257)\n+LIBCRYPTSETUP -TPM2",
            "",
        ] {
            assert!(!supported(version));
        }
    }
}
