// Made by Nordan
//! Finds the current user's Wine and Proton sessions and asks one of them to close.
use std::collections::BTreeSet;
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::str::FromStr;
use std::time::{Duration, Instant};
use std::{env, thread};

const SYNTAX: &str =
    "Enter list, then stop PID:START. Only use force PID:START if the session is stuck.";
const ANSWER_LIMIT: Duration = Duration::from_secs(120);
const EXIT_LIMIT: Duration = Duration::from_secs(20);
const SHOWN: usize = 8;
// Without --shutdown, wineboot would simulate a restart and run startup programs again.
const REQUEST: [&str; 3] = [
    r"C:\windows\system32\wineboot.exe",
    "--end-session",
    "--shutdown",
];
// A client must use the same synchronization mode as its running server.
const SYNC: [&str; 4] = [
    "WINEESYNC",
    "WINEFSYNC",
    "WINENTSYNC",
    "WINE_DISABLE_FAST_SYNC",
];

pub fn list() -> Result<String, String> {
    Host::current()?.list()
}

pub fn preview(input: &str) -> Result<String, String> {
    Host::current()?.preview(input)
}

/// Sends the request described by `preview` and waits for the session to end.
pub fn apply(input: &str) -> Result<(), String> {
    let host = Host::current()?;
    let session = host.find(input)?;
    if input.trim().starts_with("force ") {
        return host.send(
            &session,
            host.force_request(&session)?,
            EXIT_LIMIT,
            EXIT_LIMIT,
        );
    }
    let request = host.request(&session, &host.loader(&session)?);
    println!(
        "Waiting up to {} seconds for apps to answer. Check their windows for save prompts.",
        ANSWER_LIMIT.as_secs()
    );
    host.send(&session, request, ANSWER_LIMIT, EXIT_LIMIT)
}

struct Host {
    proc: PathBuf,
    servers: PathBuf,
    uid: u32,
}

#[derive(Debug)]
struct Session {
    pid: u32,
    start: u64,
    // Wine names the server folder after the device and inode of the prefix.
    key: String,
    prefix: PathBuf,
    kind: String,
    programs: BTreeSet<String>,
}

impl Host {
    fn current() -> Result<Self, String> {
        let meta = fs::metadata("/proc/self").map_err(|e| format!("Could not read /proc. {e}"))?;
        let uid = id(&meta).2;
        Ok(Self {
            proc: "/proc".into(),
            servers: format!("/tmp/.wine-{uid}").into(),
            uid,
        })
    }

    fn preview(&self, input: &str) -> Result<String, String> {
        let session = self.find(input)?;
        if input.trim().starts_with("force ") {
            let request = self.force_request(&session)?;
            return Ok(format!(
                "Force close session {}:{}\n{}\nCommand   {:?} -k\n\nEvery application in this prefix may lose unsaved work. Use stop first. A forced shutdown may corrupt saves.",
                session.pid,
                session.start,
                session.describe(),
                request.get_program()
            ));
        }
        let loader = self.loader(&session)?;
        Ok(format!(
            "Stop session {}:{}\n{}\nCommand   {loader:?} {}\n\nWine asks every app in this session to close. Save your work first. An app can refuse. Wine ends an app that agrees but keeps running. This request never escalates to a forced stop.",
            session.pid,
            session.start,
            session.describe(),
            REQUEST.join(" "),
        ))
    }

    fn list(&self) -> Result<String, String> {
        let sessions = self.sessions()?;
        if sessions.is_empty() {
            return Ok("No Wine or Proton sessions are running for your user.".into());
        }
        let mut text = format!("Running Wine and Proton sessions. {SYNTAX}");
        for session in &sessions {
            text += &format!(
                "\n\nstop {}:{}\n{}",
                session.pid,
                session.start,
                session.describe()
            );
            if let Err(reason) = self.loader(session) {
                text += &format!("\nUnavailable. {reason}");
            }
        }
        Ok(text)
    }

    fn find(&self, input: &str) -> Result<Session, String> {
        let (pid, start) = parse(input).ok_or(SYNTAX)?;
        self.sessions()?
            .into_iter()
            .find(|session| (session.pid, session.start) == (pid, start))
            .ok_or_else(|| {
                "This session is not running for your user. Enter list to see current sessions."
                    .into()
            })
    }

    fn sessions(&self) -> Result<Vec<Session>, String> {
        let entries = fs::read_dir(&self.proc).map_err(|e| format!("Could not read /proc. {e}"))?;
        let (mut sessions, mut programs) = (Vec::new(), Vec::new());
        for entry in entries.flatten() {
            let Some(pid) = entry.file_name().to_str().and_then(number::<u32>) else {
                continue;
            };
            if !entry.metadata().is_ok_and(|meta| id(&meta).2 == self.uid) {
                continue;
            }
            // Processes can end during the scan, so unreadable ones are skipped.
            let (Some(start), Ok(exe)) = (self.start(pid), fs::read_link(self.file(pid, "exe")))
            else {
                continue;
            };
            let name = exe.file_name().unwrap_or_default().to_string_lossy();
            if !name.starts_with("wine") {
                continue;
            }
            let args = self.strings(pid, "cmdline");
            let vars = self.strings(pid, "environ");
            let prefix = prefix(&vars);
            if !name.starts_with("wineserver") {
                if let (Some(program), Some(prefix)) = (program(&args), prefix) {
                    let inside = self.file(pid, "root");
                    let inside = inside.join(prefix.strip_prefix("/").unwrap_or(&prefix));
                    programs.extend(key(&inside).map(|key| (key, program)));
                }
                continue;
            }
            // wineserver -w and -k only wait for or signal the real server.
            let helper = |arg: &String| {
                arg.starts_with("-w") || arg.starts_with("-k") || arg == "--wait" || arg == "--kill"
            };
            let Ok(folder) = fs::read_link(self.file(pid, "cwd")) else {
                continue;
            };
            let Some(key) = folder.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if folder.parent() != Some(&self.servers)
                || !key.starts_with("server-")
                || args.iter().skip(1).any(helper)
            {
                continue;
            }
            sessions.push(Session {
                pid,
                start,
                key: key.to_owned(),
                prefix: prefix.unwrap_or_else(|| "unknown".into()),
                kind: kind(&exe, &vars),
                programs: BTreeSet::new(),
            });
        }
        for session in &mut sessions {
            let own = programs.iter().filter(|(key, _)| *key == session.key);
            session.programs = own.map(|(_, program)| program.clone()).collect();
        }
        sessions.sort_by_key(|session| session.pid);
        Ok(sessions)
    }

    /// Returns the session's own Wine loader if a client started here would reach that session.
    fn loader(&self, session: &Session) -> Result<PathBuf, String> {
        let file = |name| self.file(session.pid, name);
        if file("root/.flatpak-info").exists() {
            return Err("It belongs to a Flatpak app. Close it from that app.".into());
        }
        let exe = fs::read_link(file("exe")).unwrap_or_default();
        let folder = self.servers.join(&session.key);
        // A mismatch could start a second server or reach another prefix.
        if !same(&exe, &file("exe"))
            || !same(&folder, &file("cwd"))
            || !folder.join("socket").exists()
            || key(&session.prefix).as_ref() != Some(&session.key)
        {
            return Err("Its Wine files, prefix or server socket cannot be reached from here. It may run in a container, or Wine was updated. Close it from its launcher.".into());
        }
        // The 32-bit loader handles 32-bit prefixes, which wine64 refuses.
        let names = if session.prefix.join("drive_c/windows/syswow64").is_dir() {
            ["wine64", "wine"]
        } else {
            ["wine", "wine64"]
        };
        let loader = names
            .iter()
            .map(|name| exe.with_file_name(name))
            .find(|path| path.is_file())
            .ok_or("No Wine loader was found next to its server. Close it from its launcher.")?;
        if self.start(session.pid) != Some(session.start) {
            return Err("The session ended or changed. Enter list again.".into());
        }
        Ok(loader)
    }

    fn force_request(&self, session: &Session) -> Result<Command, String> {
        self.loader(session)?;
        let exe = self.file(session.pid, "exe");
        let server = fs::read_link(&exe).map_err(|e| e.to_string())?;
        if !matches!(
            server.file_name().and_then(|v| v.to_str()),
            Some("wineserver" | "wineserver64")
        ) || !same(&server, &exe)
        {
            return Err("Cannot verify the Wine server executable.".into());
        }
        let mut command = Command::new(server);
        command
            .arg("-k")
            .stdin(Stdio::null())
            .env("WINEPREFIX", &session.prefix);
        Ok(command)
    }

    fn request(&self, session: &Session, loader: &Path) -> Command {
        let mut command = Command::new(loader);
        command.args(REQUEST).stdin(Stdio::null());
        for (name, _) in env::vars_os() {
            if name.to_string_lossy().starts_with("WINE") {
                command.env_remove(name);
            }
        }
        // Other variables stay out because the session may come from a sandbox.
        let vars = self.strings(session.pid, "environ");
        for name in SYNC {
            if let Some(value) = var(&vars, name) {
                command.env(name, value);
            }
        }
        command
            .env("WINEPREFIX", &session.prefix)
            .env("WINEDEBUG", "-all");
        command
    }

    fn send(
        &self,
        session: &Session,
        mut request: Command,
        answer: Duration,
        exit: Duration,
    ) -> Result<(), String> {
        let pause = || thread::sleep(Duration::from_millis(100));
        if self.start(session.pid) != Some(session.start) {
            return Err("The session ended or changed. Nothing was sent.".into());
        }
        let mut child = request
            .spawn()
            .map_err(|e| format!("Could not start Wine. {e}"))?;
        let limit = Instant::now() + answer;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < limit => pause(),
                _ => {
                    // This ends only the request that LinuxCraft started.
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("The apps did not answer in time. LinuxCraft stopped waiting. Some apps may have closed.".into());
                }
            }
        };
        if !status.success() {
            return Err(format!(
                "An app refused to close, or Wine could not send the request ({status}). Some apps may have closed."
            ));
        }
        // The server stays for a few seconds after its last app.
        let limit = Instant::now() + exit;
        while self.start(session.pid) == Some(session.start) {
            if Instant::now() >= limit {
                return Err("Wine sent the request, but the session is still running. Check the session list before trying again.".into());
            }
            pause();
        }
        Ok(())
    }

    fn file(&self, pid: u32, name: &str) -> PathBuf {
        self.proc.join(pid.to_string()).join(name)
    }

    /// The start time tells a process apart from a later one with the same PID.
    fn start(&self, pid: u32) -> Option<u64> {
        let stat = fs::read(self.file(pid, "stat")).ok()?;
        let stat = String::from_utf8_lossy(&stat);
        // The name in parentheses can contain spaces and parentheses.
        let mut fields = stat.rsplit_once(')')?.1.split_whitespace();
        if matches!(fields.next()?, "Z" | "X") {
            return None;
        }
        fields.nth(18)?.parse().ok()
    }

    fn strings(&self, pid: u32, name: &str) -> Vec<String> {
        let data = fs::read(self.file(pid, name)).unwrap_or_default();
        data.split(|byte| *byte == 0)
            .filter(|part| !part.is_empty())
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .collect()
    }
}

impl Session {
    fn describe(&self) -> String {
        // Debug formatting escapes control characters in names from other programs.
        let mut names: Vec<_> = self
            .programs
            .iter()
            .map(|name| format!("{name:?}"))
            .collect();
        if names.len() > SHOWN {
            let more = names.len() - SHOWN;
            names.truncate(SHOWN);
            names.push(format!("{more} more"));
        }
        if names.is_empty() {
            names.push("none identified".into());
        }
        format!(
            "Type      {}\nPrefix    {:?}\nPrograms  {}",
            self.kind,
            self.prefix,
            names.join(", ")
        )
    }
}

fn parse(input: &str) -> Option<(u32, u64)> {
    let (action, target) = input.trim().split_once(' ')?;
    if !matches!(action, "stop" | "force") {
        return None;
    }
    let (pid, start) = target.split_once(':')?;
    Some((number(pid)?, number(start)?))
}

// FromStr also accepts a leading plus sign.
fn number<T: FromStr>(text: &str) -> Option<T> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then_some(text)?
        .parse()
        .ok()
}

fn var<'a>(vars: &'a [String], name: &str) -> Option<&'a str> {
    vars.iter()
        .find_map(|var| var.strip_prefix(name)?.strip_prefix('='))
}

fn prefix(vars: &[String]) -> Option<PathBuf> {
    var(vars, "WINEPREFIX")
        .map(PathBuf::from)
        .or_else(|| var(vars, "HOME").map(|home| Path::new(home).join(".wine")))
        .filter(|path| path.has_root())
}

fn kind(exe: &Path, vars: &[String]) -> String {
    let proton = var(vars, "STEAM_COMPAT_DATA_PATH").is_some()
        || exe.to_string_lossy().to_lowercase().contains("proton");
    let name = if proton { "Proton" } else { "Wine" };
    match var(vars, "SteamAppId").and_then(number::<u64>) {
        Some(app) if app > 0 => format!("{name}, Steam app {app}"),
        _ => name.into(),
    }
}

/// Returns the program name, or nothing for Wine's own services.
fn program(args: &[String]) -> Option<String> {
    let path = args
        .iter()
        .find(|arg| arg.to_ascii_lowercase().ends_with(".exe"))?;
    if path.to_ascii_lowercase().starts_with(r"c:\windows\") {
        return None;
    }
    path.rsplit(['\\', '/']).next().map(str::to_owned)
}

fn key(prefix: &Path) -> Option<String> {
    let (dev, ino, _) = id(&fs::metadata(prefix).ok()?);
    Some(format!("server-{dev:x}-{ino:x}"))
}

fn same(a: &Path, b: &Path) -> bool {
    matches!((fs::metadata(a), fs::metadata(b)), (Ok(a), Ok(b)) if id(&a) == id(&b))
}

/// Device, inode and owner.
#[cfg(target_os = "linux")]
fn id(meta: &Metadata) -> (u64, u64, u32) {
    use std::os::unix::fs::MetadataExt;
    (meta.dev(), meta.ino(), meta.uid())
}

// main refuses other systems before this module runs.
#[cfg(not(target_os = "linux"))]
fn id(_: &Metadata) -> (u64, u64, u32) {
    unreachable!("LinuxCraft requires Linux.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_one_exact_session() {
        assert_eq!(parse("stop 12:345"), Some((12, 345)));
        for input in [
            "",
            "list",
            "stop",
            "stop 12",
            "stop 12:",
            "stop :3",
            "stop all",
            "stop -1:3",
            "stop +1:3",
            "stop 1:2 3:4",
            "stop 1:2:3",
            "stop  1:2",
            "stop 1:2\nstop 3:4",
            "kill 1:2",
            "stop 4294967296:1",
        ] {
            assert_eq!(parse(input), None, "{input:?}");
        }
    }

    #[test]
    fn names_programs_without_wine_services() {
        let name = |args: &[&str]| program(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(
            name(&[r"Z:\games\My Game.EXE", "-w"]).as_deref(),
            Some("My Game.EXE")
        );
        assert_eq!(name(&["wine", "/games/a.exe"]).as_deref(), Some("a.exe"));
        assert_eq!(name(&[r"C:\windows\system32\services.exe"]), None);
        assert_eq!(name(&["wine"]), None);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod linux_tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::TempDir;

    const ZERO: Duration = Duration::ZERO;
    const LONG: Duration = Duration::from_secs(10);

    fn fixture() -> (TempDir, Host) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for name in ["proc", "servers", "bin", "prefix/drive_c/windows/syswow64"] {
            fs::create_dir_all(root.join(name)).unwrap();
        }
        for name in ["wineserver", "wine", "wine64", "wine64-preloader"] {
            fs::write(root.join("bin").join(name), "").unwrap();
        }
        let folder = root
            .join("servers")
            .join(key(&root.join("prefix")).unwrap());
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("socket"), "").unwrap();
        let host = Host {
            proc: root.join("proc"),
            servers: root.join("servers"),
            uid: id(&fs::metadata(&root).unwrap()).2,
        };
        process(&host, 10, "wineserver", &["wineserver"]);
        process(&host, 11, "wine64-preloader", &[r"Z:\games\game.exe"]);
        (dir, host)
    }

    fn process(host: &Host, pid: u32, exe: &str, args: &[&str]) {
        let root = host.proc.parent().unwrap();
        let prefix = root.join("prefix");
        let dir = host.proc.join(pid.to_string());
        fs::create_dir(&dir).unwrap();
        symlink(root.join("bin").join(exe), dir.join("exe")).unwrap();
        symlink(host.servers.join(key(&prefix).unwrap()), dir.join("cwd")).unwrap();
        symlink("/", dir.join("root")).unwrap();
        fs::write(dir.join("cmdline"), args.join("\0") + "\0").unwrap();
        let vars = format!(
            "WINEPREFIX={}\0WINEFSYNC=1\0WINEDLLPATH=/bad\0SteamAppId=570\0",
            prefix.display()
        );
        fs::write(dir.join("environ"), vars).unwrap();
        stat(host, pid, "S", 500);
    }

    fn stat(host: &Host, pid: u32, state: &str, start: u64) {
        let text = format!("{pid} (a) b) {state} {}{start} 0 0\n", "0 ".repeat(18));
        fs::write(host.file(pid, "stat"), text).unwrap();
    }

    #[test]
    fn force_only_targets_one_verified_prefix() {
        let (_dir, host) = fixture();
        let session = host.find("force 10:500").unwrap();
        assert!(
            host.preview("force 10:500")
                .unwrap()
                .contains("corrupt saves")
        );
        let command = host.force_request(&session).unwrap();
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["-k"]);
        assert!(
            command
                .get_envs()
                .any(|(k, v)| k == "WINEPREFIX" && v == Some(session.prefix.as_os_str()))
        );
        assert!(host.preview("force 10:499").is_err());
        assert!(host.preview("force all").is_err());
        stat(&host, 10, "S", 501);
        assert!(host.force_request(&session).is_err());
    }

    #[test]
    fn lists_and_previews_one_session() {
        let (_dir, host) = fixture();
        process(&host, 12, "wineserver", &["wineserver", "-w"]);
        let sessions = host.sessions().unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!((sessions[0].pid, sessions[0].start), (10, 500));
        assert_eq!(sessions[0].kind, "Wine, Steam app 570");
        let list = host.list().unwrap();
        assert!(list.contains("stop 10:500") && list.contains("\"game.exe\""));
        assert!(!list.contains("Unavailable"));
        let text = host.preview("stop 10:500").unwrap();
        assert!(text.contains("wine64\"") && text.contains("--end-session --shutdown"));
        assert_eq!(host.preview("stop").unwrap_err(), SYNTAX);
        assert!(host.preview("stop 11:500").is_err());
    }

    #[test]
    fn ignores_other_users_and_reused_pids() {
        let (_dir, mut host) = fixture();
        stat(&host, 10, "S", 501);
        assert!(host.find("stop 10:500").is_err());
        stat(&host, 10, "Z", 500);
        assert!(host.find("stop 10:500").is_err());
        stat(&host, 10, "S", 500);
        assert!(host.find("stop 10:500").is_ok());
        host.uid += 1;
        assert!(host.sessions().unwrap().is_empty());
    }

    #[test]
    fn refuses_sessions_it_cannot_reach() {
        let (dir, host) = fixture();
        let session = host.find("stop 10:500").unwrap();
        let socket = host.servers.join(&session.key).join("socket");
        fs::remove_file(&socket).unwrap();
        assert!(host.loader(&session).is_err());
        fs::write(&socket, "").unwrap();
        assert!(host.loader(&session).is_ok());
        let prefix = dir.path().join("prefix");
        fs::rename(&prefix, dir.path().join("old")).unwrap();
        fs::create_dir(&prefix).unwrap();
        assert!(host.loader(&session).is_err());
        assert!(host.list().unwrap().contains("Unavailable"));
    }

    #[test]
    fn builds_a_request_for_the_selected_prefix_only() {
        let (_dir, host) = fixture();
        let session = host.find("stop 10:500").unwrap();
        let request = host.request(&session, &host.loader(&session).unwrap());
        assert!(request.get_args().eq(REQUEST));
        let value = |name: &str| request.get_envs().find(|(key, _)| *key == name);
        let value = |name| value(name).and_then(|(_, value)| value);
        assert_eq!(value("WINEPREFIX"), Some(session.prefix.as_os_str()));
        assert_eq!(value("WINEFSYNC"), Some("1".as_ref()));
        assert_eq!(value("WINEDLLPATH"), None);
    }

    #[test]
    fn reports_whether_the_session_ended() {
        let (_dir, host) = fixture();
        let session = host.find("stop 10:500").unwrap();
        let send = |program: &str, args: &[&str], answer| {
            let mut command = Command::new(program);
            command.args(args);
            host.send(&session, command, answer, ZERO)
        };
        assert!(send("false", &[], LONG).unwrap_err().contains("refused"));
        assert!(
            send("true", &[], LONG)
                .unwrap_err()
                .contains("still running")
        );
        assert!(
            send("sleep", &["60"], ZERO)
                .unwrap_err()
                .contains("in time")
        );
        let stat = host.file(10, "stat");
        let stat = stat.to_str().unwrap();
        assert_eq!(send("rm", &[stat], LONG), Ok(()));
        assert!(
            send("true", &[], LONG)
                .unwrap_err()
                .contains("Nothing was sent")
        );
    }
}
