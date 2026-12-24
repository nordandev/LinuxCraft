// Made by Nordan
// Input: install | check | start | copy user@host
use crate::system::{Manager, System, available};
use std::{
    env, fs,
    io::{self, IsTerminal, Read},
    net::{Ipv4Addr, Ipv6Addr},
    path::Path,
    process::{Command, Stdio},
};

const USAGE: &str = "Enter install, check, start or copy user@host.";
const TARGET: &str = "Enter one user@host with a plain user name and a host name or IP address. For another port, use a host alias from ~/.ssh/config.";
const MAX_INPUT: usize = 300;
const MAX_KEY: usize = 1024;
// The type, the length prefix and the first bits of a 32-byte key, in base64.
const KEY_PREFIX: &str = "AAAAC3NzaC1lZDI1NTE5AAAAI";
const SHOWN: [&str; 6] = [
    "port",
    "listenaddress",
    "permitrootlogin",
    "pubkeyauthentication",
    "passwordauthentication",
    "kbdinteractiveauthentication",
];

type Args = Vec<&'static str>;

#[derive(Debug, PartialEq)]
enum Action<'a> {
    Install,
    Check,
    Start,
    Copy(&'a str),
}

fn parse(input: &str) -> Result<Action<'_>, String> {
    if input.len() > MAX_INPUT || !input.bytes().all(|b| (b' '..=b'~').contains(&b)) {
        return Err(USAGE.into());
    }
    match input.split_once(' ') {
        None if input == "install" => Ok(Action::Install),
        None if input == "check" => Ok(Action::Check),
        None if input == "start" => Ok(Action::Start),
        Some(("copy", target)) if valid_target(target) => Ok(Action::Copy(target)),
        Some(("copy", _)) => Err(TARGET.into()),
        _ => Err(USAGE.into()),
    }
}

fn valid_target(target: &str) -> bool {
    target.split_once('@').is_some_and(|(user, host)| {
        user.len() <= 32
            && user.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
            && user
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            && valid_host(host)
    })
}

fn valid_host(host: &str) -> bool {
    if host.contains(':') {
        return host.parse::<Ipv6Addr>().is_ok();
    }
    let last = host.rsplit('.').next().unwrap_or_default();
    if last.bytes().all(|b| b.is_ascii_digit()) {
        return host.parse::<Ipv4Addr>().is_ok();
    }
    host.len() <= 253
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

// ssh-copy-id sends every line of the file, so accept exactly one key.
fn public_key(text: &str) -> Result<String, String> {
    let line = text.strip_suffix('\n').unwrap_or(text);
    let mut fields = line.splitn(3, ' ');
    match (fields.next(), fields.next()) {
        (Some("ssh-ed25519"), Some(key))
            if text.len() <= MAX_KEY
                && !line.chars().any(char::is_control)
                && key.len() == 68
                && key.starts_with(KEY_PREFIX)
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"+/".contains(&b)) =>
        {
            Ok(format!("ssh-ed25519 {key}"))
        }
        _ => Err("Expected a public key file with a single Ed25519 key.".into()),
    }
}

fn read_key(path: &str) -> Result<String, String> {
    let read = || -> io::Result<String> {
        // Opening a pipe would block.
        if !fs::metadata(path)?.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut text = String::new();
        fs::File::open(path)?
            .take(MAX_KEY as u64 + 1)
            .read_to_string(&mut text)?;
        Ok(text)
    };
    let text = read().map_err(|e| {
        format!("Cannot read {path}: {e}. Create an Ed25519 SSH key in the default location first.")
    })?;
    public_key(&text)
}

fn units(manager: Manager) -> &'static [&'static str] {
    match manager {
        Manager::Pacman => &["sshd.service"],
        Manager::Apt => &["ssh.service", "ssh.socket"],
        Manager::Dnf => &["sshd.service", "sshd.socket"],
    }
}

fn systemctl(options: &[&'static str], units: &[&'static str]) -> Args {
    [&["systemctl"][..], options, units].concat()
}

fn package(manager: Manager) -> &'static str {
    match manager {
        Manager::Pacman => "openssh",
        Manager::Apt | Manager::Dnf => "openssh-server",
    }
}

struct Install {
    mask: Option<Args>,
    package: Args,
    unmask: Option<Args>,
    disable: Args,
}

impl Install {
    fn new(manager: Manager) -> Self {
        // Debian packages start the server while installing. Fedora presets may enable it.
        let mask = |verb| {
            (manager == Manager::Apt).then(|| systemctl(&[verb, "--runtime"], units(manager)))
        };
        let mut install = match manager {
            Manager::Pacman => vec!["pacman", "-S", "--needed"],
            Manager::Apt => vec!["apt-get", "--no-assume-yes", "install"],
            Manager::Dnf => vec!["dnf", "--setopt=assumeyes=0", "install"],
        };
        install.push(package(manager));
        Self {
            mask: mask("mask"),
            package: install,
            unmask: mask("unmask"),
            disable: systemctl(&["disable"], units(manager)),
        }
    }

    fn lines(&self) -> String {
        [
            self.mask.as_ref(),
            Some(&self.package),
            self.unmask.as_ref(),
            Some(&self.disable),
        ]
        .into_iter()
        .flatten()
        .map(|args| line(args))
        .collect::<Vec<_>>()
        .join("\n")
    }

    fn run(&self, manager: Manager) -> Result<(), String> {
        let optional = |args: &Option<Args>| args.as_ref().map_or(Ok(()), |a| sudo(a));
        let installed = optional(&self.mask).and_then(|()| sudo(&self.package));
        // Clean up after a failed or declined installation too.
        let unmasked = optional(&self.unmask);
        let disabled = match sshd() {
            Some(_) => sudo(&self.disable),
            None => Ok(()),
        };
        let errors: Vec<_> = [installed, unmasked, disabled]
            .into_iter()
            .filter_map(Result::err)
            .collect();
        if !errors.is_empty() {
            return Err(errors.join("\n"));
        }
        if sshd().is_none() {
            return Err("The package was installed, but sshd was not found.".into());
        }
        let enabled = state("is-enabled", manager)?
            .lines()
            .any(|s| s.starts_with("enabled"));
        if enabled || running(manager)? {
            return Err("The SSH server was installed, but it is running or starts at boot. Turn it off if you do not want connections.".into());
        }
        println!("The SSH server is installed and turned off.");
        Ok(())
    }
}

// sshd -T needs host keys, and on Debian the runtime directory that the service creates.
fn prepare(manager: Manager) -> Args {
    match manager {
        Manager::Pacman => vec!["systemctl", "start", "sshdgenkeys.service"],
        Manager::Apt => vec!["mkdir", "-p", "-m", "755", "/run/sshd"],
        Manager::Dnf => vec!["systemctl", "start", "sshd-keygen.target"],
    }
}

fn settings(output: &str) -> Result<String, String> {
    if output.lines().any(|l| l == "permitemptypasswords yes") {
        return Err("The server configuration allows empty passwords. Set PermitEmptyPasswords no before starting it.".into());
    }
    let shown: Vec<_> = output
        .lines()
        .filter(|l| l.split(' ').next().is_some_and(|key| SHOWN.contains(&key)))
        .collect();
    if shown.is_empty() {
        return Err("Could not read the server configuration.".into());
    }
    Ok(shown.join("\n"))
}

fn check(manager: Manager, sshd: &str) -> Result<(), String> {
    sudo(&prepare(manager))?;
    let result = Command::new("sudo")
        .args([sshd, "-T"])
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("Could not run sudo: {e}"))?;
    if !result.status.success() {
        return Err("The server configuration is not valid. Nothing was started.".into());
    }
    let shown = settings(&String::from_utf8_lossy(&result.stdout))?;
    println!("The configuration is valid. Match blocks are not applied.\n{shown}");
    Ok(())
}

fn copy_args<'a>(path: &'a str, target: &'a str) -> [&'a str; 7] {
    [
        "-i",
        path,
        "-o",
        "StrictHostKeyChecking=ask",
        "-o",
        "ForwardAgent=no",
        target,
    ]
}

fn line(args: &[&str]) -> String {
    format!("sudo {}", args.join(" "))
}

fn succeed(program: &str, args: &[&str], name: &str) -> Result<(), String> {
    let status = Command::new(program)
        .args(args)
        .status()
        .map_err(|e| format!("Could not run {program}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{name} failed ({status})."))
    }
}

fn sudo(args: &[&str]) -> Result<(), String> {
    succeed("sudo", args, &args.join(" "))
}

fn sshd() -> Option<&'static str> {
    ["/usr/sbin/sshd", "/usr/bin/sshd"]
        .into_iter()
        .find(|path| Path::new(path).is_file())
}

// These commands return an error code for a unit that is off, so only read the output.
fn state(verb: &str, manager: Manager) -> Result<String, String> {
    let result = Command::new("systemctl")
        .arg(verb)
        .args(units(manager))
        .env("LC_ALL", "C")
        .output()
        .map_err(|e| format!("Could not run systemctl: {e}"))?;
    Ok(String::from_utf8_lossy(&result.stdout).into_owned())
}

fn any_running(states: &str, expected: usize) -> Result<bool, String> {
    if states.lines().count() != expected {
        return Err("Could not read the SSH service state.".into());
    }
    Ok(states
        .lines()
        .any(|s| !matches!(s, "inactive" | "failed" | "unknown")))
}

fn running(manager: Manager) -> Result<bool, String> {
    any_running(&state("is-active", manager)?, units(manager).len())
}

fn host() -> Result<(System, Manager), String> {
    if !Path::new("/run/systemd/system").is_dir()
        || !["systemctl", "sudo"].into_iter().all(available)
    {
        return Err("Requires systemd and sudo.".into());
    }
    let system = System::detect();
    let manager = system.manager.ok_or(
        "Requires a distribution with pacman, apt or dnf. Image-based systems are not supported.",
    )?;
    Ok((system, manager))
}

enum Plan {
    Install(Manager),
    Check(Manager, &'static str),
    Start(Manager, &'static str),
    Copy {
        path: String,
        key: String,
        target: String,
    },
}

impl Plan {
    fn read(input: &str) -> Result<Self, String> {
        let action = parse(input)?;
        if let Action::Copy(target) = action {
            return Self::copy(target);
        }
        let (system, manager) = host()?;
        let sshd = sshd();
        if action == Action::Install {
            if sshd.is_some() {
                return Err("The SSH server is already installed.".into());
            }
            let name = package(manager);
            if system.repository.is_some_and(|r| !r.contains(name)) {
                return Err(format!(
                    "{name} is not in the local package index. Refresh it first."
                ));
            }
            // Keep a runtime mask that someone else created.
            if manager == Manager::Apt
                && units(manager)
                    .iter()
                    .any(|unit| fs::symlink_metadata(format!("/run/systemd/system/{unit}")).is_ok())
            {
                return Err("The SSH service has a runtime override. Remove it first.".into());
            }
            return Ok(Self::Install(manager));
        }
        let sshd = sshd.ok_or("The SSH server is not installed. Use install first.")?;
        if action == Action::Check {
            return Ok(Self::Check(manager, sshd));
        }
        if running(manager)? {
            return Err("The SSH server is already running.".into());
        }
        Ok(Self::Start(manager, sshd))
    }

    fn copy(target: &str) -> Result<Self, String> {
        if !available("ssh-copy-id") {
            return Err("Requires ssh-copy-id from the OpenSSH client package.".into());
        }
        let home = env::var("HOME")
            .ok()
            .filter(|home| home.starts_with('/') && !home.chars().any(char::is_control))
            .ok_or("Could not find your home directory.")?;
        let path = format!("{home}/.ssh/id_ed25519.pub");
        let key = read_key(&path)?;
        if !Path::new(&format!("{home}/.ssh/id_ed25519")).is_file() {
            return Err("The private key for ~/.ssh/id_ed25519.pub is missing.".into());
        }
        Ok(Self::Copy {
            path,
            key,
            target: target.to_owned(),
        })
    }

    fn describe(&self) -> String {
        match self {
            Self::Install(manager) => format!(
                "Install the OpenSSH server and leave it turned off, also after a restart. If you interrupt this, run the last command yourself.\n\n{}",
                Install::new(*manager).lines()
            ),
            Self::Check(manager, sshd) => format!(
                "Check the SSH server configuration and show the main settings. This creates missing host keys or a runtime directory if the system needs them. It does not start the server.\n\n{}\n{}",
                line(&prepare(*manager)),
                line(&[sshd, "-T"])
            ),
            Self::Start(manager, sshd) => format!(
                "High risk. Other computers will be able to try to sign in to this one, from any network that can reach it. Password sign-in may be allowed. Use check first to see the settings. The server starts only if its configuration is valid. Startup at boot and the firewall stay unchanged.\n\n{}\n{}\n{}\n\nTo stop it:\n{}",
                line(&prepare(*manager)),
                line(&[sshd, "-T"]),
                line(&systemctl(&["start"], &units(*manager)[..1])),
                line(&systemctl(&["stop"], units(*manager)))
            ),
            Self::Copy { path, key, target } => {
                let quoted = format!("'{}'", path.replace('\'', r"'\''"));
                format!(
                    "Let this public key sign in as {target}. Only continue if you manage that account. ssh asks for its password. For a new host, compare the fingerprint with one from a trusted source before you answer yes. Your SSH configuration applies, including host aliases.\n\n{key}\n\nssh-copy-id {}",
                    copy_args(&quoted, target).join(" ")
                )
            }
        }
    }
}

pub fn preview(input: &str) -> Result<String, String> {
    Plan::read(input).map(|plan| plan.describe())
}

pub fn apply(input: &str) -> Result<(), String> {
    if !io::stdin().is_terminal() {
        return Err("Changes require an interactive terminal.".into());
    }
    match Plan::read(input)? {
        Plan::Install(manager) => Install::new(manager).run(manager),
        Plan::Check(manager, sshd) => check(manager, sshd),
        Plan::Start(manager, sshd) => {
            check(manager, sshd)?;
            sudo(&systemctl(&["start"], &units(manager)[..1]))?;
            if !running(manager)? {
                return Err("The SSH server did not stay running. Check its journal.".into());
            }
            println!("The SSH server is running.");
            Ok(())
        }
        Plan::Copy { path, target, .. } => {
            succeed("ssh-copy-id", &copy_args(&path, &target), "ssh-copy-id")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANAGERS: [Manager; 3] = [Manager::Pacman, Manager::Apt, Manager::Dnf];

    fn key() -> String {
        format!("{KEY_PREFIX}{}", "A".repeat(43))
    }

    #[test]
    fn input_is_one_known_action() {
        assert_eq!(parse("install"), Ok(Action::Install));
        assert_eq!(parse("check"), Ok(Action::Check));
        assert_eq!(parse("start"), Ok(Action::Start));
        for input in [
            "",
            "Install",
            "install ",
            " install",
            "install start",
            "start\n",
            "install\ncopy a@b",
            "copy",
            "stop",
        ] {
            assert!(parse(input).is_err(), "{input:?}");
        }
    }

    #[test]
    fn copy_takes_one_plain_target() {
        for target in [
            "me@server",
            "_svc.a-b@host-1.example.org",
            "me@192.0.2.10",
            "me@2001:db8::1",
        ] {
            assert_eq!(parse(&format!("copy {target}")), Ok(Action::Copy(target)));
        }
        for target in [
            "",
            "server",
            "@server",
            "me@",
            "-oProxyCommand=x@host",
            "me@-oProxyCommand=x",
            "me@host other@host",
            "me@host -f",
            " me@host",
            "me@host ",
            "me@host\n",
            "me@a@b",
            "me@host:22",
            "me@[::1]",
            "me@host.",
            "me@a..b",
            "me@256.1.1.1",
            "me@1",
            "me@host;id",
            "me@$(id)",
            "ssh://me@host",
            "m\u{e9}@host",
        ] {
            assert!(parse(&format!("copy {target}")).is_err(), "{target:?}");
        }
        assert!(valid_target(&format!("{}@h", "u".repeat(32))));
        assert!(!valid_target(&format!("{}@h", "u".repeat(33))));
        assert!(!valid_target(&format!("u@{}", "h".repeat(64))));
        assert!(!valid_target(&format!("u@{}h", "h.".repeat(127))));
    }

    #[test]
    fn only_a_single_ed25519_public_key_is_accepted() {
        let key = key();
        let line = format!("ssh-ed25519 {key}");
        for text in [
            line.clone(),
            format!("{line}\n"),
            format!("{line} me at home\n"),
        ] {
            assert_eq!(public_key(&text), Ok(line.clone()));
        }
        for text in [
            String::new(),
            "-----BEGIN OPENSSH PRIVATE KEY-----\n".into(),
            format!("{line}\n{line}\n"),
            format!("command=\"id\" {line}"),
            format!("ssh-rsa {key}"),
            format!("{line}A"),
            format!("ssh-ed25519 {}!", &key[..67]),
            format!("ssh-ed25519 {}", "A".repeat(68)),
            format!("{line} \u{1b}[2J"),
            format!("{line} {}", "c".repeat(MAX_KEY)),
        ] {
            assert!(public_key(&text).is_err(), "{text:?}");
        }
    }

    #[test]
    fn key_file_is_read_with_a_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("key.pub");
        let name = path.to_str().unwrap();
        assert!(read_key(name).is_err());
        assert!(read_key(dir.path().to_str().unwrap()).is_err());
        fs::write(&path, format!("ssh-ed25519 {} me\n", key())).unwrap();
        assert_eq!(read_key(name), Ok(format!("ssh-ed25519 {}", key())));
        fs::write(&path, "x".repeat(MAX_KEY * 2)).unwrap();
        assert!(read_key(name).is_err());
    }

    #[test]
    fn install_leaves_the_server_off_and_asks_first() {
        for manager in MANAGERS {
            let plan = Install::new(manager);
            let lines = plan.lines();
            let last = format!("sudo systemctl disable {}", units(manager).join(" "));
            assert!(lines.ends_with(&last));
            for word in ["-y", "--noconfirm", "start", "enable"] {
                assert!(!lines.split_whitespace().any(|arg| arg == word));
            }
            assert_eq!(plan.mask.is_some(), manager == Manager::Apt);
            assert_eq!(plan.unmask.is_some(), manager == Manager::Apt);
        }
        assert_eq!(
            Install::new(Manager::Apt).lines(),
            "sudo systemctl mask --runtime ssh.service ssh.socket\nsudo apt-get --no-assume-yes install openssh-server\nsudo systemctl unmask --runtime ssh.service ssh.socket\nsudo systemctl disable ssh.service ssh.socket"
        );
    }

    #[test]
    fn start_warns_and_checks_the_configuration_first() {
        for manager in MANAGERS {
            let text = Plan::Start(manager, "/usr/sbin/sshd").describe();
            let start = format!("sudo systemctl start {}\n", units(manager)[0]);
            assert!(text.starts_with("High risk."));
            assert!(text.find("sshd -T").unwrap() < text.find(&start).unwrap());
            assert!(!text.contains("systemctl enable"));
            let text = Plan::Check(manager, "/usr/sbin/sshd").describe();
            assert!(!text.contains(&start));
        }
    }

    #[test]
    fn copy_preview_shows_the_key_and_keeps_host_checks() {
        let text = Plan::Copy {
            path: "/home/a'b/.ssh/id_ed25519.pub".into(),
            key: "ssh-ed25519 KEY".into(),
            target: "me@host".into(),
        }
        .describe();
        assert!(text.contains("\n\nssh-ed25519 KEY\n\n"));
        assert!(text.ends_with(
            r"ssh-copy-id -i '/home/a'\''b/.ssh/id_ed25519.pub' -o StrictHostKeyChecking=ask -o ForwardAgent=no me@host"
        ));
    }

    #[test]
    fn settings_are_filtered_and_empty_passwords_are_refused() {
        assert_eq!(
            settings(
                "port 22\nportforward x\npermitemptypasswords no\npasswordauthentication yes\n"
            ),
            Ok("port 22\npasswordauthentication yes".into())
        );
        assert!(settings("port 22\npermitemptypasswords yes\n").is_err());
        assert!(settings("").is_err());
    }

    #[test]
    fn unknown_service_state_is_not_treated_as_off() {
        assert_eq!(any_running("inactive\nfailed\n", 2), Ok(false));
        assert_eq!(any_running("inactive\nactive\n", 2), Ok(true));
        assert_eq!(any_running("activating\n", 1), Ok(true));
        assert!(any_running("", 1).is_err());
    }
}
