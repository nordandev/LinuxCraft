// Made by Nordan
use crate::system::available;
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

const SYNTAX: &str = "Enter user or system, a name, optional restart=on-failure and memory=MIB, then an absolute program path and its arguments. For example: user sync memory=256 /usr/bin/syncthing serve";
const MAX_INPUT: usize = 1024;
const MAX_ARGS: usize = 32;
// With the prefix, the name fits the 31 characters systemd accepts for a dynamic user.
const MAX_NAME: usize = 20;
// Shells, and launchers that could start one or ask for more access.
const REFUSED: &[&str] = &[
    "ash",
    "bash",
    "busybox",
    "csh",
    "dash",
    "doas",
    "elvish",
    "env",
    "fish",
    "ksh",
    "mksh",
    "nu",
    "pkexec",
    "pwsh",
    "rbash",
    "run0",
    "sh",
    "su",
    "sudo",
    "systemd-run",
    "tcsh",
    "toybox",
    "xonsh",
    "zsh",
];

#[derive(Debug, PartialEq)]
struct Unit<'a> {
    system: bool,
    name: &'a str,
    restart: bool,
    memory: Option<u32>,
    program: &'a str,
    args: Vec<&'a str>,
}

struct Plan<'a> {
    unit: Unit<'a>,
    path: PathBuf,
    content: String,
}

fn parse(input: &str) -> Result<Unit<'_>, String> {
    // Without quotes, backslashes, $, % or semicolons, systemd reads every word literally.
    if input.len() > MAX_INPUT
        || !input
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" _-./:=,@+".contains(&b))
    {
        return Err(format!(
            "Use up to {MAX_INPUT} letters, digits, spaces and _ - . / : = , @ +. Quotes and variables are not supported."
        ));
    }
    let mut words = input.split_ascii_whitespace();
    let system = match words.next() {
        Some("user") => false,
        Some("system") => true,
        _ => return Err(SYNTAX.into()),
    };
    let name = words.next().ok_or(SYNTAX)?;
    if name.len() > MAX_NAME
        || !name.starts_with(|c: char| c.is_ascii_lowercase())
        || name.ends_with('-')
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(format!(
            "Start the name with a lower-case letter. Use up to {MAX_NAME} lower-case letters, digits and hyphens. Do not end it with a hyphen."
        ));
    }
    let (mut restart, mut memory) = (false, None);
    let program = loop {
        let word = words.next().ok_or(SYNTAX)?;
        if word.starts_with('/') {
            break word;
        }
        match word.split_once('=') {
            Some(("restart", "on-failure")) if !restart => restart = true,
            Some(("memory", value)) if memory.is_none() => {
                memory = value
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (16..=65536).contains(n));
                if memory.is_none() {
                    return Err("Set memory from 16 to 65536 MiB.".into());
                }
            }
            _ => return Err(SYNTAX.into()),
        }
    };
    if program
        .split('/')
        .skip(1)
        .any(|part| matches!(part, "" | "." | ".."))
    {
        return Err("Enter the full program path without empty, . or .. parts.".into());
    }
    if refused(Path::new(program)) {
        return Err("Shells and privilege tools are not supported.".into());
    }
    let args: Vec<_> = words.collect();
    if args.len() > MAX_ARGS {
        return Err(format!("Use up to {MAX_ARGS} arguments."));
    }
    Ok(Unit {
        system,
        name,
        restart,
        memory,
        program,
        args,
    })
}

fn refused(program: &Path) -> bool {
    let name = program.file_name().unwrap_or_default().to_string_lossy();
    // Also match versioned names such as ksh93 and zsh-5.9.
    let base = name.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-'));
    REFUSED.contains(&&*name) || REFUSED.contains(&base)
}

impl Unit<'_> {
    fn file(&self) -> String {
        format!("linuxcraft-{}.service", self.name)
    }

    fn manager(&self) -> &'static str {
        if self.system { "system" } else { "user" }
    }

    fn target(&self) -> &'static str {
        if self.system {
            "multi-user.target"
        } else {
            "default.target"
        }
    }

    fn render(&self) -> String {
        let mut text = format!("[Unit]\nDescription=LinuxCraft {}\n", self.name);
        if self.restart {
            text += "StartLimitIntervalSec=60\nStartLimitBurst=5\n";
        }
        text += &format!("\n[Service]\nType=exec\nExecStart={}", self.program);
        for arg in &self.args {
            text += &format!(" {arg}");
        }
        text += "\nNoNewPrivileges=yes\nUMask=0077\n";
        if self.restart {
            text += "Restart=on-failure\nRestartSec=5\n";
        }
        if let Some(memory) = self.memory {
            text += &format!("MemoryMax={memory}M\n");
        }
        if self.system {
            text += "DynamicUser=yes\nCapabilityBoundingSet=\nPrivateDevices=yes\nProtectHome=yes\nProtectControlGroups=yes\nProtectKernelModules=yes\nProtectKernelTunables=yes\n";
        }
        text + &format!("\n[Install]\nWantedBy={}\n", self.target())
    }
}

/// Owner, permission bits and whether the target is a regular file.
#[cfg(unix)]
fn stat(path: &Path) -> Result<(u32, u32, bool), String> {
    use std::os::unix::fs::MetadataExt;
    let meta = fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((meta.uid(), meta.mode(), meta.is_file()))
}

#[cfg(not(unix))]
fn stat(_: &Path) -> Result<(u32, u32, bool), String> {
    Err("LinuxCraft requires Linux.".into())
}

fn check_program(program: &str, system: bool, user: u32) -> Result<(), String> {
    let typed = Path::new(program);
    let real = fs::canonicalize(typed).map_err(|e| format!("{program}: {e}"))?;
    if refused(&real) {
        return Err("Shells and privilege tools are not supported.".into());
    }
    let (owner, mode, file) = stat(&real)?;
    if !file || mode & 0o111 == 0 || mode & 0o6000 != 0 {
        return Err("Choose an executable file without setuid or setgid permissions.".into());
    }
    if system {
        for path in typed.ancestors().chain(real.ancestors()) {
            let (owner, mode, _) = stat(path)?;
            if owner != 0 || mode & 0o023 != 0o001 {
                return Err(format!(
                    "A system service needs a program and folders that root owns, only root can change and every user can access. Check {}.",
                    path.display()
                ));
            }
        }
    } else if (owner != 0 && owner != user) || mode & 0o002 != 0 {
        return Err("Choose a program owned by you or root that other users cannot change.".into());
    }
    Ok(())
}

/// Unit folders. The first one receives the new file.
fn unit_dirs(system: bool, var: impl Fn(&str) -> Option<PathBuf>) -> Result<Vec<PathBuf>, String> {
    let mut bases = Vec::new();
    if !system {
        let absolute = |key| var(key).filter(|p| p.is_absolute());
        for (key, fallback) in [
            ("XDG_CONFIG_HOME", ".config"),
            ("XDG_DATA_HOME", ".local/share"),
        ] {
            bases.push(
                absolute(key)
                    .or_else(|| absolute("HOME").map(|p| p.join(fallback)))
                    .ok_or("No user folder is available.")?,
            );
        }
        bases.extend(absolute("XDG_RUNTIME_DIR"));
    }
    bases.extend(
        [
            "/etc",
            "/run",
            "/usr/local/lib",
            "/usr/local/share",
            "/usr/lib",
            "/usr/share",
            "/lib",
        ]
        .map(PathBuf::from),
    );
    let kind = if system { "system" } else { "user" };
    Ok(bases
        .into_iter()
        .map(|p| p.join("systemd").join(kind))
        .collect())
}

fn check_unused(dirs: &[PathBuf], file: &str, target: &str) -> Result<(), String> {
    for dir in dirs {
        // An old drop-in could change the service. An old target link would enable it.
        for name in [
            file.to_owned(),
            format!("{file}.d"),
            format!("{target}.wants/{file}"),
        ] {
            let path = dir.join(name);
            match fs::symlink_metadata(&path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("{}: {e}", path.display())),
                Ok(_) => {
                    return Err(format!(
                        "{} already exists. Choose another name.",
                        path.display()
                    ));
                }
            }
        }
    }
    Ok(())
}

fn check_system(unit: &Unit, dir: &Path) -> Result<(), String> {
    let real = fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir());
    let (owner, mode, _) = stat(dir)?;
    if !real || owner != 0 || mode & 0o022 != 0 {
        return Err(format!(
            "{} must be a folder that only root can change.",
            dir.display()
        ));
    }
    // DynamicUser would reuse an existing account with this name.
    let account = format!("linuxcraft-{}", unit.name);
    for database in ["passwd", "group"] {
        let found = Command::new("getent")
            .args([database, &account])
            .output()
            .map_err(|e| format!("getent: {e}"))?;
        if found.status.code() != Some(2) {
            return Err(format!(
                "Could not confirm that the account name {account} is unused."
            ));
        }
    }
    Ok(())
}

fn plan(input: &str) -> Result<Plan<'_>, String> {
    let unit = parse(input)?;
    let (user, _, _) = stat(Path::new("/proc/self"))?;
    if !unit.system && user == 0 {
        return Err("Run LinuxCraft as your regular user to create a user service.".into());
    }
    let tools: &[&str] = if unit.system {
        &["systemd-analyze", "sudo", "install", "ln", "rm", "getent"]
    } else {
        &["systemd-analyze"]
    };
    if let Some(tool) = tools.iter().find(|tool| !available(tool)) {
        return Err(format!("Requires {tool}."));
    }
    check_program(unit.program, unit.system, user)?;
    let dirs = unit_dirs(unit.system, |key| env::var_os(key).map(PathBuf::from))?;
    let file = unit.file();
    check_unused(&dirs, &file, unit.target())?;
    if unit.system {
        check_system(&unit, &dirs[0])?;
    }
    Ok(Plan {
        path: dirs[0].join(file),
        content: unit.render(),
        unit,
    })
}

/// Describes the service and shows the exact file. Changes nothing.
pub fn preview(input: &str) -> Result<String, String> {
    let plan = plan(input)?;
    let (access, mode) = if plan.unit.system {
        (
            "High risk. Writes to the system configuration with sudo. The service runs as a temporary unprivileged account. It cannot read home folders. It can use the network.",
            "0644, owned by root",
        )
    } else {
        (
            "The service runs as you and can read and change your files. It cannot gain privileges through setuid programs. It can use the network.",
            "0600",
        )
    };
    Ok(format!(
        "{access} LinuxCraft checks the file with systemd-analyze before saving it. It does not replace files or enable or start the service.\n\nFile: {}\nPermissions: {mode}\n\n{}",
        plan.path.display(),
        plan.content
    ))
}

/// Creates the file. The caller must first compare the preview and confirm the change.
pub fn apply(input: &str) -> Result<(), String> {
    let plan = plan(input)?;
    let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let draft = temp.path().join(plan.unit.file());
    fs::write(&draft, &plan.content).map_err(|e| e.to_string())?;
    verify(&plan.unit, &draft)?;
    if plan.unit.system {
        save_system(&draft, &plan.path, &plan.content)?;
    } else {
        save_user(&plan.path, &plan.content)
            .map_err(|e| format!("Could not create {}: {e}", plan.path.display()))?;
    }
    if !matches(&plan.path, &plan.content) {
        return Err(format!(
            "Could not verify {}. Check it before use.",
            plan.path.display()
        ));
    }
    let systemctl = if plan.unit.system {
        "sudo systemctl"
    } else {
        "systemctl --user"
    };
    println!(
        "Created {}. The service is not enabled or started. To run it once:\n{systemctl} daemon-reload\n{systemctl} start {}",
        plan.path.display(),
        plan.unit.file()
    );
    Ok(())
}

fn matches(path: &Path, content: &str) -> bool {
    fs::read(path).is_ok_and(|data| data == content.as_bytes())
}

fn verify(unit: &Unit, draft: &Path) -> Result<(), String> {
    let output = Command::new("systemd-analyze")
        .arg(format!("--{}", unit.manager()))
        .args(["--man=no", "verify"])
        .arg(draft)
        .env("LC_ALL", "C")
        .env("SYSTEMD_COLORS", "0")
        .env("SYSTEMD_LOG_LEVEL", "warning")
        .env("SYSTEMD_LOG_TARGET", "console")
        .env_remove("SYSTEMD_UNIT_PATH")
        .output()
        .map_err(|e| format!("systemd-analyze: {e}"))?;
    let text = [output.stdout, output.stderr].concat();
    accepted(
        output.status.success(),
        &String::from_utf8_lossy(&text),
        &unit.file(),
    )
}

// Verification can succeed with warnings, and can also report problems in unrelated units.
fn accepted(success: bool, output: &str, file: &str) -> Result<(), String> {
    let lines: Vec<_> = output
        .lines()
        .filter(|line| !success || line.contains(file))
        .take(8)
        .collect();
    if success && lines.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "systemd-analyze did not accept the service. Nothing was saved.\n{}",
            lines.join("\n")
        ))
    }
}

fn save_user(path: &Path, content: &str) -> io::Result<()> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(content.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist_noclobber(path)?;
    Ok(())
}

fn sudo(args: &[&str], paths: &[&Path]) -> Result<(), String> {
    let status = Command::new("sudo")
        .arg("--")
        .args(args)
        .args(paths)
        .status()
        .map_err(|e| format!("sudo: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{} failed ({status}).", args[0]))
    }
}

// Check a root-owned copy, then link it into place. ln fails if the final path exists.
fn save_system(draft: &Path, path: &Path, content: &str) -> Result<(), String> {
    let id = draft
        .parent()
        .and_then(Path::file_name)
        .ok_or("No temporary folder is available.")?;
    let staged = path.with_file_name(format!(".linuxcraft-{}", id.to_string_lossy()));
    if !fs::symlink_metadata(&staged).is_err_and(|e| e.kind() == io::ErrorKind::NotFound) {
        return Err(format!("{} already exists.", staged.display()));
    }
    let result = sudo(
        &["install", "-m", "0644", "-o", "root", "-g", "root", "-T"],
        &[draft, &staged],
    )
    .and_then(|_| {
        if matches(&staged, content) {
            sudo(&["ln", "-T"], &[&staged, path])
        } else {
            Err("The file changed before it was saved.".into())
        }
    });
    if fs::symlink_metadata(&staged).is_ok()
        && let Err(error) = sudo(&["rm", "-f"], &[&staged])
    {
        eprintln!("{error} Remove {} manually.", staged.display());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_the_exact_user_service() {
        let unit =
            parse("user sync restart=on-failure memory=256 /usr/bin/syncthing serve --port=1")
                .unwrap();
        assert_eq!(unit.file(), "linuxcraft-sync.service");
        assert_eq!(
            unit.render(),
            "[Unit]\nDescription=LinuxCraft sync\nStartLimitIntervalSec=60\nStartLimitBurst=5\n\n[Service]\nType=exec\nExecStart=/usr/bin/syncthing serve --port=1\nNoNewPrivileges=yes\nUMask=0077\nRestart=on-failure\nRestartSec=5\nMemoryMax=256M\n\n[Install]\nWantedBy=default.target\n"
        );
    }

    #[test]
    fn renders_the_exact_system_service() {
        assert_eq!(
            parse("system web /usr/bin/web").unwrap().render(),
            "[Unit]\nDescription=LinuxCraft web\n\n[Service]\nType=exec\nExecStart=/usr/bin/web\nNoNewPrivileges=yes\nUMask=0077\nDynamicUser=yes\nCapabilityBoundingSet=\nPrivateDevices=yes\nProtectHome=yes\nProtectControlGroups=yes\nProtectKernelModules=yes\nProtectKernelTunables=yes\n\n[Install]\nWantedBy=multi-user.target\n"
        );
    }

    #[test]
    fn rejects_unsupported_input() {
        for input in [
            "",
            "user",
            "user a",
            "root a /usr/bin/a",
            "user ../a /usr/bin/a",
            "user A /usr/bin/a",
            "user 1a /usr/bin/a",
            "user a- /usr/bin/a",
            "user a@ /usr/bin/a",
            "user abcdefghijklmnopqrstu /usr/bin/a",
            "user a usr/bin/a",
            "user a +/usr/bin/a",
            "user a /usr/bin/../a",
            "user a //usr/bin/a",
            "user a /usr/bin/",
            "user a /",
            "user a restart=always /usr/bin/a",
            "user a restart=on-failure restart=on-failure /usr/bin/a",
            "user a memory=15 /usr/bin/a",
            "user a memory=65537 /usr/bin/a",
            "user a memory=64 memory=64 /usr/bin/a",
            "system a User=root /usr/bin/a",
            "user a /usr/bin/a\nUser=root",
            "user a /usr/bin/a\tb",
            "user a /usr/bin/a ; /usr/bin/b",
            "user a /usr/bin/a $HOME",
            "user a /usr/bin/a %h",
            "user a /usr/bin/a \"b\"",
            "user a /usr/bin/a b\\",
            "user a /usr/bin/a é",
        ] {
            assert!(parse(input).is_err(), "{input:?}");
        }
    }

    #[test]
    fn enforces_input_limits() {
        let args = |n| format!("user a /usr/bin/a{}", " b".repeat(n));
        assert!(parse(&args(MAX_ARGS)).is_ok());
        assert!(parse(&args(MAX_ARGS + 1)).is_err());
        let long = |n| format!("user a /{}", "b".repeat(n - 8));
        assert!(parse(&long(MAX_INPUT)).is_ok());
        assert!(parse(&long(MAX_INPUT + 1)).is_err());
    }

    #[test]
    fn refuses_shells_and_privilege_tools() {
        for name in ["sh", "bash", "ksh93", "zsh-5.9", "env", "sudo", "run0"] {
            assert!(parse(&format!("user a /usr/bin/{name}")).is_err(), "{name}");
        }
        for name in ["syncthing", "sshd", "python3", "envoy"] {
            assert!(parse(&format!("user a /usr/bin/{name}")).is_ok(), "{name}");
        }
    }

    #[test]
    fn verification_warnings_about_the_service_fail() {
        let file = "linuxcraft-a.service";
        assert!(accepted(true, "", file).is_ok());
        assert!(accepted(true, "/usr/lib/other.service:3: Unknown key", file).is_ok());
        assert!(accepted(true, "/tmp/x/linuxcraft-a.service:3: Unknown key", file).is_err());
        let error = accepted(false, "No user manager", file).unwrap_err();
        assert!(error.contains("No user manager"));
    }

    #[test]
    fn detects_existing_units_drop_ins_and_links() {
        let (file, target) = ("linuxcraft-a.service", "default.target");
        for used in [
            file.to_owned(),
            format!("{file}.d"),
            format!("{target}.wants/{file}"),
        ] {
            let root = tempfile::tempdir().unwrap();
            let dirs = [root.path().join("missing"), root.path().to_owned()];
            assert!(check_unused(&dirs, file, target).is_ok());
            fs::create_dir_all(root.path().join(&used)).unwrap();
            assert!(check_unused(&dirs, file, target).is_err(), "{used}");
        }
    }

    #[test]
    fn saving_a_user_service_never_overwrites() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("systemd/user/linuxcraft-a.service");
        save_user(&path, "first").unwrap();
        assert!(save_user(&path, "second").is_err());
        assert!(matches(&path, "first"));
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn finds_the_unit_folder() {
        let home = |key: &str| (key == "HOME").then(|| PathBuf::from("/home/a"));
        assert_eq!(
            unit_dirs(false, home).unwrap()[0],
            Path::new("/home/a/.config/systemd/user")
        );
        let relative = |_: &str| Some(PathBuf::from("relative"));
        assert!(unit_dirs(false, relative).is_err());
        assert_eq!(
            unit_dirs(true, |_| None).unwrap()[0],
            Path::new("/etc/systemd/system")
        );
    }

    #[cfg(unix)]
    #[test]
    fn checks_program_ownership_and_permissions() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("program");
        fs::write(&path, "").unwrap();
        let program = path.to_str().unwrap();
        let user = stat(&path).unwrap().0;
        for (mode, valid) in [
            (0o755, true),
            (0o644, false),
            (0o757, false),
            (0o4755, false),
        ] {
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            assert_eq!(
                check_program(program, false, user).is_ok(),
                valid,
                "{mode:o}"
            );
        }
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        // The temporary folder is private, so a system service cannot use it.
        assert!(check_program(program, true, user).is_err());
        assert!(check_program(root.path().to_str().unwrap(), false, user).is_err());
        let shell = root.path().join("sh");
        fs::write(&shell, "").unwrap();
        fs::set_permissions(&shell, fs::Permissions::from_mode(0o755)).unwrap();
        let link = root.path().join("tool");
        symlink(&shell, &link).unwrap();
        assert!(check_program(link.to_str().unwrap(), false, user).is_err());
    }
}
