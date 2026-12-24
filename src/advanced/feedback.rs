// Made by Nordan
use crate::system::available;
use std::{
    fs,
    io::{self, IsTerminal},
    path::Path,
    process::Command,
};

const USAGE: &str = "Enter one of:\nsysrq off, sync, disk, restart or undo\nsudo-feedback on, off or undo\n\nExample: sysrq sync";
const MASK: &str = "/proc/sys/kernel/sysrq";
// /run is cleared on restart, together with the runtime mask it describes.
const SAVED: &str = "/run/linuxcraft-sysrq";
// sudo skips names with a dot, so the temporary NAME.XXXXXX copy is never loaded.
const DROP_IN: &str = "/etc/sudoers.d/zz-linuxcraft-feedback";

// Dumps (8) and process signals (64) are left out. Signals can kill a screen locker.
const PRESETS: &[(&str, u32)] = &[("off", 0), ("sync", 16), ("disk", 48), ("restart", 176)];

const BITS: &[(u32, &str)] = &[
    (2, "console log level"),
    (4, "keyboard control"),
    (8, "debug dumps"),
    (16, "disk sync"),
    (32, "read-only remount"),
    (64, "process signals"),
    (128, "restart and power off"),
    (256, "real-time task priority"),
];

// Each script runs in one root shell, so rollback never needs a second sudo call.
const PRELUDE: &str = r#"set -u
trap '' HUP INT TERM
fail() { printf 'LinuxCraft: %s\n' "$1" >&2; exit 1; }
present() { [ -e "$1" ] || [ -L "$1" ]; }
owned() { [ ! -L "$1" ] && [ "$(stat -c '%f %u %g %h' "$1")" = "$2 1" ]; }
"#;

const SYSRQ: &str = r#"umask 022
mask=$1 knob=$2 state=$3 owner=$4 saved= made= undo=
now=$(cat "$knob") || fail "Could not read the SysRq mask."
if present "$state"; then
    owned "$state" "81a4 $owner" || fail "Unexpected type, owner or mode: $state. Nothing changed."
    saved=$(cat "$state")
    case $saved in ''|*[!0-9]*) fail "Invalid saved mask in $state. Nothing changed." ;; esac
fi
if [ "$mask" = undo ]; then
    [ -n "$saved" ] || fail "There is no saved SysRq mask."
    mask=$saved undo=1
elif [ "$mask" = "$now" ]; then
    exit 0
elif [ -z "$saved" ]; then
    (set -C; printf '%s\n' "$now" >"$state") || fail "Could not save the current mask. Nothing changed."
    made=1
fi
printf '%s\n' "$mask" >"$knob"
if [ "$(cat "$knob")" != "$mask" ]; then
    printf '%s\n' "$now" >"$knob"
    [ -z "$made" ] || rm -f "$state"
    fail "The kernel did not accept the new mask."
fi
[ -z "$undo" ] || rm -f "$state"
"#;

const FEEDBACK: &str = r#"umask 077
action=$1 file=$2 owner=$3 old=
on='# Managed by LinuxCraft
Defaults pwfeedback'
off='# Managed by LinuxCraft
Defaults !pwfeedback'
case $action in on) new=$on ;; off) new=$off ;; undo) new= ;; *) fail "Unknown action." ;; esac
[ -d "${file%/*}" ] || fail "${file%/*} does not exist. Nothing changed."
if present "$file"; then
    owned "$file" "8120 $owner" || fail "Unexpected type, owner or mode: $file. Nothing changed."
    old=$(cat "$file")
    case $old in "$on"|"$off") ;; *) fail "$file has other contents. Nothing changed." ;; esac
fi
[ "$new" != "$old" ] || exit 0
visudo -c >/dev/null || fail "The current sudo configuration does not pass visudo. Nothing changed."
put() {
    if [ -z "$1" ]; then rm -f "$file"; return; fi
    tmp=$(mktemp "$file.XXXXXX") || return 1
    printf '%s\n' "$1" >"$tmp" && chmod 0440 "$tmp" && visudo -cf "$tmp" >/dev/null &&
        mv -fT "$tmp" "$file" && return
    rm -f "$tmp"
    return 1
}
check() {
    out=$(visudo -c) || return 1
    [ -n "$1" ] || return 0
    case $out in *"$file:"*) return 0 ;; esac
    printf '%s\n' "sudo does not load $file." >&2
    return 1
}
put "$new" && check "$new" && exit 0
put "$old" || put ''
visudo -c >/dev/null || fail "sudo configuration still fails validation. Review $file as root now."
fail "The change was not accepted. The earlier sudo configuration passes visudo."
"#;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Mask(u32),
    MaskUndo,
    Feedback(&'static str),
}

fn parse(input: &str) -> Result<Action, String> {
    match input.split_once(' ') {
        Some(("sysrq", "undo")) => Some(Action::MaskUndo),
        Some(("sysrq", name)) => PRESETS
            .iter()
            .find(|(preset, _)| *preset == name)
            .map(|(_, mask)| Action::Mask(*mask)),
        Some(("sudo-feedback", name)) => ["on", "off", "undo"]
            .into_iter()
            .find(|word| *word == name)
            .map(Action::Feedback),
        _ => None,
    }
    .ok_or_else(|| USAGE.into())
}

fn describe(mask: u32) -> String {
    match mask {
        0 => "0, all shortcuts off".into(),
        1 => "1, all shortcuts on".into(),
        _ => {
            let names: Vec<_> = BITS
                .iter()
                .filter(|(bit, _)| mask & bit != 0)
                .map(|(_, name)| *name)
                .collect();
            format!("{mask}, {}", names.join(", "))
        }
    }
}

fn read_mask(path: &str) -> Result<u32, String> {
    fs::read_to_string(path)
        .map_err(|e| format!("Could not read {path}: {e}"))?
        .trim()
        .parse()
        .map_err(|_| format!("Unexpected value in {path}."))
}

// Releases before 1.8.31 can overflow a buffer when pwfeedback is on (CVE-2019-18634).
fn supported(version: &str) -> bool {
    let Some(version) = version
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("Sudo version "))
    else {
        return false;
    };
    let mut parts = version.split('.').map(|part| {
        let end = part.find(|c: char| !c.is_ascii_digit());
        part[..end.unwrap_or(part.len())]
            .parse::<u32>()
            .unwrap_or(0)
    });
    let mut next = || parts.next().unwrap_or(0);
    (next(), next(), next()) >= (1, 8, 31)
}

pub fn preview(input: &str) -> Result<String, String> {
    let action = parse(input)?;
    if !available("sudo") {
        return Err("Requires sudo.".into());
    }
    let word = match action {
        Action::Mask(_) | Action::MaskUndo => {
            let now = describe(read_mask(MASK)?);
            let (next, note) = if let Action::Mask(mask) = action {
                (
                    mask,
                    format!(
                        "The mask from before the first LinuxCraft change is kept in {SAVED}. Undo with: sysrq undo"
                    ),
                )
            } else if Path::new(SAVED).exists() {
                (
                    read_mask(SAVED)?,
                    "This can turn on more shortcuts than the presets allow.".into(),
                )
            } else {
                return Err("There is no saved SysRq mask. Nothing to undo.".into());
            };
            return Ok(format!(
                "High risk. Changes which SysRq emergency keys work for anyone at the keyboard, even on a locked screen. A forced restart or read-only remount can lose unsaved work.\n\nCurrent mask: {now}\nNew mask: {}\n\nWrites {MASK} with sudo. Lasts until restart or until another tool reloads kernel settings. {note}\n\nThe mask does not limit root access to /proc/sysrq-trigger.",
                describe(next)
            ));
        }
        Action::Feedback(word) => word,
    };
    if !available("visudo") && !Path::new("/usr/sbin/visudo").is_file() {
        return Err("Requires visudo.".into());
    }
    let plan = if word == "undo" {
        format!("Removes {DROP_IN}. Other sudo settings then decide whether asterisks appear.")
    } else {
        let version = Command::new("sudo")
            .arg("--version")
            .output()
            .map_err(|e| e.to_string())?;
        if !supported(&String::from_utf8_lossy(&version.stdout)) {
            return Err(
                "Requires the original sudo 1.8.31 or newer. sudo-rs is unsupported.".into(),
            );
        }
        let (line, effect) = if word == "on" {
            (
                "Defaults pwfeedback",
                "Shows an asterisk for each typed character. People nearby can see the password length.",
            )
        } else {
            (
                "Defaults !pwfeedback",
                "Hides password length while typing.",
            )
        };
        format!(
            "{effect}\n\nWrites this line to {DROP_IN}:\n{line}\n\nUndo with: sudo-feedback undo"
        )
    };
    Ok(format!(
        "High risk. Errors in sudo configuration can block administrator access.\n\n{plan}\n\nLinuxCraft checks the configuration with visudo before and after the change and rolls back if a check fails. It stops if the file has other contents. /etc/sudoers, passwords and permissions stay unchanged. A later or more specific sudo setting can override this one."
    ))
}

pub fn apply(input: &str) -> Result<(), String> {
    if !io::stdin().is_terminal() {
        return Err("Changes require an interactive terminal.".into());
    }
    let action = parse(input)?;
    preview(input)?;
    let mask;
    let (script, args) = match action {
        Action::Feedback(word) => (FEEDBACK, vec![word, DROP_IN, "0 0"]),
        Action::MaskUndo => (SYSRQ, vec!["undo", MASK, SAVED, "0 0"]),
        Action::Mask(value) => {
            mask = value.to_string();
            (SYSRQ, vec![mask.as_str(), MASK, SAVED, "0 0"])
        }
    };
    let status = Command::new("sudo")
        .args([
            "/usr/bin/env",
            "PATH=/usr/sbin:/usr/bin:/sbin:/bin",
            "LC_ALL=C",
            "sh",
            "-c",
        ])
        .arg(format!("{PRELUDE}{script}"))
        .arg("linuxcraft")
        .args(args)
        .status()
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!(
            "The change failed ({status}). Review the message above."
        ));
    }
    if matches!(action, Action::Feedback(_)) {
        println!("Done. Run sudo -k, then sudo -v to see the password prompt.");
    } else {
        println!("Done. SysRq mask: {}", describe(read_mask(MASK)?));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_is_an_exact_choice() {
        assert_eq!(parse("sysrq disk"), Ok(Action::Mask(48)));
        assert_eq!(parse("sysrq undo"), Ok(Action::MaskUndo));
        assert_eq!(parse("sudo-feedback on"), Ok(Action::Feedback("on")));
        for value in [
            "",
            "sysrq",
            "sysrq 1",
            "sysrq 176",
            "sysrq  sync",
            "sysrq sync\n",
            "sysrq sync undo",
            "sudo-feedback ON",
            "sudo-feedback on;id",
            "sudo-feedback on\nDefaults !authenticate",
        ] {
            assert_eq!(parse(value), Err(USAGE.into()), "{value:?}");
        }
    }

    #[test]
    fn presets_stay_limited() {
        for (name, mask) in PRESETS {
            assert_eq!(mask & !(16 | 32 | 128), 0, "{name}");
        }
        assert_eq!(describe(1), "1, all shortcuts on");
        assert_eq!(describe(48), "48, disk sync, read-only remount");
    }

    #[test]
    fn feedback_needs_a_fixed_sudo() {
        for version in ["1.8.31", "1.8.31p1", "1.9.17p2\nmore", "2.0"] {
            assert!(supported(&format!("Sudo version {version}")), "{version}");
        }
        for version in ["Sudo version 1.8.30", "Sudo version ?", "sudo-rs 0.2.8", ""] {
            assert!(!supported(version), "{version}");
        }
    }

    // Runs the scripts without sudo on temporary files. visudo is a shell function.
    #[cfg(target_os = "linux")]
    fn run(stub: &str, script: &str, args: &[&str]) -> bool {
        Command::new("sh")
            .args(["-c", &format!("{PRELUDE}{stub}\n{script}"), "test"])
            .args(args)
            .output()
            .unwrap()
            .status
            .success()
    }

    #[cfg(target_os = "linux")]
    fn sandbox() -> (tempfile::TempDir, String, String) {
        use std::os::unix::fs::MetadataExt;
        let dir = tempfile::tempdir().unwrap();
        let probe = dir.path().join("probe");
        fs::write(&probe, "").unwrap();
        let meta = fs::metadata(&probe).unwrap();
        fs::remove_file(probe).unwrap();
        let file = dir.path().join("file").to_str().unwrap().to_owned();
        (dir, file, format!("{} {}", meta.uid(), meta.gid()))
    }

    #[cfg(target_os = "linux")]
    fn write(path: &str, text: &str, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        fs::write(path, text).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn feedback_file_is_validated_and_rolled_back() {
        let (dir, file, owner) = sandbox();
        let good = r#"visudo() { echo "$file: parsed OK"; }"#;
        let set = |stub: &str, word: &str| run(stub, FEEDBACK, &[word, &file, &owner]);
        let text = || fs::read_to_string(&file).unwrap();

        assert!(set(good, "on"));
        assert!(text().ends_with("\nDefaults pwfeedback\n"));
        // The full check fails only once the new line is in place.
        let bad = r#"visudo() { [ "$1" = -cf ] || ! grep -q '!pwfeedback' "$file" || return 1; echo "$file: parsed OK"; }"#;
        assert!(!set(bad, "off"));
        assert!(text().ends_with("\nDefaults pwfeedback\n"));
        assert!(!set("visudo() { return 1; }", "off"));
        assert!(text().ends_with("\nDefaults pwfeedback\n"));
        assert!(set(good, "off"));
        assert!(text().ends_with("\nDefaults !pwfeedback\n"));
        assert!(set(good, "undo"));
        assert!(!set("visudo() { :; }", "on"), "file is not loaded");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);

        write(&file, "Defaults insults\n", 0o440);
        assert!(!set(good, "undo"));
        assert_eq!(text(), "Defaults insults\n");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn sysrq_undo_restores_the_first_mask() {
        let (dir, state, owner) = sandbox();
        let knob = dir.path().join("knob").to_str().unwrap().to_owned();
        fs::write(&knob, "438\n").unwrap();
        let set = |mask: &str| run("", SYSRQ, &[mask, &knob, &state, &owner]);

        assert!(!set("undo"));
        assert!(set("16"));
        assert!(set("0"));
        assert_eq!(read_mask(&knob), Ok(0));
        assert_eq!(read_mask(&state), Ok(438));
        assert!(set("undo"));
        assert_eq!(read_mask(&knob), Ok(438));
        assert!(!Path::new(&state).exists());

        write(&state, "1; id\n", 0o644);
        assert!(!set("undo"));
        assert_eq!(read_mask(&knob), Ok(438));
    }
}
