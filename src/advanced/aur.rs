// Made by Nordan
use crate::{
    cli,
    system::{Manager, System, available},
};
use std::{
    env, fs,
    io::{self, IsTerminal},
    path::Path,
    process::Command,
};

// Absolute paths keep a relative PATH entry from running a file out of the clone.
const GIT: &str = "/usr/bin/git";
const MAKEPKG: &str = "/usr/bin/makepkg";
// The build can outgrow a /tmp kept in memory.
const WORK_DIR: &str = "/var/tmp";
const BUILD: &[&str] = &["--syncdeps", "--install"];
const MAX_BYTES: u64 = 256 * 1024;
const PAGE: usize = 30;
const CANCELLED: &str = "Cancelled. The AUR package was not built or installed.";

type Files = Vec<(String, String)>;
type Ask<'a> = &'a mut dyn FnMut(&str) -> Result<Option<String>, String>;

fn source(input: &str) -> Result<(&'static str, &'static str), String> {
    match input {
        "yay" => Ok(("yay", "https://aur.archlinux.org/yay.git")),
        "paru" => Ok(("paru", "https://aur.archlinux.org/paru.git")),
        _ => Err("Enter yay or paru.".into()),
    }
}

// The Uid line lists the real, effective, saved and filesystem IDs.
fn non_root(status: &str) -> bool {
    let ids: Option<Vec<u32>> = status
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .and_then(|ids| ids.split_whitespace().map(|id| id.parse().ok()).collect());
    ids.is_some_and(|ids| ids.len() == 4 && !ids.contains(&0))
}

fn check(name: &str) -> Result<(), String> {
    if !non_root(&fs::read_to_string("/proc/self/status").unwrap_or_default()) {
        return Err("Run LinuxCraft as a regular user. Never build AUR packages as root.".into());
    }
    if System::detect().manager != Some(Manager::Pacman) {
        return Err("Requires Arch Linux or a derivative that uses pacman.".into());
    }
    if available(name) {
        return Err(format!("{name} is already installed."));
    }
    if ![GIT, MAKEPKG, "/usr/bin/fakeroot"]
        .iter()
        .all(|path| Path::new(path).is_file())
    {
        return Err("Install git and base-devel first.".into());
    }
    Ok(())
}

fn clone_command(url: &str, target: &Path) -> Command {
    let mut command = Command::new(GIT);
    // Personal Git settings can redirect the URL, turn off TLS checks or add hooks.
    for (key, _) in env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            command.env_remove(key);
        }
    }
    command
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ALLOW_PROTOCOL", "https")
        .args(["-c", "http.followRedirects=false", "clone", "--depth=1"])
        .args(["--no-tags", "--template=", "--", url])
        .arg(target);
    command
}

fn build_command(repo: &Path) -> Command {
    let mut command = Command::new(MAKEPKG);
    command.args(BUILD).current_dir(repo).env_remove("PACMAN");
    // These override makepkg.conf, so the build never reuses or leaves files elsewhere.
    for key in ["BUILDDIR", "PKGDEST", "SRCDEST", "SRCPKGDEST", "LOGDEST"] {
        command.env(key, repo);
    }
    command
}

fn run(command: &mut Command) -> Result<(), String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let status = command.status().map_err(|e| format!("{program}: {e}"))?;
    if !status.success() {
        return Err(format!("{program} failed ({status})."));
    }
    Ok(())
}

// Makes escape sequences, invisible characters and lookalike letters visible.
fn visible(text: &str) -> String {
    text.chars().fold(String::new(), |mut line, c| {
        if c.is_ascii_graphic() || matches!(c, ' ' | '\t') {
            line.push(c);
        } else {
            line.extend(c.escape_unicode());
        }
        line
    })
}

fn collect(dir: &Path, prefix: &str, left: &mut u64, files: &mut Files) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        let refuse = |why: &str| format!("Cannot review {}. {why}", visible(&name));
        let kind = entry.file_type().map_err(|e| refuse(&e.to_string()))?;
        if kind.is_dir() {
            collect(&entry.path(), &format!("{name}/"), left, files)?;
            continue;
        }
        if !kind.is_file() {
            return Err(refuse("It is not a regular file."));
        }
        let size = entry.metadata().map_err(|e| refuse(&e.to_string()))?.len();
        *left = left
            .checked_sub(size)
            .ok_or_else(|| refuse("The package is too large."))?;
        let text = fs::read_to_string(entry.path()).map_err(|e| refuse(&e.to_string()))?;
        files.push((name, text));
    }
    Ok(())
}

fn read_files(repo: &Path) -> Result<Files, String> {
    let (mut files, mut left) = (Files::new(), MAX_BYTES);
    collect(repo, "", &mut left, &mut files)?;
    files.sort_by(|a, b| (a.0 != "PKGBUILD", &a.0).cmp(&(b.0 != "PKGBUILD", &b.0)));
    if files.first().is_none_or(|(name, _)| name != "PKGBUILD") {
        return Err("The download has no PKGBUILD.".into());
    }
    Ok(files)
}

fn inspect(name: &str, files: &Files, ask: Ask) -> Result<(), String> {
    println!(
        "\nRead every file. Check the source addresses and all commands. Control and non-ASCII characters appear as \\u{{...}}."
    );
    for (index, (file, text)) in files.iter().enumerate() {
        println!("\n{} ({} of {})\n", visible(file), index + 1, files.len());
        let lines: Vec<_> = text.split('\n').collect();
        for page in lines.chunks(PAGE) {
            for line in page {
                println!("  {}", visible(line));
            }
            if ask("\nPress Enter to continue or type q to cancel > ")?.as_deref() != Some("") {
                return Err(CANCELLED.into());
            }
        }
    }
    let word = format!("BUILD {name}");
    if ask(&format!(
        "\nThe build runs these scripts with your permissions. Type {word} to proceed > "
    ))?
    .as_deref()
        != Some(&word)
    {
        return Err(CANCELLED.into());
    }
    Ok(())
}

fn bootstrap(name: &str, url: &str, root: &Path) -> Result<(), String> {
    let repo = root.join(name);
    run(&mut clone_command(url, &repo))?;
    // Keep only what the review shows.
    fs::remove_dir_all(repo.join(".git")).map_err(|e| e.to_string())?;
    let files = read_files(&repo)?;
    inspect(name, &files, &mut cli::prompt)?;
    if read_files(&repo)? != files {
        return Err("The files changed during the review. Nothing was built.".into());
    }
    run(&mut build_command(&repo))
        .map_err(|e| format!("{e} Build dependencies may remain installed."))?;
    run(Command::new("/usr/bin/pacman").args(["-Q", "--", name]))
        .map_err(|_| format!("Could not verify that {name} is installed."))
}

pub fn preview(input: &str) -> Result<String, String> {
    let (name, url) = source(input)?;
    check(name)?;
    Ok(format!(
        "High risk. Build {name} from the AUR and install it. AUR packages are written by users. The build scripts are not sandboxed and run with your permissions.\n\nLinuxCraft downloads the package to a new folder in {WORK_DIR}, shows every file and asks again before the build. The build downloads the program source and may need several gigabytes. pacman asks before installing packages. Build dependencies stay installed. Update the system first.\n\ngit clone --depth=1 {url}\nmakepkg {}",
        BUILD.join(" ")
    ))
}

pub fn apply(input: &str) -> Result<(), String> {
    let (name, url) = source(input)?;
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("AUR builds require an interactive terminal.".into());
    }
    check(name)?;
    let mut builder = tempfile::Builder::new();
    builder.prefix("linuxcraft-aur-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let root = builder.tempdir_in(WORK_DIR).map_err(|e| e.to_string())?;
    let result = bootstrap(name, url, root.path());
    let path = root.path().to_owned();
    if let Err(e) = root.close() {
        eprintln!("Could not remove {}. {e}", path.display());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(command: &Command) -> Vec<String> {
        command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }

    fn has_env(command: &Command, key: &str, value: Option<&str>) -> bool {
        command
            .get_envs()
            .any(|(k, v)| k == key && v == value.map(AsRef::as_ref))
    }

    #[test]
    fn accepts_only_the_two_fixed_packages() {
        for name in ["yay", "paru"] {
            let url = format!("https://aur.archlinux.org/{name}.git");
            assert_eq!(source(name).unwrap(), (name, url.as_str()));
        }
        for input in ["", "YAY", " yay", "yay\n", "yay-bin", "../yay", "yay;id"] {
            assert!(source(input).is_err());
            assert!(preview(input).is_err());
            assert!(apply(input).is_err());
        }
    }

    #[test]
    fn refuses_root_and_unknown_users() {
        assert!(non_root("Name:\ttest\nUid:\t1000\t1000\t1000\t1000\n"));
        for status in [
            "",
            "Uid:\t0\t0\t0\t0",
            "Uid:\t1000\t0\t1000\t0",
            "Uid:\t1000\t1000\t0\t1000",
            "Uid:\t1000",
            "Uid:\t1000\t1000\t1000\t?",
        ] {
            assert!(!non_root(status));
        }
    }

    #[test]
    fn commands_are_fixed_and_leave_prompts_on() {
        let target = Path::new("/work/$(id) yay");
        let clone = clone_command("https://aur.archlinux.org/yay.git", target);
        assert_eq!(clone.get_program(), GIT);
        assert_eq!(
            args(&clone)[5..],
            [
                "--template=",
                "--",
                "https://aur.archlinux.org/yay.git",
                "/work/$(id) yay"
            ]
        );
        assert!(has_env(&clone, "GIT_CONFIG_GLOBAL", Some("/dev/null")));
        assert!(has_env(&clone, "GIT_ALLOW_PROTOCOL", Some("https")));

        let build = build_command(target);
        assert_eq!(build.get_program(), MAKEPKG);
        assert_eq!(args(&build), ["--syncdeps", "--install"]);
        assert_eq!(build.get_current_dir(), Some(target));
        assert!(has_env(&build, "PKGDEST", target.to_str()));
        assert!(has_env(&build, "PACMAN", None));
    }

    #[test]
    fn hidden_characters_become_visible() {
        assert_eq!(visible("a\tb $(id)"), "a\tb $(id)");
        assert_eq!(
            visible("\u{1b}[2K\r\u{202e}\u{430}"),
            "\\u{1b}[2K\\u{d}\\u{202e}\\u{430}"
        );
    }

    #[test]
    fn reads_every_file_with_the_pkgbuild_first() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join(".SRCINFO"), "info").unwrap();
        assert!(read_files(root.path()).is_err());
        fs::write(root.path().join("PKGBUILD"), "build").unwrap();
        fs::create_dir(root.path().join("keys")).unwrap();
        fs::write(root.path().join("keys/a.asc"), "key").unwrap();
        let files = read_files(root.path()).unwrap();
        let names: Vec<_> = files.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["PKGBUILD", ".SRCINFO", "keys/a.asc"]);

        fs::write(root.path().join("binary"), [0xff]).unwrap();
        assert!(read_files(root.path()).is_err());
        fs::write(root.path().join("binary"), vec![b'a'; MAX_BYTES as usize]).unwrap();
        assert!(read_files(root.path()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn refuses_links() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("PKGBUILD"), "build").unwrap();
        std::os::unix::fs::symlink("/etc/passwd", root.path().join("link")).unwrap();
        assert!(read_files(root.path()).is_err());
    }

    #[test]
    fn building_requires_every_page_and_the_exact_phrase() {
        let files = vec![
            ("PKGBUILD".into(), "line\n".repeat(PAGE)),
            (".SRCINFO".into(), "info".into()),
        ];
        let answer = |replies: &[Option<&str>]| {
            let mut replies = replies.iter();
            let result = inspect("yay", &files, &mut |_| {
                Ok(replies.next().expect("extra prompt").map(str::to_owned))
            });
            (result, replies.len())
        };
        let enter = Some("");
        assert_eq!(
            answer(&[enter, enter, enter, Some("BUILD yay")]),
            (Ok(()), 0)
        );
        for last in [None, enter, Some("y"), Some("BUILD"), Some("BUILD paru")] {
            assert!(answer(&[enter, enter, enter, last]).0.is_err());
        }
        for stop in [None, Some("q"), Some("BUILD yay")] {
            let (result, unused) = answer(&[enter, stop, enter]);
            assert!(result.is_err());
            assert_eq!(unused, 1);
        }
    }
}
