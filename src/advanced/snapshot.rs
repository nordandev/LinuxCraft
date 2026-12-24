// Made by Nordan
use serde_json::Value;
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};

const MAX_LISTED: usize = 40;

#[derive(Debug, PartialEq)]
struct Entry {
    id: String,
    title: String,
    subvol: String,
    // btrfs omits the mounted subvolume from paths below it.
    listed: String,
}

fn efivar(name: &str) -> Option<Vec<u8>> {
    let path = format!("/sys/firmware/efi/efivars/{name}-4a67b082-0a4c-41cf-b6c7-440b29bb8c4f");
    // efivarfs puts four attribute bytes before the value.
    fs::read(path).ok()?.get(4..).map(<[u8]>::to_vec)
}

fn supports_oneshot(features: &[u8]) -> bool {
    <[u8; 8]>::try_from(features).is_ok_and(|b| u64::from_le_bytes(b) & (1 << 3) != 0)
}

fn utf16(data: &[u8]) -> String {
    let units: Vec<_> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .take_while(|&unit| unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

fn pending() -> Option<String> {
    efivar("LoaderEntryOneShot")
        .map(|data| utf16(&data))
        .filter(|id| !id.is_empty())
}

fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(120).collect()
}

fn btrfs_root(mountinfo: &str) -> Option<String> {
    let (root, _) = mountinfo
        .lines()
        .filter_map(|line| {
            let (mount, source) = line.split_once(" - ")?;
            let mut fields = mount.split(' ').skip(3);
            let root = fields.next()?;
            (fields.next()? == "/").then_some((root, source))
        })
        .next_back()
        .filter(|(_, source)| source.starts_with("btrfs "))?;
    Some(root.trim_matches('/').to_owned())
}

// Repeated options are ambiguous, so they count as missing.
fn only<'a>(mut parts: impl Iterator<Item = &'a str>, key: &str) -> Option<&'a str> {
    let value = parts.find_map(|part| part.strip_prefix(key))?;
    (!parts.any(|part| part.starts_with(key))).then_some(value.trim_matches('"'))
}

// bootctl accepts globs and names such as @saved. Allow neither.
fn valid_id(id: &str) -> bool {
    id.len() <= 255
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-~=:@".contains(&b))
}

fn entries(
    json: &[u8],
    root: &str,
    current: &str,
    missing: impl Fn(&str) -> bool,
) -> Result<Vec<Entry>, String> {
    let all: Vec<Value> = serde_json::from_slice(json)
        .map_err(|e| format!("Could not read the boot entries: {e}"))?;
    let unique = |id: &str| {
        all.iter()
            .filter_map(|entry| entry["id"].as_str())
            .filter(|other| other.eq_ignore_ascii_case(id))
            .count()
            == 1
    };
    let inside = format!("{current}/");
    Ok(all
        .iter()
        .filter_map(|entry| {
            let id = entry["id"].as_str().filter(|id| valid_id(id))?;
            // Unlike options, cmdline includes systemd-stub addons.
            let options = entry["cmdline"].as_str().or(entry["options"].as_str())?;
            let flags = only(options.split_whitespace(), "rootflags=")?;
            let subvol = only(flags.split(','), "subvol=")?.trim_matches('/');
            let base = entry["root"].as_str()?;
            let lost = ["linux", "efi", "uki"]
                .iter()
                .filter_map(|key| entry[*key].as_str())
                .chain(
                    entry["initrd"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str),
                )
                .any(|file| missing(&format!("{base}/{}", file.trim_start_matches('/'))));
            if lost
                || !unique(id)
                || subvol == current
                || !subvol.to_ascii_lowercase().contains("snapshot")
                || only(options.split_whitespace(), "root=") != Some(root)
            {
                return None;
            }
            Some(Entry {
                id: id.to_owned(),
                title: clean(entry["showTitle"].as_str().unwrap_or(id)),
                subvol: clean(subvol),
                listed: subvol.strip_prefix(&inside).unwrap_or(subvol).to_owned(),
            })
        })
        .collect())
}

fn choices(entries: &[Entry], input: &str) -> String {
    if entries.is_empty() {
        return "No bootable Btrfs snapshot entries found for this system.".into();
    }
    let mut message = match input {
        "" | "list" => String::new(),
        _ => "Snapshot entry not found. ".into(),
    };
    message += "Enter one of these entry IDs:";
    for entry in entries.iter().take(MAX_LISTED) {
        message += &format!("\n{}\n  {} ({})", entry.id, entry.title, entry.subvol);
    }
    if entries.len() > MAX_LISTED {
        message += &format!(
            "\n{} more. Run bootctl list to see all entries.",
            entries.len() - MAX_LISTED
        );
    }
    message
}

fn choose(entries: Vec<Entry>, input: &str) -> Result<Entry, String> {
    let message = choices(&entries, input);
    entries
        .into_iter()
        .find(|entry| entry.id == input)
        .ok_or(message)
}

fn available_entries() -> Result<Vec<Entry>, String> {
    if !efivar("LoaderFeatures").is_some_and(|data| supports_oneshot(&data)) {
        return Err("Requires systemd-boot or another UEFI boot loader that reports support for one-time entries. GRUB snapshot menus are not supported.".into());
    }
    let read = |path: &str| fs::read_to_string(path).map_err(|e| format!("{path}: {e}"));
    let current =
        btrfs_root(&read("/proc/self/mountinfo")?).ok_or("Requires a Btrfs root filesystem.")?;
    let cmdline = read("/proc/cmdline")?;
    let root = only(cmdline.split_whitespace(), "root=")
        .ok_or("Could not identify the root filesystem from the kernel options.")?;
    let output = Command::new("bootctl")
        .args(["list", "--json=short", "--no-pager"])
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("Could not run bootctl: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "bootctl could not list the boot entries. Your account may not have access to the boot partition.\n{}",
            clean(&String::from_utf8_lossy(&output.stderr))
        ));
    }
    let missing = |path: &str| matches!(Path::new(path).try_exists(), Ok(false));
    entries(&output.stdout, root, &current, missing)
}

fn find(input: &str) -> Result<Entry, String> {
    choose(available_entries()?, input)
}

pub fn list() -> Result<String, String> {
    Ok(choices(&available_entries()?, "list"))
}

fn is_snapshot(list: &str, path: &str) -> bool {
    list.lines()
        .filter_map(|line| line.split_once(" path "))
        .any(|(_, found)| found == path)
}

/// Accepts one exact boot entry ID.
pub fn preview(input: &str) -> Result<String, String> {
    let entry = find(input)?;
    let replaced = pending()
        .map(|id| format!("\nReplaces the current one-time choice: {}", clean(&id)))
        .unwrap_or_default();
    Ok(format!(
        "High risk. Selects this snapshot for the next start only. Later starts use the default entry. This does not restart the computer or restore the snapshot.\n\nEntry: {} ({})\nSnapshot: {}{replaced}\n\nThe snapshot may be read-only, so some services or signing in may fail. Files on other subvolumes, such as a separate /home, stay as they are now. LinuxCraft checks that the snapshot exists, but cannot check that it starts.\n\nsudo btrfs subvolume list -s /\nsudo bootctl set-oneshot {}\n\nTo cancel before restarting, run: sudo bootctl set-oneshot \"\"",
        entry.title, entry.id, entry.subvol, entry.id
    ))
}

/// Call only after the user has reviewed `preview` and typed the confirmation.
pub fn apply(input: &str) -> Result<(), String> {
    let entry = find(input)?;
    let output = Command::new("sudo")
        .args(["btrfs", "subvolume", "list", "-s", "/"])
        .stdin(Stdio::inherit())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("Could not list Btrfs snapshots. Nothing was changed.".into());
    }
    if !is_snapshot(&String::from_utf8_lossy(&output.stdout), &entry.listed) {
        return Err(format!(
            "{} is not an existing Btrfs snapshot. Nothing was changed.",
            entry.subvol
        ));
    }
    // The password prompt can stay open while a cleanup removes the entry.
    if find(input)? != entry {
        return Err("The boot entry changed. Review it again.".into());
    }
    let status = Command::new("sudo")
        .args(["bootctl", "set-oneshot", &entry.id])
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() || pending().as_ref() != Some(&entry.id) {
        return Err(
            "Could not verify the one-time boot entry. Run bootctl status before restarting."
                .into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(id: &str, options: &str) -> Value {
        json!({"id": id, "showTitle": "Arch\u{1b}[2J", "root": "/boot", "linux": "/vmlinuz",
            "initrd": ["/initrd"], "options": options})
    }

    fn parse(all: &[Value], current: &str) -> Vec<Entry> {
        let json = serde_json::to_vec(all).unwrap();
        entries(&json, "UUID=a", current, |_| false).unwrap()
    }

    const SNAPSHOT: &str = "root=UUID=a rw rootflags=compress=zstd,subvol=/@/.snapshots/3/snapshot";

    #[test]
    fn lists_only_snapshot_entries_of_this_system() {
        let mut addon = entry("addon.efi", SNAPSHOT);
        addon["cmdline"] = json!(format!("{SNAPSHOT} rootflags=subvol=@"));
        let all = [
            entry("snap-3.conf", SNAPSHOT),
            entry("arch.conf", "root=UUID=a rootflags=subvol=@"),
            entry("other.conf", &SNAPSHOT.replace("UUID=a", "UUID=b")),
            entry("no-root.conf", "rootflags=subvol=@snapshots/3/snapshot"),
            entry("snap-*.conf", SNAPSHOT),
            entry("twice.conf", SNAPSHOT),
            entry("TWICE.conf", SNAPSHOT),
            json!({"id": "auto-windows", "title": "Windows"}),
            addon,
        ];
        let found = parse(&all, "@");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "snap-3.conf");
        assert_eq!(found[0].title, "Arch[2J");
        assert_eq!(found[0].subvol, "@/.snapshots/3/snapshot");
        assert_eq!(found[0].listed, ".snapshots/3/snapshot");
        // The running snapshot is not a choice.
        assert!(parse(&all, "@/.snapshots/3/snapshot").is_empty());
    }

    #[test]
    fn rejects_missing_boot_files_and_bad_output() {
        let json = serde_json::to_vec(&[entry("snap.conf", SNAPSHOT)]).unwrap();
        for file in ["/boot/vmlinuz", "/boot/initrd"] {
            let found = entries(&json, "UUID=a", "@", |path| path == file).unwrap();
            assert!(found.is_empty(), "{file}");
        }
        assert!(entries(b"", "UUID=a", "@", |_| false).is_err());
    }

    #[test]
    fn selection_needs_an_exact_id() {
        let all = [entry("snap-3.conf", SNAPSHOT)];
        for input in ["", "list", "snap-3", "SNAP-3.conf", "snap-3.conf\n", "1"] {
            let error = choose(parse(&all, "@"), input).unwrap_err();
            assert!(error.contains("\nsnap-3.conf\n"), "{input}");
        }
        assert!(choose(parse(&all, "@"), "snap-3.conf").is_ok());
        assert!(choose(Vec::new(), "snap-3.conf").is_err());
        for id in ["", "@saved", "-h", "a*", "a?", "[a]", "a b", "../a", "a\n"] {
            assert!(!valid_id(id), "{id}");
        }
    }

    #[test]
    fn confirms_the_snapshot_path_exactly() {
        let list = "ID 300 gen 5 cgen 5 top level 257 otime 2026-01-01 10:00:00 path .snapshots/3/snapshot";
        assert!(is_snapshot(list, ".snapshots/3/snapshot"));
        assert!(!is_snapshot(list, "3/snapshot"));
        assert!(!is_snapshot("", ".snapshots/3/snapshot"));
    }

    #[test]
    fn reads_the_root_mount_and_loader_variables() {
        let btrfs = "29 1 0:26 /@ / rw shared:1 - btrfs /dev/sda2 rw,subvol=/@\n30 29 0:26 /@home /home rw - btrfs /dev/sda2 rw";
        assert_eq!(btrfs_root(btrfs).as_deref(), Some("@"));
        assert_eq!(btrfs_root("29 1 8:2 / / rw - ext4 /dev/sda2 rw"), None);
        assert!(supports_oneshot(&[8, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!supports_oneshot(&[7, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!supports_oneshot(&[8]));
        assert_eq!(utf16(b"a\0.\0b\0\0\0"), "a.b");
    }
}
