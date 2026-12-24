// Made by Nordan
use super::settings::{config_path, now};
use super::updates::{self, Status};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::{env, fs, thread, time::Duration};

const POLL: Duration = Duration::from_secs(5);
/// Seconds before the first check, so the network and the panel can start.
const DELAY: u64 = 60;
const RETRY: u64 = 3600;
const DAY: u64 = 86400;
const MANAGED: &str = "X-LinuxCraft-Managed";

/// YAD draws tray icons only through X11 or XWayland.
pub(super) fn available() -> bool {
    cfg!(target_os = "linux")
        && std::env::var_os("DISPLAY").is_some_and(|display| !display.is_empty())
        && crate::system::available("yad")
}

fn command(version: &str) -> Command {
    let mut command = Command::new("yad");
    command
        // With --listen, YAD quits when the pipe closes, even if LinuxCraft crashes.
        // "quit" is a built-in YAD action, so a click runs no program.
        .args([
            "--notification",
            "--listen",
            "--command=quit",
            "--image=software-update-available",
        ])
        .arg(format!(
            "--text=LinuxCraft {version} is available. Click to dismiss."
        ))
        .env("GDK_BACKEND", "x11")
        .env_remove("YAD_OPTIONS")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

#[derive(Debug, Default)]
pub(super) struct Tray {
    // Kept after a click or a failed start so the same version is not shown again.
    version: Option<String>,
    child: Option<Child>,
}

impl Tray {
    pub(super) fn sync(&mut self, enabled: bool, status: &Status) {
        self.sync_with(enabled, status, |version| {
            available().then(|| command(version).spawn().ok()).flatten()
        });
    }

    fn sync_with(
        &mut self,
        enabled: bool,
        status: &Status,
        show: impl FnOnce(&str) -> Option<Child>,
    ) {
        if let Some(child) = &mut self.child
            && matches!(child.try_wait(), Ok(Some(_)))
        {
            self.child = None;
        }
        let version = match status {
            // A repeated check should not flash the icon or undo a dismissal.
            Status::Checking if enabled => return,
            Status::Available(version) if enabled => Some(version),
            _ => None,
        };
        if self.version.as_ref() == version {
            return;
        }
        self.close();
        self.child = version.and_then(|version| show(version));
        self.version = version.cloned();
    }

    fn close(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.close();
    }
}

fn autostart_path() -> io::Result<PathBuf> {
    let config = config_path()?;
    let root = config
        .ancestors()
        .nth(2)
        .ok_or_else(|| io::Error::other("No user folder is available."))?;
    Ok(root.join("autostart/dev.nordan.LinuxCraft.Updates.desktop"))
}

fn autostart_entry(exe: &str) -> io::Result<String> {
    // These need escaping or have a special meaning in Exec.
    if exe.contains(|c: char| c.is_control() || "\"\\`$%=".contains(c)) {
        return Err(io::Error::other(
            "The LinuxCraft path contains unsupported characters.",
        ));
    }
    Ok(format!(
        "# Made by Nordan\n[Desktop Entry]\nType=Application\nName=LinuxCraft update notifier\nComment=Check for signed LinuxCraft releases\nTryExec={exe}\nExec=\"{exe}\" --watch-updates\nIcon=software-update-available\nTerminal=false\n{MANAGED}=true\n"
    ))
}

fn has(entry: &str, key: &str, value: &str) -> bool {
    entry
        .lines()
        .filter_map(|line| line.split_once('='))
        .any(|(k, v)| k.trim() == key && v.trim() == value)
}

/// Reads the entry LinuxCraft created. Anything else at that path is an error.
fn managed(path: &Path) -> io::Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
        Ok(file) if file.is_file() => {
            let entry = fs::read_to_string(path)?;
            if has(&entry, MANAGED, "true") {
                return Ok(Some(entry));
            }
        }
        Ok(_) => {}
    }
    Err(io::Error::other(
        "LinuxCraft did not create the existing autostart file.",
    ))
}

fn enabled_at(path: &Path) -> bool {
    // Desktop settings may turn an entry off without deleting it.
    matches!(managed(path), Ok(Some(entry)) if !has(&entry, "Hidden", "true")
        && !has(&entry, "X-GNOME-Autostart-enabled", "false"))
}

fn save(path: &Path, entry: Option<&str>) -> io::Result<()> {
    let existing = managed(path)?;
    let Some(entry) = entry else {
        return existing.map_or(Ok(()), |_| fs::remove_file(path));
    };
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("No autostart directory."))?;
    fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(entry.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}

/// Starts the notifier at the next sign-in, or stops it now and removes the entry.
pub(super) fn autostart(enable: bool) -> Result<(), String> {
    let change = || {
        if !enable {
            return save(&autostart_path()?, None);
        }
        if notifier().is_none() {
            return Err(io::Error::other(
                "Install notify-send or YAD to show notifications.",
            ));
        }
        let exe = updates::launcher()?;
        // Linux reports a replaced program as a path that does not exist.
        let exe = exe
            .to_str()
            .filter(|_| exe.is_file())
            .ok_or_else(|| io::Error::other("Reopen LinuxCraft and try again."))?;
        save(&autostart_path()?, Some(&autostart_entry(exe)?))
    };
    change().map_err(|e| format!("Could not change background update checks. {e}"))
}

pub(super) fn enabled() -> bool {
    autostart_path().is_ok_and(|path| enabled_at(&path))
}

/// Wayland desktops may hide XWayland tray icons without an error.
fn choose(wayland: bool, yad: bool, send: bool) -> Option<&'static str> {
    match (yad, send) {
        (true, true) if wayland => Some("notify-send"),
        (true, _) => Some("yad"),
        (false, true) => Some("notify-send"),
        _ => None,
    }
}

fn notifier() -> Option<&'static str> {
    choose(
        env::var_os("WAYLAND_DISPLAY").is_some_and(|display| !display.is_empty()),
        available(),
        crate::system::available("notify-send"),
    )
}

fn notification(version: &str) -> Command {
    let mut command = Command::new("notify-send");
    command
        .args([
            "--app-name=LinuxCraft",
            "--icon=software-update-available",
            "--",
            "LinuxCraft update",
        ])
        .arg(format!(
            "Version {version} is available. Open LinuxCraft to update."
        ))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

fn notify(version: &str) -> io::Result<Option<Child>> {
    match notifier() {
        Some("yad") => command(version).spawn().map(Some),
        Some(_) if notification(version).status()?.success() => Ok(None),
        _ => Err(io::Error::other("Could not show the notification.")),
    }
}

/// Runs until `tick` returns `None`. Each tick waits and returns the current time.
fn run(
    mut tick: impl FnMut() -> Option<u64>,
    mut check: impl FnMut() -> Status,
    mut show: impl FnMut(&str) -> io::Result<Option<Child>>,
) {
    let mut tray = Tray::default();
    let Some(mut last) = tick() else { return };
    let mut wait = DELAY;
    while let Some(time) = tick() {
        // This status only collects a dismissed icon.
        tray.sync(true, &Status::Checking);
        // The clock may move back.
        if time.abs_diff(last) < wait {
            continue;
        }
        let status = check();
        // The user may have turned the notifier off during the check.
        let Some(time) = tick() else { return };
        // A failed check keeps the current icon.
        let mut failed = matches!(status, Status::Failed(_));
        if !failed {
            tray.sync_with(true, &status, |version| {
                show(version).unwrap_or_else(|_| {
                    failed = true;
                    None
                })
            });
            if failed {
                tray.version = None;
            }
        }
        last = time;
        wait = if failed { RETRY } else { DAY };
    }
}

fn claim(owner: &Path, id: &str) -> io::Result<()> {
    let dir = owner
        .parent()
        .ok_or_else(|| io::Error::other("Missing runtime directory."))?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(id.as_bytes())?;
    match fs::symlink_metadata(owner) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => file.persist_noclobber(owner)?,
        Err(e) => return Err(e),
        Ok(meta)
            if meta.is_file()
                && meta.len() <= 10
                && fs::read_to_string(owner)?.parse::<u32>().is_ok() =>
        {
            file.persist(owner)?
        }
        Ok(_) => return Err(io::Error::other("Unexpected update watcher file.")),
    };
    Ok(())
}

/// Checks daily for a signed release and never installs it. Blocks until the user
/// turns the notifier off, a newer watcher starts or the program file is replaced.
pub(super) fn watch() -> Result<(), String> {
    if !enabled() {
        return Err("Turn on background update checks in LinuxCraft first.".into());
    }
    let owner = env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .ok_or("No user runtime folder is available.")?
        .join("linuxcraft-updates.pid");
    let id = std::process::id().to_string();
    // The newest watcher owns the session, so one left from an old session stops.
    claim(&owner, &id).map_err(|e| format!("Could not start background checks. {e}"))?;
    let owned = || fs::read_to_string(&owner).is_ok_and(|text| text == id);
    run(
        || {
            thread::sleep(POLL);
            let current = env::current_exe().is_ok_and(|exe| exe.is_file());
            (current && enabled() && owned()).then(now)
        },
        || updates::check(false),
        notify,
    );
    if owned() {
        let _ = fs::remove_file(&owner);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watcher_replaces_a_pid_without_writing_through_links() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("watch.pid");
        let other = dir.path().join("other");
        claim(&path, "123").unwrap();
        fs::hard_link(&path, &other).unwrap();
        claim(&path, "456").unwrap();
        assert_eq!(fs::read_to_string(&other).unwrap(), "123");
        fs::write(&path, "unrelated").unwrap();
        assert!(claim(&path, "789").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "unrelated");
        #[cfg(unix)]
        {
            let link = dir.path().join("link");
            std::os::unix::fs::symlink(&other, &link).unwrap();
            assert!(claim(&link, "123").is_err());
            assert!(link.is_symlink());
        }
    }

    fn update(version: &str) -> Status {
        Status::Available(version.into())
    }

    /// Syncs without starting a process and returns the version it tried to show.
    fn shown(tray: &mut Tray, enabled: bool, status: &Status) -> Option<String> {
        let mut shown = None;
        tray.sync_with(enabled, status, |version| {
            shown = Some(version.to_owned());
            None
        });
        shown
    }

    #[test]
    fn only_shows_available_updates_when_enabled() {
        let mut tray = Tray::default();
        assert_eq!(shown(&mut tray, false, &update("1.3.0")), None);
        for status in [
            Status::Idle,
            Status::Checking,
            Status::Empty,
            Status::Current,
            Status::Installed("1.3.0".into()),
            Status::Failed("offline".into()),
        ] {
            assert_eq!(shown(&mut tray, true, &status), None);
        }
        assert_eq!(
            shown(&mut tray, true, &update("1.3.0")).as_deref(),
            Some("1.3.0")
        );
    }

    #[test]
    fn shows_each_version_once_until_reenabled() {
        let mut tray = Tray::default();
        assert!(shown(&mut tray, true, &update("1.3.0")).is_some());
        assert_eq!(shown(&mut tray, true, &update("1.3.0")), None);
        assert_eq!(shown(&mut tray, true, &Status::Checking), None);
        assert_eq!(shown(&mut tray, true, &update("1.3.0")), None);
        assert!(shown(&mut tray, true, &update("1.4.0")).is_some());
        assert_eq!(shown(&mut tray, false, &update("1.4.0")), None);
        assert!(shown(&mut tray, true, &update("1.4.0")).is_some());
    }

    #[test]
    fn version_stays_inside_one_argument() {
        let command = command("1.3.0 --command=reboot; $(reboot)");
        let args: Vec<_> = command.get_args().filter_map(|arg| arg.to_str()).collect();
        assert_eq!(command.get_program(), "yad");
        assert_eq!(
            args,
            [
                "--notification",
                "--listen",
                "--command=quit",
                "--image=software-update-available",
                "--text=LinuxCraft 1.3.0 --command=reboot; $(reboot) is available. Click to dismiss.",
            ]
        );
    }

    #[test]
    fn notification_has_no_actions_and_prefers_a_visible_tool() {
        let command = notification("1.3.0 --action=x");
        let args: Vec<_> = command.get_args().filter_map(|arg| arg.to_str()).collect();
        assert_eq!(command.get_program(), "notify-send");
        assert_eq!(
            args[2..],
            [
                "--",
                "LinuxCraft update",
                "Version 1.3.0 --action=x is available. Open LinuxCraft to update.",
            ]
        );
        assert_eq!(choose(true, true, true), Some("notify-send"));
        assert_eq!(choose(false, true, true), Some("yad"));
        assert_eq!(choose(true, true, false), Some("yad"));
        assert_eq!(choose(false, false, true), Some("notify-send"));
        assert_eq!(choose(true, false, false), None);
    }

    #[test]
    fn autostart_entry_quotes_the_program_and_rejects_unsafe_paths() {
        let entry = autostart_entry("/home/me/My apps/linuxcraft").unwrap();
        assert!(entry.contains("\nTryExec=/home/me/My apps/linuxcraft\n"));
        assert!(entry.contains("\nExec=\"/home/me/My apps/linuxcraft\" --watch-updates\n"));
        for path in [
            "/a\"b",
            "/a\\b",
            "/a`b",
            "/a$b",
            "/a%b",
            "/a=b",
            "/a\nExec=b",
        ] {
            assert!(autostart_entry(path).is_err());
        }
    }

    #[test]
    fn autostart_changes_only_its_own_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("autostart/updates.desktop");
        let entry = autostart_entry("/usr/bin/linuxcraft").unwrap();
        save(&path, None).unwrap();
        assert!(!enabled_at(&path) && !path.parent().unwrap().exists());
        save(&path, Some(&entry)).unwrap();
        assert!(enabled_at(&path));

        for off in ["Hidden=true", "X-GNOME-Autostart-enabled = false"] {
            fs::write(&path, format!("{entry}{off}\n")).unwrap();
            assert!(!enabled_at(&path));
            save(&path, Some(&entry)).unwrap();
            assert!(enabled_at(&path));
        }
        save(&path, None).unwrap();
        assert!(!path.exists());

        fs::write(&path, "[Desktop Entry]\n").unwrap();
        assert!(!enabled_at(&path));
        assert!(save(&path, Some(&entry)).is_err() && save(&path, None).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "[Desktop Entry]\n");
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(save(&path, Some(&entry)).is_err() && save(&path, None).is_err());
        assert!(path.is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn autostart_does_not_follow_a_link() {
        let dir = tempfile::tempdir().unwrap();
        let (target, path) = (dir.path().join("target"), dir.path().join("link"));
        let entry = autostart_entry("/usr/bin/linuxcraft").unwrap();
        fs::write(&target, &entry).unwrap();
        std::os::unix::fs::symlink(&target, &path).unwrap();
        assert!(!enabled_at(&path));
        assert!(save(&path, Some(&entry)).is_err() && save(&path, None).is_err());
        assert!(path.is_symlink());
    }

    #[test]
    fn watcher_retries_failures_and_shows_each_version_once() {
        let retry = DELAY + RETRY;
        // The time is read once more after each check.
        let mut times = [
            0,
            DELAY - 1,
            DELAY,
            DELAY,
            retry - 1,
            retry,
            retry,
            retry + RETRY,
            retry + RETRY,
            retry + RETRY + DAY - 1,
            retry + RETRY + DAY,
            retry + RETRY + DAY,
        ]
        .into_iter();
        let mut checks = 0;
        let mut attempts = Vec::new();
        run(
            || times.next(),
            || {
                checks += 1;
                if checks == 1 {
                    Status::Failed("offline".into())
                } else {
                    update("1.3.0")
                }
            },
            |version| {
                attempts.push(version.to_owned());
                if attempts.len() == 1 {
                    Err(io::Error::other("no notification service"))
                } else {
                    Ok(None)
                }
            },
        );
        assert_eq!(checks, 4);
        assert_eq!(attempts, ["1.3.0", "1.3.0"]);
    }

    #[test]
    fn watcher_stays_quiet_when_disabled_during_a_check() {
        let mut times = [0, DELAY].into_iter();
        let mut checks = 0;
        run(
            || times.next(),
            || {
                checks += 1;
                update("1.3.0")
            },
            |_| panic!("the notifier is off"),
        );
        assert_eq!(checks, 1);
    }

    #[cfg(target_os = "linux")]
    fn start(tray: &mut Tray, program: &str, args: &[&str]) -> std::path::PathBuf {
        tray.sync_with(true, &update("1.3.0"), |_| {
            Command::new(program).args(args).spawn().ok()
        });
        let id = tray.child.as_ref().expect("child should start").id();
        std::path::Path::new("/proc").join(id.to_string())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn stops_the_child_when_disabled_or_dropped() {
        let mut tray = Tray::default();
        let process = start(&mut tray, "sleep", &["60"]);
        assert!(process.exists());
        tray.sync(false, &update("1.3.0"));
        assert!(tray.child.is_none() && !process.exists());

        let process = start(&mut tray, "sleep", &["60"]);
        assert!(process.exists());
        drop(tray);
        assert!(!process.exists());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn dismissed_icon_is_reaped_and_stays_closed() {
        let mut tray = Tray::default();
        start(&mut tray, "true", &[]);
        for _ in 0..200 {
            assert_eq!(shown(&mut tray, true, &update("1.3.0")), None);
            if tray.child.is_none() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("child was not reaped");
    }
}
